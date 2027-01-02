//! Master FX rack modal with vector rotary knobs and batched drag undo.

use std::sync::Arc;

use egui::{Color32, Stroke, Vec2};

use crate::engine::Engine;
use crate::master_fx::{master_fx_presets, synced_delay_ms, DELAY_DIV_LABELS};
use crate::model::{MasterFx, MidiTarget, Module, MASTER_FX_KNOB_NAMES};
use crate::ui::app::{Action, App};
use crate::ui::shared::{master_fx_knob_value, set_master_fx_knob_value, MASTER_FX_KNOBS};
use crate::ui_gpu::theme::{font_mono, font_ui, font_ui_bold, mapped, mix, Palette};
use crate::ui_gpu::widgets::{bevel_button, rotary_knob_ex};

use super::show_modal_frame;

const MFX_DRAG_BEFORE_ID: &str = "lt_mfx_drag_before";

fn mfx_knob_readout(fx: &MasterFx, idx: usize) -> (i32, i32, i32, String) {
    let def = &MASTER_FX_KNOBS[idx];
    if idx == 4 && fx.delay_sync {
        let div = (fx.delay_div as usize).min(DELAY_DIV_LABELS.len().saturating_sub(1));
        return (
            0,
            (DELAY_DIV_LABELS.len() - 1) as i32,
            div as i32,
            DELAY_DIV_LABELS[div].to_string(),
        );
    }
    let val = master_fx_knob_value(fx, idx);
    let txt = match idx {
        1 => format!("{val}-bit"),
        2 => format!("{val}x"),
        4 => format!("{val}ms"),
        10 => format!("{val}ms"),
        _ => format!("{val}%"),
    };
    (def.min, def.max, val, txt)
}

pub(super) fn draw_master_fx(
    ctx: &egui::Context,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let mono_fs = (9.5 * sc).clamp(8.5, 11.5);
    let bh = (21.0 * sc).round();
    let fx = eng.module.master_fx.clone();
    let presets = master_fx_presets();
    let selected = app.master_fx_selected.min(11);
    let mut knob_edit: Option<(usize, i32, bool, bool, bool)> = None;
    let mut knob_select: Option<usize> = None;

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_mfx",
        "MASTER FX RACK",
        Vec2::new(740.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            // Top toggle bar + BPM readout.
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(5.0, 3.0);
                if bevel_button(
                    ui,
                    if fx.enabled { "FX: ON" } else { "FX: OFF" },
                    pal,
                    fx.enabled,
                    Some(if fx.enabled {
                        mapped(app.theme, 0xFF8833)
                    } else {
                        pal.lgray
                    }),
                    None,
                    Vec2::new(78.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::MasterFxToggle);
                }
                ui.label(
                    egui::RichText::new(format!("BPM {}", eng.bpm))
                        .font(font_mono(fs))
                        .color(pal.lcyan),
                );
                ui.add_space(6.0);
                for (i, lbl, on) in [
                    (0usize, "DRIVE/CRUSH", fx.drive_on),
                    (1, "DELAY", fx.delay_on),
                    (2, "REVERB", fx.reverb_on),
                ] {
                    if bevel_button(
                        ui,
                        &format!("{lbl}: {}", if on { "ON" } else { "OFF" }),
                        pal,
                        on,
                        Some(if fx.enabled && on {
                            pal.lcyan
                        } else {
                            pal.dgray
                        }),
                        None,
                        Vec2::new(0.0, bh),
                        fs - 0.8,
                    )
                    .clicked()
                    {
                        *act = Some(Action::MasterFxStageToggle(i));
                    }
                }
                if bevel_button(
                    ui,
                    if fx.delay_sync { "SYNC" } else { "FREE" },
                    pal,
                    fx.delay_sync,
                    Some(if fx.delay_sync { pal.lcyan } else { pal.lgray }),
                    None,
                    Vec2::new(58.0 * sc, bh),
                    fs - 0.8,
                )
                .clicked()
                {
                    *act = Some(Action::MasterFxDelaySyncToggle);
                }
                if fx.delay_sync {
                    let ms =
                        synced_delay_ms(fx.delay_div, eng.bpm.clamp(32, 255) as u16).round() as i32;
                    ui.label(
                        egui::RichText::new(format!("~{ms} ms"))
                            .font(font_mono(mono_fs))
                            .color(pal.dgray),
                    );
                }
            });

            // Preset strip with active highlight.
            ui.add_space(4.0);
            egui::Frame::none()
                .fill(mix(pal.scope_bg, pal.panel_bg, 0.3))
                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("PRESETS")
                                .font(font_ui_bold(fs - 1.0))
                                .color(pal.lblue),
                        );
                        for (idx, (name, pfx)) in presets.iter().enumerate() {
                            let active = &fx == pfx;
                            if bevel_button(
                                ui,
                                name,
                                pal,
                                active,
                                Some(if active { pal.yellow } else { pal.lgray }),
                                None,
                                Vec2::new(0.0, bh - 2.0),
                                fs - 1.0,
                            )
                            .clicked()
                            {
                                *act = Some(Action::MasterFxPreset(idx));
                            }
                        }
                    });
                });
            ui.add_space(6.0);

            // Three side-by-side hardware FX module cards with 2x2 rotary knobs.
            let sections: [(usize, &str, std::ops::Range<usize>, Color32, bool); 3] = [
                (
                    0,
                    "DRIVE / CRUSH",
                    0..4,
                    mapped(app.theme, 0xFF8833),
                    fx.drive_on,
                ),
                (1, "PING-PONG DELAY", 4..8, pal.lcyan, fx.delay_on),
                (2, "STEREO REVERB", 8..12, pal.lmagenta, fx.reverb_on),
            ];
            let k_radius = (18.0 * sc).clamp(14.0, 23.0);
            let gap = 8.0 * sc;
            let mod_w = ((ui.available_width() - gap * 2.0) / 3.0).floor();
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (mi, title, range, accent, stage_on) in sections {
                    let active_stage = fx.enabled && stage_on;
                    let border = if active_stage {
                        accent
                    } else {
                        pal.panel_line_dim
                    };
                    let knob_col = if active_stage { accent } else { pal.dgray };
                    egui::Frame::none()
                        .fill(mix(pal.scope_bg, pal.panel_bg, 0.25))
                        .stroke(Stroke::new(1.0_f32, border))
                        .inner_margin(egui::Margin::same(6.0))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width((mod_w - 14.0).max(160.0));
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(title)
                                            .font(font_ui_bold(fs - 0.5))
                                            .color(if stage_on { accent } else { pal.dgray }),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if bevel_button(
                                                ui,
                                                if stage_on { "ON" } else { "OFF" },
                                                pal,
                                                stage_on,
                                                Some(if stage_on { accent } else { pal.lgray }),
                                                None,
                                                Vec2::new(36.0 * sc, (16.0 * sc).round()),
                                                fs - 1.2,
                                            )
                                            .clicked()
                                            {
                                                *act = Some(Action::MasterFxStageToggle(mi));
                                            }
                                        },
                                    );
                                });
                                ui.separator();
                                let start = range.start;
                                for row in 0..2 {
                                    ui.horizontal(|ui| {
                                        for col in 0..2 {
                                            let idx = start + row * 2 + col;
                                            let def = &MASTER_FX_KNOBS[idx];
                                            let (min_v, max_v, val, readout) =
                                                mfx_knob_readout(&fx, idx);
                                            let ev = rotary_knob_ex(
                                                ui,
                                                ("mfx_knob", idx),
                                                def.label,
                                                &readout,
                                                val,
                                                min_v,
                                                max_v,
                                                knob_col,
                                                k_radius,
                                                pal,
                                                sc * 0.85,
                                                None,
                                                idx == selected,
                                            );
                                            if ev.clicked || ev.drag_started {
                                                knob_select = Some(idx);
                                            }
                                            if ev.value.is_some()
                                                || ev.drag_started
                                                || ev.drag_stopped
                                            {
                                                knob_edit = Some((
                                                    idx,
                                                    ev.value.unwrap_or(val),
                                                    ev.drag_started,
                                                    ev.drag_stopped,
                                                    ev.wheel_changed,
                                                ));
                                            }
                                            ui.add_space(6.0 * sc);
                                        }
                                    });
                                }
                            });
                        });
                }
            });

            // Selected knob + MIDI learn status readout.
            let target = MidiTarget::MasterFx(selected as u8);
            let name = MASTER_FX_KNOB_NAMES[selected];
            let (sel_line, sel_col) = if app.midi_learn == Some(target) {
                (
                    format!("{name}: move a MIDI controller to learn (Esc cancels)"),
                    pal.yellow,
                )
            } else if let Some(m) = eng.module.midi_map.iter().find(|m| m.target == target) {
                (
                    format!(
                        "SEL {name}  MIDI: CH{} CC{}  [U] clear  [L] relearn",
                        m.channel + 1,
                        m.controller
                    ),
                    pal.lgreen,
                )
            } else {
                (
                    format!("SEL {name}  MIDI: unbound  [L] learn  [U] clear"),
                    mix(pal.lblue, pal.lgray, 0.35),
                )
            };
            ui.add_space(6.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(sel_line)
                        .font(font_mono(mono_fs))
                        .color(sel_col),
                );
            });

            ui.add_space(4.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(
                        "Drag/wheel knobs  B bypass  1-3 stages  S sync  [ ] preset  L/R select",
                    )
                    .font(font_ui(fs - 1.3))
                    .color(mix(pal.lblue, pal.lgray, 0.35)),
                );
                if bevel_button(
                    ui,
                    "LEARN [L]",
                    pal,
                    app.midi_learn == Some(target),
                    Some(pal.lcyan),
                    None,
                    Vec2::new(76.0 * sc, bh),
                    fs - 1.0,
                )
                .clicked()
                {
                    *act = Some(Action::MasterFxLearnMidi);
                }
                if bevel_button(
                    ui,
                    "CLEAR [U]",
                    pal,
                    false,
                    Some(pal.lred),
                    None,
                    Vec2::new(76.0 * sc, bh),
                    fs - 1.0,
                )
                .clicked()
                {
                    *act = Some(Action::MasterFxClearMidi);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CLOSE [Esc]",
                        pal,
                        true,
                        Some(pal.yellow),
                        None,
                        Vec2::new(92.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::MasterFxClose);
                    }
                });
            });
        },
    );

    let mut dirty = false;
    if let Some(idx) = knob_select {
        app.execute_action(Action::MasterFxSelectKnob(idx));
        dirty = true;
    }
    if let Some((idx, val, drag_started, drag_stopped, wheel_changed)) = knob_edit {
        let key = egui::Id::new(MFX_DRAG_BEFORE_ID);
        if drag_started {
            ctx.data_mut(|d| d.insert_temp(key, (std::sync::Arc::new(eng.module.clone()), false)));
        }
        let prev_val = if idx == 4 && eng.module.master_fx.delay_sync {
            eng.module.master_fx.delay_div as i32
        } else {
            master_fx_knob_value(&eng.module.master_fx, idx)
        };
        if val != prev_val {
            let before_for_wheel =
                (wheel_changed && !drag_started && !drag_stopped).then(|| eng.module.clone());
            let arc = Arc::clone(&app.engine);
            let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
            if idx == 4 && e.module.master_fx.delay_sync {
                e.module.master_fx.delay_div =
                    val.clamp(0, (DELAY_DIV_LABELS.len() - 1) as i32) as u8;
            } else {
                set_master_fx_knob_value(&mut e.module.master_fx, idx, val);
            }
            e.module.modified = true;
            drop(e);
            if let Some(before) = before_for_wheel {
                app.record_module_undo_labeled(before, "master FX knob");
            } else {
                ctx.data_mut(|d| {
                    if let Some((before, _)) = d.get_temp::<(std::sync::Arc<Module>, bool)>(key) {
                        d.insert_temp(key, (before, true));
                    }
                });
            }
            dirty = true;
        }
        if drag_stopped {
            if let Some((before, changed)) =
                ctx.data_mut(|d| d.remove_temp::<(std::sync::Arc<Module>, bool)>(key))
            {
                if changed {
                    app.record_module_undo_labeled((*before).clone(), "master FX knob");
                    dirty = true;
                }
            }
        }
    }
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::MasterFxClose);
    }
    dirty
}
