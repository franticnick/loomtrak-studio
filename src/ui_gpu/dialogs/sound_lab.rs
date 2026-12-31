//! Sound Lab generator faceplate modal (including LOOM3 acid & Audio modes).

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};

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

const SL_LFO_ASSIGN_KEY: &str = "lt_sl_lfo_assign";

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
        SoundModel::Studio => pal.lcyan,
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
    let mut studio_extra_edit: Option<crate::model::StudioPatch> = None;
    let mut save_prompt_edit: Option<String> = None;
    let is_studio = !audio && state.model() == SoundModel::Studio;
    let mut lfo_armed: Option<usize> = if is_studio {
        ctx.data(|d| d.get_temp::<i32>(egui::Id::new(SL_LFO_ASSIGN_KEY)))
            .and_then(|v| (v == 0 || v == 1).then_some(v as usize))
    } else {
        ctx.data_mut(|d| d.remove_temp::<i32>(egui::Id::new(SL_LFO_ASSIGN_KEY)));
        None
    };
    let mut knob_lfo_assign: Option<(usize, u8)> = None;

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
            let body_h = (ui.available_height() - (40.0 * sc))
                .max(300.0 * sc)
                .round();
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
                                    SoundModel::Studio => pal.lcyan,
                                };
                                let can_init = state.can_switch_model();
                                if bevel_button(
                                    ui,
                                    "+ NEW FROM SCRATCH [I]",
                                    pal,
                                    false,
                                    Some(if can_init { pal.lgreen } else { pal.dgray }),
                                    Some(if can_init {
                                        mix(pal.scope_bg, pal.lgreen, 0.14)
                                    } else {
                                        pal.panel_bg
                                    }),
                                    Vec2::new(ui.available_width(), (22.0 * sc).round()),
                                    fs - 1.2,
                                )
                                .on_hover_text(
                                    "Reset current engine tab to a clean blank starting patch (I)",
                                )
                                .clicked()
                                    && can_init
                                {
                                    *act = Some(Action::SoundLabInit);
                                }
                                ui.add_space(3.0);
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
                                    .max_height((body_h - 68.0).max(80.0))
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
                            let has_reseed = !matches!(
                                state.model(),
                                SoundModel::Sid | SoundModel::Acid | SoundModel::Studio
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                for model in [
                                    SoundModel::Synth,
                                    SoundModel::Drum,
                                    SoundModel::Fx,
                                    SoundModel::Sid,
                                    SoundModel::Acid,
                                    SoundModel::Studio,
                                ] {
                                    let active = state.model_tab == model;
                                    let fg = if !can_switch && !active {
                                        pal.dgray
                                    } else if model == SoundModel::Acid {
                                        orange
                                    } else if model == SoundModel::Studio {
                                        pal.lcyan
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
                                        Vec2::new(56.0 * sc, bh - 2.0),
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
                            } else if state.model() == SoundModel::Studio {
                                "STUDIO LIVE ST"
                            } else if preview.loop_type == LoopType::None {
                                "ONE-SHOT HD"
                            } else {
                                "LOOP HD"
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
                                            SoundModel::Studio => {
                                                let w1 = state
                                                    .params
                                                    .get_param(SoundParam::StudioOsc1Wave);
                                                let w2 = state
                                                    .params
                                                    .get_param(SoundParam::StudioOsc2Wave);
                                                let fm = state
                                                    .params
                                                    .get_param(SoundParam::StudioFilterMode);
                                                for (label, param, cur, opts) in [
                                                    (
                                                        "O1",
                                                        SoundParam::StudioOsc1Wave,
                                                        w1,
                                                        &["SAW", "PLS", "TRI", "SIN", "FLD"][..],
                                                    ),
                                                    (
                                                        "O2",
                                                        SoundParam::StudioOsc2Wave,
                                                        w2,
                                                        &["SAW", "PLS", "TRI", "SIN", "FLD"][..],
                                                    ),
                                                    (
                                                        "FLT",
                                                        SoundParam::StudioFilterMode,
                                                        fm,
                                                        &["LP", "BP", "HP", "NCH"][..],
                                                    ),
                                                ] {
                                                    ui.label(
                                                        egui::RichText::new(label)
                                                            .font(font_ui_bold(fs - 1.5))
                                                            .color(pal.lcyan),
                                                    );
                                                    let cur_name = opts
                                                        .get(cur.clamp(0, opts.len() as i32 - 1)
                                                            as usize)
                                                        .copied()
                                                        .unwrap_or("?");
                                                    if bevel_button(
                                                        ui,
                                                        cur_name,
                                                        pal,
                                                        false,
                                                        Some(pal.yellow),
                                                        None,
                                                        Vec2::new(38.0 * sc, bh - 4.0),
                                                        fs - 1.5,
                                                    )
                                                    .clicked()
                                                    {
                                                        let next = (cur + 1) % opts.len() as i32;
                                                        param_edit = Some((param, next));
                                                    }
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

                            // Rotary knob deck (left) + live DAW envelope/filter visualizer (right).
                            let all_ctrls = state.params.controls();
                            let visible_ctrls: Vec<(usize, &crate::synth::ControlDef)> = all_ctrls
                                .iter()
                                .enumerate()
                                .filter(|(_, c)| {
                                    !matches!(
                                        c.param,
                                        SoundParam::Waveform
                                            | SoundParam::Loop
                                            | SoundParam::AcidWave
                                            | SoundParam::AcidTuning
                                            | SoundParam::StudioOsc1Wave
                                            | SoundParam::StudioOsc2Wave
                                            | SoundParam::StudioFilterMode
                                            | SoundParam::StudioLfo1Wave
                                            | SoundParam::StudioLfo1Rate
                                            | SoundParam::StudioLfo1Depth
                                            | SoundParam::StudioLfo1Target
                                            | SoundParam::StudioLfo2Wave
                                            | SoundParam::StudioLfo2Rate
                                            | SoundParam::StudioLfo2Depth
                                            | SoundParam::StudioLfo2Target
                                            | SoundParam::SidWaveform
                                            | SoundParam::SidFilterMode
                                            | SoundParam::SidChip
                                            | SoundParam::SidRingMod
                                            | SoundParam::SidSync
                                    )
                                })
                                .collect();
                            let k_r = (15.0 * sc).clamp(12.5, 19.0);
                            let deck_max_h = if state.preset_save_prompt.is_some() {
                                156.0 * sc
                            } else {
                                (body_h - 150.0 * sc).max(208.0 * sc)
                            };
                            let total_w = ui.available_width();
                            let graph_w = (total_w * 0.42).clamp(185.0 * sc, 275.0 * sc);
                            let knob_w = (total_w - graph_w - 8.0 * sc).max(200.0 * sc);
                            let knob_box_w =
                                ((k_r * 2.0 + 22.0 * sc).max(58.0 * sc)).round();
                            let knob_gap_x = 3.0 * sc;
                            let per_row = if knob_w + 0.5
                                >= 5.0 * knob_box_w + 4.0 * knob_gap_x
                            {
                                5usize
                            } else if knob_w + 0.5
                                >= 4.0 * knob_box_w + 3.0 * knob_gap_x
                            {
                                4usize
                            } else {
                                3usize
                            };
                            let right_graph_h = if is_studio {
                                (deck_max_h * 0.54).max(84.0 * sc)
                            } else {
                                (deck_max_h - 16.0 * sc).max(110.0 * sc)
                            };
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0 * sc;
                                ui.allocate_ui_with_layout(
                                    Vec2::new(knob_w, deck_max_h),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        egui::ScrollArea::vertical()
                                            .id_salt("lt_sl_knobs")
                                            .max_height(deck_max_h)
                                            .auto_shrink([false, false])
                                            .show(ui, |ui| {
                                                for chunk_idx in
                                                    0..visible_ctrls.len().div_ceil(per_row)
                                                {
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = knob_gap_x;
                                                        for &(ci, c) in &visible_ctrls[(chunk_idx
                                                            * per_row)
                                                            ..((chunk_idx + 1) * per_row)
                                                                .min(visible_ctrls.len())]
                                                        {
                                                            let v = state.params.get_param(c.param);
                                                            let readout =
                                                                crate::synth::format_param(
                                                                    c.param, v,
                                                                );
                                                            let ev = rotary_knob_ex(
                                                                ui,
                                                                ("sl_k", c.param as usize),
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
                                                                sc * 0.80,
                                                                None,
                                                                state.active_control == ci,
                                                            );
                                                            if let Some(next) = ev.value {
                                                                param_edit = Some((c.param, next));
                                                            }
                                                            if is_studio {
                                                                let studio = &state.params.studio;
                                                                for (li, lfo, col) in [
                                                                    (0usize, studio.lfo1, pal.yellow),
                                                                    (1usize, studio.lfo2, pal.lmagenta),
                                                                ] {
                                                                    if lfo.active()
                                                                        && crate::synth::studio_lfo_param_for_target(
                                                                            lfo.target,
                                                                        ) == Some(c.param)
                                                                    {
                                                                        draw_lfo_ring(
                                                                            ui.painter(),
                                                                            ev.center,
                                                                            ev.radius,
                                                                            col,
                                                                            &format!("{}", li + 1),
                                                                            li,
                                                                            pal,
                                                                            sc,
                                                                            false,
                                                                        );
                                                                    }
                                                                }
                                                                if let Some(li) = lfo_armed {
                                                                    if let Some(target) =
                                                                        crate::synth::studio_lfo_target_for_param(
                                                                            c.param,
                                                                        )
                                                                    {
                                                                        let col = if li == 0 {
                                                                            pal.yellow
                                                                        } else {
                                                                            pal.lmagenta
                                                                        };
                                                                        draw_lfo_ring(
                                                                            ui.painter(),
                                                                            ev.center,
                                                                            ev.radius,
                                                                            col,
                                                                            "?",
                                                                            li,
                                                                            pal,
                                                                            sc,
                                                                            ev.hovered,
                                                                        );
                                                                        if ev.clicked {
                                                                            knob_lfo_assign =
                                                                                Some((li, target));
                                                                            lfo_armed = None;
                                                                            ctx.data_mut(|d| {
                                                                                d.insert_temp(
                                                                                    egui::Id::new(
                                                                                        SL_LFO_ASSIGN_KEY,
                                                                                    ),
                                                                                    -1i32,
                                                                                )
                                                                            });
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    });
                                                    ui.add_space(3.0);
                                                }
                                            });
                                    },
                                );
                                // Right-side live DAW-style Envelope & Filter Visualizer + Studio extended controls.
                                ui.allocate_ui_with_layout(
                                    Vec2::new(graph_w, deck_max_h),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        draw_envelope_visualizer(
                                            ui,
                                            &state.params,
                                            model_col,
                                            pal,
                                            sc,
                                            fs,
                                            mono_fs,
                                            right_graph_h,
                                        );
                                        if is_studio {
                                            ui.add_space(4.0);
                                            let mut sp = state.params.studio;
                                            let mut changed = false;
                                            if let Some((li, target)) = knob_lfo_assign.take() {
                                                if li == 0 {
                                                    sp.lfo1.target = target;
                                                    if sp.lfo1.depth == 0 {
                                                        sp.lfo1.depth = 35;
                                                    }
                                                } else {
                                                    sp.lfo2.target = target;
                                                    if sp.lfo2.depth == 0 {
                                                        sp.lfo2.depth = 35;
                                                    }
                                                }
                                                changed = true;
                                            }
                                            egui::Frame::none()
                                                .fill(pal.scope_bg)
                                                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                                                .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                                                .show(ui, |ui| {
                                                    egui::ScrollArea::vertical()
                                                        .id_salt("lt_sl_studio_ext")
                                                        .max_height(
                                                            (deck_max_h
                                                                - right_graph_h
                                                                - 12.0 * sc)
                                                                .max(58.0 * sc),
                                                        )
                                                        .auto_shrink([false, false])
                                                        .show(ui, |ui| {
                                                            ui.spacing_mut().item_spacing.y = 1.0;
                                                            ui.spacing_mut().interact_size.y =
                                                                (14.0 * sc).max(12.0);
                                                            let lf_sz =
                                                                (mono_fs - 1.5).max(7.4);
                                                            let btn_fs =
                                                                (lf_sz - 0.6).max(6.8);
                                                            for li in 0..2usize {
                                                                let mut lfo = if li == 0 {
                                                                    sp.lfo1
                                                                } else {
                                                                    sp.lfo2
                                                                };
                                                                let col = if li == 0 {
                                                                    pal.yellow
                                                                } else {
                                                                    pal.lmagenta
                                                                };
                                                                ui.horizontal(|ui| {
                                                                    ui.spacing_mut().item_spacing.x =
                                                                        1.5 * sc;
                                                                    ui.spacing_mut()
                                                                        .slider_width =
                                                                        (30.0 * sc).max(22.0);
                                                                    ui.label(
                                                                        egui::RichText::new(format!(
                                                                            "LFO{}",
                                                                            li + 1
                                                                        ))
                                                                        .font(font_mono(lf_sz))
                                                                        .color(if lfo.active() {
                                                                            col
                                                                        } else {
                                                                            pal.lgray
                                                                        }),
                                                                    )
                                                                    .on_hover_text(format!(
                                                                        "LFO {}: {:.2} Hz, depth {}%",
                                                                        li + 1,
                                                                        crate::studio_synth::lfo_rate_hz(
                                                                            lfo.rate
                                                                        ),
                                                                        lfo.depth
                                                                    ));
                                                                    if bevel_button(
                                                                        ui,
                                                                        crate::studio_synth::lfo_wave_short(
                                                                            lfo.waveform,
                                                                        ),
                                                                        pal,
                                                                        false,
                                                                        Some(col),
                                                                        None,
                                                                        Vec2::new(
                                                                            30.0 * sc,
                                                                            14.0 * sc,
                                                                        ),
                                                                        btn_fs,
                                                                    )
                                                                    .on_hover_text(
                                                                        "Cycle LFO waveform (sine, triangle, saw up/down, square, random)",
                                                                    )
                                                                    .clicked()
                                                                    {
                                                                        lfo.waveform =
                                                                            (lfo.waveform + 1) % 6;
                                                                        changed = true;
                                                                    }
                                                                    if bevel_button(
                                                                        ui,
                                                                        crate::studio_synth::lfo_target_short(
                                                                            lfo.target,
                                                                        ),
                                                                        pal,
                                                                        false,
                                                                        Some(if lfo.target == 0 {
                                                                            pal.lgray
                                                                        } else {
                                                                            col
                                                                        }),
                                                                        None,
                                                                        Vec2::new(
                                                                            30.0 * sc,
                                                                            14.0 * sc,
                                                                        ),
                                                                        btn_fs,
                                                                    )
                                                                    .on_hover_text(
                                                                        "Cycle LFO destination (cutoff, pitch, filter/env, oscillators, level, unison, pan, ...)",
                                                                    )
                                                                    .clicked()
                                                                    {
                                                                        lfo.target =
                                                                            (lfo.target + 1) % 30;
                                                                        changed = true;
                                                                    }
                                                                    let armed_here =
                                                                        lfo_armed == Some(li);
                                                                    let link = bevel_button(
                                                                        ui,
                                                                        if armed_here {
                                                                            "PICK"
                                                                        } else {
                                                                            "LNK"
                                                                        },
                                                                        pal,
                                                                        armed_here,
                                                                        Some(if armed_here {
                                                                            pal.yellow
                                                                        } else {
                                                                            pal.lgray
                                                                        }),
                                                                        None,
                                                                        Vec2::new(
                                                                            30.0 * sc,
                                                                            14.0 * sc,
                                                                        ),
                                                                        btn_fs,
                                                                    )
                                                                    .on_hover_text(
                                                                        "Click LNK, then click a Studio knob to assign this LFO",
                                                                    );
                                                                    if link.clicked() {
                                                                        if armed_here {
                                                                            lfo_armed = None;
                                                                            ctx.data_mut(|d| {
                                                                                d.insert_temp(
                                                                                    egui::Id::new(
                                                                                        SL_LFO_ASSIGN_KEY,
                                                                                    ),
                                                                                    -1i32,
                                                                                )
                                                                            });
                                                                        } else {
                                                                            lfo_armed = Some(li);
                                                                            ctx.data_mut(|d| {
                                                                                d.insert_temp(
                                                                                    egui::Id::new(
                                                                                        SL_LFO_ASSIGN_KEY,
                                                                                    ),
                                                                                    li as i32,
                                                                                )
                                                                            });
                                                                        }
                                                                    }
                                                                    let mut rv = lfo.rate as i32;
                                                                    if ui
                                                                        .add_sized(
                                                                            Vec2::new(
                                                                                30.0 * sc,
                                                                                13.0 * sc,
                                                                            ),
                                                                            egui::Slider::new(
                                                                                &mut rv,
                                                                                0..=100,
                                                                            )
                                                                            .show_value(false),
                                                                        )
                                                                        .on_hover_text(format!(
                                                                            "Rate: {:.2} Hz",
                                                                            crate::studio_synth::lfo_rate_hz(
                                                                                rv as u8
                                                                            )
                                                                        ))
                                                                        .changed()
                                                                    {
                                                                        lfo.rate = rv as u8;
                                                                        changed = true;
                                                                    }
                                                                    ui.label(
                                                                        egui::RichText::new(format!(
                                                                            "{:.1}",
                                                                            crate::studio_synth::lfo_rate_hz(
                                                                                lfo.rate
                                                                            )
                                                                        ))
                                                                        .font(font_mono(
                                                                            (lf_sz - 0.5).max(6.6),
                                                                        ))
                                                                        .color(col),
                                                                    )
                                                                    .on_hover_text(format!(
                                                                        "LFO {} rate: {:.2} Hz",
                                                                        li + 1,
                                                                        crate::studio_synth::lfo_rate_hz(
                                                                            lfo.rate
                                                                        )
                                                                    ));
                                                                    let mut dv = lfo.depth as i32;
                                                                    if ui
                                                                        .add_sized(
                                                                            Vec2::new(
                                                                                30.0 * sc,
                                                                                13.0 * sc,
                                                                            ),
                                                                            egui::Slider::new(
                                                                                &mut dv,
                                                                                0..=100,
                                                                            )
                                                                            .show_value(false),
                                                                        )
                                                                        .on_hover_text(format!(
                                                                            "Depth: {}%",
                                                                            dv
                                                                        ))
                                                                        .changed()
                                                                    {
                                                                        lfo.depth = dv as u8;
                                                                        changed = true;
                                                                    }
                                                                    ui.label(
                                                                        egui::RichText::new(format!(
                                                                            "{:>2}",
                                                                            lfo.depth
                                                                        ))
                                                                        .font(font_mono(
                                                                            (lf_sz - 0.5).max(6.6),
                                                                        ))
                                                                        .color(col),
                                                                    )
                                                                    .on_hover_text(format!(
                                                                        "LFO {} depth: {}%",
                                                                        li + 1,
                                                                        lfo.depth
                                                                    ));
                                                                });
                                                                if li == 0 {
                                                                    sp.lfo1 = lfo;
                                                                } else {
                                                                    sp.lfo2 = lfo;
                                                                }
                                                            }
                                                            macro_rules! mini_u8 {
                                                                ($cell:expr, $lbl:literal, $field:ident) => {
                                                                    $cell.horizontal(|ui| {
                                                                        ui.spacing_mut()
                                                                            .item_spacing.x =
                                                                            1.5 * sc;
                                                                        ui.add_sized(
                                                                            Vec2::new(
                                                                                32.0 * sc,
                                                                                13.0 * sc,
                                                                            ),
                                                                            egui::Label::new(
                                                                                egui::RichText::new(
                                                                                    $lbl,
                                                                                )
                                                                                .font(font_mono(
                                                                                    mono_fs - 1.2,
                                                                                ))
                                                                                .color(pal.lgray),
                                                                            ),
                                                                        );
                                                                        let mut v =
                                                                            sp.$field as i32;
                                                                        let s = ui.add(
                                                                            egui::Slider::new(
                                                                                &mut v,
                                                                                0..=100,
                                                                            )
                                                                            .show_value(false),
                                                                        );
                                                                        if s.changed() {
                                                                            sp.$field = v as u8;
                                                                            changed = true;
                                                                        }
                                                                        ui.label(
                                                                            egui::RichText::new(
                                                                                format!("{v}%"),
                                                                            )
                                                                            .font(font_mono(
                                                                                mono_fs - 1.3,
                                                                            ))
                                                                            .color(pal.lcyan),
                                                                        );
                                                                    });
                                                                };
                                                            }
                                                            ui.columns(2, |cols| {
                                                                for c in cols.iter_mut() {
                                                                    c.spacing_mut()
                                                                        .item_spacing.y = 1.0;
                                                                    c.spacing_mut()
                                                                        .slider_width =
                                                                        (34.0 * sc).max(24.0);
                                                                }
                                                                mini_u8!(
                                                                    cols[0],
                                                                    "F-ATK",
                                                                    filt_attack
                                                                );
                                                                mini_u8!(
                                                                    cols[1],
                                                                    "A-DEC",
                                                                    amp_decay
                                                                );
                                                                mini_u8!(
                                                                    cols[0],
                                                                    "F-SUS",
                                                                    filt_sustain
                                                                );
                                                                mini_u8!(
                                                                    cols[1],
                                                                    "A-SUS",
                                                                    amp_sustain
                                                                );
                                                                mini_u8!(
                                                                    cols[0],
                                                                    "F-REL",
                                                                    filt_release
                                                                );
                                                                mini_u8!(
                                                                    cols[1],
                                                                    "GLIDE",
                                                                    glide
                                                                );
                                                                mini_u8!(
                                                                    cols[0],
                                                                    "KEYTRK",
                                                                    key_track
                                                                );
                                                                cols[1].horizontal(|ui| {
                                                                    ui.spacing_mut().item_spacing.x =
                                                                        1.5 * sc;
                                                                    ui.label(
                                                                        egui::RichText::new("O1")
                                                                            .font(font_mono(
                                                                                mono_fs - 1.2,
                                                                            ))
                                                                            .color(pal.lblue),
                                                                    );
                                                                    if bevel_button(
                                                                        ui,
                                                                        &format!(
                                                                            "{:+}",
                                                                            sp.osc1_octave
                                                                        ),
                                                                        pal,
                                                                        false,
                                                                        Some(pal.yellow),
                                                                        None,
                                                                        Vec2::new(
                                                                            20.0 * sc,
                                                                            14.0 * sc,
                                                                        ),
                                                                        btn_fs,
                                                                    )
                                                                    .on_hover_text("Osc 1 octave")
                                                                    .clicked()
                                                                    {
                                                                        sp.osc1_octave =
                                                                            if sp.osc1_octave >= 2 {
                                                                                -2
                                                                            } else {
                                                                                sp.osc1_octave + 1
                                                                            };
                                                                        changed = true;
                                                                    }
                                                                    ui.label(
                                                                        egui::RichText::new("O2")
                                                                            .font(font_mono(
                                                                                mono_fs - 1.2,
                                                                            ))
                                                                            .color(pal.lblue),
                                                                    );
                                                                    if bevel_button(
                                                                        ui,
                                                                        &format!(
                                                                            "{:+}",
                                                                            sp.osc2_octave
                                                                        ),
                                                                        pal,
                                                                        false,
                                                                        Some(pal.yellow),
                                                                        None,
                                                                        Vec2::new(
                                                                            20.0 * sc,
                                                                            14.0 * sc,
                                                                        ),
                                                                        btn_fs,
                                                                    )
                                                                    .on_hover_text("Osc 2 octave")
                                                                    .clicked()
                                                                    {
                                                                        sp.osc2_octave =
                                                                            if sp.osc2_octave >= 2 {
                                                                                -2
                                                                            } else {
                                                                                sp.osc2_octave + 1
                                                                            };
                                                                        changed = true;
                                                                    }
                                                                });
                                                            });
                                                        });
                                                });
                                            if changed {
                                                studio_extra_edit = Some(sp.clamped());
                                            }
                                        }
                                    },
                                );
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

    if let Some(patch) = studio_extra_edit {
        if let Some(Dialog::SoundLab(st)) = app.dialog.as_mut() {
            st.params.studio = patch;
            st.refresh_preview();
        }
        app.lock().update_studio_preview_patch(patch);
        return true;
    }
    if let Some((param, next)) = param_edit {
        let (acid_patch, studio_patch) = if let Some(Dialog::SoundLab(st)) = app.dialog.as_mut() {
            st.params.set_param(param, next);
            st.refresh_preview();
            (
                (st.params.model == SoundModel::Acid).then_some(st.params.acid),
                (st.params.model == SoundModel::Studio).then_some(st.params.studio),
            )
        } else {
            (None, None)
        };
        if let Some(patch) = acid_patch {
            app.lock().update_acid_preview_patch(patch);
        } else if let Some(patch) = studio_patch {
            app.lock().update_studio_preview_patch(patch);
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
        ctx.data_mut(|d| d.remove_temp::<i32>(egui::Id::new(SL_LFO_ASSIGN_KEY)));
        *act = Some(Action::SoundLabCancel);
    }
    false
}

/// Triangle-strip mesh filling the area between a curve and a baseline.
///
/// Unlike `Shape::convex_polygon`, this handles non-convex waveforms and
/// envelopes without folded/overlapping triangles stacking translucent alpha.
fn curve_fill_mesh(pts: &[Pos2], baseline_y: f32, color: Color32) -> egui::epaint::Mesh {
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

/// Draw a colored modulation ring and LFO index badge around a Studio knob.
#[allow(clippy::too_many_arguments)]
fn draw_lfo_ring(
    p: &egui::Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
    label: &str,
    lane: usize,
    pal: &Palette,
    sc: f32,
    pick_hover: bool,
) {
    let ring_r = radius + (8.0 + lane as f32 * 2.4) * sc;
    p.circle_stroke(
        center,
        ring_r,
        Stroke::new(if pick_hover { 2.0 } else { 1.25_f32 }, color),
    );
    let br = Rect::from_center_size(
        center + Vec2::new(-ring_r * 0.72, -ring_r * 0.72),
        Vec2::splat((10.0 * sc).max(8.0)),
    );
    p.rect_filled(
        br,
        0.0,
        mix(pal.scope_bg, color, if pick_hover { 0.55 } else { 0.25 }),
    );
    p.rect_stroke(br, 0.0, Stroke::new(1.0_f32, color));
    p.text(
        br.center(),
        Align2::CENTER_CENTER,
        label,
        font_mono((7.0 * sc).clamp(6.5, 8.5)),
        if pick_hover { pal.white } else { color },
    );
}

/// Live DAW-style envelope & filter response visualizer shown next to the Sound Lab knobs.
#[allow(clippy::too_many_arguments)]
fn draw_envelope_visualizer(
    ui: &mut egui::Ui,
    params: &crate::synth::SoundParams,
    accent: Color32,
    pal: &Palette,
    sc: f32,
    _fs: f32,
    mono_fs: f32,
    height: f32,
) {
    let title = match params.model {
        SoundModel::Synth if params.looped => "WAVEFORM + SUB HARMONICS",
        SoundModel::Synth => "AMP & PITCH ENVELOPE",
        SoundModel::Drum => "PITCH / BODY / NOISE",
        SoundModel::Fx => "FILTER & LEVEL SWEEP",
        SoundModel::Sid => "SID ADSR + FILTER",
        SoundModel::Acid => "LOOM3 FILTER & AMP",
        SoundModel::Studio => "ADSR + SVF FILTER",
    };
    egui::Frame::none()
        .fill(pal.scope_bg)
        .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
        .inner_margin(egui::Margin::symmetric(6.0, 4.0))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(title)
                    .font(font_mono((mono_fs - 1.2).max(7.5)))
                    .color(accent),
            );
            ui.add_space(2.0);
            let h = (height - 20.0 * sc).max(52.0 * sc);
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 0.0, mix(pal.black, pal.scope_bg, 0.4));
            // Subtle DAW grid lines.
            let grid_st = Stroke::new(0.6_f32, mix(pal.panel_line_dim, pal.black, 0.45));
            for i in 1..4 {
                let fx = rect.min.x + rect.width() * (i as f32 / 4.0);
                let fy = rect.min.y + rect.height() * (i as f32 / 4.0);
                p.line_segment(
                    [Pos2::new(fx, rect.min.y), Pos2::new(fx, rect.max.y)],
                    grid_st,
                );
                p.line_segment(
                    [Pos2::new(rect.min.x, fy), Pos2::new(rect.max.x, fy)],
                    grid_st,
                );
            }
            let inner = rect.shrink2(Vec2::new(4.0, 4.0));
            let pt = |x: f32, y: f32| {
                Pos2::new(
                    inner.min.x + x.clamp(0.0, 1.0) * inner.width(),
                    inner.max.y - y.clamp(0.0, 1.0) * inner.height(),
                )
            };
            let draw_curve = |pts: &[Pos2], col: Color32, fill_alpha: u8| {
                if pts.len() < 2 {
                    return;
                }
                if fill_alpha > 0 {
                    let fc = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), fill_alpha);
                    let mesh = curve_fill_mesh(pts, inner.max.y, fc);
                    if !mesh.indices.is_empty() {
                        p.add(egui::Shape::mesh(mesh));
                    }
                }
                p.add(egui::Shape::line(pts.to_vec(), Stroke::new(1.8_f32, col)));
            };

            let n = 48usize;
            match params.model {
                SoundModel::Synth if params.looped => {
                    // Match `synth_looped_hd`: two main cycles plus one full
                    // sub-octave cycle, band-limited harmonics included.
                    let loop_n = n * 2;
                    let mut raw = Vec::with_capacity(loop_n + 1);
                    for i in 0..=loop_n {
                        let t = i as f32 / loop_n as f32;
                        let phase = t * std::f32::consts::TAU * 2.0;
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
                    let mut pts = Vec::with_capacity(loop_n + 1);
                    for (i, &v) in raw.iter().enumerate() {
                        let t = i as f32 / loop_n as f32;
                        pts.push(pt(t, 0.5 + (v / peak * 0.42).clamp(-0.46, 0.46)));
                    }
                    draw_curve(&pts, accent, 32);
                }
                SoundModel::Synth => {
                    let ms = params.synth_length_ms.max(40) as f32;
                    let atk = (params.attack_ms as f32 / ms).clamp(0.0, 0.85);
                    let dec = params.decay_pct as f32 / 100.0;
                    let mut amp = Vec::with_capacity(n + 1);
                    let mut pit = Vec::with_capacity(n + 1);
                    let pt_ms = params.pitch_time_ms.max(1) as f32;
                    for i in 0..=n {
                        let t = i as f32 / n as f32;
                        let a = if atk <= 0.001 {
                            1.0
                        } else {
                            (t / atk).min(1.0)
                        };
                        let d = (1.0 - dec * t).max(0.0);
                        amp.push(pt(t, a * d));
                        let k = (-(t * ms) / pt_ms).exp();
                        let st = params.pitch_end as f32
                            + (params.pitch_start as f32 - params.pitch_end as f32) * k;
                        pit.push(pt(t, 0.5 + (st / 48.0).clamp(-0.48, 0.48)));
                    }
                    draw_curve(&pit, pal.yellow, 0);
                    draw_curve(&amp, accent, 42);
                }
                SoundModel::Drum => {
                    let ms = params.drum_length_ms.max(30) as f32;
                    let bd = params.drum_body_decay.max(1) as f32;
                    let nd = params.noise_decay.max(1) as f32;
                    let pd = params.drum_pitch_decay.max(1) as f32;
                    let mut body = Vec::with_capacity(n + 1);
                    let mut noise = Vec::with_capacity(n + 1);
                    let mut pitch = Vec::with_capacity(n + 1);
                    let nm = (params.noise_mix as f32 / 100.0).clamp(0.0, 1.0);
                    for i in 0..=n {
                        let t = i as f32 / n as f32;
                        let tm = t * ms;
                        body.push(pt(t, (-tm / bd).exp()));
                        noise.push(pt(t, (-tm / nd).exp() * nm));
                        pitch.push(pt(t, (-tm / pd).exp() * 0.9 + 0.05));
                    }
                    draw_curve(&noise, pal.lmagenta, 22);
                    draw_curve(&pitch, pal.yellow, 0);
                    draw_curve(&body, accent, 42);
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
                        let atk = (t / 0.03).min(1.0);
                        env.push(pt(t, e * atk));
                        let motion = if rising { t } else { 1.0 - t };
                        flt.push(pt(t, 0.1 + 0.85 * fo * motion));
                    }
                    draw_curve(&flt, pal.yellow, 0);
                    draw_curve(&env, accent, 42);
                }
                SoundModel::Sid => {
                    let a = (params.sid.attack as f32 / 15.0) * 0.25 + 0.02;
                    let d = (params.sid.decay as f32 / 15.0) * 0.25 + 0.04;
                    let s = params.sid.sustain as f32 / 15.0;
                    let r = (params.sid.release as f32 / 15.0) * 0.22 + 0.04;
                    let hold = (1.0 - (a + d + r)).max(0.12);
                    let env = [
                        pt(0.0, 0.0),
                        pt(a, 1.0),
                        pt(a + d, s),
                        pt(a + d + hold, s),
                        pt(1.0, 0.0),
                    ];
                    let cut = params.sid.cutoff as f32 / 2047.0;
                    let res = params.sid.resonance as f32 / 15.0;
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
                    draw_curve(&fr, pal.yellow, 0);
                    draw_curve(&env, accent, 42);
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
                    draw_curve(&resp, pal.yellow, 0);
                    draw_curve(&fenv, accent, 42);
                }
                SoundModel::Studio => {
                    let st = &params.studio;
                    // Draw real multimode filter response + Amp ADSR overlay.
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
                    let s = st.amp_sustain as f32 / 100.0;
                    let r = (st.amp_release as f32 / 100.0) * 0.22 + 0.04;
                    let hold = (1.0 - (a + d + r)).max(0.14);
                    let env = [
                        pt(0.0, 0.0),
                        pt(a, 0.92),
                        pt(a + d, s * 0.92),
                        pt(a + d + hold, s * 0.92),
                        pt(1.0, 0.0),
                    ];
                    draw_curve(&env, accent, 30);
                    draw_curve(&resp, pal.yellow, 0);
                }
            }
            p.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
        });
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
        for tri in mesh.indices.chunks_exact(3) {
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
