//! Shared curve-editing geometry and painting helpers used by the channel
//! automation canvas and the instrument envelope editor.

use egui::{Color32, Painter, Pos2, Shape, Stroke};

use crate::model::apply_curve_tension;

/// Number of polyline samples used to draw/evaluate a segment with `curve`.
pub fn curve_segment_samples(a: Pos2, b: Pos2, curve: i8) -> usize {
    if curve == 0 {
        1
    } else {
        let px_span = (b.x - a.x).abs();
        ((px_span / 2.0).ceil() as usize).clamp(24, 128)
    }
}

/// Append sampled points for a curved segment from `a` to `b` (excluding `a`,
/// including `b`) into `out`. Curvature uses the shared curve-tension function.
pub fn append_curve_segment(out: &mut Vec<Pos2>, a: Pos2, b: Pos2, curve: i8) {
    let samples = curve_segment_samples(a, b, curve);
    for s in 1..=samples {
        let t = s as f32 / samples as f32;
        let shaped = apply_curve_tension(t, curve);
        out.push(Pos2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * shaped));
    }
}

/// Midpoint of a curved segment in screen space (at parameter t = 0.5).
pub fn curve_segment_midpoint(a: Pos2, b: Pos2, curve: i8) -> Pos2 {
    let shaped = apply_curve_tension(0.5, curve);
    Pos2::new((a.x + b.x) * 0.5, a.y + (b.y - a.y) * shaped)
}

/// Evaluate a curved segment's pixel y at horizontal position `x`, if `x`
/// lies within the segment's horizontal span.
pub fn curve_y_at_x(a: Pos2, b: Pos2, curve: i8, x: f32) -> Option<f32> {
    let dx = b.x - a.x;
    if dx.abs() < 0.5 {
        return None;
    }
    let t = (x - a.x) / dx;
    if !(0.0..=1.0).contains(&t) {
        return None;
    }
    let shaped = apply_curve_tension(t, curve);
    Some(a.y + (b.y - a.y) * shaped)
}

/// Find the hovered curve segment among mapped control points `(pos, curve)`.
/// Midpoint diamonds are checked first; then the curve line itself.
pub fn hit_curve_segment(
    points: &[(Pos2, i8)],
    pos: Pos2,
    midpoint_tol: f32,
    line_tol: f32,
) -> Option<usize> {
    if points.len() < 2 {
        return None;
    }
    let mut best_mid: Option<(usize, f32)> = None;
    for (si, pair) in points.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let dist = curve_segment_midpoint(a.0, b.0, a.1).distance(pos);
        if dist <= midpoint_tol && best_mid.is_none_or(|(_, d)| dist < d) {
            best_mid = Some((si, dist));
        }
    }
    if let Some((si, _)) = best_mid {
        return Some(si);
    }
    let mut best_line: Option<(usize, f32)> = None;
    for (si, pair) in points.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        if let Some(cy) = curve_y_at_x(a.0, b.0, a.1, pos.x) {
            let dist = (pos.y - cy).abs();
            if dist <= line_tol && best_line.is_none_or(|(_, d)| dist < d) {
                best_line = Some((si, dist));
            }
        }
    }
    best_line.map(|(si, _)| si)
}

/// Triangle-strip mesh filling the area between a curve and a baseline.
///
/// A single un-antialiased mesh avoids both folded translucent triangles and
/// the per-triangle anti-alias seams that `Shape::convex_polygon` produces
/// when adjacent sampled segments overlap their feathered edges.
pub fn curve_fill_mesh(pts: &[Pos2], baseline_y: f32, color: Color32) -> egui::epaint::Mesh {
    let mut mesh = egui::epaint::Mesh::default();
    let vertex = |pos: Pos2| egui::epaint::Vertex {
        pos,
        uv: egui::epaint::WHITE_UV,
        color,
    };
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if b.x <= a.x {
            continue;
        }
        let base = mesh.vertices.len() as u32;
        mesh.vertices.push(vertex(Pos2::new(a.x, baseline_y)));
        mesh.vertices.push(vertex(a));
        mesh.vertices.push(vertex(b));
        mesh.vertices.push(vertex(Pos2::new(b.x, baseline_y)));
        mesh.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    mesh
}

/// Fill below a sampled polyline down to `base_y` using a seamless mesh.
pub fn draw_curve_fill(
    p: &Painter,
    pts: &[Pos2],
    base_y: f32,
    fill: Color32,
    clip_rect: egui::Rect,
) {
    let mesh = curve_fill_mesh(pts, base_y, fill);
    if !mesh.indices.is_empty() {
        p.with_clip_rect(clip_rect).add(Shape::mesh(mesh));
    }
}

/// Draw a small segment-curve diamond handle.
pub fn draw_curve_diamond(p: &Painter, center: Pos2, radius: f32, fill: Color32, stroke: Stroke) {
    let diamond = vec![
        Pos2::new(center.x, center.y - radius),
        Pos2::new(center.x + radius, center.y),
        Pos2::new(center.x, center.y + radius),
        Pos2::new(center.x - radius, center.y),
    ];
    p.add(Shape::convex_polygon(diamond, fill, stroke));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_fill_mesh_covers_concave_waveforms_without_overlap() {
        let pts = vec![
            Pos2::new(0.0, 10.0),
            Pos2::new(10.0, 0.0),
            Pos2::new(20.0, 8.0),
            Pos2::new(30.0, 2.0),
            Pos2::new(40.0, 10.0),
        ];
        let baseline = 10.0;
        let color = Color32::from_rgba_unmultiplied(10, 20, 30, 32);
        let mesh = curve_fill_mesh(&pts, baseline, color);
        assert_eq!(mesh.indices.len(), (pts.len() - 1) * 6);
        assert!(mesh.vertices.iter().all(|v| v.color == color));
        let mut area = 0.0f32;
        for tri in mesh.indices.as_chunks::<3>().0 {
            let a = mesh.vertices[tri[0] as usize].pos;
            let b = mesh.vertices[tri[1] as usize].pos;
            let c = mesh.vertices[tri[2] as usize].pos;
            area += ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs() * 0.5;
        }
        let mut expected = 0.0f32;
        for w in pts.windows(2) {
            let (a, b) = (w[0], w[1]);
            expected += ((baseline - a.y) + (baseline - b.y)) * 0.5 * (b.x - a.x);
        }
        assert!(
            (area - expected).abs() < 1e-3,
            "fill triangles overlap or miss area: {area} vs {expected}"
        );
    }
}
