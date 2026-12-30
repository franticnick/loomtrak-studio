//! Native real-resolution GRID screen (`F4 GRID`).
//!
//! Covers all three GRID views:
//! - Setup picker (existing GRIDs, audio record/slice, groups, LOOM3, SID & drum kits)
//! - Vertical 16-step page sequencer (normal + multi-page Loom3 overview, drag paint,
//!   block selection, clipboard paste, per-instrument colors, V1..V8 velocity bars,
//!   FX & Acid A/S badges)
//! - Horizontal LOOM3 Acid 303-style sequencer with live vector rotary knobs

use std::time::{Duration, Instant};

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::drumsynth::KITS;
use crate::engine::{Engine, PlayMode};
use crate::grid as grid_dom;
use crate::model::{
    effect_to_char, note_to_string, scale_notes_in_two_octaves_mask, GridDevice, Instrument,
    Module, DEFAULT_ROWS, JAM_ROOT_NAMES, MAX_CHANNELS, NOTE_OFF,
};
use crate::sample_edit::MIN_SLICE_FRAMES;
use crate::synth::SoundParam;
use crate::ui::app::{wrap_text, Action, App, GridSelection};
use crate::ui::fx_assist;
use crate::ui::grid_icons::GridIcon;
use crate::ui::layout::{
    grid_mp_page_window, grid_note_popup_note_rect, grid_palette_popup_item_rect, ScaleMenuAnchor,
    GRID_MP_VISIBLE_PAGES,
};

use crate::ui_gpu::theme::{font_mono, font_ui, font_ui_bold, mapped, mix, snap_px, Palette};
use crate::ui_gpu::widgets::{
    bevel_button, draw_grid_icon, draw_led_slit, mono_box, panel_frame, popup_backdrop, popup_menu,
    rotary_knob_ex, scroll_wheel_steps,
};

const PALETTE_POS_ID: &str = "lt_grid_palette_pos";
const NOTE_BTN_RECT_ID: &str = "lt_grid_note_btn_rect";
const PENDING_TOGGLE_ID: &str = "lt_grid_pending_toggle";
const DRAG_SEL_ID: &str = "lt_grid_drag_sel";
const DBL_CLICK_WINDOW: Duration = Duration::from_millis(240);

fn take_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn hsv_to_color32(h: f32, s: f32, v: f32) -> Color32 {
    let c = v * s;
    let h6 = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - ((h6 % 2.0) - 1.0).abs());
    let (r, g, b) = match h6 as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    Color32::from_rgb(
        ((r + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((g + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((b + m).clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn grid_instrument_color(instrument: u8) -> Color32 {
    if instrument == 0 {
        return Color32::from_rgb(0x9A, 0xA8, 0xB8);
    }
    let hue = ((instrument as f32 - 1.0) * 137.508) % 360.0;
    hsv_to_color32(hue, 0.68, 0.96)
}

fn instrument_display_name(ins: &Instrument) -> &str {
    if !ins.name.is_empty() {
        ins.name.as_str()
    } else if let Some(s) = ins.samples.iter().find(|s| !s.name.is_empty()) {
        s.name.as_str()
    } else if ins.has_samples() {
        "(unnamed)"
    } else {
        "--"
    }
}

fn grid_palette_name(module: &Module, grid: &GridDevice, instrument: u8) -> String {
    let full = module
        .instruments
        .get((instrument.saturating_sub(1)) as usize)
        .map(instrument_display_name)
        .unwrap_or("--");
    let prefix = format!("{} ", grid.name);
    if full.len() > prefix.len() && full.starts_with(&prefix) {
        full[prefix.len()..].to_string()
    } else {
        full.to_string()
    }
}

fn grid_fx_code(effect: u8, param: u8) -> String {
    format!("{}{:02X}", effect_to_char(effect), param)
}

pub fn draw_grid_screen(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) -> bool {
    let header_h = (18.0 * sc).round();
    let inner = panel_frame(ui, rect, "GRID", pal.yellow, pal, header_h);
    let module = &eng.module;
    let mut dirty = if app.grid_setup_visible(module) {
        draw_grid_setup(ui, inner, app, module, pal, sc)
    } else if app.grid_acid_view_active(module) {
        draw_grid_acid(ui, inner, app, eng, module, pal, sc)
    } else {
        draw_grid_editor(ui, inner, app, eng, module, pal, sc)
    };
    dirty |= draw_grid_palette_popup(ui.ctx(), app, module, pal, sc);
    dirty |= draw_grid_note_picker_popup(ui.ctx(), app, module, pal, sc);
    dirty
}

fn draw_grid_palette_popup(
    ctx: &egui::Context,
    app: &mut App,
    module: &Module,
    pal: &Palette,
    sc: f32,
) -> bool {
    let Some(popup) = app.grid_palette_popup else {
        return false;
    };
    let Some(grid) = module
        .grids
        .get(app.grid_index.min(module.grids.len().saturating_sub(1)))
    else {
        return false;
    };
    let palette = grid_dom::grid_palette_instruments(module, grid);
    if palette.is_empty() {
        return false;
    }
    let mut act: Option<Action> = None;
    let mut picked_palette: Option<u8> = None;
    let mut hovered_idx: Option<usize> = None;
    let sel_col = app.grid_col.min(grid.columns.len().saturating_sub(1));
    let active = grid_dom::resolve_paint_instrument(module, grid, app.grid_paint, sel_col)
        .unwrap_or(palette[0]);
    let off_selected = app.grid_paint_note == Some(NOTE_OFF);
    let title = if off_selected {
        "SOUND PALETTE  OFF KEY-OFF".to_string()
    } else {
        let active_name = grid_palette_name(module, grid, active);
        format!(
            "SOUND PALETTE  {active:02X} {}",
            take_chars(&active_name, 10)
        )
    };
    let win = ctx.screen_rect();
    if popup_backdrop(ctx, "lt_grid_palette_backdrop") {
        app.grid_close_palette_popup();
        return true;
    }
    let w = (292.0 * sc).round();
    let total = palette.len() + 1;
    let tile_h = (22.0 * sc).round();
    let est_h = (28.0 * sc + total.div_ceil(2) as f32 * (tile_h + 4.0)).round();
    let raw_pos = ctx
        .data(|d| d.get_temp::<Pos2>(egui::Id::new(PALETTE_POS_ID)))
        .unwrap_or_else(|| Pos2::new(popup.x as f32, popup.y as f32));
    let pos = Pos2::new(
        (raw_pos.x + 8.0).clamp(win.min.x + 8.0, (win.max.x - w - 8.0).max(win.min.x + 8.0)),
        (raw_pos.y + 8.0).clamp(
            win.min.y + 24.0,
            (win.max.y - est_h - 8.0).max(win.min.y + 24.0),
        ),
    );
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let tile_w = ((w - 14.0) * 0.5).floor();
    popup_menu(
        ctx,
        "lt_grid_palette_popup",
        pos,
        w,
        &title,
        None,
        pal,
        sc,
        |ui| {
            ui.add_space(2.0);
            for row in 0..total.div_ceil(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for col in 0..2 {
                        let i = row * 2 + col;
                        if i >= total {
                            break;
                        }
                        let (tr, resp) =
                            ui.allocate_exact_size(Vec2::new(tile_w, tile_h), Sense::click());
                        if resp.hovered() {
                            hovered_idx = Some(i);
                        }
                        let p = ui.painter();
                        if i < palette.len() {
                            let ins = palette[i];
                            let is_active = !off_selected && ins == active;
                            let bg = if resp.hovered() {
                                pal.btn_bg_hover
                            } else if is_active {
                                pal.select_bg
                            } else {
                                pal.panel_bg
                            };
                            p.rect_filled(tr, 0.0, bg);
                            p.rect_stroke(
                                tr,
                                0.0,
                                Stroke::new(
                                    1.0_f32,
                                    if resp.hovered() {
                                        pal.white
                                    } else if is_active {
                                        pal.yellow
                                    } else {
                                        pal.panel_line_dim
                                    },
                                ),
                            );
                            p.rect_filled(
                                Rect::from_min_size(
                                    Pos2::new(tr.min.x + 4.0, tr.center().y - 5.0),
                                    Vec2::splat(10.0),
                                ),
                                0.0,
                                grid_instrument_color(ins),
                            );
                            let name = grid_palette_name(module, grid, ins);
                            let short = take_chars(&name, 12);
                            p.text(
                                Pos2::new(tr.min.x + 18.0, tr.center().y),
                                Align2::LEFT_CENTER,
                                format!("{ins:02X} {short}"),
                                font_mono(fs - 0.5),
                                if resp.hovered() {
                                    pal.white
                                } else if is_active {
                                    pal.yellow
                                } else {
                                    pal.lgray
                                },
                            );
                            if resp.clicked() {
                                picked_palette = Some(ins);
                            }
                        } else {
                            p.rect_filled(
                                tr,
                                0.0,
                                if resp.hovered() {
                                    mix(pal.scope_bg, pal.red, 0.4)
                                } else if off_selected {
                                    mix(pal.scope_bg, pal.red, 0.3)
                                } else {
                                    mix(pal.scope_bg, pal.red, 0.14)
                                },
                            );
                            p.rect_stroke(
                                tr,
                                0.0,
                                Stroke::new(
                                    1.0_f32,
                                    if resp.hovered() {
                                        pal.white
                                    } else if off_selected {
                                        pal.yellow
                                    } else {
                                        pal.lred
                                    },
                                ),
                            );
                            p.text(
                                tr.center(),
                                Align2::CENTER_CENTER,
                                "OFF key-off",
                                font_mono(fs - 0.5),
                                if resp.hovered() { pal.white } else { pal.lred },
                            );
                            if resp.clicked() {
                                act = Some(Action::GridPaletteOff);
                            }
                        }
                    }
                });
                ui.add_space(2.0);
            }
        },
    );

    if let Some(ins) = picked_palette {
        app.grid_close_palette_popup();
        app.grid_choose_palette(ins, false);
        return true;
    }
    if let Some(a) = act {
        app.execute_action(a);
        return true;
    }
    // Drive classic hover audition using synthesized classic popup coords.
    let (hx, hy) = if let Some(i) = hovered_idx {
        let (ix, iy, _, _) = grid_palette_popup_item_rect(popup.x, popup.y, i);
        (ix + 2, iy + 2)
    } else {
        (popup.x - 10, popup.y - 10)
    };
    app.update_grid_palette_popup_hover(hx, hy);
    false
}

fn draw_grid_note_picker_popup(
    ctx: &egui::Context,
    app: &mut App,
    module: &Module,
    pal: &Palette,
    sc: f32,
) -> bool {
    let Some(popup) = app.grid_note_picker else {
        return false;
    };
    let Some(grid) = module
        .grids
        .get(app.grid_index.min(module.grids.len().saturating_sub(1)))
    else {
        return false;
    };
    let scale_mask = module.scale_mask_at(grid.scale_idx());
    let scale_name = module.scale_name_at(grid.scale_idx());
    let notes = scale_notes_in_two_octaves_mask(grid.scale_root_pc(), scale_mask, popup.octave);
    if notes.is_empty() {
        return false;
    }
    let mut act: Option<Action> = None;
    let mut hovered_note_idx: Option<usize> = None;
    let mut close_clicked = false;
    let sel_col = app.grid_col.min(grid.columns.len().saturating_sub(1));
    let root_name = JAM_ROOT_NAMES[grid.scale_root_pc() as usize];
    let scale_open = popup.scale_menu_open
        || (app.jam_scale_menu_open && app.scale_menu_anchor == Some(ScaleMenuAnchor::Grid));
    let win = ctx.screen_rect();
    // Avoid backdrop fighting when the global Scale menu opens from inside Note Picker.
    if !scale_open && popup_backdrop(ctx, "lt_grid_note_picker_backdrop") {
        app.grid_close_note_picker();
        return true;
    }
    let w = (332.0 * sc).round();
    let cols = 6usize;
    let cell_h = (22.0 * sc).round();
    let est_h = (92.0 * sc + notes.len().div_ceil(cols) as f32 * (cell_h + 3.0)).round();
    let pos =
        if let Some(btn_rect) = ctx.data(|d| d.get_temp::<Rect>(egui::Id::new(NOTE_BTN_RECT_ID))) {
            Pos2::new(
                (btn_rect.center().x - w * 0.5)
                    .clamp(win.min.x + 8.0, (win.max.x - w - 8.0).max(win.min.x + 8.0)),
                (btn_rect.max.y + 4.0).clamp(
                    win.min.y + 24.0,
                    (win.max.y - est_h - 8.0).max(win.min.y + 24.0),
                ),
            )
        } else {
            Pos2::new(
                (popup.x as f32).clamp(win.min.x + 8.0, (win.max.x - w - 8.0).max(win.min.x + 8.0)),
                (popup.y as f32).clamp(
                    win.min.y + 24.0,
                    (win.max.y - est_h - 8.0).max(win.min.y + 24.0),
                ),
            )
        };
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let bh = (19.0 * sc).round();
    popup_menu(
        ctx,
        "lt_grid_note_picker",
        pos,
        w,
        &format!("NOTE & SCALE  {root_name} {scale_name}"),
        None,
        pal,
        sc,
        |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.label(
                    egui::RichText::new("ROOT")
                        .font(font_ui_bold(fs - 0.5))
                        .color(pal.lblue),
                );
                if bevel_button(
                    ui,
                    "<",
                    pal,
                    false,
                    None,
                    None,
                    Vec2::new(18.0 * sc, bh),
                    fs,
                )
                .clicked()
                {
                    act = Some(Action::GridNoteRootStep(-1));
                }
                let (rv, _) = ui.allocate_exact_size(Vec2::new(28.0 * sc, bh), Sense::hover());
                mono_box(ui.painter(), rv, root_name, pal.yellow, pal, fs);
                if bevel_button(
                    ui,
                    ">",
                    pal,
                    false,
                    None,
                    None,
                    Vec2::new(18.0 * sc, bh),
                    fs,
                )
                .clicked()
                {
                    act = Some(Action::GridNoteRootStep(1));
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("SCALE")
                        .font(font_ui_bold(fs - 0.5))
                        .color(pal.lblue),
                );
                if bevel_button(
                    ui,
                    "<",
                    pal,
                    false,
                    None,
                    None,
                    Vec2::new(18.0 * sc, bh),
                    fs,
                )
                .clicked()
                {
                    act = Some(Action::GridNoteScaleStep(-1));
                }
                let short_s = take_chars(&scale_name, 12);
                let scale_resp = bevel_button(
                    ui,
                    &format!("{short_s} {}", if scale_open { "^" } else { "v" }),
                    pal,
                    scale_open,
                    Some(pal.yellow),
                    None,
                    Vec2::new(98.0 * sc, bh),
                    fs - 0.5,
                );
                ui.ctx().data_mut(|d| {
                    d.insert_temp(
                        egui::Id::new(("lt_anchor_rect", "scale_grid")),
                        scale_resp.rect,
                    );
                });
                if scale_resp.clicked() {
                    act = Some(Action::GridNoteScaleMenu);
                }
                if bevel_button(
                    ui,
                    ">",
                    pal,
                    false,
                    None,
                    None,
                    Vec2::new(18.0 * sc, bh),
                    fs,
                )
                .clicked()
                {
                    act = Some(Action::GridNoteScaleStep(1));
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.label(
                    egui::RichText::new("OCT")
                        .font(font_ui_bold(fs - 0.5))
                        .color(pal.lblue),
                );
                if bevel_button(
                    ui,
                    "<",
                    pal,
                    false,
                    None,
                    None,
                    Vec2::new(18.0 * sc, bh),
                    fs,
                )
                .clicked()
                {
                    act = Some(Action::GridNoteOctStep(-1));
                }
                let (ov, _) = ui.allocate_exact_size(Vec2::new(26.0 * sc, bh), Sense::hover());
                mono_box(
                    ui.painter(),
                    ov,
                    &format!("{}", popup.octave),
                    pal.yellow,
                    pal,
                    fs,
                );
                if bevel_button(
                    ui,
                    ">",
                    pal,
                    false,
                    None,
                    None,
                    Vec2::new(18.0 * sc, bh),
                    fs,
                )
                .clicked()
                {
                    act = Some(Action::GridNoteOctStep(1));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "AUTO",
                        pal,
                        app.grid_paint_note.is_none(),
                        Some(pal.lcyan),
                        None,
                        Vec2::new(46.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        act = Some(Action::GridNoteAuto);
                    }
                    if bevel_button(
                        ui,
                        "OFF",
                        pal,
                        app.grid_paint_note == Some(NOTE_OFF),
                        Some(pal.lred),
                        None,
                        Vec2::new(40.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        act = Some(Action::GridNoteSelect(NOTE_OFF));
                    }
                    if bevel_button(
                        ui,
                        "X",
                        pal,
                        false,
                        Some(pal.lgray),
                        None,
                        Vec2::new(24.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        close_clicked = true;
                    }
                });
            });

            let selected_note = app
                .grid_paint_note
                .filter(|n| (1..=96).contains(n))
                .map(|n| module.grid_snap_note(grid, n));
            let follow_root = grid.root_note(sel_col);
            let cell_w = ((w - 22.0) / cols as f32).floor();
            for row in 0..notes.len().div_ceil(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for col in 0..cols {
                        let i = row * cols + col;
                        if i >= notes.len() {
                            break;
                        }
                        let note = notes[i];
                        let selected = selected_note == Some(note);
                        let is_root = app.grid_paint_note.is_none() && note == follow_root;
                        let (nr, resp) =
                            ui.allocate_exact_size(Vec2::new(cell_w, cell_h), Sense::click());
                        if resp.hovered() && !scale_open {
                            hovered_note_idx = Some(i);
                        }
                        let bg = if resp.hovered() {
                            pal.btn_bg_hover
                        } else if selected {
                            pal.select_bg
                        } else if is_root {
                            mix(pal.scope_bg, pal.lcyan, 0.22)
                        } else {
                            pal.panel_bg
                        };
                        let border = if resp.hovered() {
                            pal.white
                        } else if selected {
                            pal.yellow
                        } else if is_root {
                            pal.lcyan
                        } else {
                            pal.panel_line_dim
                        };
                        let p = ui.painter();
                        p.rect_filled(nr, 0.0, bg);
                        p.rect_stroke(nr, 0.0, Stroke::new(1.0_f32, border));
                        p.text(
                            nr.center(),
                            Align2::CENTER_CENTER,
                            note_to_string(note),
                            font_mono(fs - 0.5),
                            if resp.hovered() {
                                pal.white
                            } else if selected {
                                pal.yellow
                            } else if is_root {
                                pal.lcyan
                            } else {
                                pal.lgray
                            },
                        );
                        if resp.clicked() {
                            act = Some(Action::GridNoteSelect(note));
                        }
                    }
                });
            }
            ui.label(
                egui::RichText::new("Hover=hear  Click=pick  AUTO=follow root  OFF=key-off")
                    .font(font_ui((fs - 1.5).max(8.5)))
                    .color(pal.dgray),
            );
        },
    );

    if close_clicked {
        app.grid_close_note_picker();
        return true;
    }
    if let Some(a) = act {
        app.execute_action(a);
        return true;
    }
    if !scale_open {
        let (hx, hy) = if let Some(i) = hovered_note_idx {
            let (nx, ny, _, _) = grid_note_popup_note_rect(popup.x, popup.y, i);
            (nx + 2, ny + 2)
        } else {
            (popup.x - 10, popup.y - 10)
        };
        app.update_grid_note_picker_hover(hx, hy);
    }
    false
}

// ── Setup view ──────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn draw_setup_card(
    ui: &mut Ui,
    size: Vec2,
    title: &str,
    line1: &str,
    line2: &str,
    icon: GridIcon,
    bg: Color32,
    bg_hover: Color32,
    border: Color32,
    border_hover: Color32,
    title_col: Color32,
    title_hover: Color32,
    base_col: Color32,
    base_hover: Color32,
    accent_col: Color32,
    accent_hover: Color32,
    blurb_col: Color32,
    blurb_hover: Color32,
    alt_frame: bool,
    reduced_motion: bool,
    fs: f32,
    sc: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hot = resp.hovered();
    if hot && !reduced_motion {
        ui.ctx().request_repaint_after(Duration::from_millis(180));
    }
    let p = ui.painter();
    p.rect_filled(rect, 0.0, if hot { bg_hover } else { bg });
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, if hot { border_hover } else { border }),
    );
    let icon_px = (1.5 * sc).clamp(1.25, 2.25);
    let icon_w = 16.0 * icon_px;
    let icon_pos = Pos2::new(rect.max.x - icon_w - 6.0 * sc, rect.min.y + 4.0 * sc);
    draw_grid_icon(
        p,
        icon_pos,
        icon_px,
        icon,
        hot && alt_frame,
        if hot { base_hover } else { base_col },
        if hot { accent_hover } else { accent_col },
    );
    let title_max_chars = ((rect.width() - icon_w - 18.0 * sc) / (fs * 0.62)).max(6.0) as usize;
    p.text(
        Pos2::new(rect.min.x + 7.0 * sc, rect.min.y + 10.0 * sc),
        Align2::LEFT_CENTER,
        take_chars(title, title_max_chars),
        font_ui_bold((fs - 0.5).max(8.5)),
        if hot { title_hover } else { title_col },
    );
    let blurb_fs = (fs - 1.5).max(8.0);
    let bcol = if hot { blurb_hover } else { blurb_col };
    p.text(
        Pos2::new(rect.min.x + 7.0 * sc, rect.min.y + 23.0 * sc),
        Align2::LEFT_CENTER,
        line1,
        font_ui(blurb_fs),
        bcol,
    );
    if !line2.is_empty() {
        p.text(
            Pos2::new(rect.min.x + 7.0 * sc, rect.min.y + 34.0 * sc),
            Align2::LEFT_CENTER,
            line2,
            font_ui(blurb_fs),
            if hot {
                blurb_hover
            } else {
                mix(blurb_col, bg, 0.25)
            },
        );
    }
    resp
}

fn draw_grid_setup(
    ui: &mut Ui,
    inner: Rect,
    app: &mut App,
    module: &Module,
    pal: &Palette,
    sc: f32,
) -> bool {
    let mut dirty = false;
    let mut act: Option<Action> = None;
    let fs = (11.0 * sc).clamp(9.5, 13.5);
    let mono_fs = (11.0 * sc).clamp(9.5, 13.5);
    let bh = (20.0 * sc).clamp(17.0, 24.0).round();
    let acid_col = mapped(app.theme, 0xFF8833);
    let acid_dim = mapped(app.theme, 0x80441A);
    let alt_frame =
        !app.reduced_motion && ((app.title_scroll_epoch.elapsed().as_millis() / 340) % 2 == 1);

    let selected_audio = module
        .instruments
        .get((app.selected_instrument.max(1) - 1) as usize)
        .and_then(|ins| {
            ins.samples.get(app.selected_sample).and_then(|smp| {
                (!smp.data.is_empty() && smp.frames() >= MIN_SLICE_FRAMES).then(|| {
                    let base = if !smp.name.trim().is_empty() {
                        smp.name.trim()
                    } else if !ins.name.trim().is_empty() {
                        ins.name.trim()
                    } else {
                        "Sample"
                    };
                    format!(
                        "I{:02X} '{}'",
                        app.selected_instrument.max(1),
                        take_chars(base, 12)
                    )
                })
            })
        });

    let target_hint = match app.grid_target_channel {
        Some(base) if base < module.channels => "attaches (existing notes shown)",
        Some(base) if base == module.channels => "appends at end",
        Some(_) => "adds empty channels",
        None if module.channels < MAX_CHANNELS => "auto append",
        None => "full - choose a start",
    };

    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner.shrink(8.0)));
    egui::ScrollArea::vertical()
        .id_salt("lt_grid_setup")
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("GRID SETUP  -  CREATE A NEW GRID INSTRUMENT")
                        .font(font_ui_bold(fs + 0.5))
                        .color(pal.lcyan),
                );
                if !module.grids.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if bevel_button(
                            ui,
                            "BACK TO GRID",
                            pal,
                            false,
                            None,
                            None,
                            Vec2::new(0.0, bh),
                            fs - 0.5,
                        )
                        .clicked()
                        {
                            act = Some(Action::GridSetupClose);
                        }
                    });
                }
            });
            ui.label(
                egui::RichText::new(
                    "Record or pick a group, preset, or kit; existing notes and lanes stay.",
                )
                .font(font_ui(fs - 0.5))
                .color(pal.lgray),
            );
            ui.separator();

            // Existing GRIDs
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.label(
                    egui::RichText::new("EXISTING GRIDS")
                        .font(font_ui_bold(fs - 0.5))
                        .color(pal.lblue),
                );
                if module.grids.is_empty() {
                    ui.label(
                        egui::RichText::new("none yet - create one below")
                            .font(font_ui(fs - 0.5))
                            .color(pal.dgray),
                    );
                } else {
                    for (gi, grid) in module.grids.iter().enumerate() {
                        let start_ch = grid.base_channel + 1;
                        let end_ch = grid.end_channel();
                        let lbl = if start_ch == end_ch {
                            format!("{} CH{:02}", grid.name, start_ch)
                        } else {
                            format!("{} CH{:02}-{:02}", grid.name, start_ch, end_ch)
                        };
                        if bevel_button(
                            ui,
                            &lbl,
                            pal,
                            gi == app.grid_index,
                            Some(pal.yellow),
                            None,
                            Vec2::new(0.0, bh),
                            fs - 0.5,
                        )
                        .clicked()
                        {
                            act = Some(Action::GridSelect(gi));
                        }
                    }
                }
            });

            // Target start channel
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    egui::RichText::new("TARGET CHANNELS")
                        .font(font_ui_bold(fs - 0.5))
                        .color(pal.lblue),
                );
                if bevel_button(
                    ui,
                    "<",
                    pal,
                    false,
                    None,
                    None,
                    Vec2::new(22.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    act = Some(Action::GridTargetPrev);
                }
                let (vr, _) = ui.allocate_exact_size(Vec2::new(54.0 * sc, bh), Sense::hover());
                let target_ch = app.grid_target_channel.unwrap_or(module.channels);
                let target_txt = if target_ch < MAX_CHANNELS {
                    format!("CH{:02}", target_ch + 1)
                } else {
                    "--".to_string()
                };
                mono_box(ui.painter(), vr, &target_txt, pal.yellow, pal, mono_fs - 0.5);
                if bevel_button(
                    ui,
                    ">",
                    pal,
                    false,
                    None,
                    None,
                    Vec2::new(22.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    act = Some(Action::GridTargetNext);
                }
                if bevel_button(
                    ui,
                    "AUTO",
                    pal,
                    app.grid_target_channel.is_none(),
                    Some(pal.lcyan),
                    None,
                    Vec2::new(46.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    act = Some(Action::GridTargetAuto);
                }
                ui.label(
                    egui::RichText::new(target_hint)
                        .font(font_ui(fs - 0.5))
                        .color(pal.lgray),
                );
            });

            ui.separator();

            // Start from audio cards (Record & Slice)
            ui.label(
                egui::RichText::new("START FROM AUDIO")
                    .font(font_ui_bold(fs - 0.5))
                    .color(pal.lblue),
            );
            let card_h = (42.0 * sc).round();
            let audio_card_w = ((ui.available_width() - 12.0) * 0.5).max(180.0).floor();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if draw_setup_card(
                    ui,
                    Vec2::new(audio_card_w, card_h),
                    "RECORD AUDIO -> SLICE [R]",
                    "Mic take -> Slice -> Group + GRID",
                    "New instrument; Slice After on.",
                    GridIcon::Record,
                    mix(pal.scope_bg, pal.yellow, 0.08),
                    mix(pal.scope_bg, pal.yellow, 0.16),
                    pal.yellow,
                    pal.white,
                    pal.yellow,
                    pal.white,
                    pal.panel_line_dim,
                    pal.lgray,
                    pal.yellow,
                    pal.white,
                    pal.lgray,
                    pal.white,
                    alt_frame,
                    app.reduced_motion,
                    fs,
                    sc,
                )
                .clicked()
                {
                    act = Some(Action::GridRecordAudio);
                }

                let slice_ready = selected_audio.is_some();
                let (s_l1, s_l2) = match selected_audio.as_deref() {
                    Some(lbl) => (lbl, "Slice it into a Group + GRID."),
                    None => ("no audio sample selected", "Select a recording/sample first."),
                };
                if draw_setup_card(
                    ui,
                    Vec2::new(audio_card_w, card_h),
                    "SLICE SAMPLE -> GRID [S]",
                    s_l1,
                    s_l2,
                    GridIcon::Slice,
                    if slice_ready {
                        mix(pal.scope_bg, pal.cyan, 0.08)
                    } else {
                        mix(pal.scope_bg, pal.black, 0.25)
                    },
                    if slice_ready {
                        mix(pal.scope_bg, pal.cyan, 0.18)
                    } else {
                        mix(pal.scope_bg, pal.panel_line, 0.08)
                    },
                    if slice_ready { pal.lcyan } else { pal.panel_line_dim },
                    if slice_ready { pal.white } else { pal.lgray },
                    if slice_ready { pal.lcyan } else { pal.dgray },
                    if slice_ready { pal.white } else { pal.lgray },
                    if slice_ready { pal.lblue } else { pal.panel_line_dim },
                    if slice_ready { pal.lgray } else { pal.dgray },
                    if slice_ready { pal.lcyan } else { pal.dgray },
                    if slice_ready { pal.white } else { pal.lgray },
                    if slice_ready { pal.lgray } else { pal.dgray },
                    if slice_ready { pal.white } else { pal.dgray },
                    alt_frame,
                    app.reduced_motion,
                    fs,
                    sc,
                )
                .clicked()
                {
                    act = Some(Action::GridSliceSelected);
                }
            });

            // Instrument groups
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("INSTRUMENT GROUPS")
                        .font(font_ui_bold(fs - 0.5))
                        .color(pal.lblue),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new("click a group -> new GRID")
                            .font(font_ui(fs - 1.0))
                            .color(pal.dgray),
                    );
                });
            });
            if module.instrument_groups.is_empty() {
                ui.label(
                    egui::RichText::new("No instrument groups yet.")
                        .font(font_ui_bold(fs - 0.5))
                        .color(pal.yellow),
                );
                ui.label(
                    egui::RichText::new(
                        "Record + slice audio above, or Shift-click instruments on F3 and press Ctrl+G.",
                    )
                    .font(font_ui(fs - 0.5))
                    .color(pal.lgray),
                );
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                    for (gi, g) in module.instrument_groups.iter().enumerate() {
                        let lbl = format!(
                            "+ {} I{:02X}-I{:02X}",
                            take_chars(&g.name, 15),
                            g.start + 1,
                            g.start + g.count
                        );
                        if bevel_button(
                            ui,
                            &lbl,
                            pal,
                            false,
                            Some(pal.white),
                            None,
                            Vec2::new(190.0 * sc, bh + 2.0),
                            fs - 0.5,
                        )
                        .clicked()
                        {
                            act = Some(Action::GridCreateGroup(gi));
                        }
                    }
                });
            }

            // LOOM3 Acid Sequencer presets
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("LOOM3 ACID SEQUENCER (1ch)")
                        .font(font_ui_bold(fs - 0.5))
                        .color(acid_col),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "ALL PRESETS... [L]",
                        pal,
                        false,
                        Some(acid_col),
                        Some(mix(pal.scope_bg, acid_col, 0.14)),
                        Vec2::new(0.0, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        act = Some(Action::GridLoom3PresetPicker);
                    }
                });
            });
            let n_loom = grid_dom::LOOM3_FEATURED_PRESETS.len().max(1);
            let loom_w = ((ui.available_width() - 6.0 * (n_loom - 1) as f32) / n_loom as f32)
                .clamp(140.0 * sc, 240.0 * sc)
                .floor();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                for (ki, preset) in grid_dom::LOOM3_FEATURED_PRESETS.iter().enumerate() {
                    let lines = wrap_text(preset.blurb, 22);
                    let l1 = lines.first().map(|s| s.trim_end_matches([',', ' '])).unwrap_or("");
                    let l2 = lines.get(1).map(|s| s.trim_end_matches([',', ' '])).unwrap_or("");
                    let a = if ki == 0 {
                        Action::GridCreateLoom3Acid
                    } else {
                        Action::GridCreateLoom3Preset(ki)
                    };
                    if draw_setup_card(
                        ui,
                        Vec2::new(loom_w, card_h),
                        preset.name,
                        l1,
                        l2,
                        GridIcon::loom_featured(ki),
                        mix(pal.scope_bg, acid_col, 0.08),
                        mix(pal.scope_bg, acid_col, 0.18),
                        acid_dim,
                        pal.yellow,
                        acid_col,
                        pal.yellow,
                        acid_dim,
                        pal.lgray,
                        acid_col,
                        pal.yellow,
                        pal.lgray,
                        pal.white,
                        alt_frame,
                        app.reduced_motion,
                        fs,
                        sc,
                    )
                    .clicked()
                    {
                        act = Some(a);
                    }
                }
            });

            // CHIPTUNE / SID Kits
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("CHIPTUNE / SID KITS")
                        .font(font_ui_bold(fs - 0.5))
                        .color(pal.lblue),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CUSTOM SID KIT... [C]",
                        pal,
                        false,
                        Some(pal.lcyan),
                        Some(mix(pal.scope_bg, pal.cyan, 0.14)),
                        Vec2::new(0.0, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        act = Some(Action::GridSidCustom);
                    }
                });
            });
            let n_sid = grid_dom::SID_KITS.len().max(1);
            let sid_w = ((ui.available_width() - 6.0 * (n_sid - 1) as f32) / n_sid as f32)
                .clamp(140.0 * sc, 240.0 * sc)
                .floor();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                for (ki, kit) in grid_dom::SID_KITS.iter().enumerate() {
                    let lines = wrap_text(kit.blurb, 22);
                    let l1 = lines.first().map(|s| s.trim_end_matches([',', ' '])).unwrap_or("");
                    let l2 = lines.get(1).map(|s| s.trim_end_matches([',', ' '])).unwrap_or("");
                    if draw_setup_card(
                        ui,
                        Vec2::new(sid_w, card_h),
                        kit.name,
                        l1,
                        l2,
                        GridIcon::sid_kit(ki),
                        mix(pal.scope_bg, pal.cyan, 0.08),
                        mix(pal.scope_bg, pal.cyan, 0.16),
                        mix(pal.panel_line_dim, pal.cyan, 0.4),
                        pal.lcyan,
                        pal.yellow,
                        pal.white,
                        mix(pal.panel_line_dim, pal.cyan, 0.4),
                        pal.lblue,
                        pal.lcyan,
                        pal.yellow,
                        pal.lgray,
                        pal.white,
                        alt_frame,
                        app.reduced_motion,
                        fs,
                        sc,
                    )
                    .clicked()
                    {
                        act = Some(Action::GridCreateSidKit(ki));
                    }
                }
            });

            // Default Drum Kits
            ui.separator();
            ui.label(
                egui::RichText::new("DEFAULT DRUM KITS")
                    .font(font_ui_bold(fs - 0.5))
                    .color(pal.lblue),
            );
            let n_drum = KITS.len().max(1);
            let drum_w = ((ui.available_width() - 6.0 * (n_drum - 1) as f32) / n_drum as f32)
                .clamp(124.0 * sc, 210.0 * sc)
                .floor();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                for (ki, kit) in KITS.iter().enumerate() {
                    let lines = wrap_text(kit.blurb, 18);
                    let l1 = lines.first().map(|s| s.trim_end_matches([',', ' '])).unwrap_or("");
                    let l2 = lines.get(1).map(|s| s.trim_end_matches([',', ' '])).unwrap_or("");
                    if draw_setup_card(
                        ui,
                        Vec2::new(drum_w, card_h),
                        kit.name,
                        l1,
                        l2,
                        GridIcon::drum_kit(ki),
                        pal.scope_bg,
                        mix(pal.scope_bg, pal.lblue, 0.22),
                        pal.panel_line_dim,
                        pal.yellow,
                        pal.yellow,
                        pal.white,
                        pal.panel_line_dim,
                        pal.lblue,
                        pal.lblue,
                        pal.yellow,
                        pal.lgray,
                        pal.white,
                        alt_frame,
                        app.reduced_motion,
                        fs,
                        sc,
                    )
                    .clicked()
                    {
                        act = Some(Action::GridCreateKit(ki));
                    }
                }
            });

            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "R record  S slice  A/L Loom3  C custom SID - click a group, preset or kit.",
                )
                .font(font_ui((fs - 1.0).max(8.5)))
                .color(pal.dgray),
            );
        });

    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}

// ── Vertical Step Sequencer View ────────────────────────────────────────────

#[derive(Clone, Copy)]
struct PendingToggle {
    page: usize,
    col: usize,
    row: usize,
    at: Instant,
}

impl Default for PendingToggle {
    fn default() -> Self {
        Self {
            page: 0,
            col: 0,
            row: 0,
            at: Instant::now(),
        }
    }
}

fn draw_grid_editor(
    ui: &mut Ui,
    inner: Rect,
    app: &mut App,
    eng: &Engine,
    module: &Module,
    pal: &Palette,
    sc: f32,
) -> bool {
    let mut dirty = false;
    let mut act: Option<Action> = None;
    let mut erase_cell: Option<(usize, usize, usize)> = None;
    let mut paste_cell: Option<(usize, usize, usize)> = None;

    let total_grids = module.grids.len();
    let Some(grid_idx) = App::active_grid_index(module, app.grid_index) else {
        return false;
    };
    let grid = &module.grids[grid_idx];
    let pat_idx = app.current_pattern_index(module);
    let rows = module
        .pattern_at(pat_idx)
        .map(|p| p.rows)
        .unwrap_or(DEFAULT_ROWS);
    let pages = grid_dom::page_count(rows);
    let page = app.grid_page.min(pages - 1);
    let col_count = grid.columns.len().max(1);
    let sel_col = app.grid_col.min(col_count - 1);
    let sel_row = app.grid_row.min(grid_dom::GRID_STEPS - 1);
    let acid_col = mapped(app.theme, 0xFF8833);
    let mp_mode = app.grid_multipage_step_active(module);
    let (mp_base, mp_count) = if mp_mode {
        grid_mp_page_window(page, pages)
    } else {
        (0, 0)
    };
    let sel_bounds = app.grid_sel.map(|s| s.bounds());

    // Commit any deferred single-click toggle on a lit cell once the double-click window passes.
    if let Some(pending) = ui
        .ctx()
        .data(|d| d.get_temp::<PendingToggle>(egui::Id::new(PENDING_TOGGLE_ID)))
    {
        if pending.at.elapsed() >= DBL_CLICK_WINDOW {
            ui.ctx()
                .data_mut(|d| d.remove_temp::<PendingToggle>(egui::Id::new(PENDING_TOGGLE_ID)));
            app.grid_page = pending.page;
            app.grid_toggle_step(pending.col, pending.row);
            dirty = true;
        } else {
            ui.ctx()
                .request_repaint_after(DBL_CLICK_WINDOW.saturating_sub(pending.at.elapsed()));
        }
    }

    let sel_cell = grid_dom::read_step_data(module, grid_idx, pat_idx, sel_col, page, sel_row);
    let sel_has_fx = sel_cell.effect != 0 || sel_cell.param != 0;
    let sel_is_acid = grid
        .columns
        .get(sel_col)
        .is_some_and(|&ins| grid_dom::is_acid_instrument(module, ins));
    let sel_acid_flags = if sel_is_acid {
        let a = grid_dom::read_acid_step(module, grid_idx, pat_idx, sel_col, page, sel_row);
        Some((a.gate == grid_dom::AcidGate::Hit, a.accent, a.slide))
    } else {
        None
    };

    let fs = (11.2 * sc).clamp(9.8, 13.8);
    let mono_fs = (11.0 * sc).clamp(9.5, 13.5);
    let bh = (25.0 * sc).clamp(21.0, 29.0).round();

    let mut content = ui.new_child(egui::UiBuilder::new().max_rect(inner.shrink(6.0)));
    content.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;

        // Row 1: GRID navigation & mode switch
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(3.0, 2.0);
            if bevel_button(ui, "<", pal, false, None, None, Vec2::new(20.0 * sc, bh), fs - 0.5)
                .clicked()
            {
                act = Some(Action::GridPrev);
            }
            let title = format!(
                "{} ({}/{})",
                take_chars(&grid.name, 14),
                grid_idx + 1,
                total_grids
            );
            if bevel_button(
                ui,
                &title,
                pal,
                true,
                Some(pal.yellow),
                None,
                Vec2::new(110.0 * sc, bh),
                fs - 0.5,
            )
            .clicked()
            {
                act = Some(Action::GridSelectOpen);
            }
            if bevel_button(ui, ">", pal, false, None, None, Vec2::new(20.0 * sc, bh), fs - 0.5)
                .clicked()
            {
                act = Some(Action::GridNext);
            }
            if bevel_button(
                ui,
                "+ GRID",
                pal,
                false,
                Some(pal.lgreen),
                None,
                Vec2::new(0.0, bh),
                fs - 0.5,
            )
            .clicked()
            {
                act = Some(Action::GridSetupOpen);
            }
            if grid_dom::grid_has_acid(module, grid)
                && bevel_button(
                    ui,
                    "ACID",
                    pal,
                    false,
                    Some(acid_col),
                    Some(mix(pal.scope_bg, acid_col, 0.16)),
                    Vec2::new(0.0, bh),
                    fs - 0.5,
                )
                .clicked()
            {
                act = Some(Action::GridToggleAcidView);
            }
            ui.add_space(6.0);
            let counts = if col_count > grid_dom::GRID_VISIBLE_COLS {
                let first = app
                    .grid_col_scroll
                    .min(col_count.saturating_sub(grid_dom::GRID_VISIBLE_COLS))
                    + 1;
                format!(
                    "COLS {:02}-{:02}/{:02}",
                    first,
                    first + grid_dom::GRID_VISIBLE_COLS - 1,
                    col_count
                )
            } else {
                format!("COLS {:02}", col_count)
            };
            ui.label(
                egui::RichText::new(format!(
                    "CH{:02}-CH{:02}  P{pat_idx:02X}  PG {}/{pages}  {counts}",
                    grid.base_channel + 1,
                    grid.end_channel(),
                    page + 1
                ))
                .font(font_mono(mono_fs - 1.0))
                .color(pal.lcyan),
            );
        });

        // Row 2: Column / Page / Pattern / Note / FX / Playback controls
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(3.0, 2.0);
            if bevel_button(ui, "+COL", pal, false, Some(pal.lgreen), None, Vec2::new(0.0, bh), fs - 1.0)
                .clicked()
            {
                act = Some(Action::GridColumnAdd);
            }
            if bevel_button(ui, "-LAST", pal, false, Some(pal.lred), None, Vec2::new(0.0, bh), fs - 1.0)
                .clicked()
            {
                act = Some(Action::GridColumnRemove);
            }
            if bevel_button(ui, "PICK", pal, false, None, None, Vec2::new(0.0, bh), fs - 1.0)
                .clicked()
            {
                act = Some(Action::GridColumnPick(sel_col));
            }
            let page_nav_on = !mp_mode || pages > GRID_MP_VISIBLE_PAGES;
            let pg_fg = if page_nav_on { pal.lgray } else { pal.dgray };
            if bevel_button(ui, "<PG", pal, false, Some(pg_fg), None, Vec2::new(0.0, bh), fs - 1.0)
                .clicked()
            {
                act = Some(Action::GridPagePrev);
            }
            ui.label(
                egui::RichText::new(format!("{}/{pages}", page + 1))
                    .font(font_mono(mono_fs - 0.5))
                    .color(pal.yellow),
            );
            if bevel_button(ui, "PG>", pal, false, Some(pg_fg), None, Vec2::new(0.0, bh), fs - 1.0)
                .clicked()
            {
                act = Some(Action::GridPageNext);
            }
            if bevel_button(ui, "NEW PAT", pal, false, None, None, Vec2::new(0.0, bh), fs - 1.0)
                .clicked()
            {
                act = Some(Action::NewPattern);
            }
            if bevel_button(
                ui,
                "ROOT",
                pal,
                app.grid_note_latch,
                Some(if app.grid_note_latch {
                    pal.yellow
                } else {
                    pal.lgray
                }),
                None,
                Vec2::new(0.0, bh),
                fs - 1.0,
            )
            .clicked()
            {
                act = Some(Action::GridColumnRoot);
            }
            let paint_note_val = app
                .grid_paint_note
                .filter(|n| (1..=96).contains(n) || *n == NOTE_OFF)
                .map(|n| {
                    if n == NOTE_OFF {
                        NOTE_OFF
                    } else {
                        module.grid_snap_note(grid, n)
                    }
                })
                .unwrap_or_else(|| grid.root_note(sel_col));
            let note_label = if paint_note_val == NOTE_OFF {
                format!("NOTE OFF {}", module.scale_short_at(grid.scale_idx()))
            } else {
                format!(
                    "NOTE {} {}",
                    note_to_string(paint_note_val),
                    module.scale_short_at(grid.scale_idx())
                )
            };
            let note_resp = bevel_button(
                ui,
                &note_label,
                pal,
                app.grid_note_picker.is_some(),
                Some(pal.lcyan),
                None,
                Vec2::new(0.0, bh),
                fs - 1.0,
            );
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::new(NOTE_BTN_RECT_ID), note_resp.rect));
            if note_resp.clicked() {
                act = Some(Action::GridNotePickerOpen);
            }
            if bevel_button(ui, "FX", pal, sel_has_fx, None, None, Vec2::new(0.0, bh), fs - 1.0)
                .clicked()
            {
                act = Some(Action::GridFxOpen);
            }
            let playing_grid = eng.playing && eng.preview_grid_only;
            if bevel_button(
                ui,
                if playing_grid { "STOP" } else { "PLAY" },
                pal,
                playing_grid,
                Some(if playing_grid { pal.yellow } else { pal.lcyan }),
                Some(mix(pal.scope_bg, pal.cyan, if playing_grid { 0.25 } else { 0.12 })),
                Vec2::new(44.0 * sc, bh),
                fs - 1.0,
            )
            .clicked()
            {
                act = Some(Action::GridPreviewToggle);
            }
            let playing_pattern = eng.playing
                && eng.mode == PlayMode::Pattern
                && !eng.preview_grid_only
                && eng.preview_channels.is_none();
            if bevel_button(
                ui,
                "PLAY PAT",
                pal,
                playing_pattern,
                None,
                None,
                Vec2::new(0.0, bh),
                fs - 1.0,
            )
            .clicked()
            {
                act = Some(Action::PlayPattern);
            }
            if bevel_button(ui, "GEN", pal, false, Some(pal.yellow), None, Vec2::new(0.0, bh), fs - 1.0)
                .clicked()
            {
                app.grid_open_generator();
                dirty = true;
            }
        });

        // Row 3: Selected column readout, V1..V8 velocity stepper, active Sound Palette swatch, STEP readout, Acid ACC/SLD
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
            if let (Some(&ins_num), Some(ins)) = (
                grid.columns.get(sel_col),
                module.instruments.get(
                    grid.columns
                        .get(sel_col)
                        .map(|&i| i.saturating_sub(1) as usize)
                        .unwrap_or(0),
                ),
            ) {
                let ch = grid.channel_for_column(sel_col);
                let name = take_chars(instrument_display_name(ins), 12);
                let root = note_to_string(grid.root_note(sel_col));
                ui.label(
                    egui::RichText::new(format!("CH{:02}-{ins_num:02X} {name} ROOT {root}", ch + 1))
                        .font(font_mono(mono_fs - 1.0))
                        .color(pal.white),
                );
            }

            if bevel_button(ui, "-", pal, false, None, None, Vec2::new(16.0 * sc, bh - 2.0), fs - 1.0)
                .clicked()
            {
                act = Some(Action::GridPaintVelocityStep(-1));
            }
            let vel_shown = if sel_cell.on {
                sel_cell.level.clamp(1, grid_dom::GRID_VEL_LEVELS)
            } else {
                app.grid_paint_velocity.clamp(1, grid_dom::GRID_VEL_LEVELS)
            };
            ui.label(
                egui::RichText::new(format!("V{vel_shown}"))
                    .font(font_mono(mono_fs - 1.0))
                    .color(pal.yellow),
            );
            if bevel_button(ui, "+", pal, false, None, None, Vec2::new(16.0 * sc, bh - 2.0), fs - 1.0)
                .clicked()
            {
                act = Some(Action::GridPaintVelocityStep(1));
            }

            let paint_ins =
                grid_dom::resolve_paint_instrument(module, grid, app.grid_paint, sel_col)
                    .unwrap_or(1);
            let paint_name = module
                .instruments
                .get((paint_ins.saturating_sub(1)) as usize)
                .map(|i| take_chars(instrument_display_name(i), 11))
                .unwrap_or_else(|| "--".to_string());
            let (sw, _) = ui.allocate_exact_size(Vec2::splat((10.0 * sc).round()), Sense::hover());
            ui.painter().rect_filled(sw, 0.0, grid_instrument_color(paint_ins));
            ui.painter()
                .rect_stroke(sw, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
            ui.label(
                egui::RichText::new(format!("PAINT {paint_ins:02X} {paint_name}"))
                    .font(font_mono(mono_fs - 1.0))
                    .color(pal.yellow),
            );

            let cell_note = if sel_cell.on {
                if sel_cell.note == NOTE_OFF {
                    "OFF".to_string()
                } else {
                    note_to_string(sel_cell.note)
                }
            } else {
                "--".to_string()
            };
            let cell_vel = if sel_cell.on {
                format!("{}/8", sel_cell.level.clamp(1, grid_dom::GRID_VEL_LEVELS))
            } else {
                "--".to_string()
            };
            let fx_txt = if sel_has_fx {
                let fx_name = fx_assist::find_def_for(sel_cell.effect, sel_cell.param)
                    .map(|i| fx_assist::defs()[i].name)
                    .unwrap_or("");
                format!(
                    "FX {} {}",
                    grid_fx_code(sel_cell.effect, sel_cell.param),
                    take_chars(fx_name, 10)
                )
            } else {
                "FX --".to_string()
            };
            ui.label(
                egui::RichText::new(format!("STEP {cell_note} VEL {cell_vel} {fx_txt}"))
                    .font(font_mono(mono_fs - 1.0))
                    .color(if sel_has_fx { pal.lcyan } else { pal.lgray }),
            );

            if let Some((is_hit, is_acc, is_sld)) = sel_acid_flags {
                if bevel_button(
                    ui,
                    "ACC",
                    pal,
                    is_acc,
                    Some(if is_acc {
                        acid_col
                    } else if is_hit {
                        pal.lgray
                    } else {
                        pal.dgray
                    }),
                    if is_acc {
                        Some(mix(pal.scope_bg, acid_col, 0.35))
                    } else {
                        None
                    },
                    Vec2::new(34.0 * sc, bh - 2.0),
                    fs - 1.0,
                )
                .clicked()
                {
                    act = Some(Action::GridStepToggleAccent);
                }
                if bevel_button(
                    ui,
                    "SLD",
                    pal,
                    is_sld,
                    Some(if is_sld {
                        pal.lcyan
                    } else if is_hit {
                        pal.lgray
                    } else {
                        pal.dgray
                    }),
                    if is_sld {
                        Some(mix(pal.scope_bg, pal.lcyan, 0.32))
                    } else {
                        None
                    },
                    Vec2::new(34.0 * sc, bh - 2.0),
                    fs - 1.0,
                )
                .clicked()
                {
                    act = Some(Action::GridStepToggleSlide);
                }
            }

            // Quick Groove / Dice chips (1-step undo on current column & page)
            ui.add_space(4.0);
            for (lbl, fg, mode) in [
                ("4/4", pal.lgreen, 0u8),
                ("EUC", pal.lcyan, 1u8),
                ("CLR C", pal.lred, 2u8),
            ] {
                if bevel_button(ui, lbl, pal, false, Some(fg), None, Vec2::new(0.0, bh - 2.0), fs - 1.2)
                    .clicked()
                {
                    let ch = grid.channel_for_column(sel_col);
                    let ins = grid.columns.get(sel_col).copied().unwrap_or(1);
                    let root_note = grid.notes.get(sel_col).copied().unwrap_or(49).clamp(1, 96);
                    let vel_lvl = app.grid_paint_velocity;
                    let before_mod = eng.module.clone();
                    let changed = {
                        let mut e = app.lock();
                        let ch_cnt = e.module.channels.max(1);
                        let mut any = false;
                        if let Some(pat) = e.module.patterns.get_mut(pat_idx) {
                            let prows = pat.rows;
                            for st in 0..grid_dom::GRID_STEPS {
                                let prow = grid_dom::step_row(page, st);
                                if prow >= prows {
                                    break;
                                }
                                if let Some(cell) = pat.get_mut(prow, ch, ch_cnt) {
                                    if !cell.is_empty() {
                                        *cell = crate::model::Cell::default();
                                        any = true;
                                    }
                                }
                            }
                        }
                        if mode != 2 {
                            let hits: &[usize] = if mode == 0 {
                                &[0, 4, 8, 12]
                            } else {
                                &[0, 3, 6, 10, 13]
                            };
                            for &st in hits {
                                any |= grid_dom::click_paint_step_with_note_vel(
                                    &mut e.module,
                                    grid_idx,
                                    pat_idx,
                                    sel_col,
                                    page,
                                    st,
                                    ins,
                                    Some(root_note),
                                    vel_lvl,
                                );
                            }
                        }
                        if any {
                            e.module.modified = true;
                        }
                        any
                    };
                    if changed {
                        app.record_module_undo_labeled(
                            before_mod,
                            match mode {
                                0 => "grid 4/4 groove",
                                1 => "grid euclidean groove",
                                _ => "grid clear column",
                            },
                        );
                        app.set_status(match mode {
                            0 => "Painted 4/4 groove on column (Ctrl+Z undo)",
                            1 => "Painted 5/16 Euclidean groove on column (Ctrl+Z undo)",
                            _ => "Cleared column on current page (Ctrl+Z undo)",
                        });
                        dirty = true;
                    }
                }
            }
        });

        // Visual columns: normal mode maps each channel column; multi-page Loom3 STEP maps pages side-by-side.
        struct VisCol {
            page: usize,
            col: usize,
        }
        let vis_cols: Vec<VisCol> = if mp_mode {
            (0..mp_count)
                .map(|v| VisCol {
                    page: mp_base + v,
                    col: 0,
                })
                .collect()
        } else {
            (0..col_count)
                .map(|c| VisCol { page, col: c })
                .collect()
        };

        let playing_pattern = eng.playing && eng.pattern_index == pat_idx && rows > 0;
        let play_page = playing_pattern.then_some(eng.row / grid_dom::GRID_STEPS);
        let play_step = playing_pattern.then_some(eng.row % grid_dom::GRID_STEPS);

        let hint_h = (28.0 * sc).round();
        let grid_avail_h = (ui.available_height() - hint_h).max(160.0);
        let head_h = (28.0 * sc).round();
        let row_h = ((grid_avail_h - head_h - 4.0) / grid_dom::GRID_STEPS as f32)
            .clamp(14.0, 26.0)
            .floor();
        let gutter_w = (46.0 * sc).round();
        let vis_target = if mp_mode {
            mp_count.max(1)
        } else {
            vis_cols.len().min(grid_dom::GRID_VISIBLE_COLS).max(1)
        };
        let col_w = ((ui.available_width() - gutter_w - 14.0) / vis_target as f32)
            .clamp(
                if mp_mode { 112.0 * sc } else { 58.0 * sc },
                if mp_mode { 220.0 * sc } else { 108.0 * sc },
            )
            .floor();

        let (g_outer, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), grid_avail_h), Sense::hover());
        let mut g_ui = ui.new_child(egui::UiBuilder::new().max_rect(g_outer));

        // Sync horizontal scroll with app.grid_col_scroll when mutated externally.
        let max_col_scroll = col_count.saturating_sub(grid_dom::GRID_VISIBLE_COLS);
        let sync_id = egui::Id::new("lt_grid_col_scroll_sync");
        let prev_col_scroll = g_ui.ctx().data(|d| d.get_temp::<usize>(sync_id));
        let force_scroll_x = (!mp_mode && prev_col_scroll != Some(app.grid_col_scroll))
            .then_some(app.grid_col_scroll.min(max_col_scroll) as f32 * col_w);

        let mut sa = egui::ScrollArea::horizontal()
            .id_salt("lt_grid_step_scroll")
            .auto_shrink([false, false]);
        if let Some(ox) = force_scroll_x {
            sa = sa.horizontal_scroll_offset(ox);
        }

        let mut hovered_cell: Option<(usize, usize, usize)> = None;
        let pointer_pos = ui.input(|i| i.pointer.hover_pos().or_else(|| i.pointer.interact_pos()));
        let shift_down = ui.input(|i| i.modifiers.shift);
        let primary_released = ui.input(|i| i.pointer.any_released());

        let scroll_out = sa.show(&mut g_ui, |ui| {
            let total_w = (gutter_w + col_w * vis_cols.len() as f32).max(g_outer.width() - 6.0);
            let total_h = head_h + row_h * grid_dom::GRID_STEPS as f32 + 2.0;
            let (area, _) = ui.allocate_exact_size(Vec2::new(total_w, total_h), Sense::hover());
            let p = ui.painter();
            let ppp = ui.ctx().pixels_per_point();
            p.rect_filled(area, 0.0, pal.scope_bg);

            // Gutter header
            let gh = Rect::from_min_size(area.min, Vec2::new(gutter_w - 2.0, head_h - 2.0));
            p.rect_filled(gh, 0.0, pal.panel_bg2);
            p.text(
                gh.center(),
                Align2::CENTER_CENTER,
                "ROW",
                font_mono(mono_fs - 1.5),
                pal.lblue,
            );

            // Column / page headers
            for (vi, vc) in vis_cols.iter().enumerate() {
                let Some(&ins_num) = grid.columns.get(vc.col) else {
                    continue;
                };
                let ch_num = grid.channel_for_column(vc.col) + 1;
                let col_color = grid_instrument_color(ins_num);
                let short_name = module
                    .instruments
                    .get((ins_num.saturating_sub(1)) as usize)
                    .map(instrument_display_name)
                    .unwrap_or("--");
                let short = take_chars(short_name, if mp_mode { 14 } else { 9 });
                let cx = area.min.x + gutter_w + vi as f32 * col_w;
                let hr = Rect::from_min_size(
                    Pos2::new(cx, area.min.y),
                    Vec2::new(col_w - 2.0, head_h - 2.0),
                );
                let resp = ui.interact(hr, ui.id().with(("grid_col_hdr", vc.page, vc.col)), Sense::click());
                let ch_idx = grid.channel_for_column(vc.col);
                let ch_muted = eng.mute.get(ch_idx).copied().unwrap_or(false);
                let is_sel = vc.col == sel_col && (!mp_mode || vc.page == page);
                let is_play_pg = play_page == Some(vc.page);
                let hbg = if is_sel {
                    pal.select_bg
                } else if ch_muted {
                    mix(pal.panel_bg2, pal.red, 0.16)
                } else if is_play_pg {
                    mix(pal.play_bg, col_color, 0.18)
                } else {
                    mix(pal.panel_bg2, col_color, 0.16)
                };
                p.rect_filled(hr, 0.0, hbg);
                p.rect_stroke(
                    hr,
                    0.0,
                    Stroke::new(
                        1.0_f32,
                        if is_sel {
                            pal.yellow
                        } else if ch_muted {
                            pal.lred
                        } else if is_play_pg {
                            pal.lcyan
                        } else {
                            col_color
                        },
                    ),
                );
                let top_lbl = if mp_mode {
                    format!("PG {} CH{ch_num:02}-{ins_num:02X}", vc.page + 1)
                } else if ch_muted {
                    format!("M CH{ch_num:02}-{ins_num:02X}")
                } else {
                    format!("CH{ch_num:02}-{ins_num:02X}")
                };
                p.text(
                    Pos2::new(hr.center().x, hr.min.y + hr.height() * 0.34),
                    Align2::CENTER_CENTER,
                    top_lbl,
                    font_mono((mono_fs - 2.0).max(8.0)),
                    if ch_muted {
                        pal.lred
                    } else if is_sel {
                        pal.yellow
                    } else if is_play_pg {
                        pal.lcyan
                    } else {
                        col_color
                    },
                );
                p.text(
                    Pos2::new(hr.center().x, hr.max.y - hr.height() * 0.28),
                    Align2::CENTER_CENTER,
                    short,
                    font_ui((fs - 2.0).max(8.0)),
                    if ch_muted { pal.dgray } else { pal.lgray },
                );
                if resp.clicked() {
                    if ui.input(|i| i.modifiers.shift) {
                        act = Some(Action::ChannelMute(ch_idx));
                    } else {
                        act = Some(if mp_mode {
                            Action::GridPageSelect(vc.page)
                        } else {
                            Action::GridColumnPick(vc.col)
                        });
                    }
                }
            }

            // 16 step rows
            for step in 0..grid_dom::GRID_STEPS {
                let pat_row = grid_dom::step_row(page, step);
                let any_valid = if mp_mode {
                    (mp_base..mp_base + mp_count).any(|pg| grid_dom::step_row(pg, step) < rows)
                } else {
                    pat_row < rows
                };
                let is_play_row = play_step == Some(step)
                    && play_page.is_some_and(|pg| {
                        if mp_mode {
                            pg >= mp_base && pg < mp_base + mp_count
                        } else {
                            pg == page
                        }
                    });
                let is_sel_row = step == sel_row;
                let is_beat = step % 4 == 0;
                let beat_group = (step / 4) % 2 == 0;
                let ry = area.min.y + head_h + step as f32 * row_h;

                // Full-row highlight across entire width (live playhead / active cursor row)
                if is_play_row {
                    p.rect_filled(
                        Rect::from_min_size(Pos2::new(area.min.x, ry), Vec2::new(total_w, row_h)),
                        0.0,
                        pal.play_row_bg,
                    );
                } else if is_sel_row {
                    p.rect_filled(
                        Rect::from_min_size(Pos2::new(area.min.x, ry), Vec2::new(total_w, row_h)),
                        0.0,
                        mix(pal.scope_bg, pal.select_bg, 0.30),
                    );
                } else if beat_group {
                    p.rect_filled(
                        Rect::from_min_size(Pos2::new(area.min.x, ry), Vec2::new(total_w, row_h)),
                        0.0,
                        mix(pal.scope_bg, pal.row_beat, 0.22),
                    );
                }

                // Crisp horizontal beat-division divider every 4 steps.
                if step > 0 && is_beat {
                    let dy = snap_px(ry - 0.75, ppp) + 0.5;
                    p.line_segment(
                        [Pos2::new(area.min.x, dy), Pos2::new(area.min.x + total_w, dy)],
                        Stroke::new(
                            1.0_f32,
                            if step == 8 {
                                mix(pal.panel_line_dim, pal.lblue, 0.28)
                            } else {
                                pal.panel_line_dim
                            },
                        ),
                    );
                }

                let gr = Rect::from_min_size(
                    Pos2::new(area.min.x, ry),
                    Vec2::new(gutter_w - 2.0, row_h - 1.5),
                );
                p.rect_filled(
                    gr,
                    0.0,
                    if is_play_row {
                        pal.play_row_bg
                    } else if is_sel_row {
                        pal.select_bg
                    } else if is_beat {
                        if beat_group {
                            pal.row_bar
                        } else {
                            pal.row_beat
                        }
                    } else if beat_group {
                        mix(pal.panel_bg, pal.row_beat, 0.25)
                    } else {
                        pal.panel_bg
                    },
                );
                if is_play_row {
                    p.rect_filled(
                        Rect::from_min_size(gr.min, Vec2::new(3.5, gr.height())),
                        0.0,
                        pal.lred,
                    );
                }
                if is_sel_row {
                    p.rect_stroke(gr, 0.0, Stroke::new(1.0_f32, pal.yellow));
                }
                let row_txt = if mp_mode {
                    format!("{:02X}", step)
                } else {
                    format!("{:02} {:02X}", step + 1, pat_row)
                };
                p.text(
                    gr.center(),
                    Align2::CENTER_CENTER,
                    row_txt,
                    font_mono((mono_fs - 2.0).max(8.0)),
                    if !any_valid {
                        pal.text_muted()
                    } else if is_play_row {
                        pal.white
                    } else if is_sel_row {
                        pal.yellow
                    } else if is_beat {
                        pal.lgray
                    } else {
                        pal.dgray
                    },
                );

                for (vi, vc) in vis_cols.iter().enumerate() {
                    if vc.col >= col_count {
                        continue;
                    }
                    let cx = area.min.x + gutter_w + vi as f32 * col_w;
                    let cr = Rect::from_min_size(
                        Pos2::new(cx, ry),
                        Vec2::new(col_w - 2.0, row_h - 1.5),
                    );
                    let cell_pat_row = grid_dom::step_row(vc.page, step);
                    let valid = cell_pat_row < rows;
                    if valid && pointer_pos.is_some_and(|pt| cr.contains(pt)) {
                        hovered_cell = Some((vc.page, vc.col, step));
                    }
                    let step_data =
                        grid_dom::read_step_data(module, grid_idx, pat_idx, vc.col, vc.page, step);
                    let on = step_data.on;
                    let is_off = on && step_data.note == NOTE_OFF;
                    let has_fx = step_data.effect != 0 || step_data.param != 0;
                    let is_cur = vc.page == page && vc.col == sel_col && step == sel_row;
                    let is_sel_col = vc.col == sel_col && (!mp_mode || vc.page == page);
                    let in_sel = vc.page == page
                        && sel_bounds.is_some_and(|(c0, c1, r0, r1)| {
                            vc.col >= c0 && vc.col <= c1 && step >= r0 && step <= r1
                        });
                    let is_play = play_page == Some(vc.page) && play_step == Some(step);
                    let on_color = grid_instrument_color(if step_data.instrument > 0 {
                        step_data.instrument
                    } else {
                        grid.columns[vc.col]
                    });

                    let resp = ui.interact(
                        cr,
                        ui.id().with(("grid_step", vc.page, vc.col, step)),
                        Sense::click_and_drag(),
                    );
                    let band_bg = if !valid {
                        mix(pal.scope_bg, pal.black, 0.5)
                    } else if is_beat {
                        if beat_group {
                            pal.row_bar
                        } else {
                            pal.row_beat
                        }
                    } else if beat_group {
                        mix(pal.row_even, pal.row_beat, 0.28)
                    } else {
                        pal.row_even
                    };
                    let base_bg = if !valid || vc.page % 2 == 0 {
                        band_bg
                    } else {
                        mix(band_bg, pal.panel_bg2, 0.18)
                    };
                    let col_bg = if valid && is_sel_col {
                        mix(base_bg, pal.select_bg, 0.22)
                    } else {
                        base_bg
                    };
                    let bg = if on {
                        if is_off {
                            mix(if is_play { pal.play_row_bg } else { col_bg }, pal.lred, 0.24)
                        } else if is_play {
                            mix(pal.play_row_bg, on_color, 0.48)
                        } else {
                            mix(col_bg, on_color, 0.36)
                        }
                    } else if in_sel {
                        Color32::from_rgb(0x0D, 0x2B, 0x55)
                    } else if is_play {
                        pal.play_row_bg
                    } else if is_sel_row && vc.page == page {
                        mix(col_bg, pal.select_bg, if is_sel_col { 0.42 } else { 0.28 })
                    } else {
                        col_bg
                    };
                    let border = if in_sel {
                        pal.lcyan
                    } else if resp.hovered() && valid && !is_cur {
                        pal.white
                    } else if on {
                        if is_off {
                            pal.lred
                        } else {
                            on_color
                        }
                    } else if is_play {
                        mix(pal.lred, pal.yellow, 0.32)
                    } else if !valid {
                        mix(pal.scope_bg, pal.panel_line_dim, 0.25)
                    } else if has_fx {
                        mix(pal.panel_line_dim, pal.lcyan, 0.55)
                    } else if is_beat {
                        mix(pal.panel_line_dim, pal.lblue, 0.42)
                    } else {
                        pal.panel_line_dim
                    };
                    p.rect_filled(cr, 0.0, bg);
                    if !is_cur {
                        p.rect_stroke(cr, 0.0, Stroke::new(1.0_f32, border));
                    }

                    if on {
                        if is_off {
                            let off_x = if has_fx {
                                cr.min.x + ((cr.width() - 30.0 * sc) * 0.5).max(3.0)
                            } else {
                                cr.center().x
                            };
                            p.text(
                                Pos2::new(off_x, cr.center().y),
                                Align2::CENTER_CENTER,
                                "OFF",
                                font_mono((mono_fs - 2.0).max(8.0)),
                                pal.lred,
                            );
                        } else {
                            // Scale velocity bar across 1..=8 (GRID_VEL_LEVELS).
                            let inner_max = (cr.width() - 6.0).max(6.0);
                            let level = step_data.level.clamp(1, grid_dom::GRID_VEL_LEVELS) as f32;
                            let span = (grid_dom::GRID_VEL_LEVELS - 1) as f32;
                            let bar_w = 5.0 + (inner_max - 5.0) * ((level - 1.0) / span);
                            p.rect_filled(
                                Rect::from_min_size(
                                    Pos2::new(cr.min.x + 3.0, cr.min.y + 2.5),
                                    Vec2::new(bar_w.min(inner_max), (cr.height() - 5.0).max(2.0)),
                                ),
                                0.0,
                                on_color,
                            );
                            // Hide default drum GRID_NOTE on lit drum cells.
                            if step_data.note != grid_dom::GRID_NOTE {
                                let label = note_to_string(step_data.note);
                                let tx = if has_fx {
                                    cr.min.x + ((cr.width() - 28.0 * sc) * 0.5).max(12.0)
                                } else {
                                    cr.center().x
                                };
                                let pill = Rect::from_center_size(
                                    Pos2::new(tx, cr.center().y),
                                    Vec2::new((label.len() as f32 * 6.5 * sc).max(22.0), (cr.height() - 5.0).max(8.0)),
                                );
                                p.rect_filled(pill, 0.0, Color32::from_rgb(0x04, 0x14, 0x0C));
                                p.text(
                                    pill.center(),
                                    Align2::CENTER_CENTER,
                                    label,
                                    font_mono((mono_fs - 2.0).max(8.0)),
                                    pal.yellow,
                                );
                            }
                        }
                    }

                    if has_fx {
                        let code = grid_fx_code(step_data.effect, step_data.param);
                        let fw = (26.0 * sc).clamp(22.0, 32.0);
                        let fx_r = Rect::from_min_size(
                            Pos2::new(cr.max.x - fw - 2.0, cr.min.y + 2.5),
                            Vec2::new(fw, (cr.height() - 5.0).max(8.0)),
                        );
                        p.rect_filled(fx_r, 0.0, Color32::from_rgb(0x04, 0x14, 0x0C));
                        p.text(
                            fx_r.center(),
                            Align2::CENTER_CENTER,
                            code,
                            font_mono((mono_fs - 2.5).max(7.5)),
                            pal.lcyan,
                        );
                    }

                    // Acid A (orange) & S (cyan) badges (or crisp edge bars when FX badge also present)
                    if on && !is_off {
                        let col_is_acid = grid
                            .columns
                            .get(vc.col)
                            .is_some_and(|&ins| grid_dom::is_acid_instrument(module, ins));
                        if col_is_acid {
                            let acid_s = grid_dom::read_acid_step(
                                module, grid_idx, pat_idx, vc.col, vc.page, step,
                            );
                            if acid_s.accent || acid_s.slide {
                                if has_fx {
                                    if acid_s.accent {
                                        p.rect_filled(
                                            Rect::from_min_size(
                                                Pos2::new(cr.min.x + 1.0, cr.min.y + 1.0),
                                                Vec2::new(2.5, (cr.height() - 2.0).max(2.0)),
                                            ),
                                            0.0,
                                            acid_col,
                                        );
                                    }
                                    if acid_s.slide {
                                        p.rect_filled(
                                            Rect::from_min_size(
                                                Pos2::new(cr.min.x + 1.0, cr.max.y - 3.0),
                                                Vec2::new((cr.width() - 2.0).max(2.0), 2.5),
                                            ),
                                            0.0,
                                            pal.lcyan,
                                        );
                                    }
                                } else {
                                    let bw = (10.5 * sc).max(9.0);
                                    let mut bx = cr.max.x - 2.5;
                                    if acid_s.slide {
                                        bx -= bw;
                                        let sr = Rect::from_min_size(
                                            Pos2::new(bx, cr.min.y + 2.5),
                                            Vec2::new(bw, (cr.height() - 5.0).max(8.0)),
                                        );
                                        p.rect_filled(sr, 0.0, Color32::from_rgb(0x04, 0x28, 0x34));
                                        p.text(
                                            sr.center(),
                                            Align2::CENTER_CENTER,
                                            "S",
                                            font_mono((mono_fs - 2.5).max(7.5)),
                                            pal.lcyan,
                                        );
                                        bx -= 1.5;
                                    }
                                    if acid_s.accent {
                                        bx -= bw;
                                        let ar = Rect::from_min_size(
                                            Pos2::new(bx, cr.min.y + 2.5),
                                            Vec2::new(bw, (cr.height() - 5.0).max(8.0)),
                                        );
                                        p.rect_filled(ar, 0.0, Color32::from_rgb(0x38, 0x16, 0x00));
                                        p.text(
                                            ar.center(),
                                            Align2::CENTER_CENTER,
                                            "A",
                                            font_mono((mono_fs - 2.5).max(7.5)),
                                            acid_col,
                                        );
                                    }
                                }
                            }
                        }
                    }

                    // Draw keyboard cursor border on top so it stays sharp over lit/playhead cells.
                    if is_cur {
                        p.rect_stroke(cr.shrink(0.5), 0.0, Stroke::new(2.0_f32, pal.yellow));
                    }

                    // Pointer interactions: Shift+drag block select, click-to-paste, drag paint, double-click clear.
                    if valid && resp.drag_started() {
                        ui.ctx().data_mut(|d| {
                            d.remove_temp::<PendingToggle>(egui::Id::new(PENDING_TOGGLE_ID));
                        });
                        if shift_down {
                            let (anchor_col, anchor_row) = match app.grid_sel {
                                Some(sel) if vc.page == page => (sel.anchor_col, sel.anchor_row),
                                _ => (vc.col, step),
                            };
                            app.grid_page = vc.page;
                            app.grid_col = vc.col;
                            app.grid_row = step;
                            app.grid_sel = Some(GridSelection {
                                anchor_col,
                                anchor_row,
                                col: vc.col,
                                row: step,
                            });
                            app.grid_drag_active = true;
                            ui.ctx()
                                .data_mut(|d| d.insert_temp(egui::Id::new(DRAG_SEL_ID), true));
                            dirty = true;
                        } else {
                            app.grid_page = vc.page;
                            app.grid_begin_paint_drag(vc.col, step);
                            dirty = true;
                        }
                    } else if valid && resp.double_clicked() {
                        ui.ctx().data_mut(|d| {
                            d.remove_temp::<PendingToggle>(egui::Id::new(PENDING_TOGGLE_ID));
                        });
                        erase_cell = Some((vc.page, vc.col, step));
                    } else if valid && resp.clicked() {
                        if shift_down {
                            let (anchor_col, anchor_row) = match app.grid_sel {
                                Some(sel) if vc.page == page => (sel.anchor_col, sel.anchor_row),
                                _ => (vc.col, step),
                            };
                            app.grid_page = vc.page;
                            app.grid_col = vc.col;
                            app.grid_row = step;
                            app.grid_sel = Some(GridSelection {
                                anchor_col,
                                anchor_row,
                                col: vc.col,
                                row: step,
                            });
                            dirty = true;
                        } else if app.grid_sel.is_some() && app.grid_clip.is_some() {
                            paste_cell = Some((vc.page, vc.col, step));
                        } else if on {
                            // Defer single-click toggle on lit cells so double-click clears cleanly without toggling first.
                            let prev = ui.ctx().data(|d| {
                                d.get_temp::<PendingToggle>(egui::Id::new(PENDING_TOGGLE_ID))
                            });
                            if let Some(p) = prev {
                                if p.page == vc.page
                                    && p.col == vc.col
                                    && p.row == step
                                    && p.at.elapsed() <= Duration::from_millis(400)
                                {
                                    ui.ctx().data_mut(|d| {
                                        d.remove_temp::<PendingToggle>(egui::Id::new(
                                            PENDING_TOGGLE_ID,
                                        ));
                                    });
                                    erase_cell = Some((vc.page, vc.col, step));
                                } else {
                                    // Flush the previous pending cell toggle immediately.
                                    app.grid_page = p.page;
                                    app.grid_toggle_step(p.col, p.row);
                                    ui.ctx().data_mut(|d| {
                                        d.insert_temp(
                                            egui::Id::new(PENDING_TOGGLE_ID),
                                            PendingToggle {
                                                page: vc.page,
                                                col: vc.col,
                                                row: step,
                                                at: Instant::now(),
                                            },
                                        );
                                    });
                                    ui.ctx().request_repaint_after(DBL_CLICK_WINDOW);
                                    dirty = true;
                                }
                            } else {
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(
                                        egui::Id::new(PENDING_TOGGLE_ID),
                                        PendingToggle {
                                            page: vc.page,
                                            col: vc.col,
                                            row: step,
                                            at: Instant::now(),
                                        },
                                    );
                                });
                                ui.ctx().request_repaint_after(DBL_CLICK_WINDOW);
                            }
                        } else {
                            if app.grid_sel.is_some() {
                                app.grid_sel = None;
                            }
                            act = Some(if mp_mode {
                                Action::GridStepPage(vc.page, vc.col, step)
                            } else {
                                Action::GridStep(vc.col, step)
                            });
                        }
                    } else if valid && resp.secondary_clicked() {
                        app.grid_page = vc.page;
                        app.grid_col = vc.col;
                        app.grid_row = step;
                        let pos = resp.interact_pointer_pos().unwrap_or(cr.right_top());
                        ui.ctx()
                            .data_mut(|d| d.insert_temp(egui::Id::new(PALETTE_POS_ID), pos));
                        app.grid_open_palette_popup(pos.x.round() as i32, pos.y.round() as i32);
                        dirty = true;
                    }

                    if valid
                        && resp.hovered()
                        && ui.input(|i| i.modifiers.ctrl || i.modifiers.mac_cmd)
                    {
                        let sy = ui.input(|i| i.smooth_scroll_delta.y);
                        let steps = scroll_wheel_steps(ui, ("grid_vel_wheel", vc.page, vc.col, step), sy);
                        if steps != 0 {
                            app.grid_page = vc.page;
                            app.grid_col = vc.col;
                            app.grid_row = step;
                            app.grid_adjust_velocity(if steps > 0 { 1 } else { -1 });
                            dirty = true;
                        }
                    }
                }
                // Crisp subtle playhead top/bottom guide lines across the full row.
                if is_play_row {
                    let play_edge = Stroke::new(1.0_f32, mix(pal.lred, pal.yellow, 0.35));
                    let py0 = snap_px(ry, ppp) + 0.5;
                    let py1 = snap_px(ry + row_h - 1.5, ppp) - 0.5;
                    p.line_segment(
                        [Pos2::new(area.min.x, py0), Pos2::new(area.min.x + total_w, py0)],
                        play_edge,
                    );
                    p.line_segment(
                        [Pos2::new(area.min.x, py1), Pos2::new(area.min.x + total_w, py1)],
                        play_edge,
                    );
                }
            }
        });

        // Continue / finish active Shift+drag block selection or plain drag step paint.
        if app.grid_drag_active && ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::new(DRAG_SEL_ID))).unwrap_or(false) {
            if let Some((hpage, hcol, hstep)) = hovered_cell {
                if hpage == app.grid_page {
                    if let Some(sel) = app.grid_sel.as_mut() {
                        if sel.col != hcol || sel.row != hstep {
                            sel.col = hcol;
                            sel.row = hstep;
                            app.grid_col = hcol;
                            app.grid_row = hstep;
                            dirty = true;
                        }
                    }
                }
            }
            if primary_released {
                app.grid_drag_active = false;
                ui.ctx()
                    .data_mut(|d| d.remove_temp::<bool>(egui::Id::new(DRAG_SEL_ID)));
                if let Some(sel) = app.grid_sel {
                    let (c0, c1, r0, r1) = sel.bounds();
                    app.set_status(format!(
                        "Selected {} cols x {} steps GRID block (Ctrl+C copy, Ctrl+X cut, click to paste)",
                        c1 - c0 + 1,
                        r1 - r0 + 1
                    ));
                }
                dirty = true;
            }
        } else if app.grid_paint_drag {
            if let Some((hpage, hcol, hstep)) = hovered_cell {
                app.grid_page = hpage;
                app.grid_drag_paint_to(hcol, hstep);
                dirty = true;
            }
            if primary_released {
                app.grid_end_paint_drag();
                dirty = true;
            }
        }

        // Sync app.grid_col_scroll back when the user scrolls horizontally directly.
        if !mp_mode {
            if force_scroll_x.is_none() {
                let scrolled_col =
                    ((scroll_out.state.offset.x / col_w.max(1.0)).round() as usize).min(max_col_scroll);
                app.grid_col_scroll = scrolled_col;
            }
            ui.ctx()
                .data_mut(|d| d.insert_temp(sync_id, app.grid_col_scroll));
        }

        // Mouse wheel over step editor: plain = page step, Shift = column scroll.
        if ui.rect_contains_pointer(g_outer)
            && app.dialog.is_none()
            && app.context_help.is_none()
            && app.grid_palette_popup.is_none()
            && app.grid_note_picker.is_none()
        {
            let (sy, shift, ctrl) = ui.input(|i| {
                (
                    i.smooth_scroll_delta.y,
                    i.modifiers.shift,
                    i.modifiers.ctrl || i.modifiers.mac_cmd,
                )
            });
            if !ctrl {
                let steps = scroll_wheel_steps(ui, "grid_step_wheel", sy);
                if steps != 0 {
                    let dir = if steps > 0 { -1isize } else { 1isize };
                    if shift && !mp_mode {
                        app.grid_scroll_columns(dir);
                    } else {
                        app.grid_page_step(dir);
                    }
                    dirty = true;
                }
            }
        }

        let hover_status = hovered_cell.map(|(hp, hc, hr)| {
            let sd = grid_dom::read_step_data(module, grid_idx, pat_idx, hc, hp, hr);
            let ch_n = grid.channel_for_column(hc) + 1;
            let nstr = if sd.note == NOTE_OFF {
                "OFF".to_string()
            } else if sd.note > 0 {
                note_to_string(sd.note)
            } else {
                "---".to_string()
            };
            let vstr = if sd.on { format!("L{}", sd.level) } else { "L-".into() };
            let fstr = if sd.effect != 0 || sd.param != 0 {
                format!("FX {}", grid_fx_code(sd.effect, sd.param))
            } else {
                "FX --".into()
            };
            format!("STEP {hr:02X} · PG {} · CH{ch_n:02} · {nstr} · {vstr} · {fstr}", hp + 1)
        });
        let hint_line1 = if app.grid_sel.is_some() && app.grid_clip.is_some() {
            "CLIPBOARD PASTE MODE - click places the copied block - Esc exits"
        } else if app.grid_note_latch {
            "ROOT LATCH - press a piano key to set this column's root - Esc cancels"
        } else if let Some(ref hs) = hover_status {
            hs.as_str()
        } else {
            "Click/Drag=paint  DblClick/Del=clear  RClick=palette  Shift+Click hdr=mute  Shift+Drag=select"
        };
        ui.label(
            egui::RichText::new(hint_line1)
                .font(font_ui((fs - 1.5).max(8.5)))
                .color(if (app.grid_sel.is_some() && app.grid_clip.is_some()) || app.grid_note_latch {
                    pal.yellow
                } else if hover_status.is_some() {
                    pal.lcyan
                } else {
                    pal.dgray
                }),
        );
        ui.label(
            egui::RichText::new(
                "Ctrl+C/X/V=clip  Ctrl+Wheel=vel  Ctrl+E=gen  Shift+Enter=FX  F1=help",
            )
            .font(font_ui((fs - 1.5).max(8.5)))
            .color(pal.dgray),
        );
    });

    if let Some((pg, c, r)) = erase_cell {
        app.grid_page = pg;
        app.grid_clear_step_at(c, r);
        dirty = true;
    }
    if let Some((pg, c, r)) = paste_cell {
        app.grid_page = pg;
        app.grid_paste_at(c, r);
        dirty = true;
    }
    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}

// ── Horizontal LOOM3 Acid Sequencer View ────────────────────────────────────

fn acid_param_for_knob(idx: usize) -> SoundParam {
    match idx {
        0 => SoundParam::AcidCutoff,
        1 => SoundParam::AcidResonance,
        2 => SoundParam::AcidEnvMod,
        3 => SoundParam::AcidDecay,
        4 => SoundParam::AcidAccent,
        _ => SoundParam::AcidDrive,
    }
}

fn draw_grid_acid(
    ui: &mut Ui,
    inner: Rect,
    app: &mut App,
    eng: &Engine,
    module: &Module,
    pal: &Palette,
    sc: f32,
) -> bool {
    let mut dirty = false;
    let mut act: Option<Action> = None;
    let mut knob_drag_change: Option<(usize, u8)> = None;
    let mut knob_wheel_change: Option<(usize, u8)> = None;
    let mut knob_commit_undo: Option<Module> = None;
    let mut lock_change: Option<(usize, Option<u8>)> = None;

    let total_grids = module.grids.len();
    let Some(grid_idx) = App::active_grid_index(module, app.grid_index) else {
        return false;
    };
    let grid = &module.grids[grid_idx];
    let Some(col_idx) = app.grid_acid_column(module) else {
        return draw_grid_editor(ui, inner, app, eng, module, pal, sc);
    };
    let ins_num = grid.columns[col_idx];
    let ch = grid.channel_for_column(col_idx);
    let pat_idx = app.current_pattern_index(module);
    let rows = module
        .pattern_at(pat_idx)
        .map(|p| p.rows)
        .unwrap_or(DEFAULT_ROWS);
    let pages = grid_dom::page_count(rows);
    let page = app.grid_page.min(pages - 1);
    let acid_col = mapped(app.theme, 0xFF8833);
    let acid_info = grid_dom::acid_instrument_patch(module, ins_num);
    let patch = acid_info.map(|(_, p)| p).unwrap_or_default();
    let acid_layer_name = acid_info
        .and_then(|(si, _)| {
            module
                .instruments
                .get((ins_num.saturating_sub(1)) as usize)
                .and_then(|i| i.samples.get(si))
        })
        .map(|s| s.name.as_str())
        .unwrap_or("");
    let preset_lookup =
        crate::preset_store::acid_preset_lookup(&patch, acid_layer_name, &app.acid_presets);

    let fs = (11.5 * sc).clamp(10.0, 14.0);
    let mono_fs = (11.2 * sc).clamp(9.8, 13.8);
    let bh = (26.0 * sc).clamp(22.0, 30.0).round();

    let mut content = ui.new_child(egui::UiBuilder::new().max_rect(inner.shrink(6.0)));
    content.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 5.0;

        // Hardware deck row 1: Grid selector | Mode | Preset bank
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
            if bevel_button(
                ui,
                "<",
                pal,
                false,
                Some(pal.white),
                None,
                Vec2::new(26.0 * sc, bh),
                fs,
            )
            .clicked()
            {
                act = Some(Action::GridPrev);
            }
            let gr_resp = bevel_button(
                ui,
                &format!(
                    "LOOM3: {} ({}/{total_grids})",
                    take_chars(&grid.name, 10),
                    grid_idx + 1
                ),
                pal,
                true,
                Some(acid_col),
                Some(mix(
                    pal.scope_bg,
                    acid_col,
                    if pal.is_light { 0.16 } else { 0.24 },
                )),
                Vec2::new(0.0, bh),
                fs,
            );
            draw_led_slit(ui.painter(), gr_resp.rect, acid_col, true, pal);
            if gr_resp.clicked() {
                act = Some(Action::GridSelectOpen);
            }
            if bevel_button(
                ui,
                ">",
                pal,
                false,
                Some(pal.white),
                None,
                Vec2::new(26.0 * sc, bh),
                fs,
            )
            .clicked()
            {
                act = Some(Action::GridNext);
            }
            let (s1, _) = ui.allocate_exact_size(Vec2::new(5.0, bh - 6.0), Sense::hover());
            ui.painter().vline(
                s1.center().x,
                s1.min.y..=s1.max.y,
                Stroke::new(1.0_f32, pal.panel_line_dim),
            );
            if bevel_button(
                ui,
                "+ GRID",
                pal,
                false,
                Some(pal.lgreen),
                Some(mix(
                    pal.scope_bg,
                    pal.lgreen,
                    if pal.is_light { 0.10 } else { 0.14 },
                )),
                Vec2::new(62.0 * sc, bh),
                fs - 0.3,
            )
            .clicked()
            {
                act = Some(Action::GridSetupOpen);
            }
            if bevel_button(
                ui,
                "STEP",
                pal,
                false,
                Some(pal.lcyan),
                Some(mix(
                    pal.scope_bg,
                    pal.lcyan,
                    if pal.is_light { 0.10 } else { 0.16 },
                )),
                Vec2::new(54.0 * sc, bh),
                fs - 0.3,
            )
            .clicked()
            {
                act = Some(Action::GridToggleAcidView);
            }
            let (s2, _) = ui.allocate_exact_size(Vec2::new(5.0, bh - 6.0), Sense::hover());
            ui.painter().vline(
                s2.center().x,
                s2.min.y..=s2.max.y,
                Stroke::new(1.0_f32, pal.panel_line_dim),
            );
            if bevel_button(
                ui,
                "<",
                pal,
                false,
                Some(pal.white),
                None,
                Vec2::new(26.0 * sc, bh),
                fs,
            )
            .clicked()
            {
                act = Some(Action::GridAcidPresetPrev);
            }
            let cnt = preset_lookup
                .position
                .map(|p| format!("{}/{}", p + 1, preset_lookup.entries.len()))
                .unwrap_or_else(|| format!("-/{}", preset_lookup.entries.len()));
            let p_col = if preset_lookup.custom {
                pal.lgreen
            } else {
                acid_col
            };
            if bevel_button(
                ui,
                &format!("{} ({cnt})", preset_lookup.name),
                pal,
                false,
                Some(p_col),
                Some(mix(
                    pal.scope_bg,
                    p_col,
                    if pal.is_light { 0.08 } else { 0.12 },
                )),
                Vec2::new(148.0 * sc, bh),
                fs - 0.2,
            )
            .clicked()
            {
                act = Some(Action::GridAcidPresetOpen);
            }
            if bevel_button(
                ui,
                ">",
                pal,
                false,
                Some(pal.white),
                None,
                Vec2::new(26.0 * sc, bh),
                fs,
            )
            .clicked()
            {
                act = Some(Action::GridAcidPresetNext);
            }
        });

        // Hardware deck row 2: Wave/Tune | Scale | Generate | Page | Transport
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
            let wave_resp = bevel_button(
                ui,
                if patch.waveform == 0 { "SAW" } else { "SQR" },
                pal,
                true,
                Some(acid_col),
                Some(mix(
                    pal.scope_bg,
                    acid_col,
                    if pal.is_light { 0.16 } else { 0.26 },
                )),
                Vec2::new(48.0 * sc, bh),
                fs - 0.2,
            );
            draw_led_slit(ui.painter(), wave_resp.rect, acid_col, true, pal);
            if wave_resp.clicked() {
                act = Some(Action::GridAcidWaveToggle);
            }
            if bevel_button(
                ui,
                "-",
                pal,
                false,
                Some(pal.white),
                None,
                Vec2::new(24.0 * sc, bh),
                fs,
            )
            .clicked()
            {
                act = Some(Action::GridAcidTuneStep(-1));
            }
            let (tr, _) = ui.allocate_exact_size(Vec2::new(38.0 * sc, bh), Sense::hover());
            mono_box(
                ui.painter(),
                tr,
                &format!("T{:+}", patch.tuning),
                pal.yellow,
                pal,
                mono_fs - 0.5,
            );
            if bevel_button(
                ui,
                "+",
                pal,
                false,
                Some(pal.white),
                None,
                Vec2::new(24.0 * sc, bh),
                fs,
            )
            .clicked()
            {
                act = Some(Action::GridAcidTuneStep(1));
            }
            let scale_lbl = format!(
                "{} {}",
                JAM_ROOT_NAMES[grid.scale_root_pc() as usize],
                module.scale_short_at(grid.scale_idx())
            );
            let note_resp = bevel_button(
                ui,
                &scale_lbl,
                pal,
                app.grid_note_picker.is_some(),
                Some(pal.lcyan),
                None,
                Vec2::new(0.0, bh),
                fs - 1.0,
            );
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::new(NOTE_BTN_RECT_ID), note_resp.rect));
            if note_resp.clicked() {
                act = Some(Action::GridNotePickerOpen);
            }
            for (lbl, a, fg, tint) in [
                (
                    "RAND",
                    Action::GridAcidRand,
                    acid_col,
                    Some(mix(
                        pal.scope_bg,
                        acid_col,
                        if pal.is_light { 0.10 } else { 0.18 },
                    )),
                ),
                (
                    "MUT",
                    Action::GridAcidMutate,
                    pal.yellow,
                    Some(mix(
                        pal.scope_bg,
                        pal.yellow,
                        if pal.is_light { 0.08 } else { 0.14 },
                    )),
                ),
                ("<", Action::GridAcidRotate(-1), pal.lgray, None),
                (">", Action::GridAcidRotate(1), pal.lgray, None),
                ("-1", Action::GridAcidTranspose(-1), pal.lgray, None),
                ("+1", Action::GridAcidTranspose(1), pal.lgray, None),
                ("-O", Action::GridAcidTranspose(-12), pal.lgray, None),
                ("+O", Action::GridAcidTranspose(12), pal.lgray, None),
                (
                    "CLR",
                    Action::GridAcidClearPage,
                    pal.lred,
                    Some(mix(
                        pal.scope_bg,
                        pal.red,
                        if pal.is_light { 0.08 } else { 0.16 },
                    )),
                ),
            ] {
                if bevel_button(
                    ui,
                    lbl,
                    pal,
                    false,
                    Some(fg),
                    tint,
                    Vec2::new(0.0, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    act = Some(a);
                }
            }
            let (s3, _) = ui.allocate_exact_size(Vec2::new(4.0, bh - 6.0), Sense::hover());
            ui.painter().vline(
                s3.center().x,
                s3.min.y..=s3.max.y,
                Stroke::new(1.0_f32, pal.panel_line_dim),
            );
            if bevel_button(
                ui,
                "<PG",
                pal,
                false,
                None,
                None,
                Vec2::new(0.0, bh),
                fs - 0.6,
            )
            .clicked()
            {
                act = Some(Action::GridPagePrev);
            }
            ui.label(
                egui::RichText::new(format!("{}/{pages}", page + 1))
                    .font(font_mono(mono_fs - 0.4))
                    .color(pal.yellow),
            );
            if bevel_button(
                ui,
                "PG>",
                pal,
                false,
                None,
                None,
                Vec2::new(0.0, bh),
                fs - 0.6,
            )
            .clicked()
            {
                act = Some(Action::GridPageNext);
            }
            let playing_grid = eng.playing && eng.preview_grid_only;
            let pl3_resp = bevel_button(
                ui,
                if playing_grid { "STOP L3" } else { "PLAY L3" },
                pal,
                playing_grid,
                Some(acid_col),
                Some(mix(
                    pal.scope_bg,
                    acid_col,
                    if playing_grid { 0.30 } else { 0.14 },
                )),
                Vec2::new(66.0 * sc, bh),
                fs - 0.5,
            );
            draw_led_slit(ui.painter(), pl3_resp.rect, acid_col, playing_grid, pal);
            if pl3_resp.clicked() {
                act = Some(Action::GridPreviewToggle);
            }
            if bevel_button(
                ui,
                "PLAY PAT",
                pal,
                eng.playing && eng.mode == PlayMode::Pattern && !eng.preview_grid_only,
                Some(pal.lgreen),
                None,
                Vec2::new(72.0 * sc, bh),
                fs - 0.5,
            )
            .clicked()
            {
                act = Some(Action::PlayPattern);
            }
        });

        // ── Hardware LOOM3 Anodized Synth Faceplate & Rotary Knob Rack ──
        let plate_h = (112.0 * sc).clamp(96.0, 140.0).round();
        let (pr, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), plate_h), Sense::hover());
        let pp = ui.painter();
        pp.rect_filled(pr, 0.0, Color32::from_rgb(0x10, 0x0C, 0x0A));
        let mut sy = pr.min.y + 3.0;
        while sy < pr.max.y - 2.0 {
            pp.line_segment(
                [Pos2::new(pr.min.x + 2.0, sy), Pos2::new(pr.max.x - 2.0, sy)],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 160, 80, 7)),
            );
            sy += 4.0;
        }
        pp.rect_filled(
            Rect::from_min_size(pr.min, Vec2::new(pr.width(), 2.5)),
            0.0,
            acid_col,
        );
        pp.rect_stroke(
            pr,
            0.0,
            Stroke::new(1.2_f32, mix(acid_col, pal.panel_line, 0.45)),
        );

        let brand_w = (122.0 * sc).clamp(100.0, 150.0).round();
        let brand_rect = Rect::from_min_size(
            pr.min + Vec2::new(8.0, 8.0),
            Vec2::new(brand_w, plate_h - 16.0),
        );
        pp.rect_filled(brand_rect, 0.0, Color32::from_rgb(0x08, 0x06, 0x05));
        pp.rect_stroke(
            brand_rect,
            0.0,
            Stroke::new(1.0_f32, mix(acid_col, pal.panel_line_dim, 0.35)),
        );
        pp.text(
            Pos2::new(brand_rect.center().x, brand_rect.min.y + 15.0 * sc),
            Align2::CENTER_CENTER,
            "LOOM3",
            font_ui_bold((15.5 * sc).clamp(13.0, 20.0)),
            acid_col,
        );
        pp.text(
            Pos2::new(brand_rect.center().x, brand_rect.min.y + 30.0 * sc),
            Align2::CENTER_CENTER,
            "DIODE ACID",
            font_mono((7.5 * sc).clamp(6.5, 9.5)),
            pal.lgray,
        );
        let wave_box = Rect::from_center_size(
            Pos2::new(brand_rect.center().x, brand_rect.center().y + 15.0 * sc),
            Vec2::new(brand_w - 22.0 * sc, 20.0 * sc),
        );
        pp.rect_filled(wave_box, 0.0, Color32::from_rgb(0x04, 0x08, 0x0A));
        pp.rect_stroke(wave_box, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
        let wpts = if patch.waveform == 0 {
            vec![
                Pos2::new(wave_box.min.x + 4.0, wave_box.max.y - 4.0),
                Pos2::new(wave_box.center().x, wave_box.min.y + 4.0),
                Pos2::new(wave_box.center().x, wave_box.max.y - 4.0),
                Pos2::new(wave_box.max.x - 4.0, wave_box.min.y + 4.0),
            ]
        } else {
            vec![
                Pos2::new(wave_box.min.x + 4.0, wave_box.max.y - 4.0),
                Pos2::new(wave_box.min.x + 4.0, wave_box.min.y + 4.0),
                Pos2::new(wave_box.center().x, wave_box.min.y + 4.0),
                Pos2::new(wave_box.center().x, wave_box.max.y - 4.0),
                Pos2::new(wave_box.max.x - 4.0, wave_box.max.y - 4.0),
            ]
        };
        pp.add(egui::Shape::line(
            wpts.clone(),
            Stroke::new(3.5_f32, mix(acid_col, pal.black, 0.65)),
        ));
        pp.add(egui::Shape::line(wpts, Stroke::new(1.6_f32, acid_col)));
        pp.text(
            Pos2::new(brand_rect.center().x, brand_rect.max.y - 10.0 * sc),
            Align2::CENTER_CENTER,
            format!(
                "{}  T{:+}",
                if patch.waveform == 0 { "SAW" } else { "SQR" },
                patch.tuning
            ),
            font_mono((8.0 * sc).clamp(7.0, 10.0)),
            pal.yellow,
        );

        // Live GATE / ACC / SLD status LEDs on the faceplate.
        let (led_gate, led_acc, led_sld) =
            if eng.playing && eng.pattern_index == pat_idx && !app.reduced_motion {
                let cur_pg = (eng.row / grid_dom::GRID_STEPS).min(pages.saturating_sub(1));
                let cur_st = eng.row % grid_dom::GRID_STEPS;
                let a =
                    grid_dom::read_acid_step(module, grid_idx, pat_idx, col_idx, cur_pg, cur_st);
                (a.gate == grid_dom::AcidGate::Hit, a.accent, a.slide)
            } else {
                (false, false, false)
            };
        for (li, (lbl, on, col)) in [
            ("G", led_gate, pal.lgreen),
            ("A", led_acc, acid_col),
            ("S", led_sld, pal.lcyan),
        ]
        .into_iter()
        .enumerate()
        {
            let lx = brand_rect.min.x + 10.0 * sc + li as f32 * 36.0 * sc;
            let ly = brand_rect.min.y + 38.0 * sc;
            let lr = Rect::from_min_size(Pos2::new(lx, ly), Vec2::new(7.0 * sc, 6.0 * sc));
            pp.rect_filled(
                lr,
                0.0,
                if on {
                    col
                } else {
                    Color32::from_rgb(0x1C, 0x16, 0x14)
                },
            );
            pp.rect_stroke(
                lr,
                0.0,
                Stroke::new(1.0_f32, if on { pal.white } else { pal.panel_line_dim }),
            );
            pp.text(
                Pos2::new(lr.max.x + 4.0, lr.center().y),
                Align2::LEFT_CENTER,
                lbl,
                font_mono((6.8 * sc).clamp(6.0, 9.0)),
                if on { col } else { pal.dgray },
            );
        }

        // Live resonant 303 diode filter response curve inside the faceplate!
        let filt_w = (96.0 * sc).clamp(72.0, 118.0).round();
        let filt_rect = Rect::from_min_size(
            Pos2::new(brand_rect.max.x + 8.0, pr.min.y + 10.0),
            Vec2::new(filt_w, plate_h - 20.0),
        );
        pp.rect_filled(filt_rect, 0.0, Color32::from_rgb(0x04, 0x08, 0x0A));
        pp.rect_stroke(
            filt_rect,
            0.0,
            Stroke::new(1.0_f32, mix(acid_col, pal.panel_line_dim, 0.35)),
        );
        let cut_n = (patch.cutoff as f32 / 100.0).clamp(0.05, 0.95);
        let env_n = (patch.env_mod as f32 / 100.0).clamp(0.0, 1.0);
        let res_n = (patch.resonance as f32 / 100.0).clamp(0.0, 1.0);
        let f_inner = filt_rect.shrink(4.0);
        let make_curve = |cut_x: f32| -> Vec<Pos2> {
            (0..=28)
                .map(|i| {
                    let t = i as f32 / 28.0;
                    let dist = t - cut_x;
                    // Smooth lowpass rolloff + resonant diode peak near cutoff.
                    let pass = 1.0 / (1.0 + (dist * 9.0).exp());
                    let peak = res_n * 0.62 * (-(dist * 10.0).powi(2)).exp();
                    let amp = (pass * 0.60 + peak).clamp(0.0, 0.95);
                    Pos2::new(
                        f_inner.min.x + t * f_inner.width(),
                        f_inner.max.y - amp * (f_inner.height() - 10.0),
                    )
                })
                .collect()
        };
        let env_cut = (cut_n + env_n * (1.0 - cut_n) * 0.72).clamp(0.08, 0.97);
        let env_pts = make_curve(env_cut);
        let base_pts = make_curve(cut_n);
        pp.add(egui::Shape::line(
            env_pts,
            Stroke::new(1.0_f32, mix(pal.lcyan, pal.black, 0.25)),
        ));
        pp.add(egui::Shape::line(
            base_pts.clone(),
            Stroke::new(3.0_f32, mix(acid_col, pal.black, 0.65)),
        ));
        pp.add(egui::Shape::line(base_pts, Stroke::new(1.5_f32, acid_col)));
        pp.text(
            Pos2::new(filt_rect.min.x + 4.0, filt_rect.min.y + 6.0),
            Align2::LEFT_CENTER,
            "LPF 24dB",
            font_mono((6.8 * sc).clamp(6.0, 9.0)),
            pal.dgray,
        );
        pp.text(
            Pos2::new(filt_rect.max.x - 4.0, filt_rect.min.y + 6.0),
            Align2::RIGHT_CENTER,
            format!("Q{}", patch.resonance),
            font_mono((6.8 * sc).clamp(6.0, 9.0)),
            pal.lcyan,
        );

        let knobs_rect = Rect::from_min_max(
            Pos2::new(filt_rect.max.x + 8.0, pr.min.y + 6.0),
            Pos2::new(pr.max.x - 8.0, pr.max.y - 6.0),
        );
        let knob_defs = [
            ("CUTOFF", patch.cutoff, acid_col, 48),
            ("RESON.", patch.resonance, pal.lcyan, 55),
            ("ENV MOD", patch.env_mod, acid_col, 62),
            ("DECAY", patch.decay, pal.yellow, 44),
            ("ACCENT", patch.accent, pal.lred, 60),
            ("DRIVE", patch.drive, mapped(app.theme, 0xFF5533), 35),
        ];
        let k_radius = (knobs_rect.height() * 0.25).clamp(16.0, 26.0).round();
        let mut k_ui = ui.new_child(egui::UiBuilder::new().max_rect(knobs_rect));
        k_ui.horizontal_centered(|ui| {
            let slot_w = (knobs_rect.width() / knob_defs.len() as f32).max(60.0);
            ui.spacing_mut().item_spacing.x = (slot_w
                - (k_radius * 2.0 + 22.0 * sc).max(58.0 * sc))
            .max(2.0)
            .floor();
            for (idx, (label, val, accent, def_v)) in knob_defs.into_iter().enumerate() {
                let ev = rotary_knob_ex(
                    ui,
                    ("acid_knob", idx),
                    label,
                    &format!("{val}%"),
                    val as i32,
                    0,
                    100,
                    accent,
                    k_radius,
                    pal,
                    sc,
                    Some(def_v),
                    false,
                );
                let undo_id = ui.id().with(("acid_knob_before", idx));
                if ev.drag_started {
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(undo_id, eng.module.clone()));
                }
                if let Some(next) = ev.value {
                    if ev.wheel_changed {
                        knob_wheel_change = Some((idx, next as u8));
                    } else {
                        knob_drag_change = Some((idx, next as u8));
                    }
                }
                if ev.drag_stopped {
                    if let Some(before) = ui.ctx().data_mut(|d| d.remove_temp::<Module>(undo_id)) {
                        knob_commit_undo = Some(before);
                    }
                }
            }
        });

        // Horizontal 16-step LOOM3 Grid
        let lbl_w = (50.0 * sc).round();
        let avail_w = (ui.available_width() - lbl_w - 6.0).max(200.0);
        let step_w = (avail_w / grid_dom::GRID_STEPS as f32).floor();
        let play_step = if eng.playing && eng.pattern_index == pat_idx && rows > 0 {
            let bar = eng.row / grid_dom::GRID_STEPS;
            (bar == page).then_some(eng.row % grid_dom::GRID_STEPS)
        } else {
            None
        };
        let lock_res = app.grid_acid_lock_mode;
        let row_heights = [
            (18.0 * sc).round(),
            (22.0 * sc).round(),
            (19.0 * sc).round(),
            (19.0 * sc).round(),
            (19.0 * sc).round(),
            (19.0 * sc).round(),
            (ui.available_height() - 166.0 * sc).clamp(58.0, 120.0),
        ];
        let labels = [
            "STEP",
            "NOTE",
            "OCT",
            "GATE",
            "ACC",
            "SLD",
            if lock_res { "RES" } else { "CUT" },
        ];
        let label_cols = [
            pal.lblue,
            pal.yellow,
            pal.lcyan,
            pal.lgray,
            acid_col,
            pal.lcyan,
            if lock_res { pal.lcyan } else { acid_col },
        ];
        let root_note = grid.root_note(col_idx) as i32;

        let total_h: f32 = row_heights.iter().sum::<f32>() + 12.0;
        let (ga, _) = ui.allocate_exact_size(
            Vec2::new(lbl_w + step_w * grid_dom::GRID_STEPS as f32 + 4.0, total_h),
            Sense::hover(),
        );
        let p = ui.painter();
        let ppp = ui.ctx().pixels_per_point();

        let mut ry = ga.min.y;
        for li in 0..7 {
            let lh = row_heights[li];
            let lr = Rect::from_min_size(Pos2::new(ga.min.x, ry), Vec2::new(lbl_w - 3.0, lh));
            p.rect_filled(lr, 0.0, pal.panel_bg2);
            p.rect_stroke(
                lr,
                0.0,
                Stroke::new(
                    1.0_f32,
                    if li == 6 {
                        label_cols[li]
                    } else {
                        pal.panel_line_dim
                    },
                ),
            );
            if li == 6 {
                p.text(
                    Pos2::new(lr.center().x, lr.min.y + lh * 0.28),
                    Align2::CENTER_CENTER,
                    labels[li],
                    font_mono((mono_fs - 1.5).max(8.0)),
                    label_cols[li],
                );
                p.text(
                    Pos2::new(lr.center().x, lr.min.y + lh * 0.54),
                    Align2::CENTER_CENTER,
                    if lock_res { "Yxx" } else { "Zxx" },
                    font_mono((mono_fs - 2.0).max(7.5)),
                    pal.lgray,
                );
                p.text(
                    Pos2::new(lr.center().x, lr.min.y + lh * 0.78),
                    Align2::CENTER_CENTER,
                    "[flip]",
                    font_mono((mono_fs - 2.5).max(7.0)),
                    pal.dgray,
                );
                let lresp = ui.interact(lr, ui.id().with("acid_lock_flip"), Sense::click());
                if lresp.clicked() {
                    act = Some(Action::GridAcidLockModeToggle);
                }
            } else {
                p.text(
                    lr.center(),
                    Align2::CENTER_CENTER,
                    labels[li],
                    font_mono((mono_fs - 1.5).max(8.0)),
                    label_cols[li],
                );
            }

            for step in 0..grid_dom::GRID_STEPS {
                let sx = ga.min.x + lbl_w + step as f32 * step_w;
                let cr = Rect::from_min_size(Pos2::new(sx, ry), Vec2::new(step_w - 2.0, lh));
                let pat_row = grid_dom::step_row(page, step);
                let valid = pat_row < rows;
                let is_cursor = step == app.grid_row;
                let is_play = valid && play_step == Some(step);
                let sdata =
                    grid_dom::read_acid_step(module, grid_idx, pat_idx, col_idx, page, step);
                let is_hit = sdata.gate == grid_dom::AcidGate::Hit;
                let is_off = sdata.gate == grid_dom::AcidGate::Off;
                let beat_group = (step / 4) % 2 == 0;
                let is_beat = step % 4 == 0;
                let beat_bg = if !valid {
                    mix(pal.scope_bg, pal.black, 0.45)
                } else if is_beat {
                    if beat_group {
                        pal.row_bar
                    } else {
                        pal.row_beat
                    }
                } else if beat_group {
                    mix(pal.row_even, pal.row_beat, 0.30)
                } else {
                    mix(pal.row_even, pal.black, 0.14)
                };
                let bg = if !valid {
                    beat_bg
                } else if is_play {
                    pal.play_row_bg
                } else if is_cursor {
                    mix(beat_bg, pal.select_bg, 0.32)
                } else {
                    beat_bg
                };

                match li {
                    0 => {
                        let sbg = if is_play {
                            pal.play_row_bg
                        } else if is_cursor {
                            mix(beat_bg, pal.yellow, 0.22)
                        } else {
                            beat_bg
                        };
                        p.rect_filled(cr, 0.0, sbg);
                        if is_play {
                            p.rect_filled(
                                Rect::from_min_size(cr.min, Vec2::new(3.5, lh)),
                                0.0,
                                pal.lred,
                            );
                        }
                        p.rect_stroke(
                            if is_cursor { cr.shrink(0.5) } else { cr },
                            0.0,
                            Stroke::new(
                                if is_cursor { 1.5_f32 } else { 1.0_f32 },
                                if is_cursor {
                                    pal.yellow
                                } else if is_play {
                                    mix(pal.lred, pal.yellow, 0.35)
                                } else if is_beat {
                                    mix(pal.panel_line_dim, pal.lblue, 0.35)
                                } else {
                                    pal.panel_line_dim
                                },
                            ),
                        );
                        p.text(
                            cr.center(),
                            Align2::CENTER_CENTER,
                            format!("{:02}", step + 1),
                            font_mono((mono_fs - 2.0).max(8.0)),
                            if is_play {
                                pal.white
                            } else if is_cursor {
                                pal.yellow
                            } else if is_beat {
                                acid_col
                            } else {
                                pal.lgray
                            },
                        );
                    }
                    1 => {
                        let resp = ui.interact(
                            cr,
                            ui.id().with(("acid_note", step)),
                            Sense::click_and_drag(),
                        );
                        p.rect_filled(
                            cr,
                            0.0,
                            if is_hit {
                                mix(pal.scope_bg, acid_col, 0.30)
                            } else if is_off {
                                mix(pal.scope_bg, pal.red, 0.16)
                            } else {
                                bg
                            },
                        );
                        p.rect_stroke(
                            cr,
                            0.0,
                            Stroke::new(
                                1.0_f32,
                                if is_cursor {
                                    pal.yellow
                                } else if resp.hovered() {
                                    pal.white
                                } else if is_hit {
                                    acid_col
                                } else {
                                    pal.panel_line_dim
                                },
                            ),
                        );
                        let txt = if is_hit {
                            note_to_string(sdata.note)
                        } else if is_off {
                            "OFF".into()
                        } else {
                            "---".into()
                        };
                        p.text(
                            cr.center(),
                            Align2::CENTER_CENTER,
                            txt,
                            font_mono((mono_fs - 2.0).max(8.0)),
                            if is_hit {
                                pal.yellow
                            } else if is_off {
                                pal.lred
                            } else {
                                pal.dgray
                            },
                        );
                        let note_drag_id = ui.id().with(("acid_note_drag", step));
                        if valid && resp.drag_started() {
                            let start_note = if is_hit {
                                sdata.note
                            } else {
                                grid.root_note(col_idx)
                            };
                            let start_y = resp
                                .interact_pointer_pos()
                                .map(|pt| pt.y)
                                .unwrap_or(cr.center().y);
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(
                                    note_drag_id,
                                    (start_y, start_note, start_note, eng.module.clone()),
                                );
                            });
                            app.grid_row = step;
                        }
                        if valid && resp.dragged() {
                            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                if let Some((start_y, start_note, _, before_mod)) = ui
                                    .ctx()
                                    .data(|d| d.get_temp::<(f32, u8, u8, Module)>(note_drag_id))
                                {
                                    app.grid_acid_set_note(step, start_note, false);
                                    ui.ctx().data_mut(|d| {
                                        d.insert_temp(
                                            note_drag_id,
                                            (start_y, start_note, start_note, before_mod),
                                        );
                                    });
                                    dirty = true;
                                }
                            } else if let Some((start_y, start_note, last_note, before_mod)) = ui
                                .ctx()
                                .data(|d| d.get_temp::<(f32, u8, u8, Module)>(note_drag_id))
                            {
                                if let Some(pos) = resp.interact_pointer_pos() {
                                    let delta =
                                        ((start_y - pos.y) / (6.0 * sc).max(4.0)).round() as i32;
                                    let target = (start_note as i32 + delta).clamp(1, 96) as u8;
                                    if target != last_note {
                                        app.grid_acid_set_note(step, target, false);
                                        ui.ctx().data_mut(|d| {
                                            d.insert_temp(
                                                note_drag_id,
                                                (start_y, start_note, target, before_mod),
                                            );
                                        });
                                        dirty = true;
                                    }
                                }
                            }
                        } else if valid && resp.drag_stopped() {
                            if let Some((_, start_note, last_note, before_mod)) = ui
                                .ctx()
                                .data_mut(|d| d.remove_temp::<(f32, u8, u8, Module)>(note_drag_id))
                            {
                                if last_note != start_note {
                                    app.record_module_undo_labeled(before_mod, "acid pitch");
                                    dirty = true;
                                }
                            }
                        } else if valid && resp.clicked() {
                            app.grid_row = step;
                            app.grid_acid_step_note(
                                step,
                                if ui.input(|i| i.modifiers.shift) {
                                    -1
                                } else {
                                    1
                                },
                            );
                            dirty = true;
                        } else if valid && resp.secondary_clicked() {
                            app.grid_row = step;
                            app.grid_acid_set_gate_off(step);
                            dirty = true;
                        }
                        if valid && resp.hovered() {
                            let sy = ui.input(|i| i.smooth_scroll_delta.y);
                            let steps = scroll_wheel_steps(ui, ("acid_note_wheel", step), sy);
                            if steps != 0 {
                                app.grid_row = step;
                                app.grid_acid_step_note(step, if steps > 0 { 1 } else { -1 });
                                dirty = true;
                            }
                        }
                    }
                    2 => {
                        let resp =
                            ui.interact(cr, ui.id().with(("acid_oct", step)), Sense::click());
                        let rel = sdata.note as i32 - root_note;
                        let oct_txt = if !is_hit {
                            "."
                        } else if rel >= 6 {
                            "+1"
                        } else if rel <= -6 {
                            "-1"
                        } else {
                            "0"
                        };
                        let oct_bg = if is_hit && rel.abs() >= 6 {
                            mix(pal.scope_bg, pal.lcyan, 0.22)
                        } else {
                            bg
                        };
                        let oct_fg = if !is_hit {
                            pal.dgray
                        } else if rel >= 6 {
                            pal.yellow
                        } else if rel <= -6 {
                            pal.lcyan
                        } else {
                            pal.lgray
                        };
                        p.rect_filled(cr, 0.0, oct_bg);
                        p.rect_stroke(
                            cr,
                            0.0,
                            Stroke::new(
                                1.0_f32,
                                if is_cursor {
                                    pal.yellow
                                } else {
                                    pal.panel_line_dim
                                },
                            ),
                        );
                        p.text(
                            cr.center(),
                            Align2::CENTER_CENTER,
                            oct_txt,
                            font_mono((mono_fs - 2.0).max(8.0)),
                            oct_fg,
                        );
                        if valid && resp.clicked() {
                            app.grid_row = step;
                            act = Some(Action::GridAcidCycleOctave(step));
                        }
                    }
                    3 => {
                        let resp =
                            ui.interact(cr, ui.id().with(("acid_gate", step)), Sense::click());
                        let gbg = if is_hit {
                            mix(pal.scope_bg, pal.lgreen, 0.32)
                        } else if is_off {
                            mix(pal.scope_bg, pal.red, 0.25)
                        } else {
                            bg
                        };
                        p.rect_filled(cr, 0.0, gbg);
                        p.rect_stroke(
                            cr,
                            0.0,
                            Stroke::new(
                                1.0_f32,
                                if is_cursor {
                                    pal.yellow
                                } else if is_hit {
                                    pal.lgreen
                                } else if is_off {
                                    pal.lred
                                } else {
                                    pal.panel_line_dim
                                },
                            ),
                        );
                        p.text(
                            cr.center(),
                            Align2::CENTER_CENTER,
                            if is_hit {
                                "HIT"
                            } else if is_off {
                                "OFF"
                            } else {
                                "TIE"
                            },
                            font_mono((mono_fs - 2.5).max(7.5)),
                            if is_hit {
                                pal.lgreen
                            } else if is_off {
                                pal.lred
                            } else {
                                pal.dgray
                            },
                        );
                        if valid && resp.clicked() {
                            app.grid_row = step;
                            act = Some(Action::GridAcidCycleGate(step));
                        } else if valid && resp.secondary_clicked() {
                            app.grid_row = step;
                            app.grid_acid_set_gate_off(step);
                            dirty = true;
                        }
                    }
                    4 => {
                        let resp =
                            ui.interact(cr, ui.id().with(("acid_acc", step)), Sense::click());
                        let on = is_hit && sdata.accent;
                        p.rect_filled(
                            cr,
                            0.0,
                            if on {
                                mix(pal.scope_bg, acid_col, 0.55)
                            } else {
                                bg
                            },
                        );
                        p.rect_stroke(
                            cr,
                            0.0,
                            Stroke::new(
                                1.0_f32,
                                if is_cursor {
                                    pal.yellow
                                } else if on {
                                    acid_col
                                } else {
                                    pal.panel_line_dim
                                },
                            ),
                        );
                        if on {
                            p.text(
                                cr.center(),
                                Align2::CENTER_CENTER,
                                "!",
                                font_mono(mono_fs - 1.0),
                                pal.white,
                            );
                        }
                        if valid && resp.clicked() {
                            app.grid_row = step;
                            act = Some(Action::GridAcidToggleAccent(step));
                        }
                    }
                    5 => {
                        let resp =
                            ui.interact(cr, ui.id().with(("acid_sld", step)), Sense::click());
                        let on = is_hit && sdata.slide;
                        p.rect_filled(
                            cr,
                            0.0,
                            if on {
                                mix(pal.scope_bg, pal.lcyan, 0.45)
                            } else {
                                bg
                            },
                        );
                        p.rect_stroke(
                            cr,
                            0.0,
                            Stroke::new(
                                1.0_f32,
                                if is_cursor {
                                    pal.yellow
                                } else if on {
                                    pal.lcyan
                                } else {
                                    pal.panel_line_dim
                                },
                            ),
                        );
                        if on {
                            p.text(
                                cr.center(),
                                Align2::CENTER_CENTER,
                                "~",
                                font_mono(mono_fs - 1.0),
                                pal.white,
                            );
                        }
                        if valid && resp.clicked() {
                            app.grid_row = step;
                            act = Some(Action::GridAcidToggleSlide(step));
                        }
                    }
                    _ => {
                        let resp = ui.interact(
                            cr,
                            ui.id().with(("acid_lock", step)),
                            Sense::click_and_drag(),
                        );
                        p.rect_filled(cr, 0.0, bg);
                        let val = if lock_res {
                            sdata.lock_res
                        } else {
                            sdata.lock_cutoff
                        };
                        let other_lock = if lock_res {
                            sdata.lock_cutoff.is_some()
                        } else {
                            sdata.lock_res.is_some()
                        };
                        let other_col = if lock_res { acid_col } else { pal.lcyan };
                        let blocked = is_hit && sdata.accent && sdata.slide;
                        if blocked {
                            p.text(
                                cr.center(),
                                Align2::CENTER_CENTER,
                                "300",
                                font_mono((mono_fs - 2.0).max(7.5)),
                                pal.dgray,
                            );
                        } else if let Some(v) = val {
                            let inner_h = (cr.height() - 16.0 * sc).max(6.0);
                            let h = (inner_h * (v as f32 / 100.0)).clamp(2.0, inner_h);
                            p.rect_filled(
                                Rect::from_min_size(
                                    Pos2::new(cr.min.x + 3.0, cr.max.y - 2.0 - h),
                                    Vec2::new((cr.width() - 6.0).max(2.0), h),
                                ),
                                0.0,
                                label_cols[li],
                            );
                            p.text(
                                Pos2::new(cr.center().x, cr.min.y + 8.0 * sc),
                                Align2::CENTER_CENTER,
                                format!("{v:02}"),
                                font_mono((mono_fs - 2.0).max(7.5)),
                                pal.white,
                            );
                        } else {
                            p.text(
                                cr.center(),
                                Align2::CENTER_CENTER,
                                "--",
                                font_mono((mono_fs - 2.0).max(7.5)),
                                mix(pal.dgray, pal.scope_bg, 0.45),
                            );
                        }
                        if !blocked && other_lock {
                            p.rect_filled(
                                Rect::from_min_size(
                                    Pos2::new(cr.max.x - 5.0, cr.min.y + 2.0),
                                    Vec2::splat(3.0),
                                ),
                                0.0,
                                other_col,
                            );
                        }
                        p.rect_stroke(
                            cr,
                            0.0,
                            Stroke::new(
                                1.0_f32,
                                if is_cursor {
                                    pal.yellow
                                } else if val.is_some() {
                                    label_cols[li]
                                } else {
                                    pal.panel_line_dim
                                },
                            ),
                        );

                        let lock_undo_id = ui.id().with(("acid_lock_before", step));
                        if valid && resp.drag_started() {
                            ui.ctx()
                                .data_mut(|d| d.insert_temp(lock_undo_id, eng.module.clone()));
                        }
                        if valid && (resp.clicked() || resp.dragged()) {
                            if let Some(pos) = resp.interact_pointer_pos() {
                                app.grid_row = step;
                                let f = (1.0 - (pos.y - cr.min.y) / cr.height().max(1.0))
                                    .clamp(0.0, 1.0);
                                let v = (f * 100.0).round() as u8;
                                if resp.clicked() {
                                    lock_change = Some((step, Some(v)));
                                } else {
                                    app.grid_acid_set_lock(step, Some(v), false);
                                    dirty = true;
                                }
                            }
                        } else if valid && resp.secondary_clicked() {
                            lock_change = Some((step, None));
                        }
                        if valid && resp.drag_stopped() {
                            if let Some(before) =
                                ui.ctx().data_mut(|d| d.remove_temp::<Module>(lock_undo_id))
                            {
                                app.record_module_undo_labeled(before, "acid lock");
                                dirty = true;
                            }
                        }
                        if valid && resp.hovered() {
                            let sy = ui.input(|i| i.smooth_scroll_delta.y);
                            let steps = scroll_wheel_steps(ui, ("acid_lock_wheel", step), sy);
                            if steps != 0 {
                                let base = val.unwrap_or(50) as i32;
                                let next =
                                    (base + if steps > 0 { 4 } else { -4 }).clamp(0, 100) as u8;
                                lock_change = Some((step, Some(next)));
                            }
                        }
                    }
                }
            }
            ry += lh + 2.0;
        }
        // Crisp 4-step beat-division vertical hairlines and horizontal section dividers.
        let grid_bot = ry - 2.0;
        for beat_step in [4usize, 8, 12] {
            let dx = snap_px(ga.min.x + lbl_w + beat_step as f32 * step_w - 1.0, ppp) + 0.5;
            p.line_segment(
                [Pos2::new(dx, ga.min.y), Pos2::new(dx, grid_bot)],
                Stroke::new(
                    1.0_f32,
                    if beat_step == 8 {
                        mix(pal.panel_line_dim, pal.lblue, 0.30)
                    } else {
                        pal.panel_line_dim
                    },
                ),
            );
        }
        let acid_w = lbl_w + step_w * grid_dom::GRID_STEPS as f32 - 2.0;
        let mut div_y = ga.min.y;
        for li in 0..7 {
            div_y += row_heights[li] + 2.0;
            if li == 0 || li == 5 {
                let hy = snap_px(div_y - 1.0, ppp) + 0.5;
                p.line_segment(
                    [Pos2::new(ga.min.x, hy), Pos2::new(ga.min.x + acid_w, hy)],
                    Stroke::new(1.0_f32, pal.panel_line_dim),
                );
            }
        }

        ui.label(
            egui::RichText::new(
                "ACID VIEW (horizontal 16-step) - click STEP to return to the column GRID",
            )
            .font(font_ui((fs - 1.5).max(8.5)))
            .color(acid_col),
        );
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(
                    "Drag knobs=filter  Drag NOTE=pitch  Drag CUT/RES=Zxx/Yxx  RClick GATE=OFF",
                )
                .font(font_ui((fs - 1.5).max(8.5)))
                .color(pal.dgray),
            );
        });
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Space=preview  Arrows=move  Enter=HIT/TIE  Sh+A/S=ACC/SLD")
                    .font(font_ui((fs - 1.5).max(8.5)))
                    .color(pal.dgray),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "CH{:02} I{ins_num:02X} P{pat_idx:02X} PG {}/{pages}",
                        ch + 1,
                        page + 1
                    ))
                    .font(font_mono((mono_fs - 1.5).max(8.5)))
                    .color(pal.lcyan),
                );
            });
        });
    });

    if let Some((kidx, val)) = knob_drag_change {
        app.grid_acid_apply_param(acid_param_for_knob(kidx), val as i32);
        dirty = true;
    }
    if let Some(before) = knob_commit_undo {
        if grid_dom::acid_instrument_patch(&before, ins_num).map(|(_, p)| p)
            != grid_dom::acid_instrument_patch(&eng.module, ins_num).map(|(_, p)| p)
        {
            app.record_module_undo_labeled(before, "LOOM3 knob");
        }
        dirty = true;
    }
    if let Some((kidx, val)) = knob_wheel_change {
        let before = eng.module.clone();
        if app.grid_acid_apply_param(acid_param_for_knob(kidx), val as i32) {
            app.record_module_undo_labeled(before, "LOOM3 knob");
        }
        dirty = true;
    }
    if let Some((step, val)) = lock_change {
        app.grid_acid_set_lock(step, val, true);
        dirty = true;
    }
    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}
