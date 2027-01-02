//! Native real-resolution Instrument Editor screen (`F3 INST`).
//!
//! Hardware-inspired classic tracker aesthetic on `eframe`/`egui`:
//! - Recessed `scope_bg` display wells with razor-sharp 1px pixel-snapped borders.
//! - Studio `meter_drag_cell` numeric controls with live progress bars and full
//!   drag / Shift-fine / click-to-type editing.
//! - Interactive Envelope editor with shaded curve fill, sustain/loop guides,
//!   axis ticks, and live hover coordinate readout.
//! - Piano-shaded 96-note Sample Map with octave/note headers and per-layer hues.
//! - Structured 16-slot hardware Layer Rack with volume mini-bars and colored type
//!   badges, paired with an adaptive Layer Inspector (generator mini-gauges or
//!   sample specs + loop matrix).
//! - Pro two-tone teal/cyan Layer Preview waveform with loop-region shading,
//!   dashed loop markers, and shadowed yellow playhead.

use std::sync::Arc;

use egui::{Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};

use crate::engine::Engine;
use crate::model::{
    bend_curve_for_drag, simplify_curve_points, EnvelopeFlag, LoopType, Sample,
    MAX_ENVELOPE_POINTS, MAX_SAMPLES_PER_INSTRUMENT,
};
use crate::synth::SoundModel;
use crate::ui::app::{Action, App, EnvKind, InstrumentTab, NumField};
use crate::ui::layout::{env_graph_ticks, env_point_px, env_px_to_point};

use crate::ui_gpu::curve_editor::{
    append_curve_segment, curve_segment_midpoint, draw_curve_diamond, draw_curve_fill,
    hit_curve_segment,
};
use crate::ui_gpu::shell::{
    frac_to_permille, load_panel_layout, panel_splitter, resolve_split_px, store_panel_layout,
    SplitterEvent,
};
use crate::ui_gpu::theme::{
    classic_group_accent, font_mono, font_ui, font_ui_bold, mapped, mix, snap_px, snap_rect,
    Palette,
};
use crate::ui_gpu::widgets::{badge, bevel_button, panel_frame, scroll_wheel_steps};

const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
const IS_BLACK_KEY: [bool; 12] = [
    false, true, false, true, false, false, true, false, true, false, true, false,
];

fn sample_badge(s: &Sample, pal: &Palette, app: &App) -> (&'static str, Color32) {
    match s.generator.as_deref().map(|g| g.model) {
        Some(SoundModel::Synth) => ("SY", pal.lcyan),
        Some(SoundModel::Drum) => ("DR", pal.lcyan),
        Some(SoundModel::Fx) => ("FX", pal.lcyan),
        Some(SoundModel::Sid) => ("SD", pal.lgreen),
        Some(SoundModel::Acid) => ("L3", mapped(app.theme, 0xFF8833)),
        Some(SoundModel::Studio) => ("ST", mapped(app.theme, 0x55E6FF)),
        None => ("AU", pal.white),
    }
}

fn generator_long_label(model: SoundModel) -> &'static str {
    match model {
        SoundModel::Synth => "SYNTH GENERATOR",
        SoundModel::Drum => "DRUM GENERATOR",
        SoundModel::Fx => "FX GENERATOR",
        SoundModel::Sid => "CHIPTUNE / SID",
        SoundModel::Acid => "LOOM3 ACID",
        SoundModel::Studio => "STUDIO LIVE",
    }
}

fn generator_color(model: SoundModel, pal: &Palette, app: &App) -> Color32 {
    match model {
        SoundModel::Synth | SoundModel::Drum | SoundModel::Fx => pal.lcyan,
        SoundModel::Sid => pal.lgreen,
        SoundModel::Acid => mapped(app.theme, 0xFF8833),
        SoundModel::Studio => mapped(app.theme, 0x55E6FF),
    }
}

fn layer_hue(theme: crate::ui::theme::Theme, idx: usize) -> Color32 {
    classic_group_accent(theme, idx)
}

struct FieldEvent {
    update: Option<(NumField, i32)>,
    undo_commit: Option<(crate::model::Module, &'static str)>,
}

fn configure_hex_drag(dv: egui::DragValue<'_>, field: NumField) -> egui::DragValue<'_> {
    match field {
        NumField::Fadeout => dv
            .custom_formatter(|n, _| format!("{:03X}", (n.round() as i32).clamp(0, 0x0FFF)))
            .custom_parser(|s| {
                let t = s
                    .trim()
                    .trim_start_matches("0x")
                    .trim_start_matches("0X")
                    .trim_end_matches(['h', 'H']);
                i32::from_str_radix(t, 16)
                    .ok()
                    .map(|v| v.clamp(0, 0x0FFF) as f64)
            }),
        NumField::VibSweep | NumField::VibDepth | NumField::VibRate => dv
            .custom_formatter(|n, _| format!("{:02X}", (n.round() as i32).clamp(0, 0xFF)))
            .custom_parser(|s| {
                let t = s
                    .trim()
                    .trim_start_matches("0x")
                    .trim_start_matches("0X")
                    .trim_end_matches(['h', 'H']);
                i32::from_str_radix(t, 16)
                    .ok()
                    .map(|v| v.clamp(0, 0xFF) as f64)
            }),
        NumField::SmpFinetune => dv
            .custom_formatter(|n, _| {
                format!("{:02X}", (n.round() as i32).clamp(-128, 127) as i8 as u8)
            })
            .custom_parser(|s| {
                let t = s
                    .trim()
                    .trim_start_matches("0x")
                    .trim_start_matches("0X")
                    .trim_end_matches(['h', 'H']);
                u8::from_str_radix(t, 16).ok().map(|b| (b as i8) as f64)
            }),
        _ => dv,
    }
}

fn hint_on_hover(resp: &egui::Response, app: &mut App, action: &Action) {
    if resp.hovered() {
        app.hover_hint = app.hotspot_hint(action);
    }
}

fn set_hint_on_hover(resp: &egui::Response, app: &mut App, msg: &str) {
    if resp.hovered() {
        app.hover_hint = Some(msg.to_string());
    }
}

/// Studio-style recessed numeric control with left label, right-aligned
/// borderless `DragValue` (supports drag, Shift-fine, and click-to-type), and
/// a crisp bottom value bar. Tracks one undo snapshot per drag / text-edit session.
#[allow(clippy::too_many_arguments)]
fn meter_drag_cell(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    eng: &Engine,
    label: &str,
    field: NumField,
    range: std::ops::RangeInclusive<i32>,
    accent: Color32,
    enabled: bool,
    hint: &str,
    pal: &Palette,
    fs: f32,
    ppp: f32,
) -> FieldEvent {
    let rect = snap_rect(rect, ppp);
    let cur = app.num_field_value(eng, field);
    let mut val = cur;
    let r_min = *range.start();
    let r_max = *range.end();
    let span = (r_max - r_min).max(1) as f32;
    let frac = ((cur - r_min) as f32 / span).clamp(0.0, 1.0);

    let hovered = ui.rect_contains_pointer(rect);
    if hovered {
        app.hover_hint = Some(hint.to_string());
    }
    let p = ui.painter();
    let bg = if enabled {
        if hovered {
            mix(pal.scope_bg, pal.select_bg, 0.28)
        } else {
            pal.scope_bg
        }
    } else {
        mix(pal.scope_bg, pal.black, 0.4)
    };
    let border = if !enabled {
        mix(pal.panel_line_dim, pal.scope_bg, 0.45)
    } else if hovered {
        pal.yellow
    } else {
        pal.panel_line_dim
    };
    p.rect_filled(rect, 0.0, bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );

    // Bottom meter track + fill.
    let bar_h = 2.0;
    let bar_y = rect.max.y - bar_h - 1.0;
    let bar_w = (rect.width() - 4.0).max(1.0);
    p.rect_filled(
        Rect::from_min_size(Pos2::new(rect.min.x + 2.0, bar_y), Vec2::new(bar_w, bar_h)),
        0.0,
        mix(pal.scope_bg, pal.panel_line_dim, 0.4),
    );
    if enabled && frac > 0.001 {
        let fill_col = if hovered { pal.yellow } else { accent };
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.min.x + 2.0, bar_y),
                Vec2::new((bar_w * frac).max(1.0), bar_h),
            ),
            0.0,
            fill_col,
        );
    }

    p.text(
        Pos2::new(rect.min.x + 5.0, rect.center().y - 1.0),
        Align2::LEFT_CENTER,
        label,
        font_mono((fs - 1.5).max(8.0)),
        if !enabled {
            mix(pal.dgray, pal.scope_bg, 0.4)
        } else if hovered {
            pal.yellow
        } else {
            pal.lgray
        },
    );

    let val_rect = Rect::from_min_max(
        Pos2::new(
            rect.min.x + (rect.width() * 0.40).max(26.0),
            rect.min.y + 1.0,
        ),
        Pos2::new(rect.max.x - 3.0, bar_y - 1.0),
    );
    let mut ev = FieldEvent {
        update: None,
        undo_commit: None,
    };
    let mut v_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(val_rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    v_ui.style_mut().visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
    v_ui.style_mut().visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v_ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    v_ui.style_mut().visuals.widgets.hovered.bg_fill = Color32::TRANSPARENT;
    v_ui.style_mut().visuals.widgets.hovered.weak_bg_fill = Color32::TRANSPARENT;
    v_ui.style_mut().visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    v_ui.style_mut().visuals.widgets.active.bg_fill = mix(pal.select_bg, pal.scope_bg, 0.35);
    v_ui.style_mut().visuals.widgets.active.weak_bg_fill = mix(pal.select_bg, pal.scope_bg, 0.35);
    v_ui.style_mut().visuals.widgets.active.bg_stroke = Stroke::NONE;
    v_ui.style_mut().visuals.override_text_color = Some(if !enabled {
        pal.dgray
    } else if hovered {
        pal.yellow
    } else {
        pal.white
    });
    v_ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Button, font_mono((fs - 0.5).max(9.0)));
    v_ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Body, font_mono((fs - 0.5).max(9.0)));
    v_ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Monospace, font_mono((fs - 0.5).max(9.0)));

    let dv = configure_hex_drag(
        egui::DragValue::new(&mut val)
            .range(range)
            .speed(if span > 512.0 { 4.0 } else { 1.0 }),
        field,
    );
    let resp = v_ui.add_enabled(enabled, dv);
    if enabled {
        let undo_id = resp.id.with("lt_num_undo");
        let start_edit = resp.drag_started() || resp.gained_focus();
        let end_edit = resp.drag_stopped() || resp.lost_focus();
        let in_session = resp.dragged() || resp.has_focus() || end_edit;
        if start_edit {
            ui.ctx().data_mut(|d| {
                if d.get_temp::<(std::sync::Arc<crate::model::Module>, i32)>(undo_id)
                    .is_none()
                {
                    d.insert_temp(undo_id, (std::sync::Arc::new(eng.module.clone()), cur));
                }
            });
        }
        if resp.changed() && val != cur {
            if in_session {
                ui.ctx().data_mut(|d| {
                    if d.get_temp::<(std::sync::Arc<crate::model::Module>, i32)>(undo_id)
                        .is_none()
                    {
                        d.insert_temp(undo_id, (std::sync::Arc::new(eng.module.clone()), cur));
                    }
                });
            } else {
                ev.undo_commit = Some((eng.module.clone(), field.label()));
            }
            ev.update = Some((field, val));
        }
        if end_edit {
            let final_val = if resp.changed() { val } else { cur };
            if let Some((before, start_val)) = ui
                .ctx()
                .data_mut(|d| d.remove_temp::<(std::sync::Arc<crate::model::Module>, i32)>(undo_id))
            {
                if final_val != start_val {
                    ev.undo_commit = Some(((*before).clone(), field.label()));
                }
            }
        }
    }
    ev
}

/// Compact section label with subtle trailing hairline rule.
fn section_header(
    p: &egui::Painter,
    x: f32,
    y: f32,
    w: f32,
    title: &str,
    fg: Color32,
    pal: &Palette,
    fs: f32,
) {
    let galley = p.layout_no_wrap(title.to_string(), font_ui_bold(fs), fg);
    let tw = galley.size().x;
    p.galley(Pos2::new(x, y - galley.size().y * 0.5), galley, fg);
    let lx = x + tw + 6.0;
    if lx < x + w - 4.0 {
        p.line_segment(
            [Pos2::new(lx, y), Pos2::new(x + w, y)],
            Stroke::new(1.0_f32, pal.panel_line_dim),
        );
    }
}

/// Crisp segmented pill toggle button.
#[allow(clippy::too_many_arguments)]
fn flag_pill(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    active: bool,
    accent: Color32,
    pal: &Palette,
    fs: f32,
    ppp: f32,
) -> egui::Response {
    let rect = snap_rect(rect, ppp);
    let resp = ui.allocate_rect(rect, Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();
    let bg = if active {
        mix(pal.scope_bg, accent, 0.24)
    } else if hovered {
        mix(pal.scope_bg, pal.panel_line, 0.28)
    } else {
        pal.scope_bg
    };
    let border = if active {
        accent
    } else if hovered {
        pal.lgray
    } else {
        pal.panel_line_dim
    };
    let fg = if active {
        accent
    } else if hovered {
        pal.white
    } else {
        pal.dgray
    };
    p.rect_filled(rect, 0.0, bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    if active {
        p.rect_filled(
            Rect::from_min_size(
                rect.min + Vec2::new(1.0, 1.0),
                Vec2::new(3.0, rect.height() - 2.0),
            ),
            0.0,
            accent,
        );
    }
    p.text(
        rect.center() + Vec2::new(if active { 1.5 } else { 0.0 }, 0.0),
        Align2::CENTER_CENTER,
        label,
        font_ui_bold(fs),
        fg,
    );
    resp
}

pub fn draw_instrument_screen(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) -> bool {
    let ppp = ui.ctx().pixels_per_point();
    let mut dirty = false;
    let mut act: Option<Action> = None;
    let mut field_updates: Vec<(NumField, i32)> = Vec::new();
    let mut undo_commits: Vec<(crate::model::Module, &'static str)> = Vec::new();
    let mut env_mut: Option<EnvOp> = None;
    let mut map_paints: Vec<(usize, bool)> = Vec::new();
    let mut scrub_frame: Option<usize> = None;
    let modal_or_popup = app.dialog.is_some()
        || app.help.overlay.is_some()
        || app.theme_menu_open
        || app.pattern.menu_open
        || app.pattern.chord_type_menu_open
        || app.jam_scale_menu_open
        || app.arranger.slot_menu.is_some()
        || app.grid.note_picker.is_some()
        || app.grid.palette_popup.is_some();

    let module = &eng.module;
    let ins_num = app.current_instrument_number();
    let ins = &module.instruments[(ins_num - 1) as usize];
    let legacy_sid = ins.sid.is_some();
    let layer_count = if legacy_sid { 1 } else { ins.samples.len() };

    let fs = (11.0 * sc).clamp(9.8, 13.5);
    let mono_fs = (10.8 * sc).clamp(9.6, 13.2);
    let bh = (26.0 * sc).clamp(22.0, 30.0).round();
    let header_h = (19.0 * sc).round();
    let gap = 4.0;
    let cell_h = (25.0 * sc).clamp(22.0, 28.0).round();

    // ── Top Instrument Identity Strip ───────────────────────────────────
    let top_h = (bh + 14.0).round();
    let top_rect = snap_rect(
        Rect::from_min_size(rect.min, Vec2::new(rect.width(), top_h)),
        ppp,
    );
    {
        let p = ui.painter();
        p.rect_filled(top_rect, 0.0, pal.panel_bg2);
        p.rect_stroke(
            top_rect,
            0.0,
            Stroke::new(1.0_f32, pal.panel_line),
            egui::StrokeKind::Inside,
        );
        // Subtle top highlight stripe.
        p.line_segment(
            [
                Pos2::new(top_rect.min.x + 1.0, top_rect.min.y + 1.0),
                Pos2::new(top_rect.max.x - 1.0, top_rect.min.y + 1.0),
            ],
            Stroke::new(1.0_f32, mix(pal.panel_line, pal.lcyan, 0.25)),
        );
    }

    let mut top_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(top_rect.shrink2(Vec2::new(7.0, 5.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    top_ui.spacing_mut().item_spacing.x = 4.0;

    // INS index badge well.
    let idx_w = (82.0 * sc).round();
    let (idx_rect, _) = top_ui.allocate_exact_size(Vec2::new(idx_w, bh), Sense::hover());
    let idx_rect = snap_rect(idx_rect, ppp);
    top_ui.painter().rect_filled(idx_rect, 0.0, pal.scope_bg);
    top_ui.painter().rect_stroke(
        idx_rect,
        0.0,
        Stroke::new(1.0_f32, pal.yellow),
        egui::StrokeKind::Inside,
    );
    top_ui.painter().text(
        idx_rect.center(),
        Align2::CENTER_CENTER,
        format!("INS {ins_num:02X}/FF"),
        font_mono(mono_fs),
        pal.yellow,
    );

    let prev_resp = bevel_button(
        &mut top_ui,
        "<",
        pal,
        false,
        Some(pal.white),
        None,
        Vec2::new(22.0 * sc, bh),
        fs,
    );
    set_hint_on_hover(&prev_resp, app, "Previous instrument");
    if prev_resp.clicked() {
        act = Some(Action::InstrPrev);
    }

    // Recessed clickable instrument name well.
    let name_w = (220.0 * sc)
        .clamp(130.0, (top_rect.width() * 0.34).max(130.0))
        .round();
    let (name_rect, name_resp) = top_ui.allocate_exact_size(Vec2::new(name_w, bh), Sense::click());
    let name_rect = snap_rect(name_rect, ppp);
    {
        let p = top_ui.painter();
        p.rect_filled(
            name_rect,
            0.0,
            if name_resp.hovered() {
                mix(pal.scope_bg, pal.select_bg, 0.3)
            } else {
                pal.scope_bg
            },
        );
        p.rect_stroke(
            name_rect,
            0.0,
            Stroke::new(
                1.0_f32,
                if name_resp.hovered() {
                    pal.yellow
                } else {
                    pal.panel_line
                },
            ),
            egui::StrokeKind::Inside,
        );
        let iname = if ins.name.is_empty() {
            "(click to rename)"
        } else {
            ins.name.as_str()
        };
        p.text(
            Pos2::new(name_rect.min.x + 7.0, name_rect.center().y),
            Align2::LEFT_CENTER,
            iname.chars().take(28).collect::<String>(),
            font_ui_bold(fs),
            if ins.name.is_empty() {
                pal.dgray
            } else {
                pal.white
            },
        );
    }
    set_hint_on_hover(&name_resp, app, "Click to rename the current instrument");
    if name_resp.clicked() {
        act = Some(Action::RenameInstrument);
    }

    let next_resp = bevel_button(
        &mut top_ui,
        ">",
        pal,
        false,
        Some(pal.white),
        None,
        Vec2::new(22.0 * sc, bh),
        fs,
    );
    set_hint_on_hover(&next_resp, app, "Next instrument");
    if next_resp.clicked() {
        act = Some(Action::InstrNext);
    }

    // Compact status badges right after the stepper.
    top_ui.add_space(4.0);
    let badge_font = font_mono((fs - 1.5).max(8.0));
    let (br, _) = top_ui.allocate_exact_size(Vec2::new(1.0, bh), Sense::hover());
    let mut bx = br.min.x;
    let by = br.center().y - 7.5;
    let mut status_pills: Vec<(String, Color32)> = Vec::new();
    if legacy_sid {
        status_pills.push(("LEGACY SID".into(), pal.lgreen));
    } else {
        status_pills.push((
            format!(
                "{layer_count} LAYER{}",
                if layer_count == 1 { "" } else { "S" }
            ),
            pal.lcyan,
        ));
    }
    if ins.vol_env.enabled() {
        status_pills.push(("VOL ENV".into(), pal.lgreen));
    }
    if ins.pan_env.enabled() {
        status_pills.push(("PAN ENV".into(), pal.yellow));
    }
    // Count live song usage for this instrument so you know if editing affects patterns.
    let mut use_hits = 0usize;
    let mut use_pats = 0usize;
    for pat in &module.patterns {
        let hits = pat
            .cells
            .iter()
            .filter(|c| c.instrument == ins_num && c.note > 0 && c.note < crate::model::NOTE_OFF)
            .count();
        if hits > 0 {
            use_hits += hits;
            use_pats += 1;
        }
    }
    if use_hits > 0 {
        status_pills.push((format!("{use_hits}× · {use_pats}P"), pal.lcyan));
    } else {
        status_pills.push(("UNUSED".into(), pal.dgray));
    }
    for (lbl, col) in status_pills {
        if bx + 70.0 < top_rect.max.x - 280.0 * sc {
            let r = badge(
                top_ui.painter(),
                Pos2::new(bx, by),
                &lbl,
                col,
                mix(pal.scope_bg, col, 0.16),
                mix(pal.panel_line_dim, col, 0.6),
                badge_font.clone(),
            );
            bx = r.max.x + 4.0;
        }
    }

    // Right-aligned instrument action buttons.
    top_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let sk_resp = bevel_button(
            ui,
            "Starter Kit",
            pal,
            false,
            Some(pal.lcyan),
            Some(mix(pal.btn_bg, pal.cyan, 0.25)),
            Vec2::new(0.0, bh),
            fs - 0.5,
        );
        set_hint_on_hover(&sk_resp, app, "Add a built-in Starter Kit sound layer");
        if sk_resp.clicked() {
            act = Some(Action::OpenStarterLayerPicker);
        }
        let dup_resp = bevel_button(
            ui,
            "Dup INS",
            pal,
            false,
            None,
            None,
            Vec2::new(0.0, bh),
            fs - 0.5,
        );
        set_hint_on_hover(
            &dup_resp,
            app,
            "Duplicate the current instrument into the next slot",
        );
        if dup_resp.clicked() {
            act = Some(Action::DuplicateInstrument);
        }
        let new_resp = bevel_button(
            ui,
            "New INS",
            pal,
            false,
            Some(pal.lgreen),
            None,
            Vec2::new(0.0, bh),
            fs - 0.5,
        );
        set_hint_on_hover(&new_resp, app, "Create a new empty instrument");
        if new_resp.clicked() {
            act = Some(Action::NewInstrument);
        }
        let ren_resp = bevel_button(
            ui,
            "Rename",
            pal,
            false,
            None,
            None,
            Vec2::new(0.0, bh),
            fs - 0.5,
        );
        set_hint_on_hover(&ren_resp, app, "Rename the current instrument");
        if ren_resp.clicked() {
            act = Some(Action::RenameInstrument);
        }
    });

    // ── Body Split: Left (Envelope / Map) | Right (Layers + Inspector) ──
    // The bottom Layer Preview height is user-resizable via the seam above it
    // (double-click resets to the responsive default) and persisted in PanelLayout.
    let mut layout = load_panel_layout(ui.ctx());
    let preview_default_h = (132.0 * sc).clamp(112.0, 168.0).round();
    let preview_min_h = (92.0 * sc).clamp(82.0, 118.0).round();
    let preview_max_h = (rect.height() - top_h - gap * 2.0 - 190.0).max(preview_min_h);
    let mut preview_h = resolve_split_px(
        layout.instrument_preview_h,
        rect.height(),
        preview_default_h,
        preview_min_h,
        preview_max_h,
    );
    let body_top = top_rect.max.y + gap;
    let preview_split = Rect::from_center_size(
        Pos2::new(rect.center().x, rect.max.y - preview_h - gap * 0.5),
        Vec2::new(rect.width(), 7.0),
    );
    match panel_splitter(
        ui,
        app,
        "ins_preview_h",
        preview_split,
        true,
        pal,
        !modal_or_popup,
    ) {
        SplitterEvent::Drag(dy) => {
            let next = (preview_h - dy).clamp(preview_min_h, preview_max_h);
            layout.instrument_preview_h = Some(frac_to_permille(next / rect.height().max(1.0)));
            preview_h = resolve_split_px(
                layout.instrument_preview_h,
                rect.height(),
                preview_default_h,
                preview_min_h,
                preview_max_h,
            );
            store_panel_layout(ui.ctx(), layout);
            dirty = true;
        }
        SplitterEvent::Reset => {
            layout.instrument_preview_h = None;
            preview_h = preview_default_h.clamp(preview_min_h, preview_max_h);
            store_panel_layout(ui.ctx(), layout);
            dirty = true;
        }
        SplitterEvent::None => {}
    }
    let body_bottom = rect.max.y - preview_h - gap;
    let body_h = (body_bottom - body_top).max(190.0);

    let left_w = ((rect.width() - gap) * 0.42).clamp(270.0, 440.0).round();
    let left_rect = snap_rect(
        Rect::from_min_size(Pos2::new(rect.min.x, body_top), Vec2::new(left_w, body_h)),
        ppp,
    );
    let right_rect = snap_rect(
        Rect::from_min_max(
            Pos2::new(left_rect.max.x + gap, body_top),
            Pos2::new(rect.max.x, body_bottom),
        ),
        ppp,
    );
    let preview_rect = snap_rect(
        Rect::from_min_max(Pos2::new(rect.min.x, body_bottom + gap), rect.max),
        ppp,
    );

    // ── Left Panel: Envelope / Sample Map ───────────────────────────────
    {
        let p = ui.painter();
        p.rect_filled(left_rect, 0.0, pal.panel_bg);
        p.rect_stroke(
            left_rect,
            0.0,
            Stroke::new(1.0_f32, pal.panel_line),
            egui::StrokeKind::Inside,
        );
        let head = Rect::from_min_size(left_rect.min, Vec2::new(left_rect.width(), header_h));
        p.rect_filled(head, 0.0, pal.panel_head);

        // Integrated panel-header tabs (classic FT2/v1.1.3 look).
        let mut tx = head.min.x + 2.0;
        for (i, tab) in InstrumentTab::ALL.iter().enumerate() {
            let active = app.instrument.tab == *tab;
            let tw = (if i == 0 { 92.0 } else { 78.0 } * sc).round();
            let tr = snap_rect(
                Rect::from_min_size(
                    Pos2::new(tx, head.min.y + 1.0),
                    Vec2::new(tw, header_h - 1.0),
                ),
                ppp,
            );
            let resp = ui.allocate_rect(tr, Sense::click());
            let bg = if active {
                pal.panel_bg
            } else if resp.hovered() {
                mix(pal.panel_head, pal.lblue, 0.4)
            } else {
                mix(pal.panel_head, pal.black, 0.3)
            };
            ui.painter().rect_filled(tr, 0.0, bg);
            ui.painter().line_segment(
                [tr.left_top(), tr.right_top()],
                Stroke::new(1.0_f32, if active { pal.yellow } else { pal.panel_line }),
            );
            ui.painter().line_segment(
                [tr.left_top(), tr.left_bottom()],
                Stroke::new(1.0_f32, pal.panel_line),
            );
            ui.painter().line_segment(
                [tr.right_top(), tr.right_bottom()],
                Stroke::new(1.0_f32, pal.panel_line),
            );
            ui.painter().text(
                tr.center(),
                Align2::CENTER_CENTER,
                tab.label(),
                font_ui_bold((fs - 0.5).max(9.0)),
                if active {
                    pal.yellow
                } else if resp.hovered() {
                    pal.white
                } else {
                    pal.lgray
                },
            );
            hint_on_hover(&resp, app, &Action::InstrumentTab(i));
            if resp.clicked() {
                act = Some(Action::InstrumentTab(i));
            }
            tx = tr.max.x + 2.0;
        }
        ui.painter().text(
            Pos2::new(head.max.x - 7.0, head.center().y),
            Align2::RIGHT_CENTER,
            if app.instrument.tab == InstrumentTab::Envelope {
                "PER INS"
            } else {
                "96 NOTES"
            },
            font_mono((fs - 2.0).max(8.0)),
            pal.lcyan,
        );
    }

    let linner = Rect::from_min_max(
        Pos2::new(left_rect.min.x + 1.0, left_rect.min.y + header_h),
        Pos2::new(left_rect.max.x - 1.0, left_rect.max.y - 1.0),
    )
    .shrink(7.0);

    match app.instrument.tab {
        InstrumentTab::Envelope => {
            let active_env = app.active_env(ins);
            let flags = active_env.flags;
            let pts_len = active_env.points.len();
            let env_accent = match app.instrument.env_edit {
                EnvKind::Vol => pal.lgreen,
                EnvKind::Pan => pal.yellow,
            };

            // Row 1: VOL / PAN segmented selector + ON / SUS / LOOP flag pills.
            let bar_y = linner.min.y;
            let pill_h = (20.0 * sc).clamp(18.0, 23.0).round();
            let sw_w = (44.0 * sc).round();
            let vol_r = flag_pill(
                ui,
                Rect::from_min_size(Pos2::new(linner.min.x, bar_y), Vec2::new(sw_w, pill_h)),
                "VOL",
                app.instrument.env_edit == EnvKind::Vol,
                pal.lgreen,
                pal,
                fs - 1.0,
                ppp,
            );
            set_hint_on_hover(&vol_r, app, "Edit volume envelope (Tab switches VOL/PAN)");
            if vol_r.clicked() {
                act = Some(Action::EnvSelect(EnvKind::Vol));
            }
            let pan_r = flag_pill(
                ui,
                Rect::from_min_size(
                    Pos2::new(linner.min.x + sw_w + 3.0, bar_y),
                    Vec2::new(sw_w, pill_h),
                ),
                "PAN",
                app.instrument.env_edit == EnvKind::Pan,
                pal.yellow,
                pal,
                fs - 1.0,
                ppp,
            );
            set_hint_on_hover(&pan_r, app, "Edit panning envelope (Tab switches VOL/PAN)");
            if pan_r.clicked() {
                act = Some(Action::EnvSelect(EnvKind::Pan));
            }

            let fw_on = (38.0 * sc).round();
            let fw_sus = (42.0 * sc).round();
            let fw_loop = (48.0 * sc).round();
            let mut fx = linner.max.x - fw_loop;
            let lp_r = flag_pill(
                ui,
                Rect::from_min_size(Pos2::new(fx, bar_y), Vec2::new(fw_loop, pill_h)),
                "LOOP",
                flags & EnvelopeFlag::Loop as u8 != 0,
                pal.lcyan,
                pal,
                fs - 1.0,
                ppp,
            );
            set_hint_on_hover(&lp_r, app, "Toggle envelope loop flag");
            if lp_r.clicked() {
                act = Some(Action::EnvToggle(
                    app.instrument.env_edit,
                    EnvelopeFlag::Loop as u8,
                ));
            }
            fx -= fw_sus + 3.0;
            let sus_r = flag_pill(
                ui,
                Rect::from_min_size(Pos2::new(fx, bar_y), Vec2::new(fw_sus, pill_h)),
                "SUS",
                flags & EnvelopeFlag::Sustain as u8 != 0,
                pal.yellow,
                pal,
                fs - 1.0,
                ppp,
            );
            set_hint_on_hover(&sus_r, app, "Toggle envelope sustain flag");
            if sus_r.clicked() {
                act = Some(Action::EnvToggle(
                    app.instrument.env_edit,
                    EnvelopeFlag::Sustain as u8,
                ));
            }
            fx -= fw_on + 3.0;
            let on_r = flag_pill(
                ui,
                Rect::from_min_size(Pos2::new(fx, bar_y), Vec2::new(fw_on, pill_h)),
                "ON",
                flags & EnvelopeFlag::On as u8 != 0,
                pal.lgreen,
                pal,
                fs - 1.0,
                ppp,
            );
            set_hint_on_hover(&on_r, app, "Enable or bypass active envelope");
            if on_r.clicked() {
                act = Some(Action::EnvToggle(
                    app.instrument.env_edit,
                    EnvelopeFlag::On as u8,
                ));
            }

            // Bottom parameter matrix heights (pinned to bottom of left panel).
            let sec_h = 14.0;
            let mat_gap = 4.0;
            let vib_y = linner.max.y - cell_h;
            let vib_sec_y = vib_y - sec_h * 0.5 - 2.0;
            let env_row_y = vib_sec_y - sec_h * 0.5 - cell_h - 4.0;
            let env_sec_y = env_row_y - sec_h * 0.5 - 2.0;
            let hint_h = 26.0;
            let graph_top = bar_y + pill_h + 6.0;
            let graph_bottom = (env_sec_y - sec_h * 0.5 - hint_h - 4.0).max(graph_top + 64.0);
            let y_axis_w = 20.0;
            let g_rect = snap_rect(
                Rect::from_min_max(
                    Pos2::new(linner.min.x + y_axis_w, graph_top),
                    Pos2::new(linner.max.x, graph_bottom),
                ),
                ppp,
            );
            let g_resp = ui.interact(
                g_rect,
                ui.scope_id().with("lt_env_graph"),
                Sense::click_and_drag(),
            );
            let ticks = env_graph_ticks(ins);
            let active_env_kind = app.instrument.env_edit;
            let look_env = |kind: EnvKind| -> &crate::model::Envelope {
                match kind {
                    EnvKind::Vol => &ins.vol_env,
                    EnvKind::Pan => &ins.pan_env,
                }
            };
            let fg_env = look_env(active_env_kind);
            let map_pt = |tx: u16, val: u16| -> Pos2 {
                let (px, py) = env_point_px(
                    ticks,
                    g_rect.min.x.round() as i32,
                    g_rect.min.y.round() as i32,
                    g_rect.width().round().max(1.0) as i32,
                    g_rect.height().round().max(1.0) as i32,
                    tx as i32,
                    val as i32,
                );
                Pos2::new(px as f32, py as f32)
            };
            let unmap_pt = |pos: Pos2| -> (u16, u16) {
                let (tx, val) = env_px_to_point(
                    ticks,
                    g_rect.min.x.round() as i32,
                    g_rect.min.y.round() as i32,
                    g_rect.width().round().max(1.0) as i32,
                    g_rect.height().round().max(1.0) as i32,
                    pos.x.round() as i32,
                    pos.y.round() as i32,
                );
                (tx as u16, val as u16)
            };
            // Hit-test both VOL and PAN envelopes; active curve wins ties.
            let nearest_pt_both = |pos: Pos2| -> Option<(EnvKind, usize)> {
                let mut best: Option<(EnvKind, usize, f32)> = None;
                for (kind, env) in [(EnvKind::Vol, &ins.vol_env), (EnvKind::Pan, &ins.pan_env)] {
                    for (i, &(tx, v)) in env.points.iter().enumerate() {
                        let d = map_pt(tx, v).distance(pos);
                        if d <= 9.0 * sc {
                            let score = d + if kind == active_env_kind {
                                0.0
                            } else {
                                2.5 * sc
                            };
                            if best.map(|(_, _, b)| score < b).unwrap_or(true) {
                                best = Some((kind, i, score));
                            }
                        }
                    }
                }
                best.map(|(k, i, _)| (k, i))
            };
            let control_points = |kind: EnvKind| -> Vec<(Pos2, i8)> {
                let env = look_env(kind);
                env.points
                    .iter()
                    .enumerate()
                    .map(|(i, &(tx, v))| (map_pt(tx, v), env.curve_at(i)))
                    .collect()
            };
            let nearest_seg_both = |pos: Pos2| -> Option<(EnvKind, usize)> {
                let other = match active_env_kind {
                    EnvKind::Vol => EnvKind::Pan,
                    EnvKind::Pan => EnvKind::Vol,
                };
                let hit = |kind: EnvKind| -> Option<usize> {
                    let pts = control_points(kind);
                    hit_curve_segment(&pts, pos, 10.0 * sc, 9.0 * sc)
                };
                hit(active_env_kind)
                    .map(|si| (active_env_kind, si))
                    .or_else(|| hit(other).map(|si| (other, si)))
            };
            let ptr_hover = if g_resp.hovered() {
                ui.input(|i| i.pointer.hover_pos())
            } else {
                None
            };
            let hovered_pt_both = ptr_hover.and_then(nearest_pt_both);
            let hovered_seg_both = if hovered_pt_both.is_none() {
                ptr_hover
                    .filter(|p| g_rect.contains(*p))
                    .and_then(nearest_seg_both)
            } else {
                None
            };
            let hovered_active_pt = hovered_pt_both
                .filter(|(k, _)| *k == active_env_kind)
                .map(|(_, i)| i);
            let hovered_active_seg = hovered_seg_both
                .filter(|(k, _)| *k == active_env_kind)
                .map(|(_, si)| si);

            // Envelope graph background & grid.
            {
                let p = ui.painter();
                p.rect_filled(g_rect, 0.0, pal.scope_bg);
                p.rect_stroke(
                    g_rect,
                    0.0,
                    Stroke::new(1.0_f32, pal.panel_line),
                    egui::StrokeKind::Inside,
                );

                for k in 1..4 {
                    let gx = snap_px(g_rect.min.x + g_rect.width() * (k as f32 / 4.0), ppp);
                    let gy = snap_px(g_rect.min.y + g_rect.height() * (k as f32 / 4.0), ppp);
                    let c = mix(
                        pal.scope_bg,
                        pal.panel_line,
                        if k == 2 { 0.42 } else { 0.22 },
                    );
                    p.line_segment(
                        [
                            Pos2::new(gx, g_rect.min.y + 1.0),
                            Pos2::new(gx, g_rect.max.y - 1.0),
                        ],
                        Stroke::new(1.0_f32, c),
                    );
                    p.line_segment(
                        [
                            Pos2::new(g_rect.min.x + 1.0, gy),
                            Pos2::new(g_rect.max.x - 1.0, gy),
                        ],
                        Stroke::new(1.0_f32, c),
                    );
                }

                // Y-axis micro-labels.
                let y_lbls = if active_env_kind == EnvKind::Vol {
                    ["64", "32", "0"]
                } else {
                    ["R", "C", "L"]
                };
                for (lbl, fy) in [(y_lbls[0], 0.08), (y_lbls[1], 0.5), (y_lbls[2], 0.92)] {
                    p.text(
                        Pos2::new(
                            linner.min.x + y_axis_w - 4.0,
                            g_rect.min.y + g_rect.height() * fy,
                        ),
                        Align2::RIGHT_CENTER,
                        lbl,
                        font_mono(8.5),
                        if fy == 0.5 && active_env_kind == EnvKind::Pan {
                            pal.lgray
                        } else {
                            pal.dgray
                        },
                    );
                }

                // Draw inactive curve behind, active curve in front.
                let (bg_env, bg_col, fg_col) = match active_env_kind {
                    EnvKind::Vol => (&ins.pan_env, pal.yellow, pal.lgreen),
                    EnvKind::Pan => (&ins.vol_env, pal.lgreen, pal.yellow),
                };
                draw_env_curve_native(
                    p, g_rect, ticks, bg_env, bg_col, false, false, None, None, None, pal, ppp,
                );
                draw_env_curve_native(
                    p,
                    g_rect,
                    ticks,
                    fg_env,
                    fg_col,
                    true,
                    active_env_kind == EnvKind::Pan,
                    app.instrument.env_point_sel,
                    hovered_active_pt,
                    hovered_active_seg,
                    pal,
                    ppp,
                );

                // Segment curve midpoint diamonds (subtle when bent, bright on hover).
                let ctrl = control_points(active_env_kind);
                for si in 0..ctrl.len().saturating_sub(1) {
                    let curve = ctrl[si].1;
                    let is_hov = hovered_active_seg == Some(si);
                    if is_hov || curve != 0 {
                        let mp = curve_segment_midpoint(ctrl[si].0, ctrl[si + 1].0, curve);
                        let d = if is_hov { 5.0 } else { 3.5 };
                        draw_curve_diamond(
                            p,
                            mp,
                            d,
                            if is_hov {
                                pal.yellow
                            } else {
                                mix(pal.scope_bg, fg_col, 0.28)
                            },
                            Stroke::new(1.0_f32, pal.white),
                        );
                    }
                }

                // Live cyan stroke while Ctrl+dragging a freehand curve.
                if let Some(ds) = ui
                    .ctx()
                    .data(|d| d.get_temp::<EnvDragState>(ui.scope_id().with("lt_ins_env_drag")))
                {
                    if matches!(ds.mode, EnvDragMode::Freehand(_)) && ds.samples.len() >= 2 {
                        let preview: Vec<Pos2> =
                            ds.samples.iter().map(|&(tx, v)| map_pt(tx, v)).collect();
                        p.add(Shape::line(preview, Stroke::new(2.0_f32, pal.lcyan)));
                    }
                }

                if fg_env.points.is_empty() {
                    p.text(
                        g_rect.center(),
                        Align2::CENTER_CENTER,
                        "Click to add envelope points",
                        font_ui(fs - 0.5),
                        pal.dgray,
                    );
                }

                // Top-left PTS badge & bottom X-axis ticks.
                p.text(
                    Pos2::new(g_rect.min.x + 5.0, g_rect.min.y + 9.0),
                    Align2::LEFT_CENTER,
                    format!("PTS {pts_len:02}/12"),
                    font_mono(8.5),
                    if app.instrument.env_point_sel.is_some() {
                        pal.yellow
                    } else {
                        pal.lgray
                    },
                );
                if let Some((kind, si)) = hovered_seg_both {
                    let txt = format!("SEG{si:02}  C{:+04}", look_env(kind).curve_at(si));
                    let br = Rect::from_min_size(
                        Pos2::new(g_rect.max.x - 106.0, g_rect.min.y + 3.0),
                        Vec2::new(103.0, 13.0),
                    );
                    p.rect_filled(br, 0.0, mix(pal.scope_bg, pal.select_bg, 0.5));
                    p.rect_stroke(
                        br,
                        0.0,
                        Stroke::new(1.0_f32, env_accent),
                        egui::StrokeKind::Inside,
                    );
                    p.text(
                        br.center(),
                        Align2::CENTER_CENTER,
                        txt,
                        font_mono(8.5),
                        pal.white,
                    );
                } else {
                    let active_idx = hovered_active_pt.or(app.instrument.env_point_sel);
                    if let Some(idx) = active_idx {
                        if let Some(&(tx, v)) = fg_env.points.get(idx) {
                            let txt = format!("P{idx:02}  T:{tx:03}  V:{v:02}");
                            let br = Rect::from_min_size(
                                Pos2::new(g_rect.max.x - 106.0, g_rect.min.y + 3.0),
                                Vec2::new(103.0, 13.0),
                            );
                            p.rect_filled(br, 0.0, mix(pal.scope_bg, pal.select_bg, 0.5));
                            p.rect_stroke(
                                br,
                                0.0,
                                Stroke::new(1.0_f32, env_accent),
                                egui::StrokeKind::Inside,
                            );
                            p.text(
                                br.center(),
                                Align2::CENTER_CENTER,
                                txt,
                                font_mono(8.5),
                                pal.white,
                            );
                        }
                    } else {
                        p.text(
                            Pos2::new(g_rect.max.x - 5.0, g_rect.min.y + 9.0),
                            Align2::RIGHT_CENTER,
                            if fg_env.enabled() {
                                "ACTIVE"
                            } else {
                                "BYPASSED"
                            },
                            font_mono(8.5),
                            if fg_env.enabled() {
                                env_accent
                            } else {
                                pal.dgray
                            },
                        );
                    }
                }
                p.text(
                    Pos2::new(g_rect.min.x + 4.0, g_rect.max.y - 7.0),
                    Align2::LEFT_CENTER,
                    "0",
                    font_mono(8.5),
                    pal.dgray,
                );
                p.text(
                    Pos2::new(g_rect.center().x, g_rect.max.y - 7.0),
                    Align2::CENTER_CENTER,
                    format!("{}", ticks / 2),
                    font_mono(8.5),
                    pal.dgray,
                );
                p.text(
                    Pos2::new(g_rect.max.x - 4.0, g_rect.max.y - 7.0),
                    Align2::RIGHT_CENTER,
                    format!("{ticks}t"),
                    font_mono(8.5),
                    pal.dgray,
                );

                // Subtle hint strip under graph.
                p.text(
                    Pos2::new(g_rect.min.x, g_rect.max.y + 8.0),
                    Align2::LEFT_CENTER,
                    "Drag pts/curves · Ctrl+drag draws · dbl-click linear",
                    font_ui((fs - 1.5).max(8.0)),
                    pal.dgray,
                );
                p.text(
                    Pos2::new(g_rect.min.x, g_rect.max.y + 20.0),
                    Align2::LEFT_CENTER,
                    "Right-click deletes · Tab switches VOL/PAN env. Per ins.",
                    font_ui((fs - 1.5).max(8.0)),
                    pal.dgray,
                );
            }

            // Pointer interaction on envelope graph.
            let env_drag_id = ui.scope_id().with("lt_ins_env_drag");
            let env_undo_id = ui.scope_id().with("lt_ins_env_undo");
            let ctrl_down = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
            set_hint_on_hover(
                &g_resp,
                app,
                "Envelope graph: click adds, drag pts/curves, Ctrl+drag draws, right-click deletes",
            );
            let pointer_pos = g_resp.interact_pointer_pos();
            if g_resp.secondary_clicked() {
                if let Some(pos) = pointer_pos {
                    if let Some((kind, idx)) = nearest_pt_both(pos) {
                        app.instrument.env_edit = kind;
                        env_mut = Some(EnvOp::Remove(kind, idx));
                    }
                }
            } else if g_resp.double_clicked() {
                if let Some(pos) = pointer_pos {
                    if let Some((kind, si)) = nearest_seg_both(pos) {
                        if look_env(kind).curve_at(si) != 0 {
                            app.instrument.env_edit = kind;
                            env_mut = Some(EnvOp::ResetCurve(kind, si));
                        }
                    }
                }
            } else if g_resp.drag_started() || g_resp.clicked() {
                if let Some(pos) = pointer_pos {
                    if let Some((kind, idx)) = nearest_pt_both(pos) {
                        app.instrument.env_edit = kind;
                        app.instrument.env_point_sel = Some(idx);
                        if g_resp.drag_started() {
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(
                                    env_drag_id,
                                    EnvDragState {
                                        mode: EnvDragMode::Point(kind, idx),
                                        samples: Vec::new(),
                                    },
                                );
                                d.insert_temp(
                                    env_undo_id,
                                    (
                                        std::sync::Arc::new(eng.module.clone()),
                                        false,
                                        "move envelope point",
                                    ),
                                );
                            });
                        }
                        dirty = true;
                    } else if let Some((kind, si)) = nearest_seg_both(pos) {
                        app.instrument.env_edit = kind;
                        if g_resp.drag_started() {
                            let env = look_env(kind);
                            let (a, b) = (env.points[si], env.points[si + 1]);
                            let start_curve = env.curve_at(si);
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(
                                    env_drag_id,
                                    EnvDragState {
                                        mode: EnvDragMode::Curve {
                                            kind,
                                            seg: si,
                                            start_y: pos.y,
                                            start_curve,
                                            rising: b.1 >= a.1,
                                        },
                                        samples: Vec::new(),
                                    },
                                );
                                d.insert_temp(
                                    env_undo_id,
                                    (
                                        std::sync::Arc::new(eng.module.clone()),
                                        false,
                                        "edit envelope curve",
                                    ),
                                );
                            });
                        }
                        dirty = true;
                    } else if ctrl_down {
                        if g_resp.drag_started() {
                            let (tx, val) = unmap_pt(pos);
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(
                                    env_drag_id,
                                    EnvDragState {
                                        mode: EnvDragMode::Freehand(app.instrument.env_edit),
                                        samples: vec![(tx, val)],
                                    },
                                );
                            });
                            dirty = true;
                        }
                    } else if fg_env.points.len() < MAX_ENVELOPE_POINTS {
                        let (tx, val) = unmap_pt(pos);
                        env_mut = Some(EnvOp::Add(app.instrument.env_edit, tx, val));
                    } else {
                        app.set_status("Envelope supports at most 12 points");
                    }
                }
            } else if g_resp.dragged() {
                if let Some(pos) = pointer_pos {
                    if let Some(mut ds) = ui.ctx().data(|d| d.get_temp::<EnvDragState>(env_drag_id))
                    {
                        match ds.mode {
                            EnvDragMode::Point(kind, idx) => {
                                let (tx, val) = unmap_pt(pos);
                                env_mut = Some(EnvOp::Move(kind, idx, tx, val));
                            }
                            EnvDragMode::Curve {
                                kind,
                                seg,
                                start_y,
                                start_curve,
                                rising,
                            } => {
                                let new_curve =
                                    bend_curve_for_drag(start_curve, pos.y - start_y, rising);
                                env_mut = Some(EnvOp::SetCurve(kind, seg, new_curve));
                            }
                            EnvDragMode::Freehand(_) => {
                                let (tx, val) = unmap_pt(pos);
                                if ds.samples.last().copied() != Some((tx, val)) {
                                    ds.samples.push((tx, val));
                                    ui.ctx().data_mut(|d| d.insert_temp(env_drag_id, ds));
                                    dirty = true;
                                }
                            }
                        }
                    }
                }
            } else if g_resp.drag_stopped() {
                if let Some(ds) = ui
                    .ctx()
                    .data_mut(|d| d.remove_temp::<EnvDragState>(env_drag_id))
                {
                    if let EnvDragMode::Freehand(kind) = ds.mode {
                        let fitted = fit_envelope_gesture(&ds.samples, ticks as u16);
                        if fitted.len() >= 2 {
                            app.instrument.env_edit = kind;
                            env_mut = Some(EnvOp::FitCurve(kind, fitted));
                            dirty = true;
                        }
                    }
                }
            }
            if g_resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                ui.ctx()
                    .data_mut(|d| d.remove_temp::<EnvDragState>(env_drag_id));
                if let Some((before, moved, label)) = ui.ctx().data_mut(|d| {
                    d.remove_temp::<(std::sync::Arc<crate::model::Module>, bool, &'static str)>(
                        env_undo_id,
                    )
                }) {
                    if moved {
                        undo_commits.push(((*before).clone(), label));
                    }
                }
            }

            // Structured 2×4 Parameter Matrix.
            section_header(
                ui.painter(),
                linner.min.x,
                env_sec_y,
                linner.width(),
                "ENVELOPE PARAMS",
                env_accent,
                pal,
                (fs - 1.5).max(8.0),
            );
            let (sus_f, lps_f, lpe_f) = match app.instrument.env_edit {
                EnvKind::Vol => (
                    NumField::VolSustain,
                    NumField::VolLoopStart,
                    NumField::VolLoopEnd,
                ),
                EnvKind::Pan => (
                    NumField::PanSustain,
                    NumField::PanLoopStart,
                    NumField::PanLoopEnd,
                ),
            };
            let max_pt = pts_len.saturating_sub(1) as i32;
            let cw = ((linner.width() - mat_gap * 3.0) / 4.0).floor();
            let env_fields = [
                (
                    "SUS",
                    sus_f,
                    0..=max_pt,
                    pal.yellow,
                    "Sustain envelope point index (drag or click to type)",
                ),
                (
                    "LPS",
                    lps_f,
                    0..=max_pt,
                    pal.lcyan,
                    "Envelope loop start point index (drag or click to type)",
                ),
                (
                    "LPE",
                    lpe_f,
                    0..=max_pt,
                    pal.lcyan,
                    "Envelope loop end point index (drag or click to type)",
                ),
                (
                    "FAD",
                    NumField::Fadeout,
                    0..=4095,
                    pal.lgreen,
                    "Instrument fadeout rate (hex 000-FFF)",
                ),
            ];
            for (i, (lbl, f, rng, acc, hint)) in env_fields.into_iter().enumerate() {
                let cr = Rect::from_min_size(
                    Pos2::new(linner.min.x + i as f32 * (cw + mat_gap), env_row_y),
                    Vec2::new(cw, cell_h),
                );
                let fe =
                    meter_drag_cell(ui, cr, app, eng, lbl, f, rng, acc, true, hint, pal, fs, ppp);
                if let Some(u) = fe.update {
                    field_updates.push(u);
                }
                if let Some(c) = fe.undo_commit {
                    undo_commits.push(c);
                }
            }

            section_header(
                ui.painter(),
                linner.min.x,
                vib_sec_y,
                linner.width(),
                "AUTO-VIBRATO",
                pal.lcyan,
                pal,
                (fs - 1.5).max(8.0),
            );
            let vtype = ["SINE", "SQR", "RMP+", "RMP-"][(ins.vibrato.kind & 3) as usize];
            let vbtn_rect = snap_rect(
                Rect::from_min_size(Pos2::new(linner.min.x, vib_y), Vec2::new(cw, cell_h)),
                ppp,
            );
            let v_resp = ui.allocate_rect(vbtn_rect, Sense::click());
            {
                let p = ui.painter();
                p.rect_filled(
                    vbtn_rect,
                    0.0,
                    if v_resp.hovered() {
                        mix(pal.btn_bg, pal.lcyan, 0.25)
                    } else {
                        pal.btn_bg
                    },
                );
                p.rect_stroke(
                    vbtn_rect,
                    0.0,
                    Stroke::new(
                        1.0_f32,
                        if v_resp.hovered() {
                            pal.yellow
                        } else {
                            pal.btn_hi
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    vbtn_rect.center(),
                    Align2::CENTER_CENTER,
                    vtype,
                    font_ui_bold((fs - 0.5).max(9.0)),
                    if v_resp.hovered() {
                        pal.yellow
                    } else {
                        pal.lcyan
                    },
                );
            }
            set_hint_on_hover(
                &v_resp,
                app,
                "Cycle auto-vibrato waveform (Sine/Square/Ramp+/Ramp-)",
            );
            if v_resp.clicked() {
                act = Some(Action::VibTypeCycle);
            }
            let vib_fields = [
                (
                    "SWP",
                    NumField::VibSweep,
                    0..=255,
                    "Auto-vibrato sweep/fade-in (hex 00-FF)",
                ),
                (
                    "DEP",
                    NumField::VibDepth,
                    0..=255,
                    "Auto-vibrato depth (hex 00-FF)",
                ),
                (
                    "RAT",
                    NumField::VibRate,
                    0..=255,
                    "Auto-vibrato rate (hex 00-FF)",
                ),
            ];
            for (i, (lbl, f, rng, hint)) in vib_fields.into_iter().enumerate() {
                let cr = Rect::from_min_size(
                    Pos2::new(linner.min.x + (i + 1) as f32 * (cw + mat_gap), vib_y),
                    Vec2::new(cw, cell_h),
                );
                let fe = meter_drag_cell(
                    ui, cr, app, eng, lbl, f, rng, pal.lcyan, true, hint, pal, fs, ppp,
                );
                if let Some(u) = fe.update {
                    field_updates.push(u);
                }
                if let Some(c) = fe.undo_commit {
                    undo_commits.push(c);
                }
            }
        }
        InstrumentTab::Map => {
            let bar_y = linner.min.y;
            let pill_h = (20.0 * sc).clamp(18.0, 23.0).round();
            let active_smp_name = ins
                .samples
                .get(app.selected_sample)
                .map(|s| {
                    if s.name.is_empty() {
                        "(unnamed)"
                    } else {
                        s.name.as_str()
                    }
                })
                .unwrap_or("none");
            let short_paint: String = active_smp_name.chars().take(14).collect();
            let p_col = layer_hue(app.theme, app.selected_sample);
            badge(
                ui.painter(),
                Pos2::new(linner.min.x, bar_y + (pill_h - 15.0) * 0.5),
                &format!("PAINT {:02X} {short_paint}", app.selected_sample),
                p_col,
                mix(pal.scope_bg, p_col, 0.16),
                p_col,
                font_mono((fs - 1.5).max(8.0)),
            );
            let mut m_btn_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_size(
                        Pos2::new(linner.max.x - 76.0, bar_y),
                        Vec2::new(76.0, pill_h),
                    ))
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            let map_all_resp = bevel_button(
                &mut m_btn_ui,
                "MAP ALL",
                pal,
                false,
                Some(pal.yellow),
                None,
                Vec2::new(72.0, pill_h),
                fs - 1.0,
            );
            set_hint_on_hover(
                &map_all_resp,
                app,
                "Assign the selected layer to all 96 notes (C-0..B-7)",
            );
            if map_all_resp.clicked() {
                act = Some(Action::SampleMapAll);
            }

            let rows = 8usize;
            let cols = 12usize;
            let oct_w = 26.0;
            let note_hdr_h = 15.0;
            let footer_h = 28.0;
            let grid_top = bar_y + pill_h + 6.0;
            let avail_w = (linner.width() - oct_w - 2.0).max(120.0);
            let avail_h = (linner.max.y - grid_top - note_hdr_h - footer_h).max(96.0);
            let cw = (avail_w / cols as f32).floor().max(16.0);
            let ch = (avail_h / rows as f32).clamp(15.0, 28.0).floor();
            let gx = snap_px(linner.min.x + oct_w, ppp);
            let gy = snap_px(grid_top + note_hdr_h, ppp);

            // Pitch-class column headers.
            for (c, nm) in NOTE_NAMES.iter().enumerate() {
                let hr = Rect::from_min_size(
                    Pos2::new(gx + c as f32 * cw, grid_top),
                    Vec2::new(cw, note_hdr_h),
                );
                ui.painter().text(
                    hr.center(),
                    Align2::CENTER_CENTER,
                    *nm,
                    font_mono((fs - 2.0).max(8.0)),
                    if IS_BLACK_KEY[c] {
                        pal.dgray
                    } else {
                        pal.lcyan
                    },
                );
            }

            let mut hovered_info: Option<String> = None;
            let map_rect = Rect::from_min_size(
                Pos2::new(gx, gy),
                Vec2::new(cols as f32 * cw, rows as f32 * ch),
            );
            let map_resp = ui.interact(
                map_rect,
                ui.scope_id().with("lt_ins_map_grid"),
                Sense::click_and_drag(),
            );
            let hover_pos = ui.input(|i| i.pointer.hover_pos());
            for r in 0..rows {
                let row_y = gy + r as f32 * ch;
                // Octave label gutter.
                ui.painter().text(
                    Pos2::new(gx - 4.0, row_y + ch * 0.5),
                    Align2::RIGHT_CENTER,
                    format!("C-{r}"),
                    font_mono((fs - 2.0).max(8.0)),
                    pal.lgray,
                );
                for c in 0..cols {
                    let note_idx = r * 12 + c;
                    let cr = snap_rect(
                        Rect::from_min_size(
                            Pos2::new(gx + c as f32 * cw + 0.5, row_y + 0.5),
                            Vec2::new(cw - 1.5, ch - 1.5),
                        ),
                        ppp,
                    );
                    let map = ins.sample_map[note_idx];
                    let exists = (map as usize) < ins.samples.len();
                    let sel = exists && map as usize == app.selected_sample;
                    let black = IS_BLACK_KEY[c];
                    let base_hue = layer_hue(app.theme, map as usize);
                    let bg = if sel {
                        mix(pal.select_bg, base_hue, 0.25)
                    } else if exists {
                        mix(
                            if black { pal.black } else { pal.scope_bg },
                            base_hue,
                            if black { 0.14 } else { 0.22 },
                        )
                    } else if black {
                        mix(pal.black, pal.scope_bg, 0.35)
                    } else {
                        pal.scope_bg
                    };
                    let cell_hovered = hover_pos.is_some_and(|hp| cr.contains(hp));
                    let border = if cell_hovered || sel {
                        pal.yellow
                    } else if exists {
                        mix(pal.panel_line_dim, base_hue, 0.55)
                    } else {
                        mix(pal.panel_line_dim, pal.black, 0.35)
                    };
                    let p = ui.painter();
                    p.rect_filled(cr, 0.0, bg);
                    p.rect_stroke(
                        cr,
                        0.0,
                        Stroke::new(1.0_f32, border),
                        egui::StrokeKind::Inside,
                    );
                    let txt = if ins.samples.is_empty() {
                        "..".to_string()
                    } else {
                        format!("{map:02X}")
                    };
                    p.text(
                        cr.center(),
                        Align2::CENTER_CENTER,
                        txt,
                        font_mono((mono_fs - 2.0).max(8.0)),
                        if sel {
                            pal.yellow
                        } else if exists {
                            pal.white
                        } else {
                            pal.dgray
                        },
                    );
                    if cell_hovered {
                        let nm = ins
                            .samples
                            .get(map as usize)
                            .map(|s| {
                                if s.name.is_empty() {
                                    "(unnamed)"
                                } else {
                                    s.name.as_str()
                                }
                            })
                            .unwrap_or("unmapped");
                        hovered_info = Some(format!("{}-{r}  ->  {map:02X} {nm}", NOTE_NAMES[c]));
                    }
                }
            }
            let map_note_at = |pos: Pos2| -> Option<usize> {
                if !map_rect.contains(pos) {
                    return None;
                }
                let c = ((pos.x - gx) / cw).floor() as i32;
                let r = ((pos.y - gy) / ch).floor() as i32;
                if (0..cols as i32).contains(&c) && (0..rows as i32).contains(&r) {
                    Some(r as usize * 12 + c as usize)
                } else {
                    None
                }
            };
            set_hint_on_hover(
                &map_resp,
                app,
                "Sample map: click cycles layer, drag paints active layer (C-0..B-7)",
            );
            let last_drag_id = ui.scope_id().with("lt_ins_map_last");
            let map_undo_id = ui.scope_id().with("lt_ins_map_undo");
            if map_resp.clicked() {
                if let Some(pos) = map_resp.interact_pointer_pos() {
                    if let Some(note_idx) = map_note_at(pos) {
                        map_paints.push((note_idx, true));
                    }
                }
            } else if map_resp.drag_started() {
                ui.ctx().data_mut(|d| {
                    d.insert_temp(
                        map_undo_id,
                        (std::sync::Arc::new(eng.module.clone()), false),
                    );
                });
                let origin = ui
                    .input(|i| i.pointer.press_origin())
                    .or_else(|| map_resp.interact_pointer_pos());
                if let Some(pos) = origin {
                    if let Some(note_idx) = map_note_at(pos) {
                        ui.ctx().data_mut(|d| d.insert_temp(last_drag_id, note_idx));
                        map_paints.push((note_idx, false));
                    }
                }
                if let Some(pos) = map_resp.interact_pointer_pos() {
                    if let Some(note_idx) = map_note_at(pos) {
                        let last: Option<usize> = ui.ctx().data(|d| d.get_temp(last_drag_id));
                        if last != Some(note_idx) {
                            ui.ctx().data_mut(|d| d.insert_temp(last_drag_id, note_idx));
                            map_paints.push((note_idx, false));
                        }
                    }
                }
            } else if map_resp.dragged() {
                // Ensure drag origin is painted even if the pointer crossed into a neighbor first.
                let last: Option<usize> = ui.ctx().data(|d| d.get_temp(last_drag_id));
                if last.is_none() {
                    ui.ctx().data_mut(|d| {
                        if d.get_temp::<(std::sync::Arc<crate::model::Module>, bool)>(map_undo_id)
                            .is_none()
                        {
                            d.insert_temp(
                                map_undo_id,
                                (std::sync::Arc::new(eng.module.clone()), false),
                            );
                        }
                    });
                    if let Some(origin) = ui.input(|i| i.pointer.press_origin()) {
                        if let Some(note_idx) = map_note_at(origin) {
                            ui.ctx().data_mut(|d| d.insert_temp(last_drag_id, note_idx));
                            map_paints.push((note_idx, false));
                        }
                    }
                }
                if let Some(pos) = map_resp.interact_pointer_pos() {
                    if let Some(note_idx) = map_note_at(pos) {
                        let last: Option<usize> = ui.ctx().data(|d| d.get_temp(last_drag_id));
                        if last != Some(note_idx) {
                            ui.ctx().data_mut(|d| d.insert_temp(last_drag_id, note_idx));
                            map_paints.push((note_idx, false));
                        }
                    }
                }
            }
            if map_resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                ui.ctx().data_mut(|d| d.remove_temp::<usize>(last_drag_id));
                if let Some((before, changed_any)) = ui.ctx().data_mut(|d| {
                    d.remove_temp::<(std::sync::Arc<crate::model::Module>, bool)>(map_undo_id)
                }) {
                    if changed_any {
                        undo_commits.push(((*before).clone(), "paint sample map"));
                    }
                }
            }

            let info_y = gy + rows as f32 * ch + 9.0;
            ui.painter().text(
                Pos2::new(linner.min.x, info_y),
                Align2::LEFT_CENTER,
                hovered_info
                    .as_deref()
                    .unwrap_or("Click: cycle layer   Drag: paint active layer"),
                font_mono((fs - 2.0).max(8.0)),
                if hovered_info.is_some() {
                    pal.yellow
                } else {
                    pal.dgray
                },
            );
            ui.painter().text(
                Pos2::new(linner.min.x, info_y + 12.0),
                Align2::LEFT_CENTER,
                "Top row C-0, bottom row B-7.  MAP ALL fills all 96 notes.",
                font_ui((fs - 2.0).max(8.0)),
                pal.dgray,
            );
        }
    }

    // ── Right Panel: 16-Slot Hardware Layer Rack + Adaptive Inspector ───
    let rinner = panel_frame(
        ui,
        right_rect,
        &format!("LAYERS ({layer_count}/16)"),
        pal.yellow,
        pal,
        header_h,
    );
    ui.painter().text(
        Pos2::new(right_rect.max.x - 8.0, right_rect.min.y + header_h * 0.5),
        Align2::RIGHT_CENTER,
        "DBL-CLICK: EDIT",
        font_mono((fs - 2.0).max(8.0)),
        pal.lcyan,
    );
    let r_pad = rinner.shrink(7.0);
    let tb_h = bh + 7.0;
    let main_rect = Rect::from_min_max(r_pad.min, Pos2::new(r_pad.max.x, r_pad.max.y - tb_h));
    let tb_rect = Rect::from_min_max(Pos2::new(r_pad.min.x, main_rect.max.y + 4.0), r_pad.max);

    let list_w = ((main_rect.width() - 8.0) * 0.50)
        .clamp(165.0, 290.0)
        .round();
    let list_rect = snap_rect(
        Rect::from_min_size(main_rect.min, Vec2::new(list_w, main_rect.height())),
        ppp,
    );
    let insp_rect = snap_rect(
        Rect::from_min_max(
            Pos2::new(list_rect.max.x + 8.0, main_rect.min.y),
            main_rect.max,
        ),
        ppp,
    );

    // Mouse-wheel layer cycling over the right layer workspace (matching classic scroll.rs).
    if !modal_or_popup && ui.rect_contains_pointer(right_rect) {
        let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
        let steps = scroll_wheel_steps(ui, "lt_ins_layer_wheel", scroll_y);
        if steps != 0 && !legacy_sid && !ins.samples.is_empty() {
            let dir = -steps.signum();
            let count = ins.samples.len() as i32;
            let next = (app.selected_sample as i32 + dir).rem_euclid(count) as usize;
            app.select_sample_previewing(next);
            dirty = true;
        }
    }

    // 16-slot hardware Layer Rack (sized to fit cleanly without cramped scrollbars).
    {
        let row_gap = 1.0;
        let row_h = ((list_rect.height() - row_gap * 15.0) / 16.0)
            .floor()
            .max(13.0);
        let p = ui.painter();
        for slot in 0..16usize {
            let ry = list_rect.min.y + slot as f32 * (row_h + row_gap);
            let rr = snap_rect(
                Rect::from_min_size(
                    Pos2::new(list_rect.min.x, ry),
                    Vec2::new(list_rect.width(), row_h),
                ),
                ppp,
            );
            let resp = ui.interact(
                rr,
                ui.scope_id().with(("lt_ins_layer", slot)),
                Sense::click(),
            );

            if legacy_sid && slot == 0 {
                p.rect_filled(rr, 0.0, mix(pal.select_bg, pal.lgreen, 0.16));
                p.rect_stroke(
                    rr,
                    0.0,
                    Stroke::new(1.0_f32, pal.yellow),
                    egui::StrokeKind::Inside,
                );
                p.rect_filled(
                    Rect::from_min_size(rr.min, Vec2::new(3.0, rr.height())),
                    0.0,
                    pal.lgreen,
                );
                let nm = if ins.name.is_empty() {
                    "SID Patch"
                } else {
                    ins.name.as_str()
                };
                p.text(
                    Pos2::new(rr.min.x + 7.0, rr.center().y),
                    Align2::LEFT_CENTER,
                    "00",
                    font_mono((mono_fs - 2.0).max(8.0)),
                    pal.yellow,
                );
                p.text(
                    Pos2::new(rr.min.x + 26.0, rr.center().y),
                    Align2::LEFT_CENTER,
                    nm.chars().take(18).collect::<String>(),
                    font_ui_bold((fs - 1.0).max(8.5)),
                    pal.yellow,
                );
                p.text(
                    Pos2::new(rr.max.x - 5.0, rr.center().y),
                    Align2::RIGHT_CENTER,
                    "SID",
                    font_mono((mono_fs - 2.0).max(8.0)),
                    pal.lgreen,
                );
                set_hint_on_hover(
                    &resp,
                    app,
                    "Legacy SID patch (double-click or Enter opens Sound Lab)",
                );
                if resp.double_clicked() {
                    act = Some(Action::OpenSelectedLayerEditor);
                } else if resp.clicked() {
                    act = Some(Action::SampleSelect(0));
                }
            } else if slot < ins.samples.len().min(MAX_SAMPLES_PER_INSTRUMENT) {
                let s = &ins.samples[slot];
                let sel = slot == app.selected_sample;
                let (tag, tag_col) = sample_badge(s, pal, app);
                let bg = if sel {
                    mix(pal.select_bg, tag_col, 0.18)
                } else if resp.hovered() {
                    mix(pal.panel_bg2, tag_col, 0.16)
                } else {
                    pal.panel_bg2
                };
                let border = if sel {
                    pal.yellow
                } else if resp.hovered() {
                    pal.white
                } else {
                    pal.panel_line_dim
                };
                p.rect_filled(rr, 0.0, bg);
                p.rect_stroke(
                    rr,
                    0.0,
                    Stroke::new(1.0_f32, border),
                    egui::StrokeKind::Inside,
                );
                p.rect_filled(
                    Rect::from_min_size(rr.min, Vec2::new(3.0, rr.height())),
                    0.0,
                    if sel { pal.yellow } else { tag_col },
                );

                // Subtle inline volume fill along the bottom edge.
                let vfrac = (s.volume as f32 / 64.0).clamp(0.0, 1.0);
                if vfrac > 0.01 && rr.height() >= 14.0 {
                    let vw = (rr.width() - 5.0) * vfrac;
                    p.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(rr.min.x + 4.0, rr.max.y - 2.0),
                            Vec2::new(vw, 1.0),
                        ),
                        0.0,
                        mix(pal.scope_bg, if sel { pal.yellow } else { tag_col }, 0.55),
                    );
                }

                p.text(
                    Pos2::new(rr.min.x + 7.0, rr.center().y),
                    Align2::LEFT_CENTER,
                    format!("{slot:02X}"),
                    font_mono((mono_fs - 2.0).max(8.0)),
                    if sel { pal.yellow } else { pal.lblue },
                );
                let nm = if s.name.is_empty() {
                    "(unnamed)"
                } else {
                    s.name.as_str()
                };
                let has_thumb = !s.data.is_empty() && rr.width() >= 140.0 * sc;
                let thumb_reserve = if has_thumb { 36.0 * sc } else { 0.0 };
                let max_chars =
                    ((rr.width() - 58.0 - thumb_reserve) / 6.2).floor().max(6.0) as usize;
                let short: String = nm.chars().take(max_chars).collect();
                p.text(
                    Pos2::new(rr.min.x + 26.0, rr.center().y),
                    Align2::LEFT_CENTER,
                    short,
                    font_ui_bold((fs - 1.0).max(8.5)),
                    if sel { pal.yellow } else { pal.white },
                );
                let pill_r = Rect::from_min_size(
                    Pos2::new(rr.max.x - 24.0, rr.min.y + 2.0),
                    Vec2::new(21.0, (rr.height() - 4.0).max(9.0)),
                );
                // Crisp inline mini waveform thumbnail per layer!
                if has_thumb {
                    let tw = 30.0 * sc;
                    let th = (rr.height() - 5.0).max(7.0);
                    let tr = Rect::from_min_size(
                        Pos2::new(pill_r.min.x - tw - 4.0, rr.center().y - th * 0.5),
                        Vec2::new(tw, th),
                    );
                    p.rect_filled(tr, 0.0, mix(pal.scope_bg, tag_col, 0.08));
                    let len = s.frames();
                    let ch = s.channels();
                    let raw = s.data.raw();
                    let cols = (tr.width().round() as usize).clamp(8, 36);
                    let mid_y = tr.center().y;
                    let half_h = (tr.height() * 0.44).max(2.0);
                    let wcol = if sel { pal.yellow } else { tag_col };
                    for ci in 0..cols {
                        let a = ci * len / cols;
                        let b = ((ci + 1) * len / cols).max(a + 1).min(len);
                        let mut pk = 0.0_f32;
                        for i in a..b {
                            let v = if ch == 2 {
                                (raw[i * 2] + raw[i * 2 + 1]) * 0.5
                            } else {
                                raw[i]
                            };
                            pk = pk.max(v.abs());
                        }
                        let x = tr.min.x + ci as f32 + 0.5;
                        let h = (pk.clamp(0.0, 1.0) * half_h).max(0.5);
                        p.line_segment(
                            [Pos2::new(x, mid_y - h), Pos2::new(x, mid_y + h)],
                            Stroke::new(1.0_f32, wcol),
                        );
                    }
                }
                p.rect_filled(pill_r, 0.0, mix(pal.scope_bg, tag_col, 0.22));
                p.text(
                    pill_r.center(),
                    Align2::CENTER_CENTER,
                    tag,
                    font_mono((mono_fs - 2.5).max(7.5)),
                    if sel { pal.yellow } else { tag_col },
                );
                set_hint_on_hover(
                    &resp,
                    app,
                    "Click selects & previews layer; double-click edits; Wheel cycles",
                );
                if resp.double_clicked() {
                    app.selected_sample = slot;
                    act = Some(Action::OpenSelectedLayerEditor);
                } else if resp.clicked() {
                    act = Some(Action::SampleSelect(slot));
                }
            } else {
                p.rect_filled(rr, 0.0, mix(pal.scope_bg, pal.panel_bg, 0.22));
                p.rect_stroke(
                    rr,
                    0.0,
                    Stroke::new(1.0_f32, mix(pal.scope_bg, pal.panel_line, 0.22)),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    Pos2::new(rr.min.x + 7.0, rr.center().y),
                    Align2::LEFT_CENTER,
                    format!("{slot:02X}"),
                    font_mono((mono_fs - 2.5).max(7.5)),
                    mix(pal.dgray, pal.scope_bg, 0.45),
                );
            }
        }
    }

    // Adaptive Selected-Layer Inspector card.
    {
        let (card_title, card_accent) = if legacy_sid {
            ("LAYER 00  SID PATCH".to_string(), pal.lgreen)
        } else if let Some(s) = ins.samples.get(app.selected_sample) {
            if let Some(gen) = s.generator.as_deref() {
                (
                    format!(
                        "LAYER {:02X}  {}",
                        app.selected_sample,
                        generator_long_label(gen.model)
                    ),
                    generator_color(gen.model, pal, app),
                )
            } else {
                (
                    format!("LAYER {:02X}  AUDIO SAMPLE", app.selected_sample),
                    pal.lcyan,
                )
            }
        } else {
            ("NO LAYER SELECTED".to_string(), pal.dgray)
        };

        let p = ui.painter();
        p.rect_filled(insp_rect, 0.0, mix(pal.panel_bg, pal.black, 0.22));
        p.rect_stroke(
            insp_rect,
            0.0,
            Stroke::new(1.0_f32, mix(pal.panel_line_dim, card_accent, 0.45)),
            egui::StrokeKind::Inside,
        );
        let ch_h = (22.0 * sc).round();
        let chead = Rect::from_min_size(insp_rect.min, Vec2::new(insp_rect.width(), ch_h));
        p.rect_filled(chead, 0.0, mix(pal.scope_bg, card_accent, 0.20));
        p.rect_filled(
            Rect::from_min_size(chead.min, Vec2::new(3.0, ch_h)),
            0.0,
            card_accent,
        );
        p.line_segment(
            [chead.left_bottom(), chead.right_bottom()],
            Stroke::new(1.0_f32, mix(pal.panel_line_dim, card_accent, 0.6)),
        );
        p.text(
            Pos2::new(chead.min.x + 8.0, chead.center().y),
            Align2::LEFT_CENTER,
            card_title,
            font_ui_bold((fs - 0.5).max(9.0)),
            card_accent,
        );

        let body = Rect::from_min_max(
            Pos2::new(insp_rect.min.x + 1.0, chead.max.y),
            Pos2::new(insp_rect.max.x - 1.0, insp_rect.max.y - 1.0),
        )
        .shrink(8.0);
        let cta_h = (26.0 * sc).clamp(22.0, 30.0).round();
        let cta_rect = snap_rect(
            Rect::from_min_size(
                Pos2::new(body.min.x, body.max.y - cta_h),
                Vec2::new(body.width(), cta_h),
            ),
            ppp,
        );
        let mat_gap = 5.0;
        let half_w = ((body.width() - mat_gap) * 0.5).floor();

        if legacy_sid {
            p.text(
                Pos2::new(body.min.x, body.min.y + 18.0),
                Align2::LEFT_CENTER,
                "Legacy SID patch instrument.",
                font_ui(fs),
                pal.white,
            );
            p.text(
                Pos2::new(body.min.x, body.min.y + 36.0),
                Align2::LEFT_CENTER,
                "Open Sound Lab to sculpt oscillators,\nfilters and envelopes.",
                font_ui(fs - 0.5),
                pal.lgray,
            );
            let mut c_ui = ui.new_child(egui::UiBuilder::new().max_rect(cta_rect));
            let cta_r = bevel_button(
                &mut c_ui,
                "EDIT PATCH [Enter]",
                pal,
                true,
                Some(pal.yellow),
                Some(mix(pal.btn_bg, pal.lgreen, 0.25)),
                cta_rect.size(),
                fs,
            );
            hint_on_hover(&cta_r, app, &Action::OpenSelectedLayerEditor);
            if cta_r.clicked() {
                act = Some(Action::OpenSelectedLayerEditor);
            }
        } else if let Some(s) = ins.samples.get(app.selected_sample) {
            if let Some(gen) = s.generator.as_deref() {
                let mut cy = body.min.y + 2.0;
                // Model readout pill + top 3 controls with visual horizontal gauges.
                let m_rect = snap_rect(
                    Rect::from_min_size(Pos2::new(body.min.x, cy), Vec2::new(body.width(), 19.0)),
                    ppp,
                );
                p.rect_filled(m_rect, 0.0, pal.scope_bg);
                p.rect_stroke(
                    m_rect,
                    0.0,
                    Stroke::new(1.0_f32, pal.panel_line_dim),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    Pos2::new(m_rect.min.x + 6.0, m_rect.center().y),
                    Align2::LEFT_CENTER,
                    "MODEL",
                    font_mono((fs - 2.0).max(8.0)),
                    pal.dgray,
                );
                p.text(
                    Pos2::new(m_rect.max.x - 6.0, m_rect.center().y),
                    Align2::RIGHT_CENTER,
                    gen.model.label(),
                    font_mono((fs - 1.0).max(8.5)),
                    card_accent,
                );
                cy = m_rect.max.y + 8.0;

                section_header(
                    p,
                    body.min.x,
                    cy,
                    body.width(),
                    "MACRO READOUT",
                    card_accent,
                    pal,
                    (fs - 1.5).max(8.0),
                );
                cy += 10.0;
                for c in gen.controls().iter().take(4) {
                    if cy + 20.0 > cta_rect.min.y - cell_h * 2.0 - 44.0 {
                        break;
                    }
                    let v = gen.get_param(c.param);
                    let frac = ((v - c.min) as f32 / (c.max - c.min).max(1) as f32).clamp(0.0, 1.0);
                    let txt = crate::synth::format_param(c.param, v);
                    let gr = snap_rect(
                        Rect::from_min_size(
                            Pos2::new(body.min.x, cy),
                            Vec2::new(body.width(), 17.0),
                        ),
                        ppp,
                    );
                    p.rect_filled(gr, 0.0, pal.scope_bg);
                    p.rect_filled(
                        Rect::from_min_size(
                            gr.min,
                            Vec2::new((gr.width() * frac).max(0.0), gr.height()),
                        ),
                        0.0,
                        mix(pal.scope_bg, card_accent, 0.24),
                    );
                    p.rect_stroke(
                        gr,
                        0.0,
                        Stroke::new(1.0_f32, pal.panel_line_dim),
                        egui::StrokeKind::Inside,
                    );
                    p.text(
                        Pos2::new(gr.min.x + 6.0, gr.center().y),
                        Align2::LEFT_CENTER,
                        c.label.to_uppercase(),
                        font_mono((fs - 2.0).max(8.0)),
                        pal.lgray,
                    );
                    p.text(
                        Pos2::new(gr.max.x - 6.0, gr.center().y),
                        Align2::RIGHT_CENTER,
                        txt,
                        font_mono((fs - 1.5).max(8.0)),
                        pal.white,
                    );
                    cy += 20.0;
                }

                // 2×2 Layer Mix Matrix pinned above hints + CTA.
                let hint_y2 = cta_rect.min.y - 8.0;
                let hint_y1 = hint_y2 - 12.0;
                let row2_y = hint_y1 - cell_h - 10.0;
                let row1_y = row2_y - cell_h - mat_gap;
                let mix_sec_y = row1_y - 9.0;
                p.text(
                    Pos2::new(body.min.x, hint_y1),
                    Align2::LEFT_CENTER,
                    "Patch: edit in Sound Lab.",
                    font_ui((fs - 2.0).max(8.0)),
                    pal.dgray,
                );
                p.text(
                    Pos2::new(body.min.x, hint_y2),
                    Align2::LEFT_CENTER,
                    "Mix fields are per layer.",
                    font_ui((fs - 2.0).max(8.0)),
                    pal.dgray,
                );
                section_header(
                    ui.painter(),
                    body.min.x,
                    mix_sec_y,
                    body.width(),
                    "LAYER MIX",
                    pal.yellow,
                    pal,
                    (fs - 1.5).max(8.0),
                );

                for (col, row, lbl, f, rng, acc, hint) in [
                    (
                        0,
                        0,
                        "VOL",
                        NumField::SmpVolume,
                        0..=64,
                        pal.lgreen,
                        "Layer volume (0-64)",
                    ),
                    (
                        1,
                        0,
                        "PAN",
                        NumField::SmpPanning,
                        0..=255,
                        pal.yellow,
                        "Layer panning (0-255, 128=center)",
                    ),
                    (
                        0,
                        1,
                        "FIN",
                        NumField::SmpFinetune,
                        -128..=127,
                        pal.lcyan,
                        "Layer finetune (hex 00-FF, signed)",
                    ),
                    (
                        1,
                        1,
                        "REL",
                        NumField::SmpRelNote,
                        -128..=127,
                        pal.lcyan,
                        "Layer relative note (-128..127)",
                    ),
                ] {
                    let cr = Rect::from_min_size(
                        Pos2::new(
                            body.min.x + col as f32 * (half_w + mat_gap),
                            if row == 0 { row1_y } else { row2_y },
                        ),
                        Vec2::new(half_w, cell_h),
                    );
                    let fe = meter_drag_cell(
                        ui, cr, app, eng, lbl, f, rng, acc, true, hint, pal, fs, ppp,
                    );
                    if let Some(u) = fe.update {
                        field_updates.push(u);
                    }
                    if let Some(c) = fe.undo_commit {
                        undo_commits.push(c);
                    }
                }

                let mut c_ui = ui.new_child(egui::UiBuilder::new().max_rect(cta_rect));
                let cta_r = bevel_button(
                    &mut c_ui,
                    "EDIT PATCH [Enter]",
                    pal,
                    true,
                    Some(pal.yellow),
                    Some(mix(pal.btn_bg, card_accent, 0.28)),
                    cta_rect.size(),
                    fs,
                );
                hint_on_hover(&cta_r, app, &Action::OpenSelectedLayerEditor);
                if cta_r.clicked() {
                    act = Some(Action::OpenSelectedLayerEditor);
                }
            } else {
                let len = s.frames() as i32;
                let mut cy = body.min.y + 4.0;
                section_header(
                    p,
                    body.min.x,
                    cy,
                    body.width(),
                    "AUDIO SPECS",
                    pal.lcyan,
                    pal,
                    (fs - 1.5).max(8.0),
                );
                cy += 11.0;
                let spec_rect = snap_rect(
                    Rect::from_min_size(Pos2::new(body.min.x, cy), Vec2::new(body.width(), 20.0)),
                    ppp,
                );
                p.rect_filled(spec_rect, 0.0, pal.scope_bg);
                p.rect_stroke(
                    spec_rect,
                    0.0,
                    Stroke::new(1.0_f32, pal.panel_line_dim),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    Pos2::new(spec_rect.min.x + 6.0, spec_rect.center().y),
                    Align2::LEFT_CENTER,
                    format!("{} FRAMES", s.frames()),
                    font_mono((fs - 1.5).max(8.0)),
                    pal.white,
                );
                p.text(
                    Pos2::new(spec_rect.max.x - 6.0, spec_rect.center().y),
                    Align2::RIGHT_CENTER,
                    if s.is_stereo() { "STEREO" } else { "MONO" },
                    font_mono((fs - 1.5).max(8.0)),
                    pal.lcyan,
                );
                cy = spec_rect.max.y + 6.0;

                // Loop & Bits toggle row.
                let lbtn_w = (body.width() - 62.0).max(60.0);
                let lbtn_r = flag_pill(
                    ui,
                    Rect::from_min_size(Pos2::new(body.min.x, cy), Vec2::new(lbtn_w, 20.0)),
                    &format!("LOOP: {}", s.loop_type.label()),
                    s.loop_type != LoopType::None,
                    pal.lblue,
                    pal,
                    fs - 1.0,
                    ppp,
                );
                set_hint_on_hover(
                    &lbtn_r,
                    app,
                    "Cycle sample loop mode (Off / Forward / Ping-Pong)",
                );
                if lbtn_r.clicked() {
                    act = Some(Action::SampleLoopCycle);
                }
                let bit_r = flag_pill(
                    ui,
                    Rect::from_min_size(
                        Pos2::new(body.min.x + lbtn_w + 4.0, cy),
                        Vec2::new(body.width() - lbtn_w - 4.0, 20.0),
                    ),
                    &format!("{} BIT", s.bits),
                    s.bits == 16,
                    pal.lcyan,
                    pal,
                    fs - 1.0,
                    ppp,
                );
                set_hint_on_hover(&bit_r, app, "Toggle 8/16-bit sample storage");
                if bit_r.clicked() {
                    act = Some(Action::SampleBitsCycle);
                }
                cy += 29.0;

                section_header(
                    ui.painter(),
                    body.min.x,
                    cy,
                    body.width(),
                    "LOOP BOUNDS",
                    pal.lblue,
                    pal,
                    (fs - 1.5).max(8.0),
                );
                cy += 9.0;
                for (col, lbl, f, hint) in [
                    (0, "STR", NumField::SmpLoopStart, "Sample loop start frame"),
                    (
                        1,
                        "LEN",
                        NumField::SmpLoopLength,
                        "Sample loop length in frames",
                    ),
                ] {
                    let cr = Rect::from_min_size(
                        Pos2::new(body.min.x + col as f32 * (half_w + mat_gap), cy),
                        Vec2::new(half_w, cell_h),
                    );
                    let fe = meter_drag_cell(
                        ui,
                        cr,
                        app,
                        eng,
                        lbl,
                        f,
                        0..=len.max(0),
                        pal.lblue,
                        true,
                        hint,
                        pal,
                        fs,
                        ppp,
                    );
                    if let Some(u) = fe.update {
                        field_updates.push(u);
                    }
                    if let Some(c) = fe.undo_commit {
                        undo_commits.push(c);
                    }
                }

                // 2×2 Layer Mix Matrix pinned above CTA.
                let row2_y = cta_rect.min.y - cell_h - 8.0;
                let row1_y = row2_y - cell_h - mat_gap;
                let mix_sec_y = row1_y - 9.0;
                section_header(
                    ui.painter(),
                    body.min.x,
                    mix_sec_y,
                    body.width(),
                    "LAYER MIX",
                    pal.yellow,
                    pal,
                    (fs - 1.5).max(8.0),
                );
                for (col, row, lbl, f, rng, acc, hint) in [
                    (
                        0,
                        0,
                        "VOL",
                        NumField::SmpVolume,
                        0..=64,
                        pal.lgreen,
                        "Layer volume (0-64)",
                    ),
                    (
                        1,
                        0,
                        "PAN",
                        NumField::SmpPanning,
                        0..=255,
                        pal.yellow,
                        "Layer panning (0-255, 128=center)",
                    ),
                    (
                        0,
                        1,
                        "FIN",
                        NumField::SmpFinetune,
                        -128..=127,
                        pal.lcyan,
                        "Layer finetune (hex 00-FF, signed)",
                    ),
                    (
                        1,
                        1,
                        "REL",
                        NumField::SmpRelNote,
                        -128..=127,
                        pal.lcyan,
                        "Layer relative note (-128..127)",
                    ),
                ] {
                    let cr = Rect::from_min_size(
                        Pos2::new(
                            body.min.x + col as f32 * (half_w + mat_gap),
                            if row == 0 { row1_y } else { row2_y },
                        ),
                        Vec2::new(half_w, cell_h),
                    );
                    let fe = meter_drag_cell(
                        ui, cr, app, eng, lbl, f, rng, acc, true, hint, pal, fs, ppp,
                    );
                    if let Some(u) = fe.update {
                        field_updates.push(u);
                    }
                    if let Some(c) = fe.undo_commit {
                        undo_commits.push(c);
                    }
                }

                let mut c_ui = ui.new_child(egui::UiBuilder::new().max_rect(cta_rect));
                let cta_r = bevel_button(
                    &mut c_ui,
                    "EDIT SAMPLE [Enter]",
                    pal,
                    true,
                    Some(pal.yellow),
                    Some(mix(pal.btn_bg, pal.lcyan, 0.22)),
                    cta_rect.size(),
                    fs,
                );
                hint_on_hover(&cta_r, app, &Action::OpenSelectedLayerEditor);
                if cta_r.clicked() {
                    act = Some(Action::OpenSelectedLayerEditor);
                }
            }
        } else {
            p.text(
                Pos2::new(body.center().x, body.min.y + 34.0),
                Align2::CENTER_CENTER,
                "EMPTY LAYER SLOT",
                font_ui_bold(fs + 0.5),
                pal.lgray,
            );
            p.text(
                Pos2::new(body.center().x, body.min.y + 56.0),
                Align2::CENTER_CENTER,
                "Import audio or add a Synth, Drum,\nFX, SID or LOOM3 layer.",
                font_ui(fs - 0.5),
                pal.dgray,
            );
            let mut c_ui = ui.new_child(egui::UiBuilder::new().max_rect(cta_rect));
            let cta_r = bevel_button(
                &mut c_ui,
                "NEW LAYER",
                pal,
                true,
                Some(pal.yellow),
                None,
                cta_rect.size(),
                fs,
            );
            set_hint_on_hover(&cta_r, app, "Add a new sample or generator layer");
            if cta_r.clicked() {
                act = Some(Action::SampleNew);
            }
        }
    }

    // Bottom layer action toolbar with hairline separator.
    ui.painter().line_segment(
        [
            Pos2::new(r_pad.min.x, tb_rect.min.y - 2.0),
            Pos2::new(r_pad.max.x, tb_rect.min.y - 2.0),
        ],
        Stroke::new(1.0_f32, pal.panel_line_dim),
    );
    let mut tb_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(tb_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    tb_ui.spacing_mut().item_spacing.x = 3.0;
    for (lbl, a, fg, hint) in [
        (
            "New",
            Action::SampleNew,
            Some(pal.lgreen),
            "Add a new blank or generator layer",
        ),
        (
            "Import",
            Action::SampleImport,
            Some(pal.lcyan),
            "Import an audio file as a new layer",
        ),
        (
            "Record",
            Action::OpenAudioRecord,
            None,
            "Record mic / line-in / wave into a new sample or instrument",
        ),
        (
            "Name",
            Action::RenameSample,
            None,
            "Rename the selected layer",
        ),
        (
            "Dup Layer",
            Action::SampleDuplicate,
            None,
            "Duplicate the selected layer",
        ),
    ] {
        let r = bevel_button(
            &mut tb_ui,
            lbl,
            pal,
            false,
            fg,
            None,
            Vec2::new(0.0, bh),
            fs - 1.0,
        );
        set_hint_on_hover(&r, app, hint);
        if r.clicked() {
            act = Some(a);
        }
    }
    tb_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let del_r = bevel_button(
            ui,
            "Delete",
            pal,
            false,
            Some(pal.lred),
            None,
            Vec2::new(0.0, bh),
            fs - 1.0,
        );
        set_hint_on_hover(&del_r, app, "Delete the selected layer");
        if del_r.clicked() {
            act = Some(Action::SampleDelete);
        }
        let move_r = bevel_button(
            ui,
            "To New INS",
            pal,
            false,
            None,
            None,
            Vec2::new(0.0, bh),
            fs - 1.0,
        );
        set_hint_on_hover(
            &move_r,
            app,
            "Move the selected layer into a new instrument",
        );
        if move_r.clicked() {
            act = Some(Action::MoveSampleNewInstrument);
        }
    });

    // ── Bottom Pro Layer Preview Waveform Panel ─────────────────────────
    let smp = ins.samples.get(app.selected_sample);
    let title_name = smp
        .map(|s| {
            if s.name.is_empty() {
                "(unnamed)"
            } else {
                s.name.as_str()
            }
        })
        .unwrap_or("(no sample)");
    let pinner = panel_frame(
        ui,
        preview_rect,
        &format!(
            "LAYER PREVIEW   SMP {:02X}   {title_name}",
            app.selected_sample
        ),
        pal.yellow,
        pal,
        header_h,
    );
    let p_pad = pinner.shrink(6.0);
    match smp {
        Some(s) if !s.data.is_empty() => {
            let len = s.frames();
            let play_pos = eng.preview_sample_pos(ins_num, app.selected_sample);
            let playing = play_pos.is_some();
            let cur_frame = if playing {
                play_pos.unwrap_or(0.0).round() as usize
            } else {
                app.preview_cursor_frame(ins_num, app.selected_sample, len)
                    .unwrap_or(0)
            };
            let pct = ((cur_frame as f64 / len.max(1) as f64) * 100.0).round() as i32;
            let loop_txt = if s.has_valid_loop() {
                format!(
                    "LOOP {} {}+{}",
                    s.loop_type.label(),
                    s.loop_start,
                    s.loop_length
                )
            } else {
                "ONE-SHOT".into()
            };

            let info_h = (bh + 1.0).round();
            let info_rect = Rect::from_min_size(p_pad.min, Vec2::new(p_pad.width(), info_h));
            let mut i_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(info_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            i_ui.spacing_mut().item_spacing.x = 6.0;
            let state_col = if playing { pal.yellow } else { pal.lgreen };
            let (st_r, _) = i_ui.allocate_exact_size(Vec2::new(50.0, 15.0), Sense::hover());
            i_ui.painter()
                .rect_filled(st_r, 0.0, mix(pal.scope_bg, state_col, 0.22));
            i_ui.painter().rect_stroke(
                st_r,
                0.0,
                Stroke::new(1.0_f32, state_col),
                egui::StrokeKind::Inside,
            );
            i_ui.painter().text(
                st_r.center(),
                Align2::CENTER_CENTER,
                if playing { "PLAY" } else { "READY" },
                font_mono((fs - 1.5).max(8.0)),
                state_col,
            );
            i_ui.label(
                egui::RichText::new(format!(
                    "{:05} / {len}  ({pct:3}%)",
                    cur_frame.min(len.saturating_sub(1))
                ))
                .font(font_mono((mono_fs - 0.5).max(9.0)))
                .color(if playing { pal.yellow } else { pal.white }),
            );
            i_ui.label(
                egui::RichText::new(loop_txt)
                    .font(font_mono((mono_fs - 1.0).max(8.5)))
                    .color(if s.has_valid_loop() {
                        pal.lblue
                    } else {
                        pal.dgray
                    }),
            );
            i_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let edit_r = bevel_button(
                    ui,
                    "EDIT [Enter]",
                    pal,
                    false,
                    Some(pal.white),
                    None,
                    Vec2::new(0.0, bh - 2.0),
                    fs - 1.0,
                );
                hint_on_hover(&edit_r, app, &Action::OpenSelectedLayerEditor);
                if edit_r.clicked() {
                    act = Some(Action::OpenSelectedLayerEditor);
                }
                let play_r = bevel_button(
                    ui,
                    if playing {
                        "PAUSE [Space]"
                    } else {
                        "PLAY [Space]"
                    },
                    pal,
                    playing,
                    Some(if playing { pal.yellow } else { pal.white }),
                    None,
                    Vec2::new(0.0, bh - 2.0),
                    fs - 1.0,
                );
                set_hint_on_hover(&play_r, app, "Play or pause sample preview (Space)");
                if play_r.clicked() {
                    act = Some(Action::ToggleSamplePreview);
                }
                // Compact clickable 1-octave mini audition keyboard (C-4..B-4).
                if ui.available_width() >= 152.0 * sc {
                    let kw = (11.0 * sc).round();
                    let kh = (bh - 3.0).max(13.0);
                    let kb_w = kw * 12.0 + 11.0;
                    let (kr, _) = ui.allocate_exact_size(Vec2::new(kb_w, kh), Sense::hover());
                    const IS_BLACK: [bool; 12] = [
                        false, true, false, true, false, false, true, false, true, false, true,
                        false,
                    ];
                    const NAMES: [&str; 12] = [
                        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
                    ];
                    for semi in 0..12u8 {
                        let kx = kr.min.x + semi as f32 * (kw + 1.0);
                        let key_r = Rect::from_min_size(Pos2::new(kx, kr.min.y), Vec2::new(kw, kh));
                        let kresp = ui.interact(
                            key_r,
                            ui.scope_id().with(("lt_ins_aud_key", semi)),
                            Sense::click(),
                        );
                        let is_blk = IS_BLACK[semi as usize];
                        let note = 49u8 + semi;
                        let bg = if kresp.hovered() {
                            pal.yellow
                        } else if app.preview_note == Some(note) {
                            pal.lcyan
                        } else if is_blk {
                            if pal.is_light {
                                pal.dgray
                            } else {
                                pal.scope_bg
                            }
                        } else {
                            if pal.is_light {
                                pal.white
                            } else {
                                pal.lgray
                            }
                        };
                        let kp = ui.painter();
                        kp.rect_filled(key_r, 0.0, bg);
                        kp.rect_stroke(
                            key_r,
                            0.0,
                            Stroke::new(1.0_f32, pal.panel_line_dim),
                            egui::StrokeKind::Inside,
                        );
                        if kresp.hovered() {
                            app.hover_hint = Some(format!("Audition {}-4", NAMES[semi as usize]));
                        }
                        if kresp.clicked() {
                            act = Some(Action::JamPadNote(note));
                        }
                    }
                }
            });

            let wr = snap_rect(
                Rect::from_min_max(Pos2::new(p_pad.min.x, info_rect.max.y + 4.0), p_pad.max),
                ppp,
            );
            let w_resp = ui.interact(
                wr,
                ui.scope_id().with("lt_ins_wave"),
                Sense::click_and_drag(),
            );
            hint_on_hover(&w_resp, app, &Action::PreviewScrub);
            let sel = app.sample.wave_sel.filter(|(a, b)| b > a && *b <= len);
            draw_pro_preview_waveform(
                ui.painter(),
                wr,
                s,
                play_pos.unwrap_or(cur_frame as f64),
                sel,
                pal,
                app.theme,
                ppp,
            );
            if (w_resp.clicked() || w_resp.dragged()) && w_resp.interact_pointer_pos().is_some() {
                let mx = w_resp.interact_pointer_pos().unwrap().x;
                let frac = ((mx - wr.min.x) / wr.width().max(1.0)).clamp(0.0, 1.0);
                scrub_frame = Some((frac * len as f32).round() as usize);
            }
        }
        Some(_) => {
            let empty_wr = snap_rect(p_pad, ppp);
            let p = ui.painter();
            p.rect_filled(empty_wr, 0.0, mapped(app.theme, 0x000810));
            p.rect_stroke(
                empty_wr,
                0.0,
                Stroke::new(1.0_f32, pal.panel_line),
                egui::StrokeKind::Inside,
            );
            let cy = snap_px(empty_wr.center().y, ppp);
            p.line_segment(
                [
                    Pos2::new(empty_wr.min.x + 1.0, cy),
                    Pos2::new(empty_wr.max.x - 1.0, cy),
                ],
                Stroke::new(1.0_f32, mapped(app.theme, 0x183654)),
            );
            let mut e_ui = ui.new_child(egui::UiBuilder::new().max_rect(empty_wr));
            e_ui.centered_and_justified(|ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("EMPTY SAMPLE LAYER")
                            .font(font_ui_bold(fs))
                            .color(pal.dgray),
                    );
                    let edit_r = bevel_button(
                        ui,
                        "EDIT [Enter]",
                        pal,
                        false,
                        Some(pal.white),
                        None,
                        Vec2::new(0.0, bh),
                        fs - 0.5,
                    );
                    hint_on_hover(&edit_r, app, &Action::OpenSelectedLayerEditor);
                    if edit_r.clicked() {
                        act = Some(Action::OpenSelectedLayerEditor);
                    }
                });
            });
        }
        None => {
            let empty_wr = snap_rect(p_pad, ppp);
            ui.painter()
                .rect_filled(empty_wr, 0.0, mapped(app.theme, 0x000810));
            ui.painter().rect_stroke(
                empty_wr,
                0.0,
                Stroke::new(1.0_f32, pal.panel_line),
                egui::StrokeKind::Inside,
            );
            let mut e_ui = ui.new_child(egui::UiBuilder::new().max_rect(empty_wr));
            e_ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new(
                        "NO SAMPLE SELECTED  —  Pick a slot in LAYERS or click Import / New",
                    )
                    .font(font_ui(fs))
                    .color(pal.dgray),
                );
            });
        }
    }

    // ── Apply deferred mutations cleanly ────────────────────────────────
    if let Some(op) = env_mut {
        let is_drag_op = matches!(&op, EnvOp::Move(..) | EnvOp::SetCurve(..));
        let before = if is_drag_op {
            None
        } else {
            Some(eng.module.clone())
        };
        let undo_label = match &op {
            EnvOp::Add(..) => Some("add envelope point"),
            EnvOp::Remove(..) => Some("delete envelope point"),
            EnvOp::ResetCurve(..) => Some("reset envelope curve"),
            EnvOp::FitCurve(..) => Some("draw envelope curve"),
            EnvOp::Move(..) | EnvOp::SetCurve(..) => None,
        };
        let mut mutated = false;
        let arc = Arc::clone(&app.engine);
        let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
        let idx = (app.selected_instrument.max(1) - 1) as usize;
        let mut needs_min_msg = false;
        if let Some(ins) = e.module.instruments.get_mut(idx) {
            let max_env_ticks = env_graph_ticks(ins).max(0) as u16;
            let (kind, env) = match &op {
                EnvOp::Add(k, _, _)
                | EnvOp::Move(k, _, _, _)
                | EnvOp::Remove(k, _)
                | EnvOp::SetCurve(k, _, _)
                | EnvOp::ResetCurve(k, _)
                | EnvOp::FitCurve(k, _) => (
                    *k,
                    match k {
                        EnvKind::Vol => &mut ins.vol_env,
                        EnvKind::Pan => &mut ins.pan_env,
                    },
                ),
            };
            let center = if kind == EnvKind::Pan { 32 } else { 64 };
            match op {
                EnvOp::Add(_, tx, val) => {
                    if env.points.is_empty() {
                        env.points = vec![(0, center), (63, center)];
                        env.curves.clear();
                    }
                    if env.points.len() < MAX_ENVELOPE_POINTS {
                        env.flags |= EnvelopeFlag::On as u8;
                        let pos = env.insert_point(tx, val.min(64), 0);
                        app.instrument.env_point_sel = Some(pos);
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(
                                ui.scope_id().with("lt_ins_env_drag"),
                                EnvDragState {
                                    mode: EnvDragMode::Point(kind, pos),
                                    samples: Vec::new(),
                                },
                            )
                        });
                        let last = env.points.len().saturating_sub(1) as u8;
                        env.sustain = env.sustain.min(last);
                        env.loop_start = env.loop_start.min(last);
                        env.loop_end = env.loop_end.clamp(env.loop_start, last);
                        e.module.modified = true;
                        mutated = true;
                    }
                }
                EnvOp::Move(_, pi, tx, val) => {
                    if pi < env.points.len() {
                        let min_t = if pi == 0 { 0 } else { env.points[pi - 1].0 };
                        let max_t = if pi + 1 >= env.points.len() {
                            max_env_ticks
                        } else {
                            env.points[pi + 1].0
                        };
                        let next_pt = (tx.clamp(min_t, max_t), val.min(64));
                        if env.points[pi] != next_pt {
                            env.points[pi] = next_pt;
                            e.module.modified = true;
                            mutated = true;
                        }
                    }
                }
                EnvOp::Remove(_, pi) => {
                    if env.points.len() <= 2 {
                        needs_min_msg = true;
                    } else if env.remove_point(pi) {
                        let last = env.points.len().saturating_sub(1) as u8;
                        env.sustain = env.sustain.min(last);
                        env.loop_start = env.loop_start.min(last);
                        env.loop_end = env.loop_end.clamp(env.loop_start, last);
                        app.instrument.env_point_sel = None;
                        e.module.modified = true;
                        mutated = true;
                    }
                }
                EnvOp::SetCurve(_, pi, curve) => {
                    let curve = curve.clamp(-100, 100);
                    if pi < env.points.len() && env.curve_at(pi) != curve {
                        env.set_curve(pi, curve);
                        e.module.modified = true;
                        mutated = true;
                    }
                }
                EnvOp::ResetCurve(_, pi) => {
                    if pi < env.points.len() && env.curve_at(pi) != 0 {
                        env.set_curve(pi, 0);
                        e.module.modified = true;
                        mutated = true;
                    }
                }
                EnvOp::FitCurve(_, fitted) => {
                    if fitted.len() >= 2 {
                        let r_min = fitted.iter().map(|p| p.0).min().unwrap_or(0);
                        let r_max = fitted.iter().map(|p| p.0).max().unwrap_or(0);
                        let mut combined: Vec<((u16, u16), i8)> = env
                            .points
                            .iter()
                            .copied()
                            .zip((0..env.points.len()).map(|i| env.curve_at(i)))
                            .filter(|((t, _), _)| *t < r_min || *t > r_max)
                            .collect();
                        combined.extend(fitted.into_iter().map(|(t, v, c)| {
                            ((t.min(max_env_ticks), v.min(64)), c.clamp(-100, 100))
                        }));
                        combined.sort_by_key(|((t, _), _)| *t);
                        if combined.len() > MAX_ENVELOPE_POINTS {
                            let last = combined.pop().unwrap();
                            combined.truncate(MAX_ENVELOPE_POINTS - 1);
                            combined.push(last);
                        }
                        if combined.len() >= 2 {
                            env.points = combined.iter().map(|&(p, _)| p).collect();
                            env.curves = combined.iter().map(|&(_, c)| c).collect();
                            env.sync_curves();
                            env.flags |= EnvelopeFlag::On as u8;
                            let last = env.points.len().saturating_sub(1) as u8;
                            env.sustain = env.sustain.min(last);
                            env.loop_start = env.loop_start.min(last);
                            env.loop_end = env.loop_end.clamp(env.loop_start, last);
                            e.module.modified = true;
                            mutated = true;
                        }
                    }
                }
            }
        }
        drop(e);
        if needs_min_msg {
            app.set_status("Envelope needs at least 2 points");
        }
        if mutated {
            if let (Some(lbl), Some(b)) = (undo_label, before) {
                app.record_module_undo_labeled(b, lbl);
            } else if is_drag_op {
                let env_undo_id = ui.scope_id().with("lt_ins_env_undo");
                ui.ctx().data_mut(|d| {
                    if let Some((b, _, lbl)) =
                        d.get_temp::<(std::sync::Arc<crate::model::Module>, bool, &'static str)>(
                            env_undo_id,
                        )
                    {
                        d.insert_temp(env_undo_id, (b, true, lbl));
                    }
                });
            }
        }
        dirty = true;
    }
    for (note_idx, cycle) in map_paints {
        let before = if cycle {
            Some(eng.module.clone())
        } else {
            None
        };
        let arc = Arc::clone(&app.engine);
        let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
        let idx = (app.selected_instrument.max(1) - 1) as usize;
        let mut changed_to: Option<u8> = None;
        let mut empty_ins = false;
        if let Some(ins) = e.module.instruments.get_mut(idx) {
            let count = ins.samples.len();
            if count > 0 {
                let next = if cycle {
                    ((ins.sample_map[note_idx] as usize + 1) % count) as u8
                } else {
                    app.selected_sample.min(count - 1) as u8
                };
                if ins.sample_map[note_idx] != next {
                    ins.sample_map[note_idx] = next;
                    e.module.modified = true;
                    changed_to = Some(next);
                }
            } else {
                empty_ins = true;
            }
        }
        drop(e);
        if empty_ins {
            app.set_status("Add or import a sample before mapping notes");
        } else if let Some(s_idx) = changed_to {
            if let Some(b) = before {
                app.record_module_undo_labeled(b, "sample map");
            } else {
                let map_undo_id = ui.scope_id().with("lt_ins_map_undo");
                ui.ctx().data_mut(|d| {
                    if let Some((b, _)) =
                        d.get_temp::<(std::sync::Arc<crate::model::Module>, bool)>(map_undo_id)
                    {
                        d.insert_temp(map_undo_id, (b, true));
                    }
                });
            }
            app.set_status(format!("Mapped note to sample {:02X}", s_idx));
        }
        dirty = true;
    }
    if let Some(frame) = scrub_frame {
        app.scrub_preview_to_frame(frame);
        dirty = true;
    }
    if !field_updates.is_empty() {
        let arc = Arc::clone(&app.engine);
        let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
        for (field, val) in field_updates {
            app.set_num_field(&mut e, field, val);
        }
        drop(e);
        dirty = true;
    }
    for (before, label) in undo_commits {
        app.record_module_undo_labeled(before, label);
        dirty = true;
    }
    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}

enum EnvOp {
    Add(EnvKind, u16, u16),
    Move(EnvKind, usize, u16, u16),
    Remove(EnvKind, usize),
    SetCurve(EnvKind, usize, i8),
    ResetCurve(EnvKind, usize),
    FitCurve(EnvKind, Vec<(u16, u16, i8)>),
}

#[derive(Clone, Copy)]
enum EnvDragMode {
    Point(EnvKind, usize),
    Curve {
        kind: EnvKind,
        seg: usize,
        start_y: f32,
        start_curve: i8,
        rising: bool,
    },
    Freehand(EnvKind),
}

#[derive(Clone)]
struct EnvDragState {
    mode: EnvDragMode,
    samples: Vec<(u16, u16)>,
}

impl Default for EnvDragState {
    fn default() -> Self {
        EnvDragState {
            mode: EnvDragMode::Freehand(EnvKind::Vol),
            samples: Vec::new(),
        }
    }
}

/// Convert raw Ctrl+drag envelope samples into a compact curved point list.
fn fit_envelope_gesture(samples: &[(u16, u16)], max_tick: u16) -> Vec<(u16, u16, i8)> {
    if samples.len() < 2 {
        return Vec::new();
    }
    let raw: Vec<(f32, f32)> = samples.iter().map(|&(t, v)| (t as f32, v as f32)).collect();
    let mut out: Vec<(u16, u16, i8)> = Vec::new();
    for p in simplify_curve_points(&raw, 5.0) {
        let tick = p.x.round().clamp(0.0, max_tick as f32) as u16;
        let val = p.y.round().clamp(0.0, 64.0) as u16;
        let curve = p.curve.clamp(-100, 100);
        if let Some(last) = out.last_mut() {
            if last.0 == tick {
                *last = (tick, val, curve);
                continue;
            }
        }
        out.push((tick, val, curve));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_env_curve_native(
    p: &egui::Painter,
    rect: Rect,
    ticks: i32,
    env: &crate::model::Envelope,
    color: Color32,
    active: bool,
    is_pan: bool,
    selected: Option<usize>,
    hovered: Option<usize>,
    hovered_seg: Option<usize>,
    pal: &Palette,
    ppp: f32,
) {
    if env.points.is_empty() {
        return;
    }
    let c = if env.enabled() {
        if active {
            color
        } else {
            mix(color, pal.scope_bg, 0.60)
        }
    } else if active {
        pal.dgray
    } else {
        mix(pal.dgray, pal.scope_bg, 0.55)
    };
    let ctrl: Vec<Pos2> = env
        .points
        .iter()
        .map(|&(tx, val)| {
            let (px, py) = env_point_px(
                ticks,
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
    let mut poly: Vec<Pos2> = Vec::with_capacity(ctrl.len() * 8 + 2);
    if let Some(&first) = ctrl.first() {
        poly.push(first);
    }
    for (i, pair) in ctrl.windows(2).enumerate() {
        append_curve_segment(&mut poly, pair[0], pair[1], env.curve_at(i));
    }

    if active && ctrl.len() >= 2 {
        // Loop region soft shading behind the curve.
        if env.flags & EnvelopeFlag::Loop as u8 != 0 {
            if let (Some(&lp0), Some(&lp1)) = (
                ctrl.get(env.loop_start as usize),
                ctrl.get(env.loop_end as usize),
            ) {
                let x0 = lp0.x.min(lp1.x);
                let x1 = lp0.x.max(lp1.x);
                p.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(x0, rect.min.y + 1.0),
                        Pos2::new(x1, rect.max.y - 1.0),
                    ),
                    0.0,
                    Color32::from_rgba_unmultiplied(
                        pal.lcyan.r(),
                        pal.lcyan.g(),
                        pal.lcyan.b(),
                        18,
                    ),
                );
            }
        }
        // Subtle shaded area under curve (or from center for PAN).
        let base_y = if is_pan {
            rect.center().y
        } else {
            rect.max.y - 1.0
        };
        let fill_col = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 30);
        draw_curve_fill(p, &poly, base_y, fill_col, rect);
    }

    if ctrl.len() >= 2 {
        p.add(Shape::line(
            poly,
            Stroke::new(if active { 1.8_f32 } else { 1.0_f32 }, c),
        ));
    }
    if active {
        if let Some(si) = hovered_seg {
            if let (Some(&pa), Some(&pb)) = (ctrl.get(si), ctrl.get(si + 1)) {
                let mut seg = vec![pa];
                append_curve_segment(&mut seg, pa, pb, env.curve_at(si));
                p.add(Shape::line(seg, Stroke::new(2.6_f32, pal.yellow)));
            }
        }
        if env.flags & EnvelopeFlag::Sustain as u8 != 0 {
            if let Some(&sp) = ctrl.get(env.sustain as usize) {
                let sx = snap_px(sp.x, ppp);
                p.vline(
                    sx,
                    rect.min.y + 1.0..=rect.max.y - 1.0,
                    Stroke::new(1.0_f32, mix(pal.yellow, pal.scope_bg, 0.35)),
                );
                p.text(
                    Pos2::new(sx + 2.0, rect.max.y - 18.0),
                    Align2::LEFT_CENTER,
                    "S",
                    font_mono(8.0),
                    pal.yellow,
                );
            }
        }
        if env.flags & EnvelopeFlag::Loop as u8 != 0 {
            if let Some(&lp0) = ctrl.get(env.loop_start as usize) {
                let lx = snap_px(lp0.x, ppp);
                p.vline(
                    lx,
                    rect.min.y + 1.0..=rect.max.y - 1.0,
                    Stroke::new(1.0_f32, mix(pal.lcyan, pal.scope_bg, 0.35)),
                );
                p.text(
                    Pos2::new(lx + 2.0, rect.min.y + 20.0),
                    Align2::LEFT_CENTER,
                    "L0",
                    font_mono(7.5),
                    pal.lcyan,
                );
            }
            if let Some(&lp1) = ctrl.get(env.loop_end as usize) {
                let lx = snap_px(lp1.x, ppp);
                p.vline(
                    lx,
                    rect.min.y + 1.0..=rect.max.y - 1.0,
                    Stroke::new(1.0_f32, mix(pal.lcyan, pal.scope_bg, 0.35)),
                );
                p.text(
                    Pos2::new(lx - 2.0, rect.min.y + 20.0),
                    Align2::RIGHT_CENTER,
                    "L1",
                    font_mono(7.5),
                    pal.lcyan,
                );
            }
        }
        for (i, &pt) in ctrl.iter().enumerate() {
            let is_sel = selected == Some(i);
            let is_hov = hovered == Some(i);
            let sz = if is_sel || is_hov { 8.0 } else { 6.0 };
            let r = Rect::from_center_size(pt, Vec2::splat(sz));
            p.rect_filled(r, 0.0, pal.scope_bg);
            p.rect_filled(
                r.shrink(1.0),
                0.0,
                if is_sel {
                    pal.yellow
                } else if is_hov {
                    pal.white
                } else {
                    c
                },
            );
            if is_sel || is_hov {
                p.rect_stroke(
                    r.expand(1.5),
                    0.0,
                    Stroke::new(1.0_f32, if is_sel { pal.yellow } else { pal.white }),
                    egui::StrokeKind::Inside,
                );
            }
        }
    }
}

/// Pro two-tone teal/cyan preview waveform matching `v1.1.3`'s visual richness.
#[allow(clippy::too_many_arguments)]
fn draw_pro_preview_waveform(
    p: &egui::Painter,
    rect: Rect,
    smp: &Sample,
    play_frame: f64,
    sel: Option<(usize, usize)>,
    pal: &Palette,
    theme: crate::ui::theme::Theme,
    ppp: f32,
) {
    let w = (rect.width() - 2.0).max(1.0);
    let h = (rect.height() - 2.0).max(1.0);
    let len = smp.frames();

    let bg = mapped(theme, 0x000810);
    let loop_bg = mapped(theme, 0x0A2038);
    let grid_v = mapped(theme, 0x0E1E32);
    let grid_mid = mapped(theme, 0x183654);
    let grid_q = mapped(theme, 0x0A182A);
    let body_teal = mapped(theme, 0x187E8E);
    let play_shadow = mapped(theme, 0x4A3D00);

    p.rect_filled(rect, 0.0, bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line),
        egui::StrokeKind::Inside,
    );

    // Loop region shading behind grid & waveform.
    if len > 0 && smp.has_valid_loop() {
        let x0 = rect.min.x + 1.0 + (smp.loop_start as f32 / len as f32).clamp(0.0, 1.0) * w;
        let x1 = rect.min.x + 1.0 + (smp.loop_end() as f32 / len as f32).clamp(0.0, 1.0) * w;
        let (a, b) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(a, rect.min.y + 1.0),
                Pos2::new(b.max(a + 1.0), rect.max.y - 1.0),
            ),
            0.0,
            loop_bg,
        );
    }

    // Selection region shading behind grid & waveform.
    let sel_edges = if len > 0 {
        sel.filter(|(a, b)| b > a && *b <= len).map(|(a, b)| {
            let sx0 = rect.min.x + 1.0 + (a as f32 / len as f32).clamp(0.0, 1.0) * w;
            let sx1 = rect.min.x + 1.0 + (b as f32 / len as f32).clamp(0.0, 1.0) * w;
            let (sa, sb) = if sx0 <= sx1 { (sx0, sx1) } else { (sx1, sx0) };
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(sa, rect.min.y + 1.0),
                    Pos2::new(sb.max(sa + 1.0), rect.max.y - 1.0),
                ),
                0.0,
                Color32::from_rgba_unmultiplied(pal.yellow.r(), pal.yellow.g(), pal.yellow.b(), 36),
            );
            (snap_px(sa, ppp), snap_px(sb, ppp))
        })
    } else {
        None
    };

    // Subtle 8×4 grid.
    for k in 1..8 {
        let gx = snap_px(rect.min.x + 1.0 + w * (k as f32 / 8.0), ppp);
        p.line_segment(
            [
                Pos2::new(gx, rect.min.y + 1.0),
                Pos2::new(gx, rect.max.y - 1.0),
            ],
            Stroke::new(1.0_f32, grid_v),
        );
    }
    let cy = snap_px(rect.center().y, ppp);
    p.line_segment(
        [
            Pos2::new(rect.min.x + 1.0, cy),
            Pos2::new(rect.max.x - 1.0, cy),
        ],
        Stroke::new(1.0_f32, grid_mid),
    );
    for fy in [0.25_f32, 0.75_f32] {
        let gy = snap_px(rect.min.y + 1.0 + h * fy, ppp);
        p.line_segment(
            [
                Pos2::new(rect.min.x + 1.0, gy),
                Pos2::new(rect.max.x - 1.0, gy),
            ],
            Stroke::new(1.0_f32, grid_q),
        );
    }

    // Two-tone min/max waveform.
    if len > 0 && !smp.data.is_empty() {
        let amp = (h * 0.5 - 3.0).max(1.0);
        let ch = smp.channels();
        let raw = smp.data.raw();
        let cols = w.floor().max(1.0) as usize;
        for px in 0..cols {
            let start = px * len / cols;
            let mut end = (px + 1) * len / cols;
            if end <= start {
                end = (start + 1).min(len);
            }
            if start >= len {
                break;
            }
            let mut mn = f32::INFINITY;
            let mut mx = f32::NEG_INFINITY;
            for i in start..end.min(len) {
                let v = if ch == 2 {
                    (raw[i * 2] + raw[i * 2 + 1]) * 0.5
                } else {
                    raw[i]
                };
                if v < mn {
                    mn = v;
                }
                if v > mx {
                    mx = v;
                }
            }
            if !mn.is_finite() {
                continue;
            }
            let x = snap_px(rect.min.x + 1.0 + px as f32, ppp);
            let y0 = cy - mx.clamp(-1.0, 1.0) * amp;
            let y1 = cy - mn.clamp(-1.0, 1.0) * amp;
            let (ya, yb) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
            if yb - ya >= 2.0 {
                p.line_segment(
                    [Pos2::new(x, ya + 1.0), Pos2::new(x, yb - 1.0)],
                    Stroke::new(1.0_f32, body_teal),
                );
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(x - 0.5, ya - 0.5), Vec2::new(1.0, 1.5)),
                    0.0,
                    pal.lcyan,
                );
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(x - 0.5, yb - 1.0), Vec2::new(1.0, 1.5)),
                    0.0,
                    pal.lcyan,
                );
            } else {
                p.line_segment(
                    [
                        Pos2::new(x, ya),
                        Pos2::new(x, (yb + 1.0).min(rect.max.y - 1.0)),
                    ],
                    Stroke::new(1.0_f32, pal.lcyan),
                );
            }
        }
    }

    // Yellow vertical edges for waveform selection.
    if let Some((sa, sb)) = sel_edges {
        p.line_segment(
            [
                Pos2::new(sa, rect.min.y + 1.0),
                Pos2::new(sa, rect.max.y - 1.0),
            ],
            Stroke::new(1.0_f32, pal.yellow),
        );
        p.line_segment(
            [
                Pos2::new(sb, rect.min.y + 1.0),
                Pos2::new(sb, rect.max.y - 1.0),
            ],
            Stroke::new(1.0_f32, pal.yellow),
        );
    }

    // Dashed loop boundary markers + caps.
    if len > 0 && smp.has_valid_loop() {
        let x0 = snap_px(
            rect.min.x + 1.0 + (smp.loop_start as f32 / len as f32).clamp(0.0, 1.0) * w,
            ppp,
        );
        let x1 = snap_px(
            rect.min.x + 1.0 + (smp.loop_end() as f32 / len as f32).clamp(0.0, 1.0) * w,
            ppp,
        );
        let mut yy = rect.min.y + 1.0;
        while yy < rect.max.y - 1.0 {
            let y_end = (yy + 3.0).min(rect.max.y - 1.0);
            p.line_segment(
                [Pos2::new(x0, yy), Pos2::new(x0, y_end)],
                Stroke::new(1.0_f32, pal.lblue),
            );
            p.line_segment(
                [Pos2::new(x1, yy), Pos2::new(x1, y_end)],
                Stroke::new(1.0_f32, pal.lblue),
            );
            yy += 6.0;
        }
        p.rect_filled(
            Rect::from_min_size(Pos2::new(x0 - 1.5, rect.min.y + 1.0), Vec2::splat(4.0)),
            0.0,
            pal.lblue,
        );
        p.rect_filled(
            Rect::from_min_size(Pos2::new(x1 - 2.5, rect.min.y + 1.0), Vec2::splat(4.0)),
            0.0,
            pal.lblue,
        );
    }

    // Playhead with dark shadow and bright white top cap.
    if len > 0 {
        let frac = (play_frame / len as f64).clamp(0.0, 0.999_999) as f32;
        let px = snap_px(rect.min.x + 1.0 + frac * (w - 1.0), ppp);
        p.line_segment(
            [
                Pos2::new(px + 1.0, rect.min.y + 1.0),
                Pos2::new(px + 1.0, rect.max.y - 1.0),
            ],
            Stroke::new(1.0_f32, play_shadow),
        );
        p.line_segment(
            [
                Pos2::new(px, rect.min.y + 1.0),
                Pos2::new(px, rect.max.y - 1.0),
            ],
            Stroke::new(1.5_f32, pal.yellow),
        );
        p.rect_filled(
            Rect::from_min_size(Pos2::new(px - 2.5, rect.min.y + 1.0), Vec2::new(5.0, 3.0)),
            0.0,
            pal.white,
        );
    }
}
