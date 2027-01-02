//! Native real-resolution `egui` modal dialogs & `context_help` overlays.
//!
//! Renders all 34 `Dialog` variants and the `context_help` overlay directly
//! above the active native screen with a dimmed backdrop, zero-rounding bevel
//! chrome, and full keyboard/mouse parity — eliminating the legacy `960×540`
//! framebuffer fallback.

mod ai_assist;
mod audio;
mod basic;
mod master_fx;
mod pickers;
pub(crate) use pickers::LANE_PICKER_ANCHOR_ID;
pub(crate) mod routing;
mod scale_editor;
mod sound_lab;

use egui::{Align2, Color32, Order, Pos2, Rect, Sense, Stroke, Vec2};

use crate::engine::Engine;
use crate::ui::app::{Action, App, Dialog};
use crate::ui::context_help::{self, ContextHelpState, Tone};

use super::theme::{font_mono, font_ui, font_ui_bold, mapped, mix, Palette, Tokens};
use super::widgets::{bevel_button, draw_icon, scroll_wheel_steps, VectorIcon};

pub(super) const PROMPT_FOCUS_INIT_ID: &str = "lt_prompt_focus_init";
pub(super) const SL_SAVE_FOCUS_INIT_ID: &str = "lt_sl_save_focus_init";

/// Shared dimmed backdrop + sharp centered modal frame returning
/// `(close_clicked, help_clicked)`.
#[allow(clippy::too_many_arguments)]
pub(super) fn show_modal_frame(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    size: Vec2,
    pal: &Palette,
    sc: f32,
    show_close: bool,
    show_help: bool,
    add_contents: impl FnOnce(&mut egui::Ui),
) -> (bool, bool) {
    show_modal_frame_ex(
        ctx,
        id,
        title,
        None,
        size,
        pal,
        sc,
        show_close,
        show_help,
        None,
        add_contents,
    )
}

/// Previous-frame natural outer heights `(left, right)` for side-by-side cards
/// so each card stretches only to the taller sibling and shrinks immediately.
pub(super) fn sibling_pair_heights(ctx: &egui::Context, key: &str) -> (f32, f32) {
    ctx.data(|d| d.get_temp::<(f32, f32)>(egui::Id::unique(key)))
        .unwrap_or((0.0, 0.0))
}

pub(super) fn store_sibling_pair_heights(
    ctx: &egui::Context,
    key: &str,
    prev: (f32, f32),
    nat_a: f32,
    nat_b: f32,
) {
    let next = (nat_a.round(), nat_b.round());
    if (next.0 - prev.0).abs() > 1.0 || (next.1 - prev.1).abs() > 1.0 {
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(key), next));
        ctx.request_repaint();
    }
}

const MODAL_ANCHOR_TRACK_ID: &str = "lt_modal_anchor_track";

/// Extended modal frame supporting right-aligned header metadata and optional
/// draggable title-bar positioning (persisted in `ctx.data` under `drag_id`).
#[allow(clippy::too_many_arguments)]
pub(super) fn show_modal_frame_ex(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    header_right: Option<&str>,
    size: Vec2,
    pal: &Palette,
    sc: f32,
    show_close: bool,
    show_help: bool,
    drag_id: Option<egui::Id>,
    add_contents: impl FnOnce(&mut egui::Ui),
) -> (bool, bool) {
    let win = ctx.viewport_rect();
    let tok = Tokens::from_scale(sc);
    let auto_h = size.y <= 0.0;
    let last_h_id = egui::Id::unique((id, "auto_h"));
    let anchor_id = egui::Id::unique((id, "anchor_y"));
    let mw = size.x.min((win.width() - 24.0).max(240.0)).round();
    let mh = if auto_h {
        ctx.data(|d| d.get_temp::<f32>(last_h_id))
            .unwrap_or(120.0 * sc)
            .min((win.height() - 24.0).max(96.0))
            .round()
    } else {
        size.y.min((win.height() - 24.0).max(160.0)).round()
    };
    let centered_y = (win.center().y - mh * 0.5).max(8.0).round();
    let prev_anchor = if auto_h && drag_id.is_none() {
        ctx.data(|d| d.get_temp::<(f32, f32, bool)>(anchor_id))
    } else {
        None
    };
    // Center on open; once settled, keep the top Y pinned so tab bars, titles,
    // and filter inputs never jump under the cursor when content height changes.
    let (default_y, next_anchor_settled) = if auto_h && drag_id.is_none() {
        match prev_anchor {
            Some((saved_win_h, saved_y, settled)) => {
                if (saved_win_h - win.height()).abs() > 1.0 || !settled {
                    (centered_y, true)
                } else {
                    (
                        saved_y.min((win.height() - mh - 12.0).max(8.0)).round(),
                        true,
                    )
                }
            }
            None => (centered_y, false),
        }
    } else {
        (centered_y, false)
    };
    let default_pos = Pos2::new((win.center().x - mw * 0.5).max(8.0).round(), default_y);
    let mut pos = drag_id
        .and_then(|did| ctx.data(|d| d.get_temp::<Pos2>(did)))
        .unwrap_or(default_pos);
    let hdr_h = tok.hdr_h;
    // Keep title bar reachable inside viewport after resizes.
    pos.x = pos.x.clamp(8.0, (win.width() - 120.0).max(8.0)).round();
    pos.y = pos
        .y
        .clamp(8.0, (win.height() - hdr_h - 8.0).max(8.0))
        .round();

    // Dimmed backdrop covering the entire viewport (blocks clicks, drags & scrolls behind),
    // plus a crisp sharp hardware-style drop shadow behind the modal frame.
    egui::Area::new(egui::Id::unique((id, "backdrop")))
        .order(Order::Middle)
        .fixed_pos(win.min)
        .show(ctx, |ui| {
            let (br, resp) = ui.allocate_exact_size(win.size(), Sense::click_and_drag());
            let bp = ui.painter();
            bp.rect_filled(br, 0.0, Color32::from_rgba_unmultiplied(0, 0, 8, 196));
            let shadow_rect = Rect::from_min_size(pos + Vec2::new(5.0, 5.0), Vec2::new(mw, mh));
            bp.rect_filled(
                shadow_rect,
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, 145),
            );
            if resp.hovered() {
                ui.input_mut(|i| {
                    i.smooth_scroll_delta = Vec2::ZERO;
                });
            }
        });

    let mut closed = false;
    let mut help_clicked = false;
    let mut next_pos = pos;

    egui::Area::new(egui::Id::unique(id))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            // egui 0.38 reserves stroke.width in layout in addition to inner_margin:
            // keep outer rect exactly mw x mh with a 1.5px stroke and zero inner margin.
            let frame = egui::Frame::NONE
                .fill(pal.panel_bg)
                .stroke(Stroke::new(1.5_f32, pal.yellow))
                .inner_margin(egui::Margin::ZERO);
            let inner_w = (mw - 3.0).max(120.0);
            let fresp = frame.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.set_width(inner_w);
                if !auto_h {
                    ui.set_min_height(mh - 3.0);
                }
                let hdr_sense = if drag_id.is_some() {
                    Sense::click_and_drag()
                } else {
                    Sense::hover()
                };
                let (hdr, hdr_resp) = ui.allocate_exact_size(Vec2::new(inner_w, hdr_h), hdr_sense);
                if drag_id.is_some() && hdr_resp.dragged() {
                    let delta = hdr_resp.drag_delta();
                    next_pos.x = (next_pos.x + delta.x)
                        .clamp(8.0, (win.width() - 120.0).max(8.0))
                        .round();
                    next_pos.y = (next_pos.y + delta.y)
                        .clamp(8.0, (win.height() - hdr_h - 8.0).max(8.0))
                        .round();
                }
                let hp = ui.painter();
                hp.rect_filled(hdr, 0.0, pal.panel_head);
                hp.line_segment(
                    [
                        Pos2::new(hdr.min.x, hdr.max.y - 0.5),
                        Pos2::new(hdr.max.x, hdr.max.y - 0.5),
                    ],
                    Stroke::new(1.0_f32, pal.panel_line),
                );
                let mut rx = hdr.max.x - tok.pad_sm;
                if show_close {
                    let bw = (22.0 * sc).round();
                    let br = Rect::from_min_size(
                        Pos2::new(rx - bw, hdr.min.y + 2.0),
                        Vec2::new(bw, hdr_h - 4.0),
                    );
                    let resp = ui.interact(br, ui.scope_id().with((id, "close")), Sense::click());
                    hp.rect_filled(br, 0.0, if resp.hovered() { pal.red } else { pal.btn_bg });
                    hp.rect_stroke(
                        br,
                        0.0,
                        Stroke::new(1.0_f32, pal.panel_line),
                        egui::StrokeKind::Inside,
                    );
                    draw_icon(
                        hp,
                        br.center(),
                        (br.height() * 0.60).clamp(8.0, 12.0),
                        VectorIcon::Close,
                        pal.white,
                    );
                    if resp.clicked() {
                        closed = true;
                    }
                    rx -= bw + tok.gap.min(3.0);
                }
                if show_help {
                    let bw = (22.0 * sc).round();
                    let br = Rect::from_min_size(
                        Pos2::new(rx - bw, hdr.min.y + 2.0),
                        Vec2::new(bw, hdr_h - 4.0),
                    );
                    let resp = ui.interact(br, ui.scope_id().with((id, "help")), Sense::click());
                    hp.rect_filled(
                        br,
                        0.0,
                        if resp.hovered() {
                            pal.btn_bg_hover
                        } else {
                            pal.btn_bg
                        },
                    );
                    hp.rect_stroke(
                        br,
                        0.0,
                        Stroke::new(1.0_f32, pal.lcyan),
                        egui::StrokeKind::Inside,
                    );
                    hp.text(
                        br.center(),
                        Align2::CENTER_CENTER,
                        "?",
                        font_ui_bold((10.5 * sc).clamp(9.0, 12.5)),
                        pal.lcyan,
                    );
                    if resp.clicked() {
                        help_clicked = true;
                    }
                    rx -= bw + 6.0;
                }
                if let Some(meta) = header_right {
                    let g = hp.layout_no_wrap(
                        meta.to_string(),
                        font_mono((10.0 * sc).clamp(8.5, 12.0)),
                        pal.lcyan,
                    );
                    hp.galley(
                        Pos2::new(rx - g.size().x - 4.0, hdr.center().y - g.size().y * 0.5),
                        g,
                        pal.lcyan,
                    );
                    rx -= 120.0 * sc;
                }
                let title_clip = Rect::from_min_max(
                    hdr.min,
                    Pos2::new((rx - 4.0).max(hdr.min.x + 20.0), hdr.max.y),
                );
                hp.with_clip_rect(title_clip).text(
                    Pos2::new(hdr.min.x + tok.pad_md, hdr.center().y),
                    Align2::LEFT_CENTER,
                    title,
                    font_ui_bold((11.5 * sc).clamp(10.0, 14.5)),
                    pal.yellow,
                );

                let pad = tok.pad_md;
                let max_body_h = (win.height() - hdr_h - 32.0 - pad * 2.0).max(40.0);
                let body_h = (mh - hdr_h - 3.0).max(60.0);
                egui::Frame::NONE
                    .inner_margin(egui::Margin::same((pad).round().clamp(-128.0, 127.0) as i8))
                    .show(ui, |ui| {
                        if auto_h {
                            ui.set_max_height(max_body_h);
                        } else {
                            ui.set_min_height((body_h - pad * 2.0).max(32.0));
                            ui.set_max_height((body_h - pad * 2.0).max(32.0));
                        }
                        ui.set_width((inner_w - pad * 2.0).max(120.0));
                        add_contents(ui);
                    });
            });
            if auto_h {
                let measured = fresp.response.rect.height().round();
                ctx.data_mut(|d| d.insert_temp(last_h_id, measured));
                if (measured - mh).abs() > 1.0 {
                    ctx.request_repaint();
                }
            }
        });

    if let Some(did) = drag_id {
        if next_pos != pos {
            ctx.data_mut(|d| d.insert_temp(did, next_pos));
        }
    } else if auto_h {
        ctx.data_mut(|d| {
            d.insert_temp(anchor_id, (win.height(), pos.y, next_anchor_settled));
            d.insert_temp(egui::Id::unique(MODAL_ANCHOR_TRACK_ID), Some(anchor_id));
        });
    }

    (closed, help_clicked)
}

/// Dispatch whichever `Dialog` is currently open onto native `egui`.
/// Returns `true` if any user interaction mutated app/engine state.
pub fn draw_active_dialog(
    ctx: &egui::Context,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) -> bool {
    // Clear one-shot auto-focus flags whenever their prompt dialog is not active
    // so reopening a prompt with the same title always auto-focuses.
    if !matches!(app.dialog, Some(Dialog::Prompt { .. })) {
        ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique(PROMPT_FOCUS_INIT_ID)));
    }
    if !matches!(&app.dialog, Some(Dialog::SoundLab(st)) if st.preset_save_prompt.is_some()) {
        ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique(SL_SAVE_FOCUS_INIT_ID)));
    }

    let track_key = egui::Id::unique(MODAL_ANCHOR_TRACK_ID);
    let disc_key = egui::Id::unique("lt_modal_last_disc");
    let cur_disc = app.dialog.as_ref().map(std::mem::discriminant);
    let prev_disc = ctx.data(|d| d.get_temp::<Option<std::mem::Discriminant<Dialog>>>(disc_key));
    if prev_disc != Some(cur_disc) {
        if let Some(Some(old_anchor)) =
            ctx.data_mut(|d| d.remove_temp::<Option<egui::Id>>(track_key))
        {
            ctx.data_mut(|d| d.remove_temp::<(f32, f32, bool)>(old_anchor));
        }
        ctx.data_mut(|d| d.insert_temp(disc_key, cur_disc));
    }

    let Some(dialog) = app.dialog.clone() else {
        return false;
    };
    let mut act: Option<Action> = None;
    let mut dirty = false;

    match dialog {
        Dialog::Message {
            title,
            lines,
            error,
        } => {
            dirty |= basic::draw_message(ctx, &title, &lines, error, pal, sc, &mut act);
        }
        Dialog::Confirm { title, message, .. } => {
            dirty |= basic::draw_confirm(ctx, &title, &message, pal, sc, &mut act);
        }
        Dialog::CloseConfirm { .. } => {
            dirty |= basic::draw_close_confirm(ctx, pal, sc, &mut act);
        }
        Dialog::DropImport { paths, errors } => {
            dirty |= basic::draw_drop_import(ctx, &paths, &errors, pal, sc, &mut act);
        }
        Dialog::Prompt {
            title,
            value,
            help,
            max_len,
            ..
        } => {
            dirty |=
                basic::draw_prompt(ctx, app, &title, &value, &help, max_len, pal, sc, &mut act);
        }
        Dialog::File(state) => {
            let project_dir = eng.module.path.as_deref().and_then(std::path::Path::parent);
            dirty |= basic::draw_file_browser(ctx, app, &state, project_dir, pal, sc, &mut act);
        }
        Dialog::WavExport => {
            dirty |= basic::draw_wav_export(ctx, app, pal, sc, &mut act);
        }
        Dialog::Welcome => {
            dirty |= basic::draw_welcome(ctx, app, pal, sc, &mut act);
        }
        Dialog::SongInfo => {
            dirty |= basic::draw_song_info(ctx, app, eng, pal, sc, &mut act);
        }
        Dialog::ImportNotes(state) => {
            dirty |= basic::draw_import_notes(ctx, &state, pal, sc, &mut act);
        }
        Dialog::SongList(state) => {
            dirty |= basic::draw_song_list(ctx, app, &state, pal, sc, &mut act);
        }
        Dialog::LanePicker(state) => {
            dirty |= pickers::draw_lane_picker(ctx, app, eng, &state, pal, sc, &mut act);
        }
        Dialog::GridGen(state) => {
            dirty |= pickers::draw_grid_gen(ctx, &state, pal, sc, &mut act);
        }
        Dialog::GridSidPicker(state) => {
            dirty |= pickers::draw_grid_sid_picker(ctx, &state, pal, sc, &mut act);
        }
        Dialog::GridAcidPreset(state) => {
            dirty |= pickers::draw_grid_acid_preset(ctx, &state, pal, sc, &mut act);
        }
        Dialog::GridSelect(state) => {
            dirty |= pickers::draw_grid_select(ctx, eng, &state, pal, sc, &mut act);
        }
        Dialog::AddInstrument => {
            dirty |= pickers::draw_add_instrument(ctx, pal, sc, &mut act);
        }
        Dialog::NewLayerType => {
            dirty |= pickers::draw_new_layer_type(ctx, pal, sc, &mut act);
        }
        Dialog::StarterLayerPicker(state) => {
            dirty |= pickers::draw_starter_layer_picker(ctx, app, eng, &state, pal, sc, &mut act);
        }
        Dialog::PatternTools(state) => {
            dirty |= pickers::draw_pattern_tools(ctx, app, &state, pal, sc, &mut act);
        }
        Dialog::FxAssist(state) => {
            dirty |= pickers::draw_fx_assist(ctx, app, &state, pal, sc, &mut act);
        }
        Dialog::AudioMonitor => {
            dirty |= audio::draw_audio_monitor(ctx, app, eng, pal, sc, &mut act);
        }
        Dialog::AudioDevices(state) => {
            dirty |= audio::draw_audio_devices(ctx, app, &state, pal, sc, &mut act);
        }
        Dialog::AudioRecord(state) => {
            dirty |= audio::draw_audio_record(ctx, app, &state, pal, sc, &mut act);
        }
        Dialog::SampleRender(state) => {
            dirty |= audio::draw_sample_render(ctx, eng, &state, pal, sc, &mut act);
        }
        Dialog::SampleSlice(state) => {
            dirty |= audio::draw_sample_slice(ctx, app, eng, &state, pal, sc, &mut act);
        }
        Dialog::MidiExport(state) => {
            dirty |= audio::draw_midi_export(ctx, app, eng, &state, pal, sc, &mut act);
        }
        Dialog::MixAnalysis(state) => {
            dirty |= audio::draw_mix_analysis(ctx, app, &state, pal, sc, &mut act);
        }
        Dialog::MasterFx => {
            dirty |= master_fx::draw_master_fx(ctx, app, eng, pal, sc, &mut act);
        }
        Dialog::Routing(state) => {
            dirty |= routing::draw_routing(ctx, app, eng, &state, pal, sc, &mut act);
        }
        Dialog::ScaleEditor(state) => {
            dirty |= scale_editor::draw_scale_editor(ctx, app, eng, &state, pal, sc, &mut act);
        }
        Dialog::SoundLab(state) => {
            dirty |= sound_lab::draw_sound_lab(ctx, app, eng, &state, pal, sc, &mut act);
        }
        Dialog::AiAssist => {
            dirty |= ai_assist::draw_ai_assist(ctx, app, eng, pal, sc, &mut act);
        }
    }

    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}

/// Render the native `context_help` overlay (screen map, item detail, or full manual).
pub fn draw_context_help(ctx: &egui::Context, app: &mut App, pal: &Palette, sc: f32) -> bool {
    let Some(state) = app.help.overlay.clone() else {
        return false;
    };
    let mut act: Option<Action> = None;
    let fs = (10.5 * sc).clamp(9.0, 13.0);
    let mono_fs = (9.5 * sc).clamp(8.5, 11.5);
    let bh = (20.0 * sc).round();

    let page = context_help::topic(state.target);
    let title = if state.full_manual {
        "? FULL MANUAL - KEYS, MOUSE & REFERENCE".to_string()
    } else if let Some(di) = state.detail_item {
        let item_title = page.items.get(di).map(|i| i.title).unwrap_or("DETAIL");
        format!("? HELP DETAIL  -  {}  >  {}", page.title, item_title)
    } else if state.origin_topic != state.target {
        format!(
            "? CONTEXT HELP  -  {}  (opened from {})",
            page.title,
            context_help::topic(state.origin_topic).title
        )
    } else {
        format!("? CONTEXT HELP  -  {}", page.title)
    };
    let nav_label = state.nav_label();
    let has_dialog = app.dialog.is_some();
    let theme = app.theme;

    let compact_overview = !state.full_manual
        && state.detail_item.is_none()
        && page.items.len() <= 4
        && page.keys.len() <= 5;
    let modal_size = if compact_overview {
        let est_h = (338.0 + (page.items.len().max(page.keys.len()) as f32) * 14.0)
            .clamp(338.0, 420.0)
            * sc;
        Vec2::new(820.0 * sc, est_h)
    } else {
        Vec2::new(860.0 * sc, 500.0 * sc)
    };

    let (closed, _) = show_modal_frame_ex(
        ctx,
        "lt_context_help",
        &title,
        Some(&nav_label),
        modal_size,
        pal,
        sc,
        true,
        false,
        None,
        |ui| {
            // Mouse wheel topic cycling when viewing the overview / detail (not full manual).
            if !state.full_manual {
                let wheel = ui.input(|i| i.smooth_scroll_delta.y);
                let steps = scroll_wheel_steps(ui, "lt_ctx_help_topic_wheel", wheel);
                if steps != 0 {
                    act = Some(if steps < 0 {
                        Action::ContextHelpNext
                    } else {
                        Action::ContextHelpPrev
                    });
                }
            }
            draw_context_help_body(
                ui, &state, has_dialog, theme, pal, sc, fs, mono_fs, bh, &mut act,
            );
        },
    );
    if closed {
        act = Some(Action::ContextHelpClose);
    }
    if let Some(a) = act {
        app.execute_action(a);
        return true;
    }
    false
}

fn tone_colors(theme: crate::ui::theme::Theme, tone: Tone) -> (Color32, Color32, Color32) {
    let m = |h: u32| mapped(theme, h);
    match tone {
        Tone::Header => (m(0x001850), m(0x5555FF), m(0xFFFFFF)),
        Tone::Panel => (m(0x0A1430), m(0x3A5A8A), m(0xAAAAAA)),
        Tone::Accent => (m(0x2A2400), m(0xFFFF55), m(0xFFFF55)),
        Tone::Sidebar => (m(0x101828), m(0x4A6A9A), m(0x55FFFF)),
        Tone::Status => (m(0x000044), m(0x5577AA), m(0xAAAAAA)),
        Tone::Danger => (m(0x3A0A0A), m(0xFF5555), m(0xFF5555)),
        Tone::Good => (m(0x0A2A14), m(0x55FF55), m(0x55FF55)),
        Tone::Muted => (m(0x0A0A12), m(0x223355), m(0x555555)),
    }
}

fn draw_key_badge(
    p: &egui::Painter,
    pos: Pos2,
    width: f32,
    height: f32,
    keys: &str,
    pal: &Palette,
    fs: f32,
) {
    let rect = Rect::from_min_size(pos, Vec2::new(width, height));
    p.rect_filled(rect, 0.0, mix(pal.scope_bg, pal.blue, 0.25));
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line_dim),
        egui::StrokeKind::Inside,
    );
    p.with_clip_rect(rect.shrink(1.0)).text(
        Pos2::new(rect.min.x + 4.0, rect.center().y),
        Align2::LEFT_CENTER,
        keys,
        font_mono(fs),
        pal.yellow,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_context_help_body(
    ui: &mut egui::Ui,
    state: &ContextHelpState,
    has_dialog: bool,
    theme: crate::ui::theme::Theme,
    pal: &Palette,
    sc: f32,
    fs: f32,
    mono_fs: f32,
    bh: f32,
    act: &mut Option<Action>,
) {
    let body_h = (ui.available_height() - bh - 12.0).max(160.0);

    ui.allocate_ui(Vec2::new(ui.available_width(), body_h), |ui| {
        if state.full_manual {
            draw_full_manual(ui, pal, sc, mono_fs);
        } else if let Some(di) = state.detail_item {
            draw_detail_view(ui, state, di, pal, sc, fs, mono_fs, act);
        } else {
            draw_overview_map(ui, state, theme, pal, sc, fs, mono_fs, act);
        }
    });

    ui.add_space(4.0);
    ui.separator();
    // Classic footer matching src/ui/context_help.rs:draw_footer
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        if (state.detail_item.is_some() || state.full_manual)
            && bevel_button(
                ui,
                "BACK [Esc]",
                pal,
                true,
                Some(pal.white),
                None,
                Vec2::new(82.0 * sc, bh),
                fs - 0.5,
            )
            .clicked()
        {
            *act = Some(Action::ContextHelpBack);
        }
        if bevel_button(
            ui,
            "< PREV",
            pal,
            false,
            None,
            None,
            Vec2::new(62.0 * sc, bh),
            fs - 0.5,
        )
        .clicked()
        {
            *act = Some(Action::ContextHelpPrev);
        }
        if bevel_button(
            ui,
            "NEXT >",
            pal,
            false,
            None,
            None,
            Vec2::new(62.0 * sc, bh),
            fs - 0.5,
        )
        .clicked()
        {
            *act = Some(Action::ContextHelpNext);
        }

        let tip = if state.full_manual {
            "Esc/BACK returns to topic help; F1 closes overlay"
        } else if state.detail_item.is_some() {
            "Click related area; Esc goes back."
        } else if has_dialog {
            "Close help to return to the dialog underneath."
        } else {
            "Click a pin/row to open details; wheel switches topics; F1/Esc closes."
        };
        ui.label(
            egui::RichText::new(tip)
                .font(font_ui((fs - 1.0).max(8.5)))
                .color(pal.text_muted()),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if bevel_button(
                ui,
                "CLOSE [F1]",
                pal,
                false,
                Some(pal.white),
                None,
                Vec2::new(78.0 * sc, bh),
                fs - 0.5,
            )
            .clicked()
            {
                *act = Some(Action::ContextHelpClose);
            }
            if !has_dialog && !state.full_manual {
                if bevel_button(
                    ui,
                    "MANUAL",
                    pal,
                    false,
                    Some(pal.lcyan),
                    None,
                    Vec2::new(68.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::ContextHelpFull);
                }
                if bevel_button(
                    ui,
                    "TOUR",
                    pal,
                    false,
                    Some(pal.lgreen),
                    None,
                    Vec2::new(56.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::ContextHelpTour);
                }
            }
            if state.origin_topic != state.target
                && bevel_button(
                    ui,
                    "TAB HELP",
                    pal,
                    false,
                    Some(pal.yellow),
                    None,
                    Vec2::new(76.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
            {
                *act = Some(Action::ContextHelpOrigin);
            }
        });
    });
}

fn draw_full_manual(ui: &mut egui::Ui, pal: &Palette, _sc: f32, mono_fs: f32) {
    let left_top: [(&str, Color32); 25] = [
        ("GLOBAL KEYS", pal.yellow),
        ("F1 Help  F2 Pattern  F3 Instr/Layers", pal.lgray),
        ("Space Play/Pause  Shift+Space Restart", pal.lgray),
        ("F5 Song  F6 Pattern  F7 Cursor  F8 Stop", pal.lgray),
        ("Shift+F8 Panic  F9 Open  F10 Save", pal.lgray),
        ("F11 WAV  F12 Orders  Ctrl+T Tour", pal.lgray),
        ("Ctrl+Shift+T Theme  Ctrl+Shift+L Scale", pal.lgray),
        ("Ctrl+O Open  Ctrl+S Save  Ctrl+N New", pal.lgray),
        ("Ctrl+Shift+D Sound Lab  Ctrl+I Audio", pal.lgray),
        ("Ctrl+Z/Y Undo/Redo  Ctrl+F Follow", pal.lgray),
        ("Ctrl+PgUp/Dn Song  Ctrl+J Live Jam", pal.lgray),
        ("I Info  P Pause/Resume  Esc Stop", pal.lgray),
        ("", pal.black),
        ("MOUSE", pal.yellow),
        ("Title click=song actions + folder.", pal.lgray),
        ("Drag block: Loop?+F5, ^/v transpose.", pal.lgray),
        ("Ch hdr: sel, Shift=mute, SOLO/MUTE tag.", pal.lgray),
        ("Deck ORDER: lane matrix; left click +P,", pal.lgray),
        ("right click -P; wheel selects orders.", pal.lgray),
        ("Orders: click=sel, dbl-click=play/jump.", pal.lgray),
        ("Jam: click=queue, Shift+click=launch.", pal.lgray),
        ("", pal.black),
        ("PITCH MODE", pal.yellow),
        ("Orders > Pitch switches period math:", pal.lgray),
        ("linear (default/XM) vs Amiga (MOD).", pal.lgray),
    ];
    let left_more: [(&str, Color32); 14] = [
        ("WINDOW & SIDEBAR", pal.yellow),
        ("Drag any edge/corner to resize; 16:9.", pal.lgray),
        ("Default opens 1920x1080 (960x540 x2).", pal.lgray),
        ("Instruments sidebar: click/wheel.", pal.lgray),
        ("Mixer: drag vol bars, M/S, wheel page.", pal.lgray),
        ("MSTR=master; FX=Master FX (L=learn).", pal.lgray),
        ("ROUTE: sends/duck/automation/macros", pal.lgray),
        ("PATTERN BLOCK TIPS", pal.yellow),
        ("Ctrl+Shift+U clones current pattern.", pal.lgray),
        ("Ctrl+Enter jumps to note's instrument.", pal.lgray),
        ("GRID: L3/GR badges jump; Sh+A/S=AC/SL", pal.lgray),
        ("LOOM3: 3xx/Fxx slide C38/48-50 accent", pal.lgray),
        ("Sound Lab: drag/wheel rotary knobs.", pal.lgray),
        ("Enter=FX Assist; Y/Z=SID/L3 PW/res/ct", pal.lgray),
    ];
    let right_top: [(&str, Color32); 30] = [
        ("PATTERN EDITOR", pal.yellow),
        ("Space Play  Ctrl+Space EDIT/JAZZ", pal.lgray),
        ("Arrows  Row/cursor; Shift=select block", pal.lgray),
        ("Tab        Next channel", pal.lgray),
        ("PgUp/Dn    16 rows; Home/End first/last", pal.lgray),
        ("[ / ]      Octave down/up (or - /=)", pal.lgray),
        ("Ctrl+1-9/0 Edit step  Ctrl+-/= step", pal.lgray),
        ("Ctrl+R     Live record on/off", pal.lgray),
        ("Ins insert row  Shift+Del delete row", pal.lgray),
        ("Delete     Clear cell or selection", pal.lgray),
        ("Ctrl+C/X/V block copy/cut/paste", pal.lgray),
        ("Ctrl+Shift+C/X/V track copy/cut/paste", pal.lgray),
        ("Ctrl+Shift+F scope all/note+ins/note", pal.lgray),
        ("Ctrl+P     Pattern Tools + groove", pal.lgray),
        ("Ctrl+W     Pattern wrap next on/off", pal.lgray),
        ("Ctrl+H     Chord mode  +Shift = type", pal.lgray),
        ("Ctrl+A     Select whole pattern", pal.lgray),
        ("Ctrl+E     Interpolate volume/effect", pal.lgray),
        ("Ctrl+Sh+Up/Dn transpose +-1 (LOCK=step)", pal.lgray),
        ("Ctrl+Sh+PgUp/Dn transpose +-12 octave", pal.lgray),
        ("Piano low  Z S X D C V G B H N J M", pal.lgray),
        ("Piano high Q 2 W 3 E R 5 T 6 Y 7 U", pal.lgray),
        ("1 or `     Note off (edit mode)", pal.lgray),
        ("Hex digits edit inst/vol/effect", pal.lgray),
        ("VOLUME COLUMN COMMANDS", pal.yellow),
        ("V=set vol  D/U=slide  F/G=fine", pal.lgray),
        ("S/W=vibrato speed/depth  P=pan", pal.lgray),
        ("L/R=pan slide  T=tone portamento", pal.lgray),
        ("EFFECT LETTERS (e.g. 047, 448, F06)", pal.yellow),
        ("0-9 A-D F H K L P R T X  Y/Z=SID/L3", pal.lgray),
    ];
    let right_more: [(&str, Color32); 16] = [
        ("LIVE JAM & SCALE LOCK", pal.yellow),
        ("Clips are orders; each loops.", pal.lgray),
        ("Click queues; switch at boundary.", pal.lgray),
        ("Shift+click launches immediately.", pal.lgray),
        ("Enter launches; Space play/stop.", pal.lgray),
        ("Piano keys snap to scale (LOCK).", pal.lgray),
        ("", pal.black),
        ("SAMPLE EDITOR OPS", pal.yellow),
        ("Drag wave=select; loop lane=loop.", pal.lgray),
        ("Norm Reverse Crop Silence Fade Amp.", pal.lgray),
        ("Space=preview; LoopSel=sel LoopOff=off", pal.lgray),
        ("", pal.black),
        ("FILES & CLI", pal.yellow),
        ("Enter confirm; Backspace parent; Tab.", pal.lgray),
        ("CLI: render/info/demo/samplepack.", pal.lgray),
        ("Ctrl+Shift+M Arranger +S Save .ltstudio", pal.lgray),
    ];

    egui::ScrollArea::vertical()
        .id_salt("lt_ctx_manual_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.columns(2, |cols| {
                let pane_frame = |_ui: &mut egui::Ui| {
                    egui::Frame::NONE
                        .fill(mix(pal.scope_bg, pal.panel_bg, 0.25))
                        .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                        .inner_margin(egui::Margin::symmetric(8, 6))
                };
                pane_frame(&mut cols[0]).show(&mut cols[0], |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    for (s, c) in left_top {
                        if s.is_empty() {
                            ui.add_space(4.0);
                        } else {
                            let font = if c == pal.yellow {
                                font_ui_bold(mono_fs)
                            } else {
                                font_mono(mono_fs - 0.3)
                            };
                            ui.label(egui::RichText::new(s).font(font).color(c));
                        }
                    }
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(2.0);
                    for (s, c) in left_more {
                        let font = if c == pal.yellow {
                            font_ui_bold(mono_fs)
                        } else {
                            font_mono(mono_fs - 0.3)
                        };
                        ui.label(egui::RichText::new(s).font(font).color(c));
                    }
                });
                pane_frame(&mut cols[1]).show(&mut cols[1], |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    for (s, c) in right_top {
                        let font = if c == pal.yellow {
                            font_ui_bold(mono_fs)
                        } else {
                            font_mono(mono_fs - 0.3)
                        };
                        ui.label(egui::RichText::new(s).font(font).color(c));
                    }
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(2.0);
                    for (s, c) in right_more {
                        if s.is_empty() {
                            ui.add_space(4.0);
                        } else {
                            let font = if c == pal.yellow {
                                font_ui_bold(mono_fs)
                            } else {
                                font_mono(mono_fs - 0.3)
                            };
                            ui.label(egui::RichText::new(s).font(font).color(c));
                        }
                    }
                });
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn draw_overview_map(
    ui: &mut egui::Ui,
    state: &ContextHelpState,
    theme: crate::ui::theme::Theme,
    pal: &Palette,
    sc: f32,
    fs: f32,
    mono_fs: f32,
    act: &mut Option<Action>,
) {
    let page = context_help::topic(state.target);
    let total_w = ui.available_width();
    let left_w = (total_w * 0.48).round().max(320.0 * sc);
    let right_w = (total_w - left_w - 14.0).max(240.0 * sc);
    let avail_h = ui.available_height();

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;

        // ---- Left column: interactive visual Screen Map + Key Shortcuts ----
        ui.allocate_ui_with_layout(Vec2::new(left_w, avail_h), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("SCREEN MAP").font(font_ui_bold(fs)).color(pal.yellow));
                ui.label(egui::RichText::new("- click pins/rows for detail ->").font(font_ui(fs - 1.0)).color(pal.text_muted()));
            });
            let map_h = if page.blocks.len() <= 4 {
                (avail_h * 0.48).clamp(112.0 * sc, 152.0 * sc)
            } else {
                (avail_h * 0.52).clamp(160.0 * sc, 240.0 * sc)
            };
            let (map_rect, _) = ui.allocate_exact_size(Vec2::new(left_w, map_h), Sense::hover());
            let mp = ui.painter();
            mp.rect_filled(map_rect, 0.0, pal.scope_bg);
            mp.rect_stroke(map_rect, 0.0, Stroke::new(1.0_f32, pal.panel_line), egui::StrokeKind::Inside);

            // Normalize block Y extents inside padded map_rect so schematics
            // never leave a dead black strip at the bottom (e.g. Confirm stops at 0.90).
            let inner_map = map_rect.shrink(4.0);
            let max_by = page
                .blocks
                .iter()
                .map(|b| b.y + b.h)
                .fold(0.0_f32, f32::max)
                .clamp(0.5, 1.0);
            let y_scale = 1.0 / max_by;

            for (idx, block) in page.blocks.iter().enumerate() {
                let bx = inner_map.min.x + block.x * inner_map.width();
                let by = inner_map.min.y + block.y * y_scale * inner_map.height();
                let bw = (block.w * inner_map.width()).max(18.0).min(inner_map.max.x - bx);
                let bh = (block.h * y_scale * inner_map.height()).max(14.0).min(inner_map.max.y - by);
                let br = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(bw, bh));
                let resp = ui.interact(br, ui.scope_id().with(("ctx_map_blk", std::mem::discriminant(&state.target), idx)), Sense::click());
                let (fill, border, text_col) = tone_colors(theme, block.tone);
                let draw_fill = if resp.hovered() { mix(fill, pal.white, 0.14) } else { fill };
                let draw_border = if resp.hovered() { pal.yellow } else { border };
                let p = ui.painter();
                p.rect_filled(br, 0.0, draw_fill);
                p.rect_stroke(br, 0.0, Stroke::new(1.0_f32, draw_border), egui::StrokeKind::Inside);

                let badge_w = (18.0 * sc).round();
                let badge_h = (15.0 * sc).round().min((bh - 4.0).max(11.0));
                let pin_r = Rect::from_min_size(
                    Pos2::new(br.min.x + 3.0, br.min.y + ((br.height() - badge_h) * 0.5).max(0.0)),
                    Vec2::new(badge_w, badge_h),
                );
                p.rect_filled(pin_r, 0.0, pal.yellow);
                p.rect_stroke(pin_r, 0.0, Stroke::new(1.0_f32, pal.white), egui::StrokeKind::Inside);
                p.text(pin_r.center(), Align2::CENTER_CENTER, format!("{}", idx + 1), font_mono((mono_fs - 0.8).max(8.0)), pal.black);

                let tx = pin_r.max.x + 5.0;
                if br.max.x - tx > 20.0 {
                    p.with_clip_rect(Rect::from_min_max(Pos2::new(tx, br.min.y), Pos2::new(br.max.x - 2.0, br.max.y))).text(
                        Pos2::new(tx, br.center().y),
                        Align2::LEFT_CENTER,
                        block.label,
                        font_mono((mono_fs - 0.7).max(8.0)),
                        if resp.hovered() { pal.yellow } else { text_col },
                    );
                }
                if resp.clicked() {
                    *act = Some(Action::ContextHelpItem(idx));
                }
            }

            ui.add_space(6.0);
            ui.separator();
            ui.label(egui::RichText::new("KEY SHORTCUTS").font(font_ui_bold(fs - 0.5)).color(pal.yellow));
            let key_w = (124.0 * sc).round();
            let row_h = (17.5 * sc).round();
            for key in page.keys.iter().take(9) {
                let (kr, _) = ui.allocate_exact_size(Vec2::new(left_w, row_h), Sense::hover());
                let kp = ui.painter();
                draw_key_badge(kp, Pos2::new(kr.min.x, kr.min.y + 1.0), key_w, row_h - 2.0, key.keys, pal, (mono_fs - 0.5).max(8.0));
                kp.with_clip_rect(Rect::from_min_max(Pos2::new(kr.min.x + key_w + 6.0, kr.min.y), kr.max)).text(
                    Pos2::new(kr.min.x + key_w + 8.0, kr.center().y),
                    Align2::LEFT_CENTER,
                    key.desc,
                    font_ui((fs - 0.8).max(8.5)),
                    pal.lgray,
                );
            }
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Left/Right or wheel: switch topics. Click a pin/row or press 1-9 for details.")
                    .font(font_ui((fs - 1.5).max(8.0)))
                    .color(pal.text_muted()),
            );
        });

        // ---- Right column: tagline, summary, clickable numbered legend ----
        ui.allocate_ui_with_layout(Vec2::new(right_w, avail_h), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.label(egui::RichText::new(page.tagline).font(font_ui_bold(fs + 0.5)).color(pal.yellow));
            ui.label(egui::RichText::new(page.summary).font(font_ui(fs - 0.5)).color(pal.white));
            ui.add_space(4.0);
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("lt_ctx_legend_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (idx, item) in page.items.iter().enumerate() {
                        let resp = egui::Frame::NONE
                            .fill(if idx % 2 == 0 { mix(pal.panel_bg, pal.panel_bg2, 0.35) } else { pal.panel_bg })
                            .inner_margin(egui::Margin::symmetric(4, 4))
                            .show(ui, |ui| {
                                ui.set_width(right_w - 16.0);
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.horizontal(|ui| {
                                    let (pr, _) = ui.allocate_exact_size(Vec2::new(18.0 * sc, 15.0 * sc), Sense::hover());
                                    let pp = ui.painter();
                                    pp.rect_filled(pr, 0.0, pal.yellow);
                                    pp.rect_stroke(pr, 0.0, Stroke::new(1.0_f32, pal.white), egui::StrokeKind::Inside);
                                    pp.text(pr.center(), Align2::CENTER_CENTER, format!("{}", idx + 1), font_mono((mono_fs - 0.8).max(8.0)), pal.black);
                                    ui.label(egui::RichText::new(item.title).font(font_ui_bold(fs - 0.2)).color(pal.lcyan));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(egui::RichText::new(">").font(font_mono(fs - 0.5)).color(pal.lblue));
                                    });
                                });
                                ui.label(egui::RichText::new(item.text).font(font_ui(fs - 0.8)).color(pal.lgray));
                            })
                            .response;
                        let click = ui.interact(resp.rect, ui.scope_id().with(("ctx_leg_row", std::mem::discriminant(&state.target), idx)), Sense::click());
                        if click.hovered() {
                            ui.painter().rect_stroke(resp.rect, 0.0, Stroke::new(1.0_f32, pal.yellow), egui::StrokeKind::Inside);
                        }
                        if click.clicked() {
                            *act = Some(Action::ContextHelpItem(idx));
                        }
                    }
                });
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_detail_view(
    ui: &mut egui::Ui,
    state: &ContextHelpState,
    item_idx: usize,
    pal: &Palette,
    sc: f32,
    fs: f32,
    mono_fs: f32,
    act: &mut Option<Action>,
) {
    let page = context_help::topic(state.target);
    let Some(item) = page.items.get(item_idx) else {
        return;
    };
    let detail = context_help::details(state.target).get(item_idx);
    let total_w = ui.available_width();
    let left_w = (total_w * 0.65).round().max(360.0 * sc);
    let right_w = (total_w - left_w - 14.0).max(200.0 * sc);
    let avail_h = ui.available_height();

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;

        // ---- Left column: article ----
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, avail_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("lt_ctx_detail_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        let from_tab = if state.origin_topic == state.target {
                            String::new()
                        } else {
                            format!(
                                "  |  TAB: {}",
                                context_help::topic(state.origin_topic).title
                            )
                        };
                        ui.label(
                            egui::RichText::new(format!(
                                "{}  >  {}{from_tab}",
                                page.title, item.title
                            ))
                            .font(font_ui_bold(fs - 0.5))
                            .color(pal.text_muted()),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(item.title)
                                .font(font_ui_bold(fs + 6.0))
                                .color(pal.yellow),
                        );
                        ui.separator();
                        ui.label(
                            egui::RichText::new(item.text)
                                .font(font_ui(fs))
                                .color(pal.white),
                        );
                        ui.add_space(8.0);

                        if let Some(det) = detail {
                            ui.label(
                                egui::RichText::new("DEEP DIVE")
                                    .font(font_ui_bold(fs - 0.2))
                                    .color(pal.yellow),
                            );
                            ui.label(
                                egui::RichText::new(det.body)
                                    .font(font_ui(fs - 0.2))
                                    .color(pal.lgray),
                            );
                            if !det.steps.is_empty() {
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new("HOW TO USE")
                                        .font(font_ui_bold(fs - 0.2))
                                        .color(pal.yellow),
                                );
                                for (si, step) in det.steps.iter().enumerate() {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!("{}.", si + 1))
                                                .font(font_mono(fs - 0.2))
                                                .color(pal.yellow),
                                        );
                                        ui.label(
                                            egui::RichText::new(*step)
                                                .font(font_ui(fs - 0.2))
                                                .color(pal.white),
                                        );
                                    });
                                }
                            }
                            if !det.tip.is_empty() {
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new("TIP")
                                        .font(font_ui_bold(fs - 0.2))
                                        .color(pal.yellow),
                                );
                                ui.label(
                                    egui::RichText::new(det.tip)
                                        .font(font_ui(fs - 0.2))
                                        .color(pal.lcyan),
                                );
                            }
                        } else {
                            let about = if state.target.is_dialog() {
                                "ABOUT THIS DIALOG"
                            } else {
                                "ABOUT THIS SCREEN"
                            };
                            ui.label(
                                egui::RichText::new(about)
                                    .font(font_ui_bold(fs - 0.2))
                                    .color(pal.yellow),
                            );
                            ui.label(
                                egui::RichText::new(page.summary)
                                    .font(font_ui(fs - 0.2))
                                    .color(pal.lgray),
                            );
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new(
                                    "Use the related areas and shortcuts on the right to explore.",
                                )
                                .font(font_ui(fs - 0.5))
                                .color(pal.text_muted()),
                            );
                        }
                    });
            },
        );

        // ---- Right column: RELATED AREAS sidebar + up to 9 contextual SHORTCUTS ----
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, avail_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("lt_ctx_related_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.label(
                            egui::RichText::new("RELATED AREAS")
                                .font(font_ui_bold(fs - 0.5))
                                .color(pal.yellow),
                        );
                        ui.add_space(2.0);
                        let row_h = (19.0 * sc).round();
                        for (idx, entry) in page.items.iter().enumerate() {
                            let active = idx == item_idx;
                            let (rr, resp) = ui.allocate_exact_size(
                                Vec2::new(right_w - 8.0, row_h),
                                Sense::click(),
                            );
                            let p = ui.painter();
                            let bg = if active {
                                pal.select_bg
                            } else if resp.hovered() {
                                pal.btn_bg_hover
                            } else {
                                mix(pal.scope_bg, pal.panel_bg, 0.25)
                            };
                            p.rect_filled(rr, 0.0, bg);
                            p.rect_stroke(
                                rr,
                                0.0,
                                Stroke::new(
                                    1.0_f32,
                                    if active || resp.hovered() {
                                        pal.yellow
                                    } else {
                                        pal.panel_line_dim
                                    },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            let br = Rect::from_min_size(
                                Pos2::new(rr.min.x + 3.0, rr.min.y + 3.0),
                                Vec2::new(16.0 * sc, row_h - 6.0),
                            );
                            p.rect_filled(
                                br,
                                0.0,
                                if active {
                                    pal.yellow
                                } else {
                                    mix(pal.panel_bg, pal.blue, 0.35)
                                },
                            );
                            p.rect_stroke(
                                br,
                                0.0,
                                Stroke::new(
                                    1.0_f32,
                                    if active { pal.white } else { pal.panel_line },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            p.text(
                                br.center(),
                                Align2::CENTER_CENTER,
                                format!("{}", idx + 1),
                                font_mono((mono_fs - 0.8).max(8.0)),
                                if active { pal.black } else { pal.lgray },
                            );
                            p.with_clip_rect(Rect::from_min_max(
                                Pos2::new(br.max.x + 4.0, rr.min.y),
                                Pos2::new(rr.max.x - 2.0, rr.max.y),
                            ))
                            .text(
                                Pos2::new(br.max.x + 5.0, rr.center().y),
                                Align2::LEFT_CENTER,
                                entry.title,
                                font_ui((fs - 0.8).max(8.5)),
                                if active { pal.yellow } else { pal.lcyan },
                            );
                            if resp.clicked() {
                                *act = Some(Action::ContextHelpItem(idx));
                            }
                            ui.add_space(2.0);
                        }
                        if !page.keys.is_empty() {
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(
                                egui::RichText::new("SHORTCUTS")
                                    .font(font_ui_bold(fs - 0.5))
                                    .color(pal.yellow),
                            );
                            ui.add_space(2.0);
                            for key in page.keys.iter().take(9) {
                                let (kr, _) = ui.allocate_exact_size(
                                    Vec2::new(right_w - 8.0, (14.5 * sc).round()),
                                    Sense::hover(),
                                );
                                draw_key_badge(
                                    ui.painter(),
                                    kr.min,
                                    (right_w - 12.0).min(132.0 * sc),
                                    kr.height(),
                                    key.keys,
                                    pal,
                                    (mono_fs - 0.5).max(8.0),
                                );
                                ui.label(
                                    egui::RichText::new(key.desc)
                                        .font(font_ui((fs - 1.2).max(8.0)))
                                        .color(pal.lgray),
                                );
                                ui.add_space(2.0);
                            }
                        }
                    });
            },
        );
    });
}

// ── Fit Song to Scale modal (non-blocking trigger from toolbar/dropdown) ────

const FIT_BASELINE_ID: &str = "lt_fit_scale_baseline";
const FIT_STATE_ID: &str = "lt_fit_scale_state";

#[derive(Clone, Debug)]
pub struct FitScaleState {
    pub from_root: u8,
    pub from_scale_idx: usize,
    pub mode: crate::model::FitScaleMode,
    pub current_pat_only: bool,
    pub skip_channels: Vec<bool>,
}

/// Returns `Some((from_root, from_scale_idx))` when the current song root or scale
/// differs from the last applied baseline (without interrupting browsing).
pub fn scale_fit_pending(
    ctx: &egui::Context,
    module: &crate::model::Module,
) -> Option<(u8, usize)> {
    let cur = (module.scale_root_pc(), module.scale_idx());
    let id = egui::Id::unique(FIT_BASELINE_ID);
    let base = ctx.data(|d| d.get_temp::<(u8, usize)>(id));
    match base {
        None => {
            ctx.data_mut(|d| d.insert_temp(id, cur));
            None
        }
        Some(prev) if prev != cur => Some(prev),
        Some(_) => None,
    }
}

/// Open the Fit Song to Scale dialog using smart drum/slice skip defaults.
pub fn open_fit_scale_dialog(ctx: &egui::Context, module: &crate::model::Module) {
    let cur = (module.scale_root_pc(), module.scale_idx());
    let (from_root, from_scale_idx) = ctx
        .data(|d| d.get_temp::<(u8, usize)>(egui::Id::unique(FIT_BASELINE_ID)))
        .unwrap_or(cur);
    let root_changed = from_root != cur.0;
    let scale_changed = from_scale_idx != cur.1;
    let mode = match (root_changed, scale_changed) {
        (true, false) => crate::model::FitScaleMode::Transpose,
        (false, true) => crate::model::FitScaleMode::Snap,
        _ => crate::model::FitScaleMode::TransposeAndSnap,
    };
    let ch_count = module.channels.max(1);
    let skip_channels: Vec<bool> = (0..ch_count)
        .map(|ch| crate::model::is_likely_drum_channel(module, ch))
        .collect();
    ctx.data_mut(|d| {
        d.insert_temp(
            egui::Id::unique(FIT_STATE_ID),
            FitScaleState {
                from_root,
                from_scale_idx,
                mode,
                current_pat_only: false,
                skip_channels,
            },
        );
    });
}

/// Render the Fit Song to Scale confirmation & channel-filter modal (if open).
pub fn draw_fit_scale_dialog(
    ctx: &egui::Context,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) -> bool {
    let state_id = egui::Id::unique(FIT_STATE_ID);
    let Some(mut st) = ctx.data(|d| d.get_temp::<FitScaleState>(state_id)) else {
        return false;
    };
    if app.dialog.is_some() || app.help.overlay.is_some() {
        return false;
    }

    let module = &eng.module;
    let to_root = module.scale_root_pc();
    let to_scale_idx = module.scale_idx();
    let to_mask = module.scale_mask();
    let cur_pat = app.current_pattern_index(module);
    let ch_count = module.channels.max(1);
    if st.skip_channels.len() != ch_count {
        st.skip_channels.resize(ch_count, false);
    }

    let only_pat = st.current_pat_only.then_some(cur_pat);
    let preview = crate::model::preview_fit_to_scale(
        module,
        st.from_root,
        to_root,
        to_mask,
        st.mode,
        only_pat,
        &st.skip_channels,
    );

    let fs = (10.8 * sc).clamp(9.5, 13.0);
    let mono_fs = (10.2 * sc).clamp(9.0, 12.5);
    let bh = (23.0 * sc).clamp(20.0, 27.0).round();
    let from_lbl = format!(
        "{} {}",
        crate::model::JAM_ROOT_NAMES[st.from_root as usize],
        module.scale_short_at(st.from_scale_idx)
    );
    let to_lbl = format!(
        "{} {}",
        crate::model::JAM_ROOT_NAMES[to_root as usize],
        module.scale_short()
    );
    let delta_txt = format!("{:+} st", preview.delta_semitones);

    let mut apply_now = false;
    let mut close_now = false;
    let mut dirty = false;

    let (closed, _) = show_modal_frame(
        ctx,
        "lt_dlg_fit_scale",
        "FIT SONG TO SCALE",
        Vec2::new(540.0 * sc, 0.0),
        pal,
        sc,
        true,
        false,
        |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;

            // Header badge: FROM -> TO (shortest signed interval)
            egui::Frame::NONE
                .fill(pal.scope_bg)
                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("FROM")
                                .font(font_mono((mono_fs - 1.5).max(8.0)))
                                .color(pal.dgray),
                        );
                        ui.label(
                            egui::RichText::new(&from_lbl)
                                .font(font_mono(mono_fs))
                                .color(pal.lgray),
                        );
                        ui.label(
                            egui::RichText::new("→")
                                .font(font_mono(mono_fs))
                                .color(pal.yellow),
                        );
                        ui.label(
                            egui::RichText::new("TO")
                                .font(font_mono((mono_fs - 1.5).max(8.0)))
                                .color(pal.dgray),
                        );
                        ui.label(
                            egui::RichText::new(&to_lbl)
                                .font(font_mono(mono_fs))
                                .color(pal.lcyan),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(&delta_txt)
                                    .font(font_mono(mono_fs))
                                    .color(pal.yellow),
                            );
                        });
                    });
                });

            // Mode selector
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.label(
                    egui::RichText::new("MODE ")
                        .font(font_mono((mono_fs - 1.5).max(8.0)))
                        .color(pal.dgray),
                );
                for (lbl, m) in [
                    (
                        format!("TRANSPOSE ({delta_txt})"),
                        crate::model::FitScaleMode::Transpose,
                    ),
                    ("SNAP SCALE".to_string(), crate::model::FitScaleMode::Snap),
                    (
                        "BOTH (SHIFT + SNAP)".to_string(),
                        crate::model::FitScaleMode::TransposeAndSnap,
                    ),
                ] {
                    let active = st.mode == m;
                    if bevel_button(
                        ui,
                        &lbl,
                        pal,
                        active,
                        Some(if active { pal.yellow } else { pal.lgray }),
                        if active {
                            Some(mix(pal.scope_bg, pal.yellow, 0.18))
                        } else {
                            None
                        },
                        Vec2::new(0.0, bh),
                        fs - 0.6,
                    )
                    .clicked()
                    {
                        st.mode = m;
                        dirty = true;
                    }
                }
            });

            // Scope selector
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    egui::RichText::new("SCOPE")
                        .font(font_mono((mono_fs - 1.5).max(8.0)))
                        .color(pal.dgray),
                );
                for (lbl, only_cur) in [
                    ("WHOLE SONG", false),
                    (&format!("CURRENT PAT (P{cur_pat:02X})"), true),
                ] {
                    let active = st.current_pat_only == only_cur;
                    if bevel_button(
                        ui,
                        lbl,
                        pal,
                        active,
                        Some(if active { pal.lcyan } else { pal.lgray }),
                        if active {
                            Some(mix(pal.scope_bg, pal.lcyan, 0.18))
                        } else {
                            None
                        },
                        Vec2::new(0.0, bh),
                        fs - 0.6,
                    )
                    .clicked()
                    {
                        st.current_pat_only = only_cur;
                        dirty = true;
                    }
                }
            });

            // Per-channel include/skip toggle strip
            ui.label(
                egui::RichText::new(
                    "CHANNELS  (green = fit · red = skip drum/fx — click to toggle)",
                )
                .font(font_ui((fs - 1.4).max(8.0)))
                .color(pal.dgray),
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(3.0, 3.0);
                for ch in 0..ch_count {
                    let skip = st.skip_channels[ch];
                    let fg = if skip { pal.lred } else { pal.lgreen };
                    let tint = Some(mix(pal.scope_bg, fg, if skip { 0.10 } else { 0.16 }));
                    if bevel_button(
                        ui,
                        &format!("{:02}", ch + 1),
                        pal,
                        !skip,
                        Some(fg),
                        tint,
                        Vec2::new(28.0 * sc, (20.0 * sc).round()),
                        mono_fs - 1.4,
                    )
                    .clicked()
                    {
                        st.skip_channels[ch] = !skip;
                        dirty = true;
                    }
                }
            });

            // Live preview summary bar
            egui::Frame::NONE
                .fill(mix(pal.scope_bg, pal.panel_bg2, 0.35))
                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} notes will change · {} unchanged · {} ch skipped · {} pats · 1 undo step",
                            preview.changed_notes,
                            preview.unchanged_notes,
                            preview.skipped_channels,
                            preview.touched_patterns
                        ))
                        .font(font_mono((mono_fs - 1.0).max(8.0)))
                        .color(if preview.changed_notes > 0 { pal.yellow } else { pal.dgray }),
                    );
                });

            // Action buttons
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let row_w = ui.available_width();
                let apply_w = ((row_w - 8.0) * 0.62).floor();
                let cancel_w = (row_w - apply_w - 8.0).max(84.0);
                if bevel_button(
                    ui,
                    "APPLY TO SONG",
                    pal,
                    preview.changed_notes > 0,
                    Some(if preview.changed_notes > 0 {
                        pal.yellow
                    } else {
                        pal.dgray
                    }),
                    Some(mix(
                        pal.scope_bg,
                        pal.lgreen,
                        if preview.changed_notes > 0 {
                            0.24
                        } else {
                            0.08
                        },
                    )),
                    Vec2::new(apply_w, bh + 2.0),
                    fs,
                )
                .clicked()
                    && preview.changed_notes > 0
                {
                    apply_now = true;
                }
                if bevel_button(
                    ui,
                    "CANCEL",
                    pal,
                    false,
                    Some(pal.lgray),
                    None,
                    Vec2::new(cancel_w, bh + 2.0),
                    fs,
                )
                .clicked()
                {
                    close_now = true;
                }
            });
        },
    );

    if closed || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close_now = true;
    }

    if apply_now {
        let before = eng.module.clone();
        let changed = {
            let mut e = app.lock();
            crate::model::apply_fit_to_scale(
                &mut e.module,
                st.from_root,
                to_root,
                to_mask,
                st.mode,
                only_pat,
                &st.skip_channels,
            )
        };
        if changed > 0 {
            app.record_module_undo_labeled(before, "fit song to scale");
            app.set_status(format!(
                "Fitted {changed} notes to {to_lbl} (Ctrl+Z to undo)"
            ));
        } else {
            app.set_status("No notes needed changing for this scale");
        }
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique(FIT_BASELINE_ID), (to_root, to_scale_idx));
            d.remove::<FitScaleState>(state_id);
        });
        return true;
    }

    if close_now {
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique(FIT_BASELINE_ID), (to_root, to_scale_idx));
            d.remove::<FitScaleState>(state_id);
        });
        return true;
    }

    if dirty {
        ctx.data_mut(|d| d.insert_temp(state_id, st));
    }
    dirty
}

pub(crate) const VIS_DIALOG_OPEN_ID: &str = "lt_vis_dialog_open";
pub(crate) const MANUAL_DIALOG_OPEN_ID: &str = "lt_manual_dialog_open";

/// Render the floating `VIS` (Visualizer Lab) and `MANUAL` reference dialogs
/// toggled from the top-right header bar (without switching editor tabs).
pub fn draw_vis_and_manual_dialogs(
    ctx: &egui::Context,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) -> bool {
    if app.dialog.is_some() || app.help.overlay.is_some() {
        return false;
    }
    let vis_id = egui::Id::unique(VIS_DIALOG_OPEN_ID);
    let manual_id = egui::Id::unique(MANUAL_DIALOG_OPEN_ID);
    let vis_open = ctx.data(|d| d.get_temp::<bool>(vis_id)).unwrap_or(false);
    let manual_open = ctx.data(|d| d.get_temp::<bool>(manual_id)).unwrap_or(false);
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let win = ctx.viewport_rect();
    let mut dirty = false;

    if vis_open {
        let sz = Vec2::new(
            (win.width() * 0.90).min(1280.0 * sc).max(360.0),
            (win.height() * 0.86).min(760.0 * sc).max(260.0),
        );
        let (closed, _) = show_modal_frame_ex(
            ctx,
            "lt_dlg_vis",
            "VISUALIZER LAB",
            Some("Esc closes · Space play/pause"),
            sz,
            pal,
            sc,
            true,
            false,
            Some(egui::Id::unique("lt_dlg_vis_pos")),
            |ui| {
                let (body_r, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body_r));
                dirty |= super::screens::visualizer::draw_visualizer_screen(
                    &mut child, body_r, app, eng, pal, sc,
                );
            },
        );
        if closed || esc {
            ctx.data_mut(|d| d.remove::<bool>(vis_id));
            dirty = true;
        }
    } else if manual_open {
        let sz = Vec2::new(
            (win.width() * 0.86).min(1120.0 * sc).max(360.0),
            (win.height() * 0.84).min(700.0 * sc).max(260.0),
        );
        let (closed, _) = show_modal_frame_ex(
            ctx,
            "lt_dlg_manual",
            "MANUAL — KEYBOARD & MOUSE REFERENCE",
            Some("Esc closes"),
            sz,
            pal,
            sc,
            true,
            false,
            Some(egui::Id::unique("lt_dlg_manual_pos")),
            |ui| {
                let (body_r, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body_r));
                super::screens::help::draw_help_body(&mut child, body_r, pal, sc);
            },
        );
        if closed || esc {
            ctx.data_mut(|d| d.remove::<bool>(manual_id));
            dirty = true;
        }
    }
    dirty
}
