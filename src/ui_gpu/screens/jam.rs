//! Native real-resolution Live Jam clip & stem launcher (`JAM`).

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::engine::{Engine, JamQuantize, PlayMode};
use crate::model::{note_to_string, LaneRef, Module, JAM_ROOT_NAMES, JAM_SCALES, NOTE_OFF};
use crate::ui::app::{Action, App};
use crate::ui::layout::{ScaleMenuAnchor, JAM_COLS, JAM_PER_PAGE};

use crate::ui_gpu::theme::{font_mono, font_ui, font_ui_bold, mapped, mix, Palette};
use crate::ui_gpu::widgets::{
    bevel_button, draw_led_slit, draw_pattern_silhouette, mono_box, panel_frame, scroll_wheel_steps,
};

const PAT_COLORS: [u32; 8] = [
    0x55FFFF, 0x55FF55, 0x5555FF, 0xFFFF55, 0xFF55FF, 0xFFFFFF, 0x66CCFF, 0xCCAA66,
];

#[inline]
fn pat_color(app: &App, pat: usize) -> Color32 {
    mapped(app.theme, PAT_COLORS[pat % PAT_COLORS.len()])
}

fn slot_has_override(module: &Module, slot: usize) -> bool {
    (0..module.channels.max(1)).any(|ch| !matches!(module.lane_ref(slot, ch), LaneRef::Primary))
}

fn channel_has_notes_in_slot(module: &Module, slot: usize, ch: usize) -> bool {
    let pat_idx = match module.lane_ref(slot, ch) {
        LaneRef::Primary => module.pattern_for_order(slot),
        LaneRef::Pattern(p) => p as usize,
        LaneRef::Off => return false,
    };
    let Some(pat) = module.pattern_at(pat_idx) else {
        return false;
    };
    (0..pat.rows).any(|r| {
        let c = pat.get(r, ch, module.channels);
        c.note > 0 && c.note < NOTE_OFF
    })
}

pub fn draw_jam_screen(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) -> bool {
    let mut dirty = false;
    let mut act: Option<Action> = None;
    let mut launch_clip: Option<(usize, bool)> = None;

    let module = &eng.module;
    let total = module.orders.len();
    let playing_jam = eng.playing && eng.mode == PlayMode::Jam;
    let queued = if playing_jam {
        eng.queued_jam_order
    } else {
        None
    };
    let playing_pat = if playing_jam {
        module.pattern_for_order(eng.song_pos)
    } else {
        0
    };
    let playing_rows = if playing_jam {
        module.pattern_at(playing_pat).map(|p| p.rows).unwrap_or(64)
    } else {
        64
    };
    let rows_left = if playing_jam && queued.is_some() {
        Some(app.jam.quantize.rows_until_switch(eng.row, playing_rows))
    } else {
        None
    };

    let fs = (11.0 * sc).clamp(9.5, 13.5);
    let mono_fs = (11.0 * sc).clamp(9.5, 13.5);
    let bh = (25.0 * sc).clamp(21.0, 29.0).round();
    let header_h = (18.0 * sc).round();
    let panel_w = (168.0 * sc).clamp(148.0, 220.0).round();
    let gap = 4.0;

    let main_rect = Rect::from_min_max(rect.min, Pos2::new(rect.max.x - panel_w - gap, rect.max.y));
    let side_rect = Rect::from_min_max(Pos2::new(main_rect.max.x + gap, rect.min.y), rect.max);

    // ── Top performance toolbar ─────────────────────────────────────────
    let toolbar_h = bh + 8.0;
    let toolbar_rect = Rect::from_min_size(main_rect.min, Vec2::new(main_rect.width(), toolbar_h));
    ui.painter().rect_filled(toolbar_rect, 0.0, pal.top_bar_bg);
    ui.painter().line_segment(
        [
            Pos2::new(toolbar_rect.min.x, toolbar_rect.max.y - 0.5),
            Pos2::new(toolbar_rect.max.x, toolbar_rect.max.y - 0.5),
        ],
        Stroke::new(1.0_f32, pal.panel_line),
    );

    let mut tb_ui =
        ui.new_child(egui::UiBuilder::new().max_rect(toolbar_rect.shrink2(Vec2::new(6.0, 3.0))));
    tb_ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let view_lbl = if app.jam.stems_mode { "STEMS" } else { "CLIPS" };
        if bevel_button(
            ui,
            view_lbl,
            pal,
            app.jam.stems_mode,
            Some(pal.lcyan),
            None,
            Vec2::new(56.0 * sc, bh),
            fs - 0.5,
        )
        .clicked()
        {
            act = Some(Action::JamViewToggle);
        }
        let q_lbl = format!("Q:{}", app.jam.quantize.label());
        if bevel_button(
            ui,
            &q_lbl,
            pal,
            app.jam.quantize != JamQuantize::Pattern,
            Some(pal.yellow),
            None,
            Vec2::new(56.0 * sc, bh),
            fs - 0.5,
        )
        .clicked()
        {
            act = Some(Action::JamQuantizeCycle);
        }
        let chain_lbl = if app.jam.auto_chain { "SEQ" } else { "LOOP" };
        if bevel_button(
            ui,
            chain_lbl,
            pal,
            app.jam.auto_chain,
            Some(if app.jam.auto_chain {
                pal.lgreen
            } else {
                pal.lgray
            }),
            None,
            Vec2::new(48.0 * sc, bh),
            fs - 0.5,
        )
        .clicked()
        {
            act = Some(Action::JamAutoChainToggle);
        }
        let cap_lbl = if app.jam.capture {
            format!("CAP {}", app.jam.captured.len())
        } else if !app.jam.captured.is_empty() {
            format!("REC({})", app.jam.captured.len())
        } else {
            "CAP".to_string()
        };
        if bevel_button(
            ui,
            &cap_lbl,
            pal,
            app.jam.capture,
            Some(if app.jam.capture { pal.lred } else { pal.lgray }),
            if app.jam.capture {
                Some(mix(pal.scope_bg, pal.red, 0.45))
            } else {
                None
            },
            Vec2::new(48.0 * sc, bh),
            fs - 0.5,
        )
        .clicked()
        {
            act = Some(Action::JamCaptureToggle);
        }
        if !app.jam.captured.is_empty() {
            if bevel_button(
                ui,
                "APPLY",
                pal,
                true,
                Some(pal.lgreen),
                Some(mix(pal.scope_bg, pal.green, 0.35)),
                Vec2::new(54.0 * sc, bh),
                fs - 0.5,
            )
            .clicked()
            {
                act = Some(Action::JamCaptureCommit);
            }
            if bevel_button(
                ui,
                "CLR",
                pal,
                false,
                Some(pal.lgray),
                None,
                Vec2::new(38.0 * sc, bh),
                fs - 0.5,
            )
            .clicked()
            {
                act = Some(Action::JamCaptureClear);
            }
        }
        if app.jam.stems_mode
            && bevel_button(
                ui,
                "ALL ON",
                pal,
                false,
                Some(pal.lcyan),
                None,
                Vec2::new(56.0 * sc, bh),
                fs - 0.5,
            )
            .clicked()
        {
            act = Some(Action::JamUnmuteAll);
        }
    });

    // ── Main content area (CLIPS or STEMS) ──────────────────────────────
    let footer_h = (28.0 * sc).round();
    let grid_rect = Rect::from_min_max(
        Pos2::new(main_rect.min.x, toolbar_rect.max.y + 4.0),
        Pos2::new(main_rect.max.x, main_rect.max.y - footer_h),
    );

    if app.jam.stems_mode {
        // STEMS: scene × channel live mute/launch matrix
        let channels = module.channels.max(1);
        let gutter_w = (78.0 * sc).round();
        let row_h = (28.0 * sc).clamp(24.0, 36.0).round();
        let col_w = ((grid_rect.width() - gutter_w - 14.0) / channels.min(10) as f32)
            .clamp(56.0 * sc, 96.0 * sc)
            .round();
        let head_h = (28.0 * sc).round();

        let mut st_ui = ui.new_child(egui::UiBuilder::new().max_rect(grid_rect));
        let ch_count = channels;
        let max_ch_scroll = ch_count.saturating_sub(1);
        let max_ord_scroll = total.saturating_sub(1);
        let sync_id = egui::Id::unique("lt_jam_stems_sync");
        let prev_sync = st_ui.ctx().data(|d| d.get_temp::<(usize, usize)>(sync_id));
        let target_offset = if prev_sync != Some((app.scroll_channel, app.selected_order)) {
            let ox = app.scroll_channel.min(max_ch_scroll) as f32 * col_w;
            let oy = app.selected_order.min(max_ord_scroll) as f32 * row_h;
            Some(Vec2::new(ox, oy))
        } else {
            None
        };
        if st_ui.rect_contains_pointer(grid_rect)
            && app.dialog.is_none()
            && app.help.overlay.is_none()
            && !app.jam_scale_menu_open
        {
            let (sy, sx, shift) = st_ui.input(|i| {
                (
                    i.smooth_scroll_delta.y,
                    i.smooth_scroll_delta.x,
                    i.modifiers.shift,
                )
            });
            let v_steps = scroll_wheel_steps(&st_ui, "jam_stems_v", if shift { 0.0 } else { -sy });
            let h_steps = scroll_wheel_steps(&st_ui, "jam_stems_h", if shift { -sy } else { -sx });
            if v_steps != 0 {
                app.selected_order =
                    (app.selected_order as i32 + v_steps).clamp(0, max_ord_scroll as i32) as usize;
                app.jam.stems_scroll = (app.jam.stems_scroll as i32 + v_steps)
                    .clamp(0, max_ord_scroll as i32)
                    as usize;
                dirty = true;
            }
            if h_steps != 0 {
                app.scroll_channel =
                    (app.scroll_channel as i32 + h_steps).clamp(0, max_ch_scroll as i32) as usize;
                dirty = true;
            }
        }
        let mut sa = egui::ScrollArea::both()
            .id_salt("lt_jam_stems")
            .auto_shrink([false, false]);
        if let Some(off) = target_offset {
            sa = sa.scroll_offset(off);
        }
        let scroll_out = sa.show(&mut st_ui, |ui| {
            let total_w = (gutter_w + col_w * channels as f32).max(grid_rect.width() - 10.0);
            let total_h = (head_h + row_h * total.max(1) as f32).max(grid_rect.height() - 10.0);
            let (area, _) = ui.allocate_exact_size(Vec2::new(total_w, total_h), Sense::hover());
            let p = ui.painter();
            p.rect_filled(area, 0.0, pal.scope_bg);

            // Channel headers
            let ghead = Rect::from_min_size(area.min, Vec2::new(gutter_w - 2.0, head_h - 2.0));
            p.rect_filled(ghead, 0.0, pal.panel_bg2);
            p.text(
                ghead.center(),
                Align2::CENTER_CENTER,
                "SCENE",
                font_ui_bold(fs - 0.5),
                pal.lblue,
            );
            for ch in 0..channels {
                let cx = area.min.x + gutter_w + ch as f32 * col_w;
                let hr = Rect::from_min_size(
                    Pos2::new(cx, area.min.y),
                    Vec2::new(col_w - 2.0, head_h - 2.0),
                );
                let muted = eng.mute.get(ch).copied().unwrap_or(false);
                let resp = ui.interact(hr, ui.scope_id().with(("jam_ch_mute", ch)), Sense::click());
                p.rect_filled(
                    hr,
                    0.0,
                    if muted {
                        mix(pal.scope_bg, pal.red, 0.25)
                    } else {
                        pal.panel_bg2
                    },
                );
                p.rect_stroke(
                    hr,
                    0.0,
                    Stroke::new(1.0_f32, if muted { pal.lred } else { pal.panel_line_dim }),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    Pos2::new(hr.center().x, hr.min.y + hr.height() * 0.36),
                    Align2::CENTER_CENTER,
                    if muted {
                        format!("CH{:02} M", ch + 1)
                    } else {
                        format!("CH{:02}", ch + 1)
                    },
                    font_mono(mono_fs - 1.0),
                    if muted { pal.lred } else { pal.lcyan },
                );
                if !muted && eng.playing {
                    let lvl = eng
                        .vu_l
                        .get(ch)
                        .copied()
                        .unwrap_or(0.0)
                        .max(eng.vu_r.get(ch).copied().unwrap_or(0.0))
                        .clamp(0.0, 1.0);
                    let vu_bg = Rect::from_min_size(
                        Pos2::new(hr.min.x + 4.0, hr.max.y - 6.0),
                        Vec2::new(hr.width() - 8.0, 3.0),
                    );
                    p.rect_filled(vu_bg, 0.0, pal.black);
                    if lvl > 0.01 {
                        p.rect_filled(
                            Rect::from_min_size(vu_bg.min, Vec2::new(vu_bg.width() * lvl, 3.0)),
                            0.0,
                            pal.lgreen,
                        );
                    }
                }
                if resp.clicked() {
                    act = Some(Action::JamStemToggleMute(ch));
                }
            }

            // Scene rows
            for oi in 0..total {
                let ry = area.min.y + head_h + oi as f32 * row_h;
                let pat_idx = module.pattern_for_order(oi);
                let pc = pat_color(app, pat_idx);
                let is_playing = playing_jam && eng.song_pos == oi;
                let is_queued = queued == Some(oi);
                let is_selected = app.selected_order == oi;
                let rows = module.pattern_at(pat_idx).map(|pt| pt.rows).unwrap_or(64);

                let gr = Rect::from_min_size(
                    Pos2::new(area.min.x, ry),
                    Vec2::new(gutter_w - 2.0, row_h - 2.0),
                );
                let g_resp = ui.interact(gr, ui.scope_id().with(("jam_scene", oi)), Sense::click());
                let gbg = if is_playing {
                    pal.play_bg
                } else if is_queued {
                    mix(pal.scope_bg, pal.yellow, 0.22)
                } else if is_selected {
                    pal.select_bg
                } else {
                    pal.panel_bg
                };
                p.rect_filled(gr, 0.0, gbg);
                p.rect_stroke(
                    gr,
                    0.0,
                    Stroke::new(
                        1.0_f32,
                        if is_playing {
                            pal.lred
                        } else if is_queued {
                            pal.yellow
                        } else {
                            pc
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    Pos2::new(gr.min.x + 6.0, gr.min.y + gr.height() * 0.34),
                    Align2::LEFT_CENTER,
                    format!("{oi:02X} P{pat_idx:02X}"),
                    font_mono(mono_fs - 0.5),
                    if is_playing || is_queued {
                        pal.yellow
                    } else {
                        pc
                    },
                );
                let sub = if is_playing {
                    format!("{:02X}/{:02X}", eng.row, rows)
                } else if is_queued {
                    rows_left
                        .map(|l| format!("IN {l}r"))
                        .unwrap_or_else(|| "NEXT".into())
                } else {
                    "PLAY".into()
                };
                p.text(
                    Pos2::new(gr.min.x + 6.0, gr.max.y - gr.height() * 0.28),
                    Align2::LEFT_CENTER,
                    sub,
                    font_mono((mono_fs - 2.0).max(8.0)),
                    if is_playing || is_queued {
                        pal.yellow
                    } else {
                        pal.dgray
                    },
                );
                if is_playing && rows > 0 {
                    let frac = (eng.row as f32 / rows as f32).clamp(0.0, 1.0);
                    p.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(gr.min.x + 1.0, gr.max.y - 3.0),
                            Vec2::new((gr.width() - 2.0) * frac, 2.0),
                        ),
                        0.0,
                        pal.yellow,
                    );
                }
                if g_resp.clicked() {
                    let shift = ui.input(|i| i.modifiers.shift);
                    launch_clip = Some((oi, shift));
                }

                // Stem cells
                for ch in 0..channels {
                    let cx = area.min.x + gutter_w + ch as f32 * col_w;
                    let cr =
                        Rect::from_min_size(Pos2::new(cx, ry), Vec2::new(col_w - 2.0, row_h - 2.0));
                    let lane_off = matches!(module.lane_ref(oi, ch), LaneRef::Off);
                    let has_notes = !lane_off && channel_has_notes_in_slot(module, oi, ch);
                    let muted = eng.mute.get(ch).copied().unwrap_or(false);
                    let c_resp =
                        ui.interact(cr, ui.scope_id().with(("jam_stem", oi, ch)), Sense::click());
                    let bg = if lane_off {
                        mix(pal.scope_bg, pal.red, 0.08)
                    } else if !has_notes {
                        pal.scope_bg
                    } else if muted {
                        mix(pal.scope_bg, pal.red, 0.14)
                    } else if is_playing {
                        mix(pal.play_bg, pc, 0.25)
                    } else {
                        mix(pal.panel_bg, pc, 0.16)
                    };
                    let border = if is_playing && has_notes && !muted {
                        pal.lgreen
                    } else if is_queued && has_notes {
                        pal.yellow
                    } else if c_resp.hovered() {
                        pal.white
                    } else {
                        pal.panel_line_dim
                    };
                    p.rect_filled(cr, 0.0, bg);
                    p.rect_stroke(
                        cr,
                        0.0,
                        Stroke::new(1.0_f32, border),
                        egui::StrokeKind::Inside,
                    );
                    if lane_off {
                        p.text(
                            cr.center(),
                            Align2::CENTER_CENTER,
                            "OFF",
                            font_mono(mono_fs - 1.5),
                            pal.red,
                        );
                    } else if has_notes {
                        let inner = Rect::from_min_size(
                            Pos2::new(cr.min.x + 6.0, cr.center().y - 4.0),
                            Vec2::new((cr.width() - 12.0).max(4.0), 8.0),
                        );
                        p.rect_filled(
                            inner,
                            0.0,
                            if muted {
                                mix(pal.red, pal.scope_bg, 0.55)
                            } else if is_playing {
                                pal.lgreen
                            } else {
                                pc
                            },
                        );
                        if muted {
                            p.text(
                                cr.center(),
                                Align2::CENTER_CENTER,
                                "MUTE",
                                font_mono((mono_fs - 2.0).max(8.0)),
                                pal.lred,
                            );
                        }
                    }
                    if c_resp.clicked() {
                        act = Some(Action::JamStemLaunch(oi, ch));
                    }
                }
            }
        });
        if target_offset.is_none() {
            let new_ch = ((scroll_out.state.clamped_offset().x / col_w.max(1.0)).round() as usize)
                .min(max_ch_scroll);
            let new_ord = ((scroll_out.state.clamped_offset().y / row_h.max(1.0)).round() as usize)
                .min(max_ord_scroll);
            app.scroll_channel = new_ch;
            app.jam.stems_scroll = new_ord;
        }
        ui.ctx()
            .data_mut(|d| d.insert_temp(sync_id, (app.scroll_channel, app.selected_order)));
    } else {
        // CLIPS: color-coded paged tile grid
        let pages = app.jam_page_count(total.max(1));
        if pages > 1
            && ui.rect_contains_pointer(grid_rect)
            && app.dialog.is_none()
            && app.help.overlay.is_none()
            && !app.jam_scale_menu_open
        {
            let sy = ui.input(|i| i.smooth_scroll_delta.y);
            let steps = scroll_wheel_steps(ui, "jam_clips_wheel", sy);
            if steps != 0 {
                act = Some(if steps > 0 {
                    Action::JamPagePrev
                } else {
                    Action::JamPageNext
                });
            }
        }
        let page = app.jam.page.min(pages - 1);
        let cols = JAM_COLS;
        let rows_grid = JAM_PER_PAGE.div_ceil(cols);
        let gx = 6.0;
        let gy = 6.0;
        let cell_w = ((grid_rect.width() - gx * (cols - 1) as f32 - 8.0) / cols as f32).max(96.0);
        let cell_h = ((grid_rect.height() - gy * (rows_grid - 1) as f32 - 8.0) / rows_grid as f32)
            .clamp(38.0 * sc, 72.0 * sc);
        let ch_dots = module.channels.max(1).min(12);

        let p = ui.painter();
        for idx in 0..JAM_PER_PAGE {
            let oi = page * JAM_PER_PAGE + idx;
            if oi >= total {
                break;
            }
            let col = idx % cols;
            let row = idx / cols;
            let x = grid_rect.min.x + 4.0 + col as f32 * (cell_w + gx);
            let y = grid_rect.min.y + 4.0 + row as f32 * (cell_h + gy);
            let tr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(cell_w, cell_h));
            let resp = ui.interact(tr, ui.scope_id().with(("jam_clip", oi)), Sense::click());

            let pat_idx = module.pattern_for_order(oi);
            let pc = pat_color(app, pat_idx);
            let rows = module.pattern_at(pat_idx).map(|pt| pt.rows).unwrap_or(0);
            let events = module.slot_event_count(oi);
            let has_ovr = slot_has_override(module, oi);
            let is_playing = playing_jam && eng.song_pos == oi;
            let is_queued = queued == Some(oi);
            let is_selected = app.selected_order == oi;

            let bg = if is_playing {
                pal.play_bg
            } else if is_queued {
                mix(pal.scope_bg, pal.yellow, 0.20)
            } else if is_selected {
                pal.select_bg
            } else {
                mix(pal.panel_bg, pc, 0.10)
            };
            let border = if is_playing {
                pal.lred
            } else if is_queued {
                pal.yellow
            } else if is_selected || resp.hovered() {
                pal.white
            } else {
                mix(pal.panel_line_dim, pc, 0.55)
            };
            p.rect_filled(tr, 0.0, bg);
            p.rect_stroke(
                tr,
                0.0,
                Stroke::new(1.0_f32, border),
                egui::StrokeKind::Inside,
            );
            p.rect_filled(
                Rect::from_min_size(tr.min, Vec2::new(4.0, tr.height())),
                0.0,
                if is_playing { pal.lred } else { pc },
            );

            let ovr = if has_ovr { "*" } else { "" };
            p.text(
                Pos2::new(tr.min.x + 9.0, tr.min.y + 11.0 * sc),
                Align2::LEFT_CENTER,
                format!("{oi:02X} P{pat_idx:02X}{ovr}"),
                font_mono(mono_fs),
                if is_playing {
                    pal.white
                } else if is_queued || is_selected {
                    pal.yellow
                } else {
                    pc
                },
            );

            // Active channel dot strip (top-right)
            let dot_w = 4.0;
            let dot_x0 = tr.max.x - 6.0 - ch_dots as f32 * (dot_w + 1.5);
            for ch in 0..ch_dots {
                let active = channel_has_notes_in_slot(module, oi, ch);
                let col_dot = if active {
                    if is_playing && !eng.mute.get(ch).copied().unwrap_or(false) {
                        pal.lgreen
                    } else {
                        mix(pc, pal.white, 0.25)
                    }
                } else {
                    mix(pal.scope_bg, pal.panel_line, 0.28)
                };
                p.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(dot_x0 + ch as f32 * (dot_w + 1.5), tr.min.y + 7.0 * sc),
                        Vec2::new(dot_w, 6.0 * sc),
                    ),
                    0.0,
                    col_dot,
                );
            }

            let (line2, c2) = if is_playing {
                (
                    format!("PLAY {:02X}/{:02X}", eng.row, playing_rows),
                    pal.yellow,
                )
            } else if is_queued {
                match rows_left {
                    Some(left) => (format!("NEXT IN {left}r"), pal.yellow),
                    None => ("QUEUED".to_string(), pal.yellow),
                }
            } else {
                (format!("{rows}r {events}ev"), pal.lgray)
            };
            p.text(
                Pos2::new(tr.min.x + 9.0, tr.min.y + 26.0 * sc),
                Align2::LEFT_CENTER,
                line2,
                font_mono(mono_fs - 0.5),
                c2,
            );

            // Mini-pattern silhouette (4–6 lanes × 16 buckets) with live playhead sweep.
            let sil_y = tr.min.y + 34.0 * sc;
            let sil_bottom = if is_playing {
                tr.max.y - 7.0
            } else {
                tr.max.y - 4.0
            };
            let sil_h = sil_bottom - sil_y;
            if sil_h >= 12.0 && tr.width() > 36.0 {
                let sil_r = Rect::from_min_size(
                    Pos2::new(tr.min.x + 8.0, sil_y),
                    Vec2::new(tr.width() - 14.0, sil_h),
                );
                let play_frac = if is_playing && playing_rows > 0 {
                    Some((eng.row as f32 / playing_rows as f32).clamp(0.0, 1.0))
                } else {
                    None
                };
                draw_pattern_silhouette(p, sil_r, module, oi, pc, play_frac, pal);
            }

            // Bottom progress bar while playing
            if is_playing && playing_rows > 0 {
                let bar_bg = Rect::from_min_size(
                    Pos2::new(tr.min.x + 4.0, tr.max.y - 5.0),
                    Vec2::new(tr.width() - 6.0, 4.0),
                );
                let frac = (eng.row as f32 / playing_rows as f32).clamp(0.0, 1.0);
                p.rect_filled(bar_bg, 0.0, pal.black);
                p.rect_filled(
                    Rect::from_min_size(bar_bg.min, Vec2::new(bar_bg.width() * frac, 4.0)),
                    0.0,
                    pal.yellow,
                );
            }

            if resp.clicked() {
                let shift = ui.input(|i| i.modifiers.shift);
                launch_clip = Some((oi, shift));
            }
        }
    }

    // ── Footer hints ────────────────────────────────────────────────────
    let footer_rect = Rect::from_min_max(
        Pos2::new(main_rect.min.x, grid_rect.max.y + 2.0),
        main_rect.max,
    );
    let fp = ui.painter();
    let hint1 = if app.jam.stems_mode {
        "STEMS: scene=queue, Shift=now; cell=mute stem; Tab=CLIPS"
    } else {
        "Ctrl+1-0 clip (+Shift now)  +Q quant  +C seq  +R cap  Tab=STEMS"
    };
    fp.text(
        Pos2::new(footer_rect.min.x + 6.0, footer_rect.min.y + 7.0 * sc),
        Align2::LEFT_CENTER,
        hint1,
        font_ui((fs - 1.5).max(8.5)),
        pal.lcyan,
    );
    fp.text(
        Pos2::new(footer_rect.min.x + 6.0, footer_rect.min.y + 19.0 * sc),
        Align2::LEFT_CENTER,
        "Piano keys & pads preview notes in the locked scale.",
        font_ui((fs - 1.5).max(8.5)),
        pal.dgray,
    );

    // ── Right JAM control panel ─────────────────────────────────────────
    let rinner = panel_frame(ui, side_rect, "JAM", pal.yellow, pal, header_h);
    let mut rchild = ui.new_child(egui::UiBuilder::new().max_rect(rinner.shrink(6.0)));
    let pages = app.jam_page_count(total.max(1));
    let page = app.jam.page.min(pages - 1);
    let focus = if playing_jam {
        eng.song_pos
    } else {
        app.selected_order
    }
    .min(total.saturating_sub(1));
    let focus_pat = module.pattern_for_order(focus);

    rchild.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        let (state_txt, state_col) = if playing_jam {
            ("PLAY", pal.yellow)
        } else if eng.playing {
            ("OTHER", pal.lgray)
        } else {
            ("STOP", pal.lgray)
        };
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("STATE")
                    .font(font_mono(mono_fs - 0.5))
                    .color(pal.dgray),
            );
            ui.label(
                egui::RichText::new(state_txt)
                    .font(font_mono(mono_fs - 0.5))
                    .color(state_col),
            );
        });
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("CLIP")
                    .font(font_mono(mono_fs - 0.5))
                    .color(pal.dgray),
            );
            ui.label(
                egui::RichText::new(format!("{focus:02X} P{focus_pat:02X}"))
                    .font(font_mono(mono_fs - 0.5))
                    .color(pal.lcyan),
            );
        });
        let next_txt = match (queued, rows_left) {
            (Some(o), Some(left)) => format!("{o:02X} ({left}r)"),
            (Some(o), None) => format!("{o:02X}"),
            (None, _) => "--".to_string(),
        };
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("NEXT")
                    .font(font_mono(mono_fs - 0.5))
                    .color(pal.dgray),
            );
            ui.label(
                egui::RichText::new(next_txt)
                    .font(font_mono(mono_fs - 0.5))
                    .color(if queued.is_some() {
                        pal.yellow
                    } else {
                        pal.dgray
                    }),
            );
        });

        ui.add_space(4.0);
        let half_w = (ui.available_width() - 4.0) * 0.5;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let play_resp = bevel_button(
                ui,
                "PLAY",
                pal,
                playing_jam,
                Some(if playing_jam { pal.yellow } else { pal.lgreen }),
                Some(mix(
                    pal.scope_bg,
                    pal.lgreen,
                    if playing_jam { 0.28 } else { 0.14 },
                )),
                Vec2::new(half_w, bh),
                fs - 0.3,
            );
            draw_led_slit(ui.painter(), play_resp.rect, pal.lgreen, playing_jam, pal);
            if play_resp.clicked() {
                act = Some(Action::JamPlaySelected);
            }
            if bevel_button(
                ui,
                "STOP",
                pal,
                false,
                Some(pal.lred),
                Some(mix(
                    pal.scope_bg,
                    pal.red,
                    if pal.is_light { 0.08 } else { 0.16 },
                )),
                Vec2::new(half_w, bh),
                fs - 0.3,
            )
            .clicked()
            {
                act = Some(Action::Stop);
            }
        });

        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(format!("PAGE {}/{}", page + 1, pages))
                .font(font_mono(mono_fs - 0.5))
                .color(pal.dgray),
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if bevel_button(
                ui,
                "<<",
                pal,
                false,
                Some(pal.white),
                None,
                Vec2::new(half_w, bh),
                fs - 0.5,
            )
            .clicked()
            {
                act = Some(Action::JamPagePrev);
            }
            if bevel_button(
                ui,
                ">>",
                pal,
                false,
                Some(pal.white),
                None,
                Vec2::new(half_w, bh),
                fs - 0.5,
            )
            .clicked()
            {
                act = Some(Action::JamPageNext);
            }
        });

        ui.add_space(6.0);
        let scale_idx = module.scale_idx();
        let root_pc = module.scale_root_pc();
        let scale_lock = module.scale_lock;
        let scale_snaps = module.scale_snaps();
        ui.label(
            egui::RichText::new("SCALE LOCK")
                .font(font_ui_bold(fs - 0.5))
                .color(pal.lblue),
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let lock_resp = bevel_button(
                ui,
                "LOCK",
                pal,
                scale_lock,
                Some(if scale_lock { pal.yellow } else { pal.lgray }),
                if scale_lock {
                    Some(mix(pal.scope_bg, pal.yellow, 0.20))
                } else {
                    None
                },
                Vec2::new(48.0 * sc, bh - 2.0),
                fs - 0.8,
            );
            draw_led_slit(ui.painter(), lock_resp.rect, pal.yellow, scale_lock, pal);
            if lock_resp.clicked() {
                act = Some(Action::JamScaleLockToggle);
            }
            if bevel_button(
                ui,
                "<",
                pal,
                false,
                Some(pal.white),
                None,
                Vec2::new(18.0 * sc, bh - 2.0),
                fs - 1.0,
            )
            .clicked()
            {
                act = Some(Action::JamRootStep(-1));
            }
            let root_w = (ui.available_width() - 20.0 * sc).max(24.0 * sc);
            let (rr, r_resp) = ui.allocate_exact_size(Vec2::new(root_w, bh - 2.0), Sense::click());
            mono_box(
                ui.painter(),
                rr,
                JAM_ROOT_NAMES[root_pc as usize],
                pal.yellow,
                pal,
                mono_fs - 0.5,
            );
            if r_resp.clicked() {
                act = Some(Action::JamRootCycle);
            }
            if bevel_button(
                ui,
                ">",
                pal,
                false,
                Some(pal.white),
                None,
                Vec2::new(18.0 * sc, bh - 2.0),
                fs - 1.0,
            )
            .clicked()
            {
                act = Some(Action::JamRootStep(1));
            }
        });

        let scale_name = module.scale_name();
        let open = app.jam_scale_menu_open && app.scale_menu_anchor == Some(ScaleMenuAnchor::Jam);
        let arrow = if open { "^" } else { "v" };
        let short_name: String = scale_name.chars().take(13).collect();
        let scale_resp = bevel_button(
            ui,
            &format!("{short_name} {arrow}"),
            pal,
            open,
            Some(pal.white),
            None,
            Vec2::new(ui.available_width(), bh - 2.0),
            fs - 1.0,
        );
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::unique(("lt_anchor_rect", "scale_jam")),
                scale_resp.rect,
            );
        });
        if scale_resp.clicked() {
            act = Some(Action::ScaleMenuToggle(ScaleMenuAnchor::Jam));
        }

        let (note_txt, note_col) = match app.jam.last_note {
            Some(n) if n > 0 && n < NOTE_OFF => (note_to_string(n), pal.yellow),
            _ => ("---".to_string(), pal.dgray),
        };
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("NOTE")
                    .font(font_mono(mono_fs - 0.5))
                    .color(pal.dgray),
            );
            ui.label(
                egui::RichText::new(note_txt)
                    .font(font_mono(mono_fs - 0.5))
                    .color(note_col),
            );
        });

        ui.separator();
        let intervals = if scale_snaps {
            module.scale_intervals_at(scale_idx)
        } else {
            JAM_SCALES[0].1.to_vec()
        };
        let pad_count = intervals.len().max(1);
        ui.label(
            egui::RichText::new(if scale_snaps {
                format!("SCALE PADS {pad_count}")
            } else {
                format!("FREE PADS {pad_count}")
            })
            .font(font_ui_bold(fs - 1.0))
            .color(if scale_snaps { pal.lblue } else { pal.dgray }),
        );

        let max_offset = intervals.iter().copied().max().unwrap_or(0);
        let mut base_note = 1 + (app.octave.clamp(1, 6) as i32) * 12 + root_pc as i32;
        while base_note + max_offset > 96 && base_note > 12 {
            base_note -= 12;
        }
        let rows = pad_count.div_ceil(2);
        let cap_reserve = if app.jam.captured.is_empty() {
            4.0
        } else {
            20.0 * sc
        };
        let avail_h = (ui.available_height() - cap_reserve).max(40.0);
        let pad_gap = 3.0;
        let pad_h =
            ((avail_h - (rows.saturating_sub(1)) as f32 * pad_gap) / rows as f32).clamp(16.0, 32.0);
        let pad_w = ((ui.available_width() - pad_gap - 6.0) * 0.5).max(34.0);

        egui::ScrollArea::vertical()
            .id_salt("lt_jam_pads")
            .max_height(avail_h)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for r in 0..rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = pad_gap;
                        for c in 0..2 {
                            let pi = r * 2 + c;
                            if pi >= intervals.len() {
                                break;
                            }
                            let note = (base_note + intervals[pi]).clamp(1, 96) as u8;
                            let active = app.jam.last_note == Some(note);
                            let (pr, resp) =
                                ui.allocate_exact_size(Vec2::new(pad_w, pad_h), Sense::click());
                            let bg = if active {
                                mix(pal.scope_bg, pal.yellow, 0.25)
                            } else if pi == 0 {
                                mix(pal.panel_head, pal.cyan, 0.22)
                            } else {
                                pal.panel_bg2
                            };
                            let border = if active {
                                pal.yellow
                            } else if resp.hovered() {
                                pal.white
                            } else if pi == 0 && scale_snaps {
                                pal.lcyan
                            } else {
                                pal.panel_line_dim
                            };
                            let p = ui.painter();
                            p.rect_filled(pr, 0.0, bg);
                            p.rect_stroke(
                                pr,
                                0.0,
                                Stroke::new(1.0_f32, border),
                                egui::StrokeKind::Inside,
                            );
                            p.text(
                                pr.center(),
                                Align2::CENTER_CENTER,
                                note_to_string(note),
                                font_mono(mono_fs - 0.5),
                                if active { pal.yellow } else { pal.white },
                            );
                            if resp.clicked() {
                                act = Some(Action::JamPadNote(note));
                            }
                        }
                    });
                }
            });

        if !app.jam.captured.is_empty() {
            ui.add_space(4.0);
            let mut seq_txt = String::new();
            for (i, &s) in app.jam.captured.iter().rev().take(5).rev().enumerate() {
                if i > 0 {
                    seq_txt.push('>');
                }
                seq_txt.push_str(&format!("{s:02X}"));
            }
            ui.label(
                egui::RichText::new(seq_txt)
                    .font(font_mono(mono_fs - 1.0))
                    .color(pal.lgreen),
            );
        }
    });

    if let Some((oi, immediate)) = launch_clip {
        app.jam_clip(oi, immediate);
        dirty = true;
    }
    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}
