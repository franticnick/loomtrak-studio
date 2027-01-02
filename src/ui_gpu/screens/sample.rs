//! Native real-resolution Sample Editor screen (`SAMPLE`).

use std::sync::Arc;

use egui::{Align2, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::engine::Engine;
use crate::model::LoopType;
use crate::sample_edit::sample_native_rate;
use crate::ui::app::{Action, App, NumField, SampleTab, Screen};
use crate::ui::layout::SAMPLE_ZOOM_STEPS;

use crate::ui_gpu::theme::{font_mono, font_ui, font_ui_bold, mix, Palette};
use crate::ui_gpu::widgets::{bevel_button, draw_waveform_pcm, panel_frame, scroll_wheel_steps};

fn short_time(seconds: f32) -> String {
    if seconds < 10.0 {
        format!("{:.2}s", seconds.max(0.0))
    } else {
        format!("{:.1}s", seconds.max(0.0))
    }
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

pub(super) struct FieldEvent {
    pub(super) update: Option<(NumField, i32)>,
    pub(super) undo_commit: Option<(crate::model::Module, &'static str)>,
}

/// Reusable crisp numeric drag/edit box backed directly by `App::set_num_field`.
/// Tracks one undo snapshot per drag / text-edit session.
#[allow(clippy::too_many_arguments)]
pub(super) fn num_drag_field(
    ui: &mut Ui,
    app: &mut App,
    eng: &Engine,
    label: &str,
    field: NumField,
    range: std::ops::RangeInclusive<i32>,
    hint: &str,
    pal: &Palette,
    mono_fs: f32,
    sc: f32,
) -> FieldEvent {
    let cur = app.num_field_value(eng, field);
    let mut val = cur;
    let mut ev = FieldEvent {
        update: None,
        undo_commit: None,
    };
    let resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.label(
                egui::RichText::new(label)
                    .font(font_mono((mono_fs - 0.5).max(8.5)))
                    .color(pal.dgray),
            );
            let dv = configure_hex_drag(
                egui::DragValue::new(&mut val).range(range).speed(1.0),
                field,
            );
            ui.add_sized(Vec2::new(64.0 * sc, (19.0 * sc).clamp(16.0, 23.0)), dv)
        })
        .inner;
    if resp.hovered() || ui.rect_contains_pointer(resp.rect) {
        app.hover_hint = Some(hint.to_string());
    }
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
    ev
}

fn px_to_frame(px: f32, rect: Rect, view_start: usize, view_span: usize, len: usize) -> usize {
    if len == 0 || rect.width() <= 1.0 {
        return 0;
    }
    let frac = ((px - rect.min.x) / rect.width()).clamp(0.0, 1.0);
    (view_start + (frac * view_span as f32).round() as usize).min(len)
}

fn frame_to_px(frame: usize, rect: Rect, view_start: usize, view_span: usize) -> f32 {
    if view_span == 0 {
        return rect.min.x;
    }
    let frac = (frame.saturating_sub(view_start) as f32 / view_span as f32).clamp(0.0, 1.0);
    rect.min.x + frac * rect.width()
}

pub fn draw_sample_screen(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) -> bool {
    let mut dirty = false;
    let mut act: Option<Action> = None;
    let mut field_updates: Vec<(NumField, i32)> = Vec::new();
    let mut undo_commits: Vec<(crate::model::Module, &'static str)> = Vec::new();
    let mut set_loop: Option<(u32, u32, LoopType)> = None;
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
    let n_samples = ins.samples.len();
    let smp = ins.samples.get(app.selected_sample);
    let sample_len = smp.map(|s| s.frames()).unwrap_or(0);
    let native_rate = smp
        .map(|s| sample_native_rate(s.rel_note, s.finetune))
        .unwrap_or(8363.0)
        .max(1.0);

    let fs = (11.0 * sc).clamp(9.5, 13.5);
    let mono_fs = (11.0 * sc).clamp(9.5, 13.5);
    let bh = (20.0 * sc).clamp(17.0, 24.0).round();
    let header_h = (18.0 * sc).round();

    // ── Header bars ─────────────────────────────────────────────────────
    let top_h = (bh + 6.0) * 2.0 + 4.0;
    let top_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), top_h));
    ui.painter().rect_filled(top_rect, 0.0, pal.top_bar_bg);
    ui.painter().line_segment(
        [
            Pos2::new(top_rect.min.x, top_rect.max.y - 0.5),
            Pos2::new(top_rect.max.x, top_rect.max.y - 0.5),
        ],
        Stroke::new(1.0_f32, pal.panel_line),
    );

    let mut top_ui =
        ui.new_child(egui::UiBuilder::new().max_rect(top_rect.shrink2(Vec2::new(6.0, 3.0))));
    top_ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        // Row 1: screen title, instrument/layer readout, main actions
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                egui::RichText::new("SAMPLE EDITOR")
                    .font(font_ui_bold(fs + 0.5))
                    .color(pal.yellow),
            );
            ui.label(
                egui::RichText::new(format!(
                    "INS {:02X} L{}/{}",
                    ins_num,
                    if n_samples == 0 {
                        0
                    } else {
                        app.selected_sample + 1
                    },
                    n_samples
                ))
                .font(font_mono(mono_fs - 0.5))
                .color(pal.lblue),
            );
            ui.add_space(6.0);
            let back_r = bevel_button(
                ui,
                "BACK [F3]",
                pal,
                false,
                None,
                None,
                Vec2::new(0.0, bh),
                fs - 0.5,
            );
            set_hint_on_hover(&back_r, app, "Return to Instrument Editor (F3)");
            if back_r.clicked() {
                act = Some(Action::Tab(Screen::Instrument));
            }
            let previewing = eng
                .preview_sample_pos(ins_num, app.selected_sample)
                .is_some();
            let play_r = bevel_button(
                ui,
                if previewing {
                    "PAUSE [Space]"
                } else {
                    "PLAY [Space]"
                },
                pal,
                previewing,
                Some(if previewing { pal.yellow } else { pal.white }),
                None,
                Vec2::new(0.0, bh),
                fs - 0.5,
            );
            set_hint_on_hover(&play_r, app, "Play or pause sample preview (Space)");
            if play_r.clicked() {
                act = Some(Action::ToggleSamplePreview);
            }
            let rec_r = bevel_button(
                ui,
                "Record",
                pal,
                false,
                Some(pal.lred),
                None,
                Vec2::new(0.0, bh),
                fs - 0.5,
            );
            hint_on_hover(&rec_r, app, &Action::OpenAudioRecord);
            if rec_r.clicked() {
                act = Some(Action::OpenAudioRecord);
            }
            let ren_r = bevel_button(
                ui,
                "Render",
                pal,
                false,
                Some(pal.lcyan),
                None,
                Vec2::new(0.0, bh),
                fs - 0.5,
            );
            hint_on_hover(&ren_r, app, &Action::OpenSampleRender);
            if ren_r.clicked() {
                act = Some(Action::OpenSampleRender);
            }
            let sk_r = bevel_button(
                ui,
                "Starter Kit",
                pal,
                false,
                None,
                None,
                Vec2::new(0.0, bh),
                fs - 0.5,
            );
            set_hint_on_hover(&sk_r, app, "Add a built-in Starter Kit sound layer");
            if sk_r.clicked() {
                act = Some(Action::OpenStarterLayerPicker);
            }
        });
        // Row 2: sample identity, import/new/delete, metadata
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let raw_name = smp
                .map(|s| s.name.as_str())
                .filter(|n| !n.is_empty())
                .unwrap_or("(no sample)");
            let short_name: String = raw_name.chars().take(16).collect();
            let name_r = bevel_button(
                ui,
                &format!("Name: {short_name}"),
                pal,
                false,
                Some(pal.white),
                None,
                Vec2::new(140.0 * sc, bh),
                fs - 0.5,
            );
            set_hint_on_hover(&name_r, app, "Click to rename the selected sample");
            if name_r.clicked() {
                act = Some(Action::RenameSample);
            }
            let prev_r = bevel_button(
                ui,
                "<",
                pal,
                false,
                None,
                None,
                Vec2::new(22.0 * sc, bh),
                fs - 0.5,
            );
            set_hint_on_hover(&prev_r, app, "Previous sample layer");
            if prev_r.clicked() {
                act = Some(Action::SamplePrev);
            }
            let next_r = bevel_button(
                ui,
                ">",
                pal,
                false,
                None,
                None,
                Vec2::new(22.0 * sc, bh),
                fs - 0.5,
            );
            set_hint_on_hover(&next_r, app, "Next sample layer");
            if next_r.clicked() {
                act = Some(Action::SampleNext);
            }
            let imp_r = bevel_button(
                ui,
                "Import...",
                pal,
                false,
                Some(pal.lcyan),
                None,
                Vec2::new(0.0, bh),
                fs - 0.5,
            );
            set_hint_on_hover(&imp_r, app, "Import an audio file as a sample");
            if imp_r.clicked() {
                act = Some(Action::SampleImport);
            }
            let new_r = bevel_button(
                ui,
                "New",
                pal,
                false,
                Some(pal.lgreen),
                None,
                Vec2::new(0.0, bh),
                fs - 0.5,
            );
            set_hint_on_hover(&new_r, app, "Create a new blank or generator sample");
            if new_r.clicked() {
                act = Some(Action::SampleNew);
            }
            let del_r = bevel_button(
                ui,
                "Delete",
                pal,
                false,
                Some(pal.lred),
                None,
                Vec2::new(0.0, bh),
                fs - 0.5,
            );
            set_hint_on_hover(&del_r, app, "Delete the selected sample");
            if del_r.clicked() {
                act = Some(Action::SampleDelete);
            }
            ui.add_space(6.0);
            if let Some(s) = smp {
                let fmt_tag = if s.is_stereo() { "STEREO" } else { "MONO" };
                let info = if s.loop_type == LoopType::None {
                    format!("LEN {} {} {}b LOOP OFF", s.frames(), fmt_tag, s.bits)
                } else {
                    format!(
                        "LEN {} {} {}b {} {}+{}",
                        s.frames(),
                        fmt_tag,
                        s.bits,
                        s.loop_type.label(),
                        s.loop_start,
                        s.loop_length
                    )
                };
                ui.label(
                    egui::RichText::new(info)
                        .font(font_mono(mono_fs - 1.0))
                        .color(pal.lgray),
                );
            } else {
                ui.label(
                    egui::RichText::new("No sample selected")
                        .font(font_ui(fs - 0.5))
                        .color(pal.dgray),
                );
            }
        });
    });

    // ── Waveform workspace & bottom inspector split ─────────────────────
    let inspector_h = (138.0 * sc).clamp(124.0, 168.0).round();
    let wave_rect = Rect::from_min_max(
        Pos2::new(rect.min.x + 4.0, top_rect.max.y + 4.0),
        Pos2::new(rect.max.x - 4.0, rect.max.y - inspector_h - 6.0),
    );
    let insp_rect = Rect::from_min_max(
        Pos2::new(rect.min.x + 4.0, wave_rect.max.y + 4.0),
        Pos2::new(rect.max.x - 4.0, rect.max.y - 2.0),
    );

    let zoom = app.sample.zoom.max(1);
    let (view_start, view_end) = app.sample_view_range(sample_len);
    let view_span = view_end.saturating_sub(view_start).max(1);
    let zoom_idx = SAMPLE_ZOOM_STEPS
        .iter()
        .position(|&z| z == zoom)
        .unwrap_or(0);

    // Waveform outer frame
    let p = ui.painter();
    p.rect_filled(wave_rect, 0.0, pal.scope_bg);
    p.rect_stroke(wave_rect, 0.0, Stroke::new(1.0_f32, pal.panel_line));

    let wt_h = (22.0 * sc).clamp(19.0, 26.0).round();
    let ruler_h = (16.0 * sc).round();
    let lane_h = (16.0 * sc).round();

    let wt_rect = Rect::from_min_size(
        wave_rect.min + Vec2::splat(1.0),
        Vec2::new(wave_rect.width() - 2.0, wt_h),
    );
    p.rect_filled(wt_rect, 0.0, pal.panel_head);
    p.line_segment(
        [
            Pos2::new(wt_rect.min.x, wt_rect.max.y - 0.5),
            Pos2::new(wt_rect.max.x, wt_rect.max.y - 0.5),
        ],
        Stroke::new(1.0_f32, pal.panel_line_dim),
    );

    let mut wt_ui =
        ui.new_child(egui::UiBuilder::new().max_rect(wt_rect.shrink2(Vec2::new(6.0, 2.0))));
    wt_ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.label(
            egui::RichText::new("WAVEFORM")
                .font(font_ui_bold(fs - 0.5))
                .color(pal.lblue),
        );
        let zoom_on = sample_len > 0;
        let scroll_on = zoom_on && (view_start > 0 || view_end < sample_len);
        let zbh = (wt_h - 4.0).max(14.0);
        let zm_r = bevel_button(
            ui,
            "-",
            pal,
            false,
            Some(if zoom_on && zoom_idx > 0 {
                pal.white
            } else {
                pal.dgray
            }),
            None,
            Vec2::new(20.0 * sc, zbh),
            fs - 1.0,
        );
        hint_on_hover(&zm_r, app, &Action::SampleZoom(-1));
        if zm_r.clicked() && zoom_on {
            act = Some(Action::SampleZoom(-1));
        }
        ui.label(
            egui::RichText::new(format!("{zoom}x"))
                .font(font_mono(mono_fs - 0.5))
                .color(if zoom_on { pal.yellow } else { pal.dgray }),
        );
        let zp_r = bevel_button(
            ui,
            "+",
            pal,
            false,
            Some(if zoom_on && zoom_idx + 1 < SAMPLE_ZOOM_STEPS.len() {
                pal.white
            } else {
                pal.dgray
            }),
            None,
            Vec2::new(20.0 * sc, zbh),
            fs - 1.0,
        );
        hint_on_hover(&zp_r, app, &Action::SampleZoom(1));
        if zp_r.clicked() && zoom_on {
            act = Some(Action::SampleZoom(1));
        }
        let fit_r = bevel_button(
            ui,
            "FIT",
            pal,
            false,
            Some(if zoom_on && zoom_idx > 0 {
                pal.white
            } else {
                pal.dgray
            }),
            None,
            Vec2::new(34.0 * sc, zbh),
            fs - 1.0,
        );
        hint_on_hover(&fit_r, app, &Action::SampleZoomFit);
        if fit_r.clicked() && zoom_on {
            act = Some(Action::SampleZoomFit);
        }
        let sl_r = bevel_button(
            ui,
            "<",
            pal,
            false,
            Some(if scroll_on { pal.white } else { pal.dgray }),
            None,
            Vec2::new(20.0 * sc, zbh),
            fs - 1.0,
        );
        hint_on_hover(&sl_r, app, &Action::SampleScroll(-1));
        if sl_r.clicked() && scroll_on {
            act = Some(Action::SampleScroll(-1));
        }
        let sr_r = bevel_button(
            ui,
            ">",
            pal,
            false,
            Some(if scroll_on { pal.white } else { pal.dgray }),
            None,
            Vec2::new(20.0 * sc, zbh),
            fs - 1.0,
        );
        hint_on_hover(&sr_r, app, &Action::SampleScroll(1));
        if sr_r.clicked() && scroll_on {
            act = Some(Action::SampleScroll(1));
        }
        ui.add_space(6.0);
        let vinfo = if sample_len > 0 {
            format!(
                "VIEW {view_start}..{view_end}  {}  ZOOM {zoom}x",
                short_time(view_span as f32 / native_rate)
            )
        } else {
            "NO SAMPLE".to_string()
        };
        ui.label(
            egui::RichText::new(vinfo)
                .font(font_mono((mono_fs - 1.5).max(8.5)))
                .color(if sample_len > 0 { pal.lcyan } else { pal.dgray }),
        );
    });

    // Ruler, loop lane, selection lane, waveform body
    let ruler_rect = Rect::from_min_size(
        Pos2::new(wt_rect.min.x, wt_rect.max.y),
        Vec2::new(wt_rect.width(), ruler_h),
    );
    let loop_rect = Rect::from_min_size(
        Pos2::new(wt_rect.min.x, ruler_rect.max.y),
        Vec2::new(wt_rect.width(), lane_h),
    );
    let sel_rect = Rect::from_min_size(
        Pos2::new(wt_rect.min.x, loop_rect.max.y),
        Vec2::new(wt_rect.width(), lane_h),
    );
    let body_rect = Rect::from_min_max(
        Pos2::new(wt_rect.min.x, sel_rect.max.y),
        Pos2::new(wt_rect.max.x, wave_rect.max.y - 1.0),
    );

    let p = ui.painter();
    p.rect_filled(ruler_rect, 0.0, mix(pal.panel_bg, pal.black, 0.4));
    p.line_segment(
        [
            Pos2::new(ruler_rect.min.x, ruler_rect.max.y),
            Pos2::new(ruler_rect.max.x, ruler_rect.max.y),
        ],
        Stroke::new(1.0_f32, pal.panel_line_dim),
    );
    p.rect_filled(loop_rect, 0.0, mix(pal.scope_bg, pal.blue, 0.14));
    p.line_segment(
        [
            Pos2::new(loop_rect.min.x, loop_rect.max.y),
            Pos2::new(loop_rect.max.x, loop_rect.max.y),
        ],
        Stroke::new(1.0_f32, pal.panel_line_dim),
    );
    p.rect_filled(sel_rect, 0.0, mix(pal.scope_bg, pal.green, 0.08));
    p.line_segment(
        [
            Pos2::new(sel_rect.min.x, sel_rect.max.y),
            Pos2::new(sel_rect.max.x, sel_rect.max.y),
        ],
        Stroke::new(1.0_f32, pal.panel_line_dim),
    );
    p.rect_filled(body_rect, 0.0, pal.scope_bg);

    if let Some(s) = smp {
        if sample_len > 0 {
            // Time ruler ticks & vertical gridlines
            for i in 0..=4 {
                let frame = view_start + (view_span * i) / 4;
                let px = frame_to_px(frame, body_rect, view_start, view_span);
                if i > 0 && i < 4 {
                    p.line_segment(
                        [
                            Pos2::new(px, body_rect.min.y),
                            Pos2::new(px, body_rect.max.y),
                        ],
                        Stroke::new(1.0_f32, mix(pal.scope_bg, pal.panel_line, 0.25)),
                    );
                }
                p.line_segment(
                    [
                        Pos2::new(px, ruler_rect.max.y - 5.0),
                        Pos2::new(px, ruler_rect.max.y),
                    ],
                    Stroke::new(1.0_f32, pal.lcyan),
                );
                let align = if i == 4 {
                    Align2::RIGHT_CENTER
                } else {
                    Align2::LEFT_CENTER
                };
                p.text(
                    Pos2::new(
                        if i == 4 { px - 3.0 } else { px + 3.0 },
                        ruler_rect.center().y,
                    ),
                    align,
                    short_time(frame as f32 / native_rate),
                    font_mono(9.0),
                    pal.lcyan,
                );
            }

            // Loop lane visualization
            if s.has_valid_loop() {
                let x0 = frame_to_px(s.loop_start as usize, loop_rect, view_start, view_span);
                let x1 = frame_to_px(s.loop_end(), loop_rect, view_start, view_span);
                let lr = Rect::from_min_max(
                    Pos2::new(x0, loop_rect.min.y + 1.0),
                    Pos2::new(x1.max(x0 + 2.0), loop_rect.max.y - 1.0),
                );
                p.rect_filled(lr, 0.0, mix(pal.scope_bg, pal.lcyan, 0.28));
                p.vline(
                    x0,
                    loop_rect.min.y..=loop_rect.max.y,
                    Stroke::new(1.5_f32, pal.lcyan),
                );
                p.vline(
                    x1,
                    loop_rect.min.y..=loop_rect.max.y,
                    Stroke::new(1.5_f32, pal.lcyan),
                );
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(x0, loop_rect.min.y + 2.0), Vec2::splat(4.0)),
                    0.0,
                    pal.lcyan,
                );
                p.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(x1 - 3.0, loop_rect.min.y + 2.0),
                        Vec2::splat(4.0),
                    ),
                    0.0,
                    pal.lcyan,
                );
                if x1 - x0 > 72.0 {
                    p.text(
                        Pos2::new(x0 + 6.0, loop_rect.center().y),
                        Align2::LEFT_CENTER,
                        format!(
                            "LOOP {} {}+{}",
                            s.loop_type.label(),
                            s.loop_start,
                            s.loop_length
                        ),
                        font_mono(9.5),
                        pal.white,
                    );
                }
            } else {
                p.text(
                    Pos2::new(loop_rect.min.x + 6.0, loop_rect.center().y),
                    Align2::LEFT_CENTER,
                    "LOOP LANE  (drag to set loop)",
                    font_mono(9.5),
                    pal.dgray,
                );
            }

            // Selection lane visualization
            let sel = app
                .sample
                .wave_sel
                .filter(|(a, b)| *b <= sample_len && b > a);
            if let Some((a, b)) = sel {
                let x0 = frame_to_px(a, sel_rect, view_start, view_span);
                let x1 = frame_to_px(b, sel_rect, view_start, view_span);
                let sr = Rect::from_min_max(
                    Pos2::new(x0, sel_rect.min.y + 1.0),
                    Pos2::new(x1.max(x0 + 2.0), sel_rect.max.y - 1.0),
                );
                p.rect_filled(sr, 0.0, mix(pal.scope_bg, pal.lgreen, 0.28));
                p.vline(
                    x0,
                    sel_rect.min.y..=sel_rect.max.y,
                    Stroke::new(1.5_f32, pal.lgreen),
                );
                p.vline(
                    x1,
                    sel_rect.min.y..=sel_rect.max.y,
                    Stroke::new(1.5_f32, pal.lgreen),
                );
                let label = format!("SEL {a}..{b} ({} fr)", b - a);
                let lw = p
                    .layout_no_wrap(label.clone(), font_mono(9.5), pal.lgreen)
                    .size()
                    .x;
                let tx = if x1 - x0 > lw + 8.0 {
                    x0 + 4.0
                } else {
                    sel_rect.min.x + 5.0
                };
                p.text(
                    Pos2::new(tx, sel_rect.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    font_mono(9.5),
                    pal.lgreen,
                );
            } else {
                p.text(
                    Pos2::new(sel_rect.min.x + 6.0, sel_rect.center().y),
                    Align2::LEFT_CENTER,
                    "SELECTION  (drag in waveform)",
                    font_mono(9.5),
                    pal.dgray,
                );
            }

            // Real-resolution PCM waveform (stacked L/R for stereo, yellow peaks inside selection)
            draw_waveform_pcm(
                p, body_rect, &s.data, view_start, view_end, pal.lcyan, pal.yellow, sel, None, pal,
            );
            if s.is_stereo() {
                let mid_y = body_rect.center().y;
                p.text(
                    Pos2::new(body_rect.max.x - 10.0, body_rect.min.y + 10.0),
                    Align2::CENTER_CENTER,
                    "L",
                    font_mono(9.5),
                    pal.lcyan,
                );
                p.text(
                    Pos2::new(body_rect.max.x - 10.0, mid_y + 10.0),
                    Align2::CENTER_CENTER,
                    "R",
                    font_mono(9.5),
                    pal.lgreen,
                );
            }

            // Selection & loop vertical guides over waveform body
            if let Some((a, b)) = sel {
                let x0 = frame_to_px(a, body_rect, view_start, view_span);
                let x1 = frame_to_px(b, body_rect, view_start, view_span);
                p.vline(
                    x0,
                    body_rect.min.y..=body_rect.max.y,
                    Stroke::new(1.25_f32, pal.lgreen),
                );
                p.vline(
                    x1,
                    body_rect.min.y..=body_rect.max.y,
                    Stroke::new(1.25_f32, pal.lgreen),
                );
            }
            if s.has_valid_loop() {
                let x0 = frame_to_px(s.loop_start as usize, body_rect, view_start, view_span);
                let x1 = frame_to_px(s.loop_end(), body_rect, view_start, view_span);
                let mut yy = body_rect.min.y;
                while yy < body_rect.max.y {
                    let y_end = (yy + 2.0).min(body_rect.max.y);
                    p.line_segment(
                        [Pos2::new(x0, yy), Pos2::new(x0, y_end)],
                        Stroke::new(1.0_f32, mix(pal.lcyan, pal.scope_bg, 0.35)),
                    );
                    p.line_segment(
                        [Pos2::new(x1, yy), Pos2::new(x1, y_end)],
                        Stroke::new(1.0_f32, mix(pal.lcyan, pal.scope_bg, 0.35)),
                    );
                    yy += 4.0;
                }
            }

            // Live playhead / paused cursor (with off-screen edge arrows)
            let play_pos = eng
                .preview_sample_pos(ins_num, app.selected_sample)
                .or_else(|| {
                    app.preview_cursor_frame(ins_num, app.selected_sample, sample_len)
                        .map(|f| f as f64)
                });
            if let Some(pos) = play_pos {
                let frame = pos.round() as usize;
                if frame >= view_start && frame <= view_end {
                    let px = frame_to_px(frame, body_rect, view_start, view_span);
                    p.vline(
                        px,
                        body_rect.min.y..=body_rect.max.y,
                        Stroke::new(1.5_f32, pal.yellow),
                    );
                    p.rect_filled(
                        Rect::from_center_size(
                            Pos2::new(px, body_rect.min.y + 3.0),
                            Vec2::new(6.0, 5.0),
                        ),
                        0.0,
                        pal.white,
                    );
                } else if frame < view_start {
                    p.text(
                        Pos2::new(body_rect.min.x + 4.0, body_rect.min.y + 8.0),
                        Align2::LEFT_CENTER,
                        "<",
                        font_ui_bold(fs),
                        pal.yellow,
                    );
                } else {
                    p.text(
                        Pos2::new(body_rect.max.x - 4.0, body_rect.min.y + 8.0),
                        Align2::RIGHT_CENTER,
                        ">",
                        font_ui_bold(fs),
                        pal.yellow,
                    );
                }
            }

            // Interactive loop-lane dragging
            let loop_resp = ui.interact(
                loop_rect,
                ui.id().with("lt_smp_loop_lane"),
                Sense::click_and_drag(),
            );
            set_hint_on_hover(
                &loop_resp,
                app,
                "Loop lane: drag to set loop start and length",
            );
            let anchor_id = ui.id().with("lt_smp_loop_anchor");
            let loop_undo_id = ui.id().with("lt_smp_loop_before");
            if loop_resp.drag_started() {
                if let Some(pos) = loop_resp.interact_pointer_pos() {
                    let f = px_to_frame(pos.x, loop_rect, view_start, view_span, sample_len);
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(anchor_id, f);
                        d.insert_temp(
                            loop_undo_id,
                            (
                                std::sync::Arc::new(eng.module.clone()),
                                s.loop_start,
                                s.loop_length,
                                s.loop_type,
                            ),
                        );
                    });
                }
            }
            if loop_resp.dragged() {
                if let (Some(anchor), Some(pos)) = (
                    ui.ctx().data(|d| d.get_temp::<usize>(anchor_id)),
                    loop_resp.interact_pointer_pos(),
                ) {
                    let cur = px_to_frame(pos.x, loop_rect, view_start, view_span, sample_len);
                    let (a, b) = if anchor <= cur {
                        (anchor, cur)
                    } else {
                        (cur, anchor)
                    };
                    if b >= a + 2 {
                        let lt = if s.loop_type == LoopType::None {
                            LoopType::Forward
                        } else {
                            s.loop_type
                        };
                        set_loop = Some((a as u32, (b - a) as u32, lt));
                    }
                }
            }
            if loop_resp.drag_stopped() {
                if let Some((before, orig_start, orig_len, orig_type)) = ui.ctx().data_mut(|d| {
                    d.remove_temp::<(std::sync::Arc<crate::model::Module>, u32, u32, LoopType)>(
                        loop_undo_id,
                    )
                }) {
                    let (cur_start, cur_len, cur_type) =
                        set_loop.unwrap_or((s.loop_start, s.loop_length, s.loop_type));
                    if (cur_start, cur_len, cur_type) != (orig_start, orig_len, orig_type) {
                        undo_commits.push(((*before).clone(), "drag sample loop"));
                    }
                }
                ui.ctx().data_mut(|d| d.remove_temp::<usize>(anchor_id));
            }

            // Interactive waveform body selection dragging & click-to-clear
            let wave_resp = ui.interact(
                body_rect,
                ui.id().with("lt_smp_wave_body"),
                Sense::click_and_drag(),
            );
            set_hint_on_hover(
                &wave_resp,
                app,
                "Drag to select; click clears selection; Wheel scrolls; Shift+Wheel zooms",
            );
            let sel_anchor_id = ui.id().with("lt_smp_sel_anchor");
            if wave_resp.clicked() {
                app.sample.wave_sel = None;
                dirty = true;
            }
            if wave_resp.drag_started() {
                if let Some(pos) = wave_resp.interact_pointer_pos() {
                    let f = px_to_frame(pos.x, body_rect, view_start, view_span, sample_len);
                    ui.ctx().data_mut(|d| d.insert_temp(sel_anchor_id, f));
                    app.sample.wave_sel = None;
                    dirty = true;
                }
            }
            if wave_resp.dragged() {
                if let (Some(anchor), Some(pos)) = (
                    ui.ctx().data(|d| d.get_temp::<usize>(sel_anchor_id)),
                    wave_resp.interact_pointer_pos(),
                ) {
                    let cur = px_to_frame(pos.x, body_rect, view_start, view_span, sample_len);
                    let (a, b) = if anchor <= cur {
                        (anchor, cur)
                    } else {
                        (cur, anchor)
                    };
                    if b > a {
                        app.sample.wave_sel = Some((a, b));
                        dirty = true;
                    }
                }
            }
            if wave_resp.drag_stopped() {
                if let Some((a, b)) = app.sample.wave_sel {
                    if b <= a + 1 {
                        app.sample.wave_sel = None;
                        dirty = true;
                    }
                }
                ui.ctx().data_mut(|d| d.remove_temp::<usize>(sel_anchor_id));
            }
            // Mouse-wheel zoom/scroll across the entire waveform workspace (toolbar, ruler, lanes, body).
            if ui.rect_contains_pointer(wave_rect) && !modal_or_popup {
                let (smooth_y, raw_y, shift) = ui.input(|i| {
                    (
                        i.smooth_scroll_delta.y,
                        i.raw_scroll_delta.y,
                        i.modifiers.shift,
                    )
                });
                let scroll_y = if smooth_y.abs() > 0.1 {
                    smooth_y
                } else {
                    raw_y
                };
                let steps = scroll_wheel_steps(ui, "lt_smp_wave_wheel", scroll_y);
                if steps != 0 {
                    let dir = steps.signum();
                    if shift {
                        act = Some(Action::SampleZoom(dir));
                    } else {
                        act = Some(Action::SampleScroll(-dir));
                    }
                }
            }
        } else {
            p.text(
                body_rect.center(),
                Align2::CENTER_CENTER,
                "SAMPLE IS EMPTY",
                font_ui_bold(fs + 1.0),
                pal.dgray,
            );
        }
    } else {
        p.text(
            body_rect.center() - Vec2::new(0.0, 10.0),
            Align2::CENTER_CENTER,
            "NO SAMPLE SELECTED",
            font_ui_bold(fs + 1.0),
            pal.dgray,
        );
        p.text(
            body_rect.center() + Vec2::new(0.0, 10.0),
            Align2::CENTER_CENTER,
            "Import audio or add a blank sample",
            font_ui(fs),
            pal.lcyan,
        );
    }

    // ── Bottom Sample Inspector (Edit / LoopFx / Params / Info) ─────────
    let insp_inner = panel_frame(ui, insp_rect, "SAMPLE INSPECTOR", pal.yellow, pal, header_h);
    let mut i_ui = ui.new_child(egui::UiBuilder::new().max_rect(insp_inner.shrink(6.0)));
    i_ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 5.0;
        // Tab bar
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (i, tab) in SampleTab::ALL.iter().enumerate() {
                let active = app.sample.tab == *tab;
                let tr = bevel_button(
                    ui,
                    tab.label(),
                    pal,
                    active,
                    Some(if active { pal.yellow } else { pal.lgray }),
                    None,
                    Vec2::new(92.0 * sc, bh),
                    fs - 0.5,
                );
                hint_on_hover(&tr, app, &Action::SampleTab(i));
                if tr.clicked() {
                    act = Some(Action::SampleTab(i));
                }
            }
        });

        match app.sample.tab {
            SampleTab::Edit => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    let row1: [(&str, Action, bool, &str); 9] = [
                        ("SLICE...", Action::OpenSampleSlice, true, "Open Slice: transient, beat-grid, equal or manual slices"),
                        ("Trim", Action::SampleTrim, false, "Auto-trim leading and trailing silence"),
                        ("Normalize", Action::SampleNormalize, false, "Normalize selection or sample to full peak"),
                        ("Reverse", Action::SampleReverse, false, "Reverse selection or sample"),
                        ("Crop", Action::SampleCrop, false, "Keep only the selected region"),
                        ("Silence", Action::SampleSilence, false, "Silence selection or sample"),
                        ("Fade In", Action::SampleFadeIn, false, "Apply linear fade-in"),
                        ("Fade Out", Action::SampleFadeOut, false, "Apply linear fade-out"),
                        ("ClrSel", Action::SampleClearSel, false, "Clear waveform selection"),
                    ];
                    for (lbl, a, primary, hint) in row1 {
                        let br = bevel_button(ui, lbl, pal, primary, if primary { Some(pal.yellow) } else { None }, None, Vec2::new(0.0, bh + 2.0), fs - 0.5);
                        set_hint_on_hover(&br, app, hint);
                        if br.clicked() {
                            act = Some(a);
                        }
                    }
                    let up_r = bevel_button(ui, "Amp+", pal, false, None, None, Vec2::new(0.0, bh + 2.0), fs - 0.5);
                    set_hint_on_hover(&up_r, app, "Boost amplitude");
                    if up_r.clicked() {
                        act = Some(Action::SampleAmpUp);
                    }
                    let dn_r = bevel_button(ui, "Amp-", pal, false, None, None, Vec2::new(0.0, bh + 2.0), fs - 0.5);
                    set_hint_on_hover(&dn_r, app, "Reduce amplitude");
                    if dn_r.clicked() {
                        act = Some(Action::SampleAmpDown);
                    }
                });
                ui.label(
                    egui::RichText::new("Selection-aware edits; SLICE opens the planner dialog.")
                        .font(font_ui((fs - 1.5).max(8.5)))
                        .color(pal.lgray),
                );
                ui.label(
                    egui::RichText::new("Drag waveform to select; loop lane sets loop; Ctrl+Z undoes.  Wheel scroll / Shift+Wheel zoom / PgUp+Down tabs.")
                        .font(font_ui((fs - 1.5).max(8.5)))
                        .color(pal.dgray),
                );
            }
            SampleTab::LoopFx => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    let loop_txt = smp.map(|s| s.loop_type.label()).unwrap_or("OFF");
                    let loop_on = smp.map(|s| s.loop_type != LoopType::None).unwrap_or(false);
                    let lp_r = bevel_button(ui, &format!("Loop: {loop_txt}"), pal, loop_on, None, None, Vec2::new(112.0 * sc, bh + 2.0), fs - 0.5);
                    set_hint_on_hover(&lp_r, app, "Cycle sample loop mode (Off / Forward / Ping-Pong)");
                    if lp_r.clicked() {
                        act = Some(Action::SampleLoopCycle);
                    }
                    let ls_r = bevel_button(ui, "LoopSel", pal, false, None, None, Vec2::new(0.0, bh + 2.0), fs - 0.5);
                    set_hint_on_hover(&ls_r, app, "Set sample loop to the current waveform selection");
                    if ls_r.clicked() {
                        act = Some(Action::SampleLoopSel);
                    }
                    let lo_r = bevel_button(ui, "LoopOff", pal, false, None, None, Vec2::new(0.0, bh + 2.0), fs - 0.5);
                    set_hint_on_hover(&lo_r, app, "Disable sample loop");
                    if lo_r.clicked() {
                        act = Some(Action::SampleLoopOff);
                    }
                    let bits = smp.map(|s| s.bits).unwrap_or(16);
                    let bt_r = bevel_button(ui, &format!("Bits: {bits}"), pal, false, None, None, Vec2::new(0.0, bh + 2.0), fs - 0.5);
                    set_hint_on_hover(&bt_r, app, "Toggle 8/16-bit sample storage");
                    if bt_r.clicked() {
                        act = Some(Action::SampleBitsCycle);
                    }
                    ui.label(
                        egui::RichText::new("8/16-bit storage")
                            .font(font_ui((fs - 1.5).max(8.5)))
                            .color(pal.dgray),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    for (lbl, a, hint) in [
                        ("Mono", Action::SampleStereoMono, "Fold stereo sample to mono"),
                        ("Swap", Action::SampleSwapChannels, "Swap left and right channels"),
                        ("To M/S", Action::SampleMsEncode, "Encode L/R into L=Mid / R=Side"),
                        ("To L/R", Action::SampleMsDecode, "Decode L=Mid / R=Side back to L/R"),
                        ("Narrow", Action::SampleNarrow, "Narrow stereo width"),
                        ("Widen", Action::SampleWiden, "Widen stereo width"),
                    ] {
                        let br = bevel_button(ui, lbl, pal, false, None, None, Vec2::new(0.0, bh + 2.0), fs - 0.5);
                        set_hint_on_hover(&br, app, hint);
                        if br.clicked() {
                            act = Some(a);
                        }
                    }
                    ui.label(
                        egui::RichText::new("M/S: L=Mid R=Side")
                            .font(font_ui((fs - 1.5).max(8.5)))
                            .color(pal.lgray),
                    );
                });
                ui.label(
                    egui::RichText::new("Loop lane: drag to set start/end. Stereo tools act on the whole sample. To M/S encodes L=Mid / R=Side; To L/R decodes it back.")
                        .font(font_ui((fs - 1.5).max(8.5)))
                        .color(pal.dgray),
                );
            }
            SampleTab::Params => {
                let max_len = sample_len as i32;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 6.0);
                    for (lbl, f, rng, hint) in [
                        ("VOL", NumField::SmpVolume, 0..=64, "Sample volume (0-64)"),
                        ("FIN", NumField::SmpFinetune, -128..=127, "Sample finetune (hex 00-FF, signed)"),
                        ("PAN", NumField::SmpPanning, 0..=255, "Sample panning (0-255, 128=center)"),
                        ("REL", NumField::SmpRelNote, -128..=127, "Sample relative note (-128..127)"),
                        ("LOOP START", NumField::SmpLoopStart, 0..=max_len, "Sample loop start frame"),
                        ("LOOP LENGTH", NumField::SmpLoopLength, 0..=max_len, "Sample loop length in frames"),
                    ] {
                        let fe = num_drag_field(ui, app, eng, lbl, f, rng, hint, pal, mono_fs, sc);
                        if let Some(u) = fe.update {
                            field_updates.push(u);
                        }
                        if let Some(c) = fe.undo_commit {
                            undo_commits.push(c);
                        }
                    }
                });
                if let Some(s) = smp {
                    let end = s.loop_start.saturating_add(s.loop_length);
                    ui.label(
                        egui::RichText::new(format!("LOOP END {end}  |  Drag numbers or click to type."))
                            .font(font_mono((mono_fs - 1.0).max(8.5)))
                            .color(pal.lcyan),
                    );
                }
                ui.label(
                    egui::RichText::new("Volume/finetune/panning/relative note and loop bounds; values clamp to tracker ranges.")
                        .font(font_ui((fs - 1.5).max(8.5)))
                        .color(pal.dgray),
                );
            }
            SampleTab::Info => {
                match smp {
                    Some(s) if !s.data.is_empty() => {
                        let len = s.frames();
                        let ch = s.channels();
                        let mut sum = [0.0f64; 2];
                        let mut sumsq = [0.0f64; 2];
                        let mut peak = 0.0f32;
                        let mut zc = [0usize; 2];
                        let mut prev_pos = [None::<bool>; 2];
                        let mut cross = 0.0f64;
                        for frame in s.data.raw().chunks_exact(ch) {
                            for (c, &v) in frame.iter().enumerate() {
                                let vf = v as f64;
                                sum[c] += vf;
                                sumsq[c] += vf * vf;
                                peak = peak.max(v.abs());
                                let pos = v >= 0.0;
                                if let Some(prev) = prev_pos[c] {
                                    if prev != pos {
                                        zc[c] += 1;
                                    }
                                }
                                prev_pos[c] = Some(pos);
                            }
                            if ch == 2 {
                                cross += frame[0] as f64 * frame[1] as f64;
                            }
                        }
                        let mean = [sum[0] / len as f64, sum[1] / len as f64];
                        let rms = [
                            (sumsq[0] / len as f64).sqrt(),
                            (sumsq[1] / len as f64).sqrt(),
                        ];
                        let secs = len as f32 / native_rate;
                        let sname: String = s.name.chars().take(15).collect();
                        ui.columns(2, |cols| {
                            cols[0].label(egui::RichText::new(format!("SMP {:02X}  '{sname}'  INS {:02X}", app.selected_sample, ins_num)).font(font_mono(mono_fs - 0.5)).color(pal.yellow));
                            cols[0].label(egui::RichText::new(format!("FRAMES {len}  {} @ C-4  {}", short_time(secs), if ch == 2 { "STEREO" } else { "MONO" })).font(font_mono(mono_fs - 1.0)).color(pal.lgray));
                            if ch == 2 {
                                let corr = if rms[0] > 1e-9 && rms[1] > 1e-9 {
                                    cross / len as f64 / (rms[0] * rms[1])
                                } else {
                                    0.0
                                };
                                cols[0].label(egui::RichText::new(format!("PEAK {peak:.2}  RMS L {:.3} R {:.3}", rms[0], rms[1])).font(font_mono(mono_fs - 1.0)).color(pal.lgray));
                                cols[0].label(egui::RichText::new(format!("DC {:+.3}/{:+.3}  CORR {corr:+.2}", mean[0], mean[1])).font(font_mono(mono_fs - 1.0)).color(pal.lgray));
                            } else {
                                cols[0].label(egui::RichText::new(format!("PEAK {peak:.2}  RMS {:.3}  DC {:+.4}", rms[0], mean[0])).font(font_mono(mono_fs - 1.0)).color(pal.lgray));
                                cols[0].label(egui::RichText::new(format!("ZERO CROSSINGS {}  CH {ch}", zc[0])).font(font_mono(mono_fs - 1.0)).color(pal.lgray));
                            }
                            cols[0].label(egui::RichText::new(format!("VOL {} FIN {:02X}h PAN {} REL {} BITS {}", s.volume, s.finetune as u8, s.panning, s.rel_note, s.bits)).font(font_mono(mono_fs - 1.0)).color(pal.lgray));

                            let loop_line = if s.loop_type == LoopType::None {
                                "LOOP OFF".to_string()
                            } else {
                                let end = s.loop_start.saturating_add(s.loop_length);
                                format!("LOOP {}  {}+{} (end {end})", s.loop_type.label(), s.loop_start, s.loop_length)
                            };
                            cols[1].label(egui::RichText::new(loop_line).font(font_mono(mono_fs - 0.5)).color(pal.lcyan));
                            let sel_line = match app.sample.wave_sel.filter(|(a, b)| b > a && *b <= len) {
                                Some((a, b)) => format!("SEL {a}..{b}  {} fr ({:.1}%)", b - a, (b - a) as f32 * 100.0 / len as f32),
                                None => "SELECTION none (drag waveform)".into(),
                            };
                            cols[1].label(egui::RichText::new(sel_line).font(font_mono(mono_fs - 1.0)).color(pal.lgreen));
                            cols[1].label(egui::RichText::new(format!("VIEW {view_start}..{view_end}  ZOOM {zoom}x")).font(font_mono(mono_fs - 1.0)).color(pal.lgray));
                            cols[1].label(egui::RichText::new("Wheel scroll  Shift+Wheel zoom  +/- zoom").font(font_ui((fs - 1.5).max(8.5))).color(pal.dgray));
                            cols[1].label(egui::RichText::new("0 fit  [ ] scroll  PgUp/PgDn tabs").font(font_ui((fs - 1.5).max(8.5))).color(pal.dgray));
                        });
                    }
                    Some(_) => {
                        ui.label(egui::RichText::new("Sample is empty. Use New or Import.").font(font_ui(fs)).color(pal.dgray));
                        ui.label(egui::RichText::new("Record, Render or Import audio from the header.").font(font_ui((fs - 1.0).max(8.5))).color(pal.lcyan));
                    }
                    None => {
                        ui.label(egui::RichText::new("No sample selected. Use F3 Layers (Import or New) to create a layer.").font(font_ui(fs)).color(pal.dgray));
                        ui.label(egui::RichText::new("Record or Render from the header creates a new sample.").font(font_ui((fs - 1.0).max(8.5))).color(pal.lcyan));
                    }
                }
            }
        }
    });

    if let Some((start, len, ltype)) = set_loop {
        let arc = Arc::clone(&app.engine);
        let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
        let idx = (app.selected_instrument.max(1) - 1) as usize;
        if let Some(smp) = e
            .module
            .instruments
            .get_mut(idx)
            .and_then(|i| i.samples.get_mut(app.selected_sample))
        {
            smp.loop_start = start;
            smp.loop_length = len;
            smp.loop_type = ltype;
            e.module.modified = true;
        }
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
