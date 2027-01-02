//! Classic LoomTrak Studio vector widgets (sharp bevels, panel headers, sliders,
//! waveform scopes) drawn natively in `egui` at real physical resolution.

use egui::{Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

use crate::engine::SCOPE_LEN;
use crate::model::{Envelope, Instrument, Pcm, Sample, Storage};
use crate::synth::{SoundModel, SoundParams};
use crate::ui::grid_icons::GridIcon;
use crate::ui::layout::{env_graph_ticks, env_point_px};
use crate::ui::visualizer::SPECTRUM_BARS;

use super::theme::{font_mono, font_ui, font_ui_bold, mix, Palette};

/// Draw a classic 1px raised bevel border around `rect`.
#[inline]
pub fn draw_bevel(p: &egui::Painter, rect: Rect, hi: Color32, lo: Color32) {
    let min = rect.min;
    let max = Pos2::new(rect.max.x - 0.5, rect.max.y - 0.5);
    let x0 = min.x + 0.5;
    let y0 = min.y + 0.5;
    p.line_segment(
        [Pos2::new(x0, y0), Pos2::new(max.x, y0)],
        Stroke::new(1.0_f32, hi),
    );
    p.line_segment(
        [Pos2::new(x0, y0), Pos2::new(x0, max.y)],
        Stroke::new(1.0_f32, hi),
    );
    p.line_segment(
        [Pos2::new(x0, max.y), Pos2::new(max.x, max.y)],
        Stroke::new(1.0_f32, lo),
    );
    p.line_segment(
        [Pos2::new(max.x, y0), Pos2::new(max.x, max.y)],
        Stroke::new(1.0_f32, lo),
    );
}

/// Draw a classic LoomTrak Studio panel with a sharp 1px border and colored title bar,
/// returning the inner content rectangle.
pub fn panel_frame(
    ui: &Ui,
    rect: Rect,
    title: &str,
    title_fg: Color32,
    pal: &Palette,
    header_h: f32,
) -> Rect {
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, pal.panel_bg);
    let head = Rect::from_min_size(rect.min, Vec2::new(rect.width(), header_h));
    painter.rect_filled(head, 0.0, pal.panel_head);
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line),
        egui::StrokeKind::Inside,
    );
    painter.text(
        Pos2::new(head.min.x + 6.0, head.center().y),
        Align2::LEFT_CENTER,
        title,
        font_ui_bold((header_h - 4.0).clamp(10.0, 14.0)),
        title_fg,
    );
    Rect::from_min_max(
        Pos2::new(rect.min.x + 1.0, head.max.y),
        Pos2::new(rect.max.x - 1.0, rect.max.y - 1.0),
    )
}

/// Classic sharp bevel button with `ProFont Bold` label.
pub fn bevel_button(
    ui: &mut Ui,
    label: &str,
    pal: &Palette,
    active: bool,
    fg: Option<Color32>,
    bg_override: Option<Color32>,
    min_size: Vec2,
    font_size: f32,
) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_ui_bold(font_size), pal.white);
    let w = (galley.size().x + 12.0).max(min_size.x);
    let h = min_size.y.max(font_size + 6.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let hovered = resp.hovered();
    let bg = if active {
        bg_override.unwrap_or(pal.btn_bg_active)
    } else if hovered {
        mix(bg_override.unwrap_or(pal.btn_bg), pal.white, 0.14)
    } else {
        bg_override.unwrap_or(pal.btn_bg)
    };
    let text_col = if active {
        fg.unwrap_or(pal.yellow)
    } else if hovered {
        pal.white
    } else {
        fg.unwrap_or(pal.lgray)
    };
    let (hi, lo) = if active {
        (pal.white, pal.panel_line)
    } else if hovered {
        (pal.yellow, pal.btn_lo)
    } else {
        (pal.btn_hi, pal.btn_lo)
    };
    let p = ui.painter();
    p.rect_filled(rect, 0.0, bg);
    draw_bevel(p, rect, hi, lo);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font_ui_bold(font_size),
        text_col,
    );
    resp
}

/// Crisp small rectangular badge (e.g. `L3`, `GR`, `XM-LIN`).
pub fn badge(
    p: &egui::Painter,
    pos: Pos2,
    text: &str,
    fg: Color32,
    bg: Color32,
    border: Color32,
    font: FontId,
) -> Rect {
    let g = p.layout_no_wrap(text.to_string(), font, fg);
    let rect = Rect::from_min_size(pos, Vec2::new(g.size().x + 8.0, g.size().y + 2.0));
    p.rect_filled(rect, 0.0, bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    p.galley(Pos2::new(rect.min.x + 4.0, rect.min.y + 1.0), g, fg);
    rect
}

/// Crisp horizontal meter/slider bar used in the Mixer panel.
pub fn mixer_bar(
    ui: &mut Ui,
    rect: Rect,
    fraction: f32,
    fill_col: Color32,
    pal: &Palette,
) -> Response {
    let resp = ui.allocate_rect(rect, Sense::click_and_drag());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, pal.scope_bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line_dim),
        egui::StrokeKind::Inside,
    );
    let frac = fraction.clamp(0.0, 1.0);
    let inner = rect.shrink(1.0);
    let fill_w = (inner.width() * frac).round();
    if fill_w > 0.0 {
        let fill_rect = Rect::from_min_size(inner.min, Vec2::new(fill_w, inner.height()));
        p.rect_filled(fill_rect, 0.0, fill_col);
    }
    resp
}

/// Crisp mono readout pill (`01`, `1/1`, `00`) used beside `<` `>` steppers.
pub fn mono_box(p: &egui::Painter, rect: Rect, text: &str, fg: Color32, pal: &Palette, size: f32) {
    p.rect_filled(rect, 0.0, pal.scope_bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font_mono(size),
        fg,
    );
}

/// Draw a compact horizontal VU meter bar with green/yellow/red segments.
pub fn draw_vu_bar(p: &egui::Painter, rect: Rect, level: f32, pal: &Palette) {
    p.rect_filled(rect, 0.0, pal.scope_bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line_dim),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(1.0);
    let lvl = level.clamp(0.0, 1.0);
    if lvl <= 0.005 || inner.width() <= 2.0 {
        return;
    }
    let fill_w = inner.width() * lvl;
    let green_end = inner.width() * 0.66;
    let yellow_end = inner.width() * 0.86;
    let g_w = fill_w.min(green_end);
    if g_w > 0.0 {
        p.rect_filled(
            Rect::from_min_size(inner.min, Vec2::new(g_w, inner.height())),
            0.0,
            pal.lgreen,
        );
    }
    if fill_w > green_end {
        let y_w = (fill_w - green_end).min(yellow_end - green_end);
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(inner.min.x + green_end, inner.min.y),
                Vec2::new(y_w, inner.height()),
            ),
            0.0,
            pal.yellow,
        );
    }
    if fill_w > yellow_end {
        let r_w = fill_w - yellow_end;
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(inner.min.x + yellow_end, inner.min.y),
                Vec2::new(r_w, inner.height()),
            ),
            0.0,
            pal.lred,
        );
    }
}

/// Draw a live oscilloscope ring buffer trace inside `rect`.
pub fn draw_scope_ring(
    p: &egui::Painter,
    rect: Rect,
    ring: &[f32; SCOPE_LEN],
    pos: usize,
    playing: bool,
    fg: Color32,
    pal: &Palette,
) {
    p.rect_filled(rect, 0.0, pal.scope_bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line_dim),
        egui::StrokeKind::Inside,
    );
    let mid_y = rect.center().y;
    let grid_col = mix(pal.scope_bg, pal.panel_line, 0.35);
    p.line_segment(
        [
            Pos2::new(rect.min.x + 1.0, mid_y),
            Pos2::new(rect.max.x - 1.0, mid_y),
        ],
        Stroke::new(1.0_f32, grid_col),
    );
    for k in 1..4 {
        let gx = rect.min.x + rect.width() * (k as f32 / 4.0);
        p.line_segment(
            [
                Pos2::new(gx, rect.min.y + 1.0),
                Pos2::new(gx, rect.max.y - 1.0),
            ],
            Stroke::new(1.0_f32, mix(pal.scope_bg, pal.panel_line, 0.22)),
        );
    }
    if !playing {
        return;
    }
    let inner_w = (rect.width() - 2.0).max(2.0) as usize;
    let half_h = (rect.height() - 4.0) * 0.5;
    let samples = inner_w.min(SCOPE_LEN);
    let mut pts = Vec::with_capacity(samples);
    for i in 0..samples {
        let back = samples - 1 - i;
        let idx = (pos + SCOPE_LEN * 2 - back) % SCOPE_LEN;
        let v = ring[idx].clamp(-1.0, 1.0);
        let px = rect.min.x + 1.0 + (i as f32 / (samples - 1).max(1) as f32) * (rect.width() - 2.0);
        let py = mid_y - v * half_h;
        pts.push(Pos2::new(px, py));
    }
    p.add(egui::Shape::line(pts, Stroke::new(1.25_f32, fg)));
}

/// Accumulate smooth/trackpad scroll deltas into discrete signed steps so
/// trackpad gestures never jump multiple items per frame.
pub fn scroll_wheel_steps(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, delta: f32) -> i32 {
    if delta.abs() <= 0.001 {
        return 0;
    }
    const THRESHOLD: f32 = 18.0;
    let key = egui::Id::unique(("lt_wheel_acc", id));
    let prev = ui.ctx().data(|d| d.get_temp::<f32>(key)).unwrap_or(0.0);
    // Reset opposite-direction residue so reversals feel crisp immediately.
    let base = if prev * delta < 0.0 { 0.0 } else { prev };
    let mut acc = base + delta;
    let mut steps = 0i32;
    while acc >= THRESHOLD {
        acc -= THRESHOLD;
        steps += 1;
    }
    while acc <= -THRESHOLD {
        acc += THRESHOLD;
        steps -= 1;
    }
    // For discrete mouse wheel notches (usually >= 10..40 per tick), fire at least 1 step
    // when a single strong notch doesn't cross THRESHOLD after reset.
    if steps == 0 && base == 0.0 && delta.abs() >= 10.0 {
        steps = if delta > 0.0 { 1 } else { -1 };
        acc = 0.0;
    }
    ui.ctx().data_mut(|d| d.insert_temp(key, acc));
    steps
}

/// Draw a stereo-aware PCM waveform inside `rect`, stacking L/R lanes when stereo.
/// Supports optional selection peak highlighting and a live preview playhead line.
#[allow(clippy::too_many_arguments)]
pub fn draw_waveform_pcm(
    p: &egui::Painter,
    rect: Rect,
    pcm: &Pcm,
    view_start: usize,
    view_end: usize,
    fg: Color32,
    sel_fg: Color32,
    selection: Option<(usize, usize)>,
    play_frame: Option<usize>,
    pal: &Palette,
) {
    p.rect_filled(rect, 0.0, pal.scope_bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line_dim),
        egui::StrokeKind::Inside,
    );
    let frames = pcm.frames();
    let v_start = view_start.min(frames);
    let v_end = view_end.min(frames).max(v_start);
    let span = v_end.saturating_sub(v_start);
    let inner = rect.shrink(1.0);
    if inner.width() < 2.0 || inner.height() < 4.0 {
        return;
    }

    let draw_lane =
        |lane_rect: Rect, samples: &[f32], stride: usize, offset: usize, color: Color32| {
            let mid_y = lane_rect.center().y;
            p.line_segment(
                [
                    Pos2::new(lane_rect.min.x, mid_y),
                    Pos2::new(lane_rect.max.x, mid_y),
                ],
                Stroke::new(1.0_f32, mix(pal.scope_bg, pal.panel_line, 0.4)),
            );
            if span == 0 || samples.is_empty() {
                return;
            }
            let sel = selection.filter(|(a, b)| b > a && *b <= frames);
            let w = lane_rect.width().floor().max(1.0) as usize;
            let half_h = (lane_rect.height() * 0.5 - 1.5).max(1.0);
            for x in 0..w {
                let s0 = v_start + (x * span) / w;
                let s1 = (v_start + ((x + 1) * span) / w).max(s0 + 1).min(v_end);
                if s0 >= v_end {
                    break;
                }
                let mut mn = f32::INFINITY;
                let mut mx = f32::NEG_INFINITY;
                for i in s0..s1 {
                    let idx = i * stride + offset;
                    if let Some(&v) = samples.get(idx) {
                        if v < mn {
                            mn = v;
                        }
                        if v > mx {
                            mx = v;
                        }
                    }
                }
                if !mn.is_finite() {
                    continue;
                }
                let px = lane_rect.min.x + x as f32;
                let y0 = mid_y - mx.clamp(-1.0, 1.0) * half_h;
                let y1 = mid_y - mn.clamp(-1.0, 1.0) * half_h;
                let c = if sel.is_some_and(|(a, b)| s0 < b && s1 > a) {
                    sel_fg
                } else {
                    color
                };
                p.line_segment(
                    [Pos2::new(px, y0), Pos2::new(px, y1.max(y0 + 1.0))],
                    Stroke::new(1.0_f32, c),
                );
            }
        };

    if let Some((a, b)) = selection.filter(|(a, b)| b > a && *b <= frames && span > 0) {
        let sx0 = inner.min.x + ((a.max(v_start) - v_start) as f32 / span as f32) * inner.width();
        let sx1 = inner.min.x + ((b.min(v_end) - v_start) as f32 / span as f32) * inner.width();
        if sx1 > sx0 && a < v_end && b > v_start {
            p.rect_filled(
                Rect::from_min_max(Pos2::new(sx0, inner.min.y), Pos2::new(sx1, inner.max.y)),
                0.0,
                mix(pal.scope_bg, sel_fg, 0.14),
            );
        }
    }

    match pcm.storage() {
        Storage::Mono(samples) => {
            draw_lane(inner, samples, 1, 0, fg);
        }
        Storage::InterleavedStereo(samples) => {
            let split = (inner.height() * 0.5).floor();
            let top =
                Rect::from_min_size(inner.min, Vec2::new(inner.width(), (split - 1.0).max(2.0)));
            let bot =
                Rect::from_min_max(Pos2::new(inner.min.x, inner.min.y + split + 1.0), inner.max);
            p.line_segment(
                [
                    Pos2::new(inner.min.x, inner.min.y + split),
                    Pos2::new(inner.max.x, inner.min.y + split),
                ],
                Stroke::new(1.0_f32, pal.panel_line_dim),
            );
            draw_lane(top, samples, 2, 0, fg);
            draw_lane(bot, samples, 2, 1, mix(fg, pal.lblue, 0.25));
        }
    }

    if let Some(pf) = play_frame {
        if span > 0 && pf >= v_start && pf <= v_end {
            let px = inner.min.x + ((pf - v_start) as f32 / span as f32) * inner.width();
            p.line_segment(
                [Pos2::new(px, inner.min.y), Pos2::new(px, inner.max.y)],
                Stroke::new(1.25_f32, pal.yellow),
            );
        }
    }
}

/// Draw a themed 16×10 two-layer GRID SETUP icon (`base` + `accent` masks).
pub(crate) fn draw_grid_icon(
    p: &egui::Painter,
    top_left: Pos2,
    px: f32,
    icon: GridIcon,
    alt_frame: bool,
    base_col: Color32,
    accent_col: Color32,
) {
    let (f0, f1) = icon.frames();
    let rows = if alt_frame { f1 } else { f0 };
    for (ry, row) in rows.iter().enumerate() {
        for (rx, b) in row.bytes().enumerate() {
            let col = match b {
                b'b' => base_col,
                b'a' => accent_col,
                _ => continue,
            };
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(top_left.x + rx as f32 * px, top_left.y + ry as f32 * px),
                    Vec2::splat(px),
                ),
                0.0,
                col,
            );
        }
    }
}

/// Draw a triggered waveform slice inside `rect` with rising zero-crossing lock
/// and subtle halo glow (matching classic `src/ui/visualizer.rs`).
pub fn draw_trace_slice(p: &egui::Painter, rect: Rect, buf: &[f32], fg: Color32, pal: &Palette) {
    let mid_y = rect.center().y;
    let w_px = (rect.width() - 2.0).max(2.0).floor() as usize;
    let span = (w_px * 2).min(buf.len() / 2).max(2);
    if buf.len() < span + 2 {
        return;
    }
    let search_end = buf.len() - span;
    let search_start = search_end.saturating_sub(1024).max(1);
    let mut start = search_end;
    for t in (search_start..search_end).rev() {
        if buf[t - 1] <= 0.0 && buf[t] > 0.0 {
            start = t;
            break;
        }
    }
    let view = &buf[start..start + span];
    let peak = view.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if peak < 1e-4 {
        p.line_segment(
            [
                Pos2::new(rect.min.x + 1.0, mid_y),
                Pos2::new(rect.max.x - 1.0, mid_y),
            ],
            Stroke::new(1.0_f32, mix(fg, pal.scope_bg, 0.55)),
        );
        return;
    }
    let gain = (0.9 / peak).clamp(1.0, 4.0);
    let half_h = (rect.height() * 0.5 - 2.0).max(1.0);
    let w = (rect.width() - 2.0).max(2.0);
    let step = w_px.max(2).min(span);
    let mut pts = Vec::with_capacity(step);
    for i in 0..step {
        let idx = (i * span) / step;
        let v = (view[idx.min(span - 1)] * gain).clamp(-1.0, 1.0);
        let px = rect.min.x + 1.0 + (i as f32 / (step - 1) as f32) * w;
        let py = mid_y - v * half_h;
        pts.push(Pos2::new(px, py));
    }
    let halo = mix(fg, pal.scope_bg, 0.72);
    p.add(egui::Shape::line(pts.clone(), Stroke::new(3.0_f32, halo)));
    p.add(egui::Shape::line(pts, Stroke::new(1.25_f32, fg)));
}

/// Draw the LED-segment spectrum analyzer with peak caps and optional Hz axis.
pub fn draw_spectrum_bars(
    p: &egui::Painter,
    rect: Rect,
    bars: &[f32; SPECTRUM_BARS],
    peaks: &[f32; SPECTRUM_BARS],
    labels: bool,
    pal: &Palette,
) {
    p.rect_filled(rect, 0.0, pal.scope_bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line_dim),
        egui::StrokeKind::Inside,
    );
    let axis_h = if labels { 14.0 } else { 0.0 };
    let inner = Rect::from_min_max(
        Pos2::new(rect.min.x + 3.0, rect.min.y + 3.0),
        Pos2::new(rect.max.x - 3.0, rect.max.y - 3.0 - axis_h),
    );
    if inner.height() < 6.0 || inner.width() < SPECTRUM_BARS as f32 {
        return;
    }
    let n = SPECTRUM_BARS as f32;
    let slot = inner.width() / n;
    let gap = if slot >= 6.0 { 2.0 } else { 1.0 };
    let bar_w = (slot - gap).max(1.0);
    let seg_h = if inner.height() >= 70.0 { 3.5 } else { 2.0 };
    let pitch = seg_h + 1.5;
    let segs = (inner.height() / pitch).floor().max(1.0) as usize;

    for b in 0..SPECTRUM_BARS {
        let bx = inner.min.x + b as f32 * slot;
        let lit = (bars[b].clamp(0.0, 1.0) * segs as f32).round() as usize;
        for s in 0..segs {
            let frac = s as f32 / segs as f32;
            let base = if frac > 0.86 {
                pal.lred
            } else if frac > 0.66 {
                pal.yellow
            } else {
                pal.lgreen
            };
            let col = if s < lit {
                base
            } else {
                mix(base, pal.scope_bg, 0.88)
            };
            let sy = inner.max.y - (s + 1) as f32 * pitch;
            p.rect_filled(
                Rect::from_min_size(Pos2::new(bx, sy), Vec2::new(bar_w, seg_h)),
                0.0,
                col,
            );
        }
        if peaks[b] > 0.02 {
            let ps = ((peaks[b].clamp(0.0, 1.0) * segs as f32).round() as usize).clamp(1, segs);
            let py = inner.max.y - ps as f32 * pitch;
            p.rect_filled(
                Rect::from_min_size(Pos2::new(bx, py), Vec2::new(bar_w, seg_h.min(2.0))),
                0.0,
                pal.white,
            );
        }
    }

    if labels {
        let lo = 30.0f32;
        let hi = 18_000.0f32;
        let ratio = (hi / lo).ln();
        let ly = inner.max.y + 7.0;
        for (hz, txt) in [
            (50.0f32, "50"),
            (100.0, "100"),
            (250.0, "250"),
            (500.0, "500"),
            (1000.0, "1K"),
            (2500.0, "2K5"),
            (5000.0, "5K"),
            (10000.0, "10K"),
        ] {
            let pos = (hz / lo).ln() / ratio;
            let cx = inner.min.x + pos * inner.width();
            p.line_segment(
                [
                    Pos2::new(cx, inner.max.y + 1.0),
                    Pos2::new(cx, inner.max.y + 3.0),
                ],
                Stroke::new(1.0_f32, pal.dgray),
            );
            let half_tw = txt.len() as f32 * 3.0;
            let lx = cx.clamp(
                inner.min.x + half_tw,
                (inner.max.x - half_tw).max(inner.min.x + half_tw),
            );
            p.text(
                Pos2::new(lx, ly + 1.0),
                Align2::CENTER_CENTER,
                txt,
                font_mono(9.0),
                pal.dgray,
            );
        }
    }
}

/// Draw a mini volume + pan envelope preview inside `rect`.
pub fn draw_env_preview(p: &egui::Painter, rect: Rect, ins: &Instrument, pal: &Palette) {
    p.rect_filled(rect, 0.0, pal.scope_bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line_dim),
        egui::StrokeKind::Inside,
    );
    // Quiet grid and midline so empty/disabled envelopes still read as a graph.
    for k in 1..4 {
        let x = rect.min.x + rect.width() * (k as f32 / 4.0);
        p.line_segment(
            [
                Pos2::new(x, rect.min.y + 1.0),
                Pos2::new(x, rect.max.y - 1.0),
            ],
            Stroke::new(1.0_f32, mix(pal.scope_bg, pal.panel_line, 0.22)),
        );
    }
    let mid_y = rect.center().y;
    p.line_segment(
        [
            Pos2::new(rect.min.x + 1.0, mid_y),
            Pos2::new(rect.max.x - 1.0, mid_y),
        ],
        Stroke::new(1.0_f32, mix(pal.scope_bg, pal.panel_line, 0.28)),
    );
    let max_tick = env_graph_ticks(ins);
    let draw_one = |env: &Envelope, color: Color32| {
        if env.points.is_empty() {
            return;
        }
        let c = if env.enabled() { color } else { pal.dgray };
        let pts: Vec<Pos2> = env
            .points
            .iter()
            .map(|&(tx, val)| {
                let (px, py) = env_point_px(
                    max_tick,
                    rect.min.x.round() as i32,
                    rect.min.y.round() as i32,
                    rect.width().round().max(1.0) as i32,
                    rect.height().round().max(1.0) as i32,
                    tx as i32,
                    val as i32,
                );
                Pos2::new(px as f32, py as f32)
            })
            .collect();
        if env.enabled() && pts.len() >= 2 {
            fill_curve_strip(p, &pts, rect.max.y - 1.0, c, 28);
        }
        if pts.len() >= 2 {
            p.add(egui::Shape::line(pts.clone(), Stroke::new(1.2_f32, c)));
        }
        for pt in pts {
            p.rect_filled(Rect::from_center_size(pt, Vec2::splat(3.0)), 0.0, c);
        }
    };
    draw_one(&ins.vol_env, pal.lgreen);
    draw_one(&ins.pan_env, pal.yellow);
}

/// Fill the area between a polyline and a baseline with a non-overlapping
/// triangle-strip mesh (safe for concave curves and translucent colours).
fn fill_curve_strip(p: &egui::Painter, pts: &[Pos2], baseline_y: f32, color: Color32, alpha: u8) {
    if pts.len() < 2 || alpha == 0 {
        return;
    }
    let fc = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
    let mut mesh = egui::epaint::Mesh::default();
    let vertex = |pos: Pos2| egui::epaint::Vertex {
        pos,
        uv: egui::epaint::WHITE_UV,
        color: fc,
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
    if !mesh.indices.is_empty() {
        p.add(egui::Shape::mesh(mesh));
    }
}

fn model_wave_short(params: &SoundParams) -> &'static str {
    match params.model {
        SoundModel::Synth => match params.waveform {
            0 => "SIN",
            1 => "TRI",
            2 => "SAW",
            3 => "SQR",
            _ => "PLS",
        },
        SoundModel::Acid => {
            if params.acid.waveform == 0 {
                "SAW"
            } else {
                "SQR"
            }
        }
        _ => "",
    }
}

/// Compact adaptive preview of the selected layer's generator model. Mirrors
/// the Sound Lab graph, scaled down for the deck's INSTRUMENT display well.
pub fn draw_model_preview(
    p: &egui::Painter,
    rect: Rect,
    params: &SoundParams,
    accent: Color32,
    pal: &Palette,
    sc: f32,
) {
    let cp = &p.with_clip_rect(rect);
    cp.rect_filled(rect, 0.0, pal.scope_bg);
    cp.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line_dim),
        egui::StrokeKind::Inside,
    );
    if rect.width() < 24.0 || rect.height() < 20.0 {
        return;
    }
    let label_h = (10.0 * sc).clamp(9.0, 12.0);
    let inner = Rect::from_min_max(
        Pos2::new(rect.min.x + 2.0, rect.min.y + label_h),
        Pos2::new(rect.max.x - 2.0, rect.max.y - 2.0),
    );
    if inner.width() < 4.0 || inner.height() < 4.0 {
        return;
    }
    let pt = |t: f32, y: f32| {
        Pos2::new(
            inner.min.x + t.clamp(0.0, 1.0) * inner.width(),
            inner.max.y - y.clamp(0.0, 1.0) * inner.height(),
        )
    };
    let n = 56usize;
    let tau = std::f32::consts::TAU;
    let draw = |pts: &[Pos2], col: Color32, fill: u8| {
        if pts.len() < 2 {
            return;
        }
        if fill > 0 {
            fill_curve_strip(cp, pts, inner.max.y, col, fill);
        }
        cp.add(egui::Shape::line(pts.to_vec(), Stroke::new(1.15_f32, col)));
    };

    let (label, detail) = match params.model {
        SoundModel::Synth if params.looped => {
            let loop_n = n;
            let mut raw = Vec::with_capacity(loop_n + 1);
            for i in 0..=loop_n {
                let t = i as f32 / loop_n as f32;
                let phase = t * tau * 2.0;
                let main = crate::synth::wave_value(
                    params.waveform,
                    phase,
                    params.brightness,
                    params.pulse_width,
                );
                let sub = (phase * 0.5).sin() * (params.sub_mix as f32 / 64.0) * 0.8;
                raw.push(main + sub);
            }
            let peak = raw.iter().fold(0.0f32, |a, &v| a.max(v.abs())).max(1e-6);
            let pts: Vec<Pos2> = raw
                .iter()
                .enumerate()
                .map(|(i, &v)| {
                    pt(
                        i as f32 / loop_n as f32,
                        0.5 + (v / peak * 0.44).clamp(-0.46, 0.46),
                    )
                })
                .collect();
            draw(&pts, accent, 34);
            (
                "SYNTH".to_string(),
                format!(
                    "{} H{} SUB{}",
                    model_wave_short(params),
                    params.brightness,
                    params.sub_mix
                ),
            )
        }
        SoundModel::Synth => {
            let ms = params.synth_length_ms.max(40) as f32;
            let atk = (params.attack_ms as f32 / ms).clamp(0.0, 0.85);
            let dec = params.decay_pct as f32 / 100.0;
            let pt_ms = params.pitch_time_ms.max(1) as f32;
            let mut amp = Vec::with_capacity(n + 1);
            let mut pit = Vec::with_capacity(n + 1);
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let a = if atk <= 0.001 {
                    1.0
                } else {
                    (t / atk).min(1.0)
                };
                amp.push(pt(t, a * (1.0 - dec * t).max(0.0)));
                let k = (-(t * ms) / pt_ms).exp();
                let st = params.pitch_end as f32
                    + (params.pitch_start as f32 - params.pitch_end as f32) * k;
                pit.push(pt(t, 0.5 + (st / 48.0).clamp(-0.48, 0.48)));
            }
            draw(&pit, pal.yellow, 0);
            draw(&amp, accent, 34);
            (
                "SYNTH".to_string(),
                format!("{} {}ms", model_wave_short(params), params.synth_length_ms),
            )
        }
        SoundModel::Drum => {
            let ms = params.drum_length_ms.max(30) as f32;
            let bd = params.drum_body_decay.max(1) as f32;
            let nd = params.noise_decay.max(1) as f32;
            let pd = params.drum_pitch_decay.max(1) as f32;
            let nm = (params.noise_mix as f32 / 100.0).clamp(0.0, 1.0);
            let mut body = Vec::with_capacity(n + 1);
            let mut noise = Vec::with_capacity(n + 1);
            let mut pitch = Vec::with_capacity(n + 1);
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let tm = t * ms;
                body.push(pt(t, (-tm / bd).exp()));
                noise.push(pt(t, (-tm / nd).exp() * nm));
                pitch.push(pt(t, (-tm / pd).exp() * 0.9 + 0.05));
            }
            draw(&noise, pal.lmagenta, 20);
            draw(&pitch, pal.yellow, 0);
            draw(&body, accent, 34);
            (
                "DRUM".to_string(),
                format!("N{}% B{}", params.noise_mix, params.drum_body_decay),
            )
        }
        SoundModel::Fx => {
            let rising = params.fx_end_hz >= params.fx_start_hz;
            let fo = params.fx_filter as f32 / 100.0;
            let mut env = Vec::with_capacity(n + 1);
            let mut flt = Vec::with_capacity(n + 1);
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let e = if rising {
                    t.powf(1.2)
                } else {
                    (1.0 - t).powf(1.4)
                };
                env.push(pt(t, e * (t / 0.03).min(1.0)));
                let motion = if rising { t } else { 1.0 - t };
                flt.push(pt(t, 0.1 + 0.85 * fo * motion));
            }
            draw(&flt, pal.yellow, 0);
            draw(&env, accent, 34);
            (
                "FX".to_string(),
                format!("{}>{}Hz", params.fx_start_hz, params.fx_end_hz),
            )
        }
        SoundModel::Sid => {
            let s = &params.sid;
            let a = (s.attack as f32 / 15.0) * 0.25 + 0.02;
            let d = (s.decay as f32 / 15.0) * 0.25 + 0.04;
            let sus = s.sustain as f32 / 15.0;
            let r = (s.release as f32 / 15.0) * 0.22 + 0.04;
            let hold = (1.0 - (a + d + r)).max(0.12);
            let env = [
                pt(0.0, 0.0),
                pt(a, 1.0),
                pt(a + d, sus),
                pt(a + d + hold, sus),
                pt(1.0, 0.0),
            ];
            let cut = s.cutoff as f32 / 2047.0;
            let res = s.resonance as f32 / 15.0;
            let mut fr = Vec::with_capacity(n + 1);
            for i in 0..=n {
                let x = i as f32 / n as f32;
                let diff = x - cut;
                let peak = (-((diff * 9.0).powi(2))).exp() * res * 0.35;
                let y = if diff <= 0.0 {
                    0.55
                } else {
                    (0.55 - diff * 1.4).max(0.04)
                };
                fr.push(pt(x, (y + peak).clamp(0.0, 0.96)));
            }
            draw(&fr, pal.yellow, 0);
            draw(&env, accent, 34);
            (
                "SID".to_string(),
                format!(
                    "{}{} C{}",
                    if s.model == 0 { "6581" } else { "8580" },
                    if s.clock == 0 { "P" } else { "N" },
                    s.cutoff
                ),
            )
        }
        SoundModel::Acid => {
            let a = &params.acid;
            let atk = (a.filter_attack as f32 / 100.0) * 0.14 + 0.01;
            let dec = (a.decay as f32 / 100.0) * 0.65 + 0.08;
            let cut = a.cutoff as f32 / 100.0;
            let res = a.resonance as f32 / 100.0;
            let env_m = a.env_mod as f32 / 100.0;
            let mut fenv = Vec::with_capacity(n + 1);
            let mut resp = Vec::with_capacity(n + 1);
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let e = if t < atk {
                    t / atk
                } else {
                    (-(t - atk) / dec).exp()
                };
                fenv.push(pt(t, (cut * 0.45 + e * env_m * 0.55).clamp(0.02, 0.98)));
                let diff = t - cut;
                let peak = (-((diff * 10.0).powi(2))).exp() * res * 0.42;
                let base = if diff <= 0.0 {
                    0.5
                } else {
                    (0.5 - diff * 1.8).max(0.03)
                };
                resp.push(pt(t, (base + peak).clamp(0.0, 0.96)));
            }
            draw(&resp, pal.yellow, 0);
            draw(&fenv, accent, 34);
            (
                "LOOM3".to_string(),
                format!(
                    "{} C{} R{}",
                    model_wave_short(params),
                    a.cutoff,
                    a.resonance
                ),
            )
        }
        SoundModel::Studio => {
            let st = &params.studio;
            let cut = st.cutoff as f32 / 100.0;
            let res = st.resonance as f32 / 100.0;
            let mut resp = Vec::with_capacity(n + 1);
            for i in 0..=n {
                let x = i as f32 / n as f32;
                let diff = x - cut;
                let q_peak = (-((diff * 10.0).powi(2))).exp() * res * 0.38;
                let base = match st.filter_mode {
                    0 => {
                        if diff <= 0.0 {
                            0.62
                        } else {
                            (0.62 - diff * 1.9).max(0.04)
                        }
                    }
                    1 => (-(diff * 6.5).powi(2)).exp() * 0.72 + 0.04,
                    2 => {
                        if diff >= 0.0 {
                            0.62
                        } else {
                            (0.62 + diff * 1.9).max(0.04)
                        }
                    }
                    _ => 0.62 - (-(diff * 9.0).powi(2)).exp() * 0.56,
                };
                resp.push(pt(x, (base + q_peak).clamp(0.02, 0.96)));
            }
            let a = (st.amp_attack as f32 / 100.0) * 0.24 + 0.015;
            let d = (st.amp_decay as f32 / 100.0) * 0.24 + 0.04;
            let sus = st.amp_sustain as f32 / 100.0;
            let r = (st.amp_release as f32 / 100.0) * 0.22 + 0.04;
            let hold = (1.0 - (a + d + r)).max(0.14);
            let env = [
                pt(0.0, 0.0),
                pt(a, 0.92),
                pt(a + d, sus * 0.92),
                pt(a + d + hold, sus * 0.92),
                pt(1.0, 0.0),
            ];
            draw(&env, accent, 30);
            draw(&resp, pal.yellow, 0);
            (
                "STUDIO".to_string(),
                format!("U{} C{} R{}", st.unison, st.cutoff, st.resonance),
            )
        }
    };
    let lf = font_mono((7.4 * sc).clamp(6.8, 8.8));
    let tx = rect.min.x + 4.0;
    let ty = rect.min.y + 2.0;
    cp.text(
        Pos2::new(tx, ty),
        Align2::LEFT_TOP,
        &label,
        lf.clone(),
        accent,
    );
    let label_w = label.chars().count() as f32 * (7.4 * sc).clamp(6.8, 8.8) * 0.62;
    if tx + label_w + 16.0 < rect.max.x {
        let clip = Rect::from_min_max(
            Pos2::new(tx + label_w + 4.0, rect.min.y),
            Pos2::new(rect.max.x - 2.0, rect.min.y + label_h),
        );
        cp.with_clip_rect(clip).text(
            Pos2::new(clip.min.x, ty),
            Align2::LEFT_TOP,
            detail,
            lf.clone(),
            mix(pal.lgray, pal.scope_bg, 0.15),
        );
    }
}

/// Compact amplitude-contour fallback for an audio layer without envelopes.
pub fn draw_amp_contour_preview(
    p: &egui::Painter,
    rect: Rect,
    smp: &Sample,
    pal: &Palette,
    sc: f32,
) {
    let cp = &p.with_clip_rect(rect);
    cp.rect_filled(rect, 0.0, pal.scope_bg);
    cp.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line_dim),
        egui::StrokeKind::Inside,
    );
    let len = smp.frames();
    if len == 0 || rect.width() < 24.0 || rect.height() < 20.0 {
        return;
    }
    let label_h = (10.0 * sc).clamp(9.0, 12.0);
    let inner = Rect::from_min_max(
        Pos2::new(rect.min.x + 2.0, rect.min.y + label_h),
        Pos2::new(rect.max.x - 2.0, rect.max.y - 2.0),
    );
    let cols = inner.width().floor().max(2.0) as usize;
    let raw = smp.data.raw();
    let ch = smp.channels();
    let mut rms = Vec::with_capacity(cols);
    for px in 0..cols {
        let start = px * len / cols;
        let end = ((px + 1) * len / cols).max(start + 1).min(len);
        let mut sum = 0.0f64;
        let mut count = 0usize;
        for i in start..end {
            for c in 0..ch {
                if let Some(&v) = raw.get(i * ch + c) {
                    if v.is_finite() {
                        sum += (v as f64) * (v as f64);
                        count += 1;
                    }
                }
            }
        }
        rms.push(if count > 0 {
            (sum / count as f64).sqrt() as f32
        } else {
            0.0
        });
    }
    let peak = rms.iter().fold(0.0f32, |a, &v| a.max(v)).max(1e-6);
    let pts: Vec<Pos2> = rms
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let t = (i as f32 + 0.5) / cols as f32;
            let y = (v / peak * 0.94).clamp(0.0, 0.96);
            Pos2::new(
                inner.min.x + t * inner.width(),
                inner.max.y - y * inner.height(),
            )
        })
        .collect();
    fill_curve_strip(cp, &pts, inner.max.y, pal.lcyan, 32);
    cp.add(egui::Shape::line(pts, Stroke::new(1.15_f32, pal.lcyan)));
    let lf = font_mono((7.4 * sc).clamp(6.8, 8.8));
    cp.text(
        Pos2::new(rect.min.x + 4.0, rect.min.y + 2.0),
        Align2::LEFT_TOP,
        "AMP",
        lf.clone(),
        pal.lcyan,
    );
    let detail = if smp.has_valid_loop() {
        if smp.is_stereo() {
            "ST LOOP"
        } else {
            "MO LOOP"
        }
    } else if smp.is_stereo() {
        "STEREO"
    } else {
        "MONO"
    };
    cp.text(
        Pos2::new(rect.min.x + 34.0, rect.min.y + 2.0),
        Align2::LEFT_TOP,
        detail,
        lf,
        mix(pal.lgray, pal.scope_bg, 0.15),
    );
}

/// Waveform well for the deck instrument panel: PCM min/max plus loop-region
/// shading/markers, stereo lane labels, model badge and live preview playhead.
#[allow(clippy::too_many_arguments)]
pub fn draw_instrument_waveform_preview(
    p: &egui::Painter,
    rect: Rect,
    smp: &Sample,
    badge: (&str, Color32),
    play_frame: Option<usize>,
    pal: &Palette,
    sc: f32,
) {
    let len = smp.frames();
    let pf = play_frame.filter(|&f| f <= len);
    draw_waveform_pcm(
        p, rect, &smp.data, 0, len, pal.lcyan, pal.yellow, None, pf, pal,
    );
    let inner = rect.shrink(1.0);
    if len > 0 && smp.has_valid_loop() {
        let x0 = inner.min.x + (smp.loop_start as f32 / len as f32).clamp(0.0, 1.0) * inner.width();
        let x1 = inner.min.x + (smp.loop_end() as f32 / len as f32).clamp(0.0, 1.0) * inner.width();
        let (a, b) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
        if b > a {
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(a, inner.min.y),
                    Pos2::new(b.max(a + 1.0), inner.max.y),
                ),
                0.0,
                Color32::from_rgba_unmultiplied(pal.lblue.r(), pal.lblue.g(), pal.lblue.b(), 18),
            );
            for x in [a, b] {
                let mut yy = inner.min.y;
                while yy < inner.max.y {
                    let ye = (yy + 3.0).min(inner.max.y);
                    p.line_segment(
                        [Pos2::new(x, yy), Pos2::new(x, ye)],
                        Stroke::new(1.0_f32, pal.lblue),
                    );
                    yy += 6.0;
                }
            }
        }
    }
    let lf = font_mono((7.2 * sc).clamp(6.6, 8.4));
    if smp.is_stereo() {
        let mid = inner.center().y;
        p.text(
            Pos2::new(inner.max.x - 6.0, inner.min.y + 8.0),
            Align2::CENTER_CENTER,
            "L",
            lf.clone(),
            pal.lcyan,
        );
        p.text(
            Pos2::new(inner.max.x - 6.0, mid + 8.0),
            Align2::CENTER_CENTER,
            "R",
            lf,
            mix(pal.lcyan, pal.lblue, 0.35),
        );
    }
    let (txt, col) = badge;
    if !txt.is_empty() {
        let bw = (txt.chars().count() as f32 * 4.6 + 6.0).max(14.0);
        let br = Rect::from_min_size(
            Pos2::new(rect.min.x + 4.0, rect.min.y + 4.0),
            Vec2::new(bw, 11.0),
        );
        p.rect_filled(br, 0.0, mix(pal.scope_bg, col, 0.24));
        p.rect_stroke(br, 0.0, Stroke::new(1.0_f32, col), egui::StrokeKind::Inside);
        p.text(br.center(), Align2::CENTER_CENTER, txt, font_mono(7.0), col);
    }
}

/// Full-screen transparent backdrop placed behind foreground popup menus to
/// block clicks/drags/scrolls underneath and return `true` on outside click.
pub fn popup_backdrop(ctx: &egui::Context, id: &str) -> bool {
    let win = ctx.viewport_rect();
    let mut dismissed = false;
    egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Middle)
        .fixed_pos(win.min)
        .show(ctx, |ui| {
            let (br, resp) = ui.allocate_exact_size(win.size(), Sense::click_and_drag());
            ui.painter()
                .rect_filled(br, 0.0, Color32::from_rgba_unmultiplied(0, 0, 8, 72));
            if resp.clicked() || resp.secondary_clicked() {
                dismissed = true;
            }
            if resp.hovered() {
                // Absorb wheel scroll so background lists/waveforms do not scroll.
                ui.input_mut(|i| {
                    i.smooth_scroll_delta = Vec2::ZERO;
                });
            }
        });
    dismissed
}

/// Draw a sharp classic popup menu header and container in the foreground layer.
pub fn popup_menu(
    ctx: &egui::Context,
    id: &str,
    pos: Pos2,
    width: f32,
    title: &str,
    right_info: Option<&str>,
    pal: &Palette,
    sc: f32,
    add_contents: impl FnOnce(&mut Ui),
) {
    let hdr_h = (18.0 * sc).round();
    let _ = egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            ui.set_width(width);
            let frame = egui::Frame::NONE
                .fill(pal.scope_bg)
                .stroke(Stroke::new(1.0_f32, pal.yellow))
                .shadow(egui::epaint::Shadow {
                    offset: [4, 4],
                    blur: 0,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 155),
                })
                .inner_margin(egui::Margin::same(1));
            frame.show(ui, |ui| {
                let (hdr, _) =
                    ui.allocate_exact_size(Vec2::new(width - 2.0, hdr_h), Sense::hover());
                let hp = ui.painter();
                hp.rect_filled(hdr, 0.0, pal.panel_head);
                hp.text(
                    Pos2::new(hdr.min.x + 6.0, hdr.center().y),
                    Align2::LEFT_CENTER,
                    title,
                    font_ui_bold((11.0 * sc).clamp(9.5, 13.5)),
                    pal.yellow,
                );
                if let Some(info) = right_info {
                    hp.text(
                        Pos2::new(hdr.max.x - 6.0, hdr.center().y),
                        Align2::RIGHT_CENTER,
                        info,
                        font_ui((10.0 * sc).clamp(8.5, 12.0)),
                        pal.lcyan,
                    );
                }
                add_contents(ui);
            });
        });
}

/// Outcome returned by [`rotary_knob_ex`] so callers can record one undo
/// entry per drag session instead of spamming every frame.
#[derive(Clone, Copy, Debug)]
pub struct KnobEvent {
    pub value: Option<i32>,
    pub drag_started: bool,
    pub drag_stopped: bool,
    pub wheel_changed: bool,
    pub clicked: bool,
    pub hovered: bool,
    pub center: Pos2,
    pub radius: f32,
}

impl Default for KnobEvent {
    fn default() -> Self {
        Self {
            value: None,
            drag_started: false,
            drag_stopped: false,
            wheel_changed: false,
            clicked: false,
            hovered: false,
            center: Pos2::ZERO,
            radius: 0.0,
        }
    }
}

/// Precision hardware-inspired vector rotary knob with glowing LED arc ticks,
/// brushed inner cap, indicator needle, and recessed mono readout pill.
///
/// Returns `Some(new_value)` while dragged, scrolled, or double-clicked to reset.
#[allow(clippy::too_many_arguments)]
pub fn rotary_knob(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    readout: &str,
    value: i32,
    min: i32,
    max: i32,
    accent: Color32,
    radius: f32,
    pal: &Palette,
    sc: f32,
    default_value: Option<i32>,
) -> Option<i32> {
    rotary_knob_ex(
        ui,
        id,
        label,
        readout,
        value,
        min,
        max,
        accent,
        radius,
        pal,
        sc,
        default_value,
        false,
    )
    .value
}

/// Outer cell size (label, knob body, value pill) of a [`rotary_knob_ex`] drawn
/// with the same `radius`/`sc`, so neighbouring layout can pack against it.
pub fn rotary_knob_box_size(radius: f32, sc: f32) -> Vec2 {
    let label_h = (13.0 * sc).round();
    let pill_h = (16.0 * sc).round();
    Vec2::new(
        ((radius * 2.0 + 22.0 * sc).max(58.0 * sc)).round(),
        (label_h + radius * 2.0 + 16.0 * sc + pill_h).round(),
    )
}

/// Extended rotary knob exposing drag lifecycle (`drag_started`/`drag_stopped`),
/// keyboard selection corner highlight, accumulated wheel scroll, and `Esc` cancel.
#[allow(clippy::too_many_arguments)]
pub fn rotary_knob_ex(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    readout: &str,
    value: i32,
    min: i32,
    max: i32,
    accent: Color32,
    radius: f32,
    pal: &Palette,
    sc: f32,
    default_value: Option<i32>,
    selected: bool,
) -> KnobEvent {
    let mut ev = KnobEvent::default();
    let span = (max - min).max(1) as f32;
    let frac = ((value - min) as f32 / span).clamp(0.0, 1.0);
    let box_size = rotary_knob_box_size(radius, sc);
    let (box_w, box_h) = (box_size.x, box_size.y);
    let label_h = (13.0 * sc).round();
    let pill_h = (16.0 * sc).round();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(box_w, box_h), Sense::click_and_drag());
    let p = ui.painter();

    let center = Pos2::new(rect.center().x, rect.min.y + label_h + radius + 6.0 * sc);
    let active = resp.dragged();
    let hovered = resp.hovered();
    ev.clicked = resp.clicked();
    ev.drag_started = resp.drag_started();
    ev.drag_stopped = resp.drag_stopped();
    ev.hovered = hovered;
    ev.center = center;
    ev.radius = radius;

    if selected {
        let b = rect.shrink(1.0);
        let c_len = 5.0 * sc;
        let st = Stroke::new(1.2_f32, pal.yellow);
        for (px, py, dx, dy) in [
            (b.min.x, b.min.y, c_len, c_len),
            (b.max.x, b.min.y, -c_len, c_len),
            (b.min.x, b.max.y, c_len, -c_len),
            (b.max.x, b.max.y, -c_len, -c_len),
        ] {
            p.line_segment([Pos2::new(px, py), Pos2::new(px + dx, py)], st);
            p.line_segment([Pos2::new(px, py), Pos2::new(px, py + dy)], st);
        }
    }

    // Label above knob
    p.text(
        Pos2::new(center.x, rect.min.y + label_h * 0.5),
        Align2::CENTER_CENTER,
        label,
        font_ui_bold((9.5 * sc).clamp(8.0, 12.0)),
        if active || selected {
            pal.yellow
        } else if hovered {
            pal.white
        } else {
            pal.lgray
        },
    );

    // Subtle outer drop shadow & recessed ring
    p.circle_filled(Pos2::new(center.x, center.y + 1.5), radius + 3.0, pal.black);
    p.circle_filled(center, radius + 2.0, mix(pal.scope_bg, pal.black, 0.35));

    // LED arc ticks (270° sweep starting bottom-left)
    let start_a = std::f32::consts::PI * 0.75;
    let sweep = std::f32::consts::PI * 1.5;
    let ticks = 19usize;
    let tick_r = radius + 6.0 * sc;
    for i in 0..ticks {
        let f0 = i as f32 / (ticks - 1) as f32;
        let a = start_a + f0 * sweep;
        let pos = Pos2::new(center.x + a.cos() * tick_r, center.y + a.sin() * tick_r);
        if f0 <= frac + 0.001 {
            p.circle_filled(pos, (2.6 * sc).max(2.0), mix(accent, pal.scope_bg, 0.55));
            p.circle_filled(
                pos,
                (1.5 * sc).max(1.2),
                if active { pal.yellow } else { accent },
            );
        } else {
            p.circle_filled(
                pos,
                (1.25 * sc).max(1.0),
                mix(pal.panel_line, pal.scope_bg, 0.5),
            );
        }
    }

    // Metallic body + top specular rim highlight
    let body_fill = mix(pal.panel_bg2, pal.black, 0.35);
    p.circle_filled(center, radius, body_fill);
    p.circle_stroke(
        center,
        radius,
        Stroke::new(
            1.4_f32,
            if active || selected {
                pal.yellow
            } else if hovered {
                pal.white
            } else {
                mix(pal.panel_line, pal.white, 0.22)
            },
        ),
    );
    let cap_r = (radius * 0.72).max(4.0);
    p.circle_filled(center, cap_r, mix(pal.panel_bg, pal.panel_head, 0.3));
    p.circle_stroke(
        center,
        cap_r,
        Stroke::new(1.0_f32, mix(pal.panel_line_dim, pal.white, 0.14)),
    );

    let ang = start_a + frac * sweep;
    let tip = Pos2::new(
        center.x + ang.cos() * (radius - 2.0),
        center.y + ang.sin() * (radius - 2.0),
    );
    let inner = Pos2::new(
        center.x + ang.cos() * (cap_r * 0.32),
        center.y + ang.sin() * (cap_r * 0.32),
    );
    p.line_segment(
        [inner, tip],
        Stroke::new(3.5_f32, mix(accent, pal.scope_bg, 0.6)),
    );
    p.line_segment(
        [inner, tip],
        Stroke::new(1.8_f32, if active { pal.white } else { accent }),
    );
    p.circle_filled(tip, 1.5, pal.white);

    let pill_w = (box_w - 8.0 * sc).max(38.0);
    let pill_rect = Rect::from_center_size(
        Pos2::new(center.x, rect.max.y - pill_h * 0.5 - 1.0),
        Vec2::new(pill_w, pill_h),
    );
    p.rect_filled(pill_rect, 0.0, pal.scope_bg);
    p.rect_stroke(
        pill_rect,
        0.0,
        Stroke::new(
            1.0_f32,
            if active || selected {
                pal.yellow
            } else if hovered {
                accent
            } else {
                pal.panel_line_dim
            },
        ),
        egui::StrokeKind::Inside,
    );
    p.text(
        pill_rect.center(),
        Align2::CENTER_CENTER,
        readout,
        font_mono((9.0 * sc).clamp(7.5, 11.5)),
        if active || selected {
            pal.yellow
        } else {
            accent
        },
    );

    let drag_orig_key = egui::Id::unique(("lt_knob_orig", &id));
    let drag_acc_key = egui::Id::unique(("lt_knob_acc", &id));
    if hovered || active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    if ev.drag_started {
        ui.ctx().data_mut(|d| {
            d.insert_temp(drag_orig_key, value);
            d.insert_temp(drag_acc_key, value as f32);
        });
    }
    if active && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        if let Some(orig) = ui.ctx().data(|d| d.get_temp::<i32>(drag_orig_key)) {
            if orig != value {
                ev.value = Some(orig);
            }
        }
        return ev;
    }
    if let Some(def) = default_value {
        if resp.double_clicked() && def != value {
            ev.value = Some(def);
            ev.wheel_changed = true;
            return ev;
        }
    }
    if resp.hovered() {
        let (sy, fine) = ui.input(|i| (i.smooth_scroll_delta.y, i.modifiers.shift));
        let steps = scroll_wheel_steps(ui, ("knob_wheel", &id), sy);
        if steps != 0 {
            let step = if fine {
                1
            } else {
                ((span / 48.0).round() as i32).max(1)
            };
            let next = (value + steps * step).clamp(min, max);
            if next != value {
                ev.value = Some(next);
                ev.wheel_changed = true;
                return ev;
            }
        }
    }
    if resp.dragged() {
        let dy = -resp.drag_delta().y;
        if dy.abs() > 0.01 {
            let fine = ui.input(|i| i.modifiers.shift);
            let sens = if fine { 0.0025 } else { 0.0085 };
            let prev_acc = ui
                .ctx()
                .data(|d| d.get_temp::<f32>(drag_acc_key))
                .unwrap_or(value as f32);
            let next_acc = (prev_acc + dy * sens * span).clamp(min as f32, max as f32);
            ui.ctx().data_mut(|d| d.insert_temp(drag_acc_key, next_acc));
            let next = next_acc.round().clamp(min as f32, max as f32) as i32;
            if next != value {
                ev.value = Some(next);
            }
        }
    }
    ev
}

/// Crisp vector downward triangle (replaces missing Unicode `▾`/`▼` glyphs).
#[inline]
pub fn draw_triangle_down(p: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let hw = size * 0.52;
    let hh = size * 0.36;
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x - hw, center.y - hh),
            Pos2::new(center.x + hw, center.y - hh),
            Pos2::new(center.x, center.y + hh),
        ],
        color,
        Stroke::NONE,
    ));
}

/// Crisp vector upward triangle (replaces missing Unicode `▴`/`▲` glyphs).
#[inline]
pub fn draw_triangle_up(p: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let hw = size * 0.52;
    let hh = size * 0.36;
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y - hh),
            Pos2::new(center.x + hw, center.y + hh),
            Pos2::new(center.x - hw, center.y + hh),
        ],
        color,
        Stroke::NONE,
    ));
}

/// Crisp vector right-pointing triangle (replaces missing Unicode `▸` glyph).
#[inline]
pub fn draw_triangle_right(p: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let hh = size * 0.52;
    let hw = size * 0.36;
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x - hw, center.y - hh),
            Pos2::new(center.x + hw, center.y),
            Pos2::new(center.x - hw, center.y + hh),
        ],
        color,
        Stroke::NONE,
    ));
}

/// Crisp vector checkmark (replaces missing Unicode `✓` glyph).
#[inline]
pub fn draw_checkmark(p: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let s = size * 0.5;
    p.add(egui::Shape::line(
        vec![
            Pos2::new(center.x - s * 0.85, center.y + s * 0.05),
            Pos2::new(center.x - s * 0.2, center.y + s * 0.7),
            Pos2::new(center.x + s * 0.9, center.y - s * 0.6),
        ],
        Stroke::new((size * 0.20).clamp(1.3, 2.2), color),
    ));
}

/// Crisp 6-spoke vector star for override markers (ASCII `*` is hairline-faint in ProFont Bold).
#[inline]
pub fn draw_override_star(p: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let r = (size * 0.5).max(2.0);
    let sw = (size * 0.22).clamp(1.2, 1.6);
    for (dx, dy) in [(1.0_f32, 0.0_f32), (0.5, 0.8660254), (-0.5, 0.8660254)] {
        p.line_segment(
            [
                Pos2::new(center.x - dx * r, center.y - dy * r),
                Pos2::new(center.x + dx * r, center.y + dy * r),
            ],
            Stroke::new(sw, color),
        );
    }
}

/// Semantic button hierarchy variants for consistent visual weight across the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtnKind {
    Primary,
    Secondary,
    Danger,
    ToggleOn,
    Ghost,
}

/// Sharp hardware-style button styled by semantic [`BtnKind`].
#[allow(clippy::too_many_arguments)]
pub fn styled_button(
    ui: &mut Ui,
    label: &str,
    kind: BtnKind,
    pal: &Palette,
    size: Vec2,
    font_size: f32,
) -> Response {
    let (active, fg, bg_override) = match kind {
        BtnKind::Primary => (true, pal.white, Some(mix(pal.select_bg, pal.lblue, 0.35))),
        BtnKind::Secondary => (false, pal.lgray, None),
        BtnKind::Danger => (false, pal.lred, Some(mix(pal.scope_bg, pal.red, 0.24))),
        BtnKind::ToggleOn => (true, pal.yellow, Some(mix(pal.scope_bg, pal.yellow, 0.18))),
        BtnKind::Ghost => (false, pal.text_muted(), Some(pal.panel_bg)),
    };
    bevel_button(
        ui,
        label,
        pal,
        active,
        Some(fg),
        bg_override,
        size,
        font_size,
    )
}

/// Geometric vector icons replacing ASCII placeholders (`>`, `||`, `[]`, `x`, `*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VectorIcon {
    Play,
    PlaySong,
    Pause,
    Stop,
    Record,
    Folder,
    BookmarkStar,
    BookmarkStarFilled,
    Lock,
    MuteSpeaker,
    SoloStar,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    ChevronDown,
    Close,
    Search,
    EditPencil,
    PanelTop,
    PanelRight,
}

/// Draw a crisp geometric [`VectorIcon`] centered at `center` within `size`.
pub fn draw_icon(p: &egui::Painter, center: Pos2, size: f32, icon: VectorIcon, color: Color32) {
    let r = size * 0.44;
    let sw = (size * 0.13).clamp(1.1, 1.8);
    let st = Stroke::new(sw, color);
    match icon {
        VectorIcon::Play => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(center.x - r * 0.65, center.y - r * 0.85),
                    Pos2::new(center.x + r * 0.85, center.y),
                    Pos2::new(center.x - r * 0.65, center.y + r * 0.85),
                ],
                color,
                Stroke::NONE,
            ));
        }
        VectorIcon::PlaySong => {
            // Bar + play triangle (song start)
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(center.x - r * 0.9, center.y - r * 0.8),
                    Pos2::new(center.x - r * 0.55, center.y + r * 0.8),
                ),
                0.0,
                color,
            );
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(center.x - r * 0.25, center.y - r * 0.8),
                    Pos2::new(center.x + r * 0.95, center.y),
                    Pos2::new(center.x - r * 0.25, center.y + r * 0.8),
                ],
                color,
                Stroke::NONE,
            ));
        }
        VectorIcon::Pause => {
            let bw = (r * 0.44).max(2.0);
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(center.x - r * 0.65, center.y - r * 0.78),
                    Pos2::new(center.x - r * 0.65 + bw, center.y + r * 0.78),
                ),
                0.0,
                color,
            );
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(center.x + r * 0.65 - bw, center.y - r * 0.78),
                    Pos2::new(center.x + r * 0.65, center.y + r * 0.78),
                ),
                0.0,
                color,
            );
        }
        VectorIcon::Stop => {
            p.rect_filled(
                Rect::from_center_size(center, Vec2::splat(r * 1.45)),
                0.0,
                color,
            );
        }
        VectorIcon::Record => {
            p.circle_filled(center, r * 0.72, color);
        }
        VectorIcon::Folder => {
            // Crisp folder tab + body
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(center.x - r, center.y - r * 0.75),
                    Pos2::new(center.x - r * 0.1, center.y - r * 0.35),
                ),
                0.0,
                color,
            );
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(center.x - r, center.y - r * 0.4),
                    Pos2::new(center.x + r, center.y + r * 0.72),
                ),
                0.0,
                color,
            );
        }
        VectorIcon::BookmarkStar | VectorIcon::BookmarkStarFilled => {
            let mut pts = Vec::with_capacity(10);
            for i in 0..10 {
                let rad = if i % 2 == 0 { r * 0.95 } else { r * 0.42 };
                let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * (std::f32::consts::PI / 5.0);
                pts.push(Pos2::new(
                    center.x + ang.cos() * rad,
                    center.y + ang.sin() * rad,
                ));
            }
            if icon == VectorIcon::BookmarkStarFilled {
                p.add(egui::Shape::convex_polygon(
                    pts[..5].to_vec(),
                    color,
                    Stroke::NONE,
                ));
                // Re-draw crisp star outline + filled triangles so concave star looks sharp.
                for i in 0..5 {
                    let a = pts[i * 2];
                    let b = pts[i * 2 + 1];
                    let c = pts[(i * 2 + 9) % 10];
                    p.add(egui::Shape::convex_polygon(
                        vec![center, c, a, b],
                        color,
                        Stroke::NONE,
                    ));
                }
            } else {
                pts.push(pts[0]);
                p.add(egui::Shape::line(
                    pts,
                    Stroke::new((sw * 0.85).max(1.0), color),
                ));
            }
        }
        VectorIcon::Lock => {
            p.rect_stroke(
                Rect::from_center_size(
                    Pos2::new(center.x, center.y - r * 0.35),
                    Vec2::new(r * 0.95, r * 0.85),
                ),
                0.0,
                st,
                egui::StrokeKind::Inside,
            );
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(center.x - r * 0.75, center.y - r * 0.1),
                    Pos2::new(center.x + r * 0.75, center.y + r * 0.85),
                ),
                0.0,
                color,
            );
        }
        VectorIcon::MuteSpeaker => {
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(center.x - r * 0.9, center.y - r * 0.32),
                    Pos2::new(center.x - r * 0.38, center.y + r * 0.32),
                ),
                0.0,
                color,
            );
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(center.x - r * 0.4, center.y - r * 0.32),
                    Pos2::new(center.x + r * 0.12, center.y - r * 0.78),
                    Pos2::new(center.x + r * 0.12, center.y + r * 0.78),
                    Pos2::new(center.x - r * 0.4, center.y + r * 0.32),
                ],
                color,
                Stroke::NONE,
            ));
            p.line_segment(
                [
                    Pos2::new(center.x + r * 0.35, center.y - r * 0.4),
                    Pos2::new(center.x + r * 0.92, center.y + r * 0.4),
                ],
                st,
            );
            p.line_segment(
                [
                    Pos2::new(center.x + r * 0.92, center.y - r * 0.4),
                    Pos2::new(center.x + r * 0.35, center.y + r * 0.4),
                ],
                st,
            );
        }
        VectorIcon::SoloStar => {
            draw_icon(p, center, size, VectorIcon::BookmarkStarFilled, color);
        }
        VectorIcon::ChevronLeft => {
            p.add(egui::Shape::line(
                vec![
                    Pos2::new(center.x + r * 0.4, center.y - r * 0.75),
                    Pos2::new(center.x - r * 0.45, center.y),
                    Pos2::new(center.x + r * 0.4, center.y + r * 0.75),
                ],
                st,
            ));
        }
        VectorIcon::ChevronRight => {
            p.add(egui::Shape::line(
                vec![
                    Pos2::new(center.x - r * 0.4, center.y - r * 0.75),
                    Pos2::new(center.x + r * 0.45, center.y),
                    Pos2::new(center.x - r * 0.4, center.y + r * 0.75),
                ],
                st,
            ));
        }
        VectorIcon::ChevronUp => {
            p.add(egui::Shape::line(
                vec![
                    Pos2::new(center.x - r * 0.75, center.y + r * 0.38),
                    Pos2::new(center.x, center.y - r * 0.42),
                    Pos2::new(center.x + r * 0.75, center.y + r * 0.38),
                ],
                st,
            ));
        }
        VectorIcon::ChevronDown => {
            p.add(egui::Shape::line(
                vec![
                    Pos2::new(center.x - r * 0.75, center.y - r * 0.38),
                    Pos2::new(center.x, center.y + r * 0.42),
                    Pos2::new(center.x + r * 0.75, center.y - r * 0.38),
                ],
                st,
            ));
        }
        VectorIcon::Close => {
            let s = r * 0.72;
            p.line_segment(
                [
                    Pos2::new(center.x - s, center.y - s),
                    Pos2::new(center.x + s, center.y + s),
                ],
                st,
            );
            p.line_segment(
                [
                    Pos2::new(center.x + s, center.y - s),
                    Pos2::new(center.x - s, center.y + s),
                ],
                st,
            );
        }
        VectorIcon::Search => {
            let cr = r * 0.55;
            let cc = Pos2::new(center.x - r * 0.18, center.y - r * 0.18);
            p.circle_stroke(cc, cr, st);
            p.line_segment(
                [
                    Pos2::new(cc.x + cr * 0.72, cc.y + cr * 0.72),
                    Pos2::new(center.x + r * 0.85, center.y + r * 0.85),
                ],
                st,
            );
        }
        VectorIcon::EditPencil => {
            p.line_segment(
                [
                    Pos2::new(center.x - r * 0.72, center.y + r * 0.72),
                    Pos2::new(center.x + r * 0.65, center.y - r * 0.65),
                ],
                Stroke::new(sw * 1.4, color),
            );
            p.line_segment(
                [
                    Pos2::new(center.x - r * 0.85, center.y + r * 0.85),
                    Pos2::new(center.x - r * 0.45, center.y + r * 0.78),
                ],
                st,
            );
        }
        VectorIcon::PanelTop => {
            let b = Rect::from_center_size(center, Vec2::new(r * 1.8, r * 1.5));
            p.rect_stroke(b, 0.0, st, egui::StrokeKind::Inside);
            p.rect_filled(
                Rect::from_min_max(b.min, Pos2::new(b.max.x, b.min.y + r * 0.55)),
                0.0,
                color,
            );
        }
        VectorIcon::PanelRight => {
            let b = Rect::from_center_size(center, Vec2::new(r * 1.8, r * 1.5));
            p.rect_stroke(b, 0.0, st, egui::StrokeKind::Inside);
            p.rect_filled(
                Rect::from_min_max(Pos2::new(b.max.x - r * 0.6, b.min.y), b.max),
                0.0,
                color,
            );
        }
    }
}

/// Compact beveled icon button (optional short text label beside the icon).
#[allow(clippy::too_many_arguments)]
pub fn icon_button(
    ui: &mut Ui,
    icon: VectorIcon,
    pal: &Palette,
    active: bool,
    fg: Option<Color32>,
    bg_override: Option<Color32>,
    size: Vec2,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if active {
        bg_override.unwrap_or(pal.btn_bg_active)
    } else if resp.hovered() {
        pal.btn_bg_hover
    } else {
        bg_override.unwrap_or(pal.btn_bg)
    };
    let (hi, lo) = if active || resp.is_pointer_button_down_on() {
        (pal.btn_lo, pal.btn_hi)
    } else {
        (pal.btn_hi, pal.btn_lo)
    };
    let p = ui.painter();
    p.rect_filled(rect, 0.0, bg);
    draw_bevel(p, rect, hi, lo);
    let icon_col = fg.unwrap_or(if active { pal.yellow } else { pal.white });
    let ic_sz = rect.height().min(rect.width()) * 0.68;
    draw_icon(p, rect.center(), ic_sz, icon, icon_col);
    resp
}

/// Update a smooth slow-decay peak-hold value stored in `ctx.data_mut`.
pub fn peak_hold_step(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, level: f32) -> f32 {
    let key = egui::Id::unique(("lt_peak_hold", id));
    let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.1);
    let prev = ui.ctx().data(|d| d.get_temp::<f32>(key)).unwrap_or(0.0);
    let next = if level >= prev {
        level.clamp(0.0, 1.0)
    } else {
        (prev - dt * 0.42).max(level.clamp(0.0, 1.0))
    };
    ui.ctx().data_mut(|d| d.insert_temp(key, next));
    next
}

/// Extended horizontal VU meter with optional peak-hold tick and `-24 / -12 / -6 / 0` dB ticks.
pub fn draw_vu_bar_ex(
    p: &egui::Painter,
    rect: Rect,
    level: f32,
    peak_hold: Option<f32>,
    db_ticks: bool,
    pal: &Palette,
) {
    draw_vu_bar(p, rect, level, pal);
    let inner = rect.shrink(1.0);
    if inner.width() <= 4.0 {
        return;
    }
    if db_ticks {
        // Approximate dB ticks along linear 0..1 bar (-24, -12, -6 dB).
        for frac in [0.063f32, 0.251, 0.501, 0.86] {
            let tx = inner.min.x + inner.width() * frac;
            p.line_segment(
                [
                    Pos2::new(tx, inner.min.y),
                    Pos2::new(tx, inner.min.y + (inner.height() * 0.38).max(2.0)),
                ],
                Stroke::new(1.0_f32, pal.black),
            );
        }
    }
    if let Some(pk) = peak_hold.filter(|v| *v > 0.02) {
        let px = (inner.min.x + inner.width() * pk.clamp(0.0, 1.0) - 1.0).max(inner.min.x);
        let pk_col = if pk >= 0.86 {
            pal.lred
        } else if pk >= 0.66 {
            pal.yellow
        } else {
            pal.white
        };
        p.rect_filled(
            Rect::from_min_size(Pos2::new(px, inner.min.y), Vec2::new(2.0, inner.height())),
            0.0,
            pk_col,
        );
    }
}

/// Compact 1-line phosphor oscilloscope trace for channel headers & banners.
/// Renders a crisp center baseline when silent and a polyline trace when active.
pub fn draw_mini_scope(
    p: &egui::Painter,
    rect: Rect,
    samples: &[f32],
    color: Color32,
    pal: &Palette,
) {
    if rect.width() < 8.0 || rect.height() < 4.0 {
        return;
    }
    let bg = if pal.is_light {
        mix(pal.scope_bg, pal.panel_bg2, 0.35)
    } else {
        mix(pal.black, color, 0.08)
    };
    p.rect_filled(rect, 0.0, bg);
    // Recessed glass bevel (subtle shadow along top/left, sheen along bottom/right).
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, mix(pal.panel_line_dim, color, 0.25)),
        egui::StrokeKind::Inside,
    );
    let inner_top = Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_light { 26 } else { 70 });
    let inner_bot =
        Color32::from_rgba_unmultiplied(255, 255, 255, if pal.is_light { 75 } else { 22 });
    p.line_segment(
        [
            Pos2::new(rect.min.x + 1.0, rect.min.y + 1.5),
            Pos2::new(rect.max.x - 1.0, rect.min.y + 1.5),
        ],
        Stroke::new(1.0_f32, inner_top),
    );
    p.line_segment(
        [
            Pos2::new(rect.min.x + 1.0, rect.max.y - 1.5),
            Pos2::new(rect.max.x - 1.0, rect.max.y - 1.5),
        ],
        Stroke::new(1.0_f32, inner_bot),
    );
    let mid_y = rect.center().y;
    p.line_segment(
        [
            Pos2::new(rect.min.x + 1.0, mid_y),
            Pos2::new(rect.max.x - 1.0, mid_y),
        ],
        Stroke::new(1.0_f32, mix(pal.panel_line_dim, bg, 0.45)),
    );
    let inner_w = (rect.width() - 2.0).max(1.0);
    let half_h = (rect.height() * 0.5 - 1.5).max(1.0);
    if samples.len() < 2 {
        return;
    }
    let peak = samples.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
    if peak < 0.002 {
        return;
    }
    let gain = (0.88 / peak).clamp(0.5, 6.0);
    let steps = (inner_w as usize).clamp(8, 64).min(samples.len());
    let mut pts = Vec::with_capacity(steps);
    for i in 0..steps {
        let si = i * (samples.len() - 1) / (steps - 1).max(1);
        let x = rect.min.x + 1.0 + inner_w * (i as f32 / (steps - 1).max(1) as f32);
        let y = (mid_y - (samples[si] * gain).clamp(-1.0, 1.0) * half_h)
            .clamp(rect.min.y + 1.0, rect.max.y - 1.0);
        pts.push(Pos2::new(x, y));
    }
    if !pal.is_light {
        p.add(egui::Shape::line(
            pts.clone(),
            Stroke::new(
                2.2_f32,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 64),
            ),
        ));
    }
    p.add(egui::Shape::line(pts, Stroke::new(1.2_f32, color)));
}

/// Tactile 4-LED beat matrix stepping in sync with the current tracker row.
/// Beat 1 lights in the primary accent (`yellow`), beats 2–4 in `lgreen`.
pub fn draw_beat_leds(
    p: &egui::Painter,
    rect: Rect,
    row: usize,
    playing: bool,
    paused: bool,
    pal: &Palette,
) {
    let count = 4usize;
    let gap = 2.0_f32;
    let led_w = ((rect.width() - gap * (count - 1) as f32) / count as f32)
        .floor()
        .max(3.0);
    let led_h = (rect.height() - 4.0).clamp(4.0, 10.0);
    let y = rect.center().y - led_h * 0.5;
    let active_beat = (row / 4) % 4;
    let on_beat_edge = row.is_multiple_of(4);
    for i in 0..count {
        let x = rect.min.x + i as f32 * (led_w + gap);
        let lr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(led_w, led_h));
        let is_cur = (playing || paused) && i == active_beat;
        let fill = if is_cur {
            let base = if i == 0 { pal.yellow } else { pal.lgreen };
            if paused {
                mix(pal.panel_bg2, base, 0.55)
            } else if on_beat_edge {
                base
            } else {
                mix(pal.panel_bg2, base, 0.78)
            }
        } else {
            mix(pal.scope_bg, pal.panel_line_dim, 0.55)
        };
        p.rect_filled(lr, 0.0, fill);
        let border = if is_cur && !paused && i == 0 {
            pal.white
        } else {
            pal.panel_line_dim
        };
        p.rect_stroke(
            lr,
            0.0,
            Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
    }
}

/// Subtle theme-native surface texture painted behind workspace chrome:
/// - `PaperLight`: warm drafting dot-grid + crisp blueprint corner crosshairs
/// - `GreenPhosphor` / `AmberPhosphor`: faint phosphor CRT scanlines + subtle tint vignette
/// - Other dark themes: ultra-subtle scanline sheen (disabled when `reduced_motion` is on)
pub fn draw_theme_texture(
    p: &egui::Painter,
    rect: Rect,
    pal: &Palette,
    theme: crate::ui::theme::Theme,
    reduced_motion: bool,
) {
    if !rect.is_positive() {
        return;
    }
    if pal.is_light {
        let step = 16.0_f32;
        let dot_col = Color32::from_rgba_unmultiplied(110, 105, 95, 38);
        let mut y = (rect.min.y / step).ceil() * step;
        while y < rect.max.y {
            let mut x = (rect.min.x / step).ceil() * step;
            while x < rect.max.x {
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(x, y), Vec2::splat(1.0)),
                    0.0,
                    dot_col,
                );
                x += step;
            }
            y += step;
        }
        // Subtle drafting blueprint crosshairs in workspace corners.
        let tick_col = Color32::from_rgba_unmultiplied(11, 94, 134, 70);
        let tick = 6.0_f32;
        for (cx, cy) in [
            (rect.min.x + 8.0, rect.min.y + 8.0),
            (rect.max.x - 8.0, rect.min.y + 8.0),
            (rect.min.x + 8.0, rect.max.y - 8.0),
            (rect.max.x - 8.0, rect.max.y - 8.0),
        ] {
            p.line_segment(
                [Pos2::new(cx - tick, cy), Pos2::new(cx + tick, cy)],
                Stroke::new(1.0_f32, tick_col),
            );
            p.line_segment(
                [Pos2::new(cx, cy - tick), Pos2::new(cx, cy + tick)],
                Stroke::new(1.0_f32, tick_col),
            );
        }
    } else if !reduced_motion {
        let is_phosphor = matches!(
            theme,
            crate::ui::theme::Theme::GreenPhosphor | crate::ui::theme::Theme::AmberPhosphor
        );
        let alpha = if is_phosphor { 28 } else { 18 };
        let line_col = Color32::from_rgba_unmultiplied(0, 0, 0, alpha);
        let mut y = rect.min.y.floor();
        while y < rect.max.y {
            p.line_segment(
                [
                    Pos2::new(rect.min.x, y + 0.5),
                    Pos2::new(rect.max.x, y + 0.5),
                ],
                Stroke::new(1.0_f32, line_col),
            );
            y += 3.0;
        }
        if is_phosphor {
            let glow = if theme == crate::ui::theme::Theme::GreenPhosphor {
                Color32::from_rgba_unmultiplied(40, 220, 90, 14)
            } else {
                Color32::from_rgba_unmultiplied(245, 165, 45, 14)
            };
            p.rect_stroke(
                rect.shrink(0.5),
                0.0,
                Stroke::new(2.0_f32, glow),
                egui::StrokeKind::Inside,
            );
        }
    }
}

/// Compact mini-pattern silhouette for Live Jam clip pads (`lanes × 16` grid).
/// When `play_frac` is `Some(0..=1)`, paints a crisp sweeping playhead bar.
pub fn draw_pattern_silhouette(
    p: &egui::Painter,
    rect: Rect,
    module: &crate::model::Module,
    slot: usize,
    accent: Color32,
    play_frac: Option<f32>,
    pal: &Palette,
) {
    if rect.width() < 24.0 || rect.height() < 12.0 {
        return;
    }
    let bg = if pal.is_light {
        mix(pal.scope_bg, pal.panel_bg2, 0.28)
    } else {
        mix(pal.black, accent, 0.06)
    };
    p.rect_filled(rect, 0.0, bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, mix(pal.panel_line_dim, accent, 0.22)),
        egui::StrokeKind::Inside,
    );

    let channels = module.channels.clamp(1, 6);
    let cols = 16usize;
    let pad = 2.0_f32;
    let inner = rect.shrink(pad);
    let cw = (inner.width() / cols as f32).max(1.0);
    let lh = (inner.height() / channels as f32).max(1.0);

    for ch in 0..channels {
        let pat_idx = match module.lane_ref(slot, ch) {
            crate::model::LaneRef::Primary => module.pattern_for_order(slot),
            crate::model::LaneRef::Pattern(pt) => pt as usize,
            crate::model::LaneRef::Off => continue,
        };
        let Some(pat) = module.pattern_at(pat_idx) else {
            continue;
        };
        if pat.rows == 0 {
            continue;
        }
        let y = inner.min.y + ch as f32 * lh;
        for col in 0..cols {
            let r0 = col * pat.rows / cols;
            let r1 = ((col + 1) * pat.rows / cols).max(r0 + 1).min(pat.rows);
            let hit = (r0..r1).any(|r| {
                let c = pat.get(r, ch, module.channels);
                c.note > 0 && c.note < crate::model::NOTE_OFF
            });
            if hit {
                let x = inner.min.x + col as f32 * cw;
                let cell = Rect::from_min_size(
                    Pos2::new(x, y + 0.5),
                    Vec2::new((cw - 1.0).max(1.5), (lh - 1.2).max(1.5)),
                );
                let c = if pal.is_light {
                    mix(accent, pal.white, 0.12)
                } else {
                    mix(accent, pal.white, 0.20)
                };
                p.rect_filled(cell, 0.0, c);
            }
        }
    }

    if let Some(frac) = play_frac {
        let px = inner.min.x + inner.width() * frac.clamp(0.0, 1.0);
        p.line_segment(
            [
                Pos2::new(px, rect.min.y + 1.0),
                Pos2::new(px, rect.max.y - 1.0),
            ],
            Stroke::new(2.0_f32, pal.yellow),
        );
    }
}

/// Tiny live vector waveform icon for C64 SID channel headers (`0..=7`: TRI/SAW/PLS/NOI).
pub fn draw_sid_wave_icon(p: &egui::Painter, rect: Rect, waveform: u8, color: Color32) {
    let r = rect.shrink(1.0);
    if r.width() < 6.0 || r.height() < 4.0 {
        return;
    }
    let st = Stroke::new(1.2_f32, color);
    let (x0, x1) = (r.min.x, r.max.x);
    let (y0, y1) = (r.min.y, r.max.y);
    let ym = r.center().y;
    let pts = match waveform & 7 {
        // Triangle / Saw+Tri
        0 | 2 => vec![
            Pos2::new(x0, ym),
            Pos2::new(x0 + r.width() * 0.25, y0),
            Pos2::new(x0 + r.width() * 0.75, y1),
            Pos2::new(x1, ym),
        ],
        // Sawtooth
        1 => vec![
            Pos2::new(x0, y1),
            Pos2::new(x0 + r.width() * 0.5, y0),
            Pos2::new(x0 + r.width() * 0.5, y1),
            Pos2::new(x1, y0),
        ],
        // Noise
        7 => vec![
            Pos2::new(x0, ym),
            Pos2::new(x0 + r.width() * 0.2, y0),
            Pos2::new(x0 + r.width() * 0.4, y1),
            Pos2::new(x0 + r.width() * 0.6, y0 + r.height() * 0.2),
            Pos2::new(x0 + r.width() * 0.8, y1 - r.height() * 0.15),
            Pos2::new(x1, ym),
        ],
        // Pulse / combinations
        _ => vec![
            Pos2::new(x0, y1),
            Pos2::new(x0, y0),
            Pos2::new(x0 + r.width() * 0.45, y0),
            Pos2::new(x0 + r.width() * 0.45, y1),
            Pos2::new(x1, y1),
        ],
    };
    p.add(egui::Shape::line(pts, st));
}

/// Recessed/lit hardware LED slit drawn inside toggle caps (`EDIT`, `REC`, `LOCK`).
pub fn draw_led_slit(p: &egui::Painter, rect: Rect, color: Color32, on: bool, pal: &Palette) {
    let slit_h = 2.0_f32;
    let sr = Rect::from_min_size(
        Pos2::new(rect.min.x + 3.0, rect.min.y + 2.0),
        Vec2::new((rect.width() - 6.0).max(4.0), slit_h),
    );
    p.rect_filled(
        sr,
        0.0,
        if on {
            color
        } else {
            mix(pal.scope_bg, pal.panel_line_dim, 0.55)
        },
    );
}
