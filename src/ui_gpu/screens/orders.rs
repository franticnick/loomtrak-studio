//! Native real-resolution Orders / Song Settings screen (`F12 SONG`).
//!
//! Features cartridge-style pattern rows with per-channel activity heatmaps,
//! double-click-to-open-in-F2, an interactive Song Structure Mini-Timeline,
//! hardware-grouped Timing/Engine/Stats/Export rack cards, a live pulsing BPM
//! beat LED, and a clickable 12-note Song Scale audition strip with diatonic
//! triad readout.

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::engine::{Engine, PlayMode};
use crate::model::{LaneRef, JAM_ROOT_NAMES, NOTE_OFF};
use crate::ui::app::{Action, App, Screen, FOLLOW_PAUSED_HINT};
use crate::ui::fb::take_chars;
use crate::ui::layout::ScaleMenuAnchor;

use crate::ui_gpu::theme::{classic_pattern_color, font_mono, font_ui, font_ui_bold, mix, Palette};
use crate::ui_gpu::widgets::{
    bevel_button, draw_triangle_down, draw_triangle_up, mono_box, panel_frame, scroll_wheel_steps,
};

fn triad_label(root_pc: u8, semi: u8, mask: u16) -> Option<String> {
    let third_maj = (mask & (1u16 << ((semi + 4) % 12))) != 0;
    let third_min = (mask & (1u16 << ((semi + 3) % 12))) != 0;
    let fifth_p = (mask & (1u16 << ((semi + 7) % 12))) != 0;
    let fifth_d = (mask & (1u16 << ((semi + 6) % 12))) != 0;
    let suffix = if third_maj && fifth_p {
        ""
    } else if third_min && fifth_p {
        "m"
    } else if third_min && fifth_d {
        "°"
    } else {
        return None;
    };
    let name = JAM_ROOT_NAMES[(root_pc as usize + semi as usize) % 12];
    Some(format!("{name}{suffix}"))
}

pub fn draw_orders_screen(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) -> bool {
    let mut dirty = false;
    let mut act = None;
    let mut open_pat_in_f2: Option<usize> = None;
    let module = &eng.module;
    let total_orders = module.orders.len();
    let total_pats = module.patterns.len();
    let cur_pat_idx = app.current_pattern_index(module);
    let ch_count = module.channels.max(1);
    let restart_pos = module.restart_pos as usize;
    let header_h = (19.0 * sc).round();
    let fs = (11.5 * sc).clamp(10.0, 14.5);
    let mono_fs = (11.5 * sc).clamp(10.0, 14.5);
    let gap = 4.0;

    let left_w = (rect.width() * 0.36).clamp(250.0, 390.0).round();
    let left_rect = Rect::from_min_size(rect.min, Vec2::new(left_w, rect.height()));
    let right_rect = Rect::from_min_max(Pos2::new(left_rect.max.x + gap, rect.min.y), rect.max);

    // Count pattern usage across primary orders and per-channel lane overrides.
    // Deduplicate patterns per slot with a stamp array (O(orders * channels)
    // per frame, zero per-slot Vec allocations or O(channels) `contains` scans).
    let mut pat_counts = vec![0usize; total_pats];
    let mut seen_stamp = vec![0u32; total_pats];
    for slot in 0..total_orders {
        let stamp = (slot as u32).wrapping_add(1);
        let primary = module.pattern_for_order(slot);
        for ch in 0..ch_count {
            let eff = match module.lane_ref(slot, ch) {
                LaneRef::Primary => Some(primary),
                LaneRef::Pattern(p) => Some(p as usize),
                LaneRef::Off => None,
            };
            if let Some(p) = eff {
                if p < total_pats && seen_stamp[p] != stamp {
                    seen_stamp[p] = stamp;
                    pat_counts[p] += 1;
                }
            }
        }
    }
    let used_pats = pat_counts.iter().filter(|&&c| c > 0).count();
    let playing_order = if eng.playing && matches!(eng.mode, PlayMode::Song | PlayMode::Jam) {
        Some(eng.song_pos.min(total_orders.saturating_sub(1)))
    } else {
        None
    };

    // ── Left panel: Cartridge-style Patterns list ───────────────────────
    let linner = panel_frame(
        ui,
        left_rect,
        &format!(
            "PATTERNS {:02X} ({used_pats}/{total_pats} used)",
            total_pats
        ),
        pal.yellow,
        pal,
        header_h,
    );
    // Quick "+NEW" pill inside the PATTERNS header bar.
    let new_r = Rect::from_min_size(
        Pos2::new(left_rect.max.x - 48.0 * sc, left_rect.min.y + 2.0),
        Vec2::new(44.0 * sc, header_h - 4.0),
    );
    let new_resp = ui.interact(
        new_r,
        ui.scope_id().with("lt_orders_hdr_new"),
        Sense::click(),
    );
    {
        let np = ui.painter();
        np.rect_filled(
            new_r,
            0.0,
            if new_resp.hovered() {
                mix(pal.btn_bg_hover, pal.lgreen, 0.25)
            } else {
                mix(pal.scope_bg, pal.lgreen, 0.16)
            },
        );
        np.rect_stroke(
            new_r,
            0.0,
            Stroke::new(1.0_f32, pal.lgreen),
            egui::StrokeKind::Inside,
        );
        np.text(
            new_r.center(),
            Align2::CENTER_CENTER,
            "+NEW",
            font_mono((mono_fs - 2.6).max(7.5)),
            pal.lgreen,
        );
    }
    if new_resp.clicked() {
        act = Some(Action::NewPattern);
    }

    let playing_pat = if eng.playing {
        Some(eng.pattern_index)
    } else {
        None
    };
    let row_h = (28.0 * sc).clamp(24.0, 34.0).round();

    let sync_id = egui::Id::unique("lt_orders_last_pat_sync");
    let prev_pat = ui.ctx().data(|d| d.get_temp::<usize>(sync_id));
    let pat_changed = prev_pat != Some(cur_pat_idx);
    ui.ctx().data_mut(|d| d.insert_temp(sync_id, cur_pat_idx));

    let mut lchild = ui.new_child(egui::UiBuilder::new().max_rect(linner.shrink(3.0)));
    egui::ScrollArea::vertical()
        .id_salt("lt_orders_pats")
        .auto_shrink([false, false])
        .show(&mut lchild, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for pi in 0..total_pats {
                let sel = pi == cur_pat_idx;
                let play = playing_pat == Some(pi);
                let (rr, resp) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::click());
                if sel && pat_changed {
                    resp.scroll_to_me(Some(egui::Align::Center));
                }
                let pat_col = classic_pattern_color(app.theme, pi);
                let count = pat_counts.get(pi).copied().unwrap_or(0);
                let unused = count == 0;
                let bg = if play {
                    pal.play_row_bg
                } else if sel {
                    mix(pal.select_bg, pat_col, 0.22)
                } else if resp.hovered() {
                    mix(pal.panel_bg2, pat_col, 0.14)
                } else if pi % 2 == 0 {
                    mix(pal.panel_bg, pal.panel_bg2, 0.35)
                } else {
                    pal.panel_bg
                };
                let p = ui.painter();
                p.rect_filled(rr, 0.0, bg);
                p.rect_filled(
                    Rect::from_min_size(rr.min, Vec2::new(3.0, rr.height())),
                    0.0,
                    if play {
                        pal.lred
                    } else if sel {
                        pal.yellow
                    } else if unused {
                        pal.panel_line_dim
                    } else {
                        pat_col
                    },
                );
                p.rect_stroke(
                    rr,
                    0.0,
                    Stroke::new(
                        1.0_f32,
                        if sel {
                            pal.yellow
                        } else if resp.hovered() {
                            pal.white
                        } else {
                            pal.panel_line_dim
                        },
                    ),
                    egui::StrokeKind::Inside,
                );

                let (rows, events) = module
                    .pattern_at(pi)
                    .map(|pt| {
                        (
                            pt.rows.max(1),
                            pt.cells.iter().filter(|c| !c.is_empty()).count(),
                        )
                    })
                    .unwrap_or((1, 0));

                let marker = if play {
                    "►"
                } else if sel {
                    "★"
                } else {
                    " "
                };
                let fg = if play || sel {
                    pal.yellow
                } else if unused {
                    pal.dgray
                } else {
                    pat_col
                };
                let top_y = rr.min.y + rr.height() * 0.34;
                p.text(
                    Pos2::new(rr.min.x + 7.0, top_y),
                    Align2::LEFT_CENTER,
                    format!("{marker} P{pi:02X}  {rows:2}r  {events:3}ev"),
                    font_mono((mono_fs - 1.2).max(8.0)),
                    fg,
                );

                // Usage pill (`×3` or dim `UNUSED`).
                let (u_txt, u_col) = if unused {
                    ("UNUSED".to_string(), pal.dgray)
                } else {
                    (format!("×{count}"), pal.lcyan)
                };
                let pill_w = if unused { 42.0 * sc } else { 26.0 * sc };
                let pill_r = Rect::from_min_size(
                    Pos2::new(rr.max.x - pill_w - 5.0, top_y - 6.0 * sc),
                    Vec2::new(pill_w, 12.0 * sc),
                );
                p.rect_filled(
                    pill_r,
                    0.0,
                    mix(bg, u_col, if unused { 0.08 } else { 0.22 }),
                );
                p.rect_stroke(
                    pill_r,
                    0.0,
                    Stroke::new(1.0_f32, if unused { pal.panel_line_dim } else { u_col }),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    pill_r.center(),
                    Align2::CENTER_CENTER,
                    u_txt,
                    font_mono((mono_fs - 3.0).max(7.0)),
                    u_col,
                );

                // Per-channel mini note-density heatmap strip along the bottom half.
                let hm_r = Rect::from_min_max(
                    Pos2::new(rr.min.x + 8.0, rr.max.y - 8.5 * sc),
                    Pos2::new(rr.max.x - 6.0, rr.max.y - 3.0),
                );
                if let Some(pt) = module.pattern_at(pi) {
                    if hm_r.width() >= 16.0 {
                        let cw = (hm_r.width() / ch_count as f32).max(2.0);
                        for ch in 0..ch_count {
                            let mut hits = 0usize;
                            for r in 0..pt.rows {
                                let c = pt.get(r, ch, ch_count);
                                if c.note > 0 && c.note < NOTE_OFF {
                                    hits += 1;
                                }
                            }
                            let dens = (hits as f32 / (pt.rows as f32 * 0.45)).clamp(0.0, 1.0);
                            let bx = hm_r.min.x + (ch as f32 / ch_count as f32) * hm_r.width();
                            let bw = (cw - 1.0).max(1.5);
                            let col = if hits == 0 {
                                mix(bg, pal.dgray, 0.22)
                            } else {
                                mix(pat_col, pal.yellow, dens * 0.55)
                            };
                            p.rect_filled(
                                Rect::from_min_size(
                                    Pos2::new(bx, hm_r.min.y),
                                    Vec2::new(bw, hm_r.height()),
                                ),
                                0.0,
                                col,
                            );
                        }
                    }
                }

                // Double-click opens directly in F2 Pattern Editor!
                if resp.double_clicked() {
                    open_pat_in_f2 = Some(pi);
                } else if resp.clicked() {
                    act = Some(Action::PatternSelect(pi));
                }
            }
        });

    // ── Right panel: Hardware-grouped Song Settings ─────────────────────
    let rinner = panel_frame(ui, right_rect, "SONG SETTINGS", pal.yellow, pal, header_h);
    let rheader = Rect::from_min_size(right_rect.min, Vec2::new(right_rect.width(), header_h));
    let mut rchild = ui.new_child(egui::UiBuilder::new().max_rect(rinner.shrink(8.0)));
    let bh = (21.0 * sc).clamp(18.0, 26.0);
    let beat1_pulse =
        eng.playing && !eng.paused && !app.reduced_motion && eng.row.is_multiple_of(16);
    let est_secs = module.rough_duration_secs().round().max(0.0) as u64;
    let row_ms = (module.speed.max(1) as f32 * 2500.0) / module.bpm.max(32) as f32;

    let scroll_out = egui::ScrollArea::vertical()
        .id_salt("lt_orders_settings")
        .auto_shrink([false, false])
        .show(&mut rchild, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0 * sc;
            let content_w = (ui.available_width() - 2.0).max(260.0 * sc);
            let card_gap = 8.0 * sc;
            let card_pad = 9.0 * sc;
            let frame_border = 2.0; // 1px stroke on each side
            let card_bg = mix(pal.panel_bg, pal.panel_bg2, 0.30);

            // ── Module Identity Row ─────────────────────────────────────
            let mname = if module.name.is_empty() {
                "(untitled)"
            } else {
                &module.name
            };
            ui.allocate_ui_with_layout(
                Vec2::new(content_w, bh + 4.0 * sc),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(content_w);
                    ui.spacing_mut().item_spacing.x = 8.0 * sc;
                    ui.label(
                        egui::RichText::new("MODULE")
                            .font(font_mono((mono_fs - 1.5).max(8.0)))
                            .color(pal.dgray),
                    );
                    ui.label(
                        egui::RichText::new(mname)
                            .font(font_ui_bold(fs + 1.4))
                            .color(pal.lcyan),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if bevel_button(
                            ui,
                            "Rename",
                            pal,
                            false,
                            Some(pal.lgray),
                            None,
                            Vec2::new(72.0 * sc, bh),
                            fs - 0.6,
                        )
                        .clicked()
                        {
                            act = Some(Action::RenameModule);
                        }
                    });
                },
            );

            // ── Interactive Song Structure Mini-Timeline ────────────────
            if total_orders > 0 {
                egui::Frame::NONE
                    .fill(pal.scope_bg)
                    .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                    .inner_margin(egui::Margin::symmetric((card_pad).round().clamp(-128.0, 127.0) as i8, (7.0 * sc).round().clamp(-128.0, 127.0) as i8))
                    .show(ui, |ui| {
                        let inner_w = (content_w - 2.0 * card_pad - frame_border).max(160.0);
                        ui.set_width(inner_w);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("SONG TIMELINE")
                                    .font(font_ui_bold(fs - 0.8))
                                    .color(pal.yellow),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{total_orders} slots · {:02}:{:02} · R{restart_pos:02X}",
                                        est_secs / 60,
                                        est_secs % 60
                                    ))
                                    .font(font_mono((mono_fs - 1.8).max(7.5)))
                                    .color(pal.lgray),
                                );
                            });
                        });
                        ui.add_space(4.0 * sc);
                        let (tl_r, tl_resp) = ui.allocate_exact_size(
                            Vec2::new(inner_w, (22.0 * sc).round()),
                            Sense::click(),
                        );
                        let tp = ui.painter();
                        for oi in 0..total_orders {
                            let pat_i = module.pattern_for_order(oi);
                            let x0 = tl_r.min.x + (oi as f32 / total_orders as f32) * tl_r.width();
                            let x1 = tl_r.min.x + ((oi + 1) as f32 / total_orders as f32) * tl_r.width();
                            let br = Rect::from_min_max(
                                Pos2::new(x0 + 0.5, tl_r.min.y + 1.0),
                                Pos2::new((x1 - 0.5).max(x0 + 2.0), tl_r.max.y - 1.0),
                            );
                            let pc = classic_pattern_color(app.theme, pat_i);
                            let is_sel = oi == app.selected_order;
                            let is_play = playing_order == Some(oi);
                            tp.rect_filled(
                                br,
                                0.0,
                                mix(
                                    pal.scope_bg,
                                    pc,
                                    if is_play {
                                        0.65
                                    } else if is_sel {
                                        0.48
                                    } else {
                                        0.26
                                    },
                                ),
                            );
                            tp.rect_stroke(br, 0.0, Stroke::new(
                                    1.0_f32,
                                    if is_play {
                                        pal.lred
                                    } else if is_sel {
                                        pal.yellow
                                    } else {
                                        pc
                                    },
                                ), egui::StrokeKind::Inside);
                            if oi == restart_pos {
                                tp.rect_filled(
                                    Rect::from_min_size(br.min, Vec2::new(2.5, br.height())),
                                    0.0,
                                    pal.lcyan,
                                );
                            }
                            if br.width() >= 24.0 * sc {
                                tp.text(
                                    br.center(),
                                    Align2::CENTER_CENTER,
                                    format!("P{pat_i:02X}"),
                                    font_mono((mono_fs - 2.6).max(7.2)),
                                    if is_sel || is_play { pal.white } else { pc },
                                );
                            }
                        }
                        if tl_resp.clicked() {
                            if let Some(pos) = tl_resp.interact_pointer_pos() {
                                let frac =
                                    ((pos.x - tl_r.min.x) / tl_r.width().max(1.0)).clamp(0.0, 0.9999);
                                let target = (frac * total_orders as f32) as usize;
                                app.select_order(target);
                                dirty = true;
                            }
                        }
                    });
            }

            // ── Rack Row: Timing & Engine | Stats & Usage Gauge ─────────
            let cur_order = app.selected_order.min(total_orders.saturating_sub(1));
            let cur_pat = module.orders.get(cur_order).copied().unwrap_or(0) as usize;
            let cur_rows = module.pattern_at(cur_pat).map(|p| p.rows).unwrap_or(0);
            let total_events: usize = module
                .patterns
                .iter()
                .map(|p| p.cells.iter().filter(|c| !c.is_empty()).count())
                .sum();
            let overrides = module.arranger_override_count();

            // Shared target height keeps both side-by-side cards flush on bottom.
            let rack_card_h_id = egui::Id::unique("lt_orders_rack_h");
            let prev_rack_h = ui
                .ctx()
                .data(|d| d.get_temp::<f32>(rack_card_h_id))
                .unwrap_or(200.0 * sc);
            let c1_w = ((content_w - card_gap) * 0.50).floor();
            let c2_w = (content_w - card_gap - c1_w).max(160.0 * sc);
            let mut max_card_h = 0.0_f32;

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = card_gap;

                // Card 1: TIMING & ENGINE
                let r1 = ui.allocate_ui_with_layout(
                    Vec2::new(c1_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(c1_w);
                        ui.set_max_width(c1_w);
                        egui::Frame::NONE
                            .fill(card_bg)
                            .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                            .inner_margin(egui::Margin::same((card_pad).round().clamp(-128.0, 127.0) as i8))
                            .show(ui, |ui| {
                                let inner_w = (c1_w - 2.0 * card_pad - frame_border).max(120.0);
                                ui.set_width(inner_w);
                                ui.set_min_height((prev_rack_h - 2.0 * card_pad - frame_border).max(0.0));
                        ui.spacing_mut().item_spacing.y = 4.0 * sc;

                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("TIMING & ENGINE")
                                    .font(font_ui_bold(fs - 0.8))
                                    .color(pal.yellow),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new(format!("{row_ms:.0}ms/row"))
                                        .font(font_mono((mono_fs - 2.2).max(7.5)))
                                        .color(pal.dgray),
                                );
                                let (led_r, _) =
                                    ui.allocate_exact_size(Vec2::new(7.0 * sc, 7.0 * sc), Sense::hover());
                                let led_col = if beat1_pulse {
                                    pal.yellow
                                } else if eng.playing {
                                    pal.lgreen
                                } else {
                                    pal.panel_line_dim
                                };
                                ui.painter().rect_filled(led_r, 0.0, led_col);
                            });
                        });
                        ui.add_space(2.0 * sc);
                        for (lbl, val, dec, inc, hint) in [
                            ("Channels", format!("{}", module.channels), Action::ChanDec, Action::ChanInc, None),
                            ("Speed", format!("{}", module.speed), Action::SpeedDec, Action::SpeedInc, None),
                            ("BPM", format!("{}", module.bpm), Action::BpmDec, Action::BpmInc, None),
                            ("Restart order", format!("{:02X}", module.restart_pos), Action::RestartDec, Action::RestartInc, None),
                            ("Order pattern", format!("{cur_pat:02X}"), Action::OrderPatternDec, Action::OrderPatternInc, Some("sel")),
                            ("Pattern rows", format!("{cur_rows}"), Action::RowsDec, Action::RowsInc, Some("±4")),
                        ] {
                            if let Some(a) = draw_stepper_row(
                                ui,
                                inner_w,
                                lbl,
                                &val,
                                hint,
                                dec,
                                inc,
                                pal,
                                sc,
                                bh - 1.0,
                                fs - 0.4,
                                mono_fs - 0.4,
                            ) {
                                act = Some(a);
                            }
                        }
                        ui.add_space(4.0 * sc);
                        let linear = module.linear();
                        let eng_lbl = if linear {
                            "PITCH: LINEAR"
                        } else {
                            "PITCH: AMIGA"
                        };
                        let eng_col = if linear { pal.lcyan } else { pal.yellow };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0 * sc;
                            let badge_w = if linear { 0.0 } else { 70.0 * sc + 6.0 * sc };
                            let btn_w = (inner_w - badge_w).max(100.0 * sc);
                            if bevel_button(
                                ui,
                                eng_lbl,
                                pal,
                                true,
                                Some(eng_col),
                                Some(mix(pal.scope_bg, eng_col, 0.14)),
                                Vec2::new(btn_w, bh + 1.0),
                                fs - 0.6,
                            )
                            .clicked()
                            {
                                act = Some(Action::ToggleLinear);
                            }
                            if !linear {
                                let (pr, _) = ui.allocate_exact_size(
                                    Vec2::new(70.0 * sc, bh + 1.0),
                                    Sense::hover(),
                                );
                                let pp = ui.painter();
                                pp.rect_filled(pr, 0.0, mix(pal.scope_bg, pal.yellow, 0.16));
                                pp.rect_stroke(pr, 0.0, Stroke::new(1.0_f32, pal.yellow), egui::StrokeKind::Inside);
                                pp.text(
                                    pr.center(),
                                    Align2::CENTER_CENTER,
                                    "PAULA 4CH",
                                    font_mono((mono_fs - 2.8).max(7.0)),
                                    pal.yellow,
                                );
                            }
                        });
                        });
                    },
                );
                max_card_h = max_card_h.max(r1.response.rect.height());

                // Card 2: SONG STATS & USAGE GAUGE
                let r2 = ui.allocate_ui_with_layout(
                    Vec2::new(c2_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(c2_w);
                        ui.set_max_width(c2_w);
                        egui::Frame::NONE
                            .fill(pal.scope_bg)
                            .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                            .inner_margin(egui::Margin::same((card_pad).round().clamp(-128.0, 127.0) as i8))
                            .show(ui, |ui| {
                                let inner_w = (c2_w - 2.0 * card_pad - frame_border).max(120.0);
                                ui.set_width(inner_w);
                                ui.set_min_height((prev_rack_h - 2.0 * card_pad - frame_border).max(0.0));
                        ui.spacing_mut().item_spacing.y = 5.0 * sc;

                        let usage_frac = if total_pats > 0 {
                            (used_pats as f32 / total_pats as f32).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("SONG STATS")
                                    .font(font_ui_bold(fs - 0.8))
                                    .color(pal.lcyan),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{used_pats}/{total_pats} used ({:.0}%)",
                                        usage_frac * 100.0
                                    ))
                                    .font(font_mono((mono_fs - 2.2).max(7.2)))
                                    .color(pal.dgray),
                                );
                            });
                        });
                        // Pattern Usage Gauge bar
                        let (gr, _) = ui.allocate_exact_size(
                            Vec2::new(inner_w, (9.0 * sc).round()),
                            Sense::hover(),
                        );
                        let gp = ui.painter();
                        gp.rect_filled(gr, 0.0, mix(pal.scope_bg, pal.panel_bg2, 0.55));
                        gp.rect_filled(
                            Rect::from_min_size(
                                gr.min,
                                Vec2::new((gr.width() * usage_frac).max(2.0), gr.height()),
                            ),
                            0.0,
                            mix(pal.lcyan, pal.lgreen, usage_frac),
                        );
                        gp.rect_stroke(gr, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim), egui::StrokeKind::Inside);
                        ui.add_space(2.0 * sc);

                        // Clean 2-column stat tile grid
                        let stat_gap = 6.0 * sc;
                        let tile_w = ((inner_w - stat_gap) * 0.5).floor();
                        let tile_h = (28.0 * sc).round();
                        let pairs = [
                            ("ORDERS", format!("{total_orders}"), pal.white, "PATTERNS", format!("{total_pats}"), pal.white),
                            (
                                "OVERRIDES",
                                format!("{overrides}"),
                                if overrides > 0 { pal.yellow } else { pal.dgray },
                                "EVENTS",
                                format!("{total_events}"),
                                pal.yellow,
                            ),
                            (
                                "GRIDS",
                                format!("{}", module.grids.len()),
                                pal.lcyan,
                                "GROUPS",
                                format!("{}", module.channel_groups.len()),
                                pal.lcyan,
                            ),
                        ];
                        for (l1, v1, c1, l2, v2, c2) in pairs {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = stat_gap;
                                for (lbl, val, col) in [(l1, v1, c1), (l2, v2, c2)] {
                                    let (tr, _) = ui.allocate_exact_size(
                                        Vec2::new(tile_w, tile_h),
                                        Sense::hover(),
                                    );
                                    let tp = ui.painter();
                                    tp.rect_filled(tr, 0.0, mix(pal.scope_bg, pal.panel_bg2, 0.42));
                                    tp.rect_stroke(tr, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim), egui::StrokeKind::Inside);
                                    tp.text(
                                        Pos2::new(tr.min.x + 8.0 * sc, tr.center().y),
                                        Align2::LEFT_CENTER,
                                        lbl,
                                        font_mono((mono_fs - 2.4).max(7.2)),
                                        pal.dgray,
                                    );
                                    tp.text(
                                        Pos2::new(tr.max.x - 8.0 * sc, tr.center().y),
                                        Align2::RIGHT_CENTER,
                                        val,
                                        font_mono(mono_fs),
                                        col,
                                    );
                                }
                            });
                        }
                        // Highlighted full-width LENGTH readout tile
                        let (lr, _) = ui.allocate_exact_size(
                            Vec2::new(inner_w, (30.0 * sc).round()),
                            Sense::hover(),
                        );
                        let lp = ui.painter();
                        lp.rect_filled(lr, 0.0, mix(pal.scope_bg, pal.lgreen, 0.10));
                        lp.rect_stroke(lr, 0.0, Stroke::new(1.0_f32, mix(pal.panel_line_dim, pal.lgreen, 0.45)), egui::StrokeKind::Inside);
                        lp.text(
                            Pos2::new(lr.min.x + 8.0 * sc, lr.center().y),
                            Align2::LEFT_CENTER,
                            "TOTAL LENGTH",
                            font_mono((mono_fs - 2.0).max(7.5)),
                            pal.lgreen,
                        );
                        lp.text(
                            Pos2::new(lr.max.x - 8.0 * sc, lr.center().y),
                            Align2::RIGHT_CENTER,
                            format!("{:02}:{:02}", est_secs / 60, est_secs % 60),
                            font_mono(mono_fs + 1.0),
                            pal.lgreen,
                        );
                        });
                    },
                );
                max_card_h = max_card_h.max(r2.response.rect.height());
            });
            if (max_card_h - prev_rack_h).abs() > 1.0 && max_card_h > 0.0 {
                ui.ctx().data_mut(|d| d.insert_temp(rack_card_h_id, max_card_h));
            }

            // ── Full-Width Actions & Export Deck ────────────────────────
            egui::Frame::NONE
                .fill(card_bg)
                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                .inner_margin(egui::Margin::symmetric((card_pad).round().clamp(-128.0, 127.0) as i8, (7.0 * sc).round().clamp(-128.0, 127.0) as i8))
                .show(ui, |ui| {
                    let inner_w = (content_w - 2.0 * card_pad).max(160.0);
                    ui.set_width(inner_w);
                    ui.spacing_mut().item_spacing.y = 5.0 * sc;
                    let lbl_w = (54.0 * sc).round();
                    let btn_gap = 5.0 * sc;
                    let row_btns_w = (inner_w - lbl_w - btn_gap).max(120.0);

                    let draw_row_label = |ui: &mut Ui, text: &str, col: Color32| {
                        let (lr, _) = ui.allocate_exact_size(Vec2::new(lbl_w, bh + 1.0), Sense::hover());
                        ui.painter().text(
                            Pos2::new(lr.min.x, lr.center().y),
                            Align2::LEFT_CENTER,
                            text,
                            font_mono((mono_fs - 2.0).max(7.5)),
                            col,
                        );
                    };

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = btn_gap;
                        draw_row_label(ui, "OPEN", pal.dgray);
                        let items = [
                            ("Arranger", Some(pal.lcyan), Action::Tab(Screen::Arranger)),
                            ("New Pat", Some(pal.lgreen), Action::NewPattern),
                            ("Info", None, Action::SongInfo),
                            ("Analyze", Some(pal.lcyan), Action::OpenMixAnalysis),
                            ("Route", Some(pal.lblue), Action::OpenRouting),
                        ];
                        let bw = ((row_btns_w - (items.len() as f32 - 1.0) * btn_gap)
                            / items.len() as f32)
                            .max(44.0 * sc);
                        for (lbl, fg, a) in items {
                            if bevel_button(ui, lbl, pal, false, fg, None, Vec2::new(bw, bh + 1.0), fs - 0.6)
                                .clicked()
                            {
                                act = Some(a);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = btn_gap;
                        draw_row_label(ui, "EXPORT", pal.dgray);
                        let items = [
                            ("MIDI", Action::OpenMidiExport),
                            ("Song WAV", Action::ExportWav),
                            ("Pattern WAV", Action::ExportPatternWav),
                        ];
                        let bw = ((row_btns_w - (items.len() as f32 - 1.0) * btn_gap)
                            / items.len() as f32)
                            .max(48.0 * sc);
                        for (lbl, a) in items {
                            if bevel_button(ui, lbl, pal, false, None, None, Vec2::new(bw, bh + 1.0), fs - 0.6)
                                .clicked()
                            {
                                act = Some(a);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = btn_gap;
                        draw_row_label(ui, "PLAY", pal.yellow);
                        let play_song = eng.playing && eng.mode == PlayMode::Song;
                        let play_pat = eng.playing && eng.mode == PlayMode::Pattern;
                        let bw = ((row_btns_w - 2.0 * btn_gap) / 3.0).max(76.0 * sc);
                        if bevel_button(
                            ui,
                            "Play Song (F5)",
                            pal,
                            play_song,
                            Some(if play_song { pal.yellow } else { pal.white }),
                            if play_song { Some(mix(pal.scope_bg, pal.yellow, 0.20)) } else { None },
                            Vec2::new(bw, bh + 1.0),
                            fs - 0.6,
                        )
                        .clicked()
                        {
                            act = Some(Action::PlaySong);
                        }
                        if bevel_button(
                            ui,
                            "Play Pattern (F6)",
                            pal,
                            play_pat,
                            Some(if play_pat { pal.yellow } else { pal.white }),
                            if play_pat { Some(mix(pal.scope_bg, pal.yellow, 0.20)) } else { None },
                            Vec2::new(bw, bh + 1.0),
                            fs - 0.6,
                        )
                        .clicked()
                        {
                            act = Some(Action::PlayPattern);
                        }
                        if bevel_button(
                            ui,
                            "From Cursor (F7)",
                            pal,
                            false,
                            Some(pal.white),
                            None,
                            Vec2::new(bw, bh + 1.0),
                            fs - 0.6,
                        )
                        .clicked()
                        {
                            act = Some(Action::PlayFromCursor);
                        }
                    });
                });

            // ── Full-Width Song Scale Rack Card ─────────────────────────
            egui::Frame::NONE
                .fill(card_bg)
                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                .inner_margin(egui::Margin::symmetric((card_pad).round().clamp(-128.0, 127.0) as i8, (8.0 * sc).round().clamp(-128.0, 127.0) as i8))
                .show(ui, |ui| {
                    let inner_w = (content_w - 2.0 * card_pad).max(160.0);
                    ui.set_width(inner_w);
                    ui.spacing_mut().item_spacing.y = 6.0 * sc;

                    let root_pc = module.scale_root_pc();
                    let root_name = JAM_ROOT_NAMES[root_pc as usize];
                    let mask = module.scale_mask();
                    let scale_open =
                        app.jam_scale_menu_open && app.scale_menu_anchor == Some(ScaleMenuAnchor::Song);

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0 * sc;
                        let lock_w = 50.0 * sc;
                        let step_w = 22.0 * sc;
                        let root_w = 34.0 * sc;
                        let edit_w = 90.0 * sc;
                        let fit_w = 74.0 * sc;
                        let title_r = ui.label(
                            egui::RichText::new("SONG SCALE")
                                .font(font_ui_bold(fs - 0.6))
                                .color(pal.yellow),
                        );
                        let used_w = title_r.rect.width()
                            + lock_w
                            + step_w * 2.0
                            + root_w
                            + edit_w
                            + fit_w
                            + 5.0 * sc * 7.0;
                        let drop_w = (inner_w - used_w).clamp(110.0 * sc, 240.0 * sc);

                        if bevel_button(
                            ui,
                            "LOCK",
                            pal,
                            module.scale_lock,
                            Some(if module.scale_lock { pal.yellow } else { pal.lgray }),
                            if module.scale_lock {
                                Some(mix(pal.scope_bg, pal.yellow, 0.20))
                            } else {
                                None
                            },
                            Vec2::new(lock_w, bh + 1.0),
                            fs - 0.6,
                        )
                        .clicked()
                        {
                            act = Some(Action::JamScaleLockToggle);
                        }
                        if bevel_button(
                            ui,
                            "<",
                            pal,
                            false,
                            None,
                            None,
                            Vec2::new(step_w, bh + 1.0),
                            fs,
                        )
                        .clicked()
                        {
                            act = Some(Action::JamRootStep(-1));
                        }
                        let (rb, _) = ui.allocate_exact_size(Vec2::new(root_w, bh + 1.0), Sense::hover());
                        mono_box(ui.painter(), rb, root_name, pal.yellow, pal, mono_fs);
                        if bevel_button(
                            ui,
                            ">",
                            pal,
                            false,
                            None,
                            None,
                            Vec2::new(step_w, bh + 1.0),
                            fs,
                        )
                        .clicked()
                        {
                            act = Some(Action::JamRootStep(1));
                        }
                        let s_lbl = format!("{}  ", take_chars(&module.scale_name(), 16));
                        let s_resp = bevel_button(
                            ui,
                            &s_lbl,
                            pal,
                            scale_open || module.scale_snaps(),
                            Some(pal.white),
                            None,
                            Vec2::new(drop_w, bh + 1.0),
                            fs - 0.6,
                        );
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(egui::Id::unique(("lt_anchor_rect", "scale_song")), s_resp.rect);
                        });
                        let tri_pos = Pos2::new(s_resp.rect.max.x - 10.0 * sc, s_resp.rect.center().y);
                        let tri_sz = (fs * 0.68).clamp(6.0, 9.0);
                        let tri_col = if scale_open || module.scale_snaps() {
                            pal.yellow
                        } else {
                            pal.white
                        };
                        if scale_open {
                            draw_triangle_up(ui.painter(), tri_pos, tri_sz, tri_col);
                        } else {
                            draw_triangle_down(ui.painter(), tri_pos, tri_sz, tri_col);
                        }
                        if s_resp.clicked() {
                            act = Some(Action::ScaleMenuToggle(ScaleMenuAnchor::Song));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 5.0 * sc;
                            let fit_pending =
                                crate::ui_gpu::dialogs::scale_fit_pending(ui.ctx(), module).is_some();
                            if bevel_button(
                                ui,
                                "FIT SONG",
                                pal,
                                fit_pending,
                                Some(if fit_pending { pal.yellow } else { pal.lgray }),
                                if fit_pending {
                                    Some(mix(pal.scope_bg, pal.yellow, 0.22))
                                } else {
                                    None
                                },
                                Vec2::new(fit_w, bh + 1.0),
                                fs - 0.6,
                            )
                            .clicked()
                            {
                                crate::ui_gpu::dialogs::open_fit_scale_dialog(ui.ctx(), module);
                                dirty = true;
                            }
                            if bevel_button(
                                ui,
                                "EDIT SCALES",
                                pal,
                                false,
                                Some(pal.lcyan),
                                None,
                                Vec2::new(edit_w, bh + 1.0),
                                fs - 0.6,
                            )
                            .clicked()
                            {
                                act = Some(Action::OpenScaleEditor);
                            }
                        });
                    });

                    // Full-width clickable 12-note audition strip (equal-width keys).
                    let key_gap = 4.0 * sc;
                    let kw = ((inner_w - 11.0 * key_gap) / 12.0).max(20.0 * sc);
                    let kh = (30.0 * sc).round();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = key_gap;
                        for semi in 0..12u8 {
                            let pc = (root_pc as usize + semi as usize) % 12;
                            let on = (mask & (1u16 << semi)) != 0;
                            let is_root = semi == 0;
                            let (kr, kresp) =
                                ui.allocate_exact_size(Vec2::new(kw, kh), Sense::click());
                            let bg = if kresp.hovered() {
                                mix(pal.select_bg, if is_root { pal.lcyan } else { pal.yellow }, 0.35)
                            } else if is_root {
                                mix(pal.scope_bg, pal.lcyan, 0.28)
                            } else if on {
                                mix(pal.scope_bg, pal.yellow, 0.22)
                            } else {
                                pal.scope_bg
                            };
                            let border = if kresp.hovered() {
                                pal.white
                            } else if is_root {
                                pal.lcyan
                            } else if on {
                                pal.yellow
                            } else {
                                pal.panel_line_dim
                            };
                            let fg = if is_root {
                                pal.lcyan
                            } else if on {
                                pal.yellow
                            } else {
                                pal.dgray
                            };
                            let kp = ui.painter();
                            kp.rect_filled(kr, 0.0, bg);
                            kp.rect_stroke(kr, 0.0, Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
                            kp.text(
                                kr.center(),
                                Align2::CENTER_CENTER,
                                JAM_ROOT_NAMES[pc],
                                font_mono((mono_fs - 0.5).max(8.0)),
                                fg,
                            );
                            if kresp.clicked() {
                                // Audition pitch starting from C-4 (XM note 49 + pc).
                                let note = 49u8.saturating_add(root_pc).saturating_add(semi);
                                act = Some(Action::JamPadNote(note));
                            }
                        }
                    });

                    // Computed diatonic triad preview row as crisp mini-pills.
                    let triads: Vec<String> = (0..12u8)
                        .filter(|&s| (mask & (1u16 << s)) != 0)
                        .filter_map(|s| triad_label(root_pc, s, mask))
                        .collect();
                    if !triads.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0 * sc;
                            ui.spacing_mut().item_spacing.y = 4.0 * sc;
                            ui.label(
                                egui::RichText::new("CHORDS")
                                    .font(font_mono((mono_fs - 2.2).max(7.5)))
                                    .color(pal.dgray),
                            );
                            for ch in &triads {
                                let pill_w =
                                    (ch.chars().count().max(1) as f32 * 7.2 * sc + 12.0 * sc)
                                        .max(28.0 * sc);
                                let (pr, _) = ui.allocate_exact_size(
                                    Vec2::new(pill_w, (18.0 * sc).round()),
                                    Sense::hover(),
                                );
                                let pp = ui.painter();
                                pp.rect_filled(pr, 0.0, mix(pal.scope_bg, pal.lcyan, 0.14));
                                pp.rect_stroke(pr, 0.0, Stroke::new(1.0_f32, mix(pal.panel_line_dim, pal.lcyan, 0.40)), egui::StrokeKind::Inside);
                                pp.text(
                                    pr.center(),
                                    Align2::CENTER_CENTER,
                                    ch,
                                    font_mono((mono_fs - 1.8).max(7.5)),
                                    pal.lcyan,
                                );
                            }
                        });
                    }
                    ui.label(
                        egui::RichText::new(
                            "Click any scale key to audition · Double-click a pattern on the left to open in F2",
                        )
                        .font(font_ui((fs - 1.2).max(8.0)))
                        .color(pal.dgray),
                    );
                });
        });

    let blocked = app.dialog.is_some()
        || app.help.overlay.is_some()
        || app.jam_scale_menu_open
        || app.pattern.menu_open
        || app.theme_menu_open;
    if !blocked {
        let settings_overflows = scroll_out.content_size.y > scroll_out.inner_rect.height() + 1.0;
        let over_rheader = ui.rect_contains_pointer(rheader);
        let over_right = ui.rect_contains_pointer(right_rect);
        if (over_rheader || (over_right && !settings_overflows)) && !module.orders.is_empty() {
            let sy = ui.input(|i| i.smooth_scroll_delta.y);
            if sy.abs() > 0.01 {
                let steps = scroll_wheel_steps(ui, "orders_sel_wheel", -sy);
                if steps != 0 {
                    let max_o = module.orders.len().saturating_sub(1) as i32;
                    let next = (app.selected_order as i32 + steps * 3).clamp(0, max_o) as usize;
                    if next != app.selected_order {
                        app.select_order(next);
                        if eng.transport_playing() && app.pattern.follow_playback {
                            app.pattern.follow_playback = false;
                            app.set_status(FOLLOW_PAUSED_HINT);
                        }
                        dirty = true;
                    }
                }
            }
        }
        if let Some(pi) = open_pat_in_f2 {
            app.execute_action(Action::PatternSelect(pi));
            app.execute_action(Action::Tab(Screen::Pattern));
            dirty = true;
        } else if let Some(a) = act {
            app.execute_action(a);
            dirty = true;
        }
    }
    dirty
}

#[allow(clippy::too_many_arguments)]
fn draw_stepper_row(
    ui: &mut Ui,
    row_w: f32,
    label: &str,
    value: &str,
    hint: Option<&str>,
    dec: Action,
    inc: Action,
    pal: &Palette,
    sc: f32,
    bh: f32,
    fs: f32,
    mono_fs: f32,
) -> Option<Action> {
    let mut act = None;
    let gap = 4.0 * sc;
    let btn_w = (24.0 * sc).round();
    let val_w = (54.0 * sc).round();
    let ctrl_w = btn_w * 2.0 + val_w + gap * 2.0;
    let lbl_w = (row_w - ctrl_w - gap).max(60.0 * sc);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let (lr, _) = ui.allocate_exact_size(Vec2::new(lbl_w, bh), Sense::hover());
        let lp = ui.painter();
        let label_galley = lp.layout_no_wrap(label.to_string(), font_ui(fs), pal.lgray);
        let ly = lr.center().y - label_galley.size().y * 0.5;
        let lx = lr.min.x;
        let label_end_x = lx + label_galley.size().x;
        lp.galley(Pos2::new(lx, ly), label_galley, pal.lgray);
        if let Some(h) = hint {
            if label_end_x + 24.0 * sc < lr.max.x {
                lp.text(
                    Pos2::new(label_end_x + 6.0 * sc, lr.center().y),
                    Align2::LEFT_CENTER,
                    h,
                    font_mono((mono_fs - 2.4).max(7.2)),
                    pal.dgray,
                );
            }
        }
        if bevel_button(
            ui,
            "-",
            pal,
            false,
            Some(pal.white),
            None,
            Vec2::new(btn_w, bh),
            fs,
        )
        .clicked()
        {
            act = Some(dec);
        }
        let (vr, _) = ui.allocate_exact_size(Vec2::new(val_w, bh), Sense::hover());
        mono_box(ui.painter(), vr, value, pal.yellow, pal, mono_fs);
        if bevel_button(
            ui,
            "+",
            pal,
            false,
            Some(pal.white),
            None,
            Vec2::new(btn_w, bh),
            fs,
        )
        .clicked()
        {
            act = Some(inc);
        }
    });
    act
}
