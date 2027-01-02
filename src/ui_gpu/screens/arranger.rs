//! Native real-resolution Retro Arcade Song Arranger screen (`ARRANGER` / `Ctrl+Shift+M`).
//!
//! Renders the song arrangement as a tactile cartridge deck with mini 16-step
//! pitch silhouettes colored by pattern (synth lanes keep their voice color),
//! voice-typed channel headers with live micro-oscilloscopes, clickable
//! song-energy skyline & vertical rail, drag-to-reorder slot rows, live playhead
//! sweep, and full keyboard/mouse parity with every existing action.

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::engine::{Engine, PlayMode};
use crate::model::{LaneRef, Module, NOTE_OFF};
use crate::synth::SoundModel;
use crate::ui::app::{Action, App, Screen, FOLLOW_PAUSED_HINT};
use crate::ui::layout::ARR_SLOT_MENU_COUNT;

use crate::ui_gpu::channel_header::{self, MIX_ROW_COLLAPSED_ID};
use crate::ui_gpu::theme::{
    classic_pattern_color, font_mono, font_ui, font_ui_bold, mapped, mix, snap_px, snap_rect,
    Palette,
};
use crate::ui_gpu::widgets::{bevel_button, popup_menu, scroll_wheel_steps};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArrVoice {
    None,
    Acid,
    Sid,
    Sample,
}

impl ArrVoice {
    fn tag(self) -> &'static str {
        match self {
            ArrVoice::Acid => "L3",
            ArrVoice::Sid => "SID",
            ArrVoice::Sample => "SMP",
            ArrVoice::None => "",
        }
    }

    /// Cartridge accent. Synth lanes keep their voice color; sample and empty
    /// lanes take the classic pattern color, the same rule as the ORDER strip's
    /// cells, so rows read in the per-pattern palette instead of one flat sample color.
    fn cell_accent(self, theme: crate::ui::theme::Theme, pal: &Palette, pat_idx: usize) -> Color32 {
        match self {
            ArrVoice::Acid => mapped(theme, 0xFF8833),
            ArrVoice::Sid => pal.lcyan,
            ArrVoice::Sample | ArrVoice::None => classic_pattern_color(theme, pat_idx),
        }
    }
}

/// Resolution of the mini pitch silhouette in [`LaneSummary::steps`].
const LANE_STEPS: usize = 16;

struct LaneSummary {
    note_count: usize,
    total_rows: usize,
    voice: ArrVoice,
    /// 16-step mini pitch-height silhouette (`Some(0.0..=1.0)` when a note hits in bucket).
    steps: [Option<f32>; LANE_STEPS],
}

fn instrument_voice(module: &Module, inst_1based: u16) -> ArrVoice {
    if inst_1based == 0 {
        return ArrVoice::None;
    }
    let Some(ins) = module.instruments.get((inst_1based - 1) as usize) else {
        return ArrVoice::None;
    };
    if ins.samples.iter().any(|s| {
        s.generator
            .as_deref()
            .is_some_and(|g| g.model == SoundModel::Acid)
    }) {
        ArrVoice::Acid
    } else if ins.sid.is_some()
        || ins.samples.iter().any(|s| {
            s.generator
                .as_deref()
                .is_some_and(|g| g.model == SoundModel::Sid)
        })
    {
        ArrVoice::Sid
    } else {
        ArrVoice::Sample
    }
}

fn analyze_lane(module: &Module, pat_idx: usize, ch: usize, channels: usize) -> LaneSummary {
    let mut note_count = 0usize;
    let mut steps = [None; LANE_STEPS];
    let mut voice = ArrVoice::None;
    let Some(pat) = module.pattern_at(pat_idx) else {
        return LaneSummary {
            note_count: 0,
            total_rows: 1,
            voice,
            steps,
        };
    };
    let rows = pat.rows.max(1);
    for r in 0..rows {
        let cell = pat.get(r, ch, channels);
        if voice == ArrVoice::None && cell.instrument > 0 {
            voice = instrument_voice(module, cell.instrument);
        }
        if cell.note > 0 && cell.note < NOTE_OFF {
            note_count += 1;
            let bi = (r * LANE_STEPS / rows).min(LANE_STEPS - 1);
            let pitch = ((cell.note as f32 - 24.0) / 60.0).clamp(0.15, 1.0);
            steps[bi] = Some(steps[bi].map_or(pitch, |p: f32| p.max(pitch)));
        }
    }
    LaneSummary {
        note_count,
        total_rows: rows,
        voice,
        steps,
    }
}

fn slot_energy(module: &Module, slot: usize, channels: usize) -> f32 {
    let mut hits = 0usize;
    let mut active_rows = 0usize;
    for ch in 0..channels {
        let lane = module.lane_ref(slot, ch);
        let pat_idx = match lane {
            LaneRef::Off => continue,
            LaneRef::Primary => module.pattern_for_order(slot),
            LaneRef::Pattern(p) => p as usize,
        };
        if let Some(pat) = module.pattern_at(pat_idx) {
            active_rows = active_rows.max(pat.rows.max(1));
            for r in 0..pat.rows {
                let c = pat.get(r, ch, channels);
                if c.note > 0 && c.note < NOTE_OFF {
                    hits += 1;
                }
            }
        }
    }
    let denom = (channels * (active_rows / 4).max(4)).max(1) as f32;
    (hits as f32 / denom).clamp(0.0, 1.0)
}

/// Radius of the vector override star that precedes the `Pxx` stamp on lane overrides.
const OVERRIDE_STAR_R: f32 = 2.75;

/// Crisp 6-spoke override star. ProFont's `*` is a hairline mark above cap height
/// that anti-aliases away at UI sizes, so the marker is drawn as vector strokes
/// (the same approach as the replaced glyphs in `widgets`).
fn draw_override_star(p: &egui::Painter, center: Pos2, color: Color32) {
    let r = OVERRIDE_STAR_R;
    let stroke = Stroke::new(1.0_f32, color);
    for (dx, dy) in [
        (1.0_f32, 0.0_f32),
        (0.5_f32, 0.866_f32),
        (-0.5_f32, 0.866_f32),
    ] {
        p.line_segment(
            [
                Pos2::new(center.x - dx * r, center.y - dy * r),
                Pos2::new(center.x + dx * r, center.y + dy * r),
            ],
            stroke,
        );
    }
}

/// Draw a cartridge block representing one `(slot, channel)` lane cell.
#[allow(clippy::too_many_arguments)]
fn draw_cartridge_cell(
    p: &egui::Painter,
    rect: Rect,
    lane: LaneRef,
    pat_idx: usize,
    summary: &LaneSummary,
    selected: bool,
    hovered: bool,
    is_playing_slot: bool,
    vu: f32,
    reduced_motion: bool,
    theme: crate::ui::theme::Theme,
    pal: &Palette,
    mono_fs: f32,
) {
    let label_fs = (mono_fs - 1.0).max(7.5);
    match lane {
        LaneRef::Off => {
            let bg = if selected {
                pal.select_bg
            } else {
                mix(
                    pal.scope_bg,
                    pal.red,
                    if pal.is_light { 0.08 } else { 0.14 },
                )
            };
            p.rect_filled(rect, 0.0, bg);
            // Subtle hazard diagonal ticks for muted/locked lane bays.
            let stripe_col = mix(bg, pal.red, if pal.is_light { 0.18 } else { 0.24 });
            let step = 8.0_f32;
            let mut sx = rect.min.x - rect.height();
            while sx < rect.max.x {
                let x0 = sx.max(rect.min.x);
                let y0 = rect.min.y + (x0 - sx);
                let x1 = (sx + rect.height()).min(rect.max.x);
                let y1 = rect.min.y + (x1 - sx);
                if x1 > x0 && y1 <= rect.max.y {
                    p.line_segment(
                        [Pos2::new(x0, y0), Pos2::new(x1, y1)],
                        Stroke::new(1.0_f32, stripe_col),
                    );
                }
                sx += step;
            }
            p.rect_stroke(
                rect,
                0.0,
                Stroke::new(
                    1.0_f32,
                    if selected {
                        pal.yellow
                    } else if hovered {
                        pal.white
                    } else {
                        mix(pal.panel_line_dim, pal.red, 0.35)
                    },
                ),
                egui::StrokeKind::Inside,
            );
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "OFF",
                font_mono(label_fs),
                if selected { pal.yellow } else { pal.lred },
            );
        }
        LaneRef::Primary | LaneRef::Pattern(_) => {
            let is_override = matches!(lane, LaneRef::Pattern(_));
            let accent = summary.voice.cell_accent(theme, pal, pat_idx);
            let empty = summary.note_count == 0 && !is_override;
            let pulse = if is_playing_slot && !reduced_motion && !empty {
                (vu * 0.42).clamp(0.0, 0.42)
            } else {
                0.0
            };

            if empty {
                let bg = if selected {
                    pal.select_bg
                } else {
                    mix(
                        pal.scope_bg,
                        pal.panel_bg2,
                        if pal.is_light { 0.35 } else { 0.25 },
                    )
                };
                p.rect_filled(rect, 0.0, bg);
                p.rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(
                        1.0_f32,
                        if selected {
                            pal.yellow
                        } else if hovered {
                            pal.white
                        } else {
                            pal.panel_line_dim
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                // Quiet recessed bay dots (zero repeated Pxx clutter!).
                let dot_col = mix(bg, pal.dgray, if pal.is_light { 0.45 } else { 0.38 });
                let dots = 3;
                for di in 0..dots {
                    let frac = (di as f32 + 1.0) / (dots as f32 + 1.0);
                    p.rect_filled(
                        Rect::from_center_size(
                            Pos2::new(rect.min.x + rect.width() * frac, rect.center().y),
                            Vec2::splat(2.0),
                        ),
                        0.0,
                        dot_col,
                    );
                }
                if hovered || selected {
                    p.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        format!("P{pat_idx:02X}"),
                        font_mono(label_fs),
                        if selected { pal.yellow } else { pal.dgray },
                    );
                }
                return;
            }

            let density =
                (summary.note_count as f32 / (summary.total_rows as f32 * 0.40)).clamp(0.18, 1.0);
            // Same curve as the ORDER strip cells; overrides run a step hotter so
            // they stand out from the row's primary pattern color.
            let tint_amt = if is_override {
                0.26 + density * 0.22 + pulse * 0.55
            } else {
                0.14 + density * 0.24 + pulse * 0.55
            };
            let bg = if selected {
                mix(pal.select_bg, accent, 0.25)
            } else {
                mix(pal.scope_bg, accent, tint_amt.clamp(0.14, 0.68))
            };
            p.rect_filled(rect, 0.0, bg);

            // Cartridge top bevel & bottom shadow for physical arcade block feel.
            let bevel_hi = if is_override || (is_playing_slot && pulse > 0.12) {
                mix(accent, pal.white, if pal.is_light { 0.0 } else { 0.45 })
            } else {
                mix(accent, pal.white, if pal.is_light { 0.0 } else { 0.18 })
            };
            p.line_segment(
                [
                    rect.left_top() + Vec2::new(1.0, 0.5),
                    rect.right_top() + Vec2::new(-1.0, 0.5),
                ],
                Stroke::new(if is_override { 2.0_f32 } else { 1.0_f32 }, bevel_hi),
            );
            // Left voice stripe inside the cartridge.
            p.rect_filled(
                Rect::from_min_size(
                    rect.min,
                    Vec2::new(if is_override { 3.5 } else { 2.5 }, rect.height()),
                ),
                0.0,
                accent,
            );

            // Mini pitch-mapped piano-roll silhouette bars beside the left stamp.
            let bar_area = Rect::from_min_max(
                Pos2::new(rect.min.x + 42.0, rect.min.y + 3.0),
                Pos2::new(rect.max.x - 4.0, rect.max.y - 3.0),
            );
            if bar_area.width() >= 18.0 && bar_area.height() >= 5.0 {
                // All 16 steps while bars stay legible; fold pairs into 8 on narrow cells.
                let full_bw = (bar_area.width() - (LANE_STEPS - 1) as f32) / LANE_STEPS as f32;
                let fold = if full_bw >= 4.0 { 1 } else { 2 };
                let cols = LANE_STEPS / fold;
                let bw = ((bar_area.width() - (cols - 1) as f32) / cols as f32).max(1.5);
                let step_col = mix(
                    accent,
                    pal.white,
                    if pal.is_light {
                        0.0
                    } else {
                        0.25 + pulse * 0.5
                    },
                );
                let ghost_col = mix(bg, accent, if pal.is_light { 0.18 } else { 0.12 });
                for (ci, chunk) in summary.steps.chunks_exact(fold).enumerate() {
                    let bx = bar_area.min.x + ci as f32 * (bw + 1.0);
                    let pitch = chunk
                        .iter()
                        .filter_map(|step| *step)
                        .fold(0.0_f32, f32::max);
                    if pitch > 0.0 {
                        let bh = (bar_area.height() * (0.35 + 0.65 * pitch)).round().max(2.0);
                        let by = bar_area.max.y - bh;
                        p.rect_filled(
                            Rect::from_min_size(Pos2::new(bx, by), Vec2::new(bw, bh)),
                            0.0,
                            step_col,
                        );
                    } else {
                        p.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(bx, bar_area.max.y - 1.5),
                                Vec2::new(bw, 1.5),
                            ),
                            0.0,
                            ghost_col,
                        );
                    }
                }
            }

            // Cartridge stamp: `P00`, or `*P01` (vector star) on a lane override.
            let stamp = format!("P{pat_idx:02X}");
            let label_fg = if selected {
                pal.yellow
            } else if is_override {
                mix(accent, pal.white, if pal.is_light { 0.0 } else { 0.35 })
            } else {
                pal.white
            };
            // The star and a 2px gap precede the stamp on override cartridges.
            let star_w = if is_override {
                OVERRIDE_STAR_R * 2.0 + 2.0
            } else {
                0.0
            };
            let tx = rect.min.x + 6.0 + star_w;
            if is_override {
                draw_override_star(
                    p,
                    Pos2::new(tx - 2.0 - OVERRIDE_STAR_R, rect.center().y),
                    label_fg,
                );
            }
            p.text(
                Pos2::new(tx, rect.center().y),
                Align2::LEFT_CENTER,
                stamp,
                font_mono(label_fs),
                label_fg,
            );

            // Outer border.
            let border = if selected {
                pal.yellow
            } else if hovered {
                pal.white
            } else if is_override {
                accent
            } else if is_playing_slot && pulse > 0.15 {
                mix(accent, pal.yellow, 0.5)
            } else {
                mix(pal.panel_line_dim, accent, 0.30)
            };
            p.rect_stroke(
                rect,
                0.0,
                Stroke::new(
                    if selected || is_override {
                        1.25_f32
                    } else {
                        1.0_f32
                    },
                    border,
                ),
                egui::StrokeKind::Inside,
            );
        }
    }
}

pub fn draw_arranger_screen(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) -> bool {
    let mut dirty = false;
    let mut act: Option<Action> = None;
    let mut select_cell: Option<(usize, usize)> = None;
    let mut cycle_lane: Option<(usize, usize, i32)> = None;
    let mut toggle_lane_off: Option<(usize, usize, bool)> = None;
    let mut pending_reorder: Option<(usize, usize)> = None;
    let mut open_slot_menu: Option<(usize, Pos2)> = None;
    let mut gutter_rects: Vec<(usize, Rect)> = Vec::new();
    let mut hover_info: Option<String> = None;

    let module = &eng.module;
    let orders = module.orders.len();
    let channels = module.channels.max(1);
    let slot = app.selected_order.min(orders.saturating_sub(1));
    let overrides = module.arranger_override_count();
    let has_clip = app.arranger.clip.is_some();
    let restart_pos = module.restart_pos as usize;
    let ppp = ui.ctx().pixels_per_point();

    let drag_slot_id = egui::Id::unique("lt_arr_slot_drag");

    let fs = (11.0 * sc).clamp(9.5, 13.5);
    let mono_fs = (11.0 * sc).clamp(9.5, 13.5);
    let bh = (20.0 * sc).clamp(17.0, 24.0).round();
    let wrap_tb = rect.width() < 780.0 * sc;
    let toolbar_h = if wrap_tb { bh * 2.0 + 14.0 } else { bh + 10.0 };

    // Precompute per-slot energy for both the arcade skyline & right-edge heatmap rail.
    let energies: Vec<f32> = (0..orders)
        .map(|si| slot_energy(module, si, channels))
        .collect();
    let playing_order = if eng.playing && matches!(eng.mode, PlayMode::Song | PlayMode::Jam) {
        Some(eng.song_pos)
    } else {
        None
    };

    // ── Retro Arcade Header / Action Toolbar ────────────────────────────
    let toolbar_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), toolbar_h));
    ui.painter().rect_filled(toolbar_rect, 0.0, pal.top_bar_bg);
    ui.painter().line_segment(
        [
            Pos2::new(toolbar_rect.min.x, toolbar_rect.max.y - 0.5),
            Pos2::new(toolbar_rect.max.x, toolbar_rect.max.y - 0.5),
        ],
        Stroke::new(1.0_f32, pal.panel_line),
    );

    let est_secs = module.rough_duration_secs().round().max(0.0) as u64;
    let mut tb_ui =
        ui.new_child(egui::UiBuilder::new().max_rect(toolbar_rect.shrink2(Vec2::new(6.0, 3.0))));
    let mut draw_tb = |ui: &mut Ui, act: &mut Option<Action>, dirty: &mut bool| {
        ui.spacing_mut().item_spacing = Vec2::new(3.0, 3.0);

        // Glowing LCD stage readout badge.
        let lcd_txt = format!("SLOT {:02X}/{:02X}", slot, orders.max(1));
        let (lcd_r, _) = ui.allocate_exact_size(Vec2::new(84.0 * sc, bh), Sense::hover());
        let lp = ui.painter();
        lp.rect_filled(lcd_r, 0.0, pal.scope_bg);
        lp.rect_stroke(
            lcd_r,
            0.0,
            Stroke::new(1.0_f32, pal.lblue),
            egui::StrokeKind::Inside,
        );
        lp.text(
            lcd_r.center(),
            Align2::CENTER_CENTER,
            lcd_txt,
            font_mono(mono_fs - 0.4),
            if playing_order.is_some() {
                pal.yellow
            } else {
                pal.lcyan
            },
        );

        // Song duration + restart loop pill.
        let meta_txt = format!(
            "{:02}:{:02} R{:02X}",
            est_secs / 60,
            est_secs % 60,
            restart_pos.min(0xFF)
        );
        ui.label(
            egui::RichText::new(meta_txt)
                .font(font_mono(mono_fs - 0.8))
                .color(pal.lgray),
        );
        if overrides > 0 {
            ui.label(
                egui::RichText::new(format!("*{overrides}"))
                    .font(font_mono(mono_fs - 0.5))
                    .color(pal.yellow),
            );
        }

        // Action buttons (all 11 classic actions preserved with group dividers).
        let btns: [(&str, Action, bool, Option<Color32>); 11] = [
            (
                "+New",
                Action::ArrangerInsertNewSlot,
                false,
                Some(pal.lgreen),
            ),
            ("Dup", Action::OrderAdd, false, None),
            ("Del", Action::OrderRemove, false, Some(pal.lred)),
            ("Up", Action::OrderMoveUp, false, None),
            ("Dn", Action::OrderMoveDown, false, None),
            ("Copy", Action::ArrangerCopySlot, false, None),
            ("Cut", Action::ArrangerCutSlot, false, None),
            (
                "Paste",
                Action::ArrangerPasteSlot,
                has_clip,
                if has_clip { None } else { Some(pal.dgray) },
            ),
            ("Pick", Action::ArrangerPickLane, false, Some(pal.lcyan)),
            (
                "To Pat",
                Action::ArrangerMaterializeSlot,
                false,
                Some(pal.yellow),
            ),
            ("Save", Action::SaveProject, false, None),
        ];
        for (i, (label, action, active, fg)) in btns.into_iter().enumerate() {
            if i == 0 || i == 5 || i == 8 {
                let (sep, _) = ui.allocate_exact_size(Vec2::new(4.0, bh - 4.0), Sense::hover());
                ui.painter().vline(
                    sep.center().x,
                    sep.min.y..=sep.max.y,
                    Stroke::new(1.0_f32, pal.panel_line_dim),
                );
            }
            if bevel_button(
                ui,
                label,
                pal,
                active,
                fg,
                None,
                Vec2::new(0.0, bh),
                fs - 0.6,
            )
            .clicked()
            {
                *act = Some(action);
            }
        }

        // Inline clickable Song Energy Skyline when there is spare width.
        let rem_w = ui.available_width();
        if !wrap_tb && rem_w >= 86.0 * sc && orders > 0 {
            let sky_w = rem_w.min(180.0 * sc).round();
            let (sky_r, sky_resp) = ui.allocate_exact_size(Vec2::new(sky_w, bh), Sense::click());
            let sp = ui.painter();
            sp.rect_filled(sky_r, 0.0, pal.scope_bg);
            sp.rect_stroke(
                sky_r,
                0.0,
                Stroke::new(1.0_f32, pal.panel_line_dim),
                egui::StrokeKind::Inside,
            );
            let inner = sky_r.shrink(2.0);
            let bw = (inner.width() / orders as f32).max(2.0);
            for (oi, &en) in energies.iter().enumerate() {
                let x0 = inner.min.x + (oi as f32 / orders as f32) * inner.width();
                let x1 = inner.min.x + ((oi + 1) as f32 / orders as f32) * inner.width();
                let w = (x1 - x0 - 1.0).max(1.5).min(bw);
                let h = (inner.height() * (0.14 + 0.86 * en.sqrt()))
                    .round()
                    .max(2.0);
                let is_play = playing_order == Some(oi);
                let is_sel = oi == slot;
                let col = if is_play {
                    pal.lred
                } else if is_sel {
                    pal.yellow
                } else {
                    mix(pal.lcyan, mapped(app.theme, 0xFF8833), en)
                };
                sp.rect_filled(
                    Rect::from_min_size(Pos2::new(x0, inner.max.y - h), Vec2::new(w, h)),
                    0.0,
                    col,
                );
            }
            if sky_resp.clicked() {
                if let Some(pos) = sky_resp.interact_pointer_pos() {
                    let frac = ((pos.x - inner.min.x) / inner.width().max(1.0)).clamp(0.0, 0.9999);
                    let target = (frac * orders as f32) as usize;
                    app.select_arranger_slot(target);
                    *dirty = true;
                }
            }
        }
    };
    if wrap_tb {
        tb_ui.horizontal_wrapped(|ui| draw_tb(ui, &mut act, &mut dirty));
    } else {
        tb_ui.horizontal_centered(|ui| draw_tb(ui, &mut act, &mut dirty));
    }

    // ── Sticky Grid Layout ──────────────────────────────────────────────
    let footer_h = (22.0 * sc).round();
    let grid_rect = Rect::from_min_max(
        Pos2::new(rect.min.x, toolbar_rect.max.y),
        Pos2::new(rect.max.x, rect.max.y - footer_h),
    );
    let ch_hdr_h = (19.0 * sc).round();
    let mix_row_collapsed = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(egui::Id::unique(MIX_ROW_COLLAPSED_ID)))
        .unwrap_or(false);
    let mix_h = if mix_row_collapsed {
        0.0
    } else {
        (17.0 * sc).round()
    };
    let colhead_h = ch_hdr_h + mix_h;
    let gutter_w = (62.0 * sc).clamp(54.0, 76.0).round();
    let row_h = (22.0 * sc).clamp(19.0, 26.0).round();
    let energy_rail_w = (8.0 * sc).round().max(7.0);
    let vscroll_w = (10.0 * sc).round();
    let hscroll_h = (12.0 * sc).round();

    let min_cell_w = (94.0 * sc).round();
    let tentative_body_w =
        (grid_rect.width() - gutter_w - energy_rail_w - vscroll_w - 3.0).max(min_cell_w);
    let max_fit_cols = (tentative_body_w / min_cell_w).floor().max(1.0) as usize;
    let show_hscroll = channels > max_fit_cols;
    let body_bottom = grid_rect.max.y - if show_hscroll { hscroll_h } else { 0.0 };
    let tentative_body_h = (body_bottom - (grid_rect.min.y + colhead_h)).max(row_h);
    let max_fit_rows = (tentative_body_h / row_h).floor().max(1.0) as usize;
    let show_vscroll = orders > max_fit_rows;
    let right_chrome = energy_rail_w + 1.0 + if show_vscroll { vscroll_w } else { 0.0 };
    let body_right = grid_rect.max.x - right_chrome;

    let corner_rect = Rect::from_min_size(grid_rect.min, Vec2::new(gutter_w, colhead_h));
    let cols_hdr_rect = Rect::from_min_max(
        Pos2::new(corner_rect.max.x, grid_rect.min.y),
        Pos2::new(body_right, corner_rect.max.y),
    );
    let gutter_body_rect = Rect::from_min_max(
        Pos2::new(grid_rect.min.x, corner_rect.max.y),
        Pos2::new(corner_rect.max.x, body_bottom),
    );
    let body_rect = Rect::from_min_max(
        Pos2::new(corner_rect.max.x, corner_rect.max.y),
        Pos2::new(body_right, body_bottom),
    );

    let vis_rows = (body_rect.height() / row_h).floor().max(1.0) as usize;
    let vis_cols = (body_rect.width() / min_cell_w).floor().max(1.0) as usize;
    let cell_w = if channels <= vis_cols {
        (body_rect.width() / channels as f32)
            .floor()
            .max(min_cell_w)
    } else {
        (body_rect.width() / vis_cols as f32)
            .floor()
            .max(min_cell_w)
    };

    let max_scroll_y = orders.saturating_sub(vis_rows);
    let max_scroll_x = channels.saturating_sub(vis_cols);

    // Keep active slot/channel in view when keyboard nav or follow-playback changes it.
    let nav_id = egui::Id::unique("lt_arr_last_nav");
    let cur_nav = (
        app.selected_order,
        app.cursor_channel,
        playing_order,
        app.pattern.follow_playback,
    );
    let prev_nav = ui
        .ctx()
        .data(|d| d.get_temp::<(usize, usize, Option<usize>, bool)>(nav_id));
    if prev_nav != Some(cur_nav) {
        ui.ctx().data_mut(|d| d.insert_temp(nav_id, cur_nav));
        let slot_moved = prev_nav.map(|p| p.0) != Some(app.selected_order);
        let ch_moved = prev_nav.map(|p| p.1) != Some(app.cursor_channel);
        let play_moved = prev_nav.map(|p| p.2) != Some(playing_order)
            || prev_nav.map(|p| p.3) != Some(app.pattern.follow_playback);
        if slot_moved {
            let mut s = app.arranger.scroll.min(max_scroll_y);
            if app.selected_order < s {
                s = app.selected_order;
            } else if app.selected_order >= s + vis_rows {
                s = app.selected_order + 1 - vis_rows;
            }
            app.arranger.scroll = s.min(max_scroll_y);
        }
        if app.pattern.follow_playback && play_moved {
            if let Some(po) = playing_order {
                let mut s = app.arranger.scroll.min(max_scroll_y);
                if po < s {
                    s = po;
                } else if po >= s + vis_rows {
                    s = po + 1 - vis_rows;
                }
                app.arranger.scroll = s.min(max_scroll_y);
            }
        }
        if ch_moved {
            let mut c = app.scroll_channel.min(max_scroll_x);
            if app.cursor_channel < c {
                c = app.cursor_channel;
            } else if app.cursor_channel >= c + vis_cols {
                c = app.cursor_channel + 1 - vis_cols;
            }
            app.scroll_channel = c.min(max_scroll_x);
        }
    }

    let scroll_y_idx = app.arranger.scroll.min(max_scroll_y);
    let scroll_x_idx = app.scroll_channel.min(max_scroll_x);
    let scroll_x = scroll_x_idx as f32 * cell_w;
    let scroll_y = scroll_y_idx as f32 * row_h;

    let p = ui.painter().clone();
    p.rect_filled(grid_rect, 0.0, pal.scope_bg);

    // Mouse wheel scrolling over grid.
    if app.arranger.slot_menu.is_none() && ui.rect_contains_pointer(grid_rect) {
        let (sx, sy, shift) = ui.input(|i| {
            (
                i.smooth_scroll_delta.x,
                i.smooth_scroll_delta.y,
                i.modifiers.shift,
            )
        });
        if shift && sy.abs() > 0.01 && max_scroll_x > 0 {
            let steps = scroll_wheel_steps(ui, "arr_wheel_sx", -sy);
            if steps != 0 {
                app.scroll_channel =
                    (scroll_x_idx as i32 + steps).clamp(0, max_scroll_x as i32) as usize;
                dirty = true;
            }
        } else if sx.abs() > 0.01 && max_scroll_x > 0 {
            let steps = scroll_wheel_steps(ui, "arr_wheel_x", -sx);
            if steps != 0 {
                app.scroll_channel =
                    (scroll_x_idx as i32 + steps).clamp(0, max_scroll_x as i32) as usize;
                dirty = true;
            }
        } else if sy.abs() > 0.01 && max_scroll_y > 0 {
            let steps = scroll_wheel_steps(ui, "arr_wheel_y", -sy);
            if steps != 0 {
                let next = (scroll_y_idx as i32 + steps).clamp(0, max_scroll_y as i32) as usize;
                if next != app.arranger.scroll {
                    app.arranger.scroll = next;
                    if eng.transport_playing() && app.pattern.follow_playback {
                        app.pattern.follow_playback = false;
                        app.set_status(FOLLOW_PAUSED_HINT);
                    }
                    dirty = true;
                }
            }
        }
    }

    // ── Shared Channel Header Strip (same widget as the Pattern Editor) ──
    let ch_top = cols_hdr_rect.min.y;
    let mix_top = ch_top + ch_hdr_h;
    let rows_top = mix_top + mix_h;
    let ptr_pos = ui.input(|i| i.pointer.hover_pos());
    let voice_pat = module.pattern_at(module.pattern_for_order(slot));
    let mut ch_hdr_centers: Vec<(usize, f32)> = Vec::new();
    let mut hovered_sc_arcs: Option<(usize, Option<usize>, Vec<usize>)> = None;

    // Header backgrounds (top row + mix row) match the Pattern Editor.
    let hdr_w = (body_right - (grid_rect.min.x + 1.0)).max(0.0);
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(grid_rect.min.x + 1.0, ch_top),
            Vec2::new(hdr_w, ch_hdr_h + mix_h),
        ),
        0.0,
        pal.panel_bg2,
    );
    if !mix_row_collapsed {
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(grid_rect.min.x + 1.0, mix_top),
                Vec2::new(hdr_w, mix_h),
            ),
            0.0,
            mix(pal.scope_bg, pal.panel_bg, 0.55),
        );
        p.line_segment(
            [
                Pos2::new(grid_rect.min.x + 1.0, mix_top - 0.5),
                Pos2::new(body_right, mix_top - 0.5),
            ],
            Stroke::new(1.0_f32, pal.panel_line_dim),
        );
    }
    p.line_segment(
        [
            Pos2::new(grid_rect.min.x + 1.0, rows_top - 0.5),
            Pos2::new(body_right, rows_top - 0.5),
        ],
        Stroke::new(1.0_f32, pal.panel_line),
    );
    // Sticky corner: SLOT label + the shared MIX collapse toggle.
    p.text(
        Pos2::new(corner_rect.center().x, ch_top + ch_hdr_h * 0.5),
        Align2::CENTER_CENTER,
        "SLOT",
        font_ui_bold(fs - 0.5),
        pal.yellow,
    );
    if channel_header::draw_mix_row_toggle(
        ui,
        app,
        pal,
        sc,
        corner_rect.min.x,
        gutter_w,
        ch_top,
        ch_hdr_h,
        mix_top,
        mix_h,
        mix_row_collapsed,
    ) {
        ui.ctx().data_mut(|d| {
            d.insert_temp(egui::Id::unique(MIX_ROW_COLLAPSED_ID), !mix_row_collapsed)
        });
        dirty = true;
    }

    let hdr_clip = snap_rect(cols_hdr_rect, ppp);
    let hp = p.with_clip_rect(hdr_clip);
    for ch in scroll_x_idx..channels {
        let x0 = snap_px(cols_hdr_rect.min.x + ch as f32 * cell_w - scroll_x, ppp);
        if x0 >= cols_hdr_rect.max.x {
            break;
        }
        let x1 = snap_px(
            cols_hdr_rect.min.x + (ch + 1) as f32 * cell_w - scroll_x,
            ppp,
        );
        hp.line_segment(
            [Pos2::new(x0, ch_top), Pos2::new(x0, rows_top)],
            Stroke::new(1.0_f32, pal.panel_line_dim),
        );
        let outcome = channel_header::draw_channel_header(
            ui,
            app,
            eng,
            pal,
            sc,
            channel_header::ChannelHeader {
                ch,
                x0,
                x1,
                ch_top,
                ch_hdr_h,
                mix_top,
                mix_h,
                mix_row_collapsed,
                header_slot: slot,
                voice_pat,
                clip: Some(hdr_clip),
            },
        );
        ch_hdr_centers.push((ch, outcome.center_x));
        dirty |= outcome.dirty;
        if let Some(a) = outcome.action {
            act = Some(a);
        }
        if let Some(sc_h) = outcome.hovered_sc {
            hovered_sc_arcs = Some(sc_h);
        }
        if let Some(clicked_ch) = outcome.body_click {
            app.select_arranger_cell(slot, clicked_ch);
            app.set_status(format!(
                "Selected CH{:02} in slot {:02X} - M/S: mute/solo, RT: routing, drag pan bar",
                clicked_ch + 1,
                slot
            ));
            dirty = true;
        }
    }

    // Sidechain hover connection arcs linking trigger and ducked channel headers.
    channel_header::draw_sidechain_arcs(
        ui,
        hovered_sc_arcs,
        &ch_hdr_centers,
        ch_top,
        grid_rect.min.y,
        pal,
        sc,
        app.theme,
    );

    // ── Sticky Left Slot Gutter + Cartridge Matrix Body ─────────────────
    let gp = p.with_clip_rect(snap_rect(gutter_body_rect, ppp));
    let bp = p.with_clip_rect(snap_rect(body_rect, ppp));
    let end_row = (scroll_y_idx + vis_rows + 1).min(orders);
    let dragging_from = ui.ctx().data(|d| d.get_temp::<usize>(drag_slot_id));
    let ptr_down = ui.input(|i| i.pointer.primary_down());
    let drag_ptr_pos = ui.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));

    for s_idx in scroll_y_idx..end_row {
        let y = snap_px(body_rect.min.y + s_idx as f32 * row_h - scroll_y, ppp);
        if y >= body_rect.max.y {
            break;
        }
        let is_selected_slot = s_idx == app.selected_order;
        let is_playing = playing_order == Some(s_idx);
        let is_restart = s_idx == restart_pos && orders > 0;
        let row_bg = if is_playing {
            pal.play_row_bg
        } else if is_selected_slot {
            mix(pal.panel_bg, pal.select_bg, 0.45)
        } else if s_idx % 2 == 0 {
            pal.row_even
        } else {
            pal.row_odd
        };

        let g_rect = Rect::from_min_size(
            Pos2::new(gutter_body_rect.min.x, y),
            Vec2::new(gutter_w, row_h),
        );
        gp.rect_filled(g_rect, 0.0, row_bg);
        if is_playing {
            gp.rect_filled(
                Rect::from_min_size(g_rect.min, Vec2::new(3.5, row_h)),
                0.0,
                pal.lred,
            );
            gp.text(
                Pos2::new(g_rect.min.x + 6.0, g_rect.center().y),
                Align2::LEFT_CENTER,
                "►",
                font_mono((mono_fs - 1.5).max(8.0)),
                pal.yellow,
            );
        } else if is_selected_slot {
            gp.rect_filled(
                Rect::from_min_size(g_rect.min, Vec2::new(3.0, row_h)),
                0.0,
                pal.yellow,
            );
        } else if is_restart {
            gp.rect_filled(
                Rect::from_min_size(g_rect.min, Vec2::new(3.0, row_h)),
                0.0,
                pal.lcyan,
            );
        }
        gp.text(
            Pos2::new(g_rect.min.x + 17.0, g_rect.center().y),
            Align2::LEFT_CENTER,
            format!("{s_idx:02X}"),
            font_mono(mono_fs - 0.5),
            if is_playing || is_selected_slot {
                pal.yellow
            } else {
                pal.lgray
            },
        );
        // Loop restart tag in gutter.
        let pri_pat = module.pattern_for_order(s_idx);
        if is_restart {
            gp.text(
                Pos2::new(g_rect.max.x - 4.0, g_rect.center().y),
                Align2::RIGHT_CENTER,
                "R",
                font_mono((mono_fs - 2.6).max(7.0)),
                pal.lcyan,
            );
        }

        let g_clip = g_rect.intersect(gutter_body_rect);
        if g_clip.is_positive() {
            gutter_rects.push((s_idx, g_clip));
            let g_resp = ui.interact(
                g_clip,
                ui.scope_id().with(("arr_slot", s_idx)),
                Sense::click_and_drag(),
            );
            if g_resp.drag_started() {
                app.select_arranger_slot(s_idx);
                ui.ctx().data_mut(|d| d.insert_temp(drag_slot_id, s_idx));
                dirty = true;
            } else if g_resp.double_clicked() {
                act = Some(Action::ArrangerPlaySlot(s_idx));
            } else if g_resp.clicked() {
                app.select_arranger_slot(s_idx);
                if eng.transport_playing() && app.pattern.follow_playback {
                    app.pattern.follow_playback = false;
                    app.set_status(FOLLOW_PAUSED_HINT);
                }
                dirty = true;
            }
            if g_resp.secondary_clicked() {
                let pos = g_resp.interact_pointer_pos().unwrap_or(g_rect.right_top());
                app.select_arranger_slot(s_idx);
                open_slot_menu = Some((s_idx, pos));
            }
            if g_resp.hovered() && dragging_from.is_none() {
                let loop_note = if is_restart { " · LOOP START" } else { "" };
                hover_info = Some(format!(
                    "SLOT {s_idx:02X} (P{pri_pat:02X}{loop_note}) — Drag: reorder · Dbl-click: play · Right-click: menu"
                ));
            }
        }

        // Row background across matrix body.
        let row_rect = Rect::from_min_size(
            Pos2::new(body_rect.min.x, y),
            Vec2::new(body_rect.width(), row_h),
        );
        bp.rect_filled(row_rect, 0.0, row_bg);

        // Drag-to-reorder drop indicator spanning gutter + body.
        if let Some(from) = dragging_from {
            let full_row = Rect::from_min_max(
                Pos2::new(g_rect.min.x, y),
                Pos2::new(row_rect.max.x, y + row_h),
            );
            if drag_ptr_pos.is_some_and(|pos| full_row.contains(pos)) && from != s_idx {
                let bar_y = if s_idx < from {
                    y + 0.5
                } else {
                    y + row_h - 0.5
                };
                bp.line_segment(
                    [
                        Pos2::new(row_rect.min.x, bar_y),
                        Pos2::new(row_rect.max.x, bar_y),
                    ],
                    Stroke::new(2.0_f32, pal.yellow),
                );
                gp.line_segment(
                    [
                        Pos2::new(g_rect.min.x, bar_y),
                        Pos2::new(g_rect.max.x, bar_y),
                    ],
                    Stroke::new(2.0_f32, pal.yellow),
                );
                if !ptr_down {
                    pending_reorder = Some((from, s_idx));
                    ui.ctx().data_mut(|d| d.remove::<usize>(drag_slot_id));
                }
            }
        }

        // Arcade Cartridge lane cells.
        for ch in scroll_x_idx..channels {
            let x = snap_px(body_rect.min.x + ch as f32 * cell_w - scroll_x, ppp);
            if x >= body_rect.max.x {
                break;
            }
            let cell_rect = Rect::from_min_size(
                Pos2::new(x + 2.0, y + 2.0),
                Vec2::new(cell_w - 4.0, row_h - 4.0),
            );
            let lane = module.lane_ref(s_idx, ch);
            let pat_idx = match lane {
                LaneRef::Primary => pri_pat,
                LaneRef::Pattern(p) => p as usize,
                LaneRef::Off => pri_pat,
            };
            let summary = analyze_lane(module, pat_idx, ch, channels);
            let selected_cell = is_selected_slot && ch == app.cursor_channel;
            if selected_cell {
                ui.ctx().data_mut(|d| {
                    d.insert_temp(
                        egui::Id::unique(crate::ui_gpu::dialogs::LANE_PICKER_ANCHOR_ID),
                        cell_rect,
                    )
                });
            }
            let cell_clip = cell_rect.intersect(body_rect);
            let hov = dragging_from.is_none() && ptr_pos.is_some_and(|pp| cell_clip.contains(pp));
            let vu = if !eng.mute.get(ch).copied().unwrap_or(false) {
                eng.channel_vu(ch)
            } else {
                0.0
            };

            draw_cartridge_cell(
                &bp,
                cell_rect,
                lane,
                pat_idx,
                &summary,
                selected_cell,
                hov,
                is_playing,
                vu,
                app.reduced_motion,
                app.theme,
                pal,
                mono_fs,
            );

            if hov {
                let kind = match lane {
                    LaneRef::Off => "OFF".to_string(),
                    LaneRef::Primary => format!("P{pat_idx:02X}"),
                    LaneRef::Pattern(_) => format!("*P{pat_idx:02X} ovr"),
                };
                let vlbl = if summary.voice == ArrVoice::None {
                    String::new()
                } else {
                    format!(" · {}", summary.voice.tag())
                };
                hover_info = Some(format!(
                    "SLOT {s_idx:02X} · CH{:02} · {kind} · {} notes{vlbl}  [Click: Pick · Ctrl+Click: Mute · R-Click: Cycle]",
                    ch + 1,
                    summary.note_count
                ));
            }

            if cell_clip.is_positive() {
                let c_resp = ui.interact(
                    cell_clip,
                    ui.scope_id().with(("arr_cell", s_idx, ch)),
                    Sense::click(),
                );
                if c_resp.clicked() {
                    let mods = ui.input(|i| i.modifiers);
                    if mods.ctrl || mods.command {
                        let turn_off = lane != LaneRef::Off;
                        toggle_lane_off = Some((s_idx, ch, turn_off));
                    } else if mods.shift {
                        cycle_lane = Some((s_idx, ch, 1));
                    } else {
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(
                                egui::Id::unique(crate::ui_gpu::dialogs::LANE_PICKER_ANCHOR_ID),
                                cell_rect,
                            )
                        });
                        select_cell = Some((s_idx, ch));
                        act = Some(Action::ArrangerPickLane);
                    }
                } else if c_resp.secondary_clicked() {
                    select_cell = Some((s_idx, ch));
                    cycle_lane = Some((s_idx, ch, -1));
                }
            }
        }

        // Live horizontal playhead sweep across playing slot row.
        if is_playing {
            let play_rows = module
                .pattern_at(pri_pat)
                .map(|pt| pt.rows.max(1))
                .unwrap_or(64);
            let frac = (eng.row as f32 / play_rows as f32).clamp(0.0, 1.0);
            let beat1 = !app.reduced_motion && eng.row.is_multiple_of(16);
            bp.rect_filled(
                Rect::from_min_size(
                    Pos2::new(row_rect.min.x, row_rect.max.y - 2.0),
                    Vec2::new((row_rect.width() * frac).max(3.0), 2.0),
                ),
                0.0,
                if beat1 { pal.white } else { pal.yellow },
            );
        }
    }

    if !ptr_down && dragging_from.is_some() {
        ui.ctx().data_mut(|d| d.remove::<usize>(drag_slot_id));
    }

    // Divider separating sticky gutter from matrix body.
    p.line_segment(
        [
            Pos2::new(gutter_body_rect.max.x - 0.5, grid_rect.min.y),
            Pos2::new(gutter_body_rect.max.x - 0.5, body_bottom),
        ],
        Stroke::new(1.0_f32, pal.panel_line_dim),
    );

    // ── Right-Edge Clickable Song Energy Heatmap Rail ───────────────────
    let rail_rect = Rect::from_min_max(
        Pos2::new(body_right + 1.0, body_rect.min.y),
        Pos2::new(body_right + 1.0 + energy_rail_w, body_bottom - 1.0),
    );
    let rp = p.with_clip_rect(rail_rect);
    rp.rect_filled(rail_rect, 0.0, pal.scope_bg);
    if orders > 0 && rail_rect.height() > 2.0 {
        for (oi, &en) in energies.iter().enumerate() {
            let y0 = rail_rect.min.y + (oi as f32 / orders as f32) * rail_rect.height();
            let y1 = rail_rect.min.y + ((oi + 1) as f32 / orders as f32) * rail_rect.height();
            let eh = (y1 - y0).max(1.5);
            let col = if playing_order == Some(oi) {
                pal.lred
            } else if oi == slot {
                pal.yellow
            } else if en > 0.01 {
                mix(pal.lcyan, mapped(app.theme, 0xFF8833), en)
            } else {
                mix(pal.scope_bg, pal.dgray, 0.25)
            };
            let ew = if en > 0.01 || oi == slot || playing_order == Some(oi) {
                (rail_rect.width() * (0.28 + 0.72 * en.sqrt())).clamp(2.0, rail_rect.width())
            } else {
                2.0
            };
            rp.rect_filled(
                Rect::from_min_size(Pos2::new(rail_rect.min.x, y0), Vec2::new(ew, eh)),
                0.0,
                col,
            );
        }
        let rresp = ui.interact(
            rail_rect,
            ui.scope_id().with("arr_energy_rail"),
            Sense::click(),
        );
        if rresp.clicked() {
            if let Some(pos) = rresp.interact_pointer_pos() {
                let frac =
                    ((pos.y - rail_rect.min.y) / rail_rect.height().max(1.0)).clamp(0.0, 0.9999);
                let target = (frac * orders as f32) as usize;
                app.select_arranger_slot(target);
                dirty = true;
            }
        }
    }

    // ── Vertical Scrollbar (slots) ──────────────────────────────────────
    if show_vscroll {
        let track = Rect::from_min_max(
            Pos2::new(rail_rect.max.x + 1.0, body_rect.min.y),
            Pos2::new(grid_rect.max.x - 1.0, body_bottom - 1.0),
        );
        p.rect_filled(track, 0.0, pal.scope_bg);
        p.rect_stroke(
            track,
            0.0,
            Stroke::new(1.0_f32, pal.panel_line_dim),
            egui::StrokeKind::Inside,
        );
        let thumb_frac = (vis_rows as f32 / orders.max(1) as f32).clamp(0.08, 1.0);
        let thumb_h = (track.height() * thumb_frac).max(16.0);
        let travel = (track.height() - thumb_h).max(0.0);
        let pos_frac = if max_scroll_y == 0 {
            0.0
        } else {
            scroll_y_idx as f32 / max_scroll_y as f32
        };
        let thumb = Rect::from_min_size(
            Pos2::new(track.min.x + 1.0, track.min.y + travel * pos_frac),
            Vec2::new((track.width() - 2.0).max(2.0), thumb_h),
        );
        p.rect_filled(thumb, 0.0, pal.btn_bg_hover);
        p.rect_stroke(
            thumb,
            0.0,
            Stroke::new(1.0_f32, pal.lblue),
            egui::StrokeKind::Inside,
        );
        let tr = ui.interact(
            track,
            ui.scope_id().with("arr_vscroll"),
            Sense::click_and_drag(),
        );
        let grab_id = egui::Id::unique("lt_arr_vscroll_grab");
        if tr.drag_started() || (tr.clicked() && !tr.dragged()) {
            let start_pos = ui
                .input(|i| i.pointer.press_origin())
                .or_else(|| tr.interact_pointer_pos());
            if let Some(pos) = start_pos {
                let offset = if thumb.contains(pos) {
                    pos.y - thumb.min.y
                } else {
                    thumb_h * 0.5
                };
                ui.ctx().data_mut(|d| d.insert_temp(grab_id, offset));
            }
        }
        if (tr.clicked() || tr.dragged()) && max_scroll_y > 0 {
            if let Some(pos) = tr.interact_pointer_pos() {
                let offset = ui
                    .ctx()
                    .data(|d| d.get_temp::<f32>(grab_id))
                    .unwrap_or(thumb_h * 0.5);
                let f = ((pos.y - track.min.y - offset) / travel.max(1.0)).clamp(0.0, 1.0);
                let next = (f * max_scroll_y as f32).round() as usize;
                if next != app.arranger.scroll {
                    app.arranger.scroll = next;
                    if eng.transport_playing() && app.pattern.follow_playback {
                        app.pattern.follow_playback = false;
                        app.set_status(FOLLOW_PAUSED_HINT);
                    }
                    dirty = true;
                }
            }
        }
        if tr.drag_stopped() {
            ui.ctx().data_mut(|d| d.remove::<f32>(grab_id));
        }
    }

    // ── Horizontal Scrollbar (channels) ─────────────────────────────────
    if show_hscroll {
        let track = Rect::from_min_max(
            Pos2::new(body_rect.min.x, body_bottom + 1.0),
            Pos2::new(body_right - 1.0, grid_rect.max.y - 1.0),
        );
        p.rect_filled(track, 0.0, pal.scope_bg);
        p.rect_stroke(
            track,
            0.0,
            Stroke::new(1.0_f32, pal.panel_line_dim),
            egui::StrokeKind::Inside,
        );
        let thumb_frac = (vis_cols as f32 / channels.max(1) as f32).clamp(0.08, 1.0);
        let thumb_w = (track.width() * thumb_frac).max(16.0);
        let travel = (track.width() - thumb_w).max(0.0);
        let pos_frac = if max_scroll_x == 0 {
            0.0
        } else {
            scroll_x_idx as f32 / max_scroll_x as f32
        };
        let thumb = Rect::from_min_size(
            Pos2::new(track.min.x + travel * pos_frac, track.min.y + 1.0),
            Vec2::new(thumb_w, (track.height() - 2.0).max(2.0)),
        );
        p.rect_filled(thumb, 0.0, pal.btn_bg_hover);
        p.rect_stroke(
            thumb,
            0.0,
            Stroke::new(1.0_f32, pal.lblue),
            egui::StrokeKind::Inside,
        );
        let tr = ui.interact(
            track,
            ui.scope_id().with("arr_hscroll"),
            Sense::click_and_drag(),
        );
        let grab_id = egui::Id::unique("lt_arr_hscroll_grab");
        if tr.drag_started() || (tr.clicked() && !tr.dragged()) {
            let start_pos = ui
                .input(|i| i.pointer.press_origin())
                .or_else(|| tr.interact_pointer_pos());
            if let Some(pos) = start_pos {
                let offset = if thumb.contains(pos) {
                    pos.x - thumb.min.x
                } else {
                    thumb_w * 0.5
                };
                ui.ctx().data_mut(|d| d.insert_temp(grab_id, offset));
            }
        }
        if (tr.clicked() || tr.dragged()) && max_scroll_x > 0 {
            if let Some(pos) = tr.interact_pointer_pos() {
                let offset = ui
                    .ctx()
                    .data(|d| d.get_temp::<f32>(grab_id))
                    .unwrap_or(thumb_w * 0.5);
                let f = ((pos.x - track.min.x - offset) / travel.max(1.0)).clamp(0.0, 1.0);
                let next = (f * max_scroll_x as f32).round() as usize;
                if next != app.scroll_channel {
                    app.scroll_channel = next;
                    dirty = true;
                }
            }
        }
        if tr.drag_stopped() {
            ui.ctx().data_mut(|d| d.remove::<f32>(grab_id));
        }
    }

    // ── Retro Arcade Bottom Console Strip ───────────────────────────────
    let footer_rect = Rect::from_min_max(Pos2::new(rect.min.x, grid_rect.max.y), rect.max);
    p.rect_filled(footer_rect, 0.0, pal.panel_bg2);
    p.line_segment(
        [
            Pos2::new(footer_rect.min.x, footer_rect.min.y + 0.5),
            Pos2::new(footer_rect.max.x, footer_rect.min.y + 0.5),
        ],
        Stroke::new(1.0_f32, pal.panel_line_dim),
    );
    let footer_left = hover_info.as_deref().unwrap_or(
        "Click lane: Pick | Ctrl+Click: Mute lane | Shift/R-Click: Cycle | Drag slot: Reorder | Dbl-click: Play",
    );
    let right_reserve = 150.0 * sc;
    p.with_clip_rect(Rect::from_min_max(
        footer_rect.min,
        Pos2::new(
            (footer_rect.max.x - right_reserve).max(footer_rect.min.x + 80.0),
            footer_rect.max.y,
        ),
    ))
    .text(
        Pos2::new(footer_rect.min.x + 8.0, footer_rect.center().y),
        Align2::LEFT_CENTER,
        footer_left,
        font_ui((fs - 1.5).max(8.5)),
        if hover_info.is_some() {
            pal.lcyan
        } else {
            pal.dgray
        },
    );

    // Live stage progress bar when playing, or compact song stats when stopped.
    if let Some(po) = playing_order {
        let play_pat = module.pattern_for_order(po);
        let play_rows = module
            .pattern_at(play_pat)
            .map(|pt| pt.rows.max(1))
            .unwrap_or(64);
        let frac = (eng.row as f32 / play_rows as f32).clamp(0.0, 1.0);
        let pb = Rect::from_min_size(
            Pos2::new(footer_rect.max.x - 140.0 * sc, footer_rect.center().y - 5.0),
            Vec2::new(72.0 * sc, 10.0),
        );
        p.rect_filled(pb, 0.0, pal.scope_bg);
        p.rect_filled(
            Rect::from_min_size(
                pb.min + Vec2::splat(1.0),
                Vec2::new(((pb.width() - 2.0) * frac).max(1.0), pb.height() - 2.0),
            ),
            0.0,
            pal.yellow,
        );
        p.rect_stroke(
            pb,
            0.0,
            Stroke::new(1.0_f32, pal.panel_line),
            egui::StrokeKind::Inside,
        );
        p.text(
            Pos2::new(footer_rect.max.x - 8.0, footer_rect.center().y),
            Align2::RIGHT_CENTER,
            format!("R{:02X}/{:02X}", eng.row, play_rows),
            font_mono((mono_fs - 2.2).max(7.5)),
            pal.yellow,
        );
    } else {
        p.text(
            Pos2::new(footer_rect.max.x - 8.0, footer_rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{orders} slots · {:02}:{:02}", est_secs / 60, est_secs % 60),
            font_mono((mono_fs - 2.2).max(7.5)),
            pal.lgray,
        );
    }

    // ── Slot Context Menu Popup ─────────────────────────────────────────
    if let Some((menu_slot, px, py)) = app.arranger.slot_menu {
        if let Some((dismissed, hit_pos, secondary)) =
            popup_backdrop_pos(ui.ctx(), "lt_arr_slot_backdrop")
        {
            if dismissed {
                if secondary {
                    if let Some((s_idx, _)) = hit_pos
                        .and_then(|pos| gutter_rects.iter().find(|(_, r)| r.contains(pos)).copied())
                    {
                        if let Some(pos) = hit_pos {
                            app.select_arranger_slot(s_idx);
                            open_slot_menu = Some((s_idx, pos));
                        }
                    } else {
                        app.arranger.slot_menu = None;
                        app.arranger.slot_menu_hover = None;
                    }
                } else {
                    app.arranger.slot_menu = None;
                    app.arranger.slot_menu_hover = None;
                }
                dirty = true;
            }
        }
        let win = ui.ctx().viewport_rect();
        let w = (168.0 * sc).round();
        let est_h = (19.0 * sc * ARR_SLOT_MENU_COUNT as f32 + 28.0 * sc).round();
        let pos = Pos2::new(
            (px as f32).clamp(8.0, (win.max.x - w - 8.0).max(8.0)),
            (py as f32).clamp(40.0, (win.max.y - est_h - 8.0).max(40.0)),
        );
        let labels: [(&str, bool); ARR_SLOT_MENU_COUNT] = [
            ("Play Slot", true),
            ("New Empty Slot", true),
            ("Duplicate Slot", true),
            ("Copy       ^C", true),
            ("Cut        ^X", true),
            ("Paste      ^V", has_clip),
            ("Paste Below", has_clip),
            ("Move Up    ^Up", true),
            ("Move Down  ^Dn", true),
            ("Delete    ^Del", true),
        ];
        popup_menu(
            ui.ctx(),
            "lt_arr_slot_menu",
            pos,
            w,
            &format!("SLOT {menu_slot:02X}"),
            None,
            pal,
            sc,
            |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for (idx, (label, enabled)) in labels.iter().enumerate() {
                    let (rr, resp) = ui.allocate_exact_size(
                        Vec2::new(w - 4.0, (19.0 * sc).round()),
                        Sense::click(),
                    );
                    if resp.hovered() {
                        app.arranger.slot_menu_hover = Some(idx);
                    }
                    let hovered = app.arranger.slot_menu_hover == Some(idx);
                    let bg = if hovered && *enabled {
                        mapped(app.theme, 0x1B4076)
                    } else if idx % 2 == 0 {
                        mix(pal.panel_bg, pal.panel_bg2, 0.35)
                    } else {
                        pal.panel_bg
                    };
                    let mp = ui.painter();
                    mp.rect_filled(rr, 0.0, bg);
                    if hovered && *enabled {
                        mp.rect_stroke(
                            rr,
                            0.0,
                            Stroke::new(1.0_f32, pal.white),
                            egui::StrokeKind::Inside,
                        );
                    }
                    mp.text(
                        Pos2::new(rr.min.x + 6.0, rr.center().y),
                        Align2::LEFT_CENTER,
                        *label,
                        font_mono(mono_fs - 1.0),
                        if !enabled {
                            pal.dgray
                        } else if hovered {
                            pal.yellow
                        } else {
                            pal.lgray
                        },
                    );
                    if resp.clicked() && *enabled {
                        act = Some(Action::ArrangerSlotMenuAction(idx));
                    }
                }
            },
        );
    }

    // ── Compact quick-mix popover opened from the channel header ────────
    let cell_pop = ui.ctx().data(|d| {
        d.get_temp::<channel_header::CellPopover>(egui::Id::unique(
            channel_header::FX_VALUE_POPOVER_ID,
        ))
    });
    if let Some(pop) = cell_pop {
        let invalid = app.dialog.is_some()
            || app.help.overlay.is_some()
            || app.jam_scale_menu_open
            || app.pattern.chord_type_menu_open
            || app.pattern.menu_open
            || app.arranger.slot_menu.is_some()
            || app.screen != Screen::Arranger;
        if invalid {
            channel_header::clear_cell_popover(ui.ctx());
        } else {
            match pop {
                channel_header::CellPopover::QuickMix(p) => {
                    let pop_fs = (10.5 * sc).clamp(9.0, 13.0);
                    dirty |= channel_header::draw_quick_mix_popover(
                        ui.ctx(),
                        app,
                        eng,
                        p,
                        pal,
                        sc,
                        pop_fs,
                    );
                }
                _ => channel_header::clear_cell_popover(ui.ctx()),
            }
        }
    }

    // Apply buffered mutations cleanly after rendering.
    if let Some((from, to)) = pending_reorder {
        app.move_order_to(from, to);
        dirty = true;
    }
    if let Some((s, c, turn_off)) = toggle_lane_off {
        let next_lane = if turn_off {
            LaneRef::Off
        } else {
            LaneRef::Primary
        };
        app.set_arranger_lane(s, c, next_lane);
        dirty = true;
    }
    if let Some((s, c)) = select_cell {
        app.select_arranger_cell(s, c);
        dirty = true;
    }
    if let Some((s, c, d)) = cycle_lane {
        app.step_deck_order_lane(s, c, d);
        dirty = true;
    }
    if let Some((s, pos)) = open_slot_menu {
        app.select_arranger_slot(s);
        app.arranger.slot_menu = Some((s, pos.x.round() as i32, pos.y.round() as i32));
        app.arranger.slot_menu_hover = Some(0);
        dirty = true;
    }
    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}

/// Transparent backdrop that also reports click position & secondary button so
/// Arranger popups can switch directly to another PAN/ROUTE button in one click.
fn popup_backdrop_pos(ctx: &egui::Context, id: &str) -> Option<(bool, Option<Pos2>, bool)> {
    let win = ctx.viewport_rect();
    let mut out = None;
    egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Middle)
        .fixed_pos(win.min)
        .show(ctx, |ui| {
            let (_, resp) = ui.allocate_exact_size(win.size(), Sense::click_and_drag());
            let primary = resp.clicked();
            let secondary = resp.secondary_clicked();
            if primary || secondary {
                out = Some((true, resp.interact_pointer_pos(), secondary));
            }
            if resp.hovered() {
                ui.input_mut(|i| {
                    i.smooth_scroll_delta = Vec2::ZERO;
                });
            }
        });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::Theme;

    #[test]
    fn cartridge_accent_is_voice_only_for_synths() {
        let theme = Theme::StudioSlate;
        let pal = Palette::from_theme(theme);
        // Sample and empty lanes take the ORDER strip's per-pattern color.
        for pat in [0usize, 3, 9] {
            let pat_col = classic_pattern_color(theme, pat);
            assert_eq!(ArrVoice::Sample.cell_accent(theme, &pal, pat), pat_col);
            assert_eq!(ArrVoice::None.cell_accent(theme, &pal, pat), pat_col);
        }
        // Synth lanes keep their voice color whatever the pattern.
        assert_eq!(
            ArrVoice::Acid.cell_accent(theme, &pal, 3),
            mapped(theme, 0xFF8833)
        );
        assert_eq!(ArrVoice::Sid.cell_accent(theme, &pal, 3), pal.lcyan);
        // Hover hints still name the lane voice.
        assert_eq!(ArrVoice::Sample.tag(), "SMP");
        assert_eq!(ArrVoice::Sid.tag(), "SID");
    }
}
