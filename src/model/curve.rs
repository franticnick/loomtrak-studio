//! Shared curve-tension math and freehand curve fitting used by channel
//! automation and instrument envelopes.

/// Apply normalized segment curve tension (`-100..=100`, `0` = linear) to `t` in `0.0..=1.0`.
/// Positive eases out (`t^exp` with `exp < 1`); negative eases in (`exp > 1`).
pub fn apply_curve_tension(t: f32, curve: i8) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if curve == 0 {
        return t;
    }
    let c = (curve.clamp(-100, 100) as f32) / 100.0;
    let exp = 2.0_f32.powf(-c * 2.0);
    t.powf(exp)
}

/// Translate a vertical drag into a new curve tension. Dragging toward the
/// bowed side of a segment increases the bend, matching the automation canvas.
pub fn bend_curve_for_drag(start_curve: i8, dy: f32, rising: bool) -> i8 {
    let sign = if rising { 1.0_f32 } else { -1.0_f32 };
    ((start_curve as f32 - dy * 1.2 * sign).round() as i32).clamp(-100, 100) as i8
}

/// One fitted curve breakpoint produced by [`simplify_curve_points`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FittedCurvePoint {
    pub x: f32,
    pub y: f32,
    pub curve: i8,
}

/// Find the best segment curve tension (`-100..=100`) fitting `samples` between
/// `a` and `b`, returning `(best_curve, max_abs_error)`.
fn best_fit_curve(samples: &[(f32, f32)], a: (f32, f32), b: (f32, f32)) -> (i8, f32) {
    if b.0 <= a.0 || a.1 == b.1 || samples.len() <= 2 {
        return (0, 0.0);
    }
    let span = (b.0 - a.0).max(f32::EPSILON);
    let dy = b.1 - a.1;
    let mut best_c = 0i8;
    let mut best_err = f32::MAX;
    let mut c = -100i32;
    while c <= 100 {
        let mut max_err = 0.0_f32;
        for &(x, y) in samples {
            let t = ((x - a.0) / span).clamp(0.0, 1.0);
            let pred = a.1 + dy * apply_curve_tension(t, c as i8);
            let err = (pred - y).abs();
            if err > max_err {
                max_err = err;
            }
        }
        if max_err < best_err {
            best_err = max_err;
            best_c = c as i8;
        }
        c += 5;
    }
    (best_c, best_err)
}

fn fit_curve_recursive(
    samples: &[(f32, f32)],
    depth: usize,
    tolerance: f32,
    out: &mut Vec<FittedCurvePoint>,
) {
    if samples.len() <= 1 {
        return;
    }
    let a = samples[0];
    let b = *samples.last().unwrap();
    let (best_c, best_err) = best_fit_curve(samples, a, b);
    if best_err <= tolerance || depth >= 3 || samples.len() <= 2 {
        out.push(FittedCurvePoint {
            x: a.0,
            y: a.1,
            curve: best_c,
        });
        return;
    }
    let span = (b.0 - a.0).max(f32::EPSILON);
    let dy = b.1 - a.1;
    let mut split_idx = samples.len() / 2;
    let mut worst = -1.0_f32;
    for (i, &(x, y)) in samples.iter().enumerate().skip(1).take(samples.len() - 2) {
        let t = ((x - a.0) / span).clamp(0.0, 1.0);
        let pred = a.1 + dy * apply_curve_tension(t, best_c);
        let err = (pred - y).abs();
        if err > worst {
            worst = err;
            split_idx = i;
        }
    }
    fit_curve_recursive(&samples[..=split_idx], depth + 1, tolerance, out);
    fit_curve_recursive(&samples[split_idx..], depth + 1, tolerance, out);
}

/// Convert raw freehand gesture samples into a minimal set of curved
/// breakpoints (typically 2 points for a sweep/bow, 3 for an arch/S-curve).
/// `tolerance` is in the same value units as `y`.
pub fn simplify_curve_points(raw: &[(f32, f32)], tolerance: f32) -> Vec<FittedCurvePoint> {
    if raw.is_empty() {
        return Vec::new();
    }
    let mut pts = raw.to_vec();
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut dedup: Vec<(f32, f32)> = Vec::with_capacity(pts.len());
    for (x, y) in pts {
        if let Some(last) = dedup.last_mut() {
            if last.0 == x {
                last.1 = y;
                continue;
            }
        }
        dedup.push((x, y));
    }
    if dedup.len() == 1 {
        return vec![FittedCurvePoint {
            x: dedup[0].0,
            y: dedup[0].1,
            curve: 0,
        }];
    }
    let mut out = Vec::with_capacity(6);
    fit_curve_recursive(&dedup, 0, tolerance, &mut out);
    let last = *dedup.last().unwrap();
    out.push(FittedCurvePoint {
        x: last.0,
        y: last.1,
        curve: 0,
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_tension_matches_existing_automation_behavior() {
        assert_eq!(apply_curve_tension(0.5, 0), 0.5);
        assert!(apply_curve_tension(0.5, 100) > 0.5);
        assert!(apply_curve_tension(0.5, -100) < 0.5);
        assert_eq!(bend_curve_for_drag(0, -10.0, true), 12);
        assert_eq!(bend_curve_for_drag(0, 10.0, false), 12);
        assert_eq!(bend_curve_for_drag(95, -100.0, true), 100);
    }

    #[test]
    fn freehand_fit_keeps_endpoints_and_recognizes_curves() {
        let mut samples = Vec::new();
        for i in 0..=24 {
            let t = i as f32 / 24.0;
            samples.push((t * 64.0, apply_curve_tension(t, 60) * 100.0));
        }
        let fitted = simplify_curve_points(&samples, 8.0);
        assert!(fitted.len() >= 2);
        assert!((fitted[0].x - 0.0).abs() < 0.01);
        assert!((fitted.last().unwrap().x - 64.0).abs() < 0.01);
        assert!(fitted.iter().any(|p| p.curve > 20));
    }
}
