//! Sound Lab generator faceplate modal (including LOOM3 acid & Audio modes).

use egui::{Align2, Color32, Pos2, Sense, Stroke, Vec2};

use crate::engine::Engine;
use crate::model::LoopType;
use crate::synth::{SoundModel, SoundParam};
use crate::ui::app::{Action, App, Dialog};
use crate::ui::sound_lab::{SoundLabState, SoundLabTarget};
use crate::ui_gpu::theme::{font_mono, font_ui, font_ui_bold, mapped, mix, Palette};
use crate::ui_gpu::widgets::{
    bevel_button, draw_icon, draw_waveform_pcm, rotary_knob_ex, VectorIcon,
};

use super::{show_modal_frame, SL_SAVE_FOCUS_INIT_ID};

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_sound_lab(
    ctx: &egui::Context,
    app: &mut App,
    eng: &Engine,
    state: &SoundLabState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.0);
    let mono_fs = (9.5 * sc).clamp(8.5, 11.5);
    let bh = (20.0 * sc).round();
    let target = state.target;
    let audio = target.is_audio();
    let ins_num = app.current_instrument_number();
    let orange = mapped(app.theme, 0xFF8833);
    let model_col = match state.model() {
        SoundModel::Synth => pal.lcyan,
        SoundModel::Drum => pal.yellow,
        SoundModel::Fx => pal.lmagenta,
        SoundModel::Sid => pal.lgreen,
        SoundModel::Acid => orange,
    };
    let is_loom3 = state.model_tab == SoundModel::Acid && !audio;
    let title = match target {
        SoundLabTarget::New {
            instrument: Some(i),
        } => format!("SOUND LAB   NEW INSTRUMENT -> I{:02X}", i + 1),
        SoundLabTarget::New { instrument: None } => {
            "SOUND LAB   NEW INSTRUMENT (no free slot)".to_string()
        }
        SoundLabTarget::NewSample { instrument } => {
            format!("SOUND LAB   ADD LAYER -> I{:02X}", instrument + 1)
        }
        SoundLabTarget::EditSample { instrument, sample } => {
            format!(
                "SOUND LAB   EDIT I{:02X} / S{:02X}",
                instrument + 1,
                sample + 1
            )
        }
        SoundLabTarget::EditSid { instrument } => {
            format!("SOUND LAB   EDIT I{:02X} / SID", instrument + 1)
        }
        SoundLabTarget::Audio { instrument, sample } => {
            format!(
                "SOUND LAB   AUDIO SAMPLE I{:02X} / S{:02X}",
                instrument + 1,
                sample + 1
            )
        }
    };

    let entries = state.browser_entries();
    let mut param_edit: Option<(SoundParam, i32)> = None;
    let mut save_prompt_edit: Option<String> = None;

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_sl",
        &title,
        Vec2::new(780.0 * sc, 500.0 * sc),
        pal,
        sc,
        true,
        true,
        |ui| {
            let body_h = (396.0 * sc).round();
            let list_w = (196.0 * sc).round();
            ui.horizontal_top(|ui| {
                // Left preset browser (or Audio Sample info).
                egui::Frame::none()
                    .fill(pal.scope_bg)
                    .stroke(Stroke::new(1.0_f32, pal.panel_line))
                    .inner_margin(egui::Margin::same(4.0))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(list_w - 8.0);
                            ui.set_min_height(body_h - 8.0);
                            ui.set_max_height(body_h - 8.0);
                            if audio {
                                ui.label(
                                    egui::RichText::new("AUDIO SAMPLE")
                                        .font(font_ui_bold(fs - 0.5))
                                        .color(pal.lblue),
                                );
                                ui.add_space(6.0);
                                for line in [
                                    "Imported / recorded",
                                    "PCM without Sound Lab",
                                    "generator recipe.",
                                    "",
                                    "Edit waveform/loop in",
                                    "Sample editor, or",
                                    "start a new sound.",
                                ] {
                                    if line.is_empty() {
                                        ui.add_space(6.0);
                                    } else {
                                        ui.label(
                                            egui::RichText::new(line)
                                                .font(font_ui(fs - 0.6))
                                                .color(pal.lgray),
                                        );
                                    }
                                }
                            } else {
                                let tab_col = match state.model_tab {
                                    SoundModel::Synth => pal.lcyan,
                                    SoundModel::Drum => pal.yellow,
                                    SoundModel::Fx => pal.lmagenta,
                                    SoundModel::Sid => pal.lgreen,
                                    SoundModel::Acid => orange,
                                };
                                let filter_key = egui::Id::new("lt_sl_preset_filter");
                                let mut query = ctx.data_mut(|d| {
                                    d.get_temp_mut_or_default::<String>(filter_key).clone()
                                });
                                let search_fs = (mono_fs - 0.5).max(8.0);
                                let search_h = (19.0 * sc).round();
                                egui::Frame::none()
                                    .fill(pal.surface_inset())
                                    .stroke(Stroke::new(1.0_f32, pal.border_subtle()))
                                    .inner_margin(egui::Margin::symmetric(4.0, 2.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 3.0;
                                            let (ir, _) = ui.allocate_exact_size(
                                                Vec2::splat((11.0 * sc).round()),
                                                Sense::hover(),
                                            );
                                            draw_icon(
                                                ui.painter(),
                                                ir.center(),
                                                (10.0 * sc).round(),
                                                VectorIcon::Search,
                                                if query.is_empty() {
                                                    pal.text_muted()
                                                } else {
                                                    pal.lcyan
                                                },
                                            );
                                            let clear_w = if query.is_empty() {
                                                0.0
                                            } else {
                                                (13.0 * sc).round() + 3.0
                                            };
                                            let edit_w =
                                                (ui.available_width() - clear_w - 2.0).max(40.0);
                                            let resp = ui.add_sized(
                                                Vec2::new(edit_w, (search_h - 4.0).max(13.0)),
                                                egui::TextEdit::singleline(&mut query)
                                                    .id(egui::Id::new("lt_sl_preset_filter_edit"))
                                                    .font(font_mono(search_fs))
                                                    .frame(false)
                                                    .text_color(pal.text_primary())
                                                    .hint_text(
                                                        egui::RichText::new("Filter presets...")
                                                            .font(font_ui(search_fs))
                                                            .color(pal.text_muted()),
                                                    ),
                                            );
                                            if resp.changed() {
                                                ctx.data_mut(|d| {
                                                    d.insert_temp(filter_key, query.clone())
                                                });
                                            }
                                            if !query.is_empty() {
                                                let (cr, cresp) = ui.allocate_exact_size(
                                                    Vec2::splat((13.0 * sc).round()),
                                                    Sense::click(),
                                                );
                                                draw_icon(
                                                    ui.painter(),
                                                    cr.center(),
                                                    (9.0 * sc).round(),
                                                    VectorIcon::Close,
                                                    if cresp.hovered() {
                                                        pal.yellow
                                                    } else {
                                                        pal.text_muted()
                                                    },
                                                );
                                                if cresp.clicked() {
                                                    query.clear();
                                                    ctx.data_mut(|d| {
                                                        d.insert_temp(filter_key, String::new())
                                                    });
                                                }
                                            }
                                        });
                                    });
                                ui.add_space(3.0);
                                let q = query.trim().to_ascii_lowercase();
                                egui::ScrollArea::vertical()
                                    .id_salt("lt_sl_presets")
                                    .max_height((body_h - 38.0).max(80.0))
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.y = 1.5;
                                        let mut shown = 0usize;
                                        for (i, &pi) in entries.iter().enumerate() {
                                            let name = state.preset_label(pi);
                                            if !q.is_empty()
                                                && !name.to_ascii_lowercase().contains(&q)
                                                && !format!("{:02}", i + 1).contains(&q)
                                            {
                                                continue;
                                            }
                                            let custom = state.is_custom_preset(pi);
                                            let sel = state.custom_name().is_none()
                                                && pi == state.preset_index;
                                            let (rr, resp) = ui.allocate_exact_size(
                                                Vec2::new(
                                                    ui.available_width() - 4.0,
                                                    (19.0 * sc).round(),
                                                ),
                                                Sense::click(),
                                            );
                                            let p = ui.painter();
                                            p.rect_filled(
                                                rr,
                                                0.0,
                                                if sel {
                                                    pal.select_bg
                                                } else if resp.hovered() {
                                                    pal.btn_bg_hover
                                                } else if shown % 2 == 0 {
                                                    mix(pal.scope_bg, pal.panel_bg, 0.35)
                                                } else {
                                                    pal.panel_bg
                                                },
                                            );
                                            p.rect_stroke(
                                                rr,
                                                0.0,
                                                Stroke::new(
                                                    1.0_f32,
                                                    if sel || resp.hovered() {
                                                        pal.yellow
                                                    } else {
                                                        pal.panel_line_dim
                                                    },
                                                ),
                                            );
                                            let fg = if sel {
                                                pal.yellow
                                            } else if custom {
                                                pal.lgreen
                                            } else {
                                                tab_col
                                            };
                                            p.with_clip_rect(rr.shrink(2.0)).text(
                                                Pos2::new(rr.min.x + 5.0, rr.center().y),
                                                Align2::LEFT_CENTER,
                                                format!(
                                                    "{:02}{} {name}",
                                                    i + 1,
                                                    if custom { "*" } else { " " }
                                                ),
                                                font_mono((mono_fs - 0.5).max(8.0)),
                                                fg,
                                            );
                                            if resp.clicked() {
                                                *act = Some(Action::SoundLabSelectPreset(pi));
                                            }
                                            shown += 1;
                                        }
                                        if shown == 0 {
                                            ui.add_space(10.0);
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    egui::RichText::new("No matching presets")
                                                        .font(font_ui((fs - 1.0).max(8.0)))
                                                        .color(pal.text_muted()),
                                                );
                                            });
                                        }
                                    });
                            }
                        });
                    });

                // Right panel: Audio mode OR full generator faceplate.
                let rw = (ui.available_width() - 4.0).max(260.0);
                egui::Frame::none()
                    .fill(if is_loom3 {
                        Color32::from_rgb(0x10, 0x0C, 0x0A)
                    } else {
                        pal.panel_bg
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if audio {
                            pal.panel_line
                        } else {
                            mix(model_col, pal.panel_line, 0.45)
                        },
                    ))
                    .inner_margin(egui::Margin::same(8.0))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width((rw - 16.0).max(240.0));
                            ui.set_min_height(body_h - 16.0);
                            ui.set_max_height(body_h - 16.0);

                            if audio {
                                let preview = state.preview_sample();
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} FR  AUDIO SAMPLE{}",
                                        preview.frames(),
                                        if preview.is_stereo() { " (STEREO)" } else { "" }
                                    ))
                                    .font(font_mono(mono_fs))
                                    .color(mix(pal.lblue, pal.lgray, 0.35)),
                                );
                                let (wr, _) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 92.0 * sc),
                                    Sense::hover(),
                                );
                                draw_waveform_pcm(
                                    ui.painter(),
                                    wr,
                                    &preview.data,
                                    0,
                                    preview.frames(),
                                    pal.lcyan,
                                    pal.lcyan,
                                    None,
                                    None,
                                    pal,
                                );
                                ui.add_space(10.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "I{ins_num:02X}/S{:02X} \"{}\" is imported/recorded PCM",
                                        app.selected_sample + 1,
                                        state.preset_name()
                                    ))
                                    .font(font_ui(fs))
                                    .color(pal.lgray),
                                );
                                for line in [
                                    "No Sound Lab generator recipe is stored for this sample.",
                                    "SAMPLE EDITOR: waveform / loop / volume edits.",
                                    "NEW INSTRUMENT: Synth, Drum, FX, SID or Loom3.",
                                    "ADD SAMPLE: append a generated layer to this instrument.",
                                ] {
                                    ui.label(
                                        egui::RichText::new(line)
                                            .font(font_ui(fs - 0.5))
                                            .color(pal.dgray),
                                    );
                                }
                                if !state.message.is_empty() {
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new(&state.message)
                                            .font(font_ui(fs - 0.5))
                                            .color(pal.lred),
                                    );
                                }
                                return;
                            }

                            // Model tabs + SAVE PRESET + INIT + conditional RESEED.
                            let can_switch = state.can_switch_model();
                            let has_reseed =
                                !matches!(state.model(), SoundModel::Sid | SoundModel::Acid);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                for model in [
                                    SoundModel::Synth,
                                    SoundModel::Drum,
                                    SoundModel::Fx,
                                    SoundModel::Sid,
                                    SoundModel::Acid,
                                ] {
                                    let active = state.model_tab == model;
                                    let fg = if !can_switch && !active {
                                        pal.dgray
                                    } else if model == SoundModel::Acid {
                                        orange
                                    } else if active {
                                        pal.yellow
                                    } else {
                                        pal.white
                                    };
                                    if bevel_button(
                                        ui,
                                        model.tab_label(),
                                        pal,
                                        active,
                                        Some(fg),
                                        None,
                                        Vec2::new(46.0 * sc, bh - 2.0),
                                        fs - 1.0,
                                    )
                                    .clicked()
                                        && can_switch
                                    {
                                        *act = Some(Action::SoundLabSelectModel(
                                            model.as_u8() as usize
                                        ));
                                    }
                                }
                                ui.add_space(6.0);
                                if bevel_button(
                                    ui,
                                    "SAVE PRESET",
                                    pal,
                                    state.preset_save_prompt.is_some(),
                                    Some(if state.preset_save_prompt.is_some() {
                                        pal.yellow
                                    } else {
                                        pal.lcyan
                                    }),
                                    None,
                                    Vec2::new(90.0 * sc, bh - 2.0),
                                    fs - 1.2,
                                )
                                .clicked()
                                {
                                    *act = Some(Action::SoundLabSavePreset);
                                }
                                if bevel_button(
                                    ui,
                                    "INIT [I]",
                                    pal,
                                    false,
                                    Some(if can_switch { pal.lgray } else { pal.dgray }),
                                    None,
                                    Vec2::new(62.0 * sc, bh - 2.0),
                                    fs - 1.2,
                                )
                                .clicked()
                                    && can_switch
                                {
                                    *act = Some(Action::SoundLabInit);
                                }
                                if has_reseed
                                    && bevel_button(
                                        ui,
                                        "RESEED",
                                        pal,
                                        false,
                                        Some(pal.lgray),
                                        None,
                                        Vec2::new(62.0 * sc, bh - 2.0),
                                        fs - 1.2,
                                    )
                                    .clicked()
                                {
                                    *act = Some(Action::SoundLabReseed);
                                }
                            });

                            // Target context line.
                            let context_line = match target {
                                SoundLabTarget::New {
                                    instrument: Some(i),
                                } => format!("NEW INSTRUMENT -> I{:02X}", i + 1),
                                SoundLabTarget::New { instrument: None } => {
                                    "NEW INSTRUMENT -> NO FREE SLOT".to_string()
                                }
                                SoundLabTarget::NewSample { instrument } => format!(
                                    "ADD LAYER -> I{:02X} ({} layers used)",
                                    instrument + 1,
                                    eng.module
                                        .instruments
                                        .get(instrument)
                                        .map(|i| i.samples.len())
                                        .unwrap_or(0)
                                ),
                                SoundLabTarget::EditSample { instrument, sample } => {
                                    let smp_name = eng
                                        .module
                                        .instruments
                                        .get(instrument)
                                        .and_then(|i| i.samples.get(sample))
                                        .map(|s| s.name.as_str())
                                        .filter(|n| !n.is_empty())
                                        .unwrap_or("unnamed");
                                    format!(
                                        "EDIT I{:02X} / S{:02X} \"{smp_name}\" [recipe]",
                                        instrument + 1,
                                        sample + 1
                                    )
                                }
                                SoundLabTarget::EditSid { instrument } => {
                                    let name = eng
                                        .module
                                        .instruments
                                        .get(instrument)
                                        .map(|i| i.name.as_str())
                                        .filter(|n| !n.is_empty())
                                        .unwrap_or("unnamed");
                                    format!(
                                        "EDIT I{:02X} \"{name}\" [CHIPTUNE/SID{}]",
                                        instrument + 1,
                                        if state.params.sid.legato {
                                            " legato"
                                        } else {
                                            ""
                                        }
                                    )
                                }
                                SoundLabTarget::Audio { .. } => String::new(),
                            };
                            ui.label(
                                egui::RichText::new(context_line)
                                    .font(font_ui(fs - 1.0))
                                    .color(pal.lblue),
                            );

                            // Preset title + frame count + ONE-SHOT/LOOP/SID LIVE/LOOM3 LIVE.
                            let preview = state.preview_sample();
                            let loop_txt = if state.model() == SoundModel::Sid {
                                "SID LIVE"
                            } else if state.model() == SoundModel::Acid {
                                "LOOM3 LIVE"
                            } else if preview.loop_type == LoopType::None {
                                "ONE-SHOT"
                            } else {
                                "LOOP"
                            };
                            let draft_kind = if state.custom_name().is_some() {
                                if target.is_edit() {
                                    "CURRENT"
                                } else {
                                    "INIT"
                                }
                            } else {
                                "PRESET"
                            };
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{draft_kind}: {}  [{}]",
                                        state.preset_name(),
                                        state.model().label()
                                    ))
                                    .font(font_ui_bold(fs - 0.2))
                                    .color(model_col),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{} FR  {loop_txt}",
                                                preview.frames()
                                            ))
                                            .font(font_mono(mono_fs - 0.5))
                                            .color(mix(pal.lblue, pal.lgray, 0.35)),
                                        );
                                    },
                                );
                            });

                            // Stereo-aware waveform preview.
                            let (wr, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 52.0 * sc),
                                Sense::hover(),
                            );
                            draw_waveform_pcm(
                                ui.painter(),
                                wr,
                                &preview.data,
                                0,
                                preview.frames(),
                                model_col,
                                model_col,
                                None,
                                None,
                                pal,
                            );
                            ui.add_space(4.0);

                            // Engine-specific faceplate strip.
                            egui::Frame::none()
                                .fill(pal.scope_bg)
                                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                                .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        match state.model() {
                                            SoundModel::Synth => {
                                                let wv =
                                                    state.params.get_param(SoundParam::Waveform);
                                                ui.label(
                                                    egui::RichText::new("WAVE")
                                                        .font(font_ui_bold(fs - 1.0))
                                                        .color(if state.active_control == 0 {
                                                            pal.yellow
                                                        } else {
                                                            pal.lblue
                                                        }),
                                                );
                                                for (idx, lbl) in
                                                    ["SIN", "TRI", "SAW", "SQR", "PLS"]
                                                        .iter()
                                                        .enumerate()
                                                {
                                                    let on = wv == idx as i32;
                                                    if bevel_button(
                                                        ui,
                                                        lbl,
                                                        pal,
                                                        on,
                                                        Some(if on {
                                                            pal.yellow
                                                        } else {
                                                            pal.lgray
                                                        }),
                                                        None,
                                                        Vec2::new(38.0 * sc, bh - 3.0),
                                                        fs - 1.2,
                                                    )
                                                    .clicked()
                                                    {
                                                        param_edit = Some((
                                                            SoundParam::Waveform,
                                                            idx as i32,
                                                        ));
                                                    }
                                                }
                                                let looped = state.params.looped;
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if bevel_button(
                                                            ui,
                                                            if looped { "ON" } else { "OFF" },
                                                            pal,
                                                            looped,
                                                            Some(if looped {
                                                                pal.yellow
                                                            } else {
                                                                pal.lgray
                                                            }),
                                                            None,
                                                            Vec2::new(48.0 * sc, bh - 3.0),
                                                            fs - 1.2,
                                                        )
                                                        .clicked()
                                                        {
                                                            param_edit = Some((
                                                                SoundParam::Loop,
                                                                if looped { 0 } else { 1 },
                                                            ));
                                                        }
                                                        ui.label(
                                                            egui::RichText::new("LOOP")
                                                                .font(font_ui_bold(fs - 1.0))
                                                                .color(
                                                                    if state.active_control == 1 {
                                                                        pal.yellow
                                                                    } else {
                                                                        pal.lblue
                                                                    },
                                                                ),
                                                        );
                                                    },
                                                );
                                            }
                                            SoundModel::Drum | SoundModel::Fx => {
                                                let seed = state.params.get_param(SoundParam::Seed);
                                                ui.label(
                                                    egui::RichText::new(
                                                        if state.model() == SoundModel::Drum {
                                                            "DRUM SYNTH"
                                                        } else {
                                                            "FX GENERATOR"
                                                        },
                                                    )
                                                    .font(font_ui_bold(fs - 0.8))
                                                    .color(model_col),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if bevel_button(
                                                            ui,
                                                            "+",
                                                            pal,
                                                            false,
                                                            None,
                                                            None,
                                                            Vec2::new(22.0 * sc, bh - 3.0),
                                                            fs - 0.5,
                                                        )
                                                        .clicked()
                                                        {
                                                            param_edit =
                                                                Some((SoundParam::Seed, seed + 1));
                                                        }
                                                        ui.label(
                                                            egui::RichText::new(
                                                                crate::synth::format_param(
                                                                    SoundParam::Seed,
                                                                    seed,
                                                                ),
                                                            )
                                                            .font(font_mono(mono_fs - 0.4))
                                                            .color(pal.white),
                                                        );
                                                        if bevel_button(
                                                            ui,
                                                            "-",
                                                            pal,
                                                            false,
                                                            None,
                                                            None,
                                                            Vec2::new(22.0 * sc, bh - 3.0),
                                                            fs - 0.5,
                                                        )
                                                        .clicked()
                                                        {
                                                            param_edit =
                                                                Some((SoundParam::Seed, seed - 1));
                                                        }
                                                        ui.label(
                                                            egui::RichText::new("SEED")
                                                                .font(font_ui_bold(fs - 1.0))
                                                                .color(pal.lblue),
                                                        );
                                                    },
                                                );
                                            }
                                            SoundModel::Sid => {
                                                let wv = state
                                                    .params
                                                    .get_param(SoundParam::SidWaveform)
                                                    .clamp(0, 7)
                                                    as usize;
                                                let fl = state
                                                    .params
                                                    .get_param(SoundParam::SidFilterMode)
                                                    .clamp(0, 4)
                                                    as usize;
                                                let ch =
                                                    (state.params.get_param(SoundParam::SidChip)
                                                        & 3)
                                                        as usize;
                                                let chip_short =
                                                    ["6581P", "8580P", "6581N", "8580N"][ch];
                                                let ring =
                                                    state.params.get_param(SoundParam::SidRingMod)
                                                        != 0;
                                                let sync =
                                                    state.params.get_param(SoundParam::SidSync)
                                                        != 0;
                                                ui.label(
                                                    egui::RichText::new("WV")
                                                        .font(font_ui_bold(fs - 1.2))
                                                        .color(pal.lblue),
                                                );
                                                if bevel_button(
                                                    ui,
                                                    &crate::sid::SID_WAVEFORMS[wv][..3],
                                                    pal,
                                                    false,
                                                    Some(pal.white),
                                                    None,
                                                    Vec2::new(48.0 * sc, bh - 3.0),
                                                    fs - 1.2,
                                                )
                                                .clicked()
                                                {
                                                    *act = Some(Action::SoundLabStep(
                                                        SoundParam::SidWaveform.index(),
                                                        1,
                                                    ));
                                                }
                                                ui.label(
                                                    egui::RichText::new("FL")
                                                        .font(font_ui_bold(fs - 1.2))
                                                        .color(pal.lblue),
                                                );
                                                if bevel_button(
                                                    ui,
                                                    crate::sid::SID_FILTER_MODES[fl],
                                                    pal,
                                                    false,
                                                    Some(pal.white),
                                                    None,
                                                    Vec2::new(56.0 * sc, bh - 3.0),
                                                    fs - 1.2,
                                                )
                                                .clicked()
                                                {
                                                    *act = Some(Action::SoundLabStep(
                                                        SoundParam::SidFilterMode.index(),
                                                        1,
                                                    ));
                                                }
                                                ui.label(
                                                    egui::RichText::new("CH")
                                                        .font(font_ui_bold(fs - 1.2))
                                                        .color(pal.lblue),
                                                );
                                                if bevel_button(
                                                    ui,
                                                    chip_short,
                                                    pal,
                                                    false,
                                                    Some(pal.white),
                                                    None,
                                                    Vec2::new(56.0 * sc, bh - 3.0),
                                                    fs - 1.2,
                                                )
                                                .clicked()
                                                {
                                                    *act = Some(Action::SoundLabStep(
                                                        SoundParam::SidChip.index(),
                                                        1,
                                                    ));
                                                }
                                                if bevel_button(
                                                    ui,
                                                    "RING",
                                                    pal,
                                                    ring,
                                                    Some(if ring { pal.yellow } else { pal.lgray }),
                                                    None,
                                                    Vec2::new(50.0 * sc, bh - 3.0),
                                                    fs - 1.2,
                                                )
                                                .clicked()
                                                {
                                                    param_edit = Some((
                                                        SoundParam::SidRingMod,
                                                        if ring { 0 } else { 1 },
                                                    ));
                                                }
                                                if bevel_button(
                                                    ui,
                                                    "SYNC",
                                                    pal,
                                                    sync,
                                                    Some(if sync { pal.yellow } else { pal.lgray }),
                                                    None,
                                                    Vec2::new(50.0 * sc, bh - 3.0),
                                                    fs - 1.2,
                                                )
                                                .clicked()
                                                {
                                                    param_edit = Some((
                                                        SoundParam::SidSync,
                                                        if sync { 0 } else { 1 },
                                                    ));
                                                }
                                            }
                                            SoundModel::Acid => {
                                                let wv =
                                                    state.params.get_param(SoundParam::AcidWave);
                                                ui.label(
                                                    egui::RichText::new("WAVE")
                                                        .font(font_ui_bold(fs - 1.0))
                                                        .color(if state.active_control == 0 {
                                                            pal.yellow
                                                        } else {
                                                            pal.lblue
                                                        }),
                                                );
                                                for (idx, lbl) in
                                                    ["SAW", "SQUARE"].iter().enumerate()
                                                {
                                                    let on = wv == idx as i32;
                                                    if bevel_button(
                                                        ui,
                                                        lbl,
                                                        pal,
                                                        on,
                                                        Some(if on {
                                                            pal.yellow
                                                        } else {
                                                            pal.lgray
                                                        }),
                                                        None,
                                                        Vec2::new(56.0 * sc, bh - 3.0),
                                                        fs - 1.2,
                                                    )
                                                    .clicked()
                                                    {
                                                        param_edit = Some((
                                                            SoundParam::AcidWave,
                                                            idx as i32,
                                                        ));
                                                    }
                                                }
                                                let tune =
                                                    state.params.get_param(SoundParam::AcidTuning);
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if bevel_button(
                                                            ui,
                                                            "+",
                                                            pal,
                                                            false,
                                                            None,
                                                            None,
                                                            Vec2::new(22.0 * sc, bh - 3.0),
                                                            fs - 0.5,
                                                        )
                                                        .clicked()
                                                        {
                                                            param_edit = Some((
                                                                SoundParam::AcidTuning,
                                                                tune + 1,
                                                            ));
                                                        }
                                                        ui.label(
                                                            egui::RichText::new(
                                                                crate::synth::format_param(
                                                                    SoundParam::AcidTuning,
                                                                    tune,
                                                                ),
                                                            )
                                                            .font(font_mono(mono_fs - 0.4))
                                                            .color(pal.white),
                                                        );
                                                        if bevel_button(
                                                            ui,
                                                            "-",
                                                            pal,
                                                            false,
                                                            None,
                                                            None,
                                                            Vec2::new(22.0 * sc, bh - 3.0),
                                                            fs - 0.5,
                                                        )
                                                        .clicked()
                                                        {
                                                            param_edit = Some((
                                                                SoundParam::AcidTuning,
                                                                tune - 1,
                                                            ));
                                                        }
                                                        ui.label(
                                                            egui::RichText::new("TUNE")
                                                                .font(font_ui_bold(fs - 1.0))
                                                                .color(
                                                                    if state.active_control == 1 {
                                                                        pal.yellow
                                                                    } else {
                                                                        pal.lblue
                                                                    },
                                                                ),
                                                        );
                                                    },
                                                );
                                            }
                                        }
                                    });
                                });
                            ui.add_space(4.0);

                            // Rotary knob deck with active_control highlight.
                            let ctrls = state.params.controls();
                            let k_r = (15.5 * sc).clamp(12.5, 20.0);
                            let per_row = 5usize;
                            let deck_max_h = if state.preset_save_prompt.is_some() {
                                150.0 * sc
                            } else {
                                196.0 * sc
                            };
                            egui::ScrollArea::vertical()
                                .id_salt("lt_sl_knobs")
                                .max_height(deck_max_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for chunk_idx in 0..ctrls.len().div_ceil(per_row) {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0 * sc;
                                            for ci in (chunk_idx * per_row)
                                                ..((chunk_idx + 1) * per_row).min(ctrls.len())
                                            {
                                                let c = &ctrls[ci];
                                                let v = state.params.get_param(c.param);
                                                let readout =
                                                    crate::synth::format_param(c.param, v);
                                                let ev = rotary_knob_ex(
                                                    ui,
                                                    ("sl_k", ci),
                                                    c.label,
                                                    &readout,
                                                    v,
                                                    c.min,
                                                    c.max,
                                                    if state.active_control == ci {
                                                        pal.yellow
                                                    } else {
                                                        model_col
                                                    },
                                                    k_r,
                                                    pal,
                                                    sc * 0.82,
                                                    None,
                                                    state.active_control == ci,
                                                );
                                                if let Some(next) = ev.value {
                                                    param_edit = Some((c.param, next));
                                                }
                                            }
                                        });
                                        ui.add_space(3.0);
                                    }
                                });

                            // Inline Save Preset prompt with auto-focus & Enter-to-confirm.
                            if let Some(name) = state.preset_save_prompt.as_ref() {
                                let mut buf = name.clone();
                                let focus_id = egui::Id::new(SL_SAVE_FOCUS_INIT_ID);
                                egui::Frame::none()
                                    .fill(mix(pal.scope_bg, pal.panel_head, 0.45))
                                    .stroke(Stroke::new(1.0_f32, pal.lcyan))
                                    .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new("PRESET NAME:")
                                                    .font(font_ui_bold(fs - 0.8))
                                                    .color(pal.yellow),
                                            );
                                            let resp = ui.add_sized(
                                                Vec2::new(180.0 * sc, bh),
                                                egui::TextEdit::singleline(&mut buf)
                                                    .font(font_mono(fs - 0.5))
                                                    .char_limit(
                                                        crate::preset_store::MAX_PRESET_NAME,
                                                    ),
                                            );
                                            if ctx.data(|d| d.get_temp::<bool>(focus_id)).is_none()
                                            {
                                                resp.request_focus();
                                                ctx.data_mut(|d| d.insert_temp(focus_id, true));
                                            }
                                            if resp.changed() {
                                                save_prompt_edit = Some(buf);
                                            }
                                            if (resp.has_focus() || resp.lost_focus())
                                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                            {
                                                ctx.data_mut(|d| d.remove_temp::<bool>(focus_id));
                                                *act = Some(Action::SoundLabSavePresetConfirm);
                                            }
                                            if bevel_button(
                                                ui,
                                                "SAVE [Enter]",
                                                pal,
                                                true,
                                                Some(pal.white),
                                                None,
                                                Vec2::new(88.0 * sc, bh),
                                                fs - 1.0,
                                            )
                                            .clicked()
                                            {
                                                ctx.data_mut(|d| d.remove_temp::<bool>(focus_id));
                                                *act = Some(Action::SoundLabSavePresetConfirm);
                                            }
                                            if bevel_button(
                                                ui,
                                                "CANCEL",
                                                pal,
                                                false,
                                                None,
                                                None,
                                                Vec2::new(60.0 * sc, bh),
                                                fs - 1.0,
                                            )
                                            .clicked()
                                            {
                                                ctx.data_mut(|d| d.remove_temp::<bool>(focus_id));
                                                *act = Some(Action::SoundLabSavePresetCancel);
                                            }
                                        });
                                        if let Some(err) = &state.preset_save_error {
                                            ui.label(
                                                egui::RichText::new(err)
                                                    .font(font_ui(fs - 1.0))
                                                    .color(pal.lred),
                                            );
                                        }
                                    });
                            }
                            if !state.message.is_empty() {
                                ui.label(
                                    egui::RichText::new(&state.message)
                                        .font(font_ui(fs - 0.8))
                                        .color(pal.lred),
                                );
                            }
                        });
                    });
            });

            // Target-aware footer buttons.
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if bevel_button(
                    ui,
                    "PREVIEW [Space]",
                    pal,
                    false,
                    Some(pal.white),
                    None,
                    Vec2::new(118.0 * sc, bh),
                    fs - 0.8,
                )
                .clicked()
                {
                    *act = Some(Action::SoundLabPreview);
                }
                match target {
                    SoundLabTarget::New { instrument } => {
                        let lbl = match instrument {
                            Some(i) => format!("CREATE INSTRUMENT I{:02X} [Enter]", i + 1),
                            None => "CREATE INSTRUMENT [Enter]".to_string(),
                        };
                        if bevel_button(
                            ui,
                            &lbl,
                            pal,
                            true,
                            Some(pal.white),
                            None,
                            Vec2::new(0.0, bh),
                            fs - 0.8,
                        )
                        .clicked()
                        {
                            *act = Some(Action::SoundLabApply);
                        }
                    }
                    SoundLabTarget::NewSample { instrument } => {
                        let lbl = format!("ADD LAYER TO I{:02X} [Enter]", instrument + 1);
                        if bevel_button(
                            ui,
                            &lbl,
                            pal,
                            true,
                            Some(pal.white),
                            None,
                            Vec2::new(0.0, bh),
                            fs - 0.8,
                        )
                        .clicked()
                        {
                            *act = Some(Action::SoundLabApply);
                        }
                    }
                    SoundLabTarget::EditSample { .. } => {
                        if bevel_button(
                            ui,
                            "APPLY [Enter]",
                            pal,
                            true,
                            Some(pal.white),
                            None,
                            Vec2::new(0.0, bh),
                            fs - 0.8,
                        )
                        .clicked()
                        {
                            *act = Some(Action::SoundLabApply);
                        }
                        if bevel_button(
                            ui,
                            "SAVE NEW [Shift+Ent]",
                            pal,
                            false,
                            Some(pal.yellow),
                            None,
                            Vec2::new(0.0, bh),
                            fs - 0.8,
                        )
                        .clicked()
                        {
                            *act = Some(Action::SoundLabSaveAsNew);
                        }
                        if bevel_button(
                            ui,
                            "ADD LAYER [Ctrl+Ent]",
                            pal,
                            false,
                            Some(pal.lcyan),
                            None,
                            Vec2::new(0.0, bh),
                            fs - 0.8,
                        )
                        .clicked()
                        {
                            *act = Some(Action::SoundLabAddLayer);
                        }
                    }
                    SoundLabTarget::EditSid { .. } => {
                        if bevel_button(
                            ui,
                            "APPLY [Enter]",
                            pal,
                            true,
                            Some(pal.white),
                            None,
                            Vec2::new(0.0, bh),
                            fs - 0.8,
                        )
                        .clicked()
                        {
                            *act = Some(Action::SoundLabApply);
                        }
                        if bevel_button(
                            ui,
                            "SAVE NEW [Shift+Ent]",
                            pal,
                            false,
                            Some(pal.yellow),
                            None,
                            Vec2::new(0.0, bh),
                            fs - 0.8,
                        )
                        .clicked()
                        {
                            *act = Some(Action::SoundLabSaveAsNew);
                        }
                    }
                    SoundLabTarget::Audio { .. } => {
                        if bevel_button(
                            ui,
                            "SAMPLE EDITOR [Enter]",
                            pal,
                            true,
                            Some(pal.white),
                            None,
                            Vec2::new(0.0, bh),
                            fs - 0.8,
                        )
                        .clicked()
                        {
                            *act = Some(Action::SoundLabOpenSampleEditor);
                        }
                        if bevel_button(
                            ui,
                            "NEW INSTRUMENT [N]",
                            pal,
                            false,
                            Some(pal.lcyan),
                            None,
                            Vec2::new(0.0, bh),
                            fs - 0.8,
                        )
                        .clicked()
                        {
                            *act = Some(Action::SoundLabResetToNew);
                        }
                        if bevel_button(
                            ui,
                            "ADD SAMPLE [A]",
                            pal,
                            false,
                            Some(pal.yellow),
                            None,
                            Vec2::new(0.0, bh),
                            fs - 0.8,
                        )
                        .clicked()
                        {
                            *act = Some(Action::SoundLabStartAddSample);
                        }
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CLOSE [Esc]",
                        pal,
                        false,
                        None,
                        None,
                        Vec2::new(94.0 * sc, bh),
                        fs - 0.8,
                    )
                    .clicked()
                    {
                        *act = Some(Action::SoundLabCancel);
                    }
                });
            });
            let hint = if audio {
                "Enter=Sample editor  N=New instrument  A=Add layer  Z-M/Q-U or Space=preview  Esc=close"
            } else {
                "Up/Dn  Tab  L/R  Enter=apply/create  Shift+Enter=new  I=init  Z-M/Q-U/Space=play"
            };
            ui.label(
                egui::RichText::new(hint)
                    .font(font_ui(fs - 1.3))
                    .color(mix(pal.lblue, pal.lgray, 0.35)),
            );
        },
    );

    if let Some((param, next)) = param_edit {
        let acid_patch = if let Some(Dialog::SoundLab(st)) = app.dialog.as_mut() {
            st.params.set_param(param, next);
            st.refresh_preview();
            (st.params.model == SoundModel::Acid).then_some(st.params.acid)
        } else {
            None
        };
        if let Some(patch) = acid_patch {
            app.lock().update_acid_preview_patch(patch);
        }
        return true;
    }
    if let Some(name) = save_prompt_edit {
        if let Some(Dialog::SoundLab(st)) = app.dialog.as_mut() {
            st.preset_save_prompt = Some(name);
        }
        return true;
    }
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::SoundLabCancel);
    }
    false
}
