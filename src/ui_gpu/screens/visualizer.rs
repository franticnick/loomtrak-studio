//! Native real-resolution 3D Synthwave Visualizer Lab (`VIS`).
//!
//! Switchable modes:
//! - `3D TERRAIN`: scrolling perspective FFT mountain ridge + striped arcade sun + floor grid.
//! - `RADIAL 3D`: bass-reactive 3D tilted frequency crown + Lissajous core + orbiting particles.
//! - `CYBER CITY`: interactive 3D extruded spectrum skyscrapers with reflections & peak caps.
//! - `CLASSIC`: upgraded per-channel neon scopes, spectrum bars & stereo vectorscope.
//!
//! Drag inside 3D stages to orbit yaw/tilt (double-click resets). Respects `reduced_motion`
//! and renders cleanly on every theme including Paper Light (architectural drafting style).

use std::collections::VecDeque;

use egui::{epaint::PathShape, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};

use crate::engine::{Engine, VisTap, VIS_LEN};
use crate::model::{note_to_string, NOTE_OFF};
use crate::ui::app::{Action, App};
use crate::ui::visualizer::{channel_color, scope_grid, SPECTRUM_BARS};

use crate::ui_gpu::theme::{font_mono, font_ui, font_ui_bold, mapped, mix, rgb, Palette};
use crate::ui_gpu::widgets::{
    bevel_button, draw_led_slit, draw_spectrum_bars, draw_trace_slice, panel_frame,
};

const HISTORY_ROWS: usize = 26;
const MODE_ID: &str = "lt_vis_mode";
const HIST_ID: &str = "lt_vis_fft_hist";
const CAM_ID: &str = "lt_vis_cam_orbit";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VisMode {
    Terrain3D,
    Radial3D,
    CyberCity,
    Classic,
}

impl VisMode {
    const ALL: [VisMode; 4] = [
        VisMode::Terrain3D,
        VisMode::Radial3D,
        VisMode::CyberCity,
        VisMode::Classic,
    ];

    fn label(self) -> &'static str {
        match self {
            VisMode::Terrain3D => "3D TERRAIN",
            VisMode::Radial3D => "RADIAL 3D",
            VisMode::CyberCity => "CYBER CITY",
            VisMode::Classic => "CLASSIC",
        }
    }
}

#[derive(Clone)]
struct FftHistory {
    rows: VecDeque<[f32; SPECTRUM_BARS]>,
    last_push: f64,
}

impl Default for FftHistory {
    fn default() -> Self {
        let mut rows = VecDeque::with_capacity(HISTORY_ROWS);
        for _ in 0..HISTORY_ROWS {
            rows.push_back([0.0; SPECTRUM_BARS]);
        }
        Self {
            rows,
            last_push: -1.0,
        }
    }
}

#[derive(Clone, Copy)]
struct CamOrbit {
    yaw: f32,
    pitch: f32,
}

impl Default for CamOrbit {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
        }
    }
}

/// Build the active spectrum slice: real FFT when playing, or a smooth breathing
/// synthwave idle curve when stopped so the lab looks alive immediately on open.
fn live_spectrum(app: &App, eng: &Engine, t: f64) -> ([f32; SPECTRUM_BARS], f32) {
    let mut bars = [0.0_f32; SPECTRUM_BARS];
    if eng.playing && !eng.paused {
        bars.copy_from_slice(&app.vis.bars);
        // Smooth clamp & slight sub boost for extra punchy 3D peaks.
        for (i, v) in bars.iter_mut().enumerate() {
            let tilt = 1.0 + (i as f32 / SPECTRUM_BARS as f32) * 0.25;
            *v = (*v * tilt).clamp(0.0, 1.0);
        }
    } else if !app.reduced_motion {
        for (i, v) in bars.iter_mut().enumerate() {
            let x = i as f32 / SPECTRUM_BARS as f32;
            let wave1 = (x * 7.5 - t as f32 * 1.4).sin() * 0.5 + 0.5;
            let wave2 = (x * 13.0 + t as f32 * 0.9).cos() * 0.5 + 0.5;
            let env = (1.0 - (x - 0.35).abs() * 1.4).clamp(0.15, 1.0);
            *v = (wave1 * 0.22 + wave2 * 0.14) * env;
        }
    }
    let bass = (bars[0] + bars[1] + bars[2] + bars[3]) * 0.25;
    (bars, bass)
}

fn spectrum_color(
    t: f32,
    intensity: f32,
    pal: &Palette,
    theme: crate::ui::theme::Theme,
) -> Color32 {
    if pal.is_light {
        let a = pal.lcyan;
        let b = mapped(theme, 0xFF6622);
        return mix(a, b, (t * 0.7 + intensity * 0.3).clamp(0.0, 1.0));
    }
    let c0 = pal.lcyan;
    let c1 = pal.lmagenta;
    let c2 = mapped(theme, 0xFF8833);
    let c3 = pal.yellow;
    let u = t.clamp(0.0, 1.0);
    let base = if u < 0.38 {
        mix(c0, c1, u / 0.38)
    } else if u < 0.72 {
        mix(c1, c2, (u - 0.38) / 0.34)
    } else {
        mix(c2, c3, (u - 0.72) / 0.28)
    };
    mix(base, pal.white, (intensity * 0.22).clamp(0.0, 0.28))
}

fn stage_bg(pal: &Palette) -> Color32 {
    if pal.is_light {
        pal.scope_bg
    } else {
        mix(pal.black, Color32::from_rgb(0x06, 0x04, 0x16), 0.72)
    }
}

pub fn draw_visualizer_screen(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) -> bool {
    let mut dirty = false;
    let mut act = None;
    let header_h = (19.0 * sc).round();
    let gap = 4.0;
    let t = ui.input(|i| i.time);

    if !app.reduced_motion {
        ui.ctx().request_repaint();
    }

    let mode_id = egui::Id::unique(MODE_ID);
    let mode = ui
        .ctx()
        .data(|d| d.get_temp::<VisMode>(mode_id))
        .unwrap_or(VisMode::Terrain3D);
    let (bars, bass) = live_spectrum(app, eng, t);

    // Update FFT scrolling history ring (~28 Hz).
    let hist_id = egui::Id::unique(HIST_ID);
    let mut hist = ui
        .ctx()
        .data(|d| d.get_temp::<FftHistory>(hist_id))
        .unwrap_or_default();
    if hist.last_push < 0.0 || t - hist.last_push >= 0.035 {
        hist.last_push = t;
        hist.rows.push_front(bars);
        while hist.rows.len() > HISTORY_ROWS {
            hist.rows.pop_back();
        }
        ui.ctx().data_mut(|d| d.insert_temp(hist_id, hist.clone()));
    }

    // ── Top Visualizer Mode Deck ────────────────────────────────────────
    let bh = (25.0 * sc).clamp(21.0, 29.0).round();
    let fs = (11.0 * sc).clamp(9.6, 13.5);
    let mono_fs = (10.5 * sc).clamp(9.0, 13.0);
    let bar_h = bh + 10.0;
    let bar_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), bar_h));
    {
        let p = ui.painter();
        p.rect_filled(bar_rect, 0.0, pal.top_bar_bg);
        p.rect_stroke(
            bar_rect,
            0.0,
            Stroke::new(1.0_f32, pal.panel_line),
            egui::StrokeKind::Inside,
        );
    }
    let mut bar_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bar_rect.shrink2(Vec2::new(6.0, 4.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    bar_ui.spacing_mut().item_spacing.x = 5.0;
    bar_ui.label(
        egui::RichText::new("VIS LAB")
            .font(font_ui_bold(fs + 0.5))
            .color(pal.yellow),
    );
    for m in VisMode::ALL {
        let active = m == mode;
        let fg = if active { pal.yellow } else { pal.lgray };
        let tint = if active {
            Some(mix(
                pal.scope_bg,
                pal.lmagenta,
                if pal.is_light { 0.16 } else { 0.24 },
            ))
        } else {
            None
        };
        let resp = bevel_button(
            &mut bar_ui,
            m.label(),
            pal,
            active,
            Some(fg),
            tint,
            Vec2::new(88.0 * sc, bh),
            fs - 0.5,
        );
        draw_led_slit(bar_ui.painter(), resp.rect, pal.lcyan, active, pal);
        if resp.clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(mode_id, m));
            dirty = true;
        }
    }
    bar_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let cor = app.vis.correlation.clamp(-1.0, 1.0);
        let cor_col = if cor < 0.0 {
            pal.lred
        } else if cor < 0.3 {
            pal.yellow
        } else {
            pal.lgreen
        };
        ui.label(
            egui::RichText::new(format!("COR {:+.2}", cor))
                .font(font_mono(mono_fs - 0.5))
                .color(cor_col),
        );
        let peak = bars.iter().copied().fold(0.0_f32, f32::max);
        ui.label(
            egui::RichText::new(format!("SUB {:3.0}%", bass * 100.0))
                .font(font_mono(mono_fs - 0.5))
                .color(if bass > 0.55 { pal.yellow } else { pal.lcyan }),
        );
        ui.label(
            egui::RichText::new(format!("PK {:3.0}%", peak * 100.0))
                .font(font_mono(mono_fs - 0.5))
                .color(pal.lgray),
        );
        if mode == VisMode::Terrain3D || mode == VisMode::CyberCity {
            ui.label(
                egui::RichText::new("DRAG: ORBIT  2×: RESET")
                    .font(font_mono((mono_fs - 2.0).max(7.5)))
                    .color(pal.dgray),
            );
        }
    });

    // ── Main Content + Slim Clickable Channel VU Strip ──────────────────
    let body_top = bar_rect.max.y + gap;
    let strip_h = (42.0 * sc).clamp(36.0, 52.0).round();
    let main_rect = if mode == VisMode::Classic {
        Rect::from_min_max(Pos2::new(rect.min.x, body_top), rect.max)
    } else {
        Rect::from_min_max(
            Pos2::new(rect.min.x, body_top),
            Pos2::new(rect.max.x, rect.max.y - strip_h - gap),
        )
    };

    // Camera orbit interaction for 3D modes.
    let cam_id = egui::Id::unique(CAM_ID);
    let mut cam = ui
        .ctx()
        .data(|d| d.get_temp::<CamOrbit>(cam_id))
        .unwrap_or_default();
    if mode == VisMode::Terrain3D || mode == VisMode::CyberCity {
        let drag_resp = ui.interact(
            main_rect,
            ui.scope_id().with("lt_vis_3d_orbit"),
            Sense::click_and_drag(),
        );
        if drag_resp.double_clicked() {
            cam = CamOrbit::default();
            ui.ctx().data_mut(|d| d.insert_temp(cam_id, cam));
        } else if drag_resp.dragged() {
            let d = drag_resp.drag_delta();
            cam.yaw = (cam.yaw + d.x * 0.008).clamp(-1.1, 1.1);
            cam.pitch = (cam.pitch + d.y * 0.006).clamp(-0.35, 0.55);
            ui.ctx().data_mut(|d| d.insert_temp(cam_id, cam));
        }
    }

    match mode {
        VisMode::Terrain3D => {
            draw_terrain_3d(
                ui.painter().with_clip_rect(main_rect),
                main_rect,
                &hist,
                &bars,
                bass,
                cam,
                t,
                app,
                eng,
                pal,
                sc,
            );
        }
        VisMode::Radial3D => {
            draw_radial_3d(
                ui.painter().with_clip_rect(main_rect),
                main_rect,
                &bars,
                bass,
                t,
                app,
                eng,
                pal,
                sc,
            );
        }
        VisMode::CyberCity => {
            draw_cyber_city(
                ui.painter().with_clip_rect(main_rect),
                main_rect,
                &bars,
                &app.vis.peaks,
                bass,
                cam,
                t,
                app,
                eng,
                pal,
                sc,
            );
        }
        VisMode::Classic => {
            draw_classic_vis(
                ui, main_rect, header_h, gap, mono_fs, app, eng, pal, sc, &mut act,
            );
        }
    }

    // Persistent clickable channel strip at the bottom of 3D modes so VIS stays a real studio tool.
    if mode != VisMode::Classic {
        let strip_rect = Rect::from_min_max(Pos2::new(rect.min.x, main_rect.max.y + gap), rect.max);
        draw_channel_ribbon(ui, strip_rect, eng, pal, sc, &mut act);
    }

    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}

// ── Mode 1: 3D Synthwave Terrain ────────────────────────────────────────────
#[allow(clippy::too_many_arguments)]
fn draw_terrain_3d(
    p: egui::Painter,
    rect: Rect,
    hist: &FftHistory,
    bars: &[f32; SPECTRUM_BARS],
    bass: f32,
    cam: CamOrbit,
    t: f64,
    app: &App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) {
    let bg = stage_bg(pal);
    p.rect_filled(rect, 0.0, bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line),
        egui::StrokeKind::Inside,
    );

    let horizon_y = rect.min.y + rect.height() * (0.36 + cam.pitch * 0.22);
    let cx = rect.center().x + cam.yaw * rect.width() * 0.16;

    // Sky glow & starfield (subtle, crisp, zero clutter).
    if !pal.is_light {
        let sky_glow = mix(bg, pal.lmagenta, 0.14 + bass * 0.14);
        let sky_r = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, horizon_y));
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(rect.min.x, horizon_y - rect.height() * 0.18),
                Pos2::new(rect.max.x, horizon_y),
            ),
            0.0,
            sky_glow.gamma_multiply(0.32),
        );
        for si in 0..38u32 {
            let hx = ((si.wrapping_mul(2654435761)) as f32) / u32::MAX as f32;
            let hy = ((si.wrapping_mul(1597334677)) as f32) / u32::MAX as f32;
            let sx = rect.min.x + hx * sky_r.width();
            let sy = rect.min.y + hy * (sky_r.height() - 12.0).max(10.0);
            let twinkle = if app.reduced_motion {
                0.55
            } else {
                0.28 + 0.65
                    * ((t as f32 * (1.2 + (si % 5) as f32 * 0.35) + si as f32).sin() * 0.5 + 0.5)
            };
            p.rect_filled(
                Rect::from_center_size(
                    Pos2::new(sx, sy),
                    Vec2::splat(if si % 7 == 0 { 2.0 } else { 1.2 }),
                ),
                0.0,
                pal.white.gamma_multiply(twinkle * 0.65),
            );
        }
    }

    // Striped retro synthwave sun right above the horizon!
    let sun_r = (rect.height() * 0.18 * (1.0 + bass * 0.12)).clamp(28.0, 96.0);
    let sun_c = Pos2::new(cx, horizon_y - sun_r * 0.16);
    if !pal.is_light {
        p.circle_filled(
            sun_c,
            sun_r * 1.28,
            mapped(app.theme, 0xFF4488).gamma_multiply(0.11 + bass * 0.08),
        );
        p.circle_filled(
            sun_c,
            sun_r * 1.12,
            mapped(app.theme, 0xFF6633).gamma_multiply(0.16),
        );
    }
    let slices = 16;
    for si in 0..slices {
        let f0 = si as f32 / slices as f32;
        let f1 = (si + 1) as f32 / slices as f32;
        let y0 = sun_c.y - sun_r + f0 * sun_r * 2.0;
        let y1 = sun_c.y - sun_r + f1 * sun_r * 2.0;
        let gap_cut = if f0 > 0.45 { (f0 - 0.45) * 0.55 } else { 0.0 };
        let band_h = ((y1 - y0) * (1.0 - gap_cut)).max(1.0);
        if y0 >= horizon_y {
            break;
        }
        let yc = (y0 + band_h * 0.5).clamp(sun_c.y - sun_r, sun_c.y + sun_r);
        let dy = (yc - sun_c.y) / sun_r;
        let half_w = (1.0 - dy * dy).max(0.0).sqrt() * sun_r;
        let col = if pal.is_light {
            mix(mapped(app.theme, 0xFF6622), pal.yellow, f0)
        } else {
            mix(pal.yellow, mapped(app.theme, 0xFF2288), f0)
        };
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(sun_c.x - half_w, y0),
                Pos2::new(sun_c.x + half_w, (y0 + band_h).min(horizon_y)),
            ),
            0.0,
            col.gamma_multiply(if pal.is_light { 0.55 } else { 0.88 }),
        );
    }

    // Perspective horizon line + floor guide rays.
    let floor_col = if pal.is_light {
        mix(pal.panel_line, pal.lcyan, 0.35)
    } else {
        mix(pal.lmagenta, pal.lcyan, 0.45)
    };
    p.line_segment(
        [
            Pos2::new(rect.min.x, horizon_y),
            Pos2::new(rect.max.x, horizon_y),
        ],
        Stroke::new(1.5_f32, floor_col.gamma_multiply(0.7)),
    );
    for gi in -6..=6 {
        let top_x = cx + gi as f32 * (rect.width() * 0.045);
        let bot_x = cx + gi as f32 * (rect.width() * 0.22);
        p.line_segment(
            [Pos2::new(top_x, horizon_y), Pos2::new(bot_x, rect.max.y)],
            Stroke::new(1.0_f32, floor_col.gamma_multiply(0.18)),
        );
    }

    // 3D Terrain Mountain Ridges (painter's algorithm back-to-front!).
    let fov = rect.height() * 1.15;
    let z_front = 1.15_f32;
    let px_per_unit_front = (fov * 0.42) / z_front;
    // Scale ridge width to the stage aspect ratio so mountains stay wide and
    // panoramic on 16:9, ultrawide, and fullscreen windows.
    let half_span = ((rect.width() * 0.56) / px_per_unit_front.max(1.0)).max(1.65);
    let n_rows = hist.rows.len().max(1);
    let wobble = if app.reduced_motion {
        0.0
    } else {
        (t as f32 * 0.55).sin() * 0.06
    };
    let yaw = cam.yaw * 0.55 + wobble;
    let cos_y = yaw.cos();
    let sin_y = yaw.sin();
    let left_edge = rect.min.x - 16.0;
    let right_edge = rect.max.x + 16.0;

    for ri in (0..n_rows).rev() {
        let row_data = if ri == 0 { bars } else { &hist.rows[ri] };
        let depth_t = ri as f32 / (n_rows.max(2) - 1) as f32; // 0 = front, 1 = horizon
        let z = z_front + depth_t * 5.2;
        let fade = (1.0 - depth_t * 0.72).clamp(0.18, 1.0);
        let base_elev = -0.78;
        let base_y =
            (horizon_y - base_elev * (fov * 0.36) / z).clamp(rect.min.y + 4.0, rect.max.y + 4.0);
        let mut crest = Vec::with_capacity(SPECTRUM_BARS + 2);
        let mut poly = Vec::with_capacity(SPECTRUM_BARS + 4);

        for bi in 0..SPECTRUM_BARS {
            let u = bi as f32 / (SPECTRUM_BARS - 1) as f32; // 0..1
            let x_raw = (u - 0.5) * 2.0 * half_span;
            let d = (u - 0.5).abs() * 2.0; // 0 = center sun, 1 = outer flats
                                           // Canyon peaks flank the sun, then smoothstep down to the ground
                                           // plane at the outer edges so rows meet the horizon grid seamlessly.
            let edge_t = ((d - 0.68) / 0.32).clamp(0.0, 1.0);
            let edge_fade = 1.0 - edge_t * edge_t * (3.0 - 2.0 * edge_t);
            let valley = (0.48 + 0.92 * (d / 0.62).min(1.0).powf(1.3)) * edge_fade;
            let h_val = row_data[bi] * valley * (1.28 + bass * 0.28);
            let xr = x_raw * cos_y + (z - 3.0) * sin_y * 0.14;
            let zr = (z - x_raw * sin_y * 0.16).max(0.65);
            let sx = cx + xr * (fov * 0.42) / zr;
            let sy = horizon_y - (base_elev + h_val) * (fov * 0.36) / zr;
            let pt = Pos2::new(sx, sy.clamp(rect.min.y + 4.0, rect.max.y + 4.0));
            crest.push(pt);
        }

        // Extend ground wings past both viewport edges so no row ever shows a
        // vertical slab cut-off (at any aspect ratio or orbit angle).
        if let Some(&first) = crest.first() {
            if first.x > left_edge {
                crest.insert(0, Pos2::new(left_edge, base_y));
            }
        }
        if let Some(&last) = crest.last() {
            if last.x < right_edge {
                crest.push(Pos2::new(right_edge, base_y));
            }
        }

        // Filled ridge silhouette hides lines behind it (true 3D occlusion!).
        if let (Some(first), Some(last)) = (crest.first(), crest.last()) {
            poly.push(Pos2::new(first.x, rect.max.y + 6.0));
            poly.extend_from_slice(&crest);
            poly.push(Pos2::new(last.x, rect.max.y + 6.0));
            let fill_col = if pal.is_light {
                mix(pal.scope_bg, pal.panel_bg2, 0.55 * fade)
            } else {
                mix(bg, pal.panel_head, 0.16 * fade)
            };
            p.add(Shape::Path(PathShape {
                points: poly,
                closed: true,
                fill: fill_col,
                stroke: Stroke::NONE.into(),
            }));
        }

        // Glowing multi-color neon crest stroke.
        let ridge_col =
            spectrum_color(depth_t, row_data[0].max(bass), pal, app.theme).gamma_multiply(fade);
        if !pal.is_light && ri < 8 {
            p.add(Shape::line(
                crest.clone(),
                Stroke::new(3.2_f32 * fade, ridge_col.gamma_multiply(0.28)),
            ));
        }
        p.add(Shape::line(
            crest,
            Stroke::new((1.1 + (1.0 - depth_t) * 1.1).clamp(1.0, 2.2), ridge_col),
        ));
    }

    // Floating corner mini Stereo Vectorscope HUD.
    draw_floating_vectorscope(&p, rect, app, eng, pal, sc);
}

// ── Mode 2: Radial 3D Audio Reactor ─────────────────────────────────────────
#[allow(clippy::too_many_arguments)]
fn draw_radial_3d(
    p: egui::Painter,
    rect: Rect,
    bars: &[f32; SPECTRUM_BARS],
    bass: f32,
    t: f64,
    app: &App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) {
    let bg = stage_bg(pal);
    p.rect_filled(rect, 0.0, bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line),
        egui::StrokeKind::Inside,
    );

    let center = rect.center();
    let max_r = (rect.width().min(rect.height()) * 0.44).max(30.0);
    let core_r = max_r * (0.28 + bass * 0.16);
    let rot = if app.reduced_motion {
        0.0
    } else {
        t as f32 * 0.42
    };
    let tilt = 0.72
        + (if app.reduced_motion {
            0.0
        } else {
            (t as f32 * 0.5).sin() * 0.10
        });

    // Concentric atmospheric energy rings.
    for ri in 1..=4 {
        let rr = max_r * (ri as f32 * 0.26) * (1.0 + bass * 0.06);
        let col = if pal.is_light {
            pal.panel_line_dim
        } else {
            mix(pal.lcyan, pal.lmagenta, ri as f32 / 4.0).gamma_multiply(0.16)
        };
        p.circle_stroke(center, rr, Stroke::new(1.0_f32, col));
    }

    // Soft core bass aura.
    if !pal.is_light {
        p.circle_filled(
            center,
            core_r * 1.45,
            pal.lmagenta.gamma_multiply(0.09 + bass * 0.14),
        );
        p.circle_filled(
            center,
            core_r * 1.15,
            pal.lcyan.gamma_multiply(0.12 + bass * 0.16),
        );
    }

    // Orbiting reactive particles.
    let p_count = 36usize;
    for pi in 0..p_count {
        let frac = pi as f32 / p_count as f32;
        let ang = frac * std::f32::consts::TAU + rot * (1.2 + (pi % 3) as f32 * 0.3);
        let band = bars[pi % SPECTRUM_BARS];
        let orbit_r =
            max_r * (0.58 + 0.38 * ((pi * 37) % 100) as f32 / 100.0) + band * max_r * 0.22;
        let px = center.x + ang.cos() * orbit_r;
        let py = center.y + ang.sin() * orbit_r * tilt;
        let sz = 1.5 + band * 3.8;
        let col = spectrum_color(frac, band, pal, app.theme);
        p.circle_filled(
            Pos2::new(px, py),
            sz,
            col.gamma_multiply(0.45 + band * 0.55),
        );
    }

    // Dual mirrored 3D-tilted frequency crowns (outer + inner ghost ring).
    let n = SPECTRUM_BARS;
    let mut outer_pts = Vec::with_capacity(n + 1);
    for i in 0..n {
        let frac = i as f32 / n as f32;
        let ang = frac * std::f32::consts::TAU + rot;
        let v = bars[i];
        let r_base = core_r * 1.18;
        let r_tip = r_base + v * (max_r * 0.72);
        let dir = Vec2::new(ang.cos(), ang.sin() * tilt);
        let p0 = center + dir * r_base;
        let p1 = center + dir * r_tip;
        let col = spectrum_color(frac, v, pal, app.theme);
        if !pal.is_light {
            p.line_segment([p0, p1], Stroke::new(5.0_f32, col.gamma_multiply(0.24)));
        }
        p.line_segment([p0, p1], Stroke::new(2.2_f32, col));
        p.circle_filled(
            p1,
            (1.8 + v * 2.2).clamp(1.5, 4.2),
            pal.white.gamma_multiply(0.65 + v * 0.35),
        );
        outer_pts.push(p1);
    }
    if let Some(&first) = outer_pts.first() {
        outer_pts.push(first);
        p.add(Shape::line(
            outer_pts,
            Stroke::new(1.2_f32, pal.lcyan.gamma_multiply(0.55)),
        ));
    }

    // Inner live Lissajous stereo core!
    if eng.playing || eng.vis.pos != 0 {
        let samples = 384usize;
        let mut left = vec![0.0_f32; samples];
        let mut right = vec![0.0_f32; samples];
        VisTap::latest(&eng.vis.left, eng.vis.pos, &mut left);
        VisTap::latest(&eng.vis.right, eng.vis.pos, &mut right);
        let mut pts = Vec::with_capacity(samples / 2);
        for i in (0..samples).step_by(2) {
            let side = (right[i] - left[i]) * std::f32::consts::FRAC_1_SQRT_2;
            let mid = (left[i] + right[i]) * std::f32::consts::FRAC_1_SQRT_2;
            pts.push(Pos2::new(
                center.x + side.clamp(-1.0, 1.0) * core_r * 0.92,
                center.y - mid.clamp(-1.0, 1.0) * core_r * 0.92,
            ));
        }
        let lc = mapped(app.theme, 0x7CFFB0);
        if !pal.is_light {
            p.add(Shape::line(
                pts.clone(),
                Stroke::new(3.0_f32, lc.gamma_multiply(0.28)),
            ));
        }
        p.add(Shape::line(pts, Stroke::new(1.4_f32, lc)));
    } else {
        p.circle_stroke(
            center,
            core_r * 0.85,
            Stroke::new(1.5_f32, pal.lcyan.gamma_multiply(0.65)),
        );
    }

    p.text(
        Pos2::new(rect.min.x + 10.0, rect.min.y + 8.0),
        Align2::LEFT_TOP,
        "RADIAL 3D REACTOR",
        font_mono((9.5 * sc).clamp(8.0, 12.0)),
        pal.dgray,
    );
}

// ── Mode 3: 3D Isometric Cyber City Equalizer ───────────────────────────────
#[allow(clippy::too_many_arguments)]
fn draw_cyber_city(
    p: egui::Painter,
    rect: Rect,
    bars: &[f32; SPECTRUM_BARS],
    peaks: &[f32; SPECTRUM_BARS],
    bass: f32,
    cam: CamOrbit,
    t: f64,
    app: &App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) {
    let bg = stage_bg(pal);
    p.rect_filled(rect, 0.0, bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line),
        egui::StrokeKind::Inside,
    );

    let cx = rect.center().x;
    let base_y = rect.min.y + rect.height() * (0.72 + cam.pitch * 0.14);
    let max_h = rect.height() * 0.56;
    let sway = if app.reduced_motion {
        0.0
    } else {
        (t as f32 * 0.5).sin() * 0.12
    };
    let yaw = cam.yaw + sway;

    // 3D perspective floor grid.
    let grid_col = if pal.is_light {
        pal.panel_line_dim
    } else {
        pal.lcyan.gamma_multiply(0.18)
    };
    for gi in -7..=7 {
        let x0 = cx + gi as f32 * rect.width() * 0.058;
        let x1 = cx + gi as f32 * rect.width() * 0.11;
        p.line_segment(
            [Pos2::new(x0, base_y - 26.0), Pos2::new(x1, rect.max.y)],
            Stroke::new(1.0_f32, grid_col),
        );
    }
    p.line_segment(
        [
            Pos2::new(rect.min.x, base_y - 2.0),
            Pos2::new(rect.max.x, base_y - 2.0),
        ],
        Stroke::new(1.2_f32, grid_col),
    );

    let count = 28usize.min(SPECTRUM_BARS);
    let span_w = rect.width() * 0.84;
    let dx = span_w / count as f32;
    let bar_w = (dx * 0.66).max(5.0);
    let depth_x = (yaw * 14.0 + 7.0).clamp(-16.0, 16.0);
    let depth_y = (8.0 + cam.pitch * 12.0).clamp(4.0, 18.0);

    for i in 0..count {
        let frac = i as f32 / (count - 1).max(1) as f32;
        let bi = i * SPECTRUM_BARS / count;
        let v = bars[bi].clamp(0.02, 1.0);
        let pk = peaks[bi].max(v).clamp(0.03, 1.0);
        let h = (v * max_h * (0.95 + bass * 0.16)).max(4.0);
        let ph = (pk * max_h * (0.95 + bass * 0.16)).max(h);
        let x = cx - span_w * 0.5 + i as f32 * dx + (dx - bar_w) * 0.5;
        let top_y = base_y - h;
        let col = spectrum_color(frac, v, pal, app.theme);

        // Floor reflection (fading downward).
        let ref_h = (h * 0.28).min(rect.max.y - base_y - 4.0).max(0.0);
        if ref_h > 2.0 {
            p.rect_filled(
                Rect::from_min_size(Pos2::new(x, base_y + 2.0), Vec2::new(bar_w, ref_h)),
                0.0,
                col.gamma_multiply(if pal.is_light { 0.12 } else { 0.18 }),
            );
        }

        // 3D front face.
        let front = Rect::from_min_size(Pos2::new(x, top_y), Vec2::new(bar_w, h));
        p.rect_filled(
            front,
            0.0,
            mix(col, bg, if pal.is_light { 0.22 } else { 0.30 }),
        );
        p.rect_stroke(
            front,
            0.0,
            Stroke::new(1.0_f32, col.gamma_multiply(0.75)),
            egui::StrokeKind::Inside,
        );

        // 3D side extruded face.
        let side_poly = if depth_x >= 0.0 {
            vec![
                Pos2::new(x + bar_w, top_y),
                Pos2::new(x + bar_w + depth_x, top_y - depth_y),
                Pos2::new(x + bar_w + depth_x, base_y - depth_y),
                Pos2::new(x + bar_w, base_y),
            ]
        } else {
            vec![
                Pos2::new(x, top_y),
                Pos2::new(x + depth_x, top_y - depth_y),
                Pos2::new(x + depth_x, base_y - depth_y),
                Pos2::new(x, base_y),
            ]
        };
        p.add(Shape::Path(PathShape {
            points: side_poly,
            closed: true,
            fill: mix(col, Color32::BLACK, if pal.is_light { 0.35 } else { 0.58 }),
            stroke: Stroke::new(1.0_f32, col.gamma_multiply(0.45)).into(),
        }));

        // 3D lit top cap.
        let top_poly = vec![
            Pos2::new(x, top_y),
            Pos2::new(x + depth_x, top_y - depth_y),
            Pos2::new(x + bar_w + depth_x, top_y - depth_y),
            Pos2::new(x + bar_w, top_y),
        ];
        p.add(Shape::Path(PathShape {
            points: top_poly,
            closed: true,
            fill: mix(col, pal.white, if pal.is_light { 0.15 } else { 0.42 }),
            stroke: Stroke::new(1.0_f32, pal.white.gamma_multiply(0.45)).into(),
        }));

        // Floating glowing peak cap above skyscraper.
        let py = base_y - ph - 5.0;
        p.line_segment(
            [Pos2::new(x, py), Pos2::new(x + bar_w, py)],
            Stroke::new(2.0_f32, pal.yellow),
        );
    }

    draw_floating_vectorscope(&p, rect, app, eng, pal, sc);
}

// ── Floating mini Stereo Vectorscope HUD (shared by 3D modes) ───────────────
fn draw_floating_vectorscope(
    p: &egui::Painter,
    stage: Rect,
    app: &App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) {
    let sz = (92.0 * sc).clamp(74.0, 128.0).round();
    if stage.width() < sz * 2.5 || stage.height() < sz * 1.4 {
        return;
    }
    let hud = Rect::from_min_size(
        Pos2::new(stage.max.x - sz - 10.0, stage.min.y + 10.0),
        Vec2::new(sz, sz),
    );
    p.rect_filled(hud, 0.0, pal.scope_bg.gamma_multiply(0.84));
    p.rect_stroke(
        hud,
        0.0,
        Stroke::new(1.0_f32, pal.lcyan.gamma_multiply(0.65)),
        egui::StrokeKind::Inside,
    );
    let center = hud.center();
    let r = (sz * 0.42).max(10.0);
    p.line_segment(
        [
            Pos2::new(center.x - r, center.y),
            Pos2::new(center.x + r, center.y),
        ],
        Stroke::new(1.0_f32, pal.panel_line_dim),
    );
    p.line_segment(
        [
            Pos2::new(center.x, center.y - r),
            Pos2::new(center.x, center.y + r),
        ],
        Stroke::new(1.0_f32, pal.panel_line_dim),
    );
    if eng.playing || eng.vis.pos != 0 {
        let n = 256usize;
        let mut left = vec![0.0_f32; n];
        let mut right = vec![0.0_f32; n];
        VisTap::latest(&eng.vis.left, eng.vis.pos, &mut left);
        VisTap::latest(&eng.vis.right, eng.vis.pos, &mut right);
        let mut pts = Vec::with_capacity(n / 2);
        for i in (0..n).step_by(2) {
            let side = (right[i] - left[i]) * std::f32::consts::FRAC_1_SQRT_2;
            let mid = (left[i] + right[i]) * std::f32::consts::FRAC_1_SQRT_2;
            pts.push(Pos2::new(
                center.x + side.clamp(-1.0, 1.0) * r,
                center.y - mid.clamp(-1.0, 1.0) * r,
            ));
        }
        p.add(Shape::line(
            pts,
            Stroke::new(1.2_f32, mapped(app.theme, 0x7CFFB0)),
        ));
    }
    p.text(
        Pos2::new(hud.min.x + 4.0, hud.min.y + 2.0),
        Align2::LEFT_TOP,
        "XY",
        font_mono((8.0 * sc).clamp(7.0, 10.0)),
        pal.lcyan,
    );
}

// ── Slim Clickable Channel VU Ribbon (shown beneath 3D modes) ───────────────
fn draw_channel_ribbon(
    ui: &mut Ui,
    rect: Rect,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) {
    let n = eng.module.channels.max(1);
    let p = ui.painter();
    p.rect_filled(rect, 0.0, pal.panel_bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line),
        egui::StrokeKind::Inside,
    );
    let cw = (rect.width() - 4.0) / n as f32;
    for i in 0..n {
        let cell = Rect::from_min_size(
            Pos2::new(rect.min.x + 2.0 + i as f32 * cw + 1.0, rect.min.y + 3.0),
            Vec2::new((cw - 2.0).max(8.0), rect.height() - 6.0),
        );
        let resp = ui.allocate_rect(cell, Sense::click());
        let muted = eng.is_muted_by_user(i);
        let solo = eng.solo.get(i).copied().unwrap_or(false);
        let col = if muted {
            pal.lred
        } else {
            rgb(channel_color(i))
        };
        let vu = if muted {
            0.0
        } else {
            eng.channel_vu(i).clamp(0.0, 1.0)
        };
        let cp = ui.painter();
        cp.rect_filled(cell, 0.0, pal.scope_bg);
        if vu > 0.02 {
            let bh = (cell.height() - 2.0) * vu;
            cp.rect_filled(
                Rect::from_min_size(
                    Pos2::new(cell.min.x + 1.0, cell.max.y - 1.0 - bh),
                    Vec2::new((cell.width() - 2.0).max(2.0), bh),
                ),
                0.0,
                col.gamma_multiply(0.55),
            );
        }
        cp.rect_stroke(
            cell,
            0.0,
            Stroke::new(
                1.0_f32,
                if solo {
                    pal.yellow
                } else if resp.hovered() {
                    pal.white
                } else {
                    pal.panel_line_dim
                },
            ),
            egui::StrokeKind::Inside,
        );
        cp.text(
            cell.center(),
            Align2::CENTER_CENTER,
            format!("{:02}", i + 1),
            font_mono((9.0 * sc).clamp(7.5, 11.0)),
            if muted {
                pal.lred
            } else if solo {
                pal.yellow
            } else {
                pal.white
            },
        );
        if resp.clicked() {
            let shift = ui.input(|i| i.modifiers.shift);
            *act = Some(if shift {
                Action::ChannelSolo(i)
            } else {
                Action::ChannelMute(i)
            });
        }
    }
}

// ── Mode 4: Classic Studio View (upgraded scopes + spectrum + stereo) ───────
#[allow(clippy::too_many_arguments)]
fn draw_classic_vis(
    ui: &mut Ui,
    rect: Rect,
    header_h: f32,
    gap: f32,
    mono_fs: f32,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) {
    let scopes_h = (rect.height() * 0.56).clamp(150.0, 420.0).round();
    let scopes_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), scopes_h));
    let bottom_y = scopes_rect.max.y + gap;
    let bottom_h = (rect.max.y - bottom_y).max(100.0);
    let spec_w = (rect.width() * 0.58).round();
    let spec_rect =
        Rect::from_min_size(Pos2::new(rect.min.x, bottom_y), Vec2::new(spec_w, bottom_h));
    let vec_rect = Rect::from_min_max(Pos2::new(spec_rect.max.x + gap, bottom_y), rect.max);

    let n = eng.module.channels.max(1);
    let s_inner = panel_frame(
        ui,
        scopes_rect,
        &format!("CHANNEL SCOPES  {n} CH"),
        pal.yellow,
        pal,
        header_h,
    );
    ui.painter().text(
        Pos2::new(scopes_rect.max.x - 8.0, scopes_rect.min.y + header_h * 0.5),
        Align2::RIGHT_CENTER,
        "click = mute · Shift+click = solo",
        font_ui((10.0 * sc).clamp(8.5, 12.0)),
        pal.dgray,
    );
    let (cols, rows) = scope_grid(n);
    let grid = s_inner.shrink(3.0);
    let cw = grid.width() / cols as f32;
    let ch = grid.height() / rows as f32;
    let mut buf = vec![0.0f32; VIS_LEN];

    for i in 0..n {
        let cell = Rect::from_min_size(
            Pos2::new(
                grid.min.x + (i % cols) as f32 * cw + 1.0,
                grid.min.y + (i / cols) as f32 * ch + 1.0,
            ),
            Vec2::new((cw - 2.0).max(10.0), (ch - 2.0).max(10.0)),
        );
        let resp = ui.allocate_rect(cell, Sense::click());
        let muted = eng.is_muted_by_user(i);
        let active = eng.playing && eng.channel_is_active(i) && !muted;
        let col = rgb(channel_color(i));
        let focused = i == app.cursor_channel;
        let p = ui.painter();
        p.rect_filled(cell, 0.0, pal.scope_bg);
        p.rect_stroke(
            cell,
            0.0,
            Stroke::new(
                1.0_f32,
                if focused {
                    pal.lblue
                } else {
                    pal.panel_line_dim
                },
            ),
            egui::StrokeKind::Inside,
        );
        let mid_y = cell.center().y;
        p.line_segment(
            [
                Pos2::new(cell.min.x + 1.0, mid_y),
                Pos2::new(cell.max.x - 1.0, mid_y),
            ],
            Stroke::new(1.0_f32, mix(pal.scope_bg, pal.panel_line, 0.30)),
        );
        if eng.playing && !muted {
            VisTap::latest(eng.vis.channel(i), eng.vis.pos, &mut buf);
            draw_trace_slice(p, cell.shrink(2.0), &buf, col, pal);
        } else {
            let line_col = if muted {
                mix(pal.lred, pal.scope_bg, 0.55)
            } else {
                mix(col, pal.scope_bg, 0.70)
            };
            p.line_segment(
                [
                    Pos2::new(cell.min.x + 3.0, mid_y),
                    Pos2::new(cell.max.x - 3.0, mid_y),
                ],
                Stroke::new(1.0_f32, line_col),
            );
        }
        let num_col = if muted {
            pal.lred
        } else if eng.solo.get(i).copied().unwrap_or(false) {
            pal.yellow
        } else {
            col
        };
        let mut lbl = format!("{:02}", i + 1);
        if muted {
            lbl.push_str(" MUTE");
        } else if active {
            let note = eng.channel_note(i);
            if note > 0 && note < NOTE_OFF && cell.width() > 60.0 {
                lbl.push(' ');
                lbl.push_str(&note_to_string(note));
            }
        }
        p.text(
            Pos2::new(cell.min.x + 4.0, cell.min.y + 3.0),
            Align2::LEFT_TOP,
            lbl,
            font_mono(mono_fs - 0.5),
            num_col,
        );
        if resp.clicked() {
            let shift = ui.input(|i| i.modifiers.shift);
            *act = Some(if shift {
                Action::ChannelSolo(i)
            } else {
                Action::ChannelMute(i)
            });
        }
    }

    let sp_inner = panel_frame(
        ui,
        spec_rect,
        "SPECTRUM ANALYZER",
        pal.yellow,
        pal,
        header_h,
    );
    draw_spectrum_bars(
        ui.painter(),
        sp_inner.shrink(3.0),
        &app.vis.bars,
        &app.vis.peaks,
        true,
        pal,
    );

    let v_inner = panel_frame(ui, vec_rect, "STEREO", pal.yellow, pal, header_h);
    draw_vectorscope(ui.painter(), v_inner.shrink(3.0), app, eng, pal, sc);
}

fn draw_vectorscope(
    p: &egui::Painter,
    rect: Rect,
    app: &App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) {
    let meter_h = (22.0 * sc).round();
    let scope_r = Rect::from_min_max(
        rect.min,
        Pos2::new(rect.max.x, (rect.max.y - meter_h).max(rect.min.y + 10.0)),
    );
    p.rect_filled(rect, 0.0, pal.scope_bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line_dim),
        egui::StrokeKind::Inside,
    );

    let size = scope_r.width().min(scope_r.height());
    let center = scope_r.center();
    let r = (size * 0.5 - 6.0).max(4.0);
    let guide_col = mix(pal.scope_bg, pal.panel_line, 0.35);
    p.line_segment(
        [
            Pos2::new(center.x - r, center.y + r),
            Pos2::new(center.x + r, center.y - r),
        ],
        Stroke::new(1.0_f32, guide_col),
    );
    p.line_segment(
        [
            Pos2::new(center.x - r, center.y - r),
            Pos2::new(center.x + r, center.y + r),
        ],
        Stroke::new(1.0_f32, guide_col),
    );
    p.line_segment(
        [
            Pos2::new(center.x, center.y - r),
            Pos2::new(center.x, center.y + r),
        ],
        Stroke::new(1.0_f32, mix(pal.scope_bg, pal.panel_line, 0.25)),
    );
    let label_f = font_mono((9.5 * sc).clamp(8.5, 11.5));
    p.text(
        Pos2::new(center.x - r, center.y - r),
        Align2::LEFT_TOP,
        "L",
        label_f.clone(),
        pal.dgray,
    );
    p.text(
        Pos2::new(center.x + r, center.y - r),
        Align2::RIGHT_TOP,
        "R",
        label_f.clone(),
        pal.dgray,
    );
    p.text(
        Pos2::new(center.x, scope_r.min.y + 2.0),
        Align2::CENTER_TOP,
        "M",
        label_f.clone(),
        pal.dgray,
    );

    if eng.playing || eng.vis.pos != 0 {
        let n = 1024;
        let mut left = vec![0.0f32; n];
        let mut right = vec![0.0f32; n];
        VisTap::latest(&eng.vis.left, eng.vis.pos, &mut left);
        VisTap::latest(&eng.vis.right, eng.vis.pos, &mut right);
        let trace_col = mapped(app.theme, 0x7CFFB0);
        const CHUNK: usize = 32;
        let mut start = 0usize;
        while start < n {
            let end = (start + CHUNK + 1).min(n);
            let mut pts = Vec::with_capacity(end - start);
            for i in start..end {
                let side = (right[i] - left[i]) * std::f32::consts::FRAC_1_SQRT_2;
                let mid = (left[i] + right[i]) * std::f32::consts::FRAC_1_SQRT_2;
                pts.push(Pos2::new(
                    center.x + side.clamp(-1.0, 1.0) * r,
                    center.y - mid.clamp(-1.0, 1.0) * r,
                ));
            }
            let age = ((start + end) as f32 * 0.5) / n as f32;
            let alpha = 0.25 + 0.6 * age;
            p.add(Shape::line(
                pts,
                Stroke::new(1.0_f32, trace_col.gamma_multiply(alpha)),
            ));
            start += CHUNK;
        }
    }

    let mx = rect.min.x + 8.0;
    let mw = (rect.width() - 16.0).max(20.0);
    let my = scope_r.max.y + 2.0;
    p.text(
        Pos2::new(mx, my),
        Align2::LEFT_TOP,
        "-1",
        label_f.clone(),
        pal.dgray,
    );
    p.text(
        Pos2::new(mx + mw * 0.5, my),
        Align2::CENTER_TOP,
        "COR",
        label_f.clone(),
        pal.dgray,
    );
    p.text(
        Pos2::new(mx + mw, my),
        Align2::RIGHT_TOP,
        "+1",
        label_f,
        pal.dgray,
    );
    let bar = Rect::from_min_size(Pos2::new(mx, my + 12.0), Vec2::new(mw, 5.0));
    p.rect_filled(bar, 0.0, pal.panel_bg);
    p.line_segment(
        [
            Pos2::new(bar.center().x, bar.min.y - 1.0),
            Pos2::new(bar.center().x, bar.max.y + 1.0),
        ],
        Stroke::new(1.0_f32, pal.dgray),
    );
    let c = app.vis.correlation.clamp(-1.0, 1.0);
    let px = bar.min.x + (c + 1.0) * 0.5 * bar.width();
    let col = if c < 0.0 {
        pal.lred
    } else if c < 0.3 {
        pal.yellow
    } else {
        pal.lgreen
    };
    p.rect_filled(
        Rect::from_center_size(Pos2::new(px, bar.center().y), Vec2::new(4.0, 8.0)),
        0.0,
        col,
    );
}
