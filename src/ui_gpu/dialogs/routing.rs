//! Signal routing, send buses, ducking, automation graph, and macros modal.

use std::sync::Arc;

use egui::{Align2, Pos2, Rect, Sense, Stroke, Vec2};

use crate::engine::Engine;
use crate::master_fx::{synced_delay_ms, DELAY_DIV_LABELS};
use crate::model::{
    AutomationLane, MidiTarget, Module, DUCK_OFF, MAX_AUTOMATION_LANES, MAX_CHANNELS, MAX_MACROS,
};
use crate::ui::app::{
    Action, App, RoutingState, ROUTING_BUS_DELAY_FIELDS, ROUTING_BUS_REVERB_FIELDS,
    ROUTING_LANE_FIELDS, ROUTING_TABS,
};
use crate::ui::shared::{routing_knob_range, routing_knob_value, set_routing_knob_value};
use crate::ui_gpu::theme::{font_mono, font_ui, font_ui_bold, mix, Palette};
use crate::ui_gpu::widgets::{bevel_button, rotary_knob_ex};

use super::show_modal_frame;

const ROUTING_DRAG_BEFORE_ID: &str = "lt_routing_drag_before";

fn duck_source_label(module: &Module, ch: usize) -> String {
    let src = module
        .channel_duck
        .get(ch)
        .map(|d| d.source)
        .unwrap_or(DUCK_OFF);
    let channels = module.channels.clamp(1, MAX_CHANNELS);
    if src == DUCK_OFF || src as usize >= channels {
        "OFF".to_string()
    } else {
        format!("CH{:02}", src + 1)
    }
}

fn routing_knob_readout(module: &Module, channels: usize, ch: usize, field: usize) -> String {
    let val = routing_knob_value(module, channels, ch, field);
    match field {
        2 if val >= 100 => "OPEN".to_string(),
        3 => duck_source_label(module, ch),
        5 => format!("{val} ms"),
        _ => format!("{val}%"),
    }
}

fn draw_field_stepper_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    active: bool,
    dim: bool,
    pal: &Palette,
    sc: f32,
    fs: f32,
    select_action: Option<Action>,
    dec_action: Action,
    inc_action: Action,
    act: &mut Option<Action>,
) {
    let row_h = (23.0 * sc).round();
    let bh = (17.0 * sc).round();
    let frame = egui::Frame::none()
        .fill(if active {
            pal.select_bg
        } else {
            mix(pal.scope_bg, pal.panel_bg, 0.35)
        })
        .stroke(Stroke::new(
            1.0_f32,
            if active {
                pal.yellow
            } else {
                pal.panel_line_dim
            },
        ))
        .inner_margin(egui::Margin::symmetric(6.0, 2.0));
    frame.show(ui, |ui| {
        ui.set_min_height(row_h - 4.0);
        ui.horizontal(|ui| {
            let lbl_resp = ui.add_sized(
                [140.0 * sc, bh],
                egui::Label::new(
                    egui::RichText::new(label)
                        .font(font_ui_bold(fs - 0.5))
                        .color(if active { pal.yellow } else { pal.lblue }),
                )
                .sense(Sense::click()),
            );
            if lbl_resp.clicked() {
                if let Some(a) = select_action {
                    *act = Some(a);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if bevel_button(
                    ui,
                    "+",
                    pal,
                    false,
                    Some(if dim { pal.dgray } else { pal.white }),
                    None,
                    Vec2::new(22.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(inc_action);
                }
                let (vr, _) = ui.allocate_exact_size(Vec2::new(104.0 * sc, bh), Sense::hover());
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
                );
                vp.text(
                    vr.center(),
                    Align2::CENTER_CENTER,
                    value,
                    font_mono(fs - 0.4),
                    if dim {
                        pal.dgray
                    } else if active {
                        pal.yellow
                    } else {
                        pal.white
                    },
                );
                if bevel_button(
                    ui,
                    "-",
                    pal,
                    false,
                    Some(if dim { pal.dgray } else { pal.white }),
                    None,
                    Vec2::new(22.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(dec_action);
                }
            });
        });
    });
}

fn draw_automation_graph_egui(
    ui: &mut egui::Ui,
    lane: &AutomationLane,
    selected: Option<usize>,
    height: f32,
    pal: &Palette,
    mono_fs: f32,
) {
    let (gr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let p = ui.painter();
    p.rect_filled(gr, 0.0, pal.scope_bg);
    p.rect_stroke(gr, 0.0, Stroke::new(1.0_f32, pal.panel_line));
    if lane.points.is_empty() {
        p.text(
            gr.center(),
            Align2::CENTER_CENTER,
            "No points - press Ins to add at the edit row",
            font_mono(mono_fs - 0.4),
            pal.dgray,
        );
        return;
    }
    let raw_min = lane.points.first().map(|pt| pt.row).unwrap_or(0);
    let max_row = lane.points.last().map(|pt| pt.row).unwrap_or(0);
    let span = (max_row.saturating_sub(raw_min)).max(8) as f32;
    let min_row = if max_row.saturating_sub(raw_min) < 8 {
        raw_min.saturating_sub((8 - (max_row - raw_min)) / 2)
    } else {
        raw_min
    };
    let map = |row: u32, val: u8| -> Pos2 {
        let tx = (row.saturating_sub(min_row) as f32 / span).clamp(0.0, 1.0);
        let ty = (100.0 - val as f32) / 100.0;
        Pos2::new(
            gr.min.x + 8.0 + tx * (gr.width() - 16.0),
            gr.min.y + 8.0 + ty * (gr.height() - 18.0),
        )
    };

    // Grid lines at 0/50/100%.
    for (v, t) in [(0u8, 0.22), (50, 0.42), (100, 0.22)] {
        let gy = map(min_row, v).y;
        p.line_segment(
            [Pos2::new(gr.min.x + 4.0, gy), Pos2::new(gr.max.x - 4.0, gy)],
            Stroke::new(1.0_f32, mix(pal.scope_bg, pal.panel_line, t)),
        );
    }

    // Hold before first / smooth 24-step interpolation / hold after last.
    let mut pts = Vec::with_capacity(lane.points.len() * 25 + 4);
    let first = map(lane.points[0].row, lane.points[0].value);
    pts.push(Pos2::new(gr.min.x + 8.0, first.y));
    pts.push(first);
    for pair in lane.points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        for s in 0..=24 {
            let t = s as f32 / 24.0;
            let row = a.row as f32 + (b.row as f32 - a.row as f32) * t;
            let val = a.value as f32 + (b.value as f32 - a.value as f32) * t;
            pts.push(map(row.round() as u32, val.round().clamp(0.0, 100.0) as u8));
        }
    }
    let last = map(
        lane.points.last().unwrap().row,
        lane.points.last().unwrap().value,
    );
    pts.push(last);
    pts.push(Pos2::new(gr.max.x - 8.0, last.y));
    p.add(egui::Shape::line(pts, Stroke::new(1.6_f32, pal.lcyan)));

    // Outlined square point handles.
    for (i, pt) in lane.points.iter().enumerate() {
        let cp = map(pt.row, pt.value);
        let is_sel = Some(i) == selected;
        let sz = if is_sel { 8.0 } else { 6.0 };
        let hr = Rect::from_center_size(cp, Vec2::splat(sz));
        p.rect_filled(hr, 0.0, if is_sel { pal.yellow } else { pal.lgreen });
        p.rect_stroke(hr, 0.0, Stroke::new(1.0_f32, pal.white));
    }

    p.text(
        Pos2::new(gr.min.x + 6.0, gr.max.y - 7.0),
        Align2::LEFT_CENTER,
        format!("rows {min_row}-{max_row}"),
        font_mono((mono_fs - 1.2).max(7.5)),
        mix(pal.lblue, pal.dgray, 0.4),
    );
    p.text(
        Pos2::new(gr.max.x - 6.0, gr.max.y - 7.0),
        Align2::RIGHT_CENTER,
        "0-100%",
        font_mono((mono_fs - 1.2).max(7.5)),
        mix(pal.lblue, pal.dgray, 0.4),
    );
}

fn macro_mapping_label(module: &Module, idx: usize) -> String {
    let target = MidiTarget::Macro(idx as u8);
    let maps: Vec<String> = module
        .midi_map
        .iter()
        .filter(|m| m.target == target)
        .map(|m| format!("CH{} CC{}", m.channel + 1, m.controller))
        .collect();
    if maps.is_empty() {
        String::new()
    } else {
        format!("MIDI {}", maps.join(", "))
    }
}

pub(super) fn draw_routing(
    ctx: &egui::Context,
    app: &mut App,
    eng: &Engine,
    state: &RoutingState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.0);
    let mono_fs = (9.5 * sc).clamp(8.5, 11.5);
    let bh = (20.0 * sc).round();
    let mut dirty = false;
    let mut ch_knob_edit: Option<(usize, usize, i32, bool, bool, bool)> = None;
    let mut ch_field_select: Option<usize> = None;

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_routing",
        "ROUTING & AUTOMATION",
        Vec2::new(780.0 * sc, 480.0 * sc),
        pal,
        sc,
        true,
        true,
        |ui| {
            // Tabs.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for (i, lbl) in ROUTING_TABS.iter().enumerate() {
                    let active = state.tab == i;
                    if bevel_button(
                        ui,
                        &format!("{} {lbl}", i + 1),
                        pal,
                        active,
                        Some(if active { pal.yellow } else { pal.lgray }),
                        None,
                        Vec2::new(124.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::RoutingTab(i));
                    }
                }
            });
            ui.add_space(4.0);

            let body_h = (376.0 * sc).round();
            ui.allocate_ui(Vec2::new(ui.available_width(), body_h), |ui| match state.tab {
                0 => {
                    let channels = eng.module.channels.clamp(1, MAX_CHANNELS);
                    let sel_ch = state.channel.min(channels - 1);
                    let lw = (254.0 * sc).round();
                    ui.horizontal_top(|ui| {
                        // Left channel list with column headers & Send A/B mini fill bars.
                        egui::Frame::none()
                            .fill(pal.scope_bg)
                            .stroke(Stroke::new(1.0_f32, pal.panel_line))
                            .inner_margin(egui::Margin::same(4.0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                ui.set_width(lw - 8.0);
                                ui.set_min_height(body_h - 10.0);
                                ui.label(egui::RichText::new("CHANNEL ROUTING").font(font_ui_bold(fs - 0.6)).color(pal.lblue));
                                ui.label(egui::RichText::new("CH    SND-A  SND-B  FLT  DUCK").font(font_mono((mono_fs - 0.8).max(7.5))).color(mix(pal.lblue, pal.dgray, 0.4)));
                                egui::ScrollArea::vertical()
                                    .id_salt("lt_rt_ch")
                                    .max_height(body_h - 46.0 * sc)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.y = 1.5;
                                        for ch in 0..channels {
                                            let active = ch == sel_ch;
                                            let sa = eng.module.channel_send_a.get(ch).copied().unwrap_or(0);
                                            let sb = eng.module.channel_send_b.get(ch).copied().unwrap_or(0);
                                            let flt_val = eng.module.channel_filter.get(ch).copied().unwrap_or(100);
                                            let d = &eng.module.channel_duck[ch];
                                            let duck_on = d.source != DUCK_OFF && (d.source as usize) < channels && d.depth > 0;
                                            let duck_txt = if duck_on { format!("{:02}/{:02}", d.source + 1, d.depth) } else { "--".to_string() };
                                            let flt_txt = if flt_val >= 100 { "OPEN".to_string() } else { format!("{flt_val:3}%") };

                                            let (rr, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 4.0, (22.0 * sc).round()), Sense::click());
                                            let p = ui.painter();
                                            p.rect_filled(rr, 0.0, if active { pal.select_bg } else if resp.hovered() { pal.btn_bg_hover } else if ch % 2 == 0 { mix(pal.scope_bg, pal.panel_bg, 0.35) } else { pal.scope_bg });
                                            if active {
                                                p.rect_stroke(rr, 0.0, Stroke::new(1.0_f32, pal.yellow));
                                            }
                                            let col = if active { pal.yellow } else { pal.lgray };
                                            let ty = rr.min.y + 8.0 * sc;
                                            p.text(Pos2::new(rr.min.x + 4.0, ty), Align2::LEFT_CENTER, format!("CH{:02}", ch + 1), font_mono((mono_fs - 0.6).max(8.0)), col);
                                            p.text(Pos2::new(rr.min.x + 44.0 * sc, ty), Align2::LEFT_CENTER, format!("{sa:3}%"), font_mono((mono_fs - 0.6).max(8.0)), if sa > 0 { pal.lcyan } else { col });
                                            if sa > 0 {
                                                let bx = rr.min.x + 44.0 * sc;
                                                let bar_w = 30.0 * sc;
                                                p.rect_filled(Rect::from_min_size(Pos2::new(bx, rr.max.y - 4.0), Vec2::new(bar_w, 2.5)), 0.0, mix(pal.scope_bg, pal.cyan, 0.25));
                                                p.rect_filled(Rect::from_min_size(Pos2::new(bx, rr.max.y - 4.0), Vec2::new(bar_w * (sa.min(100) as f32 / 100.0), 2.5)), 0.0, pal.lcyan);
                                            }
                                            p.text(Pos2::new(rr.min.x + 88.0 * sc, ty), Align2::LEFT_CENTER, format!("{sb:3}%"), font_mono((mono_fs - 0.6).max(8.0)), if sb > 0 { pal.lmagenta } else { col });
                                            if sb > 0 {
                                                let bx = rr.min.x + 88.0 * sc;
                                                let bar_w = 30.0 * sc;
                                                p.rect_filled(Rect::from_min_size(Pos2::new(bx, rr.max.y - 4.0), Vec2::new(bar_w, 2.5)), 0.0, mix(pal.scope_bg, pal.magenta, 0.25));
                                                p.rect_filled(Rect::from_min_size(Pos2::new(bx, rr.max.y - 4.0), Vec2::new(bar_w * (sb.min(100) as f32 / 100.0), 2.5)), 0.0, pal.lmagenta);
                                            }
                                            p.text(Pos2::new(rr.min.x + 132.0 * sc, ty), Align2::LEFT_CENTER, flt_txt, font_mono((mono_fs - 0.6).max(8.0)), if flt_val < 100 { pal.yellow } else { col });
                                            p.text(Pos2::new(rr.max.x - 4.0, ty), Align2::RIGHT_CENTER, duck_txt, font_mono((mono_fs - 0.6).max(8.0)), if duck_on { pal.lred } else { col });
                                            if resp.clicked() {
                                                *act = Some(Action::RoutingSelectChannel(ch));
                                            }
                                        }
                                    });
                                });
                            });

                        // Right 3x2 rotary knob rack.
                        let rw = (ui.available_width() - 4.0).max(260.0);
                        egui::Frame::none()
                            .fill(pal.panel_bg)
                            .stroke(Stroke::new(1.0_f32, pal.panel_line))
                            .inner_margin(egui::Margin::same(8.0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                ui.set_width((rw - 16.0).max(240.0));
                                ui.set_min_height(body_h - 18.0);
                                ui.label(egui::RichText::new(format!("CHANNEL {:02} / {:02}", sel_ch + 1, channels)).font(font_ui_bold(fs + 0.5)).color(pal.yellow));
                                let duck_off = eng.module.channel_duck[sel_ch].source == DUCK_OFF;
                                let defs = [
                                    (0usize, "SEND A (DELAY)"),
                                    (1, "SEND B (REVERB)"),
                                    (2, "FILTER LPF"),
                                    (3, "DUCK SOURCE"),
                                    (4, "DUCK DEPTH"),
                                    (5, "DUCK RELEASE"),
                                ];
                                let k_r = (19.0 * sc).clamp(14.0, 24.0);
                                egui::Frame::none()
                                    .fill(pal.scope_bg)
                                    .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                                    .inner_margin(egui::Margin::same(8.0))
                                    .show(ui, |ui| {
                                        for row in 0..2 {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 18.0 * sc;
                                                for col in 0..3 {
                                                    let (field, lbl) = defs[row * 3 + col];
                                                    let (mn, mx) = routing_knob_range(channels, field);
                                                    let val = routing_knob_value(&eng.module, channels, sel_ch, field);
                                                    let readout = routing_knob_readout(&eng.module, channels, sel_ch, field);
                                                    let active = state.ch_field == field;
                                                    let dim = duck_off && (field == 4 || field == 5);
                                                    let arc = if active { pal.yellow } else if dim { pal.dgray } else { pal.lcyan };
                                                    let ev = rotary_knob_ex(
                                                        ui,
                                                        ("rt_ch_k", sel_ch, field),
                                                        lbl,
                                                        &readout,
                                                        val,
                                                        mn,
                                                        mx,
                                                        arc,
                                                        k_r,
                                                        pal,
                                                        sc * 0.85,
                                                        None,
                                                        active,
                                                    );
                                                    if ev.clicked || ev.drag_started {
                                                        ch_field_select = Some(field);
                                                    }
                                                    if ev.value.is_some() || ev.drag_started || ev.drag_stopped {
                                                        ch_knob_edit = Some((
                                                            sel_ch,
                                                            field,
                                                            ev.value.unwrap_or(val),
                                                            ev.drag_started,
                                                            ev.drag_stopped,
                                                            ev.wheel_changed,
                                                        ));
                                                    }
                                                }
                                            });
                                            ui.add_space(6.0);
                                        }
                                    });
                                ui.add_space(6.0);
                                for line in [
                                    "SEND A/B tap post-fader into the shared send buses.",
                                    "DUCK attenuates while triggered by the source channel's note-ons,",
                                    "then recovers exponentially over RELEASE.",
                                    "FILTER is a low-pass (OPEN = bypass) swept by automation.",
                                ] {
                                    ui.label(egui::RichText::new(line).font(font_ui(fs - 0.8)).color(pal.lgray));
                                }
                                ui.label(egui::RichText::new("Drag knobs vertically or scroll wheel. Up/Down selects; Left/Right adjusts.").font(font_ui(fs - 1.0)).color(mix(pal.lblue, pal.lgray, 0.35)));
                                });
                            });
                    });
                }
                1 => {
                    let bus = state.bus.min(1);
                    ui.horizontal(|ui| {
                        for (bi, lbl) in [(0usize, "BUS A  DELAY SEND"), (1, "BUS B  REVERB SEND")] {
                            let active = bus == bi;
                            if bevel_button(ui, lbl, pal, active, Some(if active { pal.yellow } else { pal.white }), None, Vec2::new(190.0 * sc, bh), fs - 0.5).clicked() {
                                *act = Some(Action::RoutingSelectBus(bi));
                            }
                        }
                    });
                    ui.add_space(6.0);
                    let bpm = eng.bpm.clamp(32, 255) as u16;
                    let (title, fields): (String, Vec<(&str, String, bool)>) = if bus == 0 {
                        let b = &eng.module.send_buses.delay;
                        let eff_ms = if b.sync {
                            format!("{} ms", synced_delay_ms(b.div, bpm).round() as i32)
                        } else {
                            format!("{} ms", b.ms)
                        };
                        (
                            format!("DELAY SEND BUS  (~{eff_ms} at {bpm} BPM)"),
                            vec![
                                ("ENABLED", if b.enabled { "ON" } else { "OFF" }.to_string(), false),
                                ("TIME MODE", if b.sync { "SYNC" } else { "FREE" }.to_string(), false),
                                ("DIVISION", DELAY_DIV_LABELS[b.div.min(5) as usize].to_string(), !b.sync),
                                ("FREE TIME", format!("{} ms", b.ms), b.sync),
                                ("FEEDBACK", format!("{}%", b.feedback), false),
                                ("TONE", format!("{}%", b.tone), false),
                                ("RETURN LEVEL", format!("{}%", b.return_level), false),
                            ],
                        )
                    } else {
                        let b = &eng.module.send_buses.reverb;
                        (
                            "REVERB SEND BUS".to_string(),
                            vec![
                                ("ENABLED", if b.enabled { "ON" } else { "OFF" }.to_string(), false),
                                ("SIZE", format!("{}%", b.size), false),
                                ("DAMP", format!("{}%", b.damp), false),
                                ("PRE-DELAY", format!("{} ms", b.predelay), false),
                                ("RETURN LEVEL", format!("{}%", b.return_level), false),
                            ],
                        )
                    };
                    let max_fields = if bus == 0 { ROUTING_BUS_DELAY_FIELDS } else { ROUTING_BUS_REVERB_FIELDS };
                    egui::Frame::none()
                        .fill(pal.panel_bg)
                        .stroke(Stroke::new(1.0_f32, pal.panel_line))
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(title).font(font_ui_bold(fs + 0.3)).color(pal.yellow));
                            ui.add_space(4.0);
                            ui.spacing_mut().item_spacing.y = 4.0;
                            for (fi, (lbl, val, dim)) in fields.into_iter().take(max_fields).enumerate() {
                                draw_field_stepper_row(
                                    ui,
                                    lbl,
                                    &val,
                                    state.bus_field == fi,
                                    dim,
                                    pal,
                                    sc,
                                    fs,
                                    Some(Action::RoutingSelectBusField(fi)),
                                    Action::RoutingStepBus(bus, fi, -1),
                                    Action::RoutingStepBus(bus, fi, 1),
                                    act,
                                );
                            }
                            ui.add_space(8.0);
                            ui.label(egui::RichText::new("Channels tap post-fader into shared wet-only buses (SEND A -> DELAY, SEND B -> REVERB).").font(font_ui(fs - 0.8)).color(pal.lgray));
                            ui.label(egui::RichText::new("Returns join the master before Master FX and limiter. B switches bus.").font(font_ui(fs - 0.8)).color(pal.lgray));
                            ui.label(egui::RichText::new("SYNC uses tempo divisions; FREE uses milliseconds. Macros can also drive RETURN LEVEL.").font(font_ui(fs - 1.0)).color(mix(pal.lblue, pal.lgray, 0.35)));
                        });
                }
                2 => {
                    let edit_row = if eng.playing && !eng.paused {
                        app.routing_edit_row_for(eng)
                    } else {
                        state.edit_row
                    };
                    let lanes = &eng.module.automation;
                    let lw = (240.0 * sc).round();
                    ui.horizontal_top(|ui| {
                        // Left lane list.
                        egui::Frame::none()
                            .fill(pal.scope_bg)
                            .stroke(Stroke::new(1.0_f32, pal.panel_line))
                            .inner_margin(egui::Margin::same(5.0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                ui.set_width(lw - 10.0);
                                ui.set_min_height(body_h - 12.0);
                                ui.label(egui::RichText::new(format!("AUTOMATION LANES {}/{}", lanes.len(), MAX_AUTOMATION_LANES)).font(font_ui_bold(fs - 0.6)).color(pal.lblue));
                                egui::ScrollArea::vertical()
                                    .id_salt("lt_rt_lanes")
                                    .max_height(body_h - 76.0 * sc)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        if lanes.is_empty() {
                                            ui.add_space(10.0);
                                            ui.label(egui::RichText::new("No lanes yet.").font(font_ui(fs - 0.5)).color(pal.dgray));
                                            ui.label(egui::RichText::new("Press N to create one").font(font_ui(fs - 0.8)).color(pal.dgray));
                                        }
                                        let sel_l = if lanes.is_empty() { 0 } else { state.lane.min(lanes.len() - 1) };
                                        for (li, lane) in lanes.iter().enumerate() {
                                            let active = li == sel_l;
                                            let txt = format!("{:02} CH{:02} {:<6} {}pt", li + 1, lane.channel + 1, lane.param.label(), lane.points.len());
                                            if bevel_button(ui, &txt, pal, active, Some(if active { pal.yellow } else { pal.lgray }), None, Vec2::new(ui.available_width() - 4.0, bh), fs - 0.9).clicked() {
                                                *act = Some(Action::RoutingSelectLane(li));
                                            }
                                        }
                                    });
                                ui.add_space(4.0);
                                ui.label(egui::RichText::new(format!("ADD ROW {edit_row:04X} (cursor)")).font(font_mono(mono_fs - 0.4)).color(mix(pal.lblue, pal.lgray, 0.35)));
                                ui.horizontal(|ui| {
                                    if bevel_button(ui, "+ LANE [N]", pal, false, Some(pal.white), None, Vec2::new(104.0 * sc, bh), fs - 0.9).clicked() {
                                        *act = Some(Action::RoutingNewLane);
                                    }
                                    if bevel_button(ui, "DEL LANE [X]", pal, false, Some(pal.lred), None, Vec2::new(104.0 * sc, bh), fs - 0.9).clicked() {
                                        *act = Some(Action::RoutingDeleteLane);
                                    }
                                });
                                });
                            });

                        // Right lane field editor + interactive envelope graph.
                        let rw = (ui.available_width() - 4.0).max(260.0);
                        egui::Frame::none()
                            .fill(pal.panel_bg)
                            .stroke(Stroke::new(1.0_f32, pal.panel_line))
                            .inner_margin(egui::Margin::same(8.0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                ui.set_width((rw - 16.0).max(240.0));
                                ui.set_min_height(body_h - 18.0);
                                if lanes.is_empty() {
                                    ui.label(egui::RichText::new("NO LANE SELECTED").font(font_ui_bold(fs + 0.3)).color(pal.yellow));
                                    for line in [
                                        "Automation lanes follow absolute song rows (order primary pattern rows summed).",
                                        "Press N or + LANE to create a Volume lane on the selected channel,",
                                        "then set CHANNEL / PARAM and add points at the edit row with Ins.",
                                        "Volume multiplies gain; Pan overrides pan; Filter sweeps the low-pass; PWM sets SID PW%.",
                                    ] {
                                        ui.label(egui::RichText::new(line).font(font_ui(fs - 0.7)).color(mix(pal.lblue, pal.lgray, 0.35)));
                                    }
                                    return;
                                }
                                let sel_l = state.lane.min(lanes.len() - 1);
                                let lane = &lanes[sel_l];
                                let sel_pt = state.point.min(lane.points.len().saturating_sub(1));
                                let point_opt = lane.points.get(sel_pt);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "LANE {:02}   CH{:02} {}   {} point(s)",
                                        sel_l + 1,
                                        lane.channel + 1,
                                        lane.param.label(),
                                        lane.points.len()
                                    ))
                                    .font(font_ui_bold(fs))
                                    .color(pal.yellow),
                                );
                                ui.spacing_mut().item_spacing.y = 3.0;
                                let lane_fields: [(&str, String, bool); ROUTING_LANE_FIELDS] = [
                                    ("CHANNEL", format!("CH{:02}", lane.channel + 1), false),
                                    ("PARAMETER", lane.param.label().to_string(), false),
                                    (
                                        "POINT",
                                        if lane.points.is_empty() { "-".to_string() } else { format!("{}/{}", sel_pt + 1, lane.points.len()) },
                                        lane.points.is_empty(),
                                    ),
                                    ("ROW", point_opt.map(|p| format!("{}", p.row)).unwrap_or_else(|| "-".into()), point_opt.is_none()),
                                    ("VALUE", point_opt.map(|p| format!("{}%", p.value)).unwrap_or_else(|| "-".into()), point_opt.is_none()),
                                ];
                                for (fi, (lbl, val, dim)) in lane_fields.into_iter().enumerate() {
                                    draw_field_stepper_row(
                                        ui,
                                        lbl,
                                        &val,
                                        state.lane_field == fi,
                                        dim,
                                        pal,
                                        sc,
                                        fs,
                                        Some(Action::RoutingSelectLaneField(fi)),
                                        Action::RoutingStepLane(fi, -1),
                                        Action::RoutingStepLane(fi, 1),
                                        act,
                                    );
                                }
                                ui.add_space(5.0);
                                draw_automation_graph_egui(ui, lane, point_opt.map(|_| sel_pt), 130.0 * sc, pal, mono_fs);
                                ui.add_space(5.0);
                                ui.horizontal(|ui| {
                                    if bevel_button(ui, &format!("+ POINT @ {edit_row:04X} [Ins]"), pal, false, Some(pal.white), None, Vec2::new(164.0 * sc, bh), fs - 0.9).clicked() {
                                        *act = Some(Action::RoutingAddPoint);
                                    }
                                    if bevel_button(ui, "DEL POINT [Del]", pal, false, Some(pal.lgray), None, Vec2::new(112.0 * sc, bh), fs - 0.9).clicked() {
                                        *act = Some(Action::RoutingDeletePoint);
                                    }
                                    ui.label(egui::RichText::new("Points hold first/last; linear between").font(font_ui(fs - 1.3)).color(mix(pal.lblue, pal.dgray, 0.4)));
                                });
                                });
                            });
                    });
                }
                _ => {
                    let sel = state.macro_idx.min(MAX_MACROS - 1);
                    egui::Frame::none()
                        .fill(pal.scope_bg)
                        .stroke(Stroke::new(1.0_f32, pal.panel_line))
                        .inner_margin(egui::Margin::same(6.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("MACRO       VALUE          TARGET KIND          TARGET                       MIDI LEARN")
                                    .font(font_mono((mono_fs - 0.6).max(8.0)))
                                    .color(pal.lblue),
                            );
                            ui.add_space(3.0);
                            ui.spacing_mut().item_spacing.y = 4.0;
                            for i in 0..MAX_MACROS {
                                let mac = eng.module.macros[i];
                                let active = i == sel;
                                let frame = egui::Frame::none()
                                    .fill(if active { pal.select_bg } else if i % 2 == 0 { mix(pal.scope_bg, pal.panel_bg, 0.35) } else { pal.scope_bg })
                                    .stroke(Stroke::new(1.0_f32, if active { pal.yellow } else { pal.panel_line_dim }))
                                    .inner_margin(egui::Margin::symmetric(5.0, 4.0));
                                frame.show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        if bevel_button(ui, &format!("MACRO {}", i + 1), pal, active, Some(if active { pal.yellow } else { pal.lgray }), None, Vec2::new(72.0 * sc, bh), fs - 0.9).clicked() {
                                            *act = Some(Action::RoutingSelectMacro(i));
                                        }
                                        // Value bar stepper.
                                        if bevel_button(ui, "-", pal, false, Some(pal.white), None, Vec2::new(20.0 * sc, bh), fs - 0.5).clicked() {
                                            *act = Some(Action::RoutingStepMacro(i, 0, -1));
                                        }
                                        let (vr, _) = ui.allocate_exact_size(Vec2::new(50.0 * sc, bh), Sense::hover());
                                        let vp = ui.painter();
                                        vp.rect_filled(vr, 0.0, pal.black);
                                        let fw = ((vr.width() - 2.0) * (mac.value.min(100) as f32 / 100.0)).round();
                                        if fw > 0.0 {
                                            vp.rect_filled(Rect::from_min_size(Pos2::new(vr.min.x + 1.0, vr.min.y + 1.0), Vec2::new(fw, vr.height() - 2.0)), 0.0, mix(pal.scope_bg, pal.lcyan, 0.45));
                                        }
                                        vp.rect_stroke(vr, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
                                        vp.text(vr.center(), Align2::CENTER_CENTER, format!("{:3}%", mac.value), font_mono(mono_fs - 0.4), pal.white);
                                        if bevel_button(ui, "+", pal, false, Some(pal.white), None, Vec2::new(20.0 * sc, bh), fs - 0.5).clicked() {
                                            *act = Some(Action::RoutingStepMacro(i, 0, 1));
                                        }
                                        // Target kind selector.
                                        let (kr, _) = ui.allocate_exact_size(Vec2::new(112.0 * sc, bh), Sense::hover());
                                        let kp = ui.painter();
                                        kp.rect_filled(kr, 0.0, pal.black);
                                        kp.rect_stroke(kr, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
                                        kp.with_clip_rect(kr.shrink(2.0)).text(Pos2::new(kr.min.x + 5.0, kr.center().y), Align2::LEFT_CENTER, mac.target.kind.label(), font_mono(mono_fs - 0.6), pal.white);
                                        if bevel_button(ui, "<", pal, false, Some(pal.white), None, Vec2::new(20.0 * sc, bh), fs - 0.5).clicked() {
                                            *act = Some(Action::RoutingStepMacro(i, 1, -1));
                                        }
                                        if bevel_button(ui, ">", pal, false, Some(pal.white), None, Vec2::new(20.0 * sc, bh), fs - 0.5).clicked() {
                                            *act = Some(Action::RoutingStepMacro(i, 1, 1));
                                        }
                                        // Target index selector.
                                        let (tr, _) = ui.allocate_exact_size(Vec2::new(160.0 * sc, bh), Sense::hover());
                                        let tp = ui.painter();
                                        tp.rect_filled(tr, 0.0, pal.black);
                                        tp.rect_stroke(tr, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
                                        tp.with_clip_rect(tr.shrink(2.0)).text(Pos2::new(tr.min.x + 5.0, tr.center().y), Align2::LEFT_CENTER, mac.target.label(), font_mono(mono_fs - 0.6), pal.lcyan);
                                        let idx_en = mac.target.kind.target_count() > 1;
                                        if bevel_button(ui, "<", pal, false, Some(if idx_en { pal.white } else { pal.dgray }), None, Vec2::new(20.0 * sc, bh), fs - 0.5).clicked() && idx_en {
                                            *act = Some(Action::RoutingStepMacro(i, 2, -1));
                                        }
                                        if bevel_button(ui, ">", pal, false, Some(if idx_en { pal.white } else { pal.dgray }), None, Vec2::new(20.0 * sc, bh), fs - 0.5).clicked() && idx_en {
                                            *act = Some(Action::RoutingStepMacro(i, 2, 1));
                                        }
                                        // MIDI learn status.
                                        let armed = app.midi_learn == Some(MidiTarget::Macro(i as u8));
                                        let map_txt = if armed { "LEARN: move CC".to_string() } else { macro_mapping_label(&eng.module, i) };
                                        ui.label(
                                            egui::RichText::new(map_txt)
                                                .font(font_mono(mono_fs - 0.6))
                                                .color(if armed { pal.yellow } else { mix(pal.lblue, pal.lgray, 0.35) }),
                                        );
                                    });
                                });
                            }
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new("Macros write targets absolutely (0-100% mapped onto each target's range); L learns MIDI, U clears.").font(font_ui(fs - 0.9)).color(pal.lgray));
                        });
                }
            });

            // Footer with MIDI learn armed banner.
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let hint = match state.tab {
                    0 => "Up/Down knob  Left/Right adjust  Shift=bigger  PgUp/PgDn channel",
                    1 => "B switch bus  Up/Down field  Left/Right adjust  Shift=bigger",
                    2 => "N/Ins/Del/X lane/point  PgUp/PgDn lane  Up/Down field  Left/Right adjust",
                    _ => "Up/Down macro  Left/Right value  T kind  [ ] target  L learn  U clear",
                };
                ui.label(
                    egui::RichText::new(hint)
                        .font(font_ui(fs - 1.1))
                        .color(mix(pal.lblue, pal.lgray, 0.35)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CLOSE [Esc]",
                        pal,
                        true,
                        Some(pal.yellow),
                        None,
                        Vec2::new(98.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::RoutingClose);
                    }
                });
            });
            if let Some(target) = app.midi_learn {
                ui.label(
                    egui::RichText::new(format!(
                        "MIDI LEARN armed for {} - move a controller (Esc cancels)",
                        target.label()
                    ))
                    .font(font_mono(mono_fs - 0.2))
                    .color(pal.yellow),
                );
            } else {
                ui.label(
                    egui::RichText::new("Saved in .ltstudio (MIXR) - live routing updates immediately - all edits undoable")
                        .font(font_ui(fs - 1.3))
                        .color(mix(pal.lblue, pal.dgray, 0.4)),
                );
            }
        },
    );

    if let Some(field) = ch_field_select {
        app.execute_action(Action::RoutingSelectField(field));
        dirty = true;
    }
    if let Some((ch, field, val, drag_started, drag_stopped, wheel_changed)) = ch_knob_edit {
        let key = egui::Id::new(ROUTING_DRAG_BEFORE_ID);
        if drag_started {
            ctx.data_mut(|d| d.insert_temp(key, (eng.module.clone(), false)));
        }
        let chs = eng.module.channels.max(1);
        let prev = routing_knob_value(&eng.module, chs, ch, field);
        if val != prev {
            let before_for_wheel =
                (wheel_changed && !drag_started && !drag_stopped).then(|| eng.module.clone());
            let arc = Arc::clone(&app.engine);
            let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
            let chs = e.module.channels.max(1);
            let mutated = set_routing_knob_value(&mut e.module, chs, ch, field, val);
            if mutated {
                e.module.modified = true;
            }
            drop(e);
            if mutated {
                if let Some(before) = before_for_wheel {
                    app.record_module_undo_labeled(before, "routing knob");
                } else {
                    ctx.data_mut(|d| {
                        if let Some((before, _)) = d.get_temp::<(Module, bool)>(key) {
                            d.insert_temp(key, (before, true));
                        }
                    });
                }
                dirty = true;
            }
        }
        if drag_stopped {
            if let Some((before, changed)) = ctx.data_mut(|d| d.remove_temp::<(Module, bool)>(key))
            {
                if changed {
                    app.record_module_undo_labeled(before, "routing knob");
                    dirty = true;
                }
            }
        }
    }
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::RoutingClose);
    }
    dirty
}
