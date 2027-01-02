//! Shared real-resolution vector `egui` shell for LoomTrak Studio.
//!
//! Draws the persistent top transport bar, deck (instrument/module/order matrix),
//! screen tabs bar, right sidebar (instruments/audio/mixer/inspector), status bar,
//! and floating native popup menus (Theme, Pattern, Chord Type, Scale), delegating
//! the main workspace area to [`super::screens::draw_screen`].

use egui::{Align2, Color32, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

use crate::engine::{
    Engine, PlayMode, DEFAULT_CHANNEL_PAN, DEFAULT_CHANNEL_WIDTH, MAX_CHANNEL_VOLUME,
    MAX_CHANNEL_WIDTH, MAX_MASTER_VOLUME,
};
use crate::model::{
    note_label, note_to_string, InstrumentLane, LaneRef, LoopType, PatternLane, DEFAULT_ROWS,
    MAX_INSTRUMENTS, NOTE_OFF,
};
use crate::ui::app::{
    Action, App, CopyScope, Dialog, EnvKind, InstrumentDrag, InstrumentDropTarget, MixerMode,
    Screen, CHORD_TYPES, FOLLOW_PAUSED_HINT, JAM_ROOT_NAMES,
};
use crate::ui::fb::{take_chars, SCREEN_H, SCREEN_W};
use crate::ui::layout::{
    visible_scroll_offset, ScaleMenuAnchor, PATTERN_MENU_VISIBLE, SCALE_MENU_VISIBLE,
};
use crate::ui::settings::PanelLayout;
use crate::ui::theme::ALL_THEMES;
use crate::ui::{tutorial, visualizer};

use super::screens;
use super::theme::{
    apply_visuals, classic_group_accent, classic_pattern_color, font_mono, font_ui, font_ui_bold,
    mapped, mix, Palette, Tokens,
};
use super::widgets::{
    bevel_button, draw_amp_contour_preview, draw_beat_leds, draw_bevel, draw_env_preview,
    draw_icon, draw_instrument_waveform_preview, draw_led_slit, draw_model_preview,
    draw_override_star, draw_scope_ring, draw_spectrum_bars, draw_theme_texture,
    draw_triangle_down, draw_triangle_right, draw_triangle_up, draw_vu_bar_ex, icon_button,
    mixer_bar, mono_box, panel_frame, peak_hold_step, popup_backdrop, popup_menu,
    scroll_wheel_steps, VectorIcon,
};

fn deck_collapsed_key() -> egui::Id {
    egui::Id::unique("lt_deck_collapsed")
}

fn sidebar_collapsed_key() -> egui::Id {
    egui::Id::unique("lt_sidebar_collapsed")
}

fn panel_layout_key() -> egui::Id {
    egui::Id::unique("lt_panel_layout")
}

/// Store the saved main-screen splitter proportions in `egui` context data.
pub fn store_panel_layout(ctx: &egui::Context, layout: PanelLayout) {
    ctx.data_mut(|d| d.insert_temp(panel_layout_key(), layout));
}

/// Read the current main-screen splitter proportions from `egui` context data.
pub fn load_panel_layout(ctx: &egui::Context) -> PanelLayout {
    ctx.data(|d| d.get_temp::<PanelLayout>(panel_layout_key()))
        .unwrap_or_default()
}

pub(crate) fn frac_to_permille(frac: f32) -> u16 {
    (frac * 1000.0).round().clamp(50.0, 950.0) as u16
}

pub(crate) fn resolve_split_px(
    saved: Option<u16>,
    total: f32,
    default_px: f32,
    min_px: f32,
    max_px: f32,
) -> f32 {
    let hi = max_px.max(min_px);
    let raw = match saved {
        Some(pm) if total > 1.0 => (pm as f32 / 1000.0) * total,
        _ => default_px,
    };
    raw.clamp(min_px, hi).round()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SplitterEvent {
    None,
    Drag(f32),
    Reset,
}

/// Draw a sleek DAW-style draggable splitter handle along a panel seam.
/// `horizontal == false` draws a vertical bar (resizes left/right width);
/// `horizontal == true` draws a horizontal bar (resizes top/bottom height).
pub(crate) fn panel_splitter(
    ui: &mut Ui,
    app: &mut App,
    id_salt: &'static str,
    hit_rect: Rect,
    horizontal: bool,
    pal: &Palette,
    interactive: bool,
) -> SplitterEvent {
    if !interactive || !hit_rect.is_positive() {
        return SplitterEvent::None;
    }
    let resp = ui.interact(
        hit_rect,
        egui::Id::unique(("lt_split", id_salt)),
        Sense::click_and_drag(),
    );
    let hovered = resp.hovered();
    let dragged = resp.dragged();

    if hovered || dragged {
        ui.ctx().set_cursor_icon(if horizontal {
            egui::CursorIcon::ResizeVertical
        } else {
            egui::CursorIcon::ResizeHorizontal
        });
        app.hover_hint = Some("Drag to resize panel (double-click to reset)".into());
        ui.ctx().request_repaint();

        let color = if dragged { pal.lcyan } else { pal.cyan };
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique(("lt_split_paint", id_salt)),
        ));
        let c = hit_rect.center();
        if horizontal {
            let line = Rect::from_center_size(c, Vec2::new(hit_rect.width(), 2.0));
            painter.rect_filled(line, 0.0, color);
            for dx in [-10.0, 0.0, 10.0] {
                painter.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x + dx, c.y), Vec2::splat(2.0)),
                    0.0,
                    pal.white,
                );
            }
        } else {
            let line = Rect::from_center_size(c, Vec2::new(2.0, hit_rect.height()));
            painter.rect_filled(line, 0.0, color);
            for dy in [-10.0, 0.0, 10.0] {
                painter.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x, c.y + dy), Vec2::splat(2.0)),
                    0.0,
                    pal.white,
                );
            }
        }
    }

    if resp.double_clicked() {
        SplitterEvent::Reset
    } else if dragged {
        let delta = if horizontal {
            resp.drag_delta().y
        } else {
            resp.drag_delta().x
        };
        if delta.abs() > 0.0 {
            SplitterEvent::Drag(delta)
        } else {
            SplitterEvent::None
        }
    } else {
        SplitterEvent::None
    }
}

fn store_anchor_rect(ctx: &egui::Context, key: &'static str, rect: Rect) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("lt_anchor_rect", key)), rect));
}

fn load_anchor_rect(ctx: &egui::Context, key: &'static str) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<Rect>(egui::Id::unique(("lt_anchor_rect", key))))
}

fn clamp_popup_pos(pos: Pos2, size: Vec2, win: Rect) -> Pos2 {
    let margin = 4.0;
    let max_x = (win.max.x - size.x - margin).max(win.min.x + margin);
    let max_y = (win.max.y - size.y - margin).max(win.min.y + margin);
    Pos2::new(
        pos.x.clamp(win.min.x + margin, max_x),
        pos.y.clamp(win.min.y + margin, max_y),
    )
}

fn title_scroll_offset(text_w: f32, avail: f32, elapsed: f32) -> f32 {
    if text_w <= avail {
        return 0.0;
    }
    const SPEED: f32 = 22.0;
    const HOLD: f32 = 1.4;
    const GAP: f32 = 24.0;
    let scroll_secs = (text_w + GAP) / SPEED;
    let cycle = HOLD + scroll_secs;
    let t = elapsed.rem_euclid(cycle);
    if t < HOLD {
        0.0
    } else {
        ((t - HOLD) * SPEED).min(text_w + GAP)
    }
}

fn set_hover_hint(app: &mut App, resp: &Response, action: &Action) {
    if resp.hovered() {
        app.hover_hint = app.hotspot_hint(action);
        app.hover_action = Some(action.clone());
    }
}

fn stop_preview_for_shell(app: &mut App) {
    let should_stop = {
        let eng = app.lock();
        eng.row_preview_active()
            || app.pattern_preview_active
            || app.preview_active
            || app.sample_preview_active
            || app.midi_preview_owned
    };
    if should_stop {
        app.lock().stop_preview();
    }
    app.pattern_preview_active = false;
    app.preview_active = false;
    app.sample_preview_active = false;
    app.preview_cursor = None;
    app.preview_scrub_active = false;
    app.preview_note = None;
    app.midi_preview_owned = false;
    app.midi_active_note = None;
}

fn instrument_slot_label(module: &crate::model::Module, idx: usize) -> String {
    let name = module
        .instruments
        .get(idx)
        .map(|ins| {
            if !ins.name.is_empty() {
                ins.name.as_str()
            } else if let Some(s) = ins.samples.iter().find(|s| !s.name.is_empty()) {
                s.name.as_str()
            } else if ins.has_samples() {
                "(unnamed)"
            } else {
                "--"
            }
        })
        .unwrap_or("--");
    format!("{:02X} {}", idx + 1, take_chars(name, 20))
}

fn set_instrument_drag_status_for_shell(
    app: &mut App,
    module: &crate::model::Module,
    drag: InstrumentDrag,
) {
    let label = instrument_slot_label(module, drag.from);
    let group_name = drag
        .target
        .and_then(|t| t.group.and_then(|gi| module.instrument_groups.get(gi)))
        .map(|g| g.name.as_str());
    let msg = match drag.target {
        None => format!("Moving {label} - drop on a group or row (Esc cancels)"),
        Some(_) if group_name.is_some() => format!(
            "Moving {label} -> group '{}' (drop to place, Esc cancels)",
            group_name.unwrap_or_default()
        ),
        Some(_) => format!("Moving {label} -> ungrouped (drop to place, Esc cancels)"),
    };
    app.set_status(msg);
}

fn audio_peak_color(eng: &Engine, db: f32, pal: &Palette) -> Color32 {
    if db <= -99.0 {
        pal.dgray
    } else if eng.hard_clip_frames_display() > 0 {
        pal.lred
    } else if !eng.limiter_enabled() {
        pal.yellow
    } else {
        pal.lgreen
    }
}

fn draw_dsp_bar(p: &egui::Painter, rect: Rect, frac: f32, pal: &Palette) {
    if rect.width() <= 2.0 || rect.height() <= 2.0 {
        return;
    }
    p.rect_filled(rect, 0.0, pal.scope_bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line_dim),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(1.0);
    let filled = (frac.clamp(0.0, 1.0) * inner.width()).round();
    if filled <= 0.0 {
        return;
    }
    let g_end = inner.width() * 0.60;
    let y_end = inner.width() * 0.85;
    let g_w = filled.min(g_end);
    if g_w > 0.0 {
        p.rect_filled(
            Rect::from_min_size(inner.min, Vec2::new(g_w, inner.height())),
            0.0,
            pal.lgreen,
        );
    }
    if filled > g_end {
        let y_w = (filled - g_end).min(y_end - g_end);
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(inner.min.x + g_end, inner.min.y),
                Vec2::new(y_w, inner.height()),
            ),
            0.0,
            pal.yellow,
        );
    }
    if filled > y_end {
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(inner.min.x + y_end, inner.min.y),
                Vec2::new(filled - y_end, inner.height()),
            ),
            0.0,
            pal.lred,
        );
    }
}

/// Interactive classic vertical scrollbar (track + draggable thumb).
/// Returns `Some(new_scroll)` when clicked or dragged.
fn scrollbar_v(
    ui: &mut Ui,
    rect: Rect,
    total: usize,
    visible: usize,
    scroll: usize,
    pal: &Palette,
) -> Option<usize> {
    let p = ui.painter();
    p.rect_filled(rect, 0.0, pal.scope_bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line_dim),
        egui::StrokeKind::Inside,
    );
    let max_scroll = total.saturating_sub(visible);
    if total == 0 || max_scroll == 0 || rect.height() <= 6.0 {
        return None;
    }
    let inner = rect.shrink(1.0);
    let thumb_h = (inner.height() * (visible as f32 / total as f32))
        .max(10.0)
        .min(inner.height());
    let travel = (inner.height() - thumb_h).max(0.0);
    let clamped = scroll.min(max_scroll);
    let thumb_y = inner.min.y + travel * (clamped as f32 / max_scroll as f32);
    let thumb = Rect::from_min_size(
        Pos2::new(inner.min.x, thumb_y),
        Vec2::new(inner.width(), thumb_h),
    );
    let resp = ui.allocate_rect(rect, Sense::click_and_drag());
    let active = resp.hovered() || resp.dragged();
    let p = ui.painter();
    p.rect_filled(thumb, 0.0, if active { pal.lcyan } else { pal.panel_line });
    draw_bevel(
        p,
        thumb,
        if active { pal.white } else { pal.btn_hi },
        pal.btn_lo,
    );

    if (resp.clicked() || resp.dragged()) && travel > 0.0 {
        if let Some(pos) = resp.interact_pointer_pos() {
            let frac = ((pos.y - inner.min.y - thumb_h * 0.5) / travel).clamp(0.0, 1.0);
            let next = (frac * max_scroll as f32).round() as usize;
            if next != clamped {
                return Some(next);
            }
        }
    }
    None
}

/// Interactive classic horizontal scrollbar (track + draggable thumb).
/// Returns `Some(new_scroll)` when clicked or dragged.
fn scrollbar_h(
    ui: &mut Ui,
    rect: Rect,
    total: usize,
    visible: usize,
    scroll: usize,
    pal: &Palette,
) -> Option<usize> {
    let p = ui.painter();
    p.rect_filled(rect, 0.0, pal.scope_bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line_dim),
        egui::StrokeKind::Inside,
    );
    let max_scroll = total.saturating_sub(visible);
    if total == 0 || max_scroll == 0 || rect.width() <= 6.0 {
        return None;
    }
    let inner = rect.shrink(1.0);
    let thumb_w = (inner.width() * (visible as f32 / total as f32))
        .max(12.0)
        .min(inner.width());
    let travel = (inner.width() - thumb_w).max(0.0);
    let clamped = scroll.min(max_scroll);
    let thumb_x = inner.min.x + travel * (clamped as f32 / max_scroll as f32);
    let thumb = Rect::from_min_size(
        Pos2::new(thumb_x, inner.min.y),
        Vec2::new(thumb_w, inner.height()),
    );
    let resp = ui.allocate_rect(rect, Sense::click_and_drag());
    let active = resp.hovered() || resp.dragged();
    let p = ui.painter();
    p.rect_filled(thumb, 0.0, if active { pal.lcyan } else { pal.panel_line });
    draw_bevel(
        p,
        thumb,
        if active { pal.white } else { pal.btn_hi },
        pal.btn_lo,
    );

    if (resp.clicked() || resp.dragged()) && travel > 0.0 {
        if let Some(pos) = resp.interact_pointer_pos() {
            let frac = ((pos.x - inner.min.x - thumb_w * 0.5) / travel).clamp(0.0, 1.0);
            let next = (frac * max_scroll as f32).round() as usize;
            if next != clamped {
                return Some(next);
            }
        }
    }
    None
}

/// Draw the full native LoomTrak Studio shell and active screen.
/// Returns `true` if any action mutated state (so the host syncs the render shadow).
pub fn draw_native_shell(ui: &mut Ui, app: &mut App, eng: &Engine) -> bool {
    let ctx_owned = ui.ctx().clone();
    let ctx: &egui::Context = &ctx_owned;
    let mut dirty = false;
    let pal = Palette::from_theme(app.theme);
    apply_visuals(ctx, &pal);

    let win = ctx.viewport_rect();
    let ui_scale = (win.height() / 720.0).clamp(0.88, 1.38);
    let tok = Tokens::from_scale(ui_scale);
    let top_h = (26.0 * ui_scale).round();
    let status_h = (22.0 * ui_scale).round();
    let interactive_splits = app.dialog.is_none() && app.help.overlay.is_none();
    let mut layout = load_panel_layout(ctx);
    let mut layout_changed = false;

    let sidebar_default_w = (win.width() * 0.26).clamp(270.0, 390.0).round();
    let sidebar_min_w = 210.0;
    let sidebar_max_w = (win.width() - 380.0)
        .max(sidebar_min_w)
        .min((win.width() * 0.55).max(sidebar_min_w));
    let sidebar_w = resolve_split_px(
        layout.sidebar_w,
        win.width(),
        sidebar_default_w,
        sidebar_min_w,
        sidebar_max_w,
    );

    egui::Panel::top("lt_top_bar")
        .show_separator_line(false)
        .exact_size(top_h)
        .frame(egui::Frame::NONE.fill(pal.top_bar_bg))
        .show(ui, |ui| {
            dirty |= draw_top_bar(ui, app, eng, &pal, top_h, ui_scale);
        });

    let deck_collapsed = ctx
        .data(|d| d.get_temp::<bool>(deck_collapsed_key()))
        .unwrap_or(false);
    let sidebar_collapsed = ctx
        .data(|d| d.get_temp::<bool>(sidebar_collapsed_key()))
        .unwrap_or(false);

    let mut status_rect = Rect::NOTHING;
    egui::Panel::bottom("lt_status_bar")
        .show_separator_line(false)
        .exact_size(status_h)
        .frame(egui::Frame::NONE.fill(pal.panel_bg))
        .show(ui, |ui| {
            status_rect = ui.max_rect();
        });

    if !sidebar_collapsed {
        egui::Panel::right("lt_sidebar")
            .show_separator_line(false)
            .exact_size(sidebar_w)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(pal.bg))
            .show(ui, |ui| {
                dirty |= draw_sidebar(ui, app, eng, &pal, ui_scale);
            });
    }

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(pal.bg))
        .show(ui, |ui| {
            let full = ui.available_rect_before_wrap();
            draw_theme_texture(ui.painter(), full, &pal, app.theme, app.reduced_motion);
            let tabs_h = (26.0 * ui_scale).round();
            let gap = tok.gap.min(4.0);

            let (tabs_rect, content_rect) = if deck_collapsed {
                let tr = Rect::from_min_size(full.min, Vec2::new(full.width(), tabs_h));
                let cr = Rect::from_min_max(Pos2::new(full.min.x, tr.max.y + gap), full.max);
                (tr, cr)
            } else {
                let deck_default_h = (128.0 * ui_scale).clamp(112.0, 172.0).round();
                let deck_min_h = (90.0 * ui_scale).round();
                let deck_max_h = (full.height() - tabs_h - 140.0)
                    .max(deck_min_h)
                    .min((full.height() * 0.55).max(deck_min_h));
                let deck_h = resolve_split_px(
                    layout.deck_h,
                    full.height(),
                    deck_default_h,
                    deck_min_h,
                    deck_max_h,
                );
                let deck_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), deck_h));
                let tr = Rect::from_min_size(
                    Pos2::new(full.min.x, deck_rect.max.y + gap),
                    Vec2::new(full.width(), tabs_h),
                );
                let cr = Rect::from_min_max(Pos2::new(full.min.x, tr.max.y + gap), full.max);
                let split_r = Rect::from_center_size(
                    Pos2::new(full.center().x, deck_rect.max.y + gap * 0.5),
                    Vec2::new(full.width(), 7.0),
                );
                match panel_splitter(ui, app, "deck_h", split_r, true, &pal, interactive_splits) {
                    SplitterEvent::Drag(dy) => {
                        let new_h = (deck_h + dy).clamp(deck_min_h, deck_max_h);
                        layout.deck_h = Some(frac_to_permille(new_h / full.height().max(1.0)));
                        layout_changed = true;
                        dirty = true;
                    }
                    SplitterEvent::Reset => {
                        layout.deck_h = None;
                        layout_changed = true;
                        dirty = true;
                    }
                    SplitterEvent::None => {}
                }
                dirty |= draw_deck(ui, deck_rect, app, eng, &pal, ui_scale);
                (tr, cr)
            };

            dirty |= draw_tabs(ui, tabs_rect, app, eng, &pal, ui_scale);
            dirty |= screens::draw_screen(ui, content_rect, app, eng, &pal, ui_scale);
        });

    if !sidebar_collapsed && interactive_splits {
        let seam_x = (win.max.x - sidebar_w).round();
        let seam_h = (win.height() - top_h - status_h).max(0.0);
        if seam_h > 4.0 {
            egui::Area::new(egui::Id::unique("lt_sidebar_splitter_area"))
                .order(egui::Order::Foreground)
                .fixed_pos(Pos2::new(seam_x - 2.0, top_h))
                .show(ctx, |ui| {
                    let hit =
                        Rect::from_min_size(Pos2::new(seam_x - 2.0, top_h), Vec2::new(7.0, seam_h));
                    match panel_splitter(ui, app, "sidebar_w", hit, false, &pal, true) {
                        SplitterEvent::Drag(dx) => {
                            let new_w = (sidebar_w - dx).clamp(sidebar_min_w, sidebar_max_w);
                            layout.sidebar_w = Some(frac_to_permille(new_w / win.width().max(1.0)));
                            layout_changed = true;
                            dirty = true;
                        }
                        SplitterEvent::Reset => {
                            layout.sidebar_w = None;
                            layout_changed = true;
                            dirty = true;
                        }
                        SplitterEvent::None => {}
                    }
                });
        }
    }

    if layout_changed {
        let mut latest = load_panel_layout(ctx);
        if layout.sidebar_w != latest.sidebar_w {
            latest.sidebar_w = layout.sidebar_w;
        }
        if layout.deck_h != latest.deck_h {
            latest.deck_h = layout.deck_h;
        }
        store_panel_layout(ctx, latest);
    }

    // Paint status bar after panels & active screen so same-frame hover hints display immediately.
    if status_rect.is_positive() {
        let p = ctx
            .layer_painter(egui::LayerId::new(
                egui::Order::Middle,
                egui::Id::unique("lt_status_bar_paint"),
            ))
            .with_clip_rect(status_rect);
        draw_status_bar(&p, status_rect, app, eng, &pal, ui_scale);
    }

    if app.dialog.is_none() && app.help.overlay.is_none() {
        dirty |= draw_open_popups(ctx, app, eng, &pal, ui_scale);
    }
    if app.dialog.is_some() {
        dirty |= super::dialogs::draw_active_dialog(ctx, app, eng, &pal, ui_scale);
    }
    dirty |= super::dialogs::draw_fit_scale_dialog(ctx, app, eng, &pal, ui_scale);
    dirty |= super::dialogs::draw_vis_and_manual_dialogs(ctx, app, eng, &pal, ui_scale);
    if app.help.overlay.is_some() {
        dirty |= super::dialogs::draw_context_help(ctx, app, &pal, ui_scale);
    }
    dirty
}

#[allow(clippy::too_many_arguments)]
fn transport_icon_label_button(
    ui: &mut Ui,
    icon: VectorIcon,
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
    let icon_sz = (min_size.y * 0.54).clamp(8.0, 12.0);
    let icon_gap = 4.0;
    let w = (icon_sz + icon_gap + galley.size().x + 10.0).max(min_size.x);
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
    let content_col = if active {
        fg.unwrap_or(pal.yellow)
    } else if hovered {
        pal.white
    } else {
        fg.unwrap_or(pal.lgray)
    };
    let (hi, lo) = if active || resp.is_pointer_button_down_on() {
        (pal.btn_lo, pal.btn_hi)
    } else if hovered {
        (pal.yellow, pal.btn_lo)
    } else {
        (pal.btn_hi, pal.btn_lo)
    };
    let p = ui.painter();
    p.rect_filled(rect, 0.0, bg);
    draw_bevel(p, rect, hi, lo);
    let total_w = icon_sz + icon_gap + galley.size().x;
    let start_x = rect.center().x - total_w * 0.5;
    draw_icon(
        p,
        Pos2::new(start_x + icon_sz * 0.5, rect.center().y),
        icon_sz,
        icon,
        content_col,
    );
    p.galley(
        Pos2::new(
            start_x + icon_sz + icon_gap,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        content_col,
    );
    resp
}

fn draw_top_bar(
    ui: &mut Ui,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    bar_h: f32,
    sc: f32,
) -> bool {
    let mut dirty = false;
    let rect = ui.max_rect();
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0_f32, pal.panel_line),
    );

    let tok = Tokens::from_scale(sc);
    let btn_h = (bar_h - 6.0).max(16.0);
    let fs = (11.5 * sc).clamp(10.0, 15.0);
    let gap = tok.gap;
    let cy = rect.center().y;
    let mut act = None;

    let mut lx = rect.min.x + 6.0;
    let right_limit = rect.max.x - 4.0;

    let deck_collapsed = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(deck_collapsed_key()))
        .unwrap_or(false);
    let sidebar_collapsed = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(sidebar_collapsed_key()))
        .unwrap_or(false);

    let vis_dialog_open = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(egui::Id::unique(super::dialogs::VIS_DIALOG_OPEN_ID)))
        .unwrap_or(false);
    let manual_dialog_open = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(egui::Id::unique(super::dialogs::MANUAL_DIALOG_OPEN_ID)))
        .unwrap_or(false);

    // Right-side utility buttons are measured first so the left side never pushes them off-screen.
    enum RightItem {
        Text(&'static str, f32, Action, Option<Color32>, bool),
        OverlayToggle {
            label: &'static str,
            min_w: f32,
            fg: Option<Color32>,
            active: bool,
            hint: &'static str,
            is_vis: bool,
        },
        PanelToggle {
            icon: VectorIcon,
            active: bool,
            hint: &'static str,
            is_deck: bool,
        },
    }
    let right_specs = [
        RightItem::Text(
            "? F1",
            42.0 * sc,
            Action::OpenContextHelp,
            Some(pal.lcyan),
            false,
        ),
        RightItem::Text(
            "THEME",
            52.0 * sc,
            Action::ThemeMenu,
            Some(pal.yellow),
            app.theme_menu_open,
        ),
        RightItem::PanelToggle {
            icon: VectorIcon::PanelRight,
            active: !sidebar_collapsed,
            hint: "Toggle sidebar panel",
            is_deck: false,
        },
        RightItem::PanelToggle {
            icon: VectorIcon::PanelTop,
            active: !deck_collapsed,
            hint: "Toggle deck panel",
            is_deck: true,
        },
        RightItem::Text("PAT WAV", 62.0 * sc, Action::ExportPatternWav, None, false),
        RightItem::Text("RESCAN", 56.0 * sc, Action::RescanMidi, None, false),
        RightItem::OverlayToggle {
            label: "MANUAL",
            min_w: 58.0 * sc,
            fg: if manual_dialog_open {
                Some(pal.yellow)
            } else {
                None
            },
            active: manual_dialog_open,
            hint: "Open manual & shortcut reference dialog",
            is_vis: false,
        },
        RightItem::OverlayToggle {
            label: "VIS",
            min_w: 38.0 * sc,
            fg: if vis_dialog_open {
                Some(pal.yellow)
            } else {
                Some(pal.lcyan)
            },
            active: vis_dialog_open,
            hint: "Open Visualizer Lab dialog (Ctrl+K)",
            is_vis: true,
        },
    ];
    let mut right_rects: Vec<(Rect, RightItem)> = Vec::new();
    let mut rx = right_limit;
    for item in right_specs {
        let w = match &item {
            RightItem::Text(label, bw, _, _, _) => {
                let g = ui.painter().layout_no_wrap(
                    (*label).to_string(),
                    font_ui_bold(fs - 1.0),
                    pal.white,
                );
                (g.size().x + 12.0).max(*bw)
            }
            RightItem::OverlayToggle { label, min_w, .. } => {
                let g = ui.painter().layout_no_wrap(
                    (*label).to_string(),
                    font_ui_bold(fs - 1.0),
                    pal.white,
                );
                (g.size().x + 12.0).max(*min_w)
            }
            RightItem::PanelToggle { is_deck, .. } => {
                let lbl = if *is_deck { "DECK" } else { "PANEL" };
                let g =
                    ui.painter()
                        .layout_no_wrap(lbl.to_string(), font_ui_bold(fs - 1.0), pal.white);
                g.size().x + 32.0 * sc
            }
        };
        let br = Rect::from_min_size(Pos2::new(rx - w, cy - btn_h * 0.5), Vec2::new(w, btn_h));
        right_rects.push((br, item));
        rx -= w + gap;
    }

    // Reserve minimum transport width so narrow windows gracefully trim utility buttons or title width.
    let brand_font = font_ui_bold(fs + 1.0);
    let loom_g = ui
        .painter()
        .layout_no_wrap("Loom".to_string(), brand_font.clone(), pal.lcyan);
    let trak_g = ui
        .painter()
        .layout_no_wrap("Trak".to_string(), brand_font.clone(), pal.yellow);
    let studio_g = ui
        .painter()
        .layout_no_wrap(" Studio".to_string(), brand_font, pal.white);
    let brand_w = loom_g.size().x + trak_g.size().x + studio_g.size().x + 2.0;
    let brand_r = Rect::from_min_size(Pos2::new(lx, cy - btn_h * 0.5), Vec2::new(brand_w, btn_h));
    let p = ui.painter();
    let ty = cy - loom_g.size().y * 0.5;
    let bx1 = brand_r.min.x + loom_g.size().x;
    let bx2 = bx1 + trak_g.size().x;
    p.galley(Pos2::new(brand_r.min.x, ty), loom_g, pal.lcyan);
    p.galley(Pos2::new(bx1, ty), trak_g, pal.yellow);
    p.galley(Pos2::new(bx2, ty), studio_g, pal.white);
    let brand_resp = ui.allocate_rect(brand_r, Sense::click());
    set_hover_hint(app, &brand_resp, &Action::OpenWelcome);
    if brand_resp.clicked() {
        act = Some(Action::OpenWelcome);
    }
    lx = brand_r.max.x + gap + 2.0;

    let is_linear = eng.module.linear();

    // Classic Amiga Paula 4-channel chip badge when running in Amiga period mode.
    if !is_linear {
        let paula_r = Rect::from_min_size(
            Pos2::new(lx, cy - btn_h * 0.42),
            Vec2::new(52.0 * sc, (btn_h * 0.84).max(12.0)),
        );
        let paula_col = mapped(app.theme, 0x99BBDD);
        ui.painter().rect_filled(
            paula_r,
            0.0,
            mix(
                pal.scope_bg,
                paula_col,
                if pal.is_light { 0.14 } else { 0.18 },
            ),
        );
        ui.painter().rect_stroke(
            paula_r,
            0.0,
            Stroke::new(1.0_f32, paula_col),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            paula_r.center(),
            Align2::CENTER_CENTER,
            "PAULA 4CH",
            font_mono((fs - 2.5).max(7.0)),
            if pal.is_light { pal.lblue } else { paula_col },
        );
        lx = paula_r.max.x + gap;
    }

    let has_folder_nav = matches!(app.song_folder_nav, Some((_, total)) if total > 1);
    let nav_reserve = if has_folder_nav {
        (20.0 * sc + gap) * 2.0
    } else {
        0.0
    };
    let icon_only_w = (btn_h + 6.0).round();
    let transport_w = (58.0 + 48.0 + 50.0) * sc + icon_only_w * 2.0 + gap * 5.0 + 6.0;
    let state_reserve = 64.0 * sc;

    // Determine which right-side buttons fit without colliding with transport controls.
    let min_title_w = 88.0 * sc;
    let needed_left = (lx - rect.min.x) + min_title_w + nav_reserve + transport_w + state_reserve;
    let mut visible_right_end = right_rects.len();
    while visible_right_end > 4 {
        let rightmost_left = right_rects[visible_right_end - 1].0.min.x;
        if rect.min.x + needed_left <= rightmost_left - gap {
            break;
        }
        visible_right_end -= 1;
    }
    let right_bound = if visible_right_end > 0 {
        right_rects[visible_right_end - 1].0.min.x - gap
    } else {
        right_limit
    };

    let avail_for_title = (right_bound - lx - nav_reserve - transport_w - state_reserve).max(0.0);
    let title_w = avail_for_title.clamp(70.0_f32.min(avail_for_title), 260.0 * sc);
    if title_w >= 48.0 {
        let base_title = if !eng.module.name.is_empty() {
            eng.module.name.as_str()
        } else if let Some(pth) = &eng.module.path {
            pth.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("untitled")
        } else {
            "untitled"
        };
        let title_rect =
            Rect::from_min_size(Pos2::new(lx, cy - btn_h * 0.5), Vec2::new(title_w, btn_h));
        let title_resp = ui.allocate_rect(title_rect, Sense::click());
        set_hover_hint(app, &title_resp, &Action::SongList);
        let p = ui.painter();
        let bg = if title_resp.hovered() {
            mix(pal.scope_bg, pal.white, 0.08)
        } else {
            pal.scope_bg
        };
        p.rect_filled(title_rect, 0.0, bg);
        draw_bevel(
            p,
            title_rect,
            if title_resp.hovered() {
                pal.yellow
            } else {
                pal.btn_lo
            },
            if title_resp.hovered() {
                pal.yellow
            } else {
                pal.btn_hi
            },
        );

        let chevron_area = 16.0 * sc;
        let text_clip = Rect::from_min_max(
            Pos2::new(title_rect.min.x + 5.0, title_rect.min.y + 1.0),
            Pos2::new(
                (title_rect.max.x - chevron_area).max(title_rect.min.x + 6.0),
                title_rect.max.y - 1.0,
            ),
        );
        let name_g = p.layout_no_wrap(base_title.to_string(), font_ui_bold(fs), pal.yellow);
        let star_g = eng
            .module
            .modified
            .then(|| p.layout_no_wrap("*".to_string(), font_ui_bold(fs), pal.lred));
        let star_w = star_g.as_ref().map(|g| g.size().x).unwrap_or(0.0);
        let full_w = name_g.size().x + star_w;
        let scroll_off = if app.reduced_motion {
            0.0
        } else {
            let off = title_scroll_offset(
                full_w,
                text_clip.width(),
                app.title_scroll_epoch.elapsed().as_secs_f32(),
            );
            if full_w > text_clip.width() {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(33));
            }
            off
        };
        let cp = p.with_clip_rect(text_clip);
        let tx = text_clip.min.x - scroll_off;
        let ty = text_clip.center().y - name_g.size().y * 0.5;
        let name_w = name_g.size().x;
        cp.galley(Pos2::new(tx, ty), name_g, pal.yellow);
        if let Some(sg) = star_g {
            cp.galley(Pos2::new(tx + name_w, ty), sg, pal.lred);
        }
        draw_triangle_down(
            p,
            Pos2::new(title_rect.max.x - chevron_area * 0.5, cy),
            (fs * 0.62).clamp(5.0, 8.0),
            if title_resp.hovered() {
                pal.yellow
            } else {
                pal.lcyan
            },
        );
        if title_resp.clicked() {
            act = Some(Action::SongList);
        }
        lx = title_rect.max.x + gap;
    }

    if has_folder_nav {
        for (lbl, action) in [("<", Action::SongPrev), (">", Action::SongNext)] {
            let br =
                Rect::from_min_size(Pos2::new(lx, cy - btn_h * 0.5), Vec2::new(20.0 * sc, btn_h));
            if br.max.x > right_bound {
                break;
            }
            let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(br));
            let resp = bevel_button(&mut bui, lbl, pal, false, None, None, br.size(), fs - 0.5);
            set_hover_hint(app, &resp, &action);
            if resp.clicked() {
                act = Some(action);
            }
            lx = resp.rect.max.x + gap;
        }
    }

    lx += 4.0;
    let transport_playing = eng.transport_playing();
    let playing_song = transport_playing && eng.mode == PlayMode::Song && !eng.paused;
    let playing_ptn = transport_playing && eng.mode == PlayMode::Pattern && !eng.paused;
    let paused = transport_playing && eng.paused;
    let play_fg = if app.screen == Screen::Grid {
        Some(pal.lcyan)
    } else if app.screen == Screen::Pattern && app.pattern.sel_loop {
        Some(pal.yellow)
    } else {
        None
    };
    struct TransportBtn {
        icon: VectorIcon,
        label: Option<&'static str>,
        min_w: f32,
        active: bool,
        fg: Option<Color32>,
        bg_ov: Option<Color32>,
        action: Action,
    }
    let transport_btns: [TransportBtn; 5] = [
        TransportBtn {
            icon: VectorIcon::PlaySong,
            label: Some("PLAY"),
            min_w: 58.0 * sc,
            active: playing_song,
            fg: play_fg,
            bg_ov: None,
            action: Action::PlaySong,
        },
        TransportBtn {
            icon: VectorIcon::Play,
            label: Some("PTN"),
            min_w: 48.0 * sc,
            active: playing_ptn,
            fg: None,
            bg_ov: None,
            action: Action::PlayPattern,
        },
        TransportBtn {
            icon: VectorIcon::Stop,
            label: None,
            min_w: icon_only_w,
            active: false,
            fg: Some(pal.lgray),
            bg_ov: None,
            action: Action::Stop,
        },
        TransportBtn {
            icon: VectorIcon::Pause,
            label: None,
            min_w: icon_only_w,
            active: paused,
            fg: if paused { None } else { Some(pal.lgray) },
            bg_ov: None,
            action: Action::PauseResume,
        },
        TransportBtn {
            icon: VectorIcon::Record,
            label: Some("REC"),
            min_w: 50.0 * sc,
            active: app.live_record,
            fg: if app.live_record {
                Some(pal.white)
            } else {
                Some(pal.lred)
            },
            bg_ov: if app.live_record { Some(pal.red) } else { None },
            action: Action::ToggleRecord,
        },
    ];
    let icon_sz = (btn_h * 0.54).clamp(8.0, 12.0);
    for tb in transport_btns {
        if lx + 20.0 > right_bound {
            break;
        }
        let w = match tb.label {
            Some(lbl) => {
                let g =
                    ui.painter()
                        .layout_no_wrap(lbl.to_string(), font_ui_bold(fs - 0.5), pal.white);
                (icon_sz + 4.0 + g.size().x + 10.0).max(tb.min_w)
            }
            None => tb.min_w,
        };
        let br = Rect::from_min_size(Pos2::new(lx, cy - btn_h * 0.5), Vec2::new(w, btn_h));
        if br.max.x > right_bound {
            break;
        }
        let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(br));
        let resp = match tb.label {
            Some(lbl) => transport_icon_label_button(
                &mut bui,
                tb.icon,
                lbl,
                pal,
                tb.active,
                tb.fg,
                tb.bg_ov,
                br.size(),
                fs - 0.5,
            ),
            None => icon_button(
                &mut bui,
                tb.icon,
                pal,
                tb.active,
                tb.fg,
                tb.bg_ov,
                br.size(),
            ),
        };
        if matches!(tb.action, Action::ToggleRecord) {
            draw_led_slit(ui.painter(), resp.rect, pal.lred, app.live_record, pal);
        }
        set_hover_hint(app, &resp, &tb.action);
        if resp.clicked() {
            act = Some(tb.action);
        }
        lx = resp.rect.max.x + gap;
    }

    let (state_txt, state_col) = if eng.row_preview_active() {
        ("PREVIEW", pal.lcyan)
    } else if transport_playing {
        if eng.paused {
            ("PAUSED", pal.yellow)
        } else {
            match eng.mode {
                PlayMode::Song => ("SONG", pal.yellow),
                PlayMode::Pattern => ("PTN", pal.yellow),
                PlayMode::Jam => ("JAM", pal.lcyan),
            }
        }
    } else {
        ("STOPPED", pal.lgray)
    };
    if lx + 42.0 * sc <= right_bound {
        let led_w = 34.0 * sc;
        let show_leds = lx + 4.0 + led_w + 52.0 * sc <= right_bound;
        let text_x = if show_leds {
            let led_r = Rect::from_min_size(
                Pos2::new(lx + 4.0, cy - btn_h * 0.34),
                Vec2::new(led_w, (btn_h * 0.68).clamp(8.0, 14.0)),
            );
            draw_beat_leds(
                ui.painter(),
                led_r,
                eng.row,
                transport_playing && !eng.paused,
                paused,
                pal,
            );
            led_r.max.x + 6.0
        } else {
            lx + 4.0
        };
        ui.painter()
            .with_clip_rect(Rect::from_min_max(
                Pos2::new(text_x, rect.min.y),
                Pos2::new(right_bound, rect.max.y),
            ))
            .text(
                Pos2::new(text_x, cy),
                Align2::LEFT_CENTER,
                state_txt,
                font_ui_bold(fs - 0.5),
                state_col,
            );
    }

    for (br, item) in right_rects.into_iter().take(visible_right_end) {
        let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(br));
        match item {
            RightItem::Text(label, _, action, fg, active) => {
                let resp =
                    bevel_button(&mut bui, label, pal, active, fg, None, br.size(), fs - 1.0);
                if matches!(action, Action::ThemeMenu) {
                    store_anchor_rect(ui.ctx(), "theme_menu", resp.rect);
                }
                set_hover_hint(app, &resp, &action);
                if resp.clicked() {
                    act = Some(action);
                }
            }
            RightItem::OverlayToggle {
                label,
                fg,
                active,
                hint,
                is_vis,
                ..
            } => {
                let resp =
                    bevel_button(&mut bui, label, pal, active, fg, None, br.size(), fs - 1.0);
                if resp.hovered() {
                    app.hover_hint = Some(hint.to_string());
                    app.hover_action = None;
                }
                if resp.clicked() {
                    let (target_id, other_id) = if is_vis {
                        (
                            egui::Id::unique(super::dialogs::VIS_DIALOG_OPEN_ID),
                            egui::Id::unique(super::dialogs::MANUAL_DIALOG_OPEN_ID),
                        )
                    } else {
                        (
                            egui::Id::unique(super::dialogs::MANUAL_DIALOG_OPEN_ID),
                            egui::Id::unique(super::dialogs::VIS_DIALOG_OPEN_ID),
                        )
                    };
                    let cur = ui
                        .ctx()
                        .data(|d| d.get_temp::<bool>(target_id))
                        .unwrap_or(false);
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(target_id, !cur);
                        if !cur {
                            d.remove::<bool>(other_id);
                        }
                    });
                    ui.ctx().request_repaint();
                    dirty = true;
                }
            }
            RightItem::PanelToggle {
                icon,
                active,
                hint,
                is_deck,
            } => {
                let label = if is_deck { "DECK" } else { "PANEL" };
                let fg = if active { pal.lcyan } else { pal.lgray };
                let resp = bui.interact(
                    br,
                    bui.scope_id().with(("top_panel_toggle", is_deck)),
                    Sense::click(),
                );
                let bg = if active {
                    mix(
                        pal.btn_bg,
                        pal.lcyan,
                        if pal.is_light { 0.14 } else { 0.20 },
                    )
                } else if resp.hovered() {
                    pal.btn_bg_hover
                } else {
                    pal.btn_bg
                };
                let border = if active { pal.lcyan } else { pal.panel_line };
                let p = bui.painter();
                p.rect_filled(br, 0.0, bg);
                draw_bevel(p, br, pal.btn_hi, pal.btn_lo);
                p.rect_stroke(
                    br,
                    0.0,
                    Stroke::new(1.0_f32, border),
                    egui::StrokeKind::Inside,
                );
                let icon_sz = (br.height() * 0.54).clamp(8.0, 11.0 * sc);
                let tg = p.layout_no_wrap(label.to_string(), font_ui_bold(fs - 1.0), fg);
                let total_w = icon_sz + 4.0 + tg.size().x;
                let start_x = br.center().x - total_w * 0.5;
                draw_icon(p, Pos2::new(start_x + icon_sz * 0.5, cy), icon_sz, icon, fg);
                p.galley(
                    Pos2::new(start_x + icon_sz + 4.0, cy - tg.size().y * 0.5),
                    tg,
                    fg,
                );
                if resp.hovered() {
                    app.hover_hint = Some(hint.to_string());
                    app.hover_action = None;
                }
                if resp.clicked() {
                    let key = if is_deck {
                        deck_collapsed_key()
                    } else {
                        sidebar_collapsed_key()
                    };
                    let cur = ui.ctx().data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
                    ui.ctx().data_mut(|d| d.insert_temp(key, !cur));
                    ui.ctx().request_repaint();
                    dirty = true;
                }
            }
        }
    }

    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}

fn draw_deck(ui: &mut Ui, rect: Rect, app: &mut App, eng: &Engine, pal: &Palette, sc: f32) -> bool {
    let mut dirty = false;
    let gap = 3.0;
    let header_h = (17.0 * sc).round();
    let w = rect.width();
    let avail_w = (w - 2.0 * gap).max(3.0);
    let col_min = (150.0_f32).min(avail_w / 3.0);
    let mut layout = load_panel_layout(ui.ctx());
    let interactive_splits = app.dialog.is_none() && app.help.overlay.is_none();

    let inst_default_w = (w * 0.30).clamp(210.0, 380.0).round();
    let mod_default_w = (w * 0.28).clamp(190.0, 360.0).round();
    let inst_max_init = (avail_w - 2.0 * col_min).max(col_min);
    let inst_w = resolve_split_px(
        layout.deck_inst_w,
        w,
        inst_default_w,
        col_min,
        inst_max_init,
    );
    let mod_max_w = (avail_w - inst_w - col_min).max(col_min);
    let mod_w = resolve_split_px(layout.deck_mod_w, w, mod_default_w, col_min, mod_max_w);

    let inst_rect = Rect::from_min_size(rect.min, Vec2::new(inst_w, rect.height()));
    let mod_rect = Rect::from_min_size(
        Pos2::new(inst_rect.max.x + gap, rect.min.y),
        Vec2::new(mod_w, rect.height()),
    );
    let ord_rect = Rect::from_min_max(Pos2::new(mod_rect.max.x + gap, rect.min.y), rect.max);

    let mut split_changed = false;
    let s1_rect = Rect::from_center_size(
        Pos2::new(inst_rect.max.x + gap * 0.5, rect.center().y),
        Vec2::new(7.0, rect.height()),
    );
    match panel_splitter(
        ui,
        app,
        "deck_inst_w",
        s1_rect,
        false,
        pal,
        interactive_splits,
    ) {
        SplitterEvent::Drag(dx) => {
            let max_i = (avail_w - mod_w - col_min).max(col_min);
            let next = (inst_w + dx).clamp(col_min, max_i);
            layout.deck_inst_w = Some(frac_to_permille(next / w.max(1.0)));
            split_changed = true;
        }
        SplitterEvent::Reset => {
            layout.deck_inst_w = None;
            split_changed = true;
        }
        SplitterEvent::None => {}
    }
    let s2_rect = Rect::from_center_size(
        Pos2::new(mod_rect.max.x + gap * 0.5, rect.center().y),
        Vec2::new(7.0, rect.height()),
    );
    match panel_splitter(
        ui,
        app,
        "deck_mod_w",
        s2_rect,
        false,
        pal,
        interactive_splits,
    ) {
        SplitterEvent::Drag(dx) => {
            let next = (mod_w + dx).clamp(col_min, mod_max_w);
            layout.deck_mod_w = Some(frac_to_permille(next / w.max(1.0)));
            split_changed = true;
        }
        SplitterEvent::Reset => {
            layout.deck_mod_w = None;
            split_changed = true;
        }
        SplitterEvent::None => {}
    }
    if split_changed {
        store_panel_layout(ui.ctx(), layout);
        dirty = true;
    }

    let module = &eng.module;
    let ins_num = app.current_instrument_number();
    let ins = module.instruments.get((ins_num.saturating_sub(1)) as usize);
    let smp_idx = app.selected_sample;
    let smp = ins.and_then(|i| i.samples.get(smp_idx));
    let fs = (11.0 * sc).clamp(9.5, 14.0);
    let mono_fs = (11.5 * sc).clamp(10.0, 14.5);

    // ── INSTRUMENT panel ────────────────────────────────────────────────
    let inner = panel_frame(ui, inst_rect, "INSTRUMENT", pal.yellow, pal, header_h);
    let ip_clip = ui.painter().with_clip_rect(inner);
    let lx = inner.min.x + 6.0;
    let row_h = (17.0 * sc).round();
    let mut act = None;

    let y0 = inner.min.y + 4.0;
    ip_clip.text(
        Pos2::new(lx, y0 + row_h * 0.5),
        Align2::LEFT_CENTER,
        "INS",
        font_ui_bold(fs - 0.5),
        pal.dgray,
    );
    let r_prev = Rect::from_min_size(
        Pos2::new(lx + 28.0 * sc, y0 + 1.0),
        Vec2::new(16.0 * sc, row_h - 2.0),
    );
    let r_val = Rect::from_min_size(
        Pos2::new(r_prev.max.x + 2.0, y0 + 1.0),
        Vec2::new(30.0 * sc, row_h - 2.0),
    );
    let r_next = Rect::from_min_size(
        Pos2::new(r_val.max.x + 2.0, y0 + 1.0),
        Vec2::new(16.0 * sc, row_h - 2.0),
    );
    ip_clip.rect_filled(r_prev, 0.0, pal.btn_bg);
    ip_clip.rect_stroke(
        r_prev,
        0.0,
        Stroke::new(1.0_f32, pal.btn_hi),
        egui::StrokeKind::Inside,
    );
    ip_clip.text(
        r_prev.center(),
        Align2::CENTER_CENTER,
        "<",
        font_ui_bold(fs),
        pal.white,
    );
    mono_box(
        &ip_clip,
        r_val,
        &format!("{ins_num:02X}"),
        pal.yellow,
        pal,
        mono_fs,
    );
    ip_clip.rect_filled(r_next, 0.0, pal.btn_bg);
    ip_clip.rect_stroke(
        r_next,
        0.0,
        Stroke::new(1.0_f32, pal.btn_hi),
        egui::StrokeKind::Inside,
    );
    ip_clip.text(
        r_next.center(),
        Align2::CENTER_CENTER,
        ">",
        font_ui_bold(fs),
        pal.white,
    );
    let rp = ui.allocate_rect(r_prev, Sense::click());
    set_hover_hint(app, &rp, &Action::InstrPrev);
    if rp.clicked() {
        act = Some(Action::InstrPrev);
    }
    let rn = ui.allocate_rect(r_next, Sense::click());
    set_hover_hint(app, &rn, &Action::InstrNext);
    if rn.clicked() {
        act = Some(Action::InstrNext);
    }
    let (ins_name, ins_name_col) = match ins {
        Some(i) if !i.name.is_empty() => (i.name.as_str(), pal.white),
        Some(_) => ("(unnamed)", pal.dgray),
        None => ("(empty)", pal.dgray),
    };
    // Model tag badge on the right of the INS row (SMP / L3 / SID / SYN / ST / DRM / FX).
    let model_tag = match ins {
        Some(i) if i.sid.is_some() => Some(("SID", pal.lcyan)),
        Some(i) => i
            .samples
            .iter()
            .find_map(|s| s.generator.as_deref().map(|g| g.model))
            .map(|m| match m {
                crate::synth::SoundModel::Acid => ("L3", mapped(app.theme, 0xFF8833)),
                crate::synth::SoundModel::Sid => ("SID", pal.lcyan),
                crate::synth::SoundModel::Studio => ("ST", mapped(app.theme, 0x55E6FF)),
                crate::synth::SoundModel::Synth => ("SYN", pal.lgreen),
                crate::synth::SoundModel::Drum => ("DRM", mapped(app.theme, 0xFFAA55)),
                crate::synth::SoundModel::Fx => ("FX", pal.yellow),
            })
            .or(Some(("SMP", pal.lgray))),
        None => None,
    };
    let tag_right = inner.max.x - 4.0;
    let ins_name_right = if let Some((mtxt, mcol)) = model_tag {
        let tg = ip_clip.layout_no_wrap(mtxt.to_string(), font_ui_bold((fs - 1.5).max(8.0)), mcol);
        let tw = tg.size().x + 9.0;
        let tr = Rect::from_min_size(
            Pos2::new(tag_right - tw, y0 + 2.0),
            Vec2::new(tw, row_h - 4.0),
        );
        ip_clip.rect_filled(
            tr,
            0.0,
            mix(pal.scope_bg, mcol, if pal.is_light { 0.10 } else { 0.16 }),
        );
        ip_clip.rect_stroke(
            tr,
            0.0,
            Stroke::new(1.0_f32, mix(pal.panel_line, mcol, 0.45)),
            egui::StrokeKind::Inside,
        );
        ip_clip.galley(
            Pos2::new(tr.min.x + 4.5, tr.center().y - tg.size().y * 0.5),
            tg,
            mcol,
        );
        tr.min.x - 5.0
    } else {
        tag_right
    };
    let ins_name_clip = Rect::from_min_max(
        Pos2::new(r_next.max.x + 6.0, y0),
        Pos2::new(ins_name_right.max(r_next.max.x + 8.0), y0 + row_h),
    );
    ui.painter().with_clip_rect(ins_name_clip).text(
        Pos2::new(ins_name_clip.min.x, y0 + row_h * 0.5),
        Align2::LEFT_CENTER,
        ins_name,
        font_ui_bold(fs),
        ins_name_col,
    );

    let y1 = y0 + row_h;
    let total_s = ins.map(|i| i.samples.len()).unwrap_or(0);
    let smp_arrow_col = if total_s > 0 { pal.white } else { pal.dgray };
    let ip_clip = ui.painter().with_clip_rect(inner);
    ip_clip.text(
        Pos2::new(lx, y1 + row_h * 0.5),
        Align2::LEFT_CENTER,
        "SMP",
        font_ui_bold(fs - 0.5),
        pal.dgray,
    );
    let s_prev = Rect::from_min_size(
        Pos2::new(lx + 28.0 * sc, y1 + 1.0),
        Vec2::new(16.0 * sc, row_h - 2.0),
    );
    let s_val = Rect::from_min_size(
        Pos2::new(s_prev.max.x + 2.0, y1 + 1.0),
        Vec2::new(30.0 * sc, row_h - 2.0),
    );
    let s_next = Rect::from_min_size(
        Pos2::new(s_val.max.x + 2.0, y1 + 1.0),
        Vec2::new(16.0 * sc, row_h - 2.0),
    );
    ip_clip.rect_filled(s_prev, 0.0, pal.btn_bg);
    ip_clip.rect_stroke(
        s_prev,
        0.0,
        Stroke::new(
            1.0_f32,
            if total_s > 0 {
                pal.btn_hi
            } else {
                pal.panel_line_dim
            },
        ),
        egui::StrokeKind::Inside,
    );
    ip_clip.text(
        s_prev.center(),
        Align2::CENTER_CENTER,
        "<",
        font_ui_bold(fs),
        smp_arrow_col,
    );
    let s_label = if total_s == 0 {
        "0/0".to_string()
    } else {
        format!("{}/{}", smp_idx + 1, total_s)
    };
    mono_box(
        &ip_clip,
        s_val,
        &s_label,
        if total_s > 0 { pal.yellow } else { pal.dgray },
        pal,
        mono_fs - 0.5,
    );
    ip_clip.rect_filled(s_next, 0.0, pal.btn_bg);
    ip_clip.rect_stroke(
        s_next,
        0.0,
        Stroke::new(
            1.0_f32,
            if total_s > 0 {
                pal.btn_hi
            } else {
                pal.panel_line_dim
            },
        ),
        egui::StrokeKind::Inside,
    );
    ip_clip.text(
        s_next.center(),
        Align2::CENTER_CENTER,
        ">",
        font_ui_bold(fs),
        smp_arrow_col,
    );
    let sp = ui.allocate_rect(s_prev, Sense::click());
    set_hover_hint(app, &sp, &Action::SamplePrev);
    if sp.clicked() {
        act = Some(Action::SamplePrev);
    }
    let sn = ui.allocate_rect(s_next, Sense::click());
    set_hover_hint(app, &sn, &Action::SampleNext);
    if sn.clicked() {
        act = Some(Action::SampleNext);
    }
    let (smp_name, smp_name_col) = match smp {
        Some(s) if !s.name.is_empty() => (s.name.as_str(), pal.lcyan),
        Some(_) => ("(unnamed)", pal.dgray),
        None => ("(no sample)", pal.dgray),
    };
    let smp_name_clip = Rect::from_min_max(
        Pos2::new(s_next.max.x + 6.0, y1),
        Pos2::new((inner.max.x - 4.0).max(s_next.max.x + 8.0), y1 + row_h),
    );
    ui.painter().with_clip_rect(smp_name_clip).text(
        Pos2::new(smp_name_clip.min.x, y1 + row_h * 0.5),
        Align2::LEFT_CENTER,
        smp_name,
        font_ui(fs),
        smp_name_col,
    );

    let y2 = y1 + row_h + 2.0;
    let ip_clip = ui.painter().with_clip_rect(inner);
    if let Some(s) = smp {
        // Human-readable parameter chips instead of `VOL64 FIN00h PAN128 REL0` lines.
        let pan_lbl = if s.panning == 128 {
            "C".to_string()
        } else if s.panning < 128 {
            format!("L{}", (128 - s.panning as i32) * 100 / 128)
        } else {
            format!("R{}", (s.panning as i32 - 128) * 100 / 128)
        };
        let loop_short = match s.loop_type {
            LoopType::None => "OFF",
            LoopType::Forward => "FWD",
            LoopType::PingPong => "P-P",
        };
        let chip_texts = [
            format!("Vol {}", s.volume),
            format!("Pan {pan_lbl}"),
            format!("Rel {:+}", s.rel_note),
            format!("Loop {loop_short}"),
        ];
        let cfont = font_ui_bold((fs - 2.0).max(8.0));
        let cws: Vec<f32> = chip_texts
            .iter()
            .map(|t| {
                ip_clip
                    .layout_no_wrap(t.clone(), cfont.clone(), pal.white)
                    .size()
                    .x
                    + 9.0
            })
            .collect();
        let avail_cw = inner.max.x - 4.0 - lx;
        let one_row_w: f32 = cws.iter().sum::<f32>() + 3.0 * 4.0;
        if one_row_w <= avail_cw {
            let ch = (mono_fs + 4.0).clamp(14.0, 19.0);
            let mut cx = lx;
            let cy = y2 + (mono_fs + 2.0) * 0.5;
            for (t, &w) in chip_texts.iter().zip(cws.iter()) {
                let cr = Rect::from_min_size(Pos2::new(cx, cy - ch * 0.5), Vec2::new(w, ch));
                ip_clip.rect_filled(cr, 0.0, pal.scope_bg);
                ip_clip.rect_stroke(
                    cr,
                    0.0,
                    Stroke::new(1.0_f32, pal.panel_line_dim),
                    egui::StrokeKind::Inside,
                );
                ip_clip.text(
                    cr.center(),
                    Align2::CENTER_CENTER,
                    t.as_str(),
                    cfont.clone(),
                    pal.white,
                );
                cx += w + 4.0;
            }
        } else {
            // Narrow instrument panel: two tidy rows of two chips each.
            let row_gap = 3.0;
            let ch = ((mono_fs + 4.0) * 0.5).clamp(12.0, 17.0);
            for (i, t) in chip_texts.iter().enumerate() {
                let (col_i, row_i) = (i % 2, i / 2);
                let w0 = cws[2 * row_i].min(avail_cw * 0.48);
                let w1 = cws[2 * row_i + 1].min(avail_cw * 0.48);
                let w = if col_i == 0 { w0 } else { w1 };
                let cx = lx + col_i as f32 * (avail_cw * 0.5 + 2.0);
                let cyy = y2 + row_i as f32 * (ch + row_gap) + ch * 0.5;
                let cr = Rect::from_min_size(Pos2::new(cx, cyy - ch * 0.5), Vec2::new(w, ch));
                ip_clip.rect_filled(cr, 0.0, pal.scope_bg);
                ip_clip.rect_stroke(
                    cr,
                    0.0,
                    Stroke::new(1.0_f32, pal.panel_line_dim),
                    egui::StrokeKind::Inside,
                );
                let ct = if t.len() > 8 {
                    take_chars(t, 8)
                } else {
                    t.clone()
                };
                ip_clip.text(
                    cr.center(),
                    Align2::CENTER_CENTER,
                    ct,
                    cfont.clone(),
                    pal.white,
                );
            }
        }
        // Hover on the chip band reveals the full hex parameters and loop range.
        let band_r = Rect::from_min_size(
            Pos2::new(lx, y2 - 1.0),
            Vec2::new(avail_cw, (mono_fs + 2.0) * 2.0),
        );
        let band_resp = ui.interact(
            band_r,
            ui.scope_id().with(("ins_param_chips", ins_num)),
            Sense::hover(),
        );
        if band_resp.hovered() {
            let loop_detail = match s.loop_type {
                LoopType::None => "OFF".to_string(),
                LoopType::Forward => format!("F{:04X}+{:04X}", s.loop_start, s.loop_length),
                LoopType::PingPong => format!("P{:04X}+{:04X}", s.loop_start, s.loop_length),
            };
            app.hover_hint = Some(format!(
                "VOL{} FIN{:02X}h PAN{} REL{} · LEN {} LOOP {}",
                s.volume,
                s.finetune as u8,
                s.panning,
                s.rel_note,
                s.frames(),
                loop_detail
            ));
        }
    } else {
        ip_clip.text(
            Pos2::new(lx, y2),
            Align2::LEFT_TOP,
            "No sample in slot",
            font_mono(mono_fs - 1.0),
            pal.dgray,
        );
    }

    // Live envelope preview + stereo-aware sample waveform boxes
    let wf_top = y2 + (mono_fs + 2.0) * 2.0 + 3.0;
    let wf_h = (inner.max.y - wf_top - 4.0).max(20.0);
    let wf_w = ((inner.width() - 16.0) * 0.5).max(16.0);
    let env_rect = Rect::from_min_size(Pos2::new(lx, wf_top), Vec2::new(wf_w, wf_h));
    let wav_rect = Rect::from_min_size(
        Pos2::new(env_rect.max.x + 4.0, wf_top),
        Vec2::new(wf_w, wf_h),
    );
    let (badge_txt, badge_col) = match smp.and_then(|s| s.generator.as_deref()).map(|g| g.model) {
        Some(crate::synth::SoundModel::Synth) => ("SY", pal.lcyan),
        Some(crate::synth::SoundModel::Drum) => ("DR", pal.lcyan),
        Some(crate::synth::SoundModel::Fx) => ("FX", pal.lcyan),
        Some(crate::synth::SoundModel::Sid) => ("SD", pal.lgreen),
        Some(crate::synth::SoundModel::Acid) => ("L3", mapped(app.theme, 0xFF8833)),
        Some(crate::synth::SoundModel::Studio) => ("ST", mapped(app.theme, 0x55E6FF)),
        None if ins.is_some_and(|i| i.sid.is_some()) => ("SD", pal.lgreen),
        None => ("AU", pal.white),
    };
    // Adaptive left well: model response for generated patches, otherwise
    // instrument envelopes, otherwise an amplitude contour for audio layers.
    if let Some(i) = ins {
        if let Some(params) = smp.and_then(|s| s.generator.as_deref()) {
            draw_model_preview(&ip_clip, env_rect, params, badge_col, pal, sc);
        } else if let Some(sid) = i.sid {
            let mut params = crate::synth::SoundParams::defaults(crate::synth::SoundModel::Sid);
            params.sid = sid;
            draw_model_preview(&ip_clip, env_rect, &params, badge_col, pal, sc);
        } else if !i.vol_env.points.is_empty() || !i.pan_env.points.is_empty() {
            draw_env_preview(&ip_clip, env_rect, i, pal);
        } else if let Some(s) = smp.filter(|s| !s.data.is_empty()) {
            draw_amp_contour_preview(&ip_clip, env_rect, s, pal, sc);
        } else {
            ip_clip.rect_filled(env_rect, 0.0, pal.scope_bg);
            ip_clip.rect_stroke(
                env_rect,
                0.0,
                Stroke::new(1.0_f32, pal.panel_line_dim),
                egui::StrokeKind::Inside,
            );
        }
    } else {
        ip_clip.rect_filled(env_rect, 0.0, pal.scope_bg);
        ip_clip.rect_stroke(
            env_rect,
            0.0,
            Stroke::new(1.0_f32, pal.panel_line_dim),
            egui::StrokeKind::Inside,
        );
    }
    if let Some(s) = smp.filter(|s| !s.data.is_empty()) {
        let play_frame = eng
            .preview_sample_pos(ins_num, smp_idx)
            .map(|pos| pos.round().max(0.0) as usize);
        draw_instrument_waveform_preview(
            &ip_clip,
            wav_rect,
            s,
            (badge_txt, badge_col),
            play_frame,
            pal,
            sc,
        );
    } else {
        ip_clip.rect_filled(wav_rect, 0.0, pal.scope_bg);
        ip_clip.rect_stroke(
            wav_rect,
            0.0,
            Stroke::new(1.0_f32, pal.panel_line_dim),
            egui::StrokeKind::Inside,
        );
        let empty_txt = if ins.is_some_and(|i| i.sid.is_some()) {
            "SID PATCH"
        } else {
            "NO SAMPLE"
        };
        ip_clip.text(
            wav_rect.center(),
            Align2::CENTER_CENTER,
            empty_txt,
            font_ui_bold((fs - 1.5).max(8.5)),
            if empty_txt == "SID PATCH" {
                badge_col
            } else {
                pal.dgray
            },
        );
    }

    // ── POSITION panel (order/pattern/row + octave/BPM/speed readouts) ─────
    let minner = panel_frame(ui, mod_rect, "POSITION", pal.yellow, pal, header_h);
    let pm = ui.painter().with_clip_rect(minner);
    let mx = minner.min.x + 6.0;
    let my = minner.min.y + 4.0;
    let line_h = mono_fs + 2.5;
    let playing_song = eng.playing && matches!(eng.mode, PlayMode::Song | PlayMode::Jam);
    let disp_order = if playing_song {
        eng.song_pos
    } else {
        app.selected_order
            .min(module.orders.len().saturating_sub(1))
    };
    let disp_pat = if eng.playing {
        eng.pattern_index
    } else if app.screen == Screen::Pattern {
        app.current_pattern_index(module)
    } else {
        module.pattern_for_order(disp_order)
    };
    let disp_rows = module.pattern_at(disp_pat).map(|p| p.rows).unwrap_or(64);
    let disp_row = if eng.playing {
        eng.row
    } else {
        app.pattern.cursor_row
    };
    let speed = if eng.playing {
        eng.speed
    } else {
        module.speed as u32
    };
    let bpm = if eng.playing {
        eng.bpm
    } else {
        module.bpm as u32
    };
    let gvol = if eng.playing { eng.global_volume } else { 64 };
    let secs = if eng.playing {
        eng.elapsed_seconds
    } else {
        0.0
    };
    let mm = (secs / 60.0) as u32;
    let ss = (secs % 60.0) as u32;

    pm.text(
        Pos2::new(mx, my),
        Align2::LEFT_TOP,
        format!(
            "ORD {disp_order:02X}/{:02X}  PAT {disp_pat:02X}",
            module.orders.len().max(1)
        ),
        font_mono(mono_fs - 0.5),
        pal.yellow,
    );
    let beat1_pulse =
        eng.playing && !eng.paused && !app.reduced_motion && eng.row.is_multiple_of(16);
    pm.text(
        Pos2::new(mx, my + line_h),
        Align2::LEFT_TOP,
        format!(
            "ROW {disp_row:02X}/{disp_rows:02X} OCT {} BPM {bpm:03}",
            app.octave
        ),
        font_mono(mono_fs - 0.5),
        if beat1_pulse { pal.yellow } else { pal.white },
    );
    pm.text(
        Pos2::new(mx, my + line_h * 2.0),
        Align2::LEFT_TOP,
        format!(
            "SPD {speed:02X}  CH {:02X}  GVOL {gvol:02X}",
            module.channels
        ),
        font_mono(mono_fs - 0.5),
        pal.lcyan,
    );

    // Measured layout for TIME + clickable MFX label/pill + REC/EDIT badge
    let row3_y = my + line_h * 3.0;
    let mfx_on = module.master_fx.enabled;
    let mfx_accent = mapped(app.theme, 0xFF8833);
    let time_font = font_mono(mono_fs - 0.5);
    let time_g = pm.layout_no_wrap(
        format!("TIME {mm:02}:{ss:02}  "),
        time_font.clone(),
        pal.lgray,
    );
    let time_w = time_g.size().x;
    pm.galley(Pos2::new(mx, row3_y), time_g, pal.lgray);

    let mfx_lbl_x = mx + time_w;
    let mfx_lbl_g = pm.layout_no_wrap("MFX ".to_string(), time_font.clone(), pal.dgray);
    let mfx_lbl_w = mfx_lbl_g.size().x;
    pm.galley(Pos2::new(mfx_lbl_x, row3_y), mfx_lbl_g, pal.dgray);

    let pill_w = (30.0 * sc).round();
    let pill_h = (mono_fs + 2.0).round();
    let mfx_pill = Rect::from_min_size(
        Pos2::new(mfx_lbl_x + mfx_lbl_w, row3_y - 1.0),
        Vec2::new(pill_w, pill_h),
    );
    pm.rect_filled(
        mfx_pill,
        0.0,
        if mfx_on {
            mapped(app.theme, 0x381600)
        } else {
            pal.scope_bg
        },
    );
    pm.rect_stroke(
        mfx_pill,
        0.0,
        Stroke::new(1.0_f32, if mfx_on { mfx_accent } else { pal.panel_line }),
        egui::StrokeKind::Inside,
    );
    pm.text(
        mfx_pill.center(),
        Align2::CENTER_CENTER,
        if mfx_on { "ON" } else { "OFF" },
        font_ui_bold(fs - 1.0),
        if mfx_on { mfx_accent } else { pal.dgray },
    );

    let mfx_hit = Rect::from_min_max(
        Pos2::new(mfx_lbl_x - 2.0, mfx_pill.min.y),
        Pos2::new(mfx_pill.max.x + 1.0, mfx_pill.max.y),
    );
    let mfx_resp = ui.allocate_rect(mfx_hit, Sense::click());
    set_hover_hint(app, &mfx_resp, &Action::OpenMasterFx);
    if mfx_resp.clicked() {
        act = Some(Action::OpenMasterFx);
    }

    if app.live_record || app.pattern.edit_mode {
        let (badge_txt, badge_fg) = if app.live_record {
            let fg = if beat1_pulse { pal.white } else { pal.lred };
            ("REC", fg)
        } else {
            ("EDIT", pal.yellow)
        };
        let badge_x = mfx_pill.max.x + 6.0;
        let pm = ui.painter().with_clip_rect(minner);
        pm.text(
            Pos2::new(badge_x, row3_y),
            Align2::LEFT_TOP,
            badge_txt,
            font_ui_bold(mono_fs - 0.5),
            badge_fg,
        );
    }

    // Live oscilloscope / spectrum box (click toggles)
    let sc_top = my + line_h * 4.0 + 4.0;
    let sc_h = (minner.max.y - sc_top - 4.0).max(18.0);
    let sc_rect = Rect::from_min_size(
        Pos2::new(mx, sc_top),
        Vec2::new(minner.width() - 12.0, sc_h),
    );
    let pm = ui.painter().with_clip_rect(minner);
    if app.deck_spectrum {
        draw_spectrum_bars(&pm, sc_rect, &app.vis.bars, &app.vis.peaks, false, pal);
        pm.text(
            Pos2::new(sc_rect.min.x + 4.0, sc_rect.min.y + 2.0),
            Align2::LEFT_TOP,
            "SPECTRUM",
            font_ui_bold(fs - 2.0),
            pal.dgray,
        );
    } else {
        draw_scope_ring(
            &pm,
            sc_rect,
            &eng.scope,
            eng.scope_pos,
            eng.playing,
            pal.lgreen,
            pal,
        );
        pm.text(
            Pos2::new(sc_rect.min.x + 4.0, sc_rect.min.y + 2.0),
            Align2::LEFT_TOP,
            "SCOPE",
            font_ui_bold(fs - 2.0),
            pal.dgray,
        );
        if !eng.playing {
            pm.text(
                Pos2::new(sc_rect.max.x - 5.0, sc_rect.max.y - 3.0),
                Align2::RIGHT_BOTTOM,
                "CLICK: SPECTRUM",
                font_ui_bold((fs - 2.5).max(7.5)),
                mix(pal.scope_bg, pal.lcyan, 0.45),
            );
        }
    }
    let sc_resp = ui.allocate_rect(sc_rect, Sense::click());
    set_hover_hint(app, &sc_resp, &Action::DeckScopeToggle);
    if sc_resp.clicked() {
        act = Some(Action::DeckScopeToggle);
    }

    // ── ORDER Mini Song Matrix panel ────────────────────────────────────
    let oinner = panel_frame(ui, ord_rect, "ORDER", pal.yellow, pal, header_h);
    let footer_h = (18.0 * sc).round();
    let vscroll_w = (9.0 * sc).round().max(8.0);
    let energy_w = (5.0 * sc).round().max(4.0);
    let hscroll_h = (8.0 * sc).round().max(7.0);
    let total_ch = module.channels.max(1);
    let col_gutter = (58.0 * sc).round();
    let ord_row_h = (15.0 * sc).clamp(13.0, 19.0).round();

    let pre_grid_w = (oinner.width() - vscroll_w - energy_w - 4.0).max(40.0);
    let show_chs = (((pre_grid_w - col_gutter - 4.0) / (26.0 * sc))
        .floor()
        .max(1.0) as usize)
        .min(total_ch);
    let need_hscroll = total_ch > show_chs;
    let hscroll_reserve = if need_hscroll { hscroll_h + 1.0 } else { 0.0 };

    let grid_area = Rect::from_min_max(
        oinner.min,
        Pos2::new(
            oinner.max.x - vscroll_w - energy_w - 3.0,
            oinner.max.y - footer_h - hscroll_reserve,
        ),
    );
    let ord_rows_vis = ((grid_area.height() - ord_row_h) / ord_row_h)
        .floor()
        .max(1.0) as usize;
    let max_ord = module.orders.len();
    let max_ord_scroll = max_ord.saturating_sub(ord_rows_vis);
    let playing_order = (eng.transport_playing() && eng.mode == PlayMode::Song)
        .then_some(eng.song_pos.min(max_ord.saturating_sub(1)));
    let mut ord_scroll = app.deck_order_scroll.min(max_ord_scroll);
    if app.selected_order < ord_scroll {
        ord_scroll = app.selected_order;
    } else if app.selected_order >= ord_scroll + ord_rows_vis {
        ord_scroll = (app.selected_order + 1).saturating_sub(ord_rows_vis);
    }
    if app.pattern.follow_playback {
        if let Some(po) = playing_order {
            if po < ord_scroll {
                ord_scroll = po;
            } else if po >= ord_scroll + ord_rows_vis {
                ord_scroll = (po + 1).saturating_sub(ord_rows_vis);
            }
        }
    }
    app.deck_order_scroll = ord_scroll;

    let max_ch_scroll = total_ch.saturating_sub(show_chs);
    let ch_scroll = app.deck_ch_scroll.min(max_ch_scroll);
    app.deck_ch_scroll = ch_scroll;
    let col_w = ((grid_area.width() - col_gutter - 4.0) / show_chs as f32).max(18.0);

    // Precompute compact voice accent per channel (LOOM3 orange, SID cyan).
    let ord_theme = app.theme;
    let ch_voice_col = |pat_opt: Option<&crate::model::Pattern>, ch: usize| -> Option<Color32> {
        let pat = pat_opt?;
        for r in 0..pat.rows {
            let cell = pat.get(r, ch, total_ch);
            if cell.instrument > 0 {
                if let Some(ins) = module.instruments.get((cell.instrument - 1) as usize) {
                    if ins.samples.iter().any(|s| {
                        s.generator
                            .as_deref()
                            .is_some_and(|g| g.model == crate::synth::SoundModel::Acid)
                    }) {
                        return Some(mapped(ord_theme, 0xFF8833));
                    }
                    if ins.sid.is_some()
                        || ins.samples.iter().any(|s| {
                            s.generator
                                .as_deref()
                                .is_some_and(|g| g.model == crate::synth::SoundModel::Sid)
                        })
                    {
                        return Some(pal.lcyan);
                    }
                }
            }
        }
        None
    };

    // Wheel scrolling on ORDER matrix without allocating an overlapping hover rect.
    if ui.rect_contains_pointer(grid_area) {
        let (sx, sy, shift_held) = ui.input(|i| {
            (
                i.smooth_scroll_delta.x,
                i.smooth_scroll_delta.y,
                i.modifiers.shift,
            )
        });
        if (shift_held && sy.abs() > 0.01 || sx.abs() > 0.01) && max_ch_scroll > 0 {
            let steps = if sx.abs() > 0.01 {
                scroll_wheel_steps(ui, "deck_ord_hwheel", sx)
            } else {
                -scroll_wheel_steps(ui, "deck_ord_hwheel", sy)
            };
            if steps != 0 {
                let next = (ch_scroll as i32 + steps).clamp(0, max_ch_scroll as i32) as usize;
                if next != ch_scroll {
                    app.deck_ch_scroll = next;
                    let last = (next + show_chs).min(total_ch);
                    app.set_status(format!(
                        "Deck channels {}-{} of {}",
                        next + 1,
                        last,
                        total_ch
                    ));
                    dirty = true;
                }
            }
        } else if sy.abs() > 0.01 && max_ord > 0 {
            let steps = scroll_wheel_steps(ui, "deck_ord_vwheel", -sy);
            if steps != 0 {
                let next = (app.selected_order as i32 + steps)
                    .clamp(0, max_ord.saturating_sub(1) as i32) as usize;
                if next != app.selected_order {
                    if eng.transport_playing() && app.pattern.follow_playback {
                        app.pattern.follow_playback = false;
                        app.set_status(FOLLOW_PAUSED_HINT);
                    }
                    app.select_order(next);
                    dirty = true;
                }
            }
        }
    }

    let drag_ord_id = egui::Id::unique("lt_deck_ord_drag");
    let mut pending_jump_cell: Option<(usize, usize)> = None;
    let mut pending_select_channel: Option<usize> = None;
    let mut pending_toggle_off: Option<(usize, usize, bool)> = None;
    let mut pending_reorder: Option<(usize, usize)> = None;
    let restart_pos = module.restart_pos as usize;

    let sel_pat_opt = module.pattern_at(module.pattern_for_order(app.selected_order));
    let p = ui.painter().with_clip_rect(grid_area);

    // Gutter header label
    p.text(
        Pos2::new(grid_area.min.x + 5.0, grid_area.min.y + ord_row_h * 0.5),
        Align2::LEFT_CENTER,
        "ORD PAT",
        font_mono((mono_fs - 3.0).max(7.5)),
        pal.dgray,
    );

    for c in 0..show_chs {
        let ch = ch_scroll + c;
        if ch >= total_ch {
            break;
        }
        let cx = grid_area.min.x + col_gutter + c as f32 * col_w;
        let muted_ch = eng.mute.get(ch).copied().unwrap_or(false);
        let cur_ch = ch == app.cursor_channel;
        let hrect = Rect::from_min_size(
            Pos2::new(cx + 1.0, grid_area.min.y + 1.0),
            Vec2::new((col_w - 2.0).max(4.0), (ord_row_h - 2.0).max(4.0)),
        );
        let hresp = ui.allocate_rect(hrect, Sense::click());
        if cur_ch {
            p.rect_filled(
                hrect,
                0.0,
                mix(
                    pal.panel_bg,
                    if muted_ch { pal.lred } else { pal.yellow },
                    if pal.is_light { 0.20 } else { 0.24 },
                ),
            );
        } else if hresp.hovered() {
            p.rect_filled(
                hrect,
                0.0,
                mix(
                    pal.panel_bg,
                    pal.lblue,
                    if pal.is_light { 0.14 } else { 0.18 },
                ),
            );
        }
        if hresp.hovered() {
            app.hover_hint = Some(format!(
                "CH{:02} — click to select and show first in Pattern",
                ch + 1
            ));
        }
        if hresp.clicked() {
            pending_select_channel = Some(ch);
        }
        let ch_lbl = if col_w >= 32.0 * sc {
            format!("CH{:02}", ch + 1)
        } else {
            format!("{:02}", ch + 1)
        };
        p.text(
            Pos2::new(cx + col_w * 0.5, grid_area.min.y + ord_row_h * 0.46),
            Align2::CENTER_CENTER,
            ch_lbl,
            font_mono((mono_fs - 2.5).max(7.5)),
            if muted_ch {
                pal.lred
            } else if cur_ch {
                pal.yellow
            } else if hresp.hovered() {
                pal.white
            } else {
                pal.lblue
            },
        );
        // Selected channel gets an illuminated 2.5px bar; otherwise show voice-colored underline.
        let underline = if cur_ch {
            Some(if muted_ch { pal.lred } else { pal.yellow })
        } else if muted_ch {
            Some(pal.lred)
        } else {
            ch_voice_col(sel_pat_opt, ch)
        };
        if let Some(vc) = underline {
            let bar_h = if cur_ch { 2.5 } else { 2.0 };
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(cx + 1.0, grid_area.min.y + ord_row_h - bar_h),
                    Vec2::new((col_w - 2.0).max(4.0), bar_h),
                ),
                0.0,
                vc,
            );
        }
    }

    let dragging_from = ui.ctx().data(|d| d.get_temp::<usize>(drag_ord_id));
    let ptr_down = ui.input(|i| i.pointer.primary_down());
    let ptr_pos = ui.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));

    for vis in 0..ord_rows_vis {
        let r = ord_scroll + vis;
        if r >= max_ord {
            break;
        }
        let oy = grid_area.min.y + ord_row_h + vis as f32 * ord_row_h;
        let selected = r == app.selected_order;
        let is_playing_ord = playing_order == Some(r);
        let is_restart = r == restart_pos && max_ord > 0;
        let rrect = Rect::from_min_size(
            Pos2::new(grid_area.min.x + 1.0, oy),
            Vec2::new(grid_area.width() - 2.0, ord_row_h),
        );
        let row_bg = if is_playing_ord {
            pal.play_row_bg
        } else if selected {
            pal.select_bg
        } else if vis % 2 == 0 {
            mix(pal.panel_bg, pal.panel_bg2, 0.32)
        } else {
            pal.panel_bg
        };
        p.rect_filled(rrect, 0.0, row_bg);
        if is_playing_ord {
            p.rect_filled(
                Rect::from_min_size(rrect.min, Vec2::new(2.5, ord_row_h)),
                0.0,
                pal.lred,
            );
        } else if selected {
            p.rect_filled(
                Rect::from_min_size(rrect.min, Vec2::new(2.5, ord_row_h)),
                0.0,
                pal.yellow,
            );
        } else if is_restart {
            p.rect_filled(
                Rect::from_min_size(rrect.min, Vec2::new(2.5, ord_row_h)),
                0.0,
                pal.lcyan,
            );
        }

        let pat_num = module.orders.get(r).copied().unwrap_or(0) as usize;
        let primary_col = classic_pattern_color(app.theme, pat_num);

        // Single left-gutter readout: "00 P00" (plus subtle loop-restart marker).
        let gut_r = Rect::from_min_size(
            Pos2::new(grid_area.min.x + 1.0, oy),
            Vec2::new(col_gutter - 1.0, ord_row_h),
        );
        p.text(
            Pos2::new(grid_area.min.x + 4.5, oy + ord_row_h * 0.5),
            Align2::LEFT_CENTER,
            format!("{r:02X}"),
            font_mono((mono_fs - 2.2).max(7.5)),
            if is_playing_ord || selected {
                pal.yellow
            } else {
                pal.lgray
            },
        );
        p.text(
            Pos2::new(grid_area.min.x + 23.0 * sc, oy + ord_row_h * 0.5),
            Align2::LEFT_CENTER,
            format!("P{pat_num:02X}"),
            font_mono((mono_fs - 2.5).max(7.5)),
            primary_col,
        );
        if is_restart {
            p.text(
                Pos2::new(gut_r.max.x - 3.0, oy + ord_row_h * 0.5),
                Align2::RIGHT_CENTER,
                "R",
                font_mono((mono_fs - 3.2).max(7.0)),
                pal.lcyan,
            );
        }
        let gresp = ui.allocate_rect(gut_r, Sense::click_and_drag());
        if gresp.hovered() && dragging_from.is_none() {
            app.hover_hint = Some(if is_restart {
                "Order slot (loop restart) — click to select, drag to reorder, 2× jump when playing"
                    .into()
            } else {
                "Order slot — click to select, drag to reorder, 2× jump when playing".into()
            });
        }
        if gresp.drag_started() {
            app.select_order(r);
            ui.ctx().data_mut(|d| d.insert_temp(drag_ord_id, r));
            dirty = true;
        } else if gresp.clicked() {
            act = Some(Action::OrderSelect(r));
        }
        if let Some(from) = dragging_from {
            let over_row = ptr_pos.is_some_and(|pos| rrect.contains(pos));
            if over_row && from != r {
                let bar_y = if r < from {
                    oy + 0.5
                } else {
                    rrect.max.y - 0.5
                };
                p.line_segment(
                    [Pos2::new(rrect.min.x, bar_y), Pos2::new(rrect.max.x, bar_y)],
                    Stroke::new(2.0_f32, pal.yellow),
                );
                if !ptr_down {
                    pending_reorder = Some((from, r));
                    ui.ctx().data_mut(|d| d.remove::<usize>(drag_ord_id));
                }
            }
        }

        // Visual note-density / 4-step silhouette channel cells.
        for c in 0..show_chs {
            let ch = ch_scroll + c;
            if ch >= total_ch {
                break;
            }
            let cx = grid_area.min.x + col_gutter + c as f32 * col_w;
            let cell_r = Rect::from_min_size(
                Pos2::new(cx + 1.0, oy + 1.5),
                Vec2::new((col_w - 2.0).max(4.0), (ord_row_h - 3.0).max(4.0)),
            );
            let lane = module.lane_ref(r, ch);
            let cresp = ui.allocate_rect(cell_r, Sense::click());

            match lane {
                LaneRef::Off => {
                    p.rect_filled(
                        cell_r,
                        0.0,
                        mix(row_bg, pal.red, if pal.is_light { 0.09 } else { 0.16 }),
                    );
                    p.text(
                        cell_r.center(),
                        Align2::CENTER_CENTER,
                        "×",
                        font_mono((mono_fs - 2.5).max(7.5)),
                        pal.lred,
                    );
                    if cresp.hovered() {
                        app.hover_hint =
                            Some(format!("CH{:02} lane OFF — right-click to unmute", ch + 1));
                    }
                    if cresp.secondary_clicked() {
                        pending_toggle_off = Some((r, ch, false));
                    } else if cresp.clicked() {
                        pending_jump_cell = Some((r, ch));
                    }
                }
                LaneRef::Primary | LaneRef::Pattern(_) => {
                    let is_override = matches!(lane, LaneRef::Pattern(_));
                    let lane_pat_idx = match lane {
                        LaneRef::Pattern(ov) => ov as usize,
                        _ => pat_num,
                    };
                    let lane_pat = module.pattern_at(lane_pat_idx);
                    let mut note_count = 0usize;
                    let total_rows = lane_pat.map(|pt| pt.rows.max(1)).unwrap_or(1);
                    if let Some(pt) = lane_pat {
                        for row in 0..pt.rows {
                            let cell = pt.get(row, ch, total_ch);
                            if cell.note > 0 && cell.note < NOTE_OFF {
                                note_count += 1;
                            }
                        }
                    }

                    let cell_p = p.with_clip_rect(cell_r.shrink2(Vec2::new(1.0, 0.0)));
                    let stamp = format!("P{lane_pat_idx:02X}");
                    let sfont = font_mono((mono_fs - 3.5).max(7.5));
                    if note_count == 0 && !is_override {
                        // Quiet slot still labels its pattern ID so the song map reads at a glance.
                        cell_p.rect_filled(
                            cell_r,
                            0.0,
                            mix(row_bg, pal.scope_bg, if pal.is_light { 0.45 } else { 0.35 }),
                        );
                        cell_p.text(
                            cell_r.center(),
                            Align2::CENTER_CENTER,
                            &stamp,
                            sfont,
                            pal.dgray,
                        );
                    } else {
                        let base_col = ch_voice_col(lane_pat, ch)
                            .unwrap_or_else(|| classic_pattern_color(app.theme, lane_pat_idx));
                        let density =
                            (note_count as f32 / (total_rows as f32 * 0.45)).clamp(0.18, 1.0);
                        let vu_boost =
                            if is_playing_ord && !eng.mute.get(ch).copied().unwrap_or(false) {
                                (eng.channel_vu(ch) * 0.35).clamp(0.0, 0.35)
                            } else {
                                0.0
                            };
                        let bg_mix = (0.14 + density * 0.24 + vu_boost).clamp(0.14, 0.65);
                        cell_p.rect_filled(cell_r, 0.0, mix(row_bg, base_col, bg_mix));
                        if is_override {
                            let amber = mapped(app.theme, 0xFFAA55);
                            p.rect_stroke(
                                cell_r,
                                0.0,
                                Stroke::new(1.25_f32, amber),
                                egui::StrokeKind::Inside,
                            );
                            let tg = cell_p.layout_no_wrap(stamp, sfont, pal.white);
                            let star_gap = (8.0 * sc).round();
                            let total_w = star_gap + tg.size().x;
                            let sx = cell_r.center().x - total_w * 0.5;
                            draw_override_star(
                                &cell_p,
                                Pos2::new(sx + star_gap * 0.38, cell_r.center().y),
                                (5.6 * sc).round(),
                                amber,
                            );
                            cell_p.galley(
                                Pos2::new(sx + star_gap, cell_r.center().y - tg.size().y * 0.5),
                                tg,
                                pal.white,
                            );
                        } else {
                            // Pattern-colored lane chip stamped with its Pxx pattern ID.
                            cell_p.text(
                                cell_r.center(),
                                Align2::CENTER_CENTER,
                                &stamp,
                                sfont,
                                pal.white,
                            );
                        }
                    }

                    if cresp.hovered() {
                        p.rect_stroke(
                            cell_r,
                            0.0,
                            Stroke::new(1.0_f32, pal.yellow),
                            egui::StrokeKind::Inside,
                        );
                        app.hover_hint = Some(format!(
                            "Ord {r:02X} P{lane_pat_idx:02X} CH{:02} ({note_count} notes) — click: open · right-click: mute lane",
                            ch + 1
                        ));
                    }
                    if cresp.secondary_clicked() {
                        pending_toggle_off = Some((r, ch, true));
                    } else if cresp.clicked() {
                        pending_jump_cell = Some((r, ch));
                    }
                }
            }
        }

        // Live horizontal playhead sweep along the bottom edge of the playing order row.
        if is_playing_ord {
            let play_rows = module
                .pattern_at(pat_num)
                .map(|pt| pt.rows.max(1))
                .unwrap_or(64);
            let frac = (eng.row as f32 / play_rows as f32).clamp(0.0, 1.0);
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(rrect.min.x, rrect.max.y - 2.0),
                    Vec2::new((rrect.width() * frac).max(2.0), 2.0),
                ),
                0.0,
                pal.yellow,
            );
        }
    }

    if !ptr_down && dragging_from.is_some() {
        ui.ctx().data_mut(|d| d.remove::<usize>(drag_ord_id));
    }

    let lane_idx_for_channel = |ch: usize| -> usize {
        let lanes = module.pattern_lanes();
        if let Some(i) = lanes
            .iter()
            .position(|lane| matches!(lane, PatternLane::Channel(c) if *c == ch))
        {
            i
        } else if let Some(gi) = module.channel_group_at(ch) {
            lanes
                .iter()
                .position(|lane| *lane == PatternLane::Group(gi))
                .unwrap_or(0)
        } else {
            ch.min(lanes.len().saturating_sub(1))
        }
    };
    if let Some(ch) = pending_select_channel {
        app.cursor_channel = ch;
        app.scroll_channel = lane_idx_for_channel(ch);
        app.set_status(format!(
            "Selected CH{:02} (first column in Pattern)",
            ch + 1
        ));
        dirty = true;
    }
    if let Some((r, ch)) = pending_jump_cell {
        if eng.transport_playing() && app.pattern.follow_playback {
            app.pattern.follow_playback = false;
        }
        app.select_order(r);
        app.cursor_channel = ch;
        app.scroll_channel = lane_idx_for_channel(ch);
        app.execute_action(Action::Tab(Screen::Pattern));
        dirty = true;
    }
    if let Some((r, ch, turn_off)) = pending_toggle_off {
        let next_lane = if turn_off {
            LaneRef::Off
        } else {
            LaneRef::Primary
        };
        app.set_arranger_lane(r, ch, next_lane);
        dirty = true;
    }
    if let Some((from, to)) = pending_reorder {
        app.move_order_to(from, to);
        dirty = true;
    }

    // Right-edge song-energy sparkline (overall note density per order row).
    let energy_rect = Rect::from_min_max(
        Pos2::new(grid_area.max.x + 1.0, grid_area.min.y + ord_row_h),
        Pos2::new(grid_area.max.x + 1.0 + energy_w, grid_area.max.y),
    );
    let ep = ui.painter().with_clip_rect(energy_rect);
    ep.rect_filled(energy_rect, 0.0, pal.scope_bg);
    if max_ord > 0 && energy_rect.height() > 2.0 {
        let denom = (total_ch * 16).max(1) as f32;
        for oi in 0..max_ord {
            let pat_idx = module.pattern_for_order(oi);
            let mut hits = 0usize;
            if let Some(pt) = module.pattern_at(pat_idx) {
                for row in 0..pt.rows {
                    for ch in 0..total_ch {
                        let c = pt.get(row, ch, total_ch);
                        if c.note > 0 && c.note < NOTE_OFF {
                            hits += 1;
                        }
                    }
                }
            }
            let density = (hits as f32 / denom).clamp(0.0, 1.0);
            let y0 = energy_rect.min.y + (oi as f32 / max_ord as f32) * energy_rect.height();
            let y1 = energy_rect.min.y + ((oi + 1) as f32 / max_ord as f32) * energy_rect.height();
            let eh = (y1 - y0).max(1.5);
            if density > 0.01 {
                let col = if playing_order == Some(oi) {
                    pal.yellow
                } else {
                    mix(pal.lcyan, pal.yellow, density)
                };
                let ew = (energy_rect.width() * density.sqrt()).clamp(1.0, energy_rect.width());
                ep.rect_filled(
                    Rect::from_min_size(Pos2::new(energy_rect.min.x, y0), Vec2::new(ew, eh)),
                    0.0,
                    col,
                );
            }
        }
    }

    // Vertical scrollbar (deck_order_scroll)
    let vscroll_rect = Rect::from_min_max(
        Pos2::new(energy_rect.max.x + 1.0, grid_area.min.y + ord_row_h),
        Pos2::new(oinner.max.x - 1.0, grid_area.max.y),
    );
    if let Some(next_scroll) = scrollbar_v(ui, vscroll_rect, max_ord, ord_rows_vis, ord_scroll, pal)
    {
        if eng.transport_playing() && app.pattern.follow_playback {
            app.pattern.follow_playback = false;
            app.set_status(FOLLOW_PAUSED_HINT);
        }
        app.deck_order_scroll = next_scroll;
        dirty = true;
    }

    // Horizontal scrollbar (deck_ch_scroll)
    if need_hscroll {
        let hscroll_rect = Rect::from_min_size(
            Pos2::new(grid_area.min.x + col_gutter, grid_area.max.y + 1.0),
            Vec2::new((grid_area.width() - col_gutter).max(16.0), hscroll_h),
        );
        if let Some(next_ch) = scrollbar_h(ui, hscroll_rect, total_ch, show_chs, ch_scroll, pal) {
            app.deck_ch_scroll = next_ch;
            let last = (next_ch + show_chs).min(total_ch);
            app.set_status(format!(
                "Deck channels {}-{} of {}",
                next_ch + 1,
                last,
                total_ch
            ));
            dirty = true;
        }
    }

    // Upgraded footer: quick arrangement buttons + song length/loop readout.
    let footer_rect = Rect::from_min_max(
        Pos2::new(oinner.min.x + 2.0, oinner.max.y - footer_h + 1.0),
        Pos2::new(oinner.max.x - 2.0, oinner.max.y - 2.0),
    );
    let fp = ui.painter().with_clip_rect(footer_rect);
    let mut fx = footer_rect.min.x + 2.0;
    for (lbl, bw, a) in [
        ("+", 18.0 * sc, Action::OrderAdd),
        ("-", 18.0 * sc, Action::OrderRemove),
        ("▲", 18.0 * sc, Action::OrderMoveUp),
        ("▼", 18.0 * sc, Action::OrderMoveDown),
        ("N", 18.0 * sc, Action::NewPattern),
        ("P-", 22.0 * sc, Action::OrderPatternDec),
        ("P+", 22.0 * sc, Action::OrderPatternInc),
        ("ARR", 30.0 * sc, Action::Tab(Screen::Arranger)),
    ] {
        let br = Rect::from_min_size(
            Pos2::new(fx, footer_rect.min.y),
            Vec2::new(bw, footer_rect.height()),
        );
        if br.max.x > footer_rect.max.x {
            break;
        }
        fp.rect_filled(br, 0.0, pal.btn_bg);
        fp.rect_stroke(
            br,
            0.0,
            Stroke::new(1.0_f32, pal.btn_hi),
            egui::StrokeKind::Inside,
        );
        let fg = if lbl == "ARR" { pal.lcyan } else { pal.white };
        // `ProFont Bold` has no U+25B2/U+25BC glyphs, so draw the move arrows as vectors.
        let tri_sz = (fs - 2.2).clamp(7.5, 11.0);
        if lbl == "▲" {
            draw_triangle_up(&fp, br.center(), tri_sz, fg);
        } else if lbl == "▼" {
            draw_triangle_down(&fp, br.center(), tri_sz, fg);
        } else {
            fp.text(
                br.center(),
                Align2::CENTER_CENTER,
                lbl,
                font_ui_bold((fs - 2.2).max(7.5)),
                fg,
            );
        }
        let resp = ui.allocate_rect(br, Sense::click());
        set_hover_hint(app, &resp, &a);
        if resp.clicked() {
            act = Some(a);
        }
        fx += bw + 2.0;
    }

    // Estimated total song duration readout (reuses Module::rough_duration_secs).
    let est_secs = module.rough_duration_secs().round().max(0.0) as u64;
    let summary_txt = format!(
        "{max_ord:02}o · {:02}:{:02} · R{:02X}",
        est_secs / 60,
        est_secs % 60,
        restart_pos.min(0xFF)
    );
    let summary_w = fp
        .layout_no_wrap(
            summary_txt.clone(),
            font_mono((fs - 2.8).max(7.5)),
            pal.dgray,
        )
        .size()
        .x;
    if footer_rect.max.x - summary_w - 4.0 > fx + 4.0 {
        fp.text(
            Pos2::new(footer_rect.max.x - 3.0, footer_rect.center().y),
            Align2::RIGHT_CENTER,
            summary_txt,
            font_mono((fs - 2.8).max(7.5)),
            pal.lgray,
        );
    }

    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}

fn tabs_right_info(app: &App, module: &crate::model::Module) -> String {
    match app.screen {
        Screen::Pattern => {
            let pat_idx = app.current_pattern_index(module);
            let rows = module
                .pattern_at(pat_idx)
                .map(|p| p.rows)
                .unwrap_or(DEFAULT_ROWS);
            format!(
                "Mode: {} · P{:02X} R{:02X}",
                if app.pattern.edit_mode {
                    "EDIT"
                } else {
                    "JAZZ"
                },
                pat_idx,
                app.pattern.cursor_row.min(rows.saturating_sub(1))
            )
        }
        Screen::Instrument => {
            let n = module
                .instruments
                .get((app.selected_instrument.saturating_sub(1)) as usize)
                .map(|i| i.samples.len())
                .unwrap_or(0);
            format!(
                "INS {:02X} S{}/{} {}",
                app.selected_instrument,
                if n == 0 { 0 } else { app.selected_sample + 1 },
                n,
                match app.instrument.env_edit {
                    EnvKind::Vol => "VOL",
                    EnvKind::Pan => "PAN",
                }
            )
        }
        Screen::Sample => {
            let ins = module
                .instruments
                .get((app.selected_instrument.saturating_sub(1)) as usize);
            let n = ins.map(|i| i.samples.len()).unwrap_or(0);
            match ins.and_then(|i| i.samples.get(app.selected_sample)) {
                Some(s) => format!(
                    "I{:02X} S{}/{} {}FR",
                    app.selected_instrument,
                    app.selected_sample + 1,
                    n,
                    s.frames()
                ),
                None => format!("I{:02X} S0/{}", app.selected_instrument, n),
            }
        }
        Screen::Orders => format!(
            "SNG {:02X} ORD {:02X} PAT",
            module.orders.len(),
            module.patterns.len()
        ),
        Screen::Arranger => format!(
            "SLOT {:02X}/{:02X} OVR {:02X}",
            app.selected_order
                .min(module.orders.len().saturating_sub(1)),
            module.orders.len(),
            module.arranger_override_count()
        ),
        Screen::Jam => {
            let total = module.orders.len().max(1);
            let pages = app.jam_page_count(total);
            format!(
                "JAM PG {}/{} CLIPS {}",
                app.jam.page.min(pages - 1) + 1,
                pages,
                total
            )
        }
        Screen::Grid => {
            if app.grid_setup_visible(module) {
                "GRD SETUP".to_string()
            } else {
                let gidx = app.grid.index.min(module.grids.len().saturating_sub(1));
                let grid = &module.grids[gidx];
                let pat_idx = app.current_pattern_index(module);
                let rows = module
                    .pattern_at(pat_idx)
                    .map(|p| p.rows)
                    .unwrap_or(DEFAULT_ROWS);
                let pages = crate::grid::page_count(rows);
                format!(
                    "GRD {}/{} {:02}C PG{}/{}",
                    gidx + 1,
                    module.grids.len(),
                    grid.columns.len(),
                    app.grid.page.min(pages - 1) + 1,
                    pages
                )
            }
        }
        Screen::Export => format!("EXP {}", app.export_studio.preset.label()),
        Screen::Help => format!("LoomTrak Studio {}", env!("CARGO_PKG_VERSION")),
        Screen::Visualizer => format!("VIS COR {:+.2}", app.vis.correlation),
        Screen::Tutorial => {
            let total = tutorial::step_count();
            format!(
                "GUIDE {:02}/{:02}",
                app.help.tutorial_step.min(total.saturating_sub(1)) + 1,
                total
            )
        }
    }
}

fn draw_tabs(ui: &mut Ui, rect: Rect, app: &mut App, eng: &Engine, pal: &Palette, sc: f32) -> bool {
    let mut dirty = false;
    let mut act = None;
    let fs = (11.0 * sc).clamp(9.5, 14.0);
    let p = ui.painter();
    p.rect_filled(rect, 0.0, pal.panel_bg);
    p.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0_f32, pal.panel_line),
    );

    let pat_idx = app.current_pattern_index(&eng.module);
    let pat_slot_w = (76.0 * sc).round();
    let btn_h = rect.height() - 3.0;
    let mut child_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child_ui.spacing_mut().item_spacing.x = 3.0;
    child_ui.add_space(2.0);
    let exp_tab_lbl;
    let export_label = if let Some(job) = &app.export_studio_job {
        let pct = (job.snapshot().fraction * 100.0).round().clamp(0.0, 99.0) as u32;
        exp_tab_lbl = format!("EXPORT {pct}%");
        exp_tab_lbl.as_str()
    } else {
        "EXPORT"
    };
    let tabs: [(&str, Screen); 7] = [
        ("F2 PATTERN", Screen::Pattern),
        ("F3 INST", Screen::Instrument),
        ("F4 GRID", Screen::Grid),
        ("F12 SONG", Screen::Orders),
        ("ARRANGER", Screen::Arranger),
        ("JAM", Screen::Jam),
        (export_label, Screen::Export),
    ];
    for (i, (label, scr)) in tabs.iter().enumerate() {
        let active =
            app.screen == *scr || (*scr == Screen::Instrument && app.screen == Screen::Sample);
        let action = Action::Tab(*scr);
        let fg = if *scr == Screen::Export && app.export_studio_job.is_some() {
            Some(pal.lgreen)
        } else if active {
            Some(pal.yellow)
        } else {
            Some(pal.lgray)
        };
        let resp = bevel_button(
            &mut child_ui,
            label,
            pal,
            active,
            fg,
            None,
            Vec2::new(40.0 * sc, btn_h),
            fs - 0.5,
        );
        set_hover_hint(app, &resp, &action);
        if resp.clicked() {
            act = Some(action);
        }
        // Always reserve a fixed slot after F2 PATTERN so F3 INST..AI never shift horizontally.
        if i == 0 {
            let (slot_rect, _) =
                child_ui.allocate_exact_size(Vec2::new(pat_slot_w, btn_h), Sense::hover());
            if app.screen == Screen::Pattern {
                let detached = app.pattern.edit.is_some();
                let pat_lbl = if detached {
                    format!("PAT {pat_idx:02X}*  ")
                } else {
                    format!("PAT {pat_idx:02X}  ")
                };
                let pat_fg = if detached {
                    mapped(app.theme, 0xFFAA55)
                } else {
                    pal.lcyan
                };
                let pat_bg = if detached {
                    mapped(app.theme, 0x442200)
                } else {
                    pal.scope_bg
                };
                let mut pat_ui = child_ui.new_child(egui::UiBuilder::new().max_rect(slot_rect));
                let pat_resp = bevel_button(
                    &mut pat_ui,
                    &pat_lbl,
                    pal,
                    app.pattern.menu_open || detached,
                    Some(pat_fg),
                    Some(pat_bg),
                    slot_rect.size(),
                    fs - 0.5,
                );
                store_anchor_rect(ui.ctx(), "pattern_menu", pat_resp.rect);
                draw_triangle_down(
                    pat_ui.painter(),
                    Pos2::new(pat_resp.rect.max.x - 9.0 * sc, pat_resp.rect.center().y),
                    (fs * 0.65).clamp(5.5, 8.5),
                    if app.pattern.menu_open || detached {
                        pal.yellow
                    } else {
                        pat_fg
                    },
                );
                set_hover_hint(app, &pat_resp, &Action::PatternMenu);
                if pat_resp.clicked() {
                    act = Some(Action::PatternMenu);
                }
            }
        }
    }
    let ai_open = matches!(app.dialog, Some(Dialog::AiAssist));
    let ai_resp = bevel_button(
        &mut child_ui,
        "AI",
        pal,
        ai_open,
        Some(if ai_open { pal.yellow } else { pal.lcyan }),
        None,
        Vec2::new(30.0 * sc, btn_h),
        fs - 0.5,
    );
    set_hover_hint(app, &ai_resp, &Action::OpenAiAssist);
    if ai_resp.clicked() {
        act = Some(Action::OpenAiAssist);
    }

    let tabs_end_x = child_ui.min_rect().max.x;
    let info_avail = (rect.max.x - 8.0 - (tabs_end_x + 8.0)).max(0.0);
    if info_avail >= 36.0 {
        let info = take_chars(&tabs_right_info(app, &eng.module), 22);
        let clip = Rect::from_min_max(
            Pos2::new(tabs_end_x + 8.0, rect.min.y),
            Pos2::new(rect.max.x - 6.0, rect.max.y),
        );
        ui.painter().with_clip_rect(clip).text(
            Pos2::new(rect.max.x - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            info,
            font_mono(fs - 0.5),
            pal.lgray,
        );
    }

    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}

fn draw_sidebar(ui: &mut Ui, app: &mut App, eng: &Engine, pal: &Palette, sc: f32) -> bool {
    let mut dirty = false;
    let mut act = None;
    let full = ui.available_rect_before_wrap();
    let header_h = (17.0 * sc).round();
    let fs = (11.0 * sc).clamp(9.5, 13.5);
    let mono_fs = (11.0 * sc).clamp(9.5, 13.5);
    let gap = 3.0;
    let module = &eng.module;

    let h = full.height();
    let aud_h = (38.0 * sc).round();
    let avail_h = (h - aud_h - 3.0 * gap).max(3.0);
    let ins_min = (96.0_f32).min(avail_h / 3.0);
    let mix_min = (96.0_f32).min(avail_h / 3.0);
    let insp_min = (88.0_f32).min(avail_h / 3.0);
    let mut layout = load_panel_layout(ui.ctx());
    let interactive_splits = app.dialog.is_none() && app.help.overlay.is_none();

    let ins_default_h = (h * 0.36).clamp(150.0, 320.0).round();
    let insp_default_h = (h * 0.25).clamp(120.0, 220.0).round();
    let ins_max_init = (avail_h - mix_min - insp_min).max(ins_min);
    let ins_h = resolve_split_px(
        layout.sidebar_ins_h,
        h,
        ins_default_h,
        ins_min,
        ins_max_init,
    );
    let insp_max_h = (avail_h - ins_h - mix_min).max(insp_min);
    let insp_h = resolve_split_px(
        layout.sidebar_insp_h,
        h,
        insp_default_h,
        insp_min,
        insp_max_h,
    );

    let ins_rect = Rect::from_min_size(
        Pos2::new(full.min.x + gap, full.min.y),
        Vec2::new(full.width() - gap, ins_h),
    );
    let aud_rect = Rect::from_min_size(
        Pos2::new(full.min.x + gap, ins_rect.max.y + gap),
        Vec2::new(full.width() - gap, aud_h),
    );
    let insp_rect = Rect::from_min_size(
        Pos2::new(full.min.x + gap, full.max.y - insp_h),
        Vec2::new(full.width() - gap, insp_h),
    );
    let mix_rect = Rect::from_min_max(
        Pos2::new(full.min.x + gap, aud_rect.max.y + gap),
        Pos2::new(full.max.x, insp_rect.min.y - gap),
    );

    let mut split_changed = false;
    let ins_split = Rect::from_center_size(
        Pos2::new(ins_rect.center().x, ins_rect.max.y + gap * 0.5),
        Vec2::new(ins_rect.width(), 7.0),
    );
    match panel_splitter(
        ui,
        app,
        "sidebar_ins_h",
        ins_split,
        true,
        pal,
        interactive_splits,
    ) {
        SplitterEvent::Drag(dy) => {
            let max_ins = (avail_h - insp_h - mix_min).max(ins_min);
            let next = (ins_h + dy).clamp(ins_min, max_ins);
            layout.sidebar_ins_h = Some(frac_to_permille(next / h.max(1.0)));
            split_changed = true;
        }
        SplitterEvent::Reset => {
            layout.sidebar_ins_h = None;
            split_changed = true;
        }
        SplitterEvent::None => {}
    }
    let insp_split = Rect::from_center_size(
        Pos2::new(insp_rect.center().x, insp_rect.min.y - gap * 0.5),
        Vec2::new(insp_rect.width(), 7.0),
    );
    match panel_splitter(
        ui,
        app,
        "sidebar_insp_h",
        insp_split,
        true,
        pal,
        interactive_splits,
    ) {
        SplitterEvent::Drag(dy) => {
            let next = (insp_h - dy).clamp(insp_min, insp_max_h);
            layout.sidebar_insp_h = Some(frac_to_permille(next / h.max(1.0)));
            split_changed = true;
        }
        SplitterEvent::Reset => {
            layout.sidebar_insp_h = None;
            split_changed = true;
        }
        SplitterEvent::None => {}
    }
    if split_changed {
        store_panel_layout(ui.ctx(), layout);
        dirty = true;
    }

    // ── INSTRUMENTS list (with groups + scrollbar + drag-and-drop) ─────
    let total_instruments = module.instruments.len().min(MAX_INSTRUMENTS).max(1);
    let has_groups = !module.instrument_groups.is_empty();
    let lanes = module.instrument_lanes();
    let total_lanes = lanes.len().max(1);
    let row_h = (16.0 * sc).clamp(13.5, 19.0).round();
    let ins_inner_h = (ins_rect.height() - header_h - 1.0).max(row_h);
    let vis_rows = (ins_inner_h / row_h).floor().max(1.0) as usize;
    let max_scroll = if has_groups {
        total_lanes.saturating_sub(vis_rows)
    } else {
        total_instruments.saturating_sub(vis_rows)
    };
    let scroll = if has_groups {
        let focus = app.sidebar_instrument_focus_lane(module);
        visible_scroll_offset(app.side_instr_scroll, focus, total_lanes, vis_rows)
    } else {
        let sel_idx =
            (app.current_instrument_number().saturating_sub(1) as usize).min(total_instruments - 1);
        visible_scroll_offset(app.side_instr_scroll, sel_idx, total_instruments, vis_rows)
    }
    .min(max_scroll);
    app.side_instr_scroll = scroll;

    let title = if has_groups {
        format!(
            "INSTRUMENTS {:02X} +{}G",
            total_instruments,
            module.instrument_groups.len()
        )
    } else {
        format!(
            "INSTRUMENTS {:02X}-{:02X}/{:02X}",
            scroll + 1,
            (scroll + vis_rows).min(total_instruments),
            total_instruments
        )
    };
    let inner = panel_frame(ui, ins_rect, &title, pal.yellow, pal, header_h);
    let b_sz = (15.0 * sc).round();
    let del_r = Rect::from_min_size(
        Pos2::new(ins_rect.max.x - b_sz - 3.0, ins_rect.min.y + 1.0),
        Vec2::new(b_sz, header_h - 2.0),
    );
    let add_r = Rect::from_min_size(
        Pos2::new(del_r.min.x - b_sz - 2.0, ins_rect.min.y + 1.0),
        Vec2::new(b_sz, header_h - 2.0),
    );
    for (r, lbl, a) in [
        (add_r, "+", Action::OpenAddInstrument),
        (del_r, "-", Action::RemoveInstrument),
    ] {
        let p = ui.painter();
        p.rect_filled(r, 0.0, pal.btn_bg);
        p.rect_stroke(
            r,
            0.0,
            Stroke::new(1.0_f32, pal.btn_hi),
            egui::StrokeKind::Inside,
        );
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            lbl,
            font_ui_bold(fs - 1.5),
            pal.white,
        );
        let resp = ui.allocate_rect(r, Sense::click());
        set_hover_hint(app, &resp, &a);
        if resp.clicked() {
            act = Some(a);
        }
    }

    let vscroll_w = (9.0 * sc).round().max(8.0);
    let list_rect = Rect::from_min_max(
        inner.min,
        Pos2::new(inner.max.x - vscroll_w - 1.0, inner.max.y),
    );
    let vscroll_rect = Rect::from_min_max(Pos2::new(list_rect.max.x + 1.0, inner.min.y), inner.max);
    let (shift_down, ctrl_down) =
        ui.input(|i| (i.modifiers.shift, i.modifiers.ctrl || i.modifiers.mac_cmd));
    let selected_idx = app.current_instrument_number().saturating_sub(1) as usize;
    let sel_set = app.instrument_selection_within(total_instruments);
    let multi_selected = sel_set.len() > 1;

    // Wheel scrolling on INSTRUMENTS (never overwrites app.side_instr_scroll with stale local copy).
    if ui.rect_contains_pointer(list_rect) {
        let sy = ui.input(|i| i.smooth_scroll_delta.y);
        let steps = scroll_wheel_steps(ui, "side_ins_wheel", -sy);
        if steps != 0 {
            app.wheel_instrument_list(steps, vis_rows);
            dirty = true;
        }
    }

    // Track drag state on `app.instrument_drag` so Esc in global_keys cancels it cleanly.
    let ptr_pos = ui.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.hover_pos()));
    let ptr_down = ui.input(|i| i.pointer.primary_down());
    let ptr_clicked = ui.input(|i| i.pointer.primary_clicked());
    let mut drag_started_from: Option<(usize, Pos2)> = None;
    let mut clicked_any_ins_row = false;
    let mut hovered_target: Option<InstrumentDropTarget> = None;

    let drag_before = app.instrument_drag;
    if let Some(mut drag) = drag_before {
        if ptr_down {
            if !drag.active {
                if let Some(pos) = ptr_pos {
                    let dx = (pos.x.round() as i32 - drag.start_x).abs();
                    let dy = (pos.y.round() as i32 - drag.start_y).abs();
                    if dx >= 4 || dy >= 4 {
                        drag.active = true;
                        stop_preview_for_shell(app);
                        set_instrument_drag_status_for_shell(app, module, drag);
                        dirty = true;
                    }
                }
            }
            app.instrument_drag = Some(drag);
        }
    }
    let active_drag = app.instrument_drag.filter(|d| d.active);
    let list_bottom = list_rect.min.y + 1.0 + vis_rows as f32 * row_h;

    let lp = ui.painter().with_clip_rect(list_rect);
    let mut src_row_rect: Option<Rect> = None;
    let mut tgt_row_rect: Option<Rect> = None;

    for i in 0..vis_rows {
        let lane_idx = scroll + i;
        let Some(lane) = lanes.get(lane_idx).copied() else {
            break;
        };
        let rr = Rect::from_min_size(
            Pos2::new(
                list_rect.min.x + 1.0,
                list_rect.min.y + 1.0 + i as f32 * row_h,
            ),
            Vec2::new(list_rect.width() - 2.0, row_h),
        );
        match lane {
            InstrumentLane::Group(gi) => {
                let Some(group) = module.instrument_groups.get(gi) else {
                    continue;
                };
                let sel = app.selected_instrument_group == Some(gi);
                let accent = classic_group_accent(app.theme, gi);
                lp.rect_filled(
                    rr,
                    0.0,
                    if sel {
                        pal.select_bg
                    } else {
                        mix(pal.panel_bg2, accent, 0.16)
                    },
                );
                lp.rect_filled(
                    Rect::from_min_size(rr.min, Vec2::new(2.0, rr.height())),
                    0.0,
                    if sel { pal.yellow } else { accent },
                );
                lp.line_segment(
                    [rr.left_bottom(), rr.right_bottom()],
                    Stroke::new(
                        1.0_f32,
                        if sel {
                            pal.yellow
                        } else {
                            mix(accent, pal.black, 0.45)
                        },
                    ),
                );
                let tri_col = if sel { pal.yellow } else { accent };
                let tri_pos = Pos2::new(rr.min.x + 9.0, rr.center().y);
                let tri_sz = (fs * 0.68).clamp(6.0, 9.0);
                if group.collapsed {
                    draw_triangle_right(&lp, tri_pos, tri_sz, tri_col);
                } else {
                    draw_triangle_down(&lp, tri_pos, tri_sz, tri_col);
                }
                let rng_txt = format!("{:02X}-{:02X}", group.start + 1, group.start + group.count);
                let rng_w = lp
                    .layout_no_wrap(rng_txt.clone(), font_mono(mono_fs - 2.0), accent)
                    .size()
                    .x;
                lp.text(
                    Pos2::new(rr.max.x - 5.0, rr.center().y),
                    Align2::RIGHT_CENTER,
                    rng_txt,
                    font_mono(mono_fs - 2.0),
                    if sel {
                        pal.yellow
                    } else {
                        mix(accent, pal.white, 0.25)
                    },
                );
                let gname_clip = Rect::from_min_max(
                    Pos2::new(rr.min.x + 18.0, rr.min.y),
                    Pos2::new((rr.max.x - rng_w - 10.0).max(rr.min.x + 20.0), rr.max.y),
                );
                lp.with_clip_rect(gname_clip).text(
                    Pos2::new(gname_clip.min.x, rr.center().y),
                    Align2::LEFT_CENTER,
                    &group.name,
                    font_ui_bold(fs - 0.5),
                    if sel { pal.yellow } else { pal.white },
                );

                if let Some(drag) = active_drag {
                    if let Some(pos) = ptr_pos {
                        if rr.contains(pos) {
                            let line_y = if group.collapsed {
                                rr.max.y
                            } else {
                                (rr.min.y + (1 + group.count) as f32 * row_h).min(list_bottom)
                            };
                            hovered_target = Some(InstrumentDropTarget {
                                insert_before: group
                                    .start
                                    .saturating_add(group.count)
                                    .min(module.instruments.len().min(MAX_INSTRUMENTS)),
                                group: Some(gi),
                                lane: lane_idx,
                                line_y: line_y.round() as i32,
                            });
                        }
                    }
                    if drag.target.is_some_and(|t| t.lane == lane_idx) {
                        tgt_row_rect = Some(rr);
                    }
                }

                let toggle_r = Rect::from_min_size(rr.min, Vec2::new(16.0 * sc, rr.height()));
                let select_r = Rect::from_min_max(Pos2::new(toggle_r.max.x, rr.min.y), rr.max);
                let tr = ui.allocate_rect(toggle_r, Sense::click());
                set_hover_hint(app, &tr, &Action::InstrumentGroupToggle(gi));
                if tr.clicked() {
                    clicked_any_ins_row = true;
                    app.instrument_list_focus = true;
                    act = Some(Action::InstrumentGroupToggle(gi));
                } else {
                    let sr = ui.allocate_rect(select_r, Sense::click());
                    set_hover_hint(app, &sr, &Action::InstrumentGroupSelect(gi));
                    if sr.clicked() {
                        clicked_any_ins_row = true;
                        app.instrument_list_focus = true;
                        act = Some(Action::InstrumentGroupSelect(gi));
                    }
                }
            }
            InstrumentLane::Instrument(idx) => {
                let Some(ins) = module.instruments.get(idx) else {
                    continue;
                };
                let sel = idx == selected_idx;
                let in_multi = multi_selected && sel_set.contains(&idx);
                let member_group = module.instrument_group_at(idx).and_then(|gi| {
                    module
                        .instrument_groups
                        .get(gi)
                        .filter(|g| !g.collapsed)
                        .map(|_| gi)
                });
                let has_any = ins.has_samples()
                    || !ins.name.is_empty()
                    || ins.samples.iter().any(|s| !s.name.is_empty());
                let mut bg = if i % 2 == 0 {
                    mix(pal.panel_bg, pal.panel_bg2, 0.35)
                } else {
                    pal.panel_bg
                };
                if let Some(gi) = member_group {
                    bg = mix(bg, classic_group_accent(app.theme, gi), 0.10);
                }
                if in_multi {
                    bg = mapped(app.theme, 0x0D2B55);
                }
                if sel {
                    bg = pal.select_bg;
                }
                lp.rect_filled(rr, 0.0, bg);
                if sel {
                    lp.rect_filled(
                        Rect::from_min_size(rr.min, Vec2::new(2.0, rr.height())),
                        0.0,
                        pal.yellow,
                    );
                } else if let Some(gi) = member_group {
                    lp.rect_filled(
                        Rect::from_min_size(rr.min, Vec2::new(2.0, rr.height())),
                        0.0,
                        mix(classic_group_accent(app.theme, gi), pal.black, 0.25),
                    );
                } else if in_multi {
                    lp.rect_filled(
                        Rect::from_min_size(rr.min, Vec2::new(2.0, rr.height())),
                        0.0,
                        pal.lblue,
                    );
                }

                if let Some(drag) = active_drag {
                    if drag.from == idx {
                        src_row_rect = Some(rr);
                    }
                    if let Some(pos) = ptr_pos {
                        if rr.contains(pos) {
                            let after = pos.y >= rr.center().y;
                            hovered_target = Some(InstrumentDropTarget {
                                insert_before: if after { idx + 1 } else { idx }
                                    .min(module.instruments.len().min(MAX_INSTRUMENTS)),
                                group: module.instrument_group_at(idx),
                                lane: lane_idx,
                                line_y: (if after { rr.max.y } else { rr.min.y }).round() as i32,
                            });
                        }
                    }
                    if drag.target.is_some_and(|t| t.lane == lane_idx) {
                        tgt_row_rect = Some(rr);
                    }
                }

                let display = if !ins.name.is_empty() {
                    ins.name.as_str()
                } else if let Some(s) = ins.samples.iter().find(|s| !s.name.is_empty()) {
                    s.name.as_str()
                } else if ins.has_samples() {
                    "(unnamed)"
                } else {
                    "--"
                };
                lp.text(
                    Pos2::new(rr.min.x + 5.0, rr.center().y),
                    Align2::LEFT_CENTER,
                    format!("{:02X}", idx + 1),
                    font_mono(mono_fs - 1.0),
                    if sel {
                        pal.yellow
                    } else if in_multi {
                        pal.white
                    } else if has_any {
                        pal.lcyan
                    } else {
                        pal.dgray
                    },
                );
                let badge_col = if ins.sid.is_some()
                    || ins.samples.iter().any(|s| {
                        s.generator
                            .as_deref()
                            .is_some_and(|g| g.model == crate::synth::SoundModel::Sid)
                    }) {
                    Some(pal.lmagenta)
                } else if ins.samples.iter().any(|s| {
                    s.generator
                        .as_deref()
                        .is_some_and(|g| g.model == crate::synth::SoundModel::Acid)
                }) {
                    Some(pal.lgreen)
                } else if ins.samples.iter().any(|s| {
                    s.generator
                        .as_deref()
                        .is_some_and(|g| g.model == crate::synth::SoundModel::Synth)
                }) {
                    Some(pal.lcyan)
                } else if ins.samples.iter().any(|s| {
                    s.generator
                        .as_deref()
                        .is_some_and(|g| g.model == crate::synth::SoundModel::Drum)
                }) {
                    Some(mapped(app.theme, 0xFF8833))
                } else if ins.samples.iter().any(|s| {
                    s.generator
                        .as_deref()
                        .is_some_and(|g| g.model == crate::synth::SoundModel::Fx)
                }) {
                    Some(pal.yellow)
                } else {
                    None
                };
                let count_x_reserve = if ins.has_samples() { 26.0 * sc } else { 8.0 };
                let name_col = if sel {
                    pal.yellow
                } else if in_multi {
                    pal.white
                } else if has_any {
                    pal.lgray
                } else {
                    pal.dgray
                };
                let name_right = if app.screen == Screen::Pattern {
                    // Human-readable model tags instead of cryptic `1s` sample counts.
                    let tag_info: Option<(&'static str, Color32)> = if ins.sid.is_some()
                        || ins.samples.iter().any(|s| {
                            s.generator
                                .as_deref()
                                .is_some_and(|g| g.model == crate::synth::SoundModel::Sid)
                        }) {
                        Some(("SID", pal.lmagenta))
                    } else if ins.samples.iter().any(|s| {
                        s.generator
                            .as_deref()
                            .is_some_and(|g| g.model == crate::synth::SoundModel::Acid)
                    }) {
                        Some(("L3", mapped(app.theme, 0xFF8833)))
                    } else if ins.samples.iter().any(|s| {
                        s.generator
                            .as_deref()
                            .is_some_and(|g| g.model == crate::synth::SoundModel::Studio)
                    }) {
                        Some(("ST", mapped(app.theme, 0x55E6FF)))
                    } else if ins.samples.iter().any(|s| {
                        s.generator
                            .as_deref()
                            .is_some_and(|g| g.model == crate::synth::SoundModel::Synth)
                    }) {
                        Some(("SYN", pal.lcyan))
                    } else if ins.samples.iter().any(|s| {
                        s.generator
                            .as_deref()
                            .is_some_and(|g| g.model == crate::synth::SoundModel::Drum)
                    }) {
                        Some(("DRM", mapped(app.theme, 0xFFAA55)))
                    } else if ins.samples.iter().any(|s| {
                        s.generator
                            .as_deref()
                            .is_some_and(|g| g.model == crate::synth::SoundModel::Fx)
                    }) {
                        Some(("FX", pal.yellow))
                    } else if ins.has_samples() {
                        Some(("SMP", pal.lgray))
                    } else {
                        None
                    };
                    if let Some((ts, tc)) = tag_info {
                        let tg = lp.layout_no_wrap(
                            ts.to_string(),
                            font_mono((mono_fs - 1.5).max(7.5)),
                            tc,
                        );
                        let tw = tg.size().x;
                        lp.galley(
                            Pos2::new(rr.max.x - 5.0 - tw, rr.center().y - tg.size().y * 0.5),
                            tg,
                            tc,
                        );
                        rr.max.x - 5.0 - tw - 5.0
                    } else {
                        rr.max.x - 8.0
                    }
                } else {
                    let badge_x = rr.max.x - count_x_reserve - 6.0;
                    if let Some(bc) = badge_col {
                        lp.rect_filled(
                            Rect::from_center_size(
                                Pos2::new(badge_x, rr.center().y),
                                Vec2::splat(5.0),
                            ),
                            0.0,
                            bc,
                        );
                    }
                    if ins.has_samples() {
                        let n = ins.samples.iter().filter(|s| !s.data.is_empty()).count();
                        lp.text(
                            Pos2::new(rr.max.x - 5.0, rr.center().y),
                            Align2::RIGHT_CENTER,
                            format!("{n}s"),
                            font_mono(mono_fs - 1.5),
                            pal.dgray,
                        );
                    }
                    if badge_col.is_some() {
                        badge_x - 6.0
                    } else {
                        rr.max.x - count_x_reserve
                    }
                };
                let name_clip = Rect::from_min_max(
                    Pos2::new(rr.min.x + 26.0 * sc, rr.min.y),
                    Pos2::new(name_right.max(rr.min.x + 28.0 * sc), rr.max.y),
                );
                lp.with_clip_rect(name_clip).text(
                    Pos2::new(name_clip.min.x, rr.center().y),
                    Align2::LEFT_CENTER,
                    display,
                    if sel { font_ui_bold(fs) } else { font_ui(fs) },
                    name_col,
                );

                let resp = ui.allocate_rect(rr, Sense::click_and_drag());
                set_hover_hint(app, &resp, &Action::InstrumentSelect(idx));
                if resp.drag_started() && !shift_down && !ctrl_down {
                    if let Some(pos) = ptr_pos {
                        drag_started_from = Some((idx, pos));
                    }
                }
                if resp.secondary_clicked() {
                    clicked_any_ins_row = true;
                    app.last_instrument_click = None;
                    app.instrument_list_focus = true;
                    app.select_instrument((idx + 1) as u16);
                    app.open_rename_instrument();
                    dirty = true;
                } else if resp.clicked() {
                    clicked_any_ins_row = true;
                    app.instrument_list_focus = true;
                    if shift_down {
                        act = Some(Action::InstrumentExtend(idx));
                    } else if ctrl_down {
                        act = Some(Action::InstrumentTogglePick(idx));
                    } else {
                        act = Some(Action::InstrumentSelect(idx));
                    }
                }
            }
        }
    }

    if let Some((idx, pos)) = drag_started_from {
        app.instrument_drag = Some(InstrumentDrag {
            from: idx,
            start_x: pos.x.round() as i32,
            start_y: pos.y.round() as i32,
            active: false,
            target: None,
        });
    }

    if ptr_clicked && !clicked_any_ins_row && act.is_none() {
        app.last_instrument_click = None;
        app.last_instrument_group_click = None;
    }

    // Draw source/target outlines and insertion line, and commit or cancel on release.
    if let Some(mut drag) = app.instrument_drag.filter(|d| d.active) {
        if let Some(sr) = src_row_rect {
            lp.rect_stroke(
                sr.shrink(0.5),
                0.0,
                Stroke::new(1.5_f32, pal.lcyan),
                egui::StrokeKind::Inside,
            );
        }
        if let Some(tr) = tgt_row_rect {
            lp.rect_stroke(
                tr.shrink(0.5),
                0.0,
                Stroke::new(1.5_f32, pal.yellow),
                egui::StrokeKind::Inside,
            );
        }
        let target_changed = hovered_target != drag.target;
        drag.target = hovered_target;
        if let Some(target) = drag.target {
            let line_y = (target.line_y as f32).clamp(list_rect.min.y + 1.0, list_bottom - 1.0);
            lp.line_segment(
                [
                    Pos2::new(list_rect.min.x + 2.0, line_y),
                    Pos2::new(list_rect.max.x - 2.0, line_y),
                ],
                Stroke::new(2.0_f32, pal.yellow),
            );
        }
        if !ptr_down {
            let from = drag.from;
            let drop_target = drag.target;
            app.instrument_drag = None;
            app.apply_instrument_drop(from, drop_target);
            dirty = true;
        } else {
            app.instrument_drag = Some(drag);
            if target_changed {
                set_instrument_drag_status_for_shell(app, module, drag);
                dirty = true;
            }
        }
    } else if app.instrument_drag.is_some() && !ptr_down {
        app.instrument_drag = None;
    }

    let scroll_total = if has_groups {
        total_lanes
    } else {
        total_instruments
    };
    if let Some(next_scroll) = scrollbar_v(ui, vscroll_rect, scroll_total, vis_rows, scroll, pal) {
        app.side_instr_scroll = next_scroll;
        dirty = true;
    }

    // ── AUDIO meter card (DSP + Peak dB readout + stereo L/R VU bars) ─────────
    let p = ui.painter().with_clip_rect(aud_rect);
    p.rect_filled(aud_rect, 0.0, pal.panel_bg);
    p.rect_stroke(
        aud_rect,
        0.0,
        Stroke::new(
            1.0_f32,
            if app.audio_ok {
                pal.panel_line
            } else {
                pal.lred
            },
        ),
        egui::StrokeKind::Inside,
    );
    let small_mono = font_mono((mono_fs - 2.0).max(8.0));
    let ax0 = aud_rect.min.x + 6.0;
    let row1_cy = aud_rect.min.y + 9.5 * sc;
    let title_col = if app.audio_ok { pal.yellow } else { pal.lred };
    let title_g = p.layout_no_wrap(
        "AUDIO".to_string(),
        font_ui_bold((fs - 1.5).max(8.5)),
        title_col,
    );
    let title_w = title_g.size().x;
    p.galley(
        Pos2::new(ax0, row1_cy - title_g.size().y * 0.5),
        title_g,
        title_col,
    );
    if app.audio_ok {
        let mut ax = ax0 + title_w + 8.0 * sc;
        let dsp_lbl_g = p.layout_no_wrap("DSP".to_string(), small_mono.clone(), pal.lblue);
        let dsp_lbl_w = dsp_lbl_g.size().x;
        p.galley(
            Pos2::new(ax, row1_cy - dsp_lbl_g.size().y * 0.5),
            dsp_lbl_g,
            pal.lblue,
        );
        ax += dsp_lbl_w + 4.0;

        let pct = (eng.dsp_load * 100.0).min(999.0).round() as u32;
        let load_col = if eng.dsp_load >= 0.85 {
            pal.lred
        } else if eng.dsp_load >= 0.60 {
            pal.yellow
        } else {
            pal.lgreen
        };
        let pct_g = p.layout_no_wrap(format!("{pct}%"), small_mono.clone(), load_col);
        let pct_w = pct_g.size().x;

        let db = eng.meter_peak_db();
        let db_col = audio_peak_color(eng, db, pal);
        let pk_txt = if db <= -99.0 {
            "Peak -inf".to_string()
        } else {
            format!("Peak {db:.1} dB")
        };
        let pk_g = p.layout_no_wrap(pk_txt, small_mono.clone(), db_col);
        let pk_w = pk_g.size().x;
        let pk_x = aud_rect.max.x - 6.0 - pk_w;

        // Reserve exact room for pct + Peak so left/right groups never overlap.
        let bar_w = (pk_x - pct_w - 8.0 - ax).clamp(0.0, 34.0 * sc);
        if bar_w >= 10.0 {
            let bar_r = Rect::from_min_size(Pos2::new(ax, row1_cy - 3.5), Vec2::new(bar_w, 7.0));
            draw_dsp_bar(&p, bar_r, eng.dsp_load.clamp(0.0, 1.0), pal);
            ax = bar_r.max.x + 4.0;
        }
        if ax + pct_w <= pk_x - 3.0 {
            p.galley(
                Pos2::new(ax, row1_cy - pct_g.size().y * 0.5),
                pct_g,
                load_col,
            );
        }
        p.galley(Pos2::new(pk_x, row1_cy - pk_g.size().y * 0.5), pk_g, db_col);

        // Stereo L/R master activity meters (power-sum of unmuted channel VU levels).
        let mut sl = 0.0_f32;
        let mut sr = 0.0_f32;
        for i in 0..eng.vu_l.len().min(eng.vu_r.len()) {
            if !eng.mute.get(i).copied().unwrap_or(false) {
                sl += eng.vu_l[i] * eng.vu_l[i];
                sr += eng.vu_r[i] * eng.vu_r[i];
            }
        }
        let l_lvl = (sl.sqrt() * 0.45).clamp(0.0, 1.0);
        let r_lvl = (sr.sqrt() * 0.45).clamp(0.0, 1.0);
        let l_pk = peak_hold_step(ui, "audio_master_l", l_lvl);
        let r_pk = peak_hold_step(ui, "audio_master_r", r_lvl);
        let meter_x = ax0 + 12.0 * sc;
        let meter_w = (aud_rect.max.x - 6.0 - meter_x).max(12.0);
        let l_y = aud_rect.min.y + 18.5 * sc;
        let r_y = aud_rect.min.y + 27.5 * sc;
        let bar_h = (5.5 * sc).max(4.0);
        p.text(
            Pos2::new(ax0, l_y + bar_h * 0.5),
            Align2::LEFT_CENTER,
            "L",
            small_mono.clone(),
            pal.lblue,
        );
        p.text(
            Pos2::new(ax0, r_y + bar_h * 0.5),
            Align2::LEFT_CENTER,
            "R",
            small_mono,
            pal.lblue,
        );
        draw_vu_bar_ex(
            &p,
            Rect::from_min_size(Pos2::new(meter_x, l_y), Vec2::new(meter_w, bar_h)),
            l_lvl,
            Some(l_pk),
            false,
            pal,
        );
        draw_vu_bar_ex(
            &p,
            Rect::from_min_size(Pos2::new(meter_x, r_y), Vec2::new(meter_w, bar_h)),
            r_lvl,
            Some(r_pk),
            false,
            pal,
        );
    } else {
        let short_lbl = take_chars(&app.audio_label, 24);
        p.text(
            Pos2::new(ax0 + title_w + 8.0, aud_rect.center().y),
            Align2::LEFT_CENTER,
            short_lbl,
            font_mono((mono_fs - 2.0).max(8.0)),
            pal.lred,
        );
    }
    let aud_resp = ui.allocate_rect(aud_rect, Sense::click());
    set_hover_hint(app, &aud_resp, &Action::OpenAudioMonitor);
    if aud_resp.hovered() {
        let hard_clips = eng.hard_clip_frames_display();
        let lim_hits = eng.limiter_hits_display();
        app.hover_hint = Some(format!(
            "Audio monitor · Limiter {} ({} hits) · Hard clips {} · Click for settings",
            if eng.limiter_enabled() { "ON" } else { "OFF" },
            lim_hits,
            hard_clips
        ));
    }
    if aud_resp.clicked() {
        act = Some(Action::OpenAudioMonitor);
    }

    // ── MIXER panel (paged + bipolar pan + playing INS + VU + M/S + master) ─
    let channels = module.channels.max(1);
    let mstr_h = (22.0 * sc).round();
    let mrow_h = (18.0 * sc).clamp(15.0, 22.0).round();
    let minner_h = (mix_rect.height() - header_h - 1.0).max(40.0);
    let vis_ch = ((minner_h - mstr_h - 4.0) / mrow_h).floor().max(1.0) as usize;
    let pages = channels.div_ceil(vis_ch).max(1);
    let page = app.ch_page.min(pages - 1);
    let first = page * vis_ch;
    let last = (first + vis_ch).min(channels);

    let minner = panel_frame(
        ui,
        mix_rect,
        &format!("MIXER CH {}-{}/{}", first + 1, last, channels),
        pal.yellow,
        pal,
        header_h,
    );
    let mode_y = mix_rect.min.y + 2.0;
    let mut mx = mix_rect.max.x - 4.0;
    for (m, lbl) in [
        (MixerMode::Width, "WID"),
        (MixerMode::Pan, "PAN"),
        (MixerMode::Volume, "VOL"),
    ] {
        let bw = 30.0 * sc;
        mx -= bw + 2.0;
        let br = Rect::from_min_size(Pos2::new(mx, mode_y), Vec2::new(bw, header_h - 4.0));
        let active = app.mixer_mode == m;
        let p = ui.painter();
        p.rect_filled(br, 0.0, if active { pal.select_bg } else { pal.btn_bg });
        p.rect_stroke(
            br,
            0.0,
            Stroke::new(1.0_f32, if active { pal.white } else { pal.btn_hi }),
            egui::StrokeKind::Inside,
        );
        p.text(
            br.center(),
            Align2::CENTER_CENTER,
            lbl,
            font_ui_bold(fs - 2.5),
            if active { pal.yellow } else { pal.lcyan },
        );
        let resp = ui.allocate_rect(br, Sense::click());
        set_hover_hint(app, &resp, &Action::MixerMode(m));
        if resp.clicked() {
            act = Some(Action::MixerMode(m));
        }
    }
    if pages > 1 && ui.rect_contains_pointer(minner) {
        let sy = ui.input(|i| i.smooth_scroll_delta.y);
        let steps = scroll_wheel_steps(ui, "side_mix_wheel", -sy);
        if steps != 0 {
            let next = (page as i32 + steps).clamp(0, pages as i32 - 1) as usize;
            if next != page {
                app.ch_page = next;
                let nf = next * vis_ch + 1;
                let nl = (nf + vis_ch - 1).min(channels);
                app.set_status(format!("Mixer channels {nf}-{nl} of {channels}"));
                dirty = true;
            }
        }
    }

    let cursor_ch_screen = matches!(
        app.screen,
        Screen::Pattern | Screen::Grid | Screen::Arranger
    );
    for slot in 0..vis_ch {
        let ch = first + slot;
        if ch >= channels {
            break;
        }
        let ry = minner.min.y + 2.0 + slot as f32 * mrow_h;
        let row_r = Rect::from_min_size(
            Pos2::new(minner.min.x + 1.0, ry),
            Vec2::new(minner.width() - 2.0, mrow_h - 1.0),
        );
        let is_cur_ch = cursor_ch_screen && ch == app.cursor_channel;
        let muted = eng.mute.get(ch).copied().unwrap_or(false);
        let solo = eng.solo.get(ch).copied().unwrap_or(false);
        let p = ui.painter().with_clip_rect(minner);
        if is_cur_ch {
            p.rect_filled(row_r, 0.0, mix(pal.panel_bg, pal.select_bg, 0.35));
            p.rect_filled(
                Rect::from_min_size(row_r.min, Vec2::new(2.0, row_r.height())),
                0.0,
                pal.yellow,
            );
        } else if slot % 2 == 0 {
            p.rect_filled(row_r, 0.0, mix(pal.panel_bg, pal.panel_bg2, 0.3));
        }
        p.text(
            Pos2::new(minner.min.x + 5.0, ry + mrow_h * 0.5),
            Align2::LEFT_CENTER,
            format!("{:02}", ch + 1),
            font_mono(mono_fs - 1.0),
            if muted {
                pal.red
            } else if solo || is_cur_ch {
                pal.yellow
            } else {
                pal.lcyan
            },
        );
        let note_active = eng.playing && eng.channel_is_active(ch);
        let n = eng.channel_note(ch);
        if note_active && n > 0 && n < NOTE_OFF {
            p.text(
                Pos2::new(minner.min.x + 22.0 * sc, ry + mrow_h * 0.5),
                Align2::LEFT_CENTER,
                note_to_string(n),
                font_mono(mono_fs - 2.0),
                pal.lgray,
            );
        }
        let ch_ins = eng.channel_instrument(ch);
        let voice_accent = if ch_ins > 0 {
            eng.module
                .instruments
                .get((ch_ins - 1) as usize)
                .and_then(|ins| {
                    if ins.samples.iter().any(|s| {
                        s.generator
                            .as_deref()
                            .is_some_and(|g| g.model == crate::synth::SoundModel::Acid)
                    }) {
                        Some(mapped(app.theme, 0xFF8833))
                    } else if ins.sid.is_some()
                        || ins.samples.iter().any(|s| {
                            s.generator
                                .as_deref()
                                .is_some_and(|g| g.model == crate::synth::SoundModel::Sid)
                        })
                    {
                        Some(pal.lcyan)
                    } else {
                        None
                    }
                })
        } else {
            None
        };
        if let Some(va) = voice_accent {
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(minner.min.x + 1.0, ry + 1.0),
                    Vec2::new(2.0, mrow_h - 2.0),
                ),
                0.0,
                va,
            );
        }
        // Subtle hit-flash when a channel triggers hard during playback or jamming.
        let ch_vu = if eng.playing { eng.channel_vu(ch) } else { 0.0 };
        if ch_vu > 0.72 && !muted && !app.reduced_motion {
            let flash_col = voice_accent.unwrap_or(pal.lgreen);
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(minner.min.x + 3.0, ry + 1.0),
                    Vec2::new(minner.width() - 6.0, mrow_h - 2.0),
                ),
                0.0,
                Color32::from_rgba_unmultiplied(flash_col.r(), flash_col.g(), flash_col.b(), 26),
            );
        }
        p.text(
            Pos2::new(minner.min.x + 44.0 * sc, ry + mrow_h * 0.5),
            Align2::LEFT_CENTER,
            format!("I{ch_ins:02X}"),
            font_mono(mono_fs - 2.0),
            if ch_ins > 0 {
                voice_accent.unwrap_or(pal.lgray)
            } else {
                pal.dgray
            },
        );

        let (frac, val_txt, val_col, bar_col) = match app.mixer_mode {
            MixerMode::Volume => {
                let v = eng.channel_volume_at(ch);
                let vc = if v == 0 {
                    pal.dgray
                } else if muted {
                    pal.red
                } else if v > 100 {
                    pal.yellow
                } else if v < 100 {
                    pal.lblue
                } else {
                    pal.lgray
                };
                let bc = if v > 100 {
                    pal.yellow
                } else if v == 0 {
                    pal.dgray
                } else {
                    pal.lcyan
                };
                (
                    v as f32 / MAX_CHANNEL_VOLUME as f32,
                    format!("{v:3}"),
                    vc,
                    bc,
                )
            }
            MixerMode::Pan => {
                let v = eng.channel_pan_at(ch);
                let vc = if muted {
                    pal.red
                } else if v == DEFAULT_CHANNEL_PAN {
                    pal.lgray
                } else if v < DEFAULT_CHANNEL_PAN {
                    pal.lblue
                } else {
                    pal.yellow
                };
                (v as f32 / 255.0, format!("{v:3}"), vc, pal.lcyan)
            }
            MixerMode::Width => {
                let v = eng.channel_width_at(ch);
                let vc = if muted {
                    pal.red
                } else if v > DEFAULT_CHANNEL_WIDTH {
                    pal.yellow
                } else if v < DEFAULT_CHANNEL_WIDTH {
                    pal.lblue
                } else {
                    pal.lgray
                };
                let bc = if v > DEFAULT_CHANNEL_WIDTH {
                    pal.yellow
                } else if v == 0 {
                    pal.dgray
                } else {
                    pal.lcyan
                };
                (
                    v as f32 / MAX_CHANNEL_WIDTH as f32,
                    format!("{v:3}"),
                    vc,
                    bc,
                )
            }
        };
        let val_r = Rect::from_min_size(
            Pos2::new(minner.min.x + 68.0 * sc, ry),
            Vec2::new(24.0 * sc, mrow_h),
        );
        p.text(
            val_r.center(),
            Align2::CENTER_CENTER,
            val_txt,
            font_mono(mono_fs - 1.5),
            val_col,
        );
        let vr = ui.allocate_rect(val_r, Sense::click());
        set_hover_hint(app, &vr, &Action::MixerVolumeReset(ch));
        if vr.clicked() {
            act = Some(Action::MixerVolumeReset(ch));
        }

        let ms_w = 19.0 * sc;
        let s_btn = Rect::from_min_size(
            Pos2::new(minner.max.x - ms_w - 4.0, ry + 2.0),
            Vec2::new(ms_w, mrow_h - 4.0),
        );
        let m_btn = Rect::from_min_size(
            Pos2::new(s_btn.min.x - ms_w - 2.0, ry + 2.0),
            Vec2::new(ms_w, mrow_h - 4.0),
        );
        let vu_w = (26.0 * sc).round();
        let vu_r = Rect::from_min_size(
            Pos2::new(m_btn.min.x - vu_w - 4.0, ry + 5.0),
            Vec2::new(vu_w, (mrow_h - 10.0).max(5.0)),
        );
        let bar_r = Rect::from_min_max(
            Pos2::new(val_r.max.x + 3.0, ry + 4.0),
            Pos2::new(
                (vu_r.min.x - 4.0).max(val_r.max.x + 20.0),
                ry + mrow_h - 4.0,
            ),
        );
        let bar_resp = if app.mixer_mode == MixerMode::Pan {
            let resp = ui.allocate_rect(bar_r, Sense::click_and_drag());
            let bp = ui.painter().with_clip_rect(minner);
            bp.rect_filled(bar_r, 0.0, pal.scope_bg);
            let bi = bar_r.shrink(1.0);
            let mid_x = bi.center().x;
            let x_val = bi.min.x + bi.width() * frac.clamp(0.0, 1.0);
            if x_val > mid_x + 0.5 {
                bp.rect_filled(
                    Rect::from_min_max(Pos2::new(mid_x, bi.min.y), Pos2::new(x_val, bi.max.y)),
                    0.0,
                    bar_col,
                );
            } else if x_val < mid_x - 0.5 {
                bp.rect_filled(
                    Rect::from_min_max(Pos2::new(x_val, bi.min.y), Pos2::new(mid_x, bi.max.y)),
                    0.0,
                    bar_col,
                );
            }
            bp.rect_stroke(
                bar_r,
                0.0,
                Stroke::new(1.0_f32, pal.panel_line_dim),
                egui::StrokeKind::Inside,
            );
            bp.line_segment(
                [
                    Pos2::new(mid_x, bar_r.min.y - 1.0),
                    Pos2::new(mid_x, bar_r.max.y + 1.0),
                ],
                Stroke::new(1.0_f32, pal.lblue),
            );
            resp
        } else {
            let resp = mixer_bar(ui, bar_r, frac, bar_col, pal);
            let mid_x = bar_r.center().x;
            ui.painter().line_segment(
                [
                    Pos2::new(mid_x, bar_r.min.y - 1.0),
                    Pos2::new(mid_x, bar_r.max.y + 1.0),
                ],
                Stroke::new(1.0_f32, pal.lblue),
            );
            resp
        };
        if bar_resp.clicked() || bar_resp.dragged() {
            if let Some(pos) = bar_resp.interact_pointer_pos() {
                let f = ((pos.x - bar_r.min.x) / bar_r.width().max(1.0)).clamp(0.0, 1.0);
                match app.mixer_mode {
                    MixerMode::Volume => app
                        .set_channel_mix_volume(ch, (f * MAX_CHANNEL_VOLUME as f32).round() as u8),
                    MixerMode::Pan => app.set_channel_mix_pan(ch, (f * 255.0).round() as u8),
                    MixerMode::Width => {
                        app.set_channel_mix_width(ch, (f * MAX_CHANNEL_WIDTH as f32).round() as u8)
                    }
                }
                dirty = true;
            }
        }
        let level = if eng.playing && !eng.is_muted_by_user(ch) {
            eng.channel_vu(ch)
        } else {
            0.0
        };
        let peak = peak_hold_step(ui, ("mixer_ch_vu", ch), level);
        if peak > level + 0.005 {
            ui.ctx().request_repaint();
        }
        draw_vu_bar_ex(
            &ui.painter().with_clip_rect(minner),
            vu_r,
            level,
            Some(peak),
            vu_r.width() >= 40.0,
            pal,
        );
        if level >= 0.96 {
            ui.painter().with_clip_rect(minner).rect_filled(
                Rect::from_min_size(
                    Pos2::new(vu_r.max.x - 3.0, vu_r.min.y),
                    Vec2::new(3.0, vu_r.height()),
                ),
                0.0,
                pal.lred,
            );
        }

        let p = ui.painter().with_clip_rect(minner);
        p.rect_filled(m_btn, 0.0, if muted { pal.red } else { pal.btn_bg });
        p.rect_stroke(
            m_btn,
            0.0,
            Stroke::new(1.0_f32, if muted { pal.white } else { pal.btn_hi }),
            egui::StrokeKind::Inside,
        );
        p.text(
            m_btn.center(),
            Align2::CENTER_CENTER,
            "M",
            font_ui_bold(fs - 1.5),
            if muted { pal.white } else { pal.lgray },
        );
        let mr = ui.allocate_rect(m_btn, Sense::click());
        set_hover_hint(app, &mr, &Action::MixerMute(ch));
        if mr.clicked() {
            act = Some(Action::MixerMute(ch));
        }

        let p = ui.painter().with_clip_rect(minner);
        p.rect_filled(s_btn, 0.0, if solo { pal.yellow } else { pal.btn_bg });
        p.rect_stroke(
            s_btn,
            0.0,
            Stroke::new(1.0_f32, if solo { pal.white } else { pal.btn_hi }),
            egui::StrokeKind::Inside,
        );
        p.text(
            s_btn.center(),
            Align2::CENTER_CENTER,
            "S",
            font_ui_bold(fs - 1.5),
            if solo { pal.black } else { pal.lgray },
        );
        let sr = ui.allocate_rect(s_btn, Sense::click());
        set_hover_hint(app, &sr, &Action::MixerSolo(ch));
        if sr.clicked() {
            act = Some(Action::MixerSolo(ch));
        }
    }

    // Master row
    let my = minner.max.y - mstr_h;
    let p = ui.painter().with_clip_rect(minner);
    p.line_segment(
        [Pos2::new(minner.min.x, my), Pos2::new(minner.max.x, my)],
        Stroke::new(1.0_f32, pal.panel_line_dim),
    );
    p.text(
        Pos2::new(minner.min.x + 5.0, my + mstr_h * 0.5),
        Align2::LEFT_CENTER,
        "MSTR",
        font_ui_bold(fs - 1.0),
        pal.yellow,
    );
    let m_dec = Rect::from_min_size(
        Pos2::new(minner.min.x + 42.0 * sc, my + 3.0),
        Vec2::new(18.0 * sc, mstr_h - 6.0),
    );
    let m_val = Rect::from_min_size(
        Pos2::new(m_dec.max.x + 2.0, my + 3.0),
        Vec2::new(40.0 * sc, mstr_h - 6.0),
    );
    let m_inc = Rect::from_min_size(
        Pos2::new(m_val.max.x + 2.0, my + 3.0),
        Vec2::new(18.0 * sc, mstr_h - 6.0),
    );
    let m_col = if eng.master_volume == 0 {
        pal.dgray
    } else if eng.master_volume > 100 {
        pal.yellow
    } else if eng.master_volume < 100 {
        pal.lblue
    } else {
        pal.lgray
    };
    p.rect_filled(m_dec, 0.0, pal.btn_bg);
    p.rect_stroke(
        m_dec,
        0.0,
        Stroke::new(1.0_f32, pal.btn_hi),
        egui::StrokeKind::Inside,
    );
    p.text(
        m_dec.center(),
        Align2::CENTER_CENTER,
        "-",
        font_ui_bold(fs),
        pal.white,
    );
    mono_box(
        &p,
        m_val,
        &format!("{:3}%", eng.master_volume),
        m_col,
        pal,
        mono_fs - 1.0,
    );
    p.rect_filled(m_inc, 0.0, pal.btn_bg);
    p.rect_stroke(
        m_inc,
        0.0,
        Stroke::new(1.0_f32, pal.btn_hi),
        egui::StrokeKind::Inside,
    );
    p.text(
        m_inc.center(),
        Align2::CENTER_CENTER,
        "+",
        font_ui_bold(fs),
        pal.white,
    );
    let dr = ui.allocate_rect(m_dec, Sense::click());
    set_hover_hint(app, &dr, &Action::MixerMasterStep(-5));
    if dr.clicked() {
        act = Some(Action::MixerMasterStep(-5));
    }
    let vr = ui.allocate_rect(m_val, Sense::click());
    set_hover_hint(app, &vr, &Action::MixerMasterReset);
    if vr.clicked() {
        act = Some(Action::MixerMasterReset);
    }
    let ir = ui.allocate_rect(m_inc, Sense::click());
    set_hover_hint(app, &ir, &Action::MixerMasterStep(5));
    if ir.clicked() {
        act = Some(Action::MixerMasterStep(5));
    }

    let fx_r = Rect::from_min_size(
        Pos2::new(minner.max.x - 32.0 * sc, my + 3.0),
        Vec2::new(28.0 * sc, mstr_h - 6.0),
    );
    let m_vu_w = (46.0 * sc).clamp(36.0, 68.0).round();
    let m_vu_r = Rect::from_min_size(
        Pos2::new(fx_r.min.x - m_vu_w - 4.0, my + 5.0),
        Vec2::new(m_vu_w, (mstr_h - 10.0).max(6.0)),
    );
    let show_m_vu = m_vu_r.min.x >= m_inc.max.x + 28.0;
    let m_bar_right = if show_m_vu {
        m_vu_r.min.x - 4.0
    } else {
        fx_r.min.x - 5.0
    };
    let m_bar_r = Rect::from_min_max(
        Pos2::new(m_inc.max.x + 5.0, my + 5.0),
        Pos2::new(m_bar_right.max(m_inc.max.x + 12.0), my + mstr_h - 5.0),
    );
    if m_bar_r.width() >= 18.0 {
        let m_frac = (eng.master_volume as f32 / MAX_MASTER_VOLUME as f32).clamp(0.0, 1.0);
        let m_bar_col = if eng.master_volume > 100 {
            pal.yellow
        } else if eng.master_volume == 0 {
            pal.dgray
        } else {
            pal.lcyan
        };
        let mb_resp = mixer_bar(ui, m_bar_r, m_frac, m_bar_col, pal);
        let unity_x = m_bar_r.min.x + m_bar_r.width() * (100.0 / MAX_MASTER_VOLUME as f32);
        ui.painter().line_segment(
            [
                Pos2::new(unity_x, m_bar_r.min.y - 1.0),
                Pos2::new(unity_x, m_bar_r.max.y + 1.0),
            ],
            Stroke::new(1.0_f32, pal.lblue),
        );
        if mb_resp.clicked() || mb_resp.dragged() {
            if let Some(pos) = mb_resp.interact_pointer_pos() {
                let f = ((pos.x - m_bar_r.min.x) / m_bar_r.width().max(1.0)).clamp(0.0, 1.0);
                app.set_master_volume((f * MAX_MASTER_VOLUME as f32).round() as u8);
                dirty = true;
            }
        }
    }
    if show_m_vu {
        let m_level = eng.meter_peak().clamp(0.0, 1.0);
        let m_peak = peak_hold_step(ui, "mixer_master_vu", m_level);
        if m_peak > m_level + 0.005 {
            ui.ctx().request_repaint();
        }
        draw_vu_bar_ex(
            &ui.painter().with_clip_rect(minner),
            m_vu_r,
            m_level,
            Some(m_peak),
            true,
            pal,
        );
    }
    let mfx_on = module.master_fx.enabled;
    let p = ui.painter().with_clip_rect(minner);
    p.rect_filled(
        fx_r,
        0.0,
        if mfx_on {
            mapped(app.theme, 0x381600)
        } else {
            pal.btn_bg
        },
    );
    if mfx_on {
        draw_bevel(&p, fx_r, pal.btn_lo, mapped(app.theme, 0xFF8833));
    } else {
        draw_bevel(&p, fx_r, pal.btn_hi, pal.btn_lo);
    }
    p.text(
        fx_r.center(),
        Align2::CENTER_CENTER,
        "FX",
        font_ui_bold(fs - 1.5),
        if mfx_on {
            mapped(app.theme, 0xFF8833)
        } else {
            pal.lgray
        },
    );
    let fx_resp = ui.allocate_rect(fx_r, Sense::click());
    set_hover_hint(app, &fx_resp, &Action::OpenMasterFx);
    if fx_resp.clicked() {
        act = Some(Action::OpenMasterFx);
    }

    // ── INSPECTOR panel (adaptive per screen) ───────────────────────────
    draw_sidebar_inspector(
        ui, insp_rect, app, eng, pal, header_h, fs, mono_fs, &mut act,
    );

    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}

#[allow(clippy::too_many_arguments)]
fn draw_sidebar_inspector(
    ui: &mut Ui,
    insp_rect: Rect,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    header_h: f32,
    fs: f32,
    mono_fs: f32,
    act: &mut Option<Action>,
) {
    let module = &eng.module;
    let iinner = panel_frame(ui, insp_rect, "INSPECTOR", pal.yellow, pal, header_h);
    let ix = iinner.min.x + 6.0;
    let mut iy = iinner.min.y + 4.0;
    let ilh = (mono_fs + 1.0).max(11.0);
    let ub_h = (20.0 * (header_h / 17.0)).round().max(16.0);
    let content_bottom = iinner.max.y - ub_h - 6.0;
    let text_clip = Rect::from_min_max(
        Pos2::new(iinner.min.x + 2.0, iinner.min.y),
        Pos2::new(iinner.max.x - 2.0, content_bottom.max(iinner.min.y + 4.0)),
    );
    let p = ui.painter().with_clip_rect(text_clip);

    let state_line = if eng.row_preview_active() {
        "PREVIEW"
    } else if eng.transport_playing() {
        if eng.paused {
            match eng.mode {
                PlayMode::Song => "PAUSED SONG",
                PlayMode::Pattern => "PAUSED PTN",
                PlayMode::Jam => "PAUSED JAM",
            }
        } else {
            match eng.mode {
                PlayMode::Song => "PLAY SONG",
                PlayMode::Pattern => "PLAY PTN",
                PlayMode::Jam => "PLAY JAM",
            }
        }
    } else {
        "STOPPED"
    };
    let engine_line = format!(
        "{}  {}",
        if module.linear() { "LINEAR" } else { "AMIGA" },
        state_line
    );
    p.text(
        Pos2::new(ix, iy),
        Align2::LEFT_TOP,
        engine_line,
        font_mono(mono_fs - 1.0),
        pal.lgray,
    );
    iy += ilh;

    let mut info: Vec<String> = Vec::new();
    let tips: &[&str] = match app.screen {
        Screen::Pattern => {
            let pat_idx = app.current_pattern_index(module);
            let pat = module.pattern_at(pat_idx);
            let rows = pat.map(|pt| pt.rows).unwrap_or(64);
            let row = app.pattern.cursor_row.min(rows.saturating_sub(1));
            let ch = app.cursor_channel.min(module.channels.saturating_sub(1));
            let cell = pat
                .map(|pt| pt.get(row, ch, module.channels))
                .unwrap_or_default();
            let mut ctext = String::new();
            ctext.extend(note_label(cell.note));
            ctext.extend(cell.instrument_label());
            ctext.extend(cell.volume_label());
            ctext.extend(cell.effect_label());
            let sel_order = app
                .selected_order
                .min(module.orders.len().saturating_sub(1));
            info.push(format!(
                "ORD {sel_order:02X}  PAT {pat_idx:02X}  ROW {row:02X}  CH {:02X}",
                ch + 1
            ));
            info.push(format!(
                "CELL {ctext}  OCT {}  {}",
                app.octave,
                if app.pattern.edit_mode {
                    "EDIT"
                } else {
                    "JAZZ"
                }
            ));
            let sel_txt = match app.pattern.sel {
                Some(sel) => {
                    let (r0, r1, c0, c1) = sel.bounds();
                    format!("{}x{}", r1 - r0 + 1, c1 - c0 + 1)
                }
                None => "--".into(),
            };
            let clip_txt = match &app.pattern.clip {
                Some(clip) if clip.scope != CopyScope::All => {
                    format!("{}x{} {}", clip.rows, clip.cols, clip.scope.label())
                }
                Some(clip) => format!("{}x{}", clip.rows, clip.cols),
                None => "--".into(),
            };
            info.push(format!(
                "SEL {sel_txt}  CLIP {clip_txt}  UNDO {}",
                app.undo.len()
            ));
            info.push(format!(
                "FOLLOW {}  PAT {rows}  CP {}",
                if app.pattern.follow_playback {
                    "ON"
                } else {
                    "OFF"
                },
                app.pattern.copy_scope.label()
            ));
            &[
                "Shift+Arrows select block",
                "Ctrl+C/X/V block  +Shift track",
                "Ctrl+Shift+F scope Ctrl+E interp",
                "Ctrl+P Tools  Enter FX Assist",
                "Ctrl+H chord  Ctrl+W wrap",
            ]
        }
        Screen::Instrument => {
            let ins_num = app.current_instrument_number();
            let ins = module.instruments.get((ins_num.saturating_sub(1)) as usize);
            let n = ins.map(|i| i.samples.len()).unwrap_or(0);
            info.push(format!(
                "INS {ins_num:02X}  SAMPLES {n}/16  ENV {}",
                match app.instrument.env_edit {
                    EnvKind::Vol => "VOL",
                    EnvKind::Pan => "PAN",
                }
            ));
            if let Some(i) = ins {
                let env = app.active_env(i);
                info.push(format!(
                    "ENV PTS {}/12  FLAGS {:X}",
                    env.points.len(),
                    env.flags
                ));
                if let Some(s) = i.samples.get(app.selected_sample) {
                    info.push(format!(
                        "SMP {:02X}  {} fr  {} bit  VOL {}",
                        app.selected_sample,
                        s.frames(),
                        s.bits,
                        s.volume
                    ));
                    info.push(format!(
                        "LOOP {:?}  START {}  LEN {}",
                        s.loop_type, s.loop_start, s.loop_length
                    ));
                } else {
                    info.push("No sample selected".into());
                }
            }
            &[
                "Piano keys Z-M / Q-U preview",
                "Click graph: add/drag points",
                "Drag sample map cells",
                "Shift+V/P/E/S/L envelope keys",
                "Ctrl+I or drop audio files",
            ]
        }
        Screen::Sample => {
            let ins_num = app.current_instrument_number();
            let ins = module.instruments.get((ins_num.saturating_sub(1)) as usize);
            let n = ins.map(|i| i.samples.len()).unwrap_or(0);
            info.push(format!(
                "INS {ins_num:02X}  SMP {}/{n}",
                if n == 0 { 0 } else { app.selected_sample + 1 }
            ));
            if let Some(s) = ins.and_then(|i| i.samples.get(app.selected_sample)) {
                let end = s.loop_start.saturating_add(s.loop_length);
                info.push(format!(
                    "LEN {} fr  {} bit{}",
                    s.frames(),
                    s.bits,
                    if s.is_stereo() { "  STEREO" } else { "" }
                ));
                info.push(format!("LOOP {:?}  {}..{end}", s.loop_type, s.loop_start));
                match app.sample.wave_sel {
                    Some((a, b)) if b > a => info.push(format!("SEL {a}..{b} ({} fr)", b - a)),
                    _ => info.push("SEL none (drag waveform)".into()),
                }
            } else {
                info.push("No sample selected".into());
            }
            &[
                "Piano keys preview sample",
                "Drag waveform to select",
                "Drag top lane to set loop",
                "LoopSel uses selection",
                "Delete clears selection",
            ]
        }
        Screen::Orders => {
            info.push(format!(
                "SPEED {}  BPM {}  GVOL {}",
                module.speed, module.bpm, eng.global_volume
            ));
            info.push(format!(
                "CH {}  PAT {}  ORD {}",
                module.channels,
                module.patterns.len(),
                module.orders.len()
            ));
            let cur_order = app
                .selected_order
                .min(module.orders.len().saturating_sub(1));
            let cur_pat = module.orders.get(cur_order).copied().unwrap_or(0) as usize;
            info.push(format!("SELECTED ORD {cur_order:02X} -> P{cur_pat:02X}"));
            info.push(format!(
                "RESTART ORD {:02X}  {}",
                module.restart_pos,
                if module.linear() { "XM" } else { "PT" }
            ));
            &[
                "Dbl-click pattern opens F2",
                "ARRANGER edits slots/lanes",
                "Ctrl+S saves .ltstudio",
                "F5/F6/F7 playback",
            ]
        }
        Screen::Arranger => {
            let total = module.orders.len().max(1);
            let slot = app.selected_order.min(total - 1);
            let ch = app.cursor_channel.min(module.channels.saturating_sub(1));
            let primary = module.pattern_for_order(slot);
            let lane_txt = match module.lane_ref(slot, ch) {
                LaneRef::Primary => format!("Primary P{primary:02X}"),
                LaneRef::Off => "OFF".to_string(),
                LaneRef::Pattern(pt) => format!("Pattern P{pt:02X}"),
            };
            info.push(format!(
                "SLOT {slot:02X}/{total:02X}  PRIMARY P{primary:02X}"
            ));
            info.push(format!("LANE CH{:02X} -> {lane_txt}", ch + 1));
            let clip_txt = match &app.arranger.clip {
                Some(clip) => {
                    let ovr = clip
                        .lanes
                        .iter()
                        .filter(|l| !matches!(l, LaneRef::Primary))
                        .count();
                    format!("P{:02X}({ovr}o)", clip.primary)
                }
                None => "--".to_string(),
            };
            info.push(format!(
                "OVR {}  CH {}  CLIP {clip_txt}",
                module.arranger_override_count(),
                module.channels
            ));
            info.push(format!(
                "STORE: {}",
                if module
                    .path
                    .as_deref()
                    .is_some_and(crate::project::is_project_path)
                {
                    "LOOMTRAK STUDIO PROJECT"
                } else {
                    "XM/MOD (flatten save)"
                }
            ));
            &[
                "Dbl-click/RClick SLOT menu",
                "Ctrl+C/X/V slot  +Shift ins",
                "Ins dup  Ctrl+Del -slot",
                "Ctrl+Up/Dn move  U to pat",
                "Ctrl+Shift+S save project",
            ]
        }
        Screen::Jam => {
            let total = module.orders.len().max(1);
            let pages = app.jam_page_count(total);
            let page = app.jam.page.min(pages - 1);
            let scale_name = module.scale_name();
            let root_name = JAM_ROOT_NAMES[module.scale_root_pc() as usize];
            info.push(format!(
                "SCALE {root_name} {scale_name}  LOCK {}",
                if module.scale_lock { "ON" } else { "OFF" }
            ));
            info.push(format!(
                "PAGE {}/{pages}  CLIPS {total}  NEXT {}",
                page + 1,
                match eng.queued_jam_order {
                    Some(o) if eng.playing && eng.mode == PlayMode::Jam => format!("{o:02X}"),
                    _ => "--".to_string(),
                }
            ));
            info.push(format!(
                "SELECTED CLIP {:02X}  {:>4}",
                app.selected_order.min(total.saturating_sub(1)),
                if eng.playing && eng.mode == PlayMode::Jam {
                    format!("POS {:02X}", eng.song_pos)
                } else {
                    "IDLE".into()
                }
            ));
            info.push(format!(
                "PREVIEW {}",
                match app.jam.last_note {
                    Some(n) if n > 0 && n < NOTE_OFF => note_to_string(n),
                    _ => "---".to_string(),
                }
            ));
            &[
                "Click=queue Shift+click=launch",
                "Enter launches selected clip",
                "Piano keys preview in scale",
                "Left/Right change clip page",
            ]
        }
        Screen::Grid => {
            if app.grid_setup_visible(module) {
                info.push(format!(
                    "GRID setup  {} instrument{}",
                    module.grids.len(),
                    if module.grids.len() == 1 { "" } else { "s" }
                ));
            } else {
                let grid_idx = app.grid.index.min(module.grids.len().saturating_sub(1));
                let grid = &module.grids[grid_idx];
                let pat_idx = app.current_pattern_index(module);
                let rows = module
                    .pattern_at(pat_idx)
                    .map(|pt| pt.rows)
                    .unwrap_or(DEFAULT_ROWS);
                let pages = crate::grid::page_count(rows);
                let page = app.grid.page.min(pages.saturating_sub(1));
                let row =
                    (page * crate::grid::GRID_STEPS + app.grid.row).min(rows.saturating_sub(1));
                info.push(format!(
                    "GRID {}/{} {}  COLS {:02}",
                    grid_idx + 1,
                    module.grids.len(),
                    take_chars(&grid.name, 12),
                    grid.columns.len()
                ));
                info.push(format!(
                    "CH{:02}-CH{:02}  ROW {row:02X}",
                    grid.base_channel + 1,
                    grid.end_channel()
                ));
            }
            &[
                "F5=grid page F6=full pattern",
                "NOTE=note+scale FX=effects",
                "Right-click=palette popup",
                "Click/drag cells to paint",
                "F1 opens contextual help",
            ]
        }
        Screen::Help => {
            info.push(format!("LoomTrak Studio {}", env!("CARGO_PKG_VERSION")));
            info.push("Modern music tracker studio".into());
            info.push(format!("UI logical canvas {SCREEN_W}x{SCREEN_H}"));
            info.push("Default window 1920x1080".into());
            &[
                "F2-F3 editor screens",
                "F9 open  F10 save",
                "F11 WAV  Ctrl+S .ltstudio",
                "Window is resizable (16:9)",
            ]
        }
        Screen::Tutorial => {
            let total = tutorial::step_count();
            let step = app.help.tutorial_step.min(total.saturating_sub(1));
            let item = &tutorial::STEPS[step];
            info.push(format!("LESSON {:02}/{total:02}", step + 1));
            info.push(format!("TOPIC {}", take_chars(item.title, 28)));
            if let Some(target) = item.target {
                info.push(format!("OPEN {}", target.title()));
            }
            info.push("Ctrl+T reopens at this step".into());
            &[
                "Left/Right change lesson",
                "Enter next  Esc exit",
                "Open button jumps to editor",
                "Ctrl+T returns to tour",
                "F1 opens contextual help",
            ]
        }
        Screen::Visualizer => {
            info.push(format!("STEREO COR {:+.2}", app.vis.correlation));
            info.push(format!("SPECTRUM {} BANDS", visualizer::SPECTRUM_BARS));
            &[
                "Click a scope to mute it",
                "Ctrl+K opens this screen",
                "Deck SCOPE click: spectrum",
                "F1 opens contextual help",
            ]
        }
        Screen::Export => {
            info.push(format!("PRESET {}", app.export_studio.preset.label()));
            info.push(format!("RATE {} Hz", app.export_studio.sample_rate));
            &[
                "Pick preset or engine target",
                "WAV/XM/MOD/MIDI/.ltstudio",
                "Seamless loop & stems",
                "Sound Lab variation packs",
            ]
        }
    };
    let screen_name = match app.screen {
        Screen::Pattern => "PATTERN",
        Screen::Instrument => "INSTRUMENT",
        Screen::Sample => "SAMPLE",
        Screen::Orders => "SONG",
        Screen::Arranger => "ARRANGER",
        Screen::Grid => "GRID",
        Screen::Jam => "LIVE JAM",
        Screen::Export => "EXPORT",
        Screen::Help => "HELP",
        Screen::Tutorial => "TUTORIAL",
        Screen::Visualizer => "VISUALIZER",
    };
    info.insert(0, format!("SCREEN {screen_name}"));
    for line in info.iter().take(5) {
        if iy + mono_fs > content_bottom {
            break;
        }
        p.text(
            Pos2::new(ix, iy),
            Align2::LEFT_TOP,
            line,
            font_mono(mono_fs - 1.0),
            pal.lcyan,
        );
        iy += ilh;
    }
    if iy + 4.0 < content_bottom {
        p.line_segment(
            [
                Pos2::new(ix, iy + 2.0),
                Pos2::new(iinner.max.x - 6.0, iy + 2.0),
            ],
            Stroke::new(1.0_f32, pal.panel_line_dim),
        );
        iy += 5.0;
        let tip_col = mapped(app.theme, 0x446688);
        for tip in tips.iter().take(5) {
            if iy + fs > content_bottom {
                break;
            }
            p.text(
                Pos2::new(ix, iy),
                Align2::LEFT_TOP,
                *tip,
                font_ui(fs - 1.0),
                tip_col,
            );
            iy += fs + 1.5;
        }
    }

    let ub_w = (iinner.width() - 14.0) * 0.5;
    let u_rect = Rect::from_min_size(
        Pos2::new(ix, iinner.max.y - ub_h - 3.0),
        Vec2::new(ub_w, ub_h),
    );
    let r_rect = Rect::from_min_size(
        Pos2::new(u_rect.max.x + 4.0, u_rect.min.y),
        Vec2::new(ub_w, ub_h),
    );
    let can_undo = app.can_undo();
    let can_redo = app.can_redo();
    let p = ui.painter();
    p.rect_filled(u_rect, 0.0, pal.btn_bg);
    p.rect_stroke(
        u_rect,
        0.0,
        Stroke::new(
            1.0_f32,
            if can_undo {
                pal.btn_hi
            } else {
                pal.panel_line_dim
            },
        ),
        egui::StrokeKind::Inside,
    );
    p.text(
        u_rect.center(),
        Align2::CENTER_CENTER,
        format!("UNDO {}  Ctrl+Z", app.undo.len()),
        font_ui_bold(fs - 1.5),
        if can_undo { pal.lgray } else { pal.dgray },
    );
    p.rect_filled(r_rect, 0.0, pal.btn_bg);
    p.rect_stroke(
        r_rect,
        0.0,
        Stroke::new(
            1.0_f32,
            if can_redo {
                pal.btn_hi
            } else {
                pal.panel_line_dim
            },
        ),
        egui::StrokeKind::Inside,
    );
    p.text(
        r_rect.center(),
        Align2::CENTER_CENTER,
        format!("REDO {}  Ctrl+Y", app.redo.len()),
        font_ui_bold(fs - 1.5),
        if can_redo { pal.lgray } else { pal.dgray },
    );
    let u_resp = ui.allocate_rect(u_rect, Sense::click());
    set_hover_hint(app, &u_resp, &Action::Undo);
    if u_resp.clicked() && can_undo {
        *act = Some(Action::Undo);
    }
    let r_resp = ui.allocate_rect(r_rect, Sense::click());
    set_hover_hint(app, &r_resp, &Action::Redo);
    if r_resp.clicked() && can_redo {
        *act = Some(Action::Redo);
    }
}

fn draw_status_bar(p: &egui::Painter, rect: Rect, app: &App, eng: &Engine, pal: &Palette, sc: f32) {
    p.line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0_f32, pal.panel_line),
    );
    let fs = (10.5 * sc).clamp(9.0, 13.0);

    let default_hint = match app.screen {
        Screen::Pattern => "Space Play  Ctrl+Space Edit  Ctrl+1-9 Step  Ctrl+R Rec",
        Screen::Instrument => "Click layer=preview  2x click=edit  New=choose type  F4=GRID",
        Screen::Sample => {
            "Space/PLAY previews. Drag wave=select; top lane=loop. F3/Back returns to layers."
        }
        Screen::Orders => "Up/Dn order  L/R pattern  Ins/Del add/rm  dbl-click play",
        Screen::Arranger => "Enter pick  Del prim  O off  Ins +slot  U new pat  Ctrl+Del -slot",
        Screen::Jam => "Space play/stop  Enter launch  Click=queue  Shift+click=now",
        Screen::Export => "Pick preset/engine, review output files & QA, click EXPORT NOW",
        Screen::Grid => "Space play  Enter paint  F6 pat  I pick  Ins +col  Del -last  Pg page",
        Screen::Help => "F2/F3 editors  F12 Orders  F9 Open  F10 Save  F11 Export",
        Screen::Tutorial => "Left/Right lessons  Enter next  Esc exit  Ctrl+T tour",
        Screen::Visualizer => "Click scope=mute  Deck SCOPE=spectrum  Ctrl+K VIS",
    };
    let (msg, msg_col) = if let Some(m) = app.status_message() {
        (take_chars(m, 96), pal.yellow)
    } else if let Some(h) = app.hover_hint.as_deref() {
        (take_chars(h, 96), pal.lcyan)
    } else {
        (default_hint.to_string(), pal.lgray)
    };

    let right = match app.screen {
        Screen::Pattern => {
            let scope = match app.pattern.copy_scope {
                CopyScope::All => String::new(),
                s => format!(" CP:{}", s.label()),
            };
            format!(
                "OCT{} CH{:02} INS{:02X} STEP{}{}{}",
                app.octave,
                app.cursor_channel + 1,
                app.selected_instrument,
                app.pattern.edit_step,
                if app.live_record { " REC" } else { "" },
                scope
            )
        }
        Screen::Instrument | Screen::Sample => {
            let n = eng
                .module
                .instruments
                .get((app.selected_instrument.saturating_sub(1)) as usize)
                .map(|i| i.samples.len())
                .unwrap_or(0);
            format!(
                "INS{:02X} SMP{}/{n}",
                app.selected_instrument,
                if n == 0 { 0 } else { app.selected_sample + 1 }
            )
        }
        Screen::Orders => format!(
            "ORD {:02X}/{:02X}",
            app.selected_order,
            eng.module.orders.len()
        ),
        Screen::Arranger => format!(
            "SLOT {:02X}/{:02X} CH{:02X}",
            app.selected_order
                .min(eng.module.orders.len().saturating_sub(1)),
            eng.module.orders.len(),
            app.cursor_channel + 1
        ),
        Screen::Jam => {
            let total = eng.module.orders.len().max(1);
            let pages = app.jam_page_count(total);
            format!(
                "JAM {:02X}/{total:02X} PG {}/{pages}",
                app.selected_order.min(total - 1),
                app.jam.page.min(pages - 1) + 1
            )
        }
        Screen::Grid => {
            if app.grid_setup_visible(&eng.module) {
                "GRD setup".to_string()
            } else {
                let gidx = app.grid.index.min(eng.module.grids.len().saturating_sub(1));
                let grid = &eng.module.grids[gidx];
                let pat_idx = app.current_pattern_index(&eng.module);
                let rows = eng
                    .module
                    .pattern_at(pat_idx)
                    .map(|pt| pt.rows)
                    .unwrap_or(DEFAULT_ROWS);
                let pages = crate::grid::page_count(rows);
                let page = app.grid.page.min(pages.saturating_sub(1));
                let row =
                    (page * crate::grid::GRID_STEPS + app.grid.row).min(rows.saturating_sub(1));
                format!(
                    "GRD {}/{} C{:02} R{row:02X}",
                    gidx + 1,
                    eng.module.grids.len(),
                    app.grid.col.min(grid.columns.len().saturating_sub(1)) + 1
                )
            }
        }
        Screen::Help => "Ctrl+T guided tour".to_string(),
        Screen::Export => format!(
            "EXP {} {}Hz",
            app.export_studio.preset.label(),
            app.export_studio.sample_rate
        ),
        Screen::Visualizer => format!("VIS COR {:+.2}", app.vis.correlation),
        Screen::Tutorial => {
            let total = tutorial::step_count();
            format!(
                "TOUR {:02}/{total:02}",
                app.help.tutorial_step.min(total.saturating_sub(1)) + 1
            )
        }
    };
    let right = take_chars(&right, 48);
    let right_g = p.layout_no_wrap(right, font_mono(fs - 0.5), pal.lcyan);
    let right_w = right_g.size().x;
    let right_x = (rect.max.x - 8.0 - right_w).max(rect.min.x + 8.0);
    p.galley(
        Pos2::new(right_x, rect.center().y - right_g.size().y * 0.5),
        right_g,
        pal.lcyan,
    );

    let left_clip = Rect::from_min_max(
        Pos2::new(rect.min.x + 8.0, rect.min.y),
        Pos2::new((right_x - 10.0).max(rect.min.x + 8.0), rect.max.y),
    );
    p.with_clip_rect(left_clip).text(
        Pos2::new(left_clip.min.x, rect.center().y),
        Align2::LEFT_CENTER,
        msg,
        font_ui(fs),
        msg_col,
    );
}

fn draw_open_popups(
    ctx: &egui::Context,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) -> bool {
    let mut dirty = false;
    let mut act = None;
    let win = ctx.viewport_rect();
    let fs = (11.0 * sc).clamp(9.5, 13.5);
    let row_h = (20.0 * sc).clamp(17.0, 25.0).round();
    let ptr_moved = ctx.input(|i| i.pointer.delta().length_sq() > 0.01);

    // ── Theme selector menu ─────────────────────────────────────────────
    if app.theme_menu_open {
        if popup_backdrop(ctx, "lt_theme_backdrop") {
            app.theme_menu_open = false;
            app.theme_menu_hover = None;
            dirty = true;
        }
        let w = (196.0 * sc).round();
        let est_h = (18.0 * sc).round() + ALL_THEMES.len() as f32 * (row_h + 1.0) + 6.0;
        let anchor_pos = match load_anchor_rect(ctx, "theme_menu") {
            Some(a) => Pos2::new(a.max.x - w, a.max.y + 2.0),
            None => Pos2::new(win.max.x - w - 12.0, 30.0 * sc),
        };
        let pos = clamp_popup_pos(anchor_pos, Vec2::new(w, est_h), win);
        let mut any_hovered = false;
        popup_menu(
            ctx,
            "lt_theme_menu",
            pos,
            w,
            "SELECT THEME",
            None,
            pal,
            sc,
            |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for (idx, theme) in ALL_THEMES.iter().enumerate() {
                    let selected = *theme == app.theme;
                    let (rr, resp) =
                        ui.allocate_exact_size(Vec2::new(w - 4.0, row_h), Sense::click());
                    if resp.hovered() {
                        any_hovered = true;
                        if ptr_moved || app.theme_menu_hover.is_none() {
                            app.theme_menu_hover = Some(idx);
                        }
                    }
                    let highlighted = app.theme_menu_hover == Some(idx);
                    let bg = if highlighted {
                        pal.btn_bg_hover
                    } else if selected {
                        pal.select_bg
                    } else {
                        pal.panel_bg
                    };
                    let p = ui.painter();
                    p.rect_filled(rr, 0.0, bg);
                    if highlighted || selected {
                        p.rect_stroke(
                            rr.shrink(0.5),
                            0.0,
                            Stroke::new(1.0_f32, if highlighted { pal.white } else { pal.yellow }),
                            egui::StrokeKind::Inside,
                        );
                    }
                    p.text(
                        Pos2::new(rr.min.x + 8.0, rr.center().y),
                        Align2::LEFT_CENTER,
                        if selected {
                            format!("* {}", theme.name())
                        } else {
                            format!("  {}", theme.name())
                        },
                        if selected {
                            font_ui_bold(fs)
                        } else {
                            font_ui(fs)
                        },
                        if highlighted {
                            pal.white
                        } else if selected {
                            pal.yellow
                        } else {
                            pal.lgray
                        },
                    );
                    if resp.clicked() {
                        act = Some(Action::ThemeSelect(idx));
                    }
                }
            },
        );
        if ptr_moved && !any_hovered {
            app.theme_menu_hover = None;
        }
    }

    // ── Pattern picker menu ─────────────────────────────────────────────
    if app.pattern.menu_open {
        if popup_backdrop(ctx, "lt_pat_backdrop") {
            app.close_pattern_menu();
            dirty = true;
        }
        let module = &eng.module;
        let total = module.patterns.len();
        let cur = app.current_pattern_index(module);
        let vis = PATTERN_MENU_VISIBLE.min(total.max(1));
        let max_scroll = total.saturating_sub(PATTERN_MENU_VISIBLE);
        let mut scroll = app.pattern.menu_scroll.min(max_scroll);
        app.pattern.menu_scroll = scroll;
        let selected_hdr = app
            .pattern
            .menu_hover
            .unwrap_or(cur)
            .min(total.saturating_sub(1));
        let info = if total > 0 {
            format!("{selected_hdr:02X}/{total:02X}")
        } else {
            "00/00".to_string()
        };
        let w = (410.0 * sc).round();
        let est_h = (18.0 * sc).round() + vis as f32 * (row_h + 1.0) + row_h + 10.0;
        let anchor_pos = match load_anchor_rect(ctx, "pattern_menu") {
            Some(a) => Pos2::new(a.min.x, a.max.y + 2.0),
            None => Pos2::new(80.0 * sc, 166.0 * sc),
        };
        let pos = clamp_popup_pos(anchor_pos, Vec2::new(w, est_h), win);
        let shift_down = ctx.input(|i| i.modifiers.shift);
        let mut any_hovered = false;
        popup_menu(
            ctx,
            "lt_pattern_menu",
            pos,
            w,
            "PATTERNS",
            Some(&info),
            pal,
            sc,
            |ui| {
                let list_h = vis as f32 * row_h;
                let show_sb = total > PATTERN_MENU_VISIBLE;
                let sb_w = if show_sb {
                    (9.0 * sc).round().max(8.0)
                } else {
                    0.0
                };
                let (_, list_rect) = ui.allocate_space(Vec2::new(w - 4.0, list_h));
                let rows_rect = Rect::from_min_max(
                    list_rect.min,
                    Pos2::new(list_rect.max.x - sb_w, list_rect.max.y),
                );
                if show_sb && ui.rect_contains_pointer(list_rect) {
                    let sy = ui.input(|i| i.smooth_scroll_delta.y);
                    let steps = scroll_wheel_steps(ui, "pat_menu_wheel", -sy);
                    if steps != 0 {
                        scroll = (scroll as i32 + steps).clamp(0, max_scroll as i32) as usize;
                        app.pattern.menu_scroll = scroll;
                        dirty = true;
                    }
                }
                // One-pass non-empty cell counts for visible rows.
                let mut event_counts = vec![0usize; total];
                for idx in scroll..(scroll + vis).min(total) {
                    if let Some(pt) = module.pattern_at(idx) {
                        event_counts[idx] = pt.cells.iter().filter(|c| !c.is_empty()).count();
                    }
                }
                for row_i in 0..vis {
                    let idx = scroll + row_i;
                    if idx >= total {
                        break;
                    }
                    let rr = Rect::from_min_size(
                        Pos2::new(rows_rect.min.x, rows_rect.min.y + row_i as f32 * row_h),
                        Vec2::new(rows_rect.width(), row_h),
                    );
                    let resp = ui.allocate_rect(rr, Sense::click());
                    if resp.hovered() {
                        any_hovered = true;
                        if ptr_moved || app.pattern.menu_hover.is_none() {
                            app.pattern.menu_hover = Some(idx);
                        }
                    }
                    let hovered = app.pattern.menu_hover == Some(idx);
                    let is_cur = idx == cur;
                    let marked = app.pattern.menu_marks.contains(&idx);
                    let bg = if hovered {
                        pal.btn_bg_hover
                    } else if is_cur {
                        pal.select_bg
                    } else if row_i % 2 == 0 {
                        mix(pal.panel_bg, pal.panel_bg2, 0.35)
                    } else {
                        pal.panel_bg
                    };
                    let p = ui.painter().with_clip_rect(rr);
                    p.rect_filled(rr, 0.0, bg);
                    if hovered || is_cur {
                        p.rect_stroke(
                            rr.shrink(0.5),
                            0.0,
                            Stroke::new(1.0_f32, if hovered { pal.white } else { pal.yellow }),
                            egui::StrokeKind::Inside,
                        );
                    }
                    p.text(
                        Pos2::new(rr.min.x + 5.0, rr.center().y),
                        Align2::LEFT_CENTER,
                        if marked { "[x]" } else { "[ ]" },
                        font_mono(fs - 1.0),
                        if marked { pal.lcyan } else { pal.dgray },
                    );
                    let (rows, events) = module
                        .pattern_at(idx)
                        .map(|pt| (pt.rows, event_counts.get(idx).copied().unwrap_or(0)))
                        .unwrap_or((0, 0));
                    let used: Vec<usize> = module
                        .orders
                        .iter()
                        .enumerate()
                        .filter_map(|(oi, &pt)| (pt as usize == idx).then_some(oi))
                        .collect();
                    let mut lane_uses: Vec<(usize, usize)> = Vec::new();
                    'find_lanes: for slot in 0..module.orders.len() {
                        for ch in 0..module.channels {
                            if let LaneRef::Pattern(pt) = module.lane_ref(slot, ch) {
                                if pt as usize == idx {
                                    lane_uses.push((slot, ch));
                                    if lane_uses.len() >= 3 {
                                        break 'find_lanes;
                                    }
                                }
                            }
                        }
                    }
                    let usage = if used.is_empty() && lane_uses.is_empty() {
                        "unused".to_string()
                    } else {
                        let mut s = String::new();
                        if !used.is_empty() {
                            s.push_str("ORD ");
                            for (i, &oi) in used.iter().take(3).enumerate() {
                                if i > 0 {
                                    s.push(',');
                                }
                                s.push_str(&format!("{oi:02X}"));
                            }
                            if used.len() > 3 {
                                s.push('+');
                            }
                        }
                        if !lane_uses.is_empty() {
                            if !s.is_empty() {
                                s.push(' ');
                            }
                            s.push_str("LANE ");
                            for (i, &(slot, ch)) in lane_uses.iter().enumerate() {
                                if i > 0 {
                                    s.push(',');
                                }
                                s.push_str(&format!("{slot:02X}:{}", ch + 1));
                            }
                        }
                        s
                    };
                    let marker = if is_cur { "*" } else { " " };
                    let pc = classic_pattern_color(app.theme, idx);
                    let fg = if hovered {
                        pal.yellow
                    } else if is_cur {
                        pal.white
                    } else if marked {
                        pal.lcyan
                    } else {
                        pc
                    };
                    p.text(
                        Pos2::new(rr.min.x + 30.0 * sc, rr.center().y),
                        Align2::LEFT_CENTER,
                        format!("{marker}P{idx:02X} {rows:>3}r {events:>5}ev  {usage}"),
                        font_mono(fs - 0.5),
                        fg,
                    );
                    if resp.clicked() {
                        if shift_down {
                            app.pattern_menu_toggle_mark(idx);
                            dirty = true;
                        } else {
                            act = Some(Action::PatternSelect(idx));
                        }
                    }
                }
                if show_sb {
                    let sb_rect = Rect::from_min_max(
                        Pos2::new(rows_rect.max.x + 1.0, list_rect.min.y),
                        list_rect.max,
                    );
                    if let Some(next_scroll) =
                        scrollbar_v(ui, sb_rect, total, PATTERN_MENU_VISIBLE, scroll, pal)
                    {
                        app.pattern.menu_scroll = next_scroll;
                        dirty = true;
                    }
                }
                ui.add_space(3.0);
                let marked_count = app.pattern.menu_marks.len();
                let can_delete = marked_count > 0 || app.pattern.menu_hover.is_some();
                let del_lbl = if marked_count > 0 {
                    format!("DELETE {marked_count}")
                } else {
                    "DELETE".to_string()
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if bevel_button(
                        ui,
                        "+ NEW",
                        pal,
                        false,
                        Some(pal.lgreen),
                        None,
                        Vec2::new(64.0 * sc, row_h),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        act = Some(Action::PatternMenuNew);
                    }
                    if bevel_button(
                        ui,
                        &del_lbl,
                        pal,
                        false,
                        Some(if can_delete { pal.lred } else { pal.dgray }),
                        None,
                        Vec2::new(82.0 * sc, row_h),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        act = Some(Action::PatternMenuDelete);
                    }
                    ui.label(
                        egui::RichText::new("Space=mark  Shift+click=mark")
                            .font(font_ui(fs - 2.0))
                            .color(pal.dgray),
                    );
                });
            },
        );
        if ptr_moved && !any_hovered {
            app.pattern.menu_hover = None;
        }
    }

    // ── Chord type menu ─────────────────────────────────────────────────
    if app.pattern.chord_type_menu_open && app.screen == Screen::Pattern {
        if popup_backdrop(ctx, "lt_chord_backdrop") {
            app.pattern.chord_type_menu_open = false;
            app.pattern.chord_type_menu_hover = None;
            dirty = true;
        }
        let w = (160.0 * sc).round();
        let est_h = (18.0 * sc).round() + CHORD_TYPES.len() as f32 * (row_h + 1.0) + 6.0;
        let anchor_pos = match load_anchor_rect(ctx, "chord_menu") {
            Some(a) => Pos2::new(a.min.x, a.max.y + 2.0),
            None => Pos2::new(260.0 * sc, win.max.y - 220.0 * sc),
        };
        let pos = clamp_popup_pos(anchor_pos, Vec2::new(w, est_h), win);
        let mut any_hovered = false;
        popup_menu(
            ctx,
            "lt_chord_menu",
            pos,
            w,
            "CHORD TYPE",
            None,
            pal,
            sc,
            |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for (idx, (name, _)) in CHORD_TYPES.iter().enumerate() {
                    let selected = idx == app.pattern.chord_type % CHORD_TYPES.len();
                    let (rr, resp) =
                        ui.allocate_exact_size(Vec2::new(w - 4.0, row_h), Sense::click());
                    if resp.hovered() {
                        any_hovered = true;
                        if ptr_moved || app.pattern.chord_type_menu_hover.is_none() {
                            app.pattern.chord_type_menu_hover = Some(idx);
                        }
                    }
                    let highlighted = app.pattern.chord_type_menu_hover == Some(idx);
                    let bg = if highlighted {
                        pal.btn_bg_hover
                    } else if selected {
                        pal.select_bg
                    } else {
                        pal.panel_bg
                    };
                    let p = ui.painter();
                    p.rect_filled(rr, 0.0, bg);
                    if highlighted || selected {
                        p.rect_stroke(
                            rr.shrink(0.5),
                            0.0,
                            Stroke::new(1.0_f32, if highlighted { pal.white } else { pal.yellow }),
                            egui::StrokeKind::Inside,
                        );
                    }
                    p.text(
                        Pos2::new(rr.min.x + 8.0, rr.center().y),
                        Align2::LEFT_CENTER,
                        if selected {
                            format!("* {name}")
                        } else {
                            format!("  {name}")
                        },
                        if selected {
                            font_ui_bold(fs)
                        } else {
                            font_ui(fs)
                        },
                        if highlighted {
                            pal.white
                        } else if selected {
                            pal.yellow
                        } else {
                            pal.lgray
                        },
                    );
                    if resp.clicked() {
                        act = Some(Action::ChordTypeSelect(idx));
                    }
                }
            },
        );
        if ptr_moved && !any_hovered {
            app.pattern.chord_type_menu_hover = None;
        }
    }

    // ── Scale selector menu ─────────────────────────────────────────────
    if app.jam_scale_menu_open {
        if popup_backdrop(ctx, "lt_scale_backdrop") {
            app.jam_scale_menu_open = false;
            app.scale_menu_anchor = None;
            app.jam_scale_menu_hover = None;
            dirty = true;
        }
        let module = &eng.module;
        let total = module.scale_count();
        let cur = module.scale_idx();
        let vis = SCALE_MENU_VISIBLE.min(total.max(1));
        let max_scroll = total.saturating_sub(SCALE_MENU_VISIBLE);
        let mut scroll = app.scale_menu_scroll.min(max_scroll);
        app.scale_menu_scroll = scroll;
        let info = format!("{}/{total}", cur + 1);
        let w = (230.0 * sc).round();
        let est_h = (18.0 * sc).round() + vis as f32 * row_h + row_h + 10.0;
        let anchor_key = match app.scale_menu_anchor {
            Some(ScaleMenuAnchor::Pattern) => "scale_pattern",
            Some(ScaleMenuAnchor::Song) => "scale_song",
            Some(ScaleMenuAnchor::Jam) => "scale_jam",
            Some(ScaleMenuAnchor::Grid) => "scale_grid",
            None => match app.screen {
                Screen::Pattern => "scale_pattern",
                Screen::Orders => "scale_song",
                Screen::Grid => "scale_grid",
                _ => "scale_jam",
            },
        };
        let anchor_pos = match load_anchor_rect(ctx, anchor_key) {
            Some(a) => Pos2::new(a.min.x, a.max.y + 2.0),
            None => match app.scale_menu_anchor {
                Some(ScaleMenuAnchor::Song) => {
                    Pos2::new(win.center().x - w * 0.5, win.center().y - 120.0 * sc)
                }
                _ => Pos2::new(win.max.x * 0.42, win.max.y - 290.0 * sc),
            },
        };
        let pos = clamp_popup_pos(anchor_pos, Vec2::new(w, est_h), win);
        let mut any_hovered = false;
        popup_menu(
            ctx,
            "lt_scale_menu",
            pos,
            w,
            "SCALE",
            Some(&info),
            pal,
            sc,
            |ui| {
                let list_h = vis as f32 * row_h;
                let show_sb = total > SCALE_MENU_VISIBLE;
                let sb_w = if show_sb {
                    (9.0 * sc).round().max(8.0)
                } else {
                    0.0
                };
                let (_, list_rect) = ui.allocate_space(Vec2::new(w - 4.0, list_h));
                let rows_rect = Rect::from_min_max(
                    list_rect.min,
                    Pos2::new(list_rect.max.x - sb_w, list_rect.max.y),
                );
                if show_sb && ui.rect_contains_pointer(list_rect) {
                    let sy = ui.input(|i| i.smooth_scroll_delta.y);
                    let steps = scroll_wheel_steps(ui, "scale_menu_wheel", -sy);
                    if steps != 0 {
                        scroll = (scroll as i32 + steps).clamp(0, max_scroll as i32) as usize;
                        app.scale_menu_scroll = scroll;
                        dirty = true;
                    }
                }
                for row_i in 0..vis {
                    let idx = scroll + row_i;
                    if idx >= total {
                        break;
                    }
                    let rr = Rect::from_min_size(
                        Pos2::new(rows_rect.min.x, rows_rect.min.y + row_i as f32 * row_h),
                        Vec2::new(rows_rect.width(), row_h),
                    );
                    let resp = ui.allocate_rect(rr, Sense::click());
                    if resp.hovered() {
                        any_hovered = true;
                        if ptr_moved || app.jam_scale_menu_hover.is_none() {
                            app.jam_scale_menu_hover = Some(idx);
                        }
                    }
                    let highlighted = app.jam_scale_menu_hover == Some(idx);
                    let selected = idx == cur;
                    let is_custom = module.is_custom_scale(idx);
                    let name = module.scale_name_at(idx);
                    let bg = if highlighted {
                        pal.btn_bg_hover
                    } else if selected {
                        pal.select_bg
                    } else {
                        pal.panel_bg
                    };
                    let prefix = if selected {
                        "* "
                    } else if is_custom {
                        "+ "
                    } else {
                        "  "
                    };
                    let fg = if highlighted {
                        pal.white
                    } else if selected {
                        pal.yellow
                    } else if is_custom {
                        pal.lcyan
                    } else {
                        pal.lgray
                    };
                    let p = ui.painter().with_clip_rect(rr);
                    p.rect_filled(rr, 0.0, bg);
                    if highlighted || selected {
                        p.rect_stroke(
                            rr.shrink(0.5),
                            0.0,
                            Stroke::new(1.0_f32, if highlighted { pal.white } else { pal.yellow }),
                            egui::StrokeKind::Inside,
                        );
                    }
                    p.text(
                        Pos2::new(rr.min.x + 8.0, rr.center().y),
                        Align2::LEFT_CENTER,
                        format!("{prefix}{name}"),
                        if selected {
                            font_ui_bold(fs)
                        } else {
                            font_ui(fs)
                        },
                        fg,
                    );
                    if resp.clicked() {
                        act = Some(Action::JamScaleSelect(idx));
                    }
                }
                if show_sb {
                    let sb_rect = Rect::from_min_max(
                        Pos2::new(rows_rect.max.x + 1.0, list_rect.min.y),
                        list_rect.max,
                    );
                    if let Some(next_scroll) =
                        scrollbar_v(ui, sb_rect, total, SCALE_MENU_VISIBLE, scroll, pal)
                    {
                        app.scale_menu_scroll = next_scroll;
                        dirty = true;
                    }
                }
                ui.add_space(3.0);
                if bevel_button(
                    ui,
                    "EDIT SCALES...",
                    pal,
                    false,
                    Some(pal.lcyan),
                    None,
                    Vec2::new(w - 6.0, row_h),
                    fs - 0.5,
                )
                .clicked()
                {
                    act = Some(Action::OpenScaleEditor);
                }
            },
        );
        if ptr_moved && !any_hovered {
            app.jam_scale_menu_hover = None;
        }
    }

    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}
