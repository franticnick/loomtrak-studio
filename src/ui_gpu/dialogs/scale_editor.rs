//! Custom scale editor modal with preset copying and 12-note pad grid.

use std::sync::Arc;

use egui::{Align2, Pos2, Sense, Stroke, Vec2};

use crate::engine::Engine;
use crate::model::{JAM_ROOT_NAMES, JAM_SCALES, MAX_CUSTOM_SCALES, MAX_SCALE_NAME_CHARS};
use crate::ui::app::{Action, App, Dialog, ScaleEditorState};
use crate::ui_gpu::theme::{font_mono, font_ui, font_ui_bold, mix, Palette};
use crate::ui_gpu::widgets::bevel_button;

use super::{show_modal_frame, sibling_pair_heights, store_sibling_pair_heights};

pub(super) fn draw_scale_editor(
    ctx: &egui::Context,
    app: &mut App,
    eng: &Engine,
    state: &ScaleEditorState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let mono_fs = (9.5 * sc).clamp(8.5, 11.5);
    let bh = (20.0 * sc).round();
    let m = &eng.module;
    let root_pc = m.scale_root_pc();
    let root_name = JAM_ROOT_NAMES[root_pc as usize];
    let selected_cs = state.selected.and_then(|i| m.custom_scales.get(i));
    let mut name_edit: Option<(usize, String)> = None;
    let mut stop_editing_name = false;

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_scale",
        "CUSTOM SCALE EDITOR",
        Vec2::new(660.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            let panel_h = (268.0 * sc).round();
            let lw = (210.0 * sc).round();
            let scale_prev_h = sibling_pair_heights(ctx, "lt_scale_pair_h");
            let mut scale_l_h = 0.0_f32;
            let mut scale_r_h = 0.0_f32;
            ui.horizontal_top(|ui| {
                // Left column: custom scale list with active `*` marker & note count.
                egui::Frame::NONE
                    .fill(pal.scope_bg)
                    .stroke(Stroke::new(1.0_f32, pal.panel_line))
                    .inner_margin(egui::Margin::same(5))
                    .show(ui, |ui| {
                        ui.set_min_height((scale_prev_h.1 - 10.0).max(0.0));
                        let inner_h = ui
                            .vertical(|ui| {
                                ui.set_width(lw - 10.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "CUSTOM ({}/{})",
                                        m.custom_scales.len(),
                                        MAX_CUSTOM_SCALES
                                    ))
                                    .font(font_ui_bold(fs - 0.5))
                                    .color(pal.lblue),
                                );
                                egui::ScrollArea::vertical()
                                    .id_salt("lt_scale_list")
                                    .max_height(panel_h - 56.0 * sc)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        if m.custom_scales.is_empty() {
                                            ui.add_space(10.0);
                                            ui.label(
                                                egui::RichText::new("No custom scales yet.")
                                                    .font(font_ui(fs - 0.6))
                                                    .color(pal.dgray),
                                            );
                                            ui.label(
                                                egui::RichText::new("Click + NEW below to")
                                                    .font(font_ui(fs - 0.8))
                                                    .color(pal.dgray),
                                            );
                                            ui.label(
                                                egui::RichText::new("build your first one!")
                                                    .font(font_ui(fs - 0.8))
                                                    .color(pal.dgray),
                                            );
                                        }
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        for (i, cs) in m.custom_scales.iter().enumerate() {
                                            let sel = state.selected == Some(i);
                                            let is_active = m.scale_idx() == JAM_SCALES.len() + i;
                                            let lbl = format!(
                                                "{}{:<12} {:>2}n",
                                                if is_active { "*" } else { " " },
                                                cs.name,
                                                cs.note_count()
                                            );
                                            let fg = if sel {
                                                pal.yellow
                                            } else if is_active {
                                                pal.lcyan
                                            } else {
                                                pal.lgray
                                            };
                                            if bevel_button(
                                                ui,
                                                &lbl,
                                                pal,
                                                sel,
                                                Some(fg),
                                                None,
                                                Vec2::new(ui.available_width() - 4.0, bh - 1.0),
                                                fs - 0.8,
                                            )
                                            .clicked()
                                            {
                                                *act = Some(Action::ScaleEditorSelect(i));
                                            }
                                        }
                                    });
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    if bevel_button(
                                        ui,
                                        "+ NEW",
                                        pal,
                                        false,
                                        Some(pal.lgreen),
                                        None,
                                        Vec2::new(58.0 * sc, bh),
                                        fs - 0.8,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::ScaleEditorNew);
                                    }
                                    if bevel_button(
                                        ui,
                                        "DUP",
                                        pal,
                                        false,
                                        None,
                                        None,
                                        Vec2::new(58.0 * sc, bh),
                                        fs - 0.8,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::ScaleEditorDuplicate);
                                    }
                                    if bevel_button(
                                        ui,
                                        "DEL",
                                        pal,
                                        false,
                                        Some(pal.lred),
                                        None,
                                        Vec2::new(58.0 * sc, bh),
                                        fs - 0.8,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::ScaleEditorDelete);
                                    }
                                });
                            })
                            .response
                            .rect
                            .height();
                        scale_l_h = inner_h + 10.0;
                    });

                // Right column: rename row, preset copy row, 12-note piano grid & batch buttons.
                let rw = (ui.available_width() - 4.0).max(320.0);
                egui::Frame::NONE
                    .fill(pal.scope_bg)
                    .stroke(Stroke::new(1.0_f32, pal.panel_line))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_min_height((scale_prev_h.0 - 16.0).max(0.0));
                        let inner_h = ui
                            .vertical(|ui| {
                                ui.set_width((rw - 16.0).max(300.0));

                                // Name / Rename row.
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("NAME")
                                            .font(font_ui_bold(fs - 0.5))
                                            .color(pal.lblue),
                                    );
                                    if let (Some(sel_idx), Some(cs)) = (state.selected, selected_cs)
                                    {
                                        if state.editing_name {
                                            let mut buf = cs.name.clone();
                                            let resp = ui.add_sized(
                                                Vec2::new(180.0 * sc, bh),
                                                egui::TextEdit::singleline(&mut buf)
                                                    .font(font_mono(fs - 0.4))
                                                    .char_limit(MAX_SCALE_NAME_CHARS),
                                            );
                                            let focus_id = egui::Id::unique("lt_scale_rename_init");
                                            if ctx.data(|d| d.get_temp::<bool>(focus_id)).is_none()
                                            {
                                                resp.request_focus();
                                                ctx.data_mut(|d| d.insert_temp(focus_id, true));
                                            }
                                            if resp.changed() {
                                                name_edit = Some((sel_idx, buf));
                                            }
                                            if (resp.has_focus() || resp.lost_focus())
                                                && ui.input(|i| {
                                                    i.key_pressed(egui::Key::Enter)
                                                        || i.key_pressed(egui::Key::Escape)
                                                })
                                            {
                                                ctx.data_mut(|d| d.remove_temp::<bool>(focus_id));
                                                stop_editing_name = true;
                                            }
                                        } else {
                                            ctx.data_mut(|d| {
                                                d.remove_temp::<bool>(egui::Id::unique(
                                                    "lt_scale_rename_init",
                                                ))
                                            });
                                            let (nr, resp) = ui.allocate_exact_size(
                                                Vec2::new(180.0 * sc, bh),
                                                Sense::click(),
                                            );
                                            let np = ui.painter();
                                            np.rect_filled(nr, 0.0, pal.black);
                                            np.rect_stroke(
                                                nr,
                                                0.0,
                                                Stroke::new(1.0_f32, pal.panel_line_dim),
                                                egui::StrokeKind::Inside,
                                            );
                                            np.text(
                                                Pos2::new(nr.min.x + 6.0, nr.center().y),
                                                Align2::LEFT_CENTER,
                                                &cs.name,
                                                font_mono(fs - 0.4),
                                                pal.white,
                                            );
                                            if resp.clicked() {
                                                *act = Some(Action::ScaleEditorRenameToggle);
                                            }
                                        }
                                    } else {
                                        let (nr, _) = ui.allocate_exact_size(
                                            Vec2::new(180.0 * sc, bh),
                                            Sense::hover(),
                                        );
                                        let np = ui.painter();
                                        np.rect_filled(nr, 0.0, pal.black);
                                        np.rect_stroke(
                                            nr,
                                            0.0,
                                            Stroke::new(1.0_f32, pal.panel_line_dim),
                                            egui::StrokeKind::Inside,
                                        );
                                        np.text(
                                            Pos2::new(nr.min.x + 6.0, nr.center().y),
                                            Align2::LEFT_CENTER,
                                            "(select or click + NEW)",
                                            font_mono(mono_fs - 0.5),
                                            pal.dgray,
                                        );
                                    }
                                    if bevel_button(
                                        ui,
                                        "RENAME",
                                        pal,
                                        state.editing_name,
                                        Some(pal.lgray),
                                        None,
                                        Vec2::new(64.0 * sc, bh),
                                        fs - 0.9,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::ScaleEditorRenameToggle);
                                    }
                                    if bevel_button(
                                        ui,
                                        "USE",
                                        pal,
                                        selected_cs.is_some(),
                                        Some(pal.lcyan),
                                        None,
                                        Vec2::new(56.0 * sc, bh),
                                        fs - 0.9,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::ScaleEditorUse);
                                    }
                                });

                                // Built-in Preset Copy row.
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("COPY")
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
                                        fs,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::ScaleEditorPresetStep(-1));
                                    }
                                    let p_name = JAM_SCALES[state.preset_idx % JAM_SCALES.len()].0;
                                    let (pr, _) = ui.allocate_exact_size(
                                        Vec2::new(136.0 * sc, bh),
                                        Sense::hover(),
                                    );
                                    let pp = ui.painter();
                                    pp.rect_filled(pr, 0.0, pal.black);
                                    pp.rect_stroke(
                                        pr,
                                        0.0,
                                        Stroke::new(1.0_f32, pal.panel_line_dim),
                                        egui::StrokeKind::Inside,
                                    );
                                    pp.text(
                                        pr.center(),
                                        Align2::CENTER_CENTER,
                                        p_name,
                                        font_mono(fs - 0.5),
                                        pal.yellow,
                                    );
                                    if bevel_button(
                                        ui,
                                        ">",
                                        pal,
                                        false,
                                        None,
                                        None,
                                        Vec2::new(22.0 * sc, bh),
                                        fs,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::ScaleEditorPresetStep(1));
                                    }
                                    if bevel_button(
                                        ui,
                                        "LOAD",
                                        pal,
                                        false,
                                        Some(pal.white),
                                        None,
                                        Vec2::new(60.0 * sc, bh),
                                        fs - 0.9,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::ScaleEditorCopyPreset);
                                    }
                                    if bevel_button(
                                        ui,
                                        "HEAR",
                                        pal,
                                        false,
                                        Some(pal.lcyan),
                                        None,
                                        Vec2::new(56.0 * sc, bh),
                                        fs - 0.9,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::ScaleEditorPreview);
                                    }
                                });

                                // Interactive 12-note scale pad grid with piano-key shading & interval labels.
                                let mask = selected_cs
                                    .map(|cs| (cs.mask & 0x0FFF) | 1)
                                    .unwrap_or_else(|| m.scale_mask());
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "NOTES FROM {root_name} (click to toggle & audition)"
                                    ))
                                    .font(font_ui_bold(fs - 0.6))
                                    .color(pal.lblue),
                                );
                                ui.add_space(2.0);
                                let interval_labels = [
                                    "R", "b2", "2", "b3", "3", "4", "b5", "5", "b6", "6", "b7", "7",
                                ];
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    let pad_w = ((ui.available_width() - 3.0 * 11.0) / 12.0)
                                        .floor()
                                        .max(24.0 * sc);
                                    let pad_h = (64.0 * sc).round();
                                    for semi in 0..12u8 {
                                        let note_pc = (root_pc as usize + semi as usize) % 12;
                                        let note_lbl = JAM_ROOT_NAMES[note_pc];
                                        let is_black_like = matches!(note_pc, 1 | 3 | 6 | 8 | 10);
                                        let active = (mask & (1u16 << semi)) != 0;
                                        let is_root = semi == 0;
                                        let (pr, resp) = ui.allocate_exact_size(
                                            Vec2::new(pad_w, pad_h),
                                            Sense::click(),
                                        );
                                        let bg = if is_root {
                                            mix(pal.scope_bg, pal.lcyan, 0.35)
                                        } else if active {
                                            mix(pal.scope_bg, pal.lgreen, 0.32)
                                        } else if is_black_like {
                                            pal.black
                                        } else {
                                            mix(pal.scope_bg, pal.white, 0.10)
                                        };
                                        let border =
                                            if resp.hovered() || state.last_semi == Some(semi) {
                                                pal.white
                                            } else if is_root {
                                                pal.lcyan
                                            } else if active {
                                                pal.yellow
                                            } else {
                                                pal.panel_line_dim
                                            };
                                        let p = ui.painter();
                                        p.rect_filled(pr, 0.0, bg);
                                        p.rect_stroke(
                                            pr,
                                            0.0,
                                            Stroke::new(
                                                if state.last_semi == Some(semi) {
                                                    1.5_f32
                                                } else {
                                                    1.0_f32
                                                },
                                                border,
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        p.text(
                                            Pos2::new(pr.center().x, pr.min.y + pad_h * 0.22),
                                            Align2::CENTER_CENTER,
                                            note_lbl,
                                            font_mono(fs - 0.5),
                                            if is_root {
                                                pal.lcyan
                                            } else if active {
                                                pal.yellow
                                            } else {
                                                pal.dgray
                                            },
                                        );
                                        p.text(
                                            Pos2::new(pr.center().x, pr.center().y),
                                            Align2::CENTER_CENTER,
                                            interval_labels[semi as usize],
                                            font_mono(mono_fs - 0.5),
                                            if active { pal.white } else { pal.dgray },
                                        );
                                        p.text(
                                            Pos2::new(pr.center().x, pr.max.y - pad_h * 0.20),
                                            Align2::CENTER_CENTER,
                                            if is_root {
                                                "R"
                                            } else if active {
                                                "ON"
                                            } else {
                                                "--"
                                            },
                                            font_mono(mono_fs - 1.0),
                                            if is_root {
                                                pal.lcyan
                                            } else if active {
                                                pal.lgreen
                                            } else {
                                                pal.dgray
                                            },
                                        );
                                        if resp.clicked() {
                                            *act = Some(Action::ScaleEditorToggleSemi(semi));
                                        }
                                    }
                                });

                                let active_names: Vec<&str> = (0..12u8)
                                    .filter(|&s| (mask & (1u16 << s)) != 0)
                                    .map(|s| JAM_ROOT_NAMES[(root_pc as usize + s as usize) % 12])
                                    .collect();
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "ACTIVE ({}): {}",
                                        active_names.len(),
                                        active_names.join(" ")
                                    ))
                                    .font(font_mono(mono_fs))
                                    .color(pal.lcyan),
                                );
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    if bevel_button(
                                        ui,
                                        "ALL",
                                        pal,
                                        false,
                                        None,
                                        None,
                                        Vec2::new(56.0 * sc, bh),
                                        fs - 0.8,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::ScaleEditorAll);
                                    }
                                    if bevel_button(
                                        ui,
                                        "CLR",
                                        pal,
                                        false,
                                        None,
                                        None,
                                        Vec2::new(56.0 * sc, bh),
                                        fs - 0.8,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::ScaleEditorClear);
                                    }
                                    if bevel_button(
                                        ui,
                                        "INVERT",
                                        pal,
                                        false,
                                        None,
                                        None,
                                        Vec2::new(68.0 * sc, bh),
                                        fs - 0.8,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::ScaleEditorInvert);
                                    }
                                });
                                ui.add_space(6.0);
                                let hint = if state.editing_name {
                                    "Typing name (Enter/Esc stops editing)"
                                } else {
                                    "Saved in .ltstudio. Syncs with SONG/PAT/JAM/GRID."
                                };
                                ui.label(
                                    egui::RichText::new(hint)
                                        .font(font_ui(fs - 1.0))
                                        .color(mix(pal.lblue, pal.lgray, 0.35)),
                                );
                            })
                            .response
                            .rect
                            .height();
                        scale_r_h = inner_h + 16.0;
                    });
            });
            store_sibling_pair_heights(ctx, "lt_scale_pair_h", scale_prev_h, scale_l_h, scale_r_h);

            // Footer: Song Key stepper + LOCK + DONE.
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("SONG KEY")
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
                    fs,
                )
                .clicked()
                {
                    *act = Some(Action::JamRootStep(-1));
                }
                let (kr, _) = ui.allocate_exact_size(Vec2::new(34.0 * sc, bh), Sense::hover());
                let kp = ui.painter();
                kp.rect_filled(kr, 0.0, pal.black);
                kp.rect_stroke(
                    kr,
                    0.0,
                    Stroke::new(1.0_f32, pal.panel_line_dim),
                    egui::StrokeKind::Inside,
                );
                kp.text(
                    kr.center(),
                    Align2::CENTER_CENTER,
                    root_name,
                    font_mono(fs),
                    pal.yellow,
                );
                if bevel_button(
                    ui,
                    ">",
                    pal,
                    false,
                    None,
                    None,
                    Vec2::new(22.0 * sc, bh),
                    fs,
                )
                .clicked()
                {
                    *act = Some(Action::JamRootStep(1));
                }
                if bevel_button(
                    ui,
                    "LOCK",
                    pal,
                    m.scale_lock,
                    Some(if m.scale_lock { pal.yellow } else { pal.lgray }),
                    None,
                    Vec2::new(60.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::JamScaleLockToggle);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "DONE",
                        pal,
                        true,
                        Some(pal.yellow),
                        None,
                        Vec2::new(78.0 * sc, bh),
                        fs,
                    )
                    .clicked()
                    {
                        *act = Some(Action::ScaleEditorClose);
                    }
                });
            });
        },
    );

    let mut dirty = false;
    if let Some((idx, new_name)) = name_edit {
        let arc = Arc::clone(&app.engine);
        let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(cs) = e.module.custom_scales.get_mut(idx) {
            cs.name = new_name;
            e.module.modified = true;
            dirty = true;
        }
    }
    if stop_editing_name {
        if let Some(Dialog::ScaleEditor(st)) = app.dialog.as_mut() {
            st.editing_name = false;
            dirty = true;
        }
    }
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::ScaleEditorClose);
    }
    dirty
}
