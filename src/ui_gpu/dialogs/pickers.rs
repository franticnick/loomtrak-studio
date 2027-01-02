//! Picker, generator, tool, and layer chooser native `egui` dialogs.

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};

use crate::engine::Engine;
use crate::model::{effect_to_char, note_to_string, LaneRef, NOTE_OFF};
use crate::preset_store::is_custom_index;
use crate::synth::SoundModel;
use crate::ui::app::{
    AcidPresetTarget, Action, App, GridAcidPresetState, GridGenMode, GridGenState, GridSelectState,
    GridSidPickerState, LanePickerState, StarterLayerState,
};
use crate::ui::fx_assist::{self, FxAssistState};
use crate::ui::pattern_tools::PatternToolsState;
use crate::ui_gpu::theme::{
    classic_pattern_color, font_mono, font_ui, font_ui_bold, mapped, mix, Palette,
};
use crate::ui_gpu::widgets::{bevel_button, draw_icon, popup_backdrop, popup_menu, VectorIcon};

/// Temp egui ID holding the screen-space `Rect` of the active Arranger lane cell
/// so the Lane Source dropdown anchors directly beside it.
pub(crate) const LANE_PICKER_ANCHOR_ID: &str = "lt_arr_lane_anchor";

use super::{show_modal_frame, sibling_pair_heights, store_sibling_pair_heights};

/// Compact inline search/filter input persisted in `ctx.data_mut` under `id`.
fn draw_search_filter(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    id: &str,
    hint: &str,
    pal: &Palette,
    sc: f32,
    fs: f32,
) -> String {
    let key = egui::Id::unique(id);
    let mut query = ctx.data_mut(|d| d.get_temp_mut_or_default::<String>(key).clone());
    let row_h = (20.0 * sc).round();
    egui::Frame::NONE
        .fill(pal.surface_inset())
        .stroke(Stroke::new(1.0_f32, pal.border_subtle()))
        .inner_margin(egui::Margin::symmetric(5, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (ir, _) =
                    ui.allocate_exact_size(Vec2::splat((12.0 * sc).round()), Sense::hover());
                draw_icon(
                    ui.painter(),
                    ir.center(),
                    (11.0 * sc).round(),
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
                    (14.0 * sc).round() + 4.0
                };
                let edit_w = (ui.available_width() - clear_w - 2.0).max(48.0);
                let resp = ui.add_sized(
                    Vec2::new(edit_w, (row_h - 4.0).max(14.0)),
                    egui::TextEdit::singleline(&mut query)
                        .id(egui::Id::unique((id, "edit")))
                        .font(font_mono(fs))
                        .frame(egui::Frame::NONE)
                        .text_color(pal.text_primary())
                        .hint_text(
                            egui::RichText::new(hint)
                                .font(font_ui(fs))
                                .color(pal.text_muted()),
                        ),
                );
                if resp.changed() {
                    ctx.data_mut(|d| d.insert_temp(key, query.clone()));
                }
                if !query.is_empty() {
                    let (cr, cresp) =
                        ui.allocate_exact_size(Vec2::splat((14.0 * sc).round()), Sense::click());
                    draw_icon(
                        ui.painter(),
                        cr.center(),
                        (9.5 * sc).round(),
                        VectorIcon::Close,
                        if cresp.hovered() {
                            pal.yellow
                        } else {
                            pal.text_muted()
                        },
                    );
                    if cresp.clicked() {
                        query.clear();
                        ctx.data_mut(|d| d.insert_temp(key, String::new()));
                    }
                }
            });
        });
    query
}

/// Compact per-channel analysis of a pattern for the Lane Source dropdown.
struct LanePreview {
    ch_notes: usize,
    voice_tag: &'static str,
    voice_col: Option<Color32>,
    /// 16-step pitch silhouette for the target channel (`Some(0.18..=1.0)`).
    steps16: [Option<f32>; 16],
}

fn analyze_pattern_for_channel(
    module: &crate::model::Module,
    pidx: usize,
    ch: usize,
    theme: crate::ui::theme::Theme,
    pal: &Palette,
) -> LanePreview {
    let channels = module.channels.max(1);
    let mut ch_notes = 0usize;
    let mut voice_tag = "";
    let mut voice_col = None;
    let mut steps16 = [None; 16];

    if let Some(pat) = module.pattern_at(pidx) {
        let rows = pat.rows.max(1);
        for r in 0..rows {
            let cell = pat.get(r, ch, channels);
            if voice_tag.is_empty() && cell.instrument > 0 {
                if let Some(ins) = module.instruments.get((cell.instrument - 1) as usize) {
                    if ins.samples.iter().any(|s| {
                        s.generator
                            .as_deref()
                            .is_some_and(|g| g.model == SoundModel::Acid)
                    }) {
                        voice_tag = "L3";
                        voice_col = Some(mapped(theme, 0xFF8833));
                    } else if ins.sid.is_some()
                        || ins.samples.iter().any(|s| {
                            s.generator
                                .as_deref()
                                .is_some_and(|g| g.model == SoundModel::Sid)
                        })
                    {
                        voice_tag = "SID";
                        voice_col = Some(pal.lcyan);
                    } else {
                        voice_tag = "SMP";
                        voice_col = Some(pal.lgreen);
                    }
                }
            }
            if cell.note > 0 && cell.note < NOTE_OFF {
                ch_notes += 1;
                let pitch = ((cell.note as f32 - 24.0) / 60.0).clamp(0.18, 1.0);
                let b16 = (r * 16 / rows).min(15);
                steps16[b16] = Some(steps16[b16].map_or(pitch, |p: f32| p.max(pitch)));
            }
        }
    }
    LanePreview {
        ch_notes,
        voice_tag,
        voice_col,
        steps16,
    }
}

fn draw_mini_step_bars(
    p: &egui::Painter,
    rect: Rect,
    steps: &[Option<f32>],
    accent: Color32,
    bg: Color32,
    pal: &Palette,
) {
    let n = steps.len();
    if n == 0 || rect.width() < (n as f32 * 2.0) || rect.height() < 5.0 {
        return;
    }
    let gap = 1.0_f32;
    let bw = ((rect.width() - gap * (n as f32 - 1.0)) / n as f32).max(1.5);
    let lit_col = mix(accent, pal.white, if pal.is_light { 0.0 } else { 0.25 });
    let dim_col = mix(bg, accent, if pal.is_light { 0.16 } else { 0.14 });
    for (i, step_opt) in steps.iter().enumerate() {
        let bx = rect.min.x + i as f32 * (bw + gap);
        if let Some(pitch) = *step_opt {
            let bh = (rect.height() * (0.30 + 0.70 * pitch)).round().max(2.0);
            p.rect_filled(
                Rect::from_min_size(Pos2::new(bx, rect.max.y - bh), Vec2::new(bw, bh)),
                0.0,
                lit_col,
            );
        } else {
            p.rect_filled(
                Rect::from_min_size(Pos2::new(bx, rect.max.y - 1.5), Vec2::new(bw, 1.5)),
                0.0,
                dim_col,
            );
        }
    }
}

pub(super) fn draw_lane_picker(
    ctx: &egui::Context,
    app: &App,
    eng: &Engine,
    state: &LanePickerState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let mono_fs = (10.0 * sc).clamp(8.5, 11.5);
    let row_h = (22.0 * sc).round();
    let module = &eng.module;
    let total_pats = module.patterns.len();
    let items = 2 + total_pats;
    let primary = module.pattern_for_order(state.slot);
    let cur_lane = module.lane_ref(state.slot, state.ch);
    let cur_txt = match cur_lane {
        LaneRef::Primary => format!("PRIMARY (P{primary:02X})"),
        LaneRef::Off => "OFF".to_string(),
        LaneRef::Pattern(p) => format!("*P{p:02X}"),
    };

    let width = (310.0 * sc).round();
    let vis_rows = items.clamp(3, 12);
    let list_h = (vis_rows as f32 * (row_h + 1.0) + 4.0).round();
    let hdr_h = (18.0 * sc).round();
    let est_h = hdr_h + list_h + 4.0;

    let win = ctx.viewport_rect();
    let anchor = ctx.data(|d| d.get_temp::<Rect>(egui::Id::unique(LANE_PICKER_ANCHOR_ID)));
    let pos = if let Some(a) = anchor {
        let mut y = a.max.y + 1.0;
        if y + est_h > win.max.y - 8.0 && a.min.y - est_h - 1.0 >= 8.0 {
            y = a.min.y - est_h - 1.0;
        }
        Pos2::new(
            a.min.x.clamp(8.0, (win.max.x - width - 8.0).max(8.0)),
            y.clamp(8.0, (win.max.y - est_h - 8.0).max(8.0)),
        )
    } else {
        Pos2::new(
            ((win.width() - width) * 0.5).max(8.0),
            ((win.height() - est_h) * 0.5).max(8.0),
        )
    };

    let title = format!("SLOT {:02X} · CH {:02}", state.slot, state.ch + 1);
    let previews: Vec<LanePreview> = (0..total_pats)
        .map(|pidx| analyze_pattern_for_channel(module, pidx, state.ch, app.theme, pal))
        .collect();

    if popup_backdrop(ctx, "lt_lane_picker_backdrop") {
        *act = Some(Action::LanePickCancel);
        return true;
    }

    let badge_fs = (mono_fs - 2.3).max(7.0);
    let draw_badge = |p: &egui::Painter, rr: Rect, bg: Color32, txt: &str, col: Color32| {
        let bw = if txt.len() > 3 { 32.0 * sc } else { 26.0 * sc };
        let br = Rect::from_min_size(
            Pos2::new(rr.max.x - bw - 4.0, rr.center().y - 6.5 * sc),
            Vec2::new(bw, 13.0 * sc),
        );
        p.rect_filled(br, 0.0, mix(bg, col, 0.22));
        p.rect_stroke(br, 0.0, Stroke::new(1.0_f32, col), egui::StrokeKind::Inside);
        p.text(
            br.center(),
            Align2::CENTER_CENTER,
            txt,
            font_mono(badge_fs),
            col,
        );
    };

    popup_menu(
        ctx,
        "lt_dlg_lane",
        pos,
        width,
        &title,
        Some(&cur_txt),
        pal,
        sc,
        |ui| {
            let mut scroll_area = egui::ScrollArea::vertical()
                .id_salt("lt_lane_scroll")
                .max_height(list_h)
                .auto_shrink([false, true]);
            if items > vis_rows {
                scroll_area = scroll_area.scroll_bar_visibility(
                    egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                );
            }
            scroll_area.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let sel_sync_id = egui::Id::unique("lt_lane_last_sel");
                let prev_sel = ui.ctx().data(|d| d.get_temp::<usize>(sel_sync_id));
                let sel_changed = prev_sel != Some(state.selected);
                if sel_changed {
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(sel_sync_id, state.selected));
                }
                let row_w = ui.available_width() - if items > vis_rows { 4.0 } else { 2.0 };
                for i in 0..items {
                    let sel = i == state.selected;
                    let is_cur = match (i, cur_lane) {
                        (0, LaneRef::Primary) => true,
                        (1, LaneRef::Off) => true,
                        (n, LaneRef::Pattern(p)) if n >= 2 => n - 2 == p as usize,
                        _ => false,
                    };
                    let (rr, resp) =
                        ui.allocate_exact_size(Vec2::new(row_w.max(120.0), row_h), Sense::click());
                    if sel && sel_changed {
                        resp.scroll_to_me(None);
                    }
                    let hov = resp.hovered();
                    let p = ui.painter();

                    match i {
                        0 => {
                            let pat_col = classic_pattern_color(app.theme, primary);
                            let pv = previews.get(primary);
                            let accent = pv.and_then(|v| v.voice_col).unwrap_or(pat_col);
                            let bg = if sel {
                                mix(pal.select_bg, accent, 0.24)
                            } else if hov {
                                mix(pal.btn_bg_hover, accent, 0.16)
                            } else {
                                mix(pal.scope_bg, accent, if pal.is_light { 0.10 } else { 0.14 })
                            };
                            p.rect_filled(rr, 0.0, bg);
                            p.rect_filled(
                                Rect::from_min_size(rr.min, Vec2::new(3.0, rr.height())),
                                0.0,
                                accent,
                            );
                            if sel || hov {
                                p.rect_stroke(
                                    rr,
                                    0.0,
                                    Stroke::new(1.0_f32, if sel { pal.yellow } else { pal.white }),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            p.text(
                                Pos2::new(rr.min.x + 8.0, rr.center().y),
                                Align2::LEFT_CENTER,
                                format!("PRIMARY (P{primary:02X})"),
                                font_mono((mono_fs - 0.5).max(8.0)),
                                if sel { pal.yellow } else { pat_col },
                            );
                            if let Some(pv) = pv {
                                let bars_r = Rect::from_min_size(
                                    Pos2::new(rr.min.x + 112.0 * sc, rr.min.y + 4.0),
                                    Vec2::new(92.0 * sc, rr.height() - 8.0),
                                );
                                draw_mini_step_bars(p, bars_r, &pv.steps16, accent, bg, pal);
                                let cnt = if pv.ch_notes == 0 {
                                    "—".to_string()
                                } else {
                                    format!("{}n", pv.ch_notes)
                                };
                                p.text(
                                    Pos2::new(bars_r.max.x + 8.0, rr.center().y),
                                    Align2::LEFT_CENTER,
                                    cnt,
                                    font_mono((mono_fs - 1.2).max(7.5)),
                                    if pv.ch_notes == 0 {
                                        pal.dgray
                                    } else {
                                        pal.lgray
                                    },
                                );
                            }
                            if is_cur {
                                draw_badge(p, rr, bg, "CUR", pal.lcyan);
                            }
                        }
                        1 => {
                            let bg = if sel {
                                mix(pal.select_bg, pal.red, 0.25)
                            } else if hov {
                                mix(pal.btn_bg_hover, pal.red, 0.16)
                            } else {
                                mix(
                                    pal.scope_bg,
                                    pal.red,
                                    if pal.is_light { 0.08 } else { 0.14 },
                                )
                            };
                            p.rect_filled(rr, 0.0, bg);
                            let stripe_col =
                                mix(bg, pal.red, if pal.is_light { 0.16 } else { 0.22 });
                            let mut sx = rr.min.x - rr.height();
                            while sx < rr.max.x {
                                let x0 = sx.max(rr.min.x);
                                let y0 = rr.min.y + (x0 - sx);
                                let x1 = (sx + rr.height()).min(rr.max.x);
                                let y1 = rr.min.y + (x1 - sx);
                                if x1 > x0 && y1 <= rr.max.y {
                                    p.line_segment(
                                        [Pos2::new(x0, y0), Pos2::new(x1, y1)],
                                        Stroke::new(1.0_f32, stripe_col),
                                    );
                                }
                                sx += 9.0;
                            }
                            p.rect_filled(
                                Rect::from_min_size(rr.min, Vec2::new(3.0, rr.height())),
                                0.0,
                                pal.lred,
                            );
                            if sel || hov {
                                p.rect_stroke(
                                    rr,
                                    0.0,
                                    Stroke::new(1.0_f32, if sel { pal.yellow } else { pal.white }),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            p.text(
                                Pos2::new(rr.min.x + 8.0, rr.center().y),
                                Align2::LEFT_CENTER,
                                "× OFF",
                                font_mono((mono_fs - 0.5).max(8.0)),
                                if sel { pal.yellow } else { pal.lred },
                            );
                            p.text(
                                Pos2::new(rr.min.x + 60.0 * sc, rr.center().y),
                                Align2::LEFT_CENTER,
                                "mute lane in slot",
                                font_mono((mono_fs - 1.4).max(7.5)),
                                mix(pal.lred, pal.dgray, 0.35),
                            );
                            if is_cur {
                                draw_badge(p, rr, bg, "CUR", pal.lred);
                            }
                        }
                        n => {
                            let pidx = n - 2;
                            let pv = &previews[pidx];
                            let pat_col = classic_pattern_color(app.theme, pidx);
                            let accent = pv.voice_col.unwrap_or(pat_col);
                            let empty = pv.ch_notes == 0;
                            let bg = if sel {
                                mix(pal.select_bg, accent, 0.22)
                            } else if hov {
                                mix(pal.btn_bg_hover, accent, 0.14)
                            } else if empty {
                                mix(pal.scope_bg, pal.panel_bg, 0.35)
                            } else {
                                mix(pal.scope_bg, accent, if pal.is_light { 0.08 } else { 0.10 })
                            };
                            p.rect_filled(rr, 0.0, bg);
                            p.rect_filled(
                                Rect::from_min_size(
                                    rr.min,
                                    Vec2::new(if empty { 2.0 } else { 3.0 }, rr.height()),
                                ),
                                0.0,
                                if empty { pal.panel_line_dim } else { accent },
                            );
                            if sel || hov {
                                p.rect_stroke(
                                    rr,
                                    0.0,
                                    Stroke::new(1.0_f32, if sel { pal.yellow } else { pal.white }),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            p.text(
                                Pos2::new(rr.min.x + 8.0, rr.center().y),
                                Align2::LEFT_CENTER,
                                format!("P{pidx:02X}"),
                                font_mono((mono_fs - 0.5).max(8.0)),
                                if sel {
                                    pal.yellow
                                } else if empty {
                                    pal.dgray
                                } else {
                                    pat_col
                                },
                            );
                            if !pv.voice_tag.is_empty() {
                                let vt = Rect::from_min_size(
                                    Pos2::new(rr.min.x + 42.0 * sc, rr.center().y - 6.0 * sc),
                                    Vec2::new(26.0 * sc, 12.0 * sc),
                                );
                                p.rect_filled(vt, 0.0, mix(bg, accent, 0.22));
                                p.rect_stroke(
                                    vt,
                                    0.0,
                                    Stroke::new(1.0_f32, accent),
                                    egui::StrokeKind::Inside,
                                );
                                p.text(
                                    vt.center(),
                                    Align2::CENTER_CENTER,
                                    pv.voice_tag,
                                    font_mono((mono_fs - 2.6).max(6.8)),
                                    accent,
                                );
                            }
                            let bars_r = Rect::from_min_size(
                                Pos2::new(rr.min.x + 76.0 * sc, rr.min.y + 4.0),
                                Vec2::new(128.0 * sc, rr.height() - 8.0),
                            );
                            draw_mini_step_bars(p, bars_r, &pv.steps16, accent, bg, pal);
                            let cnt = if empty {
                                "—".to_string()
                            } else {
                                format!("{}n", pv.ch_notes)
                            };
                            p.text(
                                Pos2::new(bars_r.max.x + 8.0, rr.center().y),
                                Align2::LEFT_CENTER,
                                cnt,
                                font_mono((mono_fs - 1.2).max(7.5)),
                                if empty {
                                    pal.dgray
                                } else if sel {
                                    pal.white
                                } else {
                                    pal.lgray
                                },
                            );
                            if is_cur {
                                draw_badge(p, rr, bg, "CUR", pal.yellow);
                            } else if pidx == primary {
                                draw_badge(p, rr, bg, "MAIN", pal.lcyan);
                            }
                        }
                    }

                    if resp.clicked() {
                        *act = Some(Action::LanePickChoose(i));
                    }
                }
            });
        },
    );
    false
}

pub(super) fn draw_grid_gen(
    ctx: &egui::Context,
    state: &GridGenState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let bh = (21.0 * sc).round();
    let title = format!("GRID GENERATOR   {}", state.bounds_summary());
    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_grid_gen",
        &title,
        Vec2::new(540.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            let desc = match state.mode {
                GridGenMode::Euclid => {
                    "Euclidean rhythm (tiled across the target steps). Rotate shifts hits later."
                }
                GridGenMode::Random => {
                    "Random fill: each step is lit with the chosen density (8/8 = every step)."
                }
            };
            ui.label(
                egui::RichText::new(desc)
                    .font(font_ui(fs - 0.5))
                    .color(pal.lgray),
            );
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            for (idx, field) in state.visible_fields().iter().enumerate() {
                let active = idx == state.active;
                let lbl = format!(
                    "{}{}",
                    if active { "> " } else { "  " },
                    GridGenState::field_label(*field)
                );
                let val = state.field_value(*field);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [150.0 * sc, bh],
                        egui::Label::new(
                            egui::RichText::new(lbl)
                                .font(font_ui_bold(fs - 0.3))
                                .color(if active { pal.yellow } else { pal.lblue }),
                        ),
                    );
                    if bevel_button(
                        ui,
                        "-",
                        pal,
                        false,
                        None,
                        None,
                        Vec2::new(26.0 * sc, bh),
                        fs,
                    )
                    .clicked()
                    {
                        *act = Some(Action::GridGenAdjust(idx, -1));
                    }
                    let (vr, _) = ui.allocate_exact_size(Vec2::new(112.0 * sc, bh), Sense::hover());
                    let vp = ui.painter();
                    vp.rect_filled(vr, 0.0, pal.scope_bg);
                    vp.rect_stroke(
                        vr,
                        0.0,
                        Stroke::new(
                            1.0_f32,
                            if active {
                                pal.yellow
                            } else {
                                pal.panel_line_dim
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    vp.text(
                        vr.center(),
                        Align2::CENTER_CENTER,
                        val,
                        font_mono(fs),
                        if active { pal.yellow } else { pal.white },
                    );
                    if bevel_button(
                        ui,
                        "+",
                        pal,
                        false,
                        None,
                        None,
                        Vec2::new(26.0 * sc, bh),
                        fs,
                    )
                    .clicked()
                    {
                        *act = Some(Action::GridGenAdjust(idx, 1));
                    }
                });
            }
            if !state.message.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(&state.message)
                        .font(font_ui(fs - 0.8))
                        .color(pal.lred),
                );
            }
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Up/Down field   Left/Right adjust   Enter apply   Esc cancel")
                    .font(font_ui(fs - 1.0))
                    .color(mix(pal.lblue, pal.lgray, 0.35)),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if bevel_button(
                    ui,
                    "APPLY [Enter]",
                    pal,
                    true,
                    Some(pal.white),
                    None,
                    Vec2::new(120.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::GridGenApply);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CANCEL [Esc]",
                        pal,
                        false,
                        None,
                        None,
                        Vec2::new(104.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::GridGenCancel);
                    }
                });
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::GridGenCancel);
    }
    false
}

pub(super) fn draw_grid_sid_picker(
    ctx: &egui::Context,
    state: &GridSidPickerState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.0);
    let mono_fs = (9.5 * sc).clamp(8.5, 11.5);
    let bh = (21.0 * sc).round();
    let list = crate::grid::sid_preset_indices();
    let marked_count = list.iter().filter(|pi| state.marked.contains(pi)).count();
    let can_build = (crate::grid::SID_KIT_MIN_COLUMNS..=crate::grid::SID_KIT_MAX_COLUMNS)
        .contains(&marked_count);
    let rows_per_col = crate::ui::layout::GRID_SID_ROWS.max(1);

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_sid_pick",
        "CUSTOM SID KIT - GROUP + GRID",
        Vec2::new(580.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.label(
                egui::RichText::new(format!(
                    "Mark SID presets for a live-SID Group + GRID ({marked_count} marked, {}-{}):",
                    crate::grid::SID_KIT_MIN_COLUMNS,
                    crate::grid::SID_KIT_MAX_COLUMNS
                ))
                .font(font_ui(fs - 0.4))
                .color(pal.lgray),
            );
            ui.add_space(4.0);
            let query = draw_search_filter(
                ctx,
                ui,
                "lt_sid_pick_filter",
                "Filter SID presets...",
                pal,
                sc,
                mono_fs,
            );
            let q = query.trim().to_ascii_lowercase();
            let filtered: Vec<_> = list
                .iter()
                .copied()
                .enumerate()
                .filter(|&(i, pi)| {
                    if q.is_empty() {
                        return true;
                    }
                    let info = crate::synth::preset_info(pi);
                    info.name.to_ascii_lowercase().contains(&q)
                        || format!("{:02}", i + 1).contains(&q)
                })
                .collect();
            let cols = crate::ui::layout::GRID_SID_COLS;
            let vis_rows = if q.is_empty() {
                rows_per_col
            } else {
                filtered.len().div_ceil(cols).max(1)
            };
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .id_salt("lt_sid_pick_scroll")
                .max_height(254.0 * sc)
                .show(ui, |ui| {
                    if filtered.is_empty() {
                        ui.add_space(16.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("No matching presets")
                                    .font(font_ui(fs - 0.5))
                                    .color(pal.text_muted()),
                            );
                        });
                        return;
                    }
                    let gap = 8.0;
                    let col_w = ((ui.available_width() - gap) * 0.5).floor();
                    let row_h = (20.0 * sc).round();
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for col in 0..cols {
                            ui.vertical(|ui| {
                                ui.set_width(col_w);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                for row in 0..vis_rows {
                                    let fi = col * vis_rows + row;
                                    let Some(&(i, pi)) = filtered.get(fi) else {
                                        break;
                                    };
                                    let selected = i == state.selected;
                                    let marked = state.marked.contains(&pi);
                                    let info = crate::synth::preset_info(pi);
                                    let root = crate::grid::default_sid_root_note(info.name);
                                    let (rr, resp) = ui.allocate_exact_size(
                                        Vec2::new(col_w, row_h),
                                        Sense::click(),
                                    );
                                    let bg = if selected {
                                        pal.select_bg
                                    } else if marked {
                                        mix(pal.scope_bg, pal.blue, 0.36)
                                    } else if resp.hovered() {
                                        pal.btn_bg_hover
                                    } else {
                                        pal.panel_bg
                                    };
                                    let border = if selected || resp.hovered() {
                                        pal.yellow
                                    } else if marked {
                                        pal.lcyan
                                    } else {
                                        pal.panel_line_dim
                                    };
                                    let p = ui.painter();
                                    p.rect_filled(rr, 0.0, bg);
                                    p.rect_stroke(
                                        rr,
                                        0.0,
                                        Stroke::new(1.0_f32, border),
                                        egui::StrokeKind::Inside,
                                    );
                                    let label = format!(
                                        "[{}] {:02} {:<16} {}",
                                        if marked { "x" } else { " " },
                                        i + 1,
                                        info.name.chars().take(16).collect::<String>(),
                                        note_to_string(root)
                                    );
                                    let fg = if selected {
                                        pal.yellow
                                    } else if marked {
                                        pal.white
                                    } else {
                                        pal.lgray
                                    };
                                    p.with_clip_rect(rr.shrink(2.0)).text(
                                        Pos2::new(rr.min.x + 5.0, rr.center().y),
                                        Align2::LEFT_CENTER,
                                        label,
                                        font_mono(mono_fs),
                                        fg,
                                    );
                                    if resp.clicked() {
                                        *act = Some(Action::GridSidToggle(pi));
                                    }
                                }
                            });
                        }
                    });
                });
            ui.add_space(5.0);
            ui.label(
                egui::RichText::new("Click/Space mark+audition   Arrows   C clear   D default")
                    .font(font_ui(fs - 1.0))
                    .color(mix(pal.lblue, pal.lgray, 0.35)),
            );
            if !state.message.is_empty() {
                ui.label(
                    egui::RichText::new(&state.message)
                        .font(font_ui(fs - 0.5))
                        .color(pal.lred),
                );
            } else if let Some(&pi) = list.get(state.selected.min(list.len().saturating_sub(1))) {
                let info = crate::synth::preset_info(pi);
                let root = crate::grid::default_sid_root_note(info.name);
                ui.label(
                    egui::RichText::new(format!(
                        "Selected {:02}: {} ({})  -  {marked_count} marked",
                        state.selected.min(list.len().saturating_sub(1)) + 1,
                        info.name,
                        note_to_string(root)
                    ))
                    .font(font_mono(mono_fs))
                    .color(pal.lcyan),
                );
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if bevel_button(
                    ui,
                    "CLEAR [C]",
                    pal,
                    false,
                    Some(pal.white),
                    None,
                    Vec2::new(88.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::GridSidClear);
                }
                if bevel_button(
                    ui,
                    "DEFAULT [D]",
                    pal,
                    false,
                    None,
                    None,
                    Vec2::new(98.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::GridSidDefault);
                }
                let build_lbl = format!("BUILD {marked_count} COLUMNS [Enter]");
                if bevel_button(
                    ui,
                    &build_lbl,
                    pal,
                    can_build,
                    Some(if can_build { pal.white } else { pal.dgray }),
                    None,
                    Vec2::new(190.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                    && can_build
                {
                    *act = Some(Action::GridSidConfirm);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CANCEL [Esc]",
                        pal,
                        false,
                        None,
                        None,
                        Vec2::new(102.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::GridSidCancel);
                    }
                });
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::GridSidCancel);
    }
    false
}

pub(super) fn draw_grid_acid_preset(
    ctx: &egui::Context,
    state: &GridAcidPresetState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let row_h = (20.0 * sc).round();
    let orange = Color32::from_rgb(0xFF, 0x88, 0x33);
    let (title, subtitle) = match state.target {
        AcidPresetTarget::Grid => ("LOOM3 PRESETS", "LOOM3 preset for this instrument:"),
        AcidPresetTarget::NewInstrument { .. } => (
            "NEW LOOM3 INSTRUMENT",
            "LOOM3 preset for the new instrument:",
        ),
        AcidPresetTarget::NewGrid => ("NEW LOOM3 ACID GRID", "LOOM3 preset for the new 1ch GRID:"),
    };
    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_acid_preset",
        title,
        Vec2::new(420.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.label(
                egui::RichText::new(subtitle)
                    .font(font_ui(fs - 0.3))
                    .color(pal.lgray),
            );
            ui.add_space(4.0);
            let query = draw_search_filter(
                ctx,
                ui,
                "lt_acid_preset_filter",
                "Filter LOOM3 presets...",
                pal,
                sc,
                fs - 0.6,
            );
            let q = query.trim().to_ascii_lowercase();
            ui.add_space(4.0);
            egui::Frame::NONE
                .fill(pal.scope_bg)
                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                .inner_margin(egui::Margin::same(2))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("lt_acid_preset_scroll")
                        .max_height(252.0 * sc)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let mut shown = 0usize;
                            for (i, &entry) in state.entries.iter().enumerate() {
                                let name = state.label(entry);
                                if !q.is_empty()
                                    && !name.to_ascii_lowercase().contains(&q)
                                    && !format!("{:02}", i + 1).contains(&q)
                                {
                                    continue;
                                }
                                let custom = is_custom_index(entry);
                                let sel = i == state.selected;
                                let (rr, resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width() - 4.0, row_h),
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
                                    } else if shown.is_multiple_of(2) {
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
                                    egui::StrokeKind::Inside,
                                );
                                let fg = if sel {
                                    pal.yellow
                                } else if custom {
                                    pal.lgreen
                                } else {
                                    orange
                                };
                                p.text(
                                    Pos2::new(rr.min.x + 6.0, rr.center().y),
                                    Align2::LEFT_CENTER,
                                    format!(
                                        "{:02}{} {name}",
                                        i + 1,
                                        if custom { "*" } else { " " }
                                    ),
                                    font_mono(fs - 0.3),
                                    fg,
                                );
                                if resp.clicked() {
                                    *act = Some(Action::GridAcidPresetApply(entry));
                                }
                                shown += 1;
                            }
                            if shown == 0 {
                                ui.add_space(12.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        egui::RichText::new("No matching presets")
                                            .font(font_ui(fs - 0.5))
                                            .color(pal.text_muted()),
                                    );
                                });
                            }
                        });
                });
            if !state.message.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(&state.message)
                        .font(font_ui(fs - 0.6))
                        .color(pal.lred),
                );
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Wheel/Up/Dn Enter/click Esc")
                        .font(font_ui(fs - 1.0))
                        .color(mix(pal.lblue, pal.lgray, 0.35)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CANCEL",
                        pal,
                        false,
                        None,
                        None,
                        Vec2::new(80.0 * sc, 20.0 * sc),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::GridAcidPresetCancel);
                    }
                });
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::GridAcidPresetCancel);
    }
    false
}

pub(super) fn draw_grid_select(
    ctx: &egui::Context,
    eng: &Engine,
    state: &GridSelectState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let row_h = (21.0 * sc).round();
    let orange = Color32::from_rgb(0xFF, 0x88, 0x33);
    let module = &eng.module;
    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_grid_sel",
        "GRID INSTRUMENTS",
        Vec2::new(450.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.label(
                egui::RichText::new("Select an existing GRID instrument:")
                    .font(font_ui(fs - 0.3))
                    .color(pal.lgray),
            );
            ui.add_space(4.0);
            let query = draw_search_filter(
                ctx,
                ui,
                "lt_grid_sel_filter",
                "Filter grids...",
                pal,
                sc,
                fs - 0.6,
            );
            let q = query.trim().to_ascii_lowercase();
            ui.add_space(4.0);
            egui::Frame::NONE
                .fill(pal.scope_bg)
                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                .inner_margin(egui::Margin::same(2))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("lt_grid_sel_scroll")
                        .max_height(202.0 * sc)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let mut shown = 0usize;
                            for (gi, g) in module.grids.iter().enumerate() {
                                if !q.is_empty()
                                    && !g.name.to_ascii_lowercase().contains(&q)
                                    && !format!("{:02}", gi + 1).contains(&q)
                                {
                                    continue;
                                }
                                let sel = gi == state.selected;
                                let acid = crate::grid::grid_has_acid(module, g);
                                let name: String = g.name.chars().take(16).collect();
                                let label = format!(
                                    "{:02}  {:<16} CH{:02}-{:02}  {:02}C",
                                    gi + 1,
                                    name,
                                    g.base_channel + 1,
                                    g.end_channel(),
                                    g.columns.len()
                                );
                                let (rr, resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width() - 4.0, row_h),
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
                                    } else if shown.is_multiple_of(2) {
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
                                    egui::StrokeKind::Inside,
                                );
                                p.text(
                                    Pos2::new(rr.min.x + 6.0, rr.center().y),
                                    Align2::LEFT_CENTER,
                                    label,
                                    font_mono(fs - 0.3),
                                    if sel {
                                        pal.yellow
                                    } else if acid {
                                        orange
                                    } else {
                                        pal.lgray
                                    },
                                );
                                if acid {
                                    let br = Rect::from_min_size(
                                        Pos2::new(rr.max.x - 42.0 * sc, rr.min.y + 3.0),
                                        Vec2::new(36.0 * sc, rr.height() - 6.0),
                                    );
                                    p.rect_filled(br, 0.0, mix(pal.scope_bg, orange, 0.25));
                                    p.rect_stroke(
                                        br,
                                        0.0,
                                        Stroke::new(1.0_f32, orange),
                                        egui::StrokeKind::Inside,
                                    );
                                    p.text(
                                        br.center(),
                                        Align2::CENTER_CENTER,
                                        "ACID",
                                        font_mono(fs - 2.0),
                                        orange,
                                    );
                                }
                                if resp.clicked() {
                                    *act = Some(Action::GridSelect(gi));
                                }
                                shown += 1;
                            }
                            if shown == 0 {
                                ui.add_space(12.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        egui::RichText::new("No matching grids")
                                            .font(font_ui(fs - 0.5))
                                            .color(pal.text_muted()),
                                    );
                                });
                            }
                        });
                });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Wheel/Up/Dn  Enter/click  Esc")
                        .font(font_ui(fs - 1.0))
                        .color(mix(pal.lblue, pal.lgray, 0.35)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CANCEL",
                        pal,
                        false,
                        None,
                        None,
                        Vec2::new(80.0 * sc, 20.0 * sc),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::GridSelectClose);
                    }
                });
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::GridSelectClose);
    }
    false
}

pub(super) fn draw_add_instrument(
    ctx: &egui::Context,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let bh = (22.0 * sc).round();
    let orange = Color32::from_rgb(0xFF, 0x88, 0x33);
    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_add_ins",
        "ADD INSTRUMENT",
        Vec2::new(540.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.label(
                egui::RichText::new("Choose how to create or fill an instrument slot:")
                    .font(font_ui(fs - 0.3))
                    .color(pal.lgray),
            );
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            let opts = [
                (
                    "NEW INSTRUMENT IN SOUND LAB...   (L)",
                    Action::InstrumentAddSoundLab,
                    pal.yellow,
                    true,
                ),
                (
                    "NEW BLANK INSTRUMENT   (N)",
                    Action::InstrumentAddNew,
                    pal.lgray,
                    false,
                ),
                (
                    "IMPORT AUDIO AS NEW INSTRUMENT...   (W)",
                    Action::InstrumentAddWav,
                    pal.lgray,
                    false,
                ),
                (
                    "RECORD AUDIO AS NEW INSTRUMENT...   (R)",
                    Action::OpenAudioRecord,
                    pal.lcyan,
                    false,
                ),
                (
                    "STARTER KIT - 28 INSTRUMENTS   (S)",
                    Action::InstrumentAddStarter,
                    pal.lgray,
                    false,
                ),
                (
                    "NEW LOOM3 INSTRUMENT - 10 PRESETS + CUSTOM...   (A)",
                    Action::InstrumentAddLoom3,
                    orange,
                    false,
                ),
            ];
            for (lbl, a, fg, active) in opts {
                if bevel_button(
                    ui,
                    lbl,
                    pal,
                    active,
                    Some(fg),
                    None,
                    Vec2::new(ui.available_width(), bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(a);
                }
            }
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("DEFAULT DRUM KITS - 10 INSTRUMENTS EACH")
                    .font(font_ui_bold(fs - 0.8))
                    .color(pal.lblue),
            );
            let kits = crate::drumsynth::KITS;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let kit_w = ((ui.available_width() - 6.0 * kits.len().saturating_sub(1) as f32)
                    / kits.len().max(1) as f32)
                    .max(40.0);
                for (ki, kit) in kits.iter().enumerate() {
                    if bevel_button(
                        ui,
                        kit.name,
                        pal,
                        false,
                        Some(pal.lgray),
                        None,
                        Vec2::new(kit_w, bh),
                        fs - 0.6,
                    )
                    .clicked()
                    {
                        *act = Some(Action::InstrumentAddKit(ki));
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "Drum kits fill free slots + a sidebar group; map them in GRID.",
                )
                .font(font_ui(fs - 1.0))
                .color(pal.dgray),
            );
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(
                        "L Sound Lab  N blank  W audio  R record  S starter  A Loom3  1-5 kit  Esc",
                    )
                    .font(font_ui(fs - 1.0))
                    .color(mix(pal.lblue, pal.lgray, 0.35)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CANCEL",
                        pal,
                        false,
                        Some(pal.white),
                        None,
                        Vec2::new(80.0 * sc, bh - 2.0),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::InstrumentAddCancel);
                    }
                });
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::InstrumentAddCancel);
    }
    false
}

pub(super) fn draw_new_layer_type(
    ctx: &egui::Context,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let bh = (24.0 * sc).round();
    let orange = Color32::from_rgb(0xFF, 0x88, 0x33);
    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_new_layer",
        "NEW LAYER - CHOOSE SOURCE TYPE",
        Vec2::new(540.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.label(
                egui::RichText::new("Create a new sound layer inside the selected instrument:")
                    .font(font_ui(fs - 0.3))
                    .color(pal.lgray),
            );
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            for (lbl, action, col) in [
                (
                    "SYNTH   - oscillator / pitch envelope / filter (1)",
                    Action::NewLayerTypeChoose(0),
                    pal.lcyan,
                ),
                (
                    "DRUM    - pitch/noise/body percussion layer (2)",
                    Action::NewLayerTypeChoose(1),
                    pal.yellow,
                ),
                (
                    "FX      - riser/sweep/noise effect layer (3)",
                    Action::NewLayerTypeChoose(2),
                    pal.lmagenta,
                ),
                (
                    "SID     - live MOS 6581/8580 ChipTune voice (4)",
                    Action::NewLayerTypeChoose(3),
                    pal.lgreen,
                ),
                (
                    "LOOM3   - live diode-ladder acid bass voice (5)",
                    Action::NewLayerTypeChoose(4),
                    orange,
                ),
                (
                    "RECORD  - capture mic/line-in as a new layer (6 / R)",
                    Action::NewLayerRecord,
                    pal.lred,
                ),
            ] {
                if bevel_button(
                    ui,
                    lbl,
                    pal,
                    false,
                    Some(col),
                    None,
                    Vec2::new(ui.available_width(), bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(action);
                }
            }
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "Types open Sound Lab; Record opens input capture + Slice After.",
                )
                .font(font_ui(fs - 1.0))
                .color(pal.dgray),
            );
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(
                        "1 Synth  2 Drum  3 FX  4 SID  5 LOOM3  6/R Record  Esc cancel",
                    )
                    .font(font_ui(fs - 1.0))
                    .color(mix(pal.lblue, pal.lgray, 0.35)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CANCEL",
                        pal,
                        false,
                        Some(pal.white),
                        None,
                        Vec2::new(80.0 * sc, 20.0 * sc),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::ConfirmNo);
                    }
                });
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::ConfirmNo);
    }
    false
}

pub(super) fn draw_starter_layer_picker(
    ctx: &egui::Context,
    app: &App,
    eng: &Engine,
    state: &StarterLayerState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let row_h = (20.0 * sc).round();
    let starters = crate::starter::build_starter_instruments();
    let ins_num = app.current_instrument_number();
    let layers_used = eng
        .module
        .instruments
        .get(ins_num.saturating_sub(1) as usize)
        .map(|i| i.samples.len())
        .unwrap_or(0);

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_starter",
        &format!("STARTER KIT - ADD LAYER TO I{ins_num:02X}"),
        Vec2::new(500.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.label(
                egui::RichText::new(format!(
                    "Choose a built-in sound to add as layer ({layers_used} / 16 used):"
                ))
                .font(font_ui(fs - 0.3))
                .color(pal.lgray),
            );
            ui.add_space(4.0);
            egui::Frame::NONE
                .fill(pal.scope_bg)
                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                .inner_margin(egui::Margin::same(2))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("lt_starter_scroll")
                        .max_height(295.0 * sc)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            for i in 0..crate::starter::STARTER_KIT_COUNT {
                                let name = starters
                                    .get(i)
                                    .map(|ins| ins.name.as_str())
                                    .unwrap_or("Starter");
                                let sel = i == state.selected;
                                let (rr, resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width() - 4.0, row_h),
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
                                    } else {
                                        pal.scope_bg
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
                                    egui::StrokeKind::Inside,
                                );
                                p.text(
                                    Pos2::new(rr.min.x + 8.0, rr.center().y),
                                    Align2::LEFT_CENTER,
                                    format!("{:02}  {name}", i + 1),
                                    font_mono(fs - 0.3),
                                    if sel { pal.yellow } else { pal.lgray },
                                );
                                if resp.double_clicked() {
                                    *act = Some(Action::StarterLayerAdd(i));
                                } else if resp.clicked() {
                                    *act = Some(Action::StarterLayerSelect(i));
                                }
                            }
                        });
                });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if bevel_button(
                    ui,
                    "PREVIEW [Space]",
                    pal,
                    false,
                    Some(pal.white),
                    None,
                    Vec2::new(124.0 * sc, 21.0 * sc),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::StarterLayerPreview);
                }
                if bevel_button(
                    ui,
                    "ADD LAYER [Enter]",
                    pal,
                    true,
                    Some(pal.white),
                    None,
                    Vec2::new(136.0 * sc, 21.0 * sc),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::StarterLayerAdd(state.selected));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CLOSE [Esc]",
                        pal,
                        false,
                        None,
                        None,
                        Vec2::new(96.0 * sc, 21.0 * sc),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::StarterLayerCancel);
                    }
                });
            });
            ui.label(
                egui::RichText::new(
                    "Up/Down/wheel choose  Space preview  Enter/ADD adds  Esc closes",
                )
                .font(font_ui(fs - 1.2))
                .color(mix(pal.lblue, pal.lgray, 0.35)),
            );
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::StarterLayerCancel);
    }
    false
}

pub(super) fn draw_pattern_tools(
    ctx: &egui::Context,
    app: &App,
    state: &PatternToolsState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let bh = (21.0 * sc).round();
    let title = match app.pattern.sel {
        Some(sel) => {
            let (r0, r1, c0, c1) = sel.bounds();
            format!(
                "PATTERN TOOLS   SELECTION {} ROWS x {} CH",
                r1 - r0 + 1,
                c1 - c0 + 1
            )
        }
        None => "PATTERN TOOLS   NO SELECTION".into(),
    };
    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_pat_tools",
        &title,
        Vec2::new(620.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            let tools = crate::ui::pattern_tools::TOOLS;
            let list_w = (200.0 * sc).round();
            let pt_prev_h = sibling_pair_heights(ctx, "lt_pat_tools_pair_h");
            let mut pt_l_h = 0.0_f32;
            let mut pt_r_h = 0.0_f32;
            ui.horizontal_top(|ui| {
                // Left tool list
                egui::Frame::NONE
                    .fill(pal.scope_bg)
                    .stroke(Stroke::new(1.0_f32, pal.panel_line))
                    .inner_margin(egui::Margin::same(2))
                    .show(ui, |ui| {
                        ui.set_min_height((pt_prev_h.1 - 4.0).max(0.0));
                        let inner_h = ui
                            .vertical(|ui| {
                                ui.set_width(list_w - 4.0);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                for (idx, def) in tools.iter().enumerate() {
                                    let selected = idx == state.tool_index;
                                    let (rr, resp) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), (23.0 * sc).round()),
                                        Sense::click(),
                                    );
                                    let p = ui.painter();
                                    p.rect_filled(
                                        rr,
                                        0.0,
                                        if selected {
                                            pal.select_bg
                                        } else if resp.hovered() {
                                            pal.btn_bg_hover
                                        } else if idx % 2 == 0 {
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
                                            if selected || resp.hovered() {
                                                pal.yellow
                                            } else {
                                                pal.panel_line_dim
                                            },
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    p.text(
                                        Pos2::new(rr.min.x + 8.0, rr.center().y),
                                        Align2::LEFT_CENTER,
                                        format!("{} {}", idx + 1, def.name),
                                        font_ui_bold(fs - 0.5),
                                        if selected { pal.yellow } else { pal.white },
                                    );
                                    if resp.clicked() {
                                        *act = Some(Action::PatternToolSelect(idx));
                                    }
                                }
                            })
                            .response
                            .rect
                            .height();
                        pt_l_h = inner_h + 4.0;
                    });

                // Right detail panel
                let rw = (ui.available_width() - 4.0).max(200.0);
                egui::Frame::NONE
                    .fill(pal.panel_bg)
                    .stroke(Stroke::new(1.0_f32, pal.panel_line))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_min_height((pt_prev_h.0 - 16.0).max(0.0));
                        let inner_h = ui
                            .vertical(|ui| {
                                ui.set_width((rw - 16.0).max(180.0));
                                let def = state.tool();
                                ui.label(
                                    egui::RichText::new(def.name)
                                        .font(font_ui_bold(fs + 0.5))
                                        .color(pal.yellow),
                                );
                                ui.label(
                                    egui::RichText::new(def.desc)
                                        .font(font_ui(fs - 0.5))
                                        .color(pal.lgray),
                                );
                                ui.add_space(4.0);
                                let (sel_line, sel_col) = match app.pattern.sel {
                                    Some(sel) => {
                                        let (r0, r1, c0, c1) = sel.bounds();
                                        (
                                            format!(
                                                "Selection rows {:02X}-{:02X}, ch {:02X}-{:02X}",
                                                r0,
                                                r1,
                                                c0 + 1,
                                                c1 + 1
                                            ),
                                            pal.lcyan,
                                        )
                                    }
                                    None => (
                                        "No block selection - Esc, then Shift+Arrows".into(),
                                        pal.lred,
                                    ),
                                };
                                ui.label(
                                    egui::RichText::new(sel_line)
                                        .font(font_mono(fs - 0.5))
                                        .color(sel_col),
                                );
                                ui.add_space(8.0);
                                if def.controls.is_empty() {
                                    ui.label(
                                        egui::RichText::new(
                                            "No parameters - Enter applies to the selection.",
                                        )
                                        .font(font_ui(fs - 0.8))
                                        .color(mix(pal.lblue, pal.lgray, 0.35)),
                                    );
                                }
                                for (ci, ctrl) in def.controls.iter().enumerate() {
                                    let active = ci == state.active_control;
                                    let val_txt = PatternToolsState::format_param(
                                        ctrl.param,
                                        state.get_param(ctrl.param),
                                    );
                                    ui.horizontal(|ui| {
                                        ui.add_sized(
                                            [160.0 * sc, bh],
                                            egui::Label::new(
                                                egui::RichText::new(format!(
                                                    "{}{}",
                                                    if active { "> " } else { "  " },
                                                    ctrl.label
                                                ))
                                                .font(font_ui_bold(fs - 0.5))
                                                .color(if active { pal.yellow } else { pal.lblue }),
                                            ),
                                        );
                                        if bevel_button(
                                            ui,
                                            "-",
                                            pal,
                                            false,
                                            None,
                                            None,
                                            Vec2::new(22.0 * sc, bh),
                                            fs,
                                        )
                                        .clicked()
                                        {
                                            *act = Some(Action::PatternToolStep(
                                                ctrl.param.index(),
                                                -1,
                                            ));
                                        }
                                        let (vr, _) = ui.allocate_exact_size(
                                            Vec2::new(72.0 * sc, bh),
                                            Sense::hover(),
                                        );
                                        let vp = ui.painter();
                                        vp.rect_filled(vr, 0.0, pal.scope_bg);
                                        vp.rect_stroke(
                                            vr,
                                            0.0,
                                            Stroke::new(
                                                1.0_f32,
                                                if active {
                                                    pal.yellow
                                                } else {
                                                    pal.panel_line_dim
                                                },
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        vp.text(
                                            vr.center(),
                                            Align2::CENTER_CENTER,
                                            val_txt,
                                            font_mono(fs - 0.3),
                                            if active { pal.yellow } else { pal.white },
                                        );
                                        if bevel_button(
                                            ui,
                                            "+",
                                            pal,
                                            false,
                                            None,
                                            None,
                                            Vec2::new(22.0 * sc, bh),
                                            fs,
                                        )
                                        .clicked()
                                        {
                                            *act = Some(Action::PatternToolStep(
                                                ctrl.param.index(),
                                                1,
                                            ));
                                        }
                                    });
                                    ui.add_space(3.0);
                                }
                                if !state.message.is_empty() {
                                    ui.add_space(6.0);
                                    ui.label(
                                        egui::RichText::new(&state.message)
                                            .font(font_ui(fs - 0.8))
                                            .color(pal.lred),
                                    );
                                }
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(
                                        "All pattern tools need a block selection.",
                                    )
                                    .font(font_ui(fs - 1.2))
                                    .color(mix(pal.lblue, pal.dgray, 0.4)),
                                );
                            })
                            .response
                            .rect
                            .height();
                        pt_r_h = inner_h + 16.0;
                    });
            });
            store_sibling_pair_heights(ctx, "lt_pat_tools_pair_h", pt_prev_h, pt_l_h, pt_r_h);

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if bevel_button(
                    ui,
                    "APPLY [Enter]",
                    pal,
                    true,
                    Some(pal.white),
                    None,
                    Vec2::new(128.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::PatternToolApply);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CLOSE [Esc]",
                        pal,
                        false,
                        None,
                        None,
                        Vec2::new(100.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::PatternToolCancel);
                    }
                });
            });
            ui.label(
                egui::RichText::new(
                    "Up/Down tool  Tab control  Left/Right adjust  Enter apply  Esc close",
                )
                .font(font_ui(fs - 1.2))
                .color(mix(pal.lblue, pal.lgray, 0.35)),
            );
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::PatternToolCancel);
    }
    false
}

pub(super) fn draw_fx_assist(
    ctx: &egui::Context,
    app: &App,
    state: &FxAssistState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let mono_fs = (9.5 * sc).clamp(8.5, 11.5);
    let bh = (20.0 * sc).round();
    let defs = fx_assist::defs();
    let def = state.def();
    let title = if let Some(ctx_g) = state.grid {
        format!(
            "FX ASSIST   GRID {}   COL {:02X}   PAGE {}  STEP {:02X}",
            ctx_g.grid + 1,
            ctx_g.col + 1,
            ctx_g.page + 1,
            ctx_g.step
        )
    } else {
        format!(
            "FX ASSIST   PATTERN {:02X}   ROW {:02X}   CH {:02X}",
            state.target_pat,
            state.target_row,
            state.target_ch + 1
        )
    };
    let cell_code = if def.effect == 0 && state.param == 0 {
        "---".to_string()
    } else {
        format!("{}{:02X}", effect_to_char(def.effect), state.param)
    };

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_fx",
        &title,
        Vec2::new(684.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            let list_w = (324.0 * sc).round();
            let panel_h = (268.0 * sc).round();
            let fx_prev_h = sibling_pair_heights(ctx, "lt_fx_pair_h");
            let mut fx_l_h = 0.0_f32;
            let mut fx_r_h = 0.0_f32;
            ui.horizontal_top(|ui| {
                // Left 2-column effect catalog with category color stripe.
                egui::Frame::NONE
                    .fill(pal.panel_bg)
                    .stroke(Stroke::new(1.0_f32, pal.panel_line))
                    .inner_margin(egui::Margin::same(4))
                    .show(ui, |ui| {
                        ui.set_min_height((fx_prev_h.1 - 8.0).max(0.0));
                        let inner_h = ui.vertical(|ui| {
                        ui.set_width(list_w - 8.0);
                        ui.label(egui::RichText::new("EFFECTS").font(font_ui_bold(fs - 0.5)).color(pal.lblue));
                        egui::ScrollArea::vertical()
                            .id_salt("lt_fx_list")
                            .max_height(panel_h - 18.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                let gap = 3.0;
                                let col_w = ((ui.available_width() - gap - 4.0) * 0.5).floor();
                                let rows = fx_assist::LIST_ROWS.max(defs.len().div_ceil(2));
                                let row_h = (15.5 * sc).round();
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for col in 0..2 {
                                        ui.vertical(|ui| {
                                            ui.set_width(col_w);
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            for row in 0..rows {
                                                let idx = col * rows + row;
                                                let Some(d) = defs.get(idx) else {
                                                    break;
                                                };
                                                let sel = idx == state.def_index;
                                                let cat_col = mapped(app.theme, fx_assist::category_color(d.category));
                                                let (rr, resp) = ui.allocate_exact_size(Vec2::new(col_w, row_h), Sense::click());
                                                let p = ui.painter();
                                                let bg = if sel {
                                                    pal.select_bg
                                                } else if resp.hovered() {
                                                    pal.btn_bg_hover
                                                } else if col == 0 {
                                                    mix(pal.scope_bg, pal.panel_bg, 0.4)
                                                } else {
                                                    pal.panel_bg
                                                };
                                                p.rect_filled(rr, 0.0, bg);
                                                p.rect_stroke(rr, 0.0, Stroke::new(1.0_f32, if sel || resp.hovered() { pal.yellow } else { pal.panel_line_dim }), egui::StrokeKind::Inside);
                                                p.rect_filled(Rect::from_min_size(Pos2::new(rr.min.x + 1.0, rr.min.y + 2.0), Vec2::new(3.0, rr.height() - 4.0)), 0.0, cat_col);
                                                let fg = if sel {
                                                    pal.yellow
                                                } else if d.fixed_hi.is_some() {
                                                    cat_col
                                                } else {
                                                    pal.white
                                                };
                                                p.with_clip_rect(rr.shrink(2.0)).text(
                                                    Pos2::new(rr.min.x + 7.0, rr.center().y),
                                                    Align2::LEFT_CENTER,
                                                    format!("{} {}", d.code, d.name),
                                                    font_mono((mono_fs - 0.5).max(8.0)),
                                                    fg,
                                                );
                                                if resp.clicked() {
                                                    *act = Some(Action::FxAssistSelect(idx));
                                                }
                                            }
                                        });
                                    }
                                });
                            });
                        }).response.rect.height();
                        fx_l_h = inner_h + 8.0;
                    });

                // Right detail panel.
                let rw = (ui.available_width() - 4.0).max(260.0);
                egui::Frame::NONE
                    .fill(pal.panel_bg)
                    .stroke(Stroke::new(1.0_f32, pal.panel_line))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_min_height((fx_prev_h.0 - 16.0).max(0.0));
                        let inner_h = ui.vertical(|ui| {
                        ui.set_width((rw - 16.0).max(240.0));
                        let cat_col = mapped(app.theme, fx_assist::category_color(def.category));

                        // Header with code badge, name, category, and CELL readout.
                        ui.horizontal(|ui| {
                            let (br, _) = ui.allocate_exact_size(Vec2::new(34.0 * sc, 24.0 * sc), Sense::hover());
                            let bp = ui.painter();
                            bp.rect_filled(br, 0.0, mix(pal.scope_bg, pal.blue, 0.35));
                            bp.rect_stroke(br, 0.0, Stroke::new(1.0_f32, cat_col), egui::StrokeKind::Inside);
                            bp.text(br.center(), Align2::CENTER_CENTER, def.code, font_mono(fs + 0.5), pal.yellow);
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new(def.name).font(font_ui_bold(fs + 0.8)).color(pal.yellow));
                                ui.label(egui::RichText::new(def.category).font(font_ui_bold(fs - 1.2)).color(cat_col));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(format!("CELL {cell_code}")).font(font_mono(fs + 0.5)).color(pal.lcyan));
                            });
                        });
                        ui.add_space(3.0);
                        ui.label(egui::RichText::new(def.desc).font(font_ui(fs - 0.5)).color(pal.lgray));
                        ui.add_space(4.0);

                        // Parameter controls with draggable sliders respecting ctrl.step & fraction chips.
                        let nctl = state.step_count();
                        let active_ci = state.active_control.min(nctl.saturating_sub(1));
                        for ci in 0..nctl {
                            let cdef = &def.controls[ci];
                            let is_active = ci == active_ci;
                            let val = cdef.field.get(state.param);
                            let vtxt = fx_assist::format_control_value(def, cdef, val);
                            let max_v = cdef.field.max().max(1);
                            let step = cdef.step.max(1) as i32;

                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("{}{}", if is_active { "> " } else { "  " }, cdef.label))
                                        .font(font_ui_bold(fs - 0.5))
                                        .color(if is_active { pal.yellow } else { pal.lblue }),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(
                                        egui::RichText::new(vtxt)
                                            .font(font_mono(fs - 0.5))
                                            .color(if is_active { pal.white } else { pal.lgray }),
                                    );
                                });
                            });
                            ui.horizontal(|ui| {
                                if bevel_button(ui, "-", pal, false, None, None, Vec2::new(26.0 * sc, bh - 2.0), fs - 0.5).clicked() {
                                    *act = Some(Action::FxAssistStep(ci, -step));
                                }
                                let sl_w = (ui.available_width() - 32.0 * sc).max(80.0);
                                let (sr, s_resp) = ui.allocate_exact_size(Vec2::new(sl_w, (14.0 * sc).round()), Sense::click_and_drag());
                                let sp = ui.painter();
                                sp.rect_filled(sr, 0.0, pal.scope_bg);
                                sp.rect_stroke(sr, 0.0, Stroke::new(1.0_f32, if is_active { pal.yellow } else { pal.panel_line_dim }), egui::StrokeKind::Inside);
                                for k in 1..4 {
                                    let gx = sr.min.x + sr.width() * (k as f32 / 4.0);
                                    sp.line_segment([Pos2::new(gx, sr.max.y - 3.0), Pos2::new(gx, sr.max.y - 1.0)], Stroke::new(1.0_f32, pal.panel_line_dim));
                                }
                                let frac = (val as f32 / max_v as f32).clamp(0.0, 1.0);
                                let fill_w = (frac * (sr.width() - 2.0)).round();
                                if fill_w > 0.0 {
                                    sp.rect_filled(
                                        Rect::from_min_size(Pos2::new(sr.min.x + 1.0, sr.min.y + 1.0), Vec2::new(fill_w, sr.height() - 2.0)),
                                        0.0,
                                        if is_active { pal.lcyan } else { mix(pal.scope_bg, pal.lblue, 0.7) },
                                    );
                                }
                                let tx = (sr.min.x + fill_w - 2.5).clamp(sr.min.x, sr.max.x - 5.0);
                                sp.rect_filled(
                                    Rect::from_min_size(Pos2::new(tx, sr.min.y - 1.0), Vec2::new(5.0, sr.height() + 2.0)),
                                    0.0,
                                    if is_active { pal.yellow } else { pal.lblue },
                                );
                                if s_resp.clicked() || s_resp.dragged() {
                                    if let Some(pos) = s_resp.interact_pointer_pos() {
                                        let f = ((pos.x - sr.min.x) / sr.width().max(1.0)).clamp(0.0, 1.0);
                                        let raw = (f * max_v as f32).round() as i32;
                                        let snapped = ((raw + step / 2) / step) * step;
                                        *act = Some(Action::FxAssistSetControl(ci, snapped.clamp(0, max_v as i32) as u8));
                                    }
                                }
                                if bevel_button(ui, "+", pal, false, None, None, Vec2::new(26.0 * sc, bh - 2.0), fs - 0.5).clicked() {
                                    *act = Some(Action::FxAssistStep(ci, step));
                                }
                            });
                            let fracs = fx_assist::fraction_presets(max_v);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(3.0, 2.0);
                                for fv in fracs {
                                    let chip_lbl = fx_assist::fraction_chip_label(cdef.field, fv, max_v);
                                    if bevel_button(ui, &chip_lbl, pal, fv == val, Some(pal.lgray), None, Vec2::new(48.0 * sc, (16.0 * sc).round()), fs - 1.4).clicked() {
                                        *act = Some(Action::FxAssistSetControl(ci, fv));
                                    }
                                }
                            });
                            ui.add_space(3.0);
                        }

                        // Curated quick presets.
                        let presets = fx_assist::presets_for(state.def_index);
                        if !presets.is_empty() {
                            ui.label(egui::RichText::new("QUICK PRESETS").font(font_ui_bold(fs - 0.8)).color(pal.lblue));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
                                for (pval, plbl) in presets.iter().take(6) {
                                    if bevel_button(ui, plbl, pal, *pval == state.param, Some(pal.white), None, Vec2::new(42.0 * sc, (18.0 * sc).round()), fs - 1.0).clicked() {
                                        *act = Some(Action::FxAssistSetParam(*pval));
                                    }
                                }
                            });
                            ui.add_space(4.0);
                        }

                        // Live result summary box.
                        egui::Frame::NONE
                            .fill(pal.scope_bg)
                            .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                            .inner_margin(egui::Margin::same(6))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width() - 4.0);
                                ui.label(
                                    egui::RichText::new(format!("RESULT  {cell_code}   {}", fx_assist::effect_summary(def, state.param)))
                                        .font(font_mono(fs - 0.5))
                                        .color(pal.lcyan),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "TARGET  Pattern {:02X}  Row {:02X}  Ch {:02X}",
                                        state.target_pat,
                                        state.target_row,
                                        state.target_ch + 1
                                    ))
                                    .font(font_mono(mono_fs - 0.3))
                                    .color(mix(pal.lblue, pal.lgray, 0.45)),
                                );
                                ui.label(
                                    egui::RichText::new("Sliders, +/-, chips and presets update the result live.")
                                        .font(font_ui(fs - 1.2))
                                        .color(mix(pal.lblue, pal.dgray, 0.4)),
                                );
                            });
                        }).response.rect.height();
                        fx_r_h = inner_h + 16.0;
                    });
            });
            store_sibling_pair_heights(ctx, "lt_fx_pair_h", fx_prev_h, fx_l_h, fx_r_h);

            ui.add_space(5.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if bevel_button(
                    ui,
                    "APPLY [Enter]",
                    pal,
                    true,
                    Some(pal.white),
                    None,
                    Vec2::new(98.0 * sc, bh),
                    fs - 0.6,
                )
                .clicked()
                {
                    *act = Some(Action::FxAssistApply);
                }
                if bevel_button(
                    ui,
                    "APPLY+NEXT [Shift+Enter]",
                    pal,
                    false,
                    Some(pal.white),
                    None,
                    Vec2::new(156.0 * sc, bh),
                    fs - 0.6,
                )
                .clicked()
                {
                    *act = Some(Action::FxAssistApplyNext);
                }
                if bevel_button(
                    ui,
                    "CLEAR FX",
                    pal,
                    false,
                    Some(pal.lred),
                    None,
                    Vec2::new(72.0 * sc, bh),
                    fs - 0.6,
                )
                .clicked()
                {
                    *act = Some(Action::FxAssistClear);
                }
                if bevel_button(
                    ui,
                    "CLOSE",
                    pal,
                    false,
                    None,
                    None,
                    Vec2::new(60.0 * sc, bh),
                    fs - 0.6,
                )
                .clicked()
                {
                    *act = Some(Action::FxAssistCancel);
                }
                if bevel_button(
                    ui,
                    "TEST [Space]",
                    pal,
                    app.fx_assist_preview_active,
                    Some(if app.fx_assist_preview_active {
                        pal.yellow
                    } else {
                        pal.white
                    }),
                    None,
                    Vec2::new(92.0 * sc, bh),
                    fs - 0.6,
                )
                .clicked()
                {
                    *act = Some(Action::FxAssistPreview);
                }
                if bevel_button(
                    ui,
                    "AUTO [A]",
                    pal,
                    app.fx_assist_auto_preview,
                    Some(if app.fx_assist_auto_preview {
                        pal.yellow
                    } else {
                        pal.white
                    }),
                    None,
                    Vec2::new(68.0 * sc, bh),
                    fs - 0.6,
                )
                .clicked()
                {
                    *act = Some(Action::FxAssistAutoPreview);
                }
            });
            ui.label(
                egui::RichText::new("Up/Down effect  Tab field  Left/Right step  Wheel adjust  1-5 quick  Space test  A auto")
                    .font(font_ui(fs - 1.2))
                    .color(mix(pal.lblue, pal.lgray, 0.35)),
            );
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::FxAssistCancel);
    }
    false
}
