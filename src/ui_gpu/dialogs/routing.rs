//! Redesigned Signal Routing, Dual Send Bus Rack, Interactive Automation Canvas,
//! and 8-Knob Macro Performance Console.

use std::sync::Arc;

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::engine::{Engine, MAX_CHANNEL_VOLUME};
use crate::master_fx::{synced_delay_ms, DELAY_DIV_LABELS};
use crate::model::{
    apply_automation_curve, channel_fx_stage_label, sanitize_channel_fx_order, AutomationLane,
    AutomationParam, AutomationPoint, MidiTarget, Module, DEFAULT_CHANNEL_FX_ORDER, DUCK_OFF,
    FX_STAGE_COUNT, FX_STAGE_DRIVE, FX_STAGE_DUCK, FX_STAGE_EQ, FX_STAGE_HPF, FX_STAGE_LPF,
    MAX_AUTOMATION_LANES, MAX_AUTOMATION_POINTS, MAX_CHANNELS, MAX_MACROS,
};
use crate::ui::app::{Action, App, RoutingState, ROUTING_TABS};
use crate::ui::shared::{routing_knob_range, routing_knob_value, set_routing_knob_value};
use crate::ui_gpu::theme::{font_mono, font_ui, font_ui_bold, mapped, mix, Palette};
use crate::ui_gpu::widgets::{bevel_button, rotary_knob_ex};

use super::{show_modal_frame, sibling_pair_heights, store_sibling_pair_heights};

const ROUTING_DRAG_BEFORE_ID: &str = "lt_routing_drag_before";
const ROUTING_AUTO_DRAG_ID: &str = "lt_routing_auto_drag";
const ROUTING_AUTO_ZOOM_PAT_ID: &str = "lt_rt_auto_zoom_pat";
const ROUTING_AUTO_LAST_SEG_ID: &str = "lt_rt_auto_last_seg";
const ROUTING_AUTO_TARGET_ID: &str = "lt_rt_auto_target";

#[derive(Clone, Copy)]
enum AutoDragMode {
    Point(u32),
    Curve {
        seg_row: u32,
        start_y: f32,
        start_curve: i8,
        rising: bool,
    },
    Freehand,
}

#[derive(Clone)]
struct AutoDragState {
    lane_idx: Option<usize>,
    mode: AutoDragMode,
    samples: Vec<(u32, u8)>,
    before: Module,
    changed: bool,
}

impl Default for AutoDragState {
    fn default() -> Self {
        Self {
            lane_idx: None,
            mode: AutoDragMode::Freehand,
            samples: Vec::new(),
            before: Module::new(1),
            changed: false,
        }
    }
}

fn ensure_auto_lane(
    module: &mut Module,
    lane_idx: Option<usize>,
    target: (usize, AutomationParam),
) -> Option<usize> {
    if let Some(i) = lane_idx {
        if i < module.automation.len() {
            return Some(i);
        }
    }
    if let Some(i) = module
        .automation
        .iter()
        .position(|l| l.channel as usize == target.0 && l.param == target.1)
    {
        return Some(i);
    }
    if module.automation.len() >= MAX_AUTOMATION_LANES {
        return None;
    }
    module.automation.push(AutomationLane {
        channel: target.0 as u8,
        param: target.1,
        points: Vec::new(),
    });
    module.modified = true;
    Some(module.automation.len() - 1)
}

/// Find the best segment curve tension (`-100..=100`) fitting `samples` between
/// `a` and `b`, returning `(best_curve, max_abs_error)`.
fn best_fit_curve(samples: &[(u32, u8)], a: (u32, u8), b: (u32, u8)) -> (i8, f32) {
    if b.0 <= a.0 || a.1 == b.1 || samples.len() <= 2 {
        return (0, 0.0);
    }
    let span = (b.0 - a.0) as f32;
    let dy = b.1 as f32 - a.1 as f32;
    let mut best_c = 0i8;
    let mut best_err = f32::MAX;
    let mut c = -100i32;
    while c <= 100 {
        let mut max_err = 0.0_f32;
        for &(r, v) in samples {
            let t = ((r.saturating_sub(a.0)) as f32 / span).clamp(0.0, 1.0);
            let pred = a.1 as f32 + dy * apply_automation_curve(t, c as i8);
            let err = (pred - v as f32).abs();
            if err > max_err {
                max_err = err;
            }
        }
        if max_err < best_err {
            best_err = max_err;
            best_c = c as i8;
        }
        c += 5;
    }
    (best_c, best_err)
}

fn fit_curve_recursive(samples: &[(u32, u8)], depth: usize, out: &mut Vec<AutomationPoint>) {
    if samples.len() <= 1 {
        return;
    }
    let a = samples[0];
    let b = *samples.last().unwrap();
    let (best_c, best_err) = best_fit_curve(samples, a, b);
    if best_err <= 8.0 || depth >= 3 || samples.len() <= 2 {
        out.push(AutomationPoint {
            row: a.0,
            value: a.1,
            curve: best_c,
        });
        return;
    }
    // Split at the sample that deviates most from the best single curve.
    let span = (b.0.saturating_sub(a.0)).max(1) as f32;
    let dy = b.1 as f32 - a.1 as f32;
    let mut split_idx = samples.len() / 2;
    let mut worst = -1.0_f32;
    for (i, &(r, v)) in samples.iter().enumerate().skip(1).take(samples.len() - 2) {
        let t = ((r.saturating_sub(a.0)) as f32 / span).clamp(0.0, 1.0);
        let pred = a.1 as f32 + dy * apply_automation_curve(t, best_c);
        let err = (pred - v as f32).abs();
        if err > worst {
            worst = err;
            split_idx = i;
        }
    }
    fit_curve_recursive(&samples[..=split_idx], depth + 1, out);
    fit_curve_recursive(&samples[split_idx..], depth + 1, out);
}

/// Convert a raw freehand drag gesture into a minimal set of clean curved
/// `AutomationPoint`s (typically 2 points for a sweep/bow, 3 for an arch/S-curve).
pub(crate) fn simplify_gesture_to_curve_points(raw: &[(u32, u8)]) -> Vec<AutomationPoint> {
    if raw.is_empty() {
        return Vec::new();
    }
    let mut pts = raw.to_vec();
    pts.sort_by_key(|p| p.0);
    let mut dedup: Vec<(u32, u8)> = Vec::with_capacity(pts.len());
    for (r, v) in pts {
        if let Some(last) = dedup.last_mut() {
            if last.0 == r {
                last.1 = v;
                continue;
            }
        }
        dedup.push((r, v));
    }
    if dedup.len() == 1 {
        return vec![AutomationPoint {
            row: dedup[0].0,
            value: dedup[0].1,
            curve: 0,
        }];
    }
    let mut out = Vec::with_capacity(6);
    fit_curve_recursive(&dedup, 0, &mut out);
    let last = *dedup.last().unwrap();
    out.push(AutomationPoint {
        row: last.0,
        value: last.1,
        curve: 0,
    });
    out
}

#[derive(Clone)]
struct ModuleDragState {
    label: &'static str,
    before: Module,
    changed: bool,
}

impl Default for ModuleDragState {
    fn default() -> Self {
        Self {
            label: "",
            before: Module::new(1),
            changed: false,
        }
    }
}

fn drag_begin(ctx: &egui::Context, id: egui::Id, label: &'static str, before: &Module) {
    ctx.data_mut(|d| {
        d.insert_temp(
            id,
            ModuleDragState {
                label,
                before: before.clone(),
                changed: false,
            },
        );
    });
}

fn drag_mark_changed(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|d| {
        if let Some(mut st) = d.get_temp::<ModuleDragState>(id) {
            st.changed = true;
            d.insert_temp(id, st);
        }
    });
}

fn drag_end(ctx: &egui::Context, id: egui::Id, app: &mut App) -> bool {
    if let Some(st) = ctx.data_mut(|d| d.remove_temp::<ModuleDragState>(id)) {
        if st.changed {
            app.record_module_undo_labeled(st.before, st.label);
            return true;
        }
    }
    false
}

fn pan_label(pan: u8) -> String {
    if pan == 128 {
        "C".to_string()
    } else if pan < 128 {
        format!("L{}", 128 - pan)
    } else {
        format!("R{}", pan - 128)
    }
}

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

pub(crate) fn param_color(param: AutomationParam, pal: &Palette) -> Color32 {
    match param {
        AutomationParam::Volume => pal.lgreen,
        AutomationParam::Pan => pal.lcyan,
        AutomationParam::Filter => pal.yellow,
        AutomationParam::Pwm => pal.lmagenta,
        AutomationParam::Hpf => pal.lblue,
    }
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
        maps.join(", ")
    }
}

fn section_card(
    ui: &mut Ui,
    pal: &Palette,
    title: &str,
    accent: Color32,
    fs: f32,
    add_contents: impl FnOnce(&mut Ui),
) {
    egui::Frame::none()
        .fill(mix(pal.scope_bg, pal.panel_bg, 0.28))
        .stroke(Stroke::new(1.0_f32, mix(pal.panel_line, accent, 0.35)))
        .inner_margin(egui::Margin::symmetric(8.0, 6.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (dot_r, _) = ui.allocate_exact_size(Vec2::new(6.0, 9.0), Sense::hover());
                ui.painter().rect_filled(dot_r, 0.0, accent);
                ui.label(
                    egui::RichText::new(title)
                        .font(font_ui_bold(fs - 0.8))
                        .color(accent),
                );
            });
            ui.add_space(4.0);
            add_contents(ui);
        });
}

#[derive(Clone, Copy)]
enum FlowJump {
    Bus(usize),
    Channel(usize),
}

fn count_duck_targets(module: &Module, src_ch: usize) -> usize {
    let channels = module.channels.clamp(1, MAX_CHANNELS);
    (0..channels)
        .filter(|&c| {
            c != src_ch
                && module
                    .channel_duck
                    .get(c)
                    .is_some_and(|d| d.source == src_ch as u8 && d.depth > 0)
        })
        .count()
}

fn duck_targets_for(module: &Module, src_ch: usize) -> Vec<usize> {
    let channels = module.channels.clamp(1, MAX_CHANNELS);
    (0..channels)
        .filter(|&c| {
            c != src_ch
                && module
                    .channel_duck
                    .get(c)
                    .is_some_and(|d| d.source == src_ch as u8 && d.depth > 0)
        })
        .collect()
}

fn draw_signal_flow_strip(
    ui: &mut Ui,
    eng: &Engine,
    ch: usize,
    pal: &Palette,
    theme: crate::ui::theme::Theme,
    sc: f32,
    fs: f32,
) -> (Option<FlowJump>, Option<[u8; FX_STAGE_COUNT]>) {
    let mut jump: Option<FlowJump> = None;
    let mut new_order: Option<[u8; FX_STAGE_COUNT]> = None;
    let m = &eng.module;
    let channels = m.channels.clamp(1, MAX_CHANNELS);
    let order = sanitize_channel_fx_order(m.channel_fx_order[ch]);
    let drv_on = m.channel_drive[ch] > 0;
    let hpf_on = m.channel_hpf[ch] > 0;
    let lpf_on = m.channel_filter[ch] < 100;
    let eq_on =
        m.channel_eq_low[ch] != 0 || m.channel_eq_mid[ch] != 0 || m.channel_eq_high[ch] != 0;
    let duck_src = m.channel_duck.get(ch).map(|d| d.source).unwrap_or(DUCK_OFF);
    let duck_on =
        duck_src != DUCK_OFF && (duck_src as usize) < channels && m.channel_duck[ch].depth > 0;
    let duck_lbl = if duck_on {
        format!("<-{:02}", duck_src + 1)
    } else {
        "DUCK".to_string()
    };
    let ch_lbl = format!("CH{:02}", ch + 1);
    let sa_on = m.channel_send_a[ch] > 0 && m.send_buses.delay.enabled;
    let sb_on = m.channel_send_b[ch] > 0 && m.send_buses.reverb.enabled;

    let h = (32.0 * sc).round();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, pal.scope_bg);
    p.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));

    let orange = mapped(theme, 0xFF8833);
    // 8 total nodes: fixed CHxx source, 5 draggable FX stages in `order`, fixed DLY A / REV B sends.
    let mut nodes: Vec<(String, bool, Color32, Option<FlowJump>, Option<usize>)> =
        Vec::with_capacity(FX_STAGE_COUNT + 3);
    nodes.push((ch_lbl, true, pal.white, None, None));
    for (slot, &stage) in order.iter().enumerate() {
        let (lbl, on, col, target) = match stage {
            FX_STAGE_DRIVE => ("DRV".to_string(), drv_on, orange, None),
            FX_STAGE_HPF => ("HPF".to_string(), hpf_on, pal.lgreen, None),
            FX_STAGE_LPF => ("LPF".to_string(), lpf_on, pal.lcyan, None),
            FX_STAGE_EQ => ("EQ".to_string(), eq_on, pal.yellow, None),
            FX_STAGE_DUCK => (
                duck_lbl.clone(),
                duck_on,
                pal.lmagenta,
                duck_on.then_some(FlowJump::Channel(duck_src as usize)),
            ),
            _ => ("?".to_string(), false, pal.dgray, None),
        };
        nodes.push((lbl, on, col, target, Some(slot)));
    }
    nodes.push((
        "DLY A".to_string(),
        sa_on,
        pal.lcyan,
        Some(FlowJump::Bus(0)),
        None,
    ));
    nodes.push((
        "REV B".to_string(),
        sb_on,
        pal.lblue,
        Some(FlowJump::Bus(1)),
        None,
    ));

    let pad_x = 8.0 * sc;
    let arrow_w = 13.0 * sc;
    let count = nodes.len() as f32;
    let avail = (rect.width() - pad_x * 2.0 - arrow_w * (count - 1.0)).max(120.0);
    let bw = (avail / count).floor();
    let bh = (20.0 * sc).round();
    let by = rect.center().y - bh * 0.5;
    let mut x = rect.min.x + pad_x;
    let dim_line = mix(pal.scope_bg, pal.panel_line, 0.55);

    let drag_id = egui::Id::new(("rt_flow_drag_stage", ch));
    let mut dragging_slot: Option<usize> = ui.ctx().data(|d| d.get_temp::<usize>(drag_id));
    let mut stage_rects: [Rect; FX_STAGE_COUNT] = [Rect::NOTHING; FX_STAGE_COUNT];
    let mut drag_stopped = false;
    let mut drop_pos: Option<Pos2> = None;

    for (idx, (lbl, on, col, target, stage_slot)) in nodes.into_iter().enumerate() {
        let br = Rect::from_min_size(Pos2::new(x, by), Vec2::new(bw, bh));
        if let Some(slot) = stage_slot {
            stage_rects[slot] = br;
        }
        let draggable = stage_slot.is_some();
        let clickable = target.is_some();
        let sense = if draggable {
            Sense::click_and_drag()
        } else if clickable {
            Sense::click()
        } else {
            Sense::hover()
        };
        let resp = ui.interact(br, ui.id().with(("rt_flow_node", ch, idx)), sense);
        if draggable && resp.drag_started() {
            dragging_slot = stage_slot;
            ui.ctx().data_mut(|d| {
                if let Some(s) = stage_slot {
                    d.insert_temp(drag_id, s);
                }
            });
        }
        if draggable && dragging_slot == stage_slot {
            if resp.dragged() {
                drop_pos = ui.input(|i| i.pointer.interact_pos());
            }
            if resp.drag_stopped() {
                drag_stopped = true;
                drop_pos = ui.input(|i| i.pointer.interact_pos());
            }
        }
        let is_dragged = draggable && dragging_slot == stage_slot && dragging_slot.is_some();
        let hovered = (clickable || draggable) && resp.hovered();
        if draggable {
            if is_dragged {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
        }
        let fill = if is_dragged {
            mix(pal.scope_bg, pal.yellow, 0.25)
        } else if on {
            mix(pal.scope_bg, col, 0.24)
        } else {
            mix(pal.scope_bg, pal.panel_bg, 0.35)
        };
        let border = if is_dragged || hovered {
            pal.yellow
        } else if on {
            col
        } else {
            pal.panel_line_dim
        };
        p.rect_filled(br, 0.0, fill);
        p.rect_stroke(
            br,
            0.0,
            Stroke::new(if on || is_dragged { 1.2_f32 } else { 1.0_f32 }, border),
        );
        p.text(
            br.center(),
            Align2::CENTER_CENTER,
            &lbl,
            font_mono((fs - 2.0).max(7.5)),
            if is_dragged {
                pal.yellow
            } else if on || hovered {
                col
            } else {
                pal.dgray
            },
        );
        if clickable && resp.clicked() && dragging_slot.is_none() {
            jump = target;
        }
        if draggable && resp.hovered() && !is_dragged {
            resp.on_hover_text(if clickable {
                "Drag to reorder · Click to jump to trigger channel"
            } else {
                "Drag to reorder processing chain"
            });
        }
        if idx + 1 < FX_STAGE_COUNT + 3 {
            let ax0 = br.max.x + 1.0;
            let ax1 = br.max.x + arrow_w - 1.0;
            let ay = br.center().y;
            let c_col = if on { col } else { dim_line };
            p.line_segment(
                [Pos2::new(ax0, ay), Pos2::new(ax1, ay)],
                Stroke::new(1.2_f32, c_col),
            );
            p.line_segment(
                [Pos2::new(ax1 - 3.0, ay - 2.5), Pos2::new(ax1, ay)],
                Stroke::new(1.2_f32, c_col),
            );
            p.line_segment(
                [Pos2::new(ax1 - 3.0, ay + 2.5), Pos2::new(ax1, ay)],
                Stroke::new(1.2_f32, c_col),
            );
        }
        x += bw + arrow_w;
    }

    // Visual insertion bar & floating preview chip while dragging a stage.
    if let Some(src_slot) = dragging_slot {
        let ptr_x = drop_pos
            .or_else(|| ui.input(|i| i.pointer.hover_pos()))
            .map(|pt| pt.x);
        if let Some(px) = ptr_x {
            let mut insert_idx = FX_STAGE_COUNT;
            for (slot, sr) in stage_rects.iter().enumerate() {
                if px < sr.center().x {
                    insert_idx = slot;
                    break;
                }
            }
            let bar_x = if insert_idx == 0 {
                stage_rects[0].min.x - arrow_w * 0.5
            } else if insert_idx >= FX_STAGE_COUNT {
                stage_rects[FX_STAGE_COUNT - 1].max.x + arrow_w * 0.5
            } else {
                (stage_rects[insert_idx - 1].max.x + stage_rects[insert_idx].min.x) * 0.5
            };
            if !drag_stopped {
                p.line_segment(
                    [Pos2::new(bar_x, by - 3.0), Pos2::new(bar_x, by + bh + 3.0)],
                    Stroke::new(2.5_f32, pal.yellow),
                );
                let ghost_lbl = channel_fx_stage_label(order[src_slot]);
                let ghost_r = Rect::from_center_size(
                    Pos2::new(
                        px.clamp(rect.min.x + 20.0, rect.max.x - 20.0),
                        by - 8.0 * sc,
                    ),
                    Vec2::new(bw.max(38.0 * sc), (16.0 * sc).round()),
                );
                p.rect_filled(ghost_r, 0.0, mix(pal.scope_bg, pal.yellow, 0.35));
                p.rect_stroke(ghost_r, 0.0, Stroke::new(1.0_f32, pal.yellow));
                p.text(
                    ghost_r.center(),
                    Align2::CENTER_CENTER,
                    ghost_lbl,
                    font_mono((fs - 2.0).max(7.5)),
                    pal.yellow,
                );
            } else {
                let target_slot = if insert_idx > src_slot {
                    insert_idx.saturating_sub(1)
                } else {
                    insert_idx
                }
                .min(FX_STAGE_COUNT - 1);
                if target_slot != src_slot {
                    let mut next = order;
                    let moved = next[src_slot];
                    if target_slot > src_slot {
                        for k in src_slot..target_slot {
                            next[k] = next[k + 1];
                        }
                    } else {
                        for k in (target_slot..src_slot).rev() {
                            next[k + 1] = next[k];
                        }
                    }
                    next[target_slot] = moved;
                    new_order = Some(sanitize_channel_fx_order(next));
                }
            }
        }
        if drag_stopped || !ui.input(|i| i.pointer.primary_down()) {
            ui.ctx().data_mut(|d| d.remove::<usize>(drag_id));
        }
    }

    (jump, new_order)
}

/// Live stylized frequency response curve for HPF + LPF + 3-band EQ.
fn draw_tone_response_curve(
    ui: &mut Ui,
    low: i8,
    mid: i8,
    high: i8,
    hpf: u8,
    lpf: u8,
    pal: &Palette,
    h: f32,
) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 0.0, pal.black);
    p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
    let mid_y = r.center().y;
    p.line_segment(
        [
            Pos2::new(r.min.x + 2.0, mid_y),
            Pos2::new(r.max.x - 2.0, mid_y),
        ],
        Stroke::new(1.0_f32, mix(pal.black, pal.panel_line, 0.45)),
    );
    let steps = 48;
    let mut pts = Vec::with_capacity(steps + 1);
    let hpf_cut = (hpf as f32 / 100.0) * 0.42;
    let lpf_cut = 0.25 + (lpf as f32 / 100.0) * 0.85;
    for i in 0..=steps {
        let fx = i as f32 / steps as f32;
        let low_g = (low as f32 / 12.0) * (1.0 / (1.0 + ((fx - 0.12).max(0.0) * 6.0).powi(2)));
        let mid_g = (mid as f32 / 12.0) * (-((fx - 0.50) / 0.18).powi(2)).exp();
        let hi_g = (high as f32 / 12.0) * (1.0 / (1.0 + ((0.88 - fx).max(0.0) * 6.0).powi(2)));
        let mut db = low_g + mid_g + hi_g;
        if hpf > 0 && fx < hpf_cut {
            let d = (hpf_cut - fx) / hpf_cut.max(0.02);
            db -= d * d * 2.2;
        }
        if lpf < 100 && fx > lpf_cut {
            let d = (fx - lpf_cut) / (1.0 - lpf_cut).max(0.02);
            db -= d * d * 2.2;
        }
        let py = (mid_y - db * (r.height() * 0.34)).clamp(r.min.y + 3.0, r.max.y - 3.0);
        let px = r.min.x + 3.0 + fx * (r.width() - 6.0);
        pts.push(Pos2::new(px, py));
    }
    let eq_on = low != 0 || mid != 0 || high != 0 || hpf > 0 || lpf < 100;
    let col = if eq_on { pal.lgreen } else { pal.dgray };
    p.add(egui::Shape::line(pts, Stroke::new(1.6_f32, col)));
}

/// Live exponential sidechain ducking gain envelope preview with live GR bar.
fn draw_duck_envelope(
    ui: &mut Ui,
    active: bool,
    depth: u8,
    release_ms: u16,
    live_gain: f32,
    pal: &Palette,
    h: f32,
) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 0.0, pal.black);
    p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
    let top_y = r.min.y + 4.0;
    let bot_y = r.max.y - 4.0;
    let span_y = (bot_y - top_y).max(4.0);
    let gr = (1.0 - live_gain.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    if active && gr > 0.01 {
        let gr_h = gr * (r.height() - 2.0);
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(r.max.x - 5.0, r.min.y + 1.0),
                Vec2::new(4.0, gr_h),
            ),
            0.0,
            pal.lmagenta,
        );
    }
    let dip = if active {
        (depth.min(100) as f32 / 100.0) * span_y
    } else {
        0.0
    };
    let trig_x = r.min.x + r.width() * 0.14;
    let tau = (release_ms.clamp(10, 2000) as f32 / 2000.0).clamp(0.06, 0.95);
    let mut pts = Vec::with_capacity(34);
    pts.push(Pos2::new(r.min.x + 3.0, top_y));
    pts.push(Pos2::new(trig_x, top_y));
    pts.push(Pos2::new(trig_x + 3.0, top_y + dip));
    let rec_w = (r.max.x - 3.0 - (trig_x + 3.0)).max(10.0);
    for i in 1..=28 {
        let t = i as f32 / 28.0;
        let remain = (-t * (1.2 + (1.0 - tau) * 5.0)).exp();
        pts.push(Pos2::new(trig_x + 3.0 + t * rec_w, top_y + dip * remain));
    }
    let col = if active && depth > 0 {
        pal.lmagenta
    } else {
        pal.dgray
    };
    p.add(egui::Shape::line(pts, Stroke::new(1.6_f32, col)));
}

/// Visual ping-pong echo tap decay visualizer for Bus A Delay.
fn draw_delay_tap_viz(
    ui: &mut Ui,
    enabled: bool,
    feedback: u8,
    tone: u8,
    return_lvl: u8,
    pal: &Palette,
    h: f32,
) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 0.0, pal.black);
    p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
    let mid_y = r.center().y;
    p.line_segment(
        [
            Pos2::new(r.min.x + 4.0, mid_y),
            Pos2::new(r.max.x - 4.0, mid_y),
        ],
        Stroke::new(1.0_f32, mix(pal.black, pal.panel_line, 0.4)),
    );
    let taps = 8usize;
    let fb = (feedback.min(92) as f32 / 100.0).max(0.05);
    let ret = (return_lvl.min(100) as f32 / 100.0).clamp(0.0, 1.0);
    let bright = 0.4 + 0.6 * (tone.min(100) as f32 / 100.0);
    let step_x = (r.width() - 16.0) / taps as f32;
    let mut amp = 1.0_f32;
    for i in 0..taps {
        let bar_h = (amp * ret * (r.height() * 0.42)).max(2.0);
        let x = r.min.x + 8.0 + i as f32 * step_x + step_x * 0.25;
        let w = (step_x * 0.5).max(4.0);
        let left_side = i % 2 == 0;
        let br = if left_side {
            Rect::from_min_size(Pos2::new(x, mid_y - bar_h), Vec2::new(w, bar_h))
        } else {
            Rect::from_min_size(Pos2::new(x, mid_y), Vec2::new(w, bar_h))
        };
        let col = if !enabled {
            pal.dgray
        } else if left_side {
            mix(pal.scope_bg, pal.lcyan, bright)
        } else {
            mix(pal.scope_bg, pal.lblue, bright)
        };
        p.rect_filled(br, 0.0, col);
        amp *= fb;
    }
    p.text(
        Pos2::new(r.min.x + 5.0, r.min.y + 7.0),
        Align2::LEFT_CENTER,
        "L",
        font_mono(7.5),
        pal.lcyan,
    );
    p.text(
        Pos2::new(r.min.x + 5.0, r.max.y - 7.0),
        Align2::LEFT_CENTER,
        "R",
        font_mono(7.5),
        pal.lblue,
    );
}

/// Visual pre-delay + decay envelope curve for Bus B Reverb.
fn draw_reverb_tail_viz(
    ui: &mut Ui,
    enabled: bool,
    size: u8,
    damp: u8,
    predelay: u8,
    return_lvl: u8,
    pal: &Palette,
    h: f32,
) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 0.0, pal.black);
    p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
    let mid_y = r.center().y;
    let pre_frac = (predelay.min(80) as f32 / 80.0) * 0.25;
    let start_x = r.min.x + 6.0 + pre_frac * (r.width() - 12.0);
    let tail_w = (r.max.x - 6.0 - start_x).max(16.0);
    let ret = (return_lvl.min(100) as f32 / 100.0).clamp(0.0, 1.0);
    let decay = 1.2 + (1.0 - size.min(100) as f32 / 100.0) * 4.5;
    let damp_f = 0.35 + 0.65 * (1.0 - damp.min(100) as f32 / 100.0);
    let col = if enabled {
        mix(pal.scope_bg, pal.lmagenta, damp_f)
    } else {
        pal.dgray
    };
    let bars = 24usize;
    for i in 0..bars {
        let t = i as f32 / bars as f32;
        let amp = (-t * decay).exp() * ret;
        let bh = (amp * r.height() * 0.42).max(1.5);
        let x = start_x + t * tail_w;
        let bw = (tail_w / bars as f32 - 1.0).max(2.0);
        p.rect_filled(
            Rect::from_center_size(Pos2::new(x, mid_y), Vec2::new(bw, bh * 2.0)),
            0.0,
            col,
        );
    }
    if predelay > 0 {
        p.line_segment(
            [Pos2::new(r.min.x + 6.0, mid_y), Pos2::new(start_x, mid_y)],
            Stroke::new(1.5_f32, pal.yellow),
        );
    }
}

/// Tiny curve sparkline rendered inside each Automation lane card.
fn draw_lane_sparkline(p: &egui::Painter, r: Rect, lane: &AutomationLane, col: Color32) {
    p.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 90));
    if lane.points.is_empty() {
        return;
    }
    let min_r = lane.points.first().unwrap().row;
    let max_r = lane.points.last().unwrap().row;
    let span = (max_r.saturating_sub(min_r)).max(16) as f32;
    let mut pts = Vec::with_capacity(lane.points.len() * 8 + 2);
    for (i, pt) in lane.points.iter().enumerate() {
        let tx = (pt.row.saturating_sub(min_r) as f32 / span).clamp(0.0, 1.0);
        let ty = (100.0 - pt.value.min(100) as f32) / 100.0;
        pts.push(Pos2::new(
            r.min.x + 2.0 + tx * (r.width() - 4.0),
            r.min.y + 2.0 + ty * (r.height() - 4.0),
        ));
        if let Some(next) = lane.points.get(i + 1) {
            if pt.curve != 0 {
                for s in 1..8 {
                    let t = s as f32 / 8.0;
                    let shaped = apply_automation_curve(t, pt.curve);
                    let row = pt.row as f32 + (next.row as f32 - pt.row as f32) * t;
                    let val = pt.value as f32 + (next.value as f32 - pt.value as f32) * shaped;
                    let stx = ((row - min_r as f32) / span).clamp(0.0, 1.0);
                    let sty = (100.0 - val.clamp(0.0, 100.0)) / 100.0;
                    pts.push(Pos2::new(
                        r.min.x + 2.0 + stx * (r.width() - 4.0),
                        r.min.y + 2.0 + sty * (r.height() - 4.0),
                    ));
                }
            }
        }
    }
    if pts.len() == 1 {
        let y = pts[0].y;
        p.line_segment(
            [Pos2::new(r.min.x + 2.0, y), Pos2::new(r.max.x - 2.0, y)],
            Stroke::new(1.2_f32, col),
        );
    } else {
        p.add(egui::Shape::line(pts, Stroke::new(1.2_f32, col)));
    }
}

fn current_pattern_row_range(app: &App, eng: &Engine) -> (u32, u32) {
    let order = if eng.playing && !eng.paused {
        eng.song_pos
    } else {
        app.selected_order
    }
    .min(eng.module.orders.len().saturating_sub(1));
    let start = eng.module.rows_before_order(order).min(u32::MAX as u64) as u32;
    let pat_rows = eng
        .module
        .orders
        .get(order)
        .and_then(|&pi| eng.module.pattern_at(pi as usize))
        .map(|p| p.rows.max(1))
        .unwrap_or(64) as u32;
    let end = start
        .saturating_add(pat_rows.saturating_sub(1))
        .max(start + 1);
    (start, end)
}

/// Full mouse-interactive automation envelope canvas:
/// - Click empty space: add a new point at `(row, value)`
/// - Drag any point handle: move it in X (row) and Y (value)
/// - Double-click or right-click a point: delete it
/// - Hold Shift while adding/dragging: snap to 4-row beats & 5% steps
#[allow(clippy::too_many_arguments)]
fn draw_interactive_automation_canvas(
    ctx: &egui::Context,
    ui: &mut Ui,
    app: &mut App,
    eng: &Engine,
    lane_idx: Option<usize>,
    target: (usize, AutomationParam),
    selected_pt: Option<usize>,
    zoom_pat: bool,
    height: f32,
    pal: &Palette,
    mono_fs: f32,
) -> bool {
    let mut dirty = false;
    let empty_lane = AutomationLane {
        channel: target.0 as u8,
        param: target.1,
        points: Vec::new(),
    };
    let lane = lane_idx
        .and_then(|i| eng.module.automation.get(i))
        .unwrap_or(&empty_lane);
    let col = param_color(lane.param, pal);
    let song_rows = eng
        .module
        .rows_before_order(eng.module.orders.len())
        .max(64) as u32;
    let max_pt_row = lane.points.last().map(|p| p.row).unwrap_or(0);
    let max_row = max_pt_row.max(song_rows).max(64);
    let (view_min, view_max) = if zoom_pat {
        current_pattern_row_range(app, eng)
    } else {
        (0, max_row)
    };
    let span_rows = view_max.saturating_sub(view_min).max(16) as f32;

    let (gr, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        Sense::click_and_drag(),
    );
    let pad_l = 32.0;
    let pad_r = 10.0;
    let pad_t = 12.0;
    let pad_b = 18.0;
    let plot = Rect::from_min_max(
        Pos2::new(gr.min.x + pad_l, gr.min.y + pad_t),
        Pos2::new(gr.max.x - pad_r, gr.max.y - pad_b),
    );
    let map = |row: u32, val: u8| -> Pos2 {
        let tx = ((row as f32 - view_min as f32) / span_rows).clamp(0.0, 1.0);
        let ty = (100.0 - val.min(100) as f32) / 100.0;
        Pos2::new(
            plot.min.x + tx * plot.width(),
            plot.min.y + ty * plot.height(),
        )
    };
    let map_f = |row: f32, val: f32| -> Pos2 {
        let tx = ((row - view_min as f32) / span_rows).clamp(0.0, 1.0);
        let ty = (100.0 - val.clamp(0.0, 100.0)) / 100.0;
        Pos2::new(
            plot.min.x + tx * plot.width(),
            plot.min.y + ty * plot.height(),
        )
    };
    let shift = ui.input(|i| i.modifiers.shift);
    let ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
    let unmap = |pos: Pos2| -> (u32, u8) {
        let tx = ((pos.x - plot.min.x) / plot.width().max(1.0)).clamp(0.0, 1.0);
        let ty = ((pos.y - plot.min.y) / plot.height().max(1.0)).clamp(0.0, 1.0);
        let mut row = (view_min as f32 + tx * span_rows).round() as u32;
        let mut val = ((1.0 - ty) * 100.0).round().clamp(0.0, 100.0) as u8;
        if shift {
            row = ((row + 2) / 4) * 4;
            val = (((val as i32 + 2) / 5) * 5).clamp(0, 100) as u8;
        }
        (row.clamp(view_min, view_max), val)
    };

    let p = ui.painter();
    p.rect_filled(gr, 0.0, pal.black);
    p.rect_stroke(gr, 0.0, Stroke::new(1.0_f32, pal.panel_line));

    // Horizontal grid lines & labels (0/25/50/75/100%).
    for v in [0u8, 25, 50, 75, 100] {
        let gy = map(view_min, v).y;
        let strong = v == 50 || v == 0 || v == 100;
        let grid_col = if lane.param == AutomationParam::Pan && v == 50 {
            mix(pal.black, pal.lcyan, 0.45)
        } else {
            mix(pal.black, pal.panel_line, if strong { 0.45 } else { 0.22 })
        };
        p.line_segment(
            [Pos2::new(plot.min.x, gy), Pos2::new(plot.max.x, gy)],
            Stroke::new(1.0_f32, grid_col),
        );
        let lbl = if lane.param == AutomationParam::Pan && v == 50 {
            "C".to_string()
        } else {
            format!("{v}")
        };
        p.text(
            Pos2::new(plot.min.x - 4.0, gy),
            Align2::RIGHT_CENTER,
            lbl,
            font_mono((mono_fs - 1.5).max(7.0)),
            pal.dgray,
        );
    }

    // Vertical bar/beat grid lines.
    let vis_span = view_max.saturating_sub(view_min);
    let step_rows = if vis_span > 512 {
        64
    } else if vis_span > 256 {
        32
    } else if vis_span > 96 {
        16
    } else {
        8
    };
    let mut r = view_min;
    while r <= view_max {
        let gx = map(r, 0).x;
        p.line_segment(
            [Pos2::new(gx, plot.min.y), Pos2::new(gx, plot.max.y)],
            Stroke::new(1.0_f32, mix(pal.black, pal.panel_line, 0.25)),
        );
        p.text(
            Pos2::new(gx, gr.max.y - 8.0),
            Align2::CENTER_CENTER,
            if zoom_pat {
                format!("{:02X}", r.saturating_sub(view_min))
            } else {
                format!("{r:02X}")
            },
            font_mono((mono_fs - 1.6).max(7.0)),
            pal.dgray,
        );
        r = r.saturating_add(step_rows);
    }

    // Playhead indicator line when playing.
    if eng.playing {
        let ph_row = (eng.module.rows_before_order(eng.song_pos) + eng.row as u64) as u32;
        if ph_row >= view_min && ph_row <= view_max {
            let px = map(ph_row, 0).x;
            p.line_segment(
                [Pos2::new(px, plot.min.y), Pos2::new(px, plot.max.y)],
                Stroke::new(1.5_f32, pal.yellow),
            );
        }
    }

    // Draw curve + soft translucent fill (clipped cleanly to plot when zoomed to PAT).
    let plot_p = p.with_clip_rect(plot.expand2(Vec2::new(2.0, 2.0)));
    let mut seg_midpoints: Vec<(usize, Pos2)> = Vec::new();
    if lane.points.is_empty() {
        p.text(
            plot.center(),
            Align2::CENTER_CENTER,
            "Click to add · Ctrl+Drag empty area to approximate curve · Drag line to bend",
            font_mono((mono_fs - 0.5).max(7.6)),
            pal.dgray,
        );
    } else {
        let mut pts = Vec::with_capacity(lane.points.len() * 20 + 4);
        let first_val = lane
            .value_at(view_min as f32)
            .unwrap_or(lane.points[0].value as f32);
        pts.push(map_f(view_min as f32, first_val));
        for pt in &lane.points {
            if pt.row > view_min && pt.row < view_max {
                break;
            }
            if pt.row == view_min {
                pts.push(map(pt.row, pt.value));
                break;
            }
        }
        for (i, pair) in lane.points.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            if b.row < view_min || a.row > view_max {
                continue;
            }
            let px_span = ((b.row.min(view_max) as f32 - a.row.max(view_min) as f32) / span_rows
                * plot.width())
            .abs();
            let samples = if a.curve == 0 {
                1
            } else {
                ((px_span / 2.0).ceil() as usize).clamp(24, 128)
            };
            if a.row >= view_min && a.row <= view_max {
                pts.push(map(a.row, a.value));
            }
            for s in 1..=samples {
                let t = s as f32 / samples as f32;
                let shaped = apply_automation_curve(t, a.curve);
                let row = a.row as f32 + (b.row as f32 - a.row as f32) * t;
                if row < view_min as f32 - 0.5 || row > view_max as f32 + 0.5 {
                    continue;
                }
                let val = a.value as f32 + (b.value as f32 - a.value as f32) * shaped;
                pts.push(map_f(row, val));
            }
            if b.row > a.row {
                let shaped_mid = apply_automation_curve(0.5, a.curve);
                let mid_row = a.row as f32 + (b.row as f32 - a.row as f32) * 0.5;
                if mid_row >= view_min as f32 && mid_row <= view_max as f32 {
                    let mid_val = a.value as f32 + (b.value as f32 - a.value as f32) * shaped_mid;
                    seg_midpoints.push((i, map_f(mid_row, mid_val)));
                }
            }
        }
        let last_val = lane
            .value_at(view_max as f32)
            .unwrap_or(lane.points.last().unwrap().value as f32);
        pts.push(map_f(view_max as f32, last_val));

        // Subtle shaded area under segments.
        let fill_col = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 32);
        for seg in pts.windows(2) {
            let (a, b) = (seg[0], seg[1]);
            plot_p.add(egui::Shape::convex_polygon(
                vec![Pos2::new(a.x, plot.max.y), a, b, Pos2::new(b.x, plot.max.y)],
                fill_col,
                Stroke::NONE,
            ));
        }
        plot_p.add(egui::Shape::line(pts, Stroke::new(2.0_f32, col)));
    }

    // Hit-test hovered point and hovered segment (anywhere along the curve).
    let ptr_pos = resp.hover_pos().or_else(|| resp.interact_pointer_pos());
    let hovered_pt = ptr_pos.and_then(|pos| {
        lane.points
            .iter()
            .enumerate()
            .filter(|(_, pt)| pt.row >= view_min && pt.row <= view_max)
            .map(|(i, pt)| (i, map(pt.row, pt.value).distance(pos)))
            .filter(|(_, d)| *d <= 10.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    });
    let hovered_seg = if hovered_pt.is_none() {
        ptr_pos.and_then(|pos| {
            if !plot.contains(pos) {
                return None;
            }
            let (cur_row, _) = unmap(pos);
            // First check midpoint diamond hit, then anywhere vertically near the segment curve.
            let mid_hit = seg_midpoints
                .iter()
                .map(|&(si, mp)| (si, mp.distance(pos)))
                .filter(|(_, d)| *d <= 12.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(si, _)| si);
            if mid_hit.is_some() {
                return mid_hit;
            }
            for (si, pair) in lane.points.windows(2).enumerate() {
                let (a, b) = (pair[0], pair[1]);
                if b.row > a.row && cur_row >= a.row && cur_row <= b.row {
                    let t = ((cur_row - a.row) as f32 / (b.row - a.row) as f32).clamp(0.0, 1.0);
                    let shaped = apply_automation_curve(t, a.curve);
                    let val = a.value as f32 + (b.value as f32 - a.value as f32) * shaped;
                    let cy = map_f(cur_row as f32, val).y;
                    if (pos.y - cy).abs() <= 12.0 {
                        return Some(si);
                    }
                }
            }
            None
        })
    } else {
        None
    };

    // Highlight hovered segment curve & remember it for one-click curve presets.
    if let Some(si) = hovered_seg {
        if let Some(li) = lane_idx {
            ctx.data_mut(|d| d.insert_temp(egui::Id::new(ROUTING_AUTO_LAST_SEG_ID), (li, si)));
        }
        if let Some(pair) = lane.points.get(si..si + 2) {
            let (a, b) = (pair[0], pair[1]);
            let px_span = (map(b.row, b.value).x - map(a.row, a.value).x).abs();
            let samples = ((px_span / 2.0).ceil() as usize).clamp(24, 128);
            let mut seg_pts = Vec::with_capacity(samples + 1);
            for s in 0..=samples {
                let t = s as f32 / samples as f32;
                let shaped = apply_automation_curve(t, a.curve);
                let row = a.row as f32 + (b.row as f32 - a.row as f32) * t;
                let val = a.value as f32 + (b.value as f32 - a.value as f32) * shaped;
                seg_pts.push(map_f(row, val));
            }
            plot_p.add(egui::Shape::line(seg_pts, Stroke::new(2.6_f32, pal.yellow)));
        }
    }

    // Draw segment midpoint curve diamonds (subtle when curved, bright yellow when hovered).
    for &(si, mp) in &seg_midpoints {
        let curve = lane.points[si].curve;
        let is_hov = hovered_seg == Some(si);
        if is_hov || curve != 0 {
            let d = if is_hov { 5.0 } else { 3.5 };
            let diamond = vec![
                Pos2::new(mp.x, mp.y - d),
                Pos2::new(mp.x + d, mp.y),
                Pos2::new(mp.x, mp.y + d),
                Pos2::new(mp.x - d, mp.y),
            ];
            p.add(egui::Shape::convex_polygon(
                diamond,
                if is_hov {
                    pal.yellow
                } else {
                    mix(pal.black, col, 0.7)
                },
                Stroke::new(1.0_f32, pal.white),
            ));
        }
    }

    // Draw point handles (only those inside current zoom window).
    for (i, pt) in lane.points.iter().enumerate() {
        if pt.row < view_min || pt.row > view_max {
            continue;
        }
        let cp = map(pt.row, pt.value);
        let is_sel = Some(i) == selected_pt;
        let is_hov = Some(i) == hovered_pt;
        let sz = if is_hov {
            10.0
        } else if is_sel {
            8.5
        } else {
            6.5
        };
        let hr = Rect::from_center_size(cp, Vec2::splat(sz));
        p.rect_filled(hr, 0.0, if is_sel || is_hov { pal.yellow } else { col });
        p.rect_stroke(hr, 0.0, Stroke::new(1.2_f32, pal.white));
    }

    // Draw live preview stroke while Ctrl+dragging outside the automation line.
    let drag_id = egui::Id::new(ROUTING_AUTO_DRAG_ID);
    if let Some(ds) = ctx.data(|d| d.get_temp::<AutoDragState>(drag_id)) {
        if ds.lane_idx == lane_idx
            && matches!(ds.mode, AutoDragMode::Freehand)
            && ds.samples.len() >= 2
        {
            let preview: Vec<Pos2> = ds.samples.iter().map(|&(r, v)| map(r, v)).collect();
            p.add(egui::Shape::line(preview, Stroke::new(2.0_f32, pal.lcyan)));
        }
    }

    // Hover crosshair & readout tooltip.
    if let Some(pos) = ptr_pos {
        if plot.contains(pos) {
            let (hr, hv) = unmap(pos);
            let readout = if let Some(hi) = hovered_pt {
                let pt = lane.points[hi];
                format!("ROW {:03X} · {}%  (drag / R-click del)", pt.row, pt.value)
            } else if let Some(si) = hovered_seg {
                let cv = lane.points[si].curve;
                format!("CURVE {:+}  (drag bend / dbl-click linear)", cv)
            } else if ctrl {
                format!(
                    "CURVE DRAW  ROW {:03X} · {}%  (release fits smooth curve)",
                    hr, hv
                )
            } else {
                format!(
                    "ROW {:03X} · {}%  (click add · Ctrl+drag empty area)",
                    hr, hv
                )
            };
            p.line_segment(
                [Pos2::new(pos.x, plot.min.y), Pos2::new(pos.x, plot.max.y)],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
            );
            p.text(
                Pos2::new(plot.max.x - 4.0, gr.min.y + 6.0),
                Align2::RIGHT_CENTER,
                readout,
                font_mono((mono_fs - 1.3).max(7.5)),
                if ctrl { pal.lcyan } else { pal.yellow },
            );
        }
    }

    // Direct mouse interactions:
    // - right-click/double-click point: delete point
    // - double-click segment diamond: reset segment curve to 0 (linear)
    // - drag segment line/diamond: bend curve tension (-100..=100)
    // - Ctrl+drag empty space (outside line): approximate smooth curve with minimal points
    // - drag point: move in X/Y
    // - click empty space: add point
    if let Some(di) = hovered_pt.filter(|_| resp.secondary_clicked() || resp.double_clicked()) {
        if let Some(li) = lane_idx {
            let before = eng.module.clone();
            let mut removed = false;
            {
                let arc = Arc::clone(&app.engine);
                let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(l) = e.module.automation.get_mut(li) {
                    if di < l.points.len() {
                        l.points.remove(di);
                        e.module.modified = true;
                        removed = true;
                    }
                }
            }
            if removed {
                app.record_module_undo_labeled(before, "delete auto point");
                if let Some(crate::ui::app::Dialog::Routing(st)) = app.dialog.as_mut() {
                    st.point = di.saturating_sub(1);
                }
                dirty = true;
            }
        }
    } else if let Some(si) = hovered_seg.filter(|_| resp.double_clicked()) {
        if let Some(li) = lane_idx {
            if lane.points[si].curve != 0 {
                let before = eng.module.clone();
                {
                    let arc = Arc::clone(&app.engine);
                    let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
                    if let Some(l) = e.module.automation.get_mut(li) {
                        if let Some(pt) = l.points.get_mut(si) {
                            pt.curve = 0;
                            e.module.modified = true;
                        }
                    }
                }
                app.record_module_undo_labeled(before, "reset curve");
                dirty = true;
            }
        }
    } else if resp.drag_started() {
        if let Some(pos) = resp.interact_pointer_pos() {
            if let Some(hi) = hovered_pt {
                let pt = lane.points[hi];
                ctx.data_mut(|d| {
                    d.insert_temp(
                        drag_id,
                        AutoDragState {
                            lane_idx,
                            mode: AutoDragMode::Point(pt.row),
                            samples: Vec::new(),
                            before: eng.module.clone(),
                            changed: false,
                        },
                    );
                });
                if let Some(crate::ui::app::Dialog::Routing(st)) = app.dialog.as_mut() {
                    st.point = hi;
                }
            } else if let Some(si) = hovered_seg {
                let a = lane.points[si];
                let b = lane.points[si + 1];
                ctx.data_mut(|d| {
                    d.insert_temp(
                        drag_id,
                        AutoDragState {
                            lane_idx,
                            mode: AutoDragMode::Curve {
                                seg_row: a.row,
                                start_y: pos.y,
                                start_curve: a.curve,
                                rising: b.value >= a.value,
                            },
                            samples: Vec::new(),
                            before: eng.module.clone(),
                            changed: false,
                        },
                    );
                });
            } else if plot.contains(pos) && ctrl {
                let (nr, nv) = unmap(pos);
                ctx.data_mut(|d| {
                    d.insert_temp(
                        drag_id,
                        AutoDragState {
                            lane_idx,
                            mode: AutoDragMode::Freehand,
                            samples: vec![(nr, nv)],
                            before: eng.module.clone(),
                            changed: true,
                        },
                    );
                });
                dirty = true;
            } else if plot.contains(pos) {
                let (nr, nv) = unmap(pos);
                let before = eng.module.clone();
                let mut ensured_idx = None;
                let mut added_idx = None;
                {
                    let arc = Arc::clone(&app.engine);
                    let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
                    if let Some(li) = ensure_auto_lane(&mut e.module, lane_idx, target) {
                        ensured_idx = Some(li);
                        if let Some(l) = e.module.automation.get_mut(li) {
                            if let Some(ex) = l.points.iter_mut().find(|pt| pt.row == nr) {
                                ex.value = nv;
                            } else if l.points.len() < MAX_AUTOMATION_POINTS {
                                l.points.push(AutomationPoint {
                                    row: nr,
                                    value: nv,
                                    curve: 0,
                                });
                                l.points.sort_by_key(|pt| pt.row);
                            }
                            added_idx = l.points.iter().position(|pt| pt.row == nr);
                            e.module.modified = true;
                        }
                    }
                }
                if let (Some(li), Some(idx)) = (ensured_idx, added_idx) {
                    if let Some(crate::ui::app::Dialog::Routing(st)) = app.dialog.as_mut() {
                        st.lane = li;
                        st.point = idx;
                    }
                    ctx.data_mut(|d| {
                        d.remove_temp::<Option<(usize, AutomationParam)>>(egui::Id::new(
                            ROUTING_AUTO_TARGET_ID,
                        ));
                        d.insert_temp(
                            drag_id,
                            AutoDragState {
                                lane_idx: Some(li),
                                mode: AutoDragMode::Point(nr),
                                samples: Vec::new(),
                                before,
                                changed: true,
                            },
                        );
                    });
                    dirty = true;
                }
            }
        }
    } else if resp.dragged() {
        if let Some(mut ds) = ctx.data(|d| d.get_temp::<AutoDragState>(drag_id)) {
            if ds.lane_idx == lane_idx {
                if let Some(pos) = resp.interact_pointer_pos() {
                    match ds.mode {
                        AutoDragMode::Point(point_row) => {
                            let (nr, nv) = unmap(pos);
                            let mut moved_idx = None;
                            let mut changed_now = false;
                            if let Some(li) = lane_idx {
                                let arc = Arc::clone(&app.engine);
                                let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
                                if let Some(l) = e.module.automation.get_mut(li) {
                                    if let Some(idx) =
                                        l.points.iter().position(|pt| pt.row == point_row)
                                    {
                                        let old = l.points[idx];
                                        if old.row != nr || old.value != nv {
                                            let target_row = if nr != point_row
                                                && l.points.iter().any(|pt| pt.row == nr)
                                            {
                                                point_row
                                            } else {
                                                nr
                                            };
                                            l.points[idx].row = target_row;
                                            l.points[idx].value = nv;
                                            l.points.sort_by_key(|pt| pt.row);
                                            ds.mode = AutoDragMode::Point(target_row);
                                            ds.changed = true;
                                            moved_idx =
                                                l.points.iter().position(|pt| pt.row == target_row);
                                            e.module.modified = true;
                                            changed_now = true;
                                        }
                                    }
                                }
                            }
                            if changed_now {
                                if let (Some(idx), Some(crate::ui::app::Dialog::Routing(st))) =
                                    (moved_idx, app.dialog.as_mut())
                                {
                                    st.point = idx;
                                }
                                ctx.data_mut(|d| d.insert_temp(drag_id, ds));
                                dirty = true;
                            }
                        }
                        AutoDragMode::Curve {
                            seg_row,
                            start_y,
                            start_curve,
                            rising,
                        } => {
                            let dy = pos.y - start_y;
                            let sign = if rising { 1.0 } else { -1.0 };
                            let new_curve = ((start_curve as f32 - dy * 1.2 * sign).round() as i32)
                                .clamp(-100, 100) as i8;
                            let mut changed_now = false;
                            if let Some(li) = lane_idx {
                                let arc = Arc::clone(&app.engine);
                                let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
                                if let Some(l) = e.module.automation.get_mut(li) {
                                    if let Some(pt) =
                                        l.points.iter_mut().find(|pt| pt.row == seg_row)
                                    {
                                        if pt.curve != new_curve {
                                            pt.curve = new_curve;
                                            e.module.modified = true;
                                            ds.changed = true;
                                            changed_now = true;
                                        }
                                    }
                                }
                            }
                            if changed_now {
                                ctx.data_mut(|d| d.insert_temp(drag_id, ds));
                                dirty = true;
                            }
                        }
                        AutoDragMode::Freehand => {
                            if plot.contains(pos) {
                                let (nr, nv) = unmap(pos);
                                if ds.samples.last().copied() != Some((nr, nv)) {
                                    ds.samples.push((nr, nv));
                                    ctx.data_mut(|d| d.insert_temp(drag_id, ds));
                                    dirty = true;
                                }
                            }
                        }
                    }
                }
            }
        }
    } else if resp.drag_stopped() {
        if let Some(ds) = ctx.data_mut(|d| d.remove_temp::<AutoDragState>(drag_id)) {
            if matches!(ds.mode, AutoDragMode::Freehand) {
                let fitted = simplify_gesture_to_curve_points(&ds.samples);
                if !fitted.is_empty() {
                    let r_min = fitted.first().unwrap().row;
                    let r_max = fitted.last().unwrap().row;
                    let mut ensured_idx = None;
                    let mut last_idx = None;
                    {
                        let arc = Arc::clone(&app.engine);
                        let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
                        if let Some(li) = ensure_auto_lane(&mut e.module, lane_idx, target) {
                            ensured_idx = Some(li);
                            if let Some(l) = e.module.automation.get_mut(li) {
                                l.points.retain(|pt| pt.row < r_min || pt.row > r_max);
                                for pt in fitted {
                                    if l.points.len() < MAX_AUTOMATION_POINTS {
                                        l.points.push(pt);
                                    }
                                }
                                l.points.sort_by_key(|pt| pt.row);
                                last_idx = l.points.iter().position(|pt| pt.row == r_max);
                                e.module.modified = true;
                            }
                        }
                    }
                    if let (Some(li), Some(idx), Some(crate::ui::app::Dialog::Routing(st))) =
                        (ensured_idx, last_idx, app.dialog.as_mut())
                    {
                        st.lane = li;
                        st.point = idx;
                    }
                    if ensured_idx.is_some() {
                        ctx.data_mut(|d| {
                            d.remove_temp::<Option<(usize, AutomationParam)>>(egui::Id::new(
                                ROUTING_AUTO_TARGET_ID,
                            ));
                        });
                        app.record_module_undo_labeled(ds.before, "draw automation curve");
                        dirty = true;
                    }
                }
            } else if ds.changed {
                let lbl = match ds.mode {
                    AutoDragMode::Point(_) => "automation point",
                    AutoDragMode::Curve { .. } => "automation curve",
                    AutoDragMode::Freehand => "draw automation curve",
                };
                app.record_module_undo_labeled(ds.before, lbl);
                dirty = true;
            }
        }
    } else if resp.clicked() && hovered_pt.is_none() && hovered_seg.is_none() {
        if let Some(pos) = resp.interact_pointer_pos() {
            if plot.contains(pos) {
                let (nr, nv) = unmap(pos);
                let before = eng.module.clone();
                let mut ensured_idx = None;
                let mut added_idx = None;
                {
                    let arc = Arc::clone(&app.engine);
                    let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
                    if let Some(li) = ensure_auto_lane(&mut e.module, lane_idx, target) {
                        ensured_idx = Some(li);
                        if let Some(l) = e.module.automation.get_mut(li) {
                            if let Some(ex) = l.points.iter_mut().find(|pt| pt.row == nr) {
                                ex.value = nv;
                            } else if l.points.len() < MAX_AUTOMATION_POINTS {
                                l.points.push(AutomationPoint {
                                    row: nr,
                                    value: nv,
                                    curve: 0,
                                });
                                l.points.sort_by_key(|pt| pt.row);
                            }
                            added_idx = l.points.iter().position(|pt| pt.row == nr);
                            e.module.modified = true;
                        }
                    }
                }
                if let (Some(li), Some(idx)) = (ensured_idx, added_idx) {
                    app.record_module_undo_labeled(before, "add auto point");
                    if let Some(crate::ui::app::Dialog::Routing(st)) = app.dialog.as_mut() {
                        st.lane = li;
                        st.point = idx;
                    }
                    ctx.data_mut(|d| {
                        d.remove_temp::<Option<(usize, AutomationParam)>>(egui::Id::new(
                            ROUTING_AUTO_TARGET_ID,
                        ));
                    });
                    dirty = true;
                }
            }
        }
    } else if let Some(hi) = hovered_pt {
        if resp.clicked() {
            if let Some(crate::ui::app::Dialog::Routing(st)) = app.dialog.as_mut() {
                st.point = hi;
            }
            dirty = true;
        }
    }
    dirty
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
    let mut jump_target: Option<FlowJump> = None;

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_routing",
        "ROUTING & AUTOMATION",
        Vec2::new(840.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            // Top Tabs.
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
                        Vec2::new(132.0 * sc, bh),
                        fs - 0.4,
                    )
                    .clicked()
                    {
                        *act = Some(Action::RoutingTab(i));
                    }
                }
            });
            ui.add_space(5.0);

            let body_h = (412.0 * sc).round();
            match state.tab {
                // ── TAB 1: CHANNELS — Signal-Flow Console ──────────────────────
                0 => {
                    let channels = eng.module.channels.clamp(1, MAX_CHANNELS);
                    let sel_ch = state.channel.min(channels - 1);
                    let lw = (240.0 * sc).round();
                    ui.horizontal_top(|ui| {
                        // Left aligned channel list with live VU + active processing dots.
                        egui::Frame::none()
                            .fill(pal.scope_bg)
                            .stroke(Stroke::new(1.0_f32, pal.panel_line))
                            .inner_margin(egui::Margin::same(4.0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(lw - 8.0);
                                    ui.set_min_height(body_h - 10.0);
                                    // Aligned column header row.
                                    let (hr, _) = ui.allocate_exact_size(
                                        Vec2::new(lw - 12.0, (14.0 * sc).round()),
                                        Sense::hover(),
                                    );
                                    let hp = ui.painter();
                                    let hf = font_mono((mono_fs - 1.2).max(7.2));
                                    let hc = mix(pal.lblue, pal.dgray, 0.35);
                                    hp.text(Pos2::new(hr.min.x + 8.0, hr.center().y), Align2::LEFT_CENTER, "CH", hf.clone(), hc);
                                    hp.text(Pos2::new(hr.min.x + 56.0 * sc, hr.center().y), Align2::CENTER_CENTER, "VOL", hf.clone(), hc);
                                    hp.text(Pos2::new(hr.min.x + 92.0 * sc, hr.center().y), Align2::CENTER_CENTER, "A", hf.clone(), hc);
                                    hp.text(Pos2::new(hr.min.x + 124.0 * sc, hr.center().y), Align2::CENTER_CENTER, "B", hf.clone(), hc);
                                    hp.text(Pos2::new(hr.min.x + 162.0 * sc, hr.center().y), Align2::CENTER_CENTER, "FX", hf.clone(), hc);
                                    hp.text(Pos2::new(hr.max.x - 4.0, hr.center().y), Align2::RIGHT_CENTER, "DCK", hf, hc);

                                    egui::ScrollArea::vertical()
                                        .id_salt("lt_rt_ch")
                                        .max_height(body_h - 28.0 * sc)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 1.5;
                                            let orange = mapped(app.theme, 0xFF8833);
                                            for ch in 0..channels {
                                                let active = ch == sel_ch;
                                                let vol = eng.channel_volume[ch].min(MAX_CHANNEL_VOLUME);
                                                let sa = eng.module.channel_send_a[ch];
                                                let sb = eng.module.channel_send_b[ch];
                                                let flt_on = eng.module.channel_filter[ch] < 100
                                                    || eng.module.channel_hpf[ch] > 0;
                                                let eq_on = eng.module.channel_eq_low[ch] != 0
                                                    || eng.module.channel_eq_mid[ch] != 0
                                                    || eng.module.channel_eq_high[ch] != 0;
                                                let drv_on = eng.module.channel_drive[ch] > 0;
                                                let d = &eng.module.channel_duck[ch];
                                                let duck_on = d.source != DUCK_OFF
                                                    && (d.source as usize) < channels
                                                    && d.depth > 0;
                                                let explicit_mute = eng.mute.get(ch).copied().unwrap_or(false);
                                                let soloed = eng.solo.get(ch).copied().unwrap_or(false);
                                                let lvl = if eng.playing {
                                                    eng.vu_l[ch].max(eng.vu_r[ch]).clamp(0.0, 1.0)
                                                } else {
                                                    0.0
                                                };

                                                let (rr, resp) = ui.allocate_exact_size(
                                                    Vec2::new(lw - 14.0, (21.0 * sc).round()),
                                                    Sense::click(),
                                                );
                                                let p = ui.painter();
                                                let row_bg = if active {
                                                    pal.select_bg
                                                } else if resp.hovered() {
                                                    pal.btn_bg_hover
                                                } else if ch % 2 == 0 {
                                                    mix(pal.scope_bg, pal.panel_bg, 0.35)
                                                } else {
                                                    pal.scope_bg
                                                };
                                                p.rect_filled(rr, 0.0, row_bg);
                                                if active {
                                                    p.rect_stroke(rr, 0.0, Stroke::new(1.0_f32, pal.yellow));
                                                }
                                                // Live VU sliver on left edge.
                                                let vu_h = (rr.height() - 2.0) * lvl;
                                                if vu_h > 0.5 {
                                                    p.rect_filled(
                                                        Rect::from_min_size(
                                                            Pos2::new(rr.min.x + 1.0, rr.max.y - 1.0 - vu_h),
                                                            Vec2::new(3.0, vu_h),
                                                        ),
                                                        0.0,
                                                        if lvl > 0.85 { pal.lred } else { pal.lgreen },
                                                    );
                                                }
                                                let col = if explicit_mute {
                                                    pal.dgray
                                                } else if active {
                                                    pal.yellow
                                                } else {
                                                    pal.lgray
                                                };
                                                let ty = rr.center().y;
                                                let f = font_mono((mono_fs - 0.8).max(7.6));
                                                p.text(
                                                    Pos2::new(rr.min.x + 7.0, ty),
                                                    Align2::LEFT_CENTER,
                                                    format!("C{:02}", ch + 1),
                                                    f.clone(),
                                                    if soloed { pal.yellow } else if explicit_mute { pal.lred } else { col },
                                                );
                                                p.text(
                                                    Pos2::new(rr.min.x + 56.0 * sc, ty),
                                                    Align2::CENTER_CENTER,
                                                    format!("{vol:3}"),
                                                    f.clone(),
                                                    col,
                                                );
                                                p.text(
                                                    Pos2::new(rr.min.x + 92.0 * sc, ty),
                                                    Align2::CENTER_CENTER,
                                                    if sa > 0 { format!("{sa}") } else { "-".into() },
                                                    f.clone(),
                                                    if sa > 0 { pal.lcyan } else { pal.dgray },
                                                );
                                                p.text(
                                                    Pos2::new(rr.min.x + 124.0 * sc, ty),
                                                    Align2::CENTER_CENTER,
                                                    if sb > 0 { format!("{sb}") } else { "-".into() },
                                                    f.clone(),
                                                    if sb > 0 { pal.lmagenta } else { pal.dgray },
                                                );
                                                // Tiny FX indicator dots (F/E/D).
                                                for (di, (on, dc)) in [
                                                    (flt_on, pal.lgreen),
                                                    (eq_on, pal.yellow),
                                                    (drv_on, orange),
                                                ]
                                                .into_iter()
                                                .enumerate()
                                                {
                                                    let dx = rr.min.x + 150.0 * sc + di as f32 * 8.0 * sc;
                                                    p.rect_filled(
                                                        Rect::from_center_size(
                                                            Pos2::new(dx, ty),
                                                            Vec2::splat(4.5 * sc),
                                                        ),
                                                        0.0,
                                                        if on { dc } else { mix(pal.scope_bg, pal.panel_line_dim, 0.5) },
                                                    );
                                                }
                                                let duck_out = count_duck_targets(&eng.module, ch);
                                                let (dck_txt, dck_col) = match (duck_on, duck_out) {
                                                    (true, n) if n > 0 => (
                                                        format!("<{:02}>{n}", d.source + 1),
                                                        pal.lmagenta,
                                                    ),
                                                    (true, _) => (
                                                        format!("<-{:02}", d.source + 1),
                                                        pal.lmagenta,
                                                    ),
                                                    (false, n) if n > 0 => {
                                                        (format!("->{n}"), orange)
                                                    }
                                                    _ => ("-".into(), pal.dgray),
                                                };
                                                p.text(
                                                    Pos2::new(rr.max.x - 4.0, ty),
                                                    Align2::RIGHT_CENTER,
                                                    dck_txt,
                                                    f,
                                                    dck_col,
                                                );
                                                if resp.clicked() {
                                                    *act = Some(Action::RoutingSelectChannel(ch));
                                                }
                                            }
                                        });
                                });
                            });

                        // Right interactive channel console.
                        let rw = (ui.available_width() - 4.0).max(320.0);
                        egui::Frame::none()
                            .fill(pal.panel_bg)
                            .stroke(Stroke::new(1.0_f32, pal.panel_line))
                            .inner_margin(egui::Margin::same(8.0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width((rw - 16.0).max(300.0));
                                    ui.set_min_height(body_h - 18.0);
                                    let explicit_mute = eng.mute.get(sel_ch).copied().unwrap_or(false);
                                    let soloed = eng.solo.get(sel_ch).copied().unwrap_or(false);

                                    // Header bar: CH title + MUTE + SOLO + DRY RESET.
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!("CHANNEL {:02} / {:02}", sel_ch + 1, channels))
                                                .font(font_ui_bold(fs + 1.0))
                                                .color(pal.yellow),
                                        );
                                        if bevel_button(
                                            ui,
                                            "MUTE",
                                            pal,
                                            explicit_mute,
                                            Some(if explicit_mute { pal.white } else { pal.lgray }),
                                            explicit_mute.then_some(pal.red),
                                            Vec2::new(46.0 * sc, (18.0 * sc).round()),
                                            fs - 1.2,
                                        )
                                        .clicked()
                                        {
                                            *act = Some(Action::ChannelMute(sel_ch));
                                        }
                                        if bevel_button(
                                            ui,
                                            "SOLO",
                                            pal,
                                            soloed,
                                            Some(if soloed { pal.black } else { pal.lgray }),
                                            soloed.then_some(pal.yellow),
                                            Vec2::new(46.0 * sc, (18.0 * sc).round()),
                                            fs - 1.2,
                                        )
                                        .clicked()
                                        {
                                            *act = Some(Action::ChannelSolo(sel_ch));
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if bevel_button(
                                                ui,
                                                "RESET DRY",
                                                pal,
                                                false,
                                                Some(pal.lred),
                                                None,
                                                Vec2::new(76.0 * sc, (18.0 * sc).round()),
                                                fs - 1.2,
                                            )
                                            .clicked()
                                            {
                                                let before = eng.module.clone();
                                                {
                                                    let arc = Arc::clone(&app.engine);
                                                    let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
                                                    e.module.channel_send_a[sel_ch] = 0;
                                                    e.module.channel_send_b[sel_ch] = 0;
                                                    e.module.channel_filter[sel_ch] = 100;
                                                    e.module.channel_hpf[sel_ch] = 0;
                                                    e.module.channel_drive[sel_ch] = 0;
                                                    e.module.channel_eq_low[sel_ch] = 0;
                                                    e.module.channel_eq_mid[sel_ch] = 0;
                                                    e.module.channel_eq_high[sel_ch] = 0;
                                                    e.module.channel_duck[sel_ch].source = DUCK_OFF;
                                                    e.module.channel_duck[sel_ch].depth = 0;
                                                    e.module.channel_fx_order[sel_ch] = DEFAULT_CHANNEL_FX_ORDER;
                                                    e.module.modified = true;
                                                }
                                                app.record_module_undo_labeled(before, "reset channel routing");
                                                dirty = true;
                                            }
                                        });
                                    });
                                    ui.add_space(4.0);

                                    // Visual signal-flow strip (drag FX stages to reorder; click DUCK<-XX or DLY A / REV B to jump).
                                    let (target, reordered) = draw_signal_flow_strip(ui, eng, sel_ch, pal, app.theme, sc, fs);
                                    if let Some(target) = target {
                                        jump_target = Some(target);
                                    }
                                    if let Some(next_order) = reordered {
                                        let before = eng.module.clone();
                                        {
                                            let arc = Arc::clone(&app.engine);
                                            let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
                                            e.module.channel_fx_order[sel_ch] = next_order;
                                            e.module.modified = true;
                                        }
                                        app.record_module_undo_labeled(before, "reorder channel FX");
                                        let chain: Vec<&str> = next_order
                                            .iter()
                                            .map(|&s| channel_fx_stage_label(s))
                                            .collect();
                                        app.set_status(format!(
                                            "CH{:02} chain: {}",
                                            sel_ch + 1,
                                            chain.join(" -> ")
                                        ));
                                        dirty = true;
                                    }
                                    ui.add_space(6.0);

                                    let k_r = (16.5 * sc).clamp(13.0, 20.0);
                                    let k_sc = sc * 0.80;
                                    let orange = mapped(app.theme, 0xFF8833);

                                    // Row 1: MIX & SENDS (VOL, PAN, DELAY A, REVERB B).
                                    section_card(ui, pal, "MIX & SENDS", pal.lcyan, fs, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 18.0 * sc;
                                            let vol = eng.channel_volume[sel_ch].min(MAX_CHANNEL_VOLUME);
                                            let ev_v = rotary_knob_ex(
                                                ui,
                                                ("rt_mix_vol", sel_ch),
                                                "VOL",
                                                &format!("{vol}%"),
                                                vol as i32,
                                                0,
                                                MAX_CHANNEL_VOLUME as i32,
                                                pal.lgreen,
                                                k_r,
                                                pal,
                                                k_sc,
                                                Some(100),
                                                false,
                                            );
                                            if let Some(nv) = ev_v.value {
                                                app.set_channel_mix_volume(sel_ch, nv as u8);
                                                dirty = true;
                                            }

                                            let pan = eng.channel_pan[sel_ch];
                                            let ev_p = rotary_knob_ex(
                                                ui,
                                                ("rt_mix_pan", sel_ch),
                                                "PAN",
                                                &pan_label(pan),
                                                pan as i32,
                                                0,
                                                255,
                                                pal.lcyan,
                                                k_r,
                                                pal,
                                                k_sc,
                                                Some(128),
                                                false,
                                            );
                                            if let Some(np) = ev_p.value {
                                                app.set_channel_mix_pan(sel_ch, np as u8);
                                                dirty = true;
                                            }

                                            for (field, lbl, accent) in [
                                                (0usize, "DELAY A", pal.lcyan),
                                                (1usize, "REVERB B", pal.lmagenta),
                                            ] {
                                                let (mn, mx) = routing_knob_range(channels, field);
                                                let val = routing_knob_value(&eng.module, channels, sel_ch, field);
                                                let active = state.ch_field == field;
                                                let ev = rotary_knob_ex(
                                                    ui,
                                                    ("rt_ch_k", sel_ch, field),
                                                    lbl,
                                                    &format!("{val}%"),
                                                    val,
                                                    mn,
                                                    mx,
                                                    if active { pal.yellow } else { accent },
                                                    k_r,
                                                    pal,
                                                    k_sc,
                                                    Some(0),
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
                                    });
                                    ui.add_space(5.0);

                                    // Row 2: TONE, DRIVE & 3-BAND EQ (with live response curve).
                                    section_card(ui, pal, "TONE, DRIVE & EQ", pal.lgreen, fs, |ui| {
                                        let m_id = egui::Id::new("lt_rt_tone_drag");
                                        let mut apply_mod_knob = |ev: crate::ui_gpu::widgets::KnobEvent, cur: i32, kind: &str| {
                                            if ev.drag_started {
                                                drag_begin(ctx, m_id, "channel tone", &eng.module);
                                            }
                                            if let Some(nv) = ev.value {
                                                if nv != cur {
                                                    let before_wheel = (ev.wheel_changed && !ev.drag_started && !ev.drag_stopped)
                                                        .then(|| eng.module.clone());
                                                    let arc = Arc::clone(&app.engine);
                                                    let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
                                                    match kind {
                                                        "drv" => e.module.channel_drive[sel_ch] = nv.clamp(0, 100) as u8,
                                                        "hpf" => e.module.channel_hpf[sel_ch] = nv.clamp(0, 100) as u8,
                                                        "eql" => e.module.channel_eq_low[sel_ch] = nv.clamp(-12, 12) as i8,
                                                        "eqm" => e.module.channel_eq_mid[sel_ch] = nv.clamp(-12, 12) as i8,
                                                        "eqh" => e.module.channel_eq_high[sel_ch] = nv.clamp(-12, 12) as i8,
                                                        _ => {}
                                                    }
                                                    e.module.modified = true;
                                                    drop(e);
                                                    if let Some(b) = before_wheel {
                                                        app.record_module_undo_labeled(b, "channel tone");
                                                    } else {
                                                        drag_mark_changed(ctx, m_id);
                                                    }
                                                    dirty = true;
                                                }
                                            }
                                            if ev.drag_stopped {
                                                dirty |= drag_end(ctx, m_id, app);
                                            }
                                        };
                                        let drv = eng.module.channel_drive[sel_ch].min(100);
                                        let hpf = eng.module.channel_hpf[sel_ch].min(100);
                                        let lpf = eng.module.channel_filter[sel_ch].min(100);
                                        let eql = eng.module.channel_eq_low[sel_ch];
                                        let eqm = eng.module.channel_eq_mid[sel_ch];
                                        let eqh = eng.module.channel_eq_high[sel_ch];

                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0 * sc;
                                            let drv_txt = if drv == 0 { "OFF".to_string() } else { format!("{drv}%") };
                                            let ev_d = rotary_knob_ex(
                                                ui, ("rt_drv", sel_ch), "DRIVE",
                                                &drv_txt,
                                                drv as i32, 0, 100, orange, k_r * 0.9, pal, k_sc * 0.92, Some(0), false,
                                            );
                                            apply_mod_knob(ev_d, drv as i32, "drv");
                                            let hpf_txt = if hpf == 0 { "OFF".to_string() } else { format!("{hpf}%") };
                                            let ev_h = rotary_knob_ex(
                                                ui, ("rt_hpf", sel_ch), "HPF",
                                                &hpf_txt,
                                                hpf as i32, 0, 100, pal.lgreen, k_r * 0.9, pal, k_sc * 0.92, Some(0), false,
                                            );
                                            apply_mod_knob(ev_h, hpf as i32, "hpf");
                                            let lpf_txt = if lpf >= 100 { "OPEN".to_string() } else { format!("{lpf}%") };
                                            let active_lpf = state.ch_field == 2;
                                            let ev_l = rotary_knob_ex(
                                                ui, ("rt_ch_k", sel_ch, 2usize), "LPF",
                                                &lpf_txt, lpf as i32, 0, 100,
                                                if active_lpf { pal.yellow } else { pal.lcyan },
                                                k_r * 0.9, pal, k_sc * 0.92, Some(100), active_lpf,
                                            );
                                            if ev_l.clicked || ev_l.drag_started {
                                                ch_field_select = Some(2);
                                            }
                                            if ev_l.value.is_some() || ev_l.drag_started || ev_l.drag_stopped {
                                                ch_knob_edit = Some((sel_ch, 2, ev_l.value.unwrap_or(lpf as i32), ev_l.drag_started, ev_l.drag_stopped, ev_l.wheel_changed));
                                            }
                                            let ev_el = rotary_knob_ex(
                                                ui, ("rt_eql", sel_ch), "EQ LOW",
                                                &format!("{eql:+}dB"), eql as i32, -12, 12, pal.yellow, k_r * 0.9, pal, k_sc * 0.92, Some(0), false,
                                            );
                                            apply_mod_knob(ev_el, eql as i32, "eql");
                                            let ev_em = rotary_knob_ex(
                                                ui, ("rt_eqm", sel_ch), "EQ MID",
                                                &format!("{eqm:+}dB"), eqm as i32, -12, 12, pal.yellow, k_r * 0.9, pal, k_sc * 0.92, Some(0), false,
                                            );
                                            apply_mod_knob(ev_em, eqm as i32, "eqm");
                                            let ev_eh = rotary_knob_ex(
                                                ui, ("rt_eqh", sel_ch), "EQ HI",
                                                &format!("{eqh:+}dB"), eqh as i32, -12, 12, pal.yellow, k_r * 0.9, pal, k_sc * 0.92, Some(0), false,
                                            );
                                            apply_mod_knob(ev_eh, eqh as i32, "eqh");
                                        });
                                        ui.add_space(3.0);
                                        draw_tone_response_curve(ui, eql, eqm, eqh, hpf, lpf, pal, 28.0 * sc);
                                    });
                                    ui.add_space(5.0);

                                    // Row 3: SIDECHAIN DUCKING (source chip + depth/release knobs + live envelope).
                                    section_card(ui, pal, "SIDECHAIN DUCKING", pal.lmagenta, fs, |ui| {
                                        let d = eng.module.channel_duck[sel_ch];
                                        let duck_off = d.source == DUCK_OFF || (d.source as usize) >= channels;
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 12.0 * sc;
                                            ui.vertical(|ui| {
                                                ui.label(egui::RichText::new("TRIGGER").font(font_ui_bold(fs - 1.5)).color(pal.lgray));
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 2.0;
                                                    if bevel_button(ui, "<", pal, false, Some(pal.white), None, Vec2::new(18.0 * sc, bh), fs - 1.0).clicked() {
                                                        let cur = routing_knob_value(&eng.module, channels, sel_ch, 3);
                                                        let next = if cur == 0 { channels as i32 } else { cur - 1 };
                                                        ch_knob_edit = Some((sel_ch, 3, next, false, false, true));
                                                    }
                                                    let src_lbl = duck_source_label(&eng.module, sel_ch);
                                                    if bevel_button(
                                                        ui,
                                                        &src_lbl,
                                                        pal,
                                                        !duck_off,
                                                        Some(if duck_off { pal.lgray } else { pal.yellow }),
                                                        (!duck_off).then_some(mix(pal.scope_bg, pal.lmagenta, 0.25)),
                                                        Vec2::new(50.0 * sc, bh),
                                                        fs - 0.8,
                                                    )
                                                    .clicked()
                                                    {
                                                        let cur = routing_knob_value(&eng.module, channels, sel_ch, 3);
                                                        let next = if cur >= channels as i32 { 0 } else { cur + 1 };
                                                        ch_knob_edit = Some((sel_ch, 3, next, false, false, true));
                                                    }
                                                    if bevel_button(ui, ">", pal, false, Some(pal.white), None, Vec2::new(18.0 * sc, bh), fs - 1.0).clicked() {
                                                        let cur = routing_knob_value(&eng.module, channels, sel_ch, 3);
                                                        let next = if cur >= channels as i32 { 0 } else { cur + 1 };
                                                        ch_knob_edit = Some((sel_ch, 3, next, false, false, true));
                                                    }
                                                });
                                                ui.label(
                                                    egui::RichText::new("Duck on source hits")
                                                        .font(font_ui(fs - 1.6))
                                                        .color(pal.dgray),
                                                );
                                            });
                                            for (field, lbl, readout) in [
                                                (4usize, "DEPTH", format!("{}%", d.depth)),
                                                (5usize, "RELEASE", format!("{} ms", d.release_ms)),
                                            ] {
                                                let (mn, mx) = routing_knob_range(channels, field);
                                                let val = routing_knob_value(&eng.module, channels, sel_ch, field);
                                                let active = state.ch_field == field;
                                                let ev = rotary_knob_ex(
                                                    ui,
                                                    ("rt_ch_k", sel_ch, field),
                                                    lbl,
                                                    &readout,
                                                    val,
                                                    mn,
                                                    mx,
                                                    if active { pal.yellow } else if duck_off { pal.dgray } else { pal.lmagenta },
                                                    k_r * 0.9,
                                                    pal,
                                                    k_sc * 0.92,
                                                    None,
                                                    active,
                                                );
                                                if ev.clicked || ev.drag_started {
                                                    ch_field_select = Some(field);
                                                }
                                                if ev.value.is_some() || ev.drag_started || ev.drag_stopped {
                                                    ch_knob_edit = Some((sel_ch, field, ev.value.unwrap_or(val), ev.drag_started, ev.drag_stopped, ev.wheel_changed));
                                                }
                                            }
                                            ui.vertical(|ui| {
                                                ui.set_min_width(120.0 * sc);
                                                ui.label(egui::RichText::new("ENVELOPE").font(font_ui_bold(fs - 1.5)).color(pal.dgray));
                                                draw_duck_envelope(
                                                    ui,
                                                    !duck_off,
                                                    d.depth,
                                                    d.release_ms,
                                                    eng.channel_duck_gain(sel_ch),
                                                    pal,
                                                    46.0 * sc,
                                                );
                                            });
                                        });
                                        let targets = duck_targets_for(&eng.module, sel_ch);
                                        if !targets.is_empty() {
                                            ui.add_space(4.0);
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
                                                ui.label(
                                                    egui::RichText::new("DUCKS ->")
                                                        .font(font_ui_bold(fs - 1.6))
                                                        .color(orange),
                                                );
                                                for tch in targets {
                                                    if bevel_button(
                                                        ui,
                                                        &format!("CH{:02}", tch + 1),
                                                        pal,
                                                        false,
                                                        Some(pal.lmagenta),
                                                        Some(mix(pal.scope_bg, pal.lmagenta, 0.2)),
                                                        Vec2::new(44.0 * sc, (16.0 * sc).round()),
                                                        fs - 1.5,
                                                    )
                                                    .clicked()
                                                    {
                                                        jump_target = Some(FlowJump::Channel(tch));
                                                    }
                                                }
                                            });
                                        }
                                    });
                                });
                            });
                    });
                }

                // ── TAB 2: BUSES — Side-by-Side Hardware FX Rack ───────────────
                1 => {
                    let bpm = eng.bpm.clamp(32, 255) as u16;
                    let channels = eng.module.channels.clamp(1, MAX_CHANNELS);
                    let half_w = ((ui.available_width() - 10.0) * 0.5).floor();
                    let card_inner_w = (half_w - 22.0).max(200.0);
                    let k_r = (20.0 * sc).clamp(15.0, 24.0);
                    let bus_drag_id = egui::Id::new("lt_rt_bus_drag");
                    let bus_prev_h = sibling_pair_heights(ctx, "lt_rt_bus_pair_h");
                    let mut bus_a_h = 0.0_f32;
                    let mut bus_b_h = 0.0_f32;

                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;

                        // LEFT RACK: BUS A — PING-PONG DELAY
                        egui::Frame::none()
                            .fill(pal.panel_bg)
                            .stroke(Stroke::new(
                                1.2_f32,
                                mix(
                                    pal.panel_line,
                                    pal.lcyan,
                                    if eng.module.send_buses.delay.enabled {
                                        0.7
                                    } else {
                                        0.0
                                    },
                                ),
                            ))
                            .inner_margin(egui::Margin::same(10.0))
                            .show(ui, |ui| {
                                ui.set_min_height(bus_prev_h.1);
                                bus_a_h = ui
                                    .vertical(|ui| {
                                        let d = eng.module.send_buses.delay;
                                        let eff_ms = if d.sync {
                                            synced_delay_ms(d.div, bpm).round() as i32
                                        } else {
                                            d.ms as i32
                                        };
                                        ui.set_width(card_inner_w);
                                        ui.set_max_width(card_inner_w);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new("BUS A · PING-PONG DELAY")
                                                    .font(font_ui_bold(fs + 0.5))
                                                    .color(pal.lcyan),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if bevel_button(
                                                        ui,
                                                        if d.enabled { "ON" } else { "OFF" },
                                                        pal,
                                                        d.enabled,
                                                        Some(if d.enabled {
                                                            pal.black
                                                        } else {
                                                            pal.lgray
                                                        }),
                                                        d.enabled.then_some(pal.lcyan),
                                                        Vec2::new(40.0 * sc, bh),
                                                        fs - 0.8,
                                                    )
                                                    .clicked()
                                                    {
                                                        *act =
                                                            Some(Action::RoutingStepBus(0, 0, 1));
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            if bevel_button(
                                                ui,
                                                if d.sync { "SYNC TO BPM" } else { "FREE MS" },
                                                pal,
                                                d.sync,
                                                Some(if d.sync { pal.yellow } else { pal.lgray }),
                                                None,
                                                Vec2::new(98.0 * sc, (18.0 * sc).round()),
                                                fs - 1.0,
                                            )
                                            .clicked()
                                            {
                                                *act = Some(Action::RoutingStepBus(0, 1, 1));
                                            }
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "~{eff_ms} ms @ {bpm} BPM"
                                                ))
                                                .font(font_mono(mono_fs - 0.4))
                                                .color(pal.lcyan),
                                            );
                                        });
                                        ui.add_space(6.0);
                                        draw_delay_tap_viz(
                                            ui,
                                            d.enabled,
                                            d.feedback,
                                            d.tone,
                                            d.return_level,
                                            pal,
                                            76.0 * sc,
                                        );
                                        ui.add_space(10.0);

                                        let mut edit_delay =
                                        |ev: crate::ui_gpu::widgets::KnobEvent,
                                         cur: i32,
                                         kind: &str| {
                                            if ev.drag_started {
                                                drag_begin(
                                                    ctx,
                                                    bus_drag_id,
                                                    "delay bus",
                                                    &eng.module,
                                                );
                                            }
                                            if let Some(nv) = ev.value {
                                                if nv != cur {
                                                    let before_wheel = (ev.wheel_changed
                                                        && !ev.drag_started
                                                        && !ev.drag_stopped)
                                                        .then(|| eng.module.clone());
                                                    {
                                                        let arc = Arc::clone(&app.engine);
                                                        let mut e = arc
                                                            .lock()
                                                            .unwrap_or_else(|p| p.into_inner());
                                                        match kind {
                                                            "div" => {
                                                                e.module.send_buses.delay.div =
                                                                    nv.clamp(0, 5) as u8
                                                            }
                                                            "ms" => {
                                                                e.module.send_buses.delay.ms =
                                                                    nv.clamp(40, 1500) as u16
                                                            }
                                                            "fb" => {
                                                                e.module.send_buses.delay.feedback =
                                                                    nv.clamp(0, 92) as u8
                                                            }
                                                            "tone" => {
                                                                e.module.send_buses.delay.tone =
                                                                    nv.clamp(0, 100) as u8
                                                            }
                                                            "ret" => {
                                                                e.module
                                                                    .send_buses
                                                                    .delay
                                                                    .return_level =
                                                                    nv.clamp(0, 100) as u8
                                                            }
                                                            _ => {}
                                                        }
                                                        e.module.modified = true;
                                                    }
                                                    if let Some(b) = before_wheel {
                                                        app.record_module_undo_labeled(
                                                            b,
                                                            "delay bus",
                                                        );
                                                    } else {
                                                        drag_mark_changed(ctx, bus_drag_id);
                                                    }
                                                    dirty = true;
                                                }
                                            }
                                            if ev.drag_stopped {
                                                dirty |= drag_end(ctx, bus_drag_id, app);
                                            }
                                        };

                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 12.0 * sc;
                                            if d.sync {
                                                let ev = rotary_knob_ex(
                                                    ui,
                                                    "rt_d_div",
                                                    "DIV",
                                                    DELAY_DIV_LABELS[d.div.min(5) as usize],
                                                    d.div as i32,
                                                    0,
                                                    5,
                                                    pal.yellow,
                                                    k_r,
                                                    pal,
                                                    sc * 0.85,
                                                    Some(2),
                                                    false,
                                                );
                                                edit_delay(ev, d.div as i32, "div");
                                            } else {
                                                let ev = rotary_knob_ex(
                                                    ui,
                                                    "rt_d_ms",
                                                    "TIME",
                                                    &format!("{}ms", d.ms),
                                                    d.ms as i32,
                                                    40,
                                                    1500,
                                                    pal.yellow,
                                                    k_r,
                                                    pal,
                                                    sc * 0.85,
                                                    Some(375),
                                                    false,
                                                );
                                                edit_delay(ev, d.ms as i32, "ms");
                                            }
                                            let ev_fb = rotary_knob_ex(
                                                ui,
                                                "rt_d_fb",
                                                "FEEDBACK",
                                                &format!("{}%", d.feedback),
                                                d.feedback as i32,
                                                0,
                                                92,
                                                pal.lcyan,
                                                k_r,
                                                pal,
                                                sc * 0.85,
                                                Some(40),
                                                false,
                                            );
                                            edit_delay(ev_fb, d.feedback as i32, "fb");
                                            let ev_tn = rotary_knob_ex(
                                                ui,
                                                "rt_d_tn",
                                                "TONE",
                                                &format!("{}%", d.tone),
                                                d.tone as i32,
                                                0,
                                                100,
                                                pal.lblue,
                                                k_r,
                                                pal,
                                                sc * 0.85,
                                                Some(50),
                                                false,
                                            );
                                            edit_delay(ev_tn, d.tone as i32, "tone");
                                            let ev_rt = rotary_knob_ex(
                                                ui,
                                                "rt_d_rt",
                                                "RETURN",
                                                &format!("{}%", d.return_level),
                                                d.return_level as i32,
                                                0,
                                                100,
                                                pal.lgreen,
                                                k_r,
                                                pal,
                                                sc * 0.85,
                                                Some(65),
                                                false,
                                            );
                                            edit_delay(ev_rt, d.return_level as i32, "ret");
                                        });

                                        ui.add_space(12.0);
                                        ui.label(
                                            egui::RichText::new("INCOMING CHANNELS")
                                                .font(font_ui_bold(fs - 1.2))
                                                .color(pal.lgray),
                                        );
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                                            let mut any = false;
                                            for ch in 0..channels {
                                                let sa = eng.module.channel_send_a[ch];
                                                if sa > 0 {
                                                    any = true;
                                                    if bevel_button(
                                                        ui,
                                                        &format!("CH{:02} {sa}%", ch + 1),
                                                        pal,
                                                        false,
                                                        Some(pal.lcyan),
                                                        Some(mix(pal.scope_bg, pal.lcyan, 0.16)),
                                                        Vec2::new(66.0 * sc, (18.0 * sc).round()),
                                                        fs - 1.2,
                                                    )
                                                    .clicked()
                                                    {
                                                        *act =
                                                            Some(Action::RoutingSelectChannel(ch));
                                                        app.routing_tab(0);
                                                    }
                                                }
                                            }
                                            if !any {
                                                ui.label(
                                                    egui::RichText::new(
                                                        "No channels sending to Bus A yet.",
                                                    )
                                                    .font(font_ui(fs - 1.0))
                                                    .color(pal.dgray),
                                                );
                                            }
                                        });
                                    })
                                    .response
                                    .rect
                                    .height();
                            });

                        // RIGHT RACK: BUS B — STEREO REVERB
                        egui::Frame::none()
                            .fill(pal.panel_bg)
                            .stroke(Stroke::new(
                                1.2_f32,
                                mix(
                                    pal.panel_line,
                                    pal.lmagenta,
                                    if eng.module.send_buses.reverb.enabled {
                                        0.7
                                    } else {
                                        0.0
                                    },
                                ),
                            ))
                            .inner_margin(egui::Margin::same(10.0))
                            .show(ui, |ui| {
                                ui.set_min_height(bus_prev_h.0);
                                bus_b_h = ui
                                    .vertical(|ui| {
                                        let rv = eng.module.send_buses.reverb;
                                        ui.set_width(card_inner_w);
                                        ui.set_max_width(card_inner_w);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new("BUS B · STEREO REVERB")
                                                    .font(font_ui_bold(fs + 0.5))
                                                    .color(pal.lmagenta),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if bevel_button(
                                                        ui,
                                                        if rv.enabled { "ON" } else { "OFF" },
                                                        pal,
                                                        rv.enabled,
                                                        Some(if rv.enabled {
                                                            pal.black
                                                        } else {
                                                            pal.lgray
                                                        }),
                                                        rv.enabled.then_some(pal.lmagenta),
                                                        Vec2::new(40.0 * sc, bh),
                                                        fs - 0.8,
                                                    )
                                                    .clicked()
                                                    {
                                                        *act =
                                                            Some(Action::RoutingStepBus(1, 0, 1));
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Size {}% · Damp {}% · Pre {} ms",
                                                rv.size, rv.damp, rv.predelay
                                            ))
                                            .font(font_mono(mono_fs - 0.4))
                                            .color(pal.lmagenta),
                                        );
                                        ui.add_space(8.0);
                                        draw_reverb_tail_viz(
                                            ui,
                                            rv.enabled,
                                            rv.size,
                                            rv.damp,
                                            rv.predelay,
                                            rv.return_level,
                                            pal,
                                            76.0 * sc,
                                        );
                                        ui.add_space(10.0);

                                        let mut edit_rev =
                                        |ev: crate::ui_gpu::widgets::KnobEvent,
                                         cur: i32,
                                         kind: &str| {
                                            if ev.drag_started {
                                                drag_begin(
                                                    ctx,
                                                    bus_drag_id,
                                                    "reverb bus",
                                                    &eng.module,
                                                );
                                            }
                                            if let Some(nv) = ev.value {
                                                if nv != cur {
                                                    let before_wheel = (ev.wheel_changed
                                                        && !ev.drag_started
                                                        && !ev.drag_stopped)
                                                        .then(|| eng.module.clone());
                                                    {
                                                        let arc = Arc::clone(&app.engine);
                                                        let mut e = arc
                                                            .lock()
                                                            .unwrap_or_else(|p| p.into_inner());
                                                        match kind {
                                                            "size" => {
                                                                e.module.send_buses.reverb.size =
                                                                    nv.clamp(0, 100) as u8
                                                            }
                                                            "damp" => {
                                                                e.module.send_buses.reverb.damp =
                                                                    nv.clamp(0, 100) as u8
                                                            }
                                                            "pre" => {
                                                                e.module
                                                                    .send_buses
                                                                    .reverb
                                                                    .predelay =
                                                                    nv.clamp(0, 80) as u8
                                                            }
                                                            "ret" => {
                                                                e.module
                                                                    .send_buses
                                                                    .reverb
                                                                    .return_level =
                                                                    nv.clamp(0, 100) as u8
                                                            }
                                                            _ => {}
                                                        }
                                                        e.module.modified = true;
                                                    }
                                                    if let Some(b) = before_wheel {
                                                        app.record_module_undo_labeled(
                                                            b,
                                                            "reverb bus",
                                                        );
                                                    } else {
                                                        drag_mark_changed(ctx, bus_drag_id);
                                                    }
                                                    dirty = true;
                                                }
                                            }
                                            if ev.drag_stopped {
                                                dirty |= drag_end(ctx, bus_drag_id, app);
                                            }
                                        };

                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 12.0 * sc;
                                            let ev_sz = rotary_knob_ex(
                                                ui,
                                                "rt_r_sz",
                                                "SIZE",
                                                &format!("{}%", rv.size),
                                                rv.size as i32,
                                                0,
                                                100,
                                                pal.lmagenta,
                                                k_r,
                                                pal,
                                                sc * 0.85,
                                                Some(60),
                                                false,
                                            );
                                            edit_rev(ev_sz, rv.size as i32, "size");
                                            let ev_dp = rotary_knob_ex(
                                                ui,
                                                "rt_r_dp",
                                                "DAMP",
                                                &format!("{}%", rv.damp),
                                                rv.damp as i32,
                                                0,
                                                100,
                                                pal.lblue,
                                                k_r,
                                                pal,
                                                sc * 0.85,
                                                Some(45),
                                                false,
                                            );
                                            edit_rev(ev_dp, rv.damp as i32, "damp");
                                            let ev_pr = rotary_knob_ex(
                                                ui,
                                                "rt_r_pr",
                                                "PRE-DLY",
                                                &format!("{}ms", rv.predelay),
                                                rv.predelay as i32,
                                                0,
                                                80,
                                                pal.yellow,
                                                k_r,
                                                pal,
                                                sc * 0.85,
                                                Some(15),
                                                false,
                                            );
                                            edit_rev(ev_pr, rv.predelay as i32, "pre");
                                            let ev_rt = rotary_knob_ex(
                                                ui,
                                                "rt_r_rt",
                                                "RETURN",
                                                &format!("{}%", rv.return_level),
                                                rv.return_level as i32,
                                                0,
                                                100,
                                                pal.lgreen,
                                                k_r,
                                                pal,
                                                sc * 0.85,
                                                Some(55),
                                                false,
                                            );
                                            edit_rev(ev_rt, rv.return_level as i32, "ret");
                                        });

                                        ui.add_space(12.0);
                                        ui.label(
                                            egui::RichText::new("INCOMING CHANNELS")
                                                .font(font_ui_bold(fs - 1.2))
                                                .color(pal.lgray),
                                        );
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                                            let mut any = false;
                                            for ch in 0..channels {
                                                let sb = eng.module.channel_send_b[ch];
                                                if sb > 0 {
                                                    any = true;
                                                    if bevel_button(
                                                        ui,
                                                        &format!("CH{:02} {sb}%", ch + 1),
                                                        pal,
                                                        false,
                                                        Some(pal.lmagenta),
                                                        Some(mix(pal.scope_bg, pal.lmagenta, 0.16)),
                                                        Vec2::new(66.0 * sc, (18.0 * sc).round()),
                                                        fs - 1.2,
                                                    )
                                                    .clicked()
                                                    {
                                                        *act =
                                                            Some(Action::RoutingSelectChannel(ch));
                                                        app.routing_tab(0);
                                                    }
                                                }
                                            }
                                            if !any {
                                                ui.label(
                                                    egui::RichText::new(
                                                        "No channels sending to Bus B yet.",
                                                    )
                                                    .font(font_ui(fs - 1.0))
                                                    .color(pal.dgray),
                                                );
                                            }
                                        });
                                    })
                                    .response
                                    .rect
                                    .height();
                            });
                    });
                    store_sibling_pair_heights(
                        ctx,
                        "lt_rt_bus_pair_h",
                        bus_prev_h,
                        bus_a_h,
                        bus_b_h,
                    );
                }

                // ── TAB 3: AUTOMATION — Interactive Envelope Canvas ────────────
                2 => {
                    let edit_row = if eng.playing && !eng.paused {
                        app.routing_edit_row_for(eng)
                    } else {
                        state.edit_row
                    };
                    let lanes = &eng.module.automation;
                    let channels = eng.module.channels.clamp(1, MAX_CHANNELS);
                    let lw = (214.0 * sc).round();
                    ui.horizontal_top(|ui| {
                        // Left lane sidebar with sparklines.
                        egui::Frame::none()
                            .fill(pal.scope_bg)
                            .stroke(Stroke::new(1.0_f32, pal.panel_line))
                            .inner_margin(egui::Margin::same(5.0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(lw - 10.0);
                                    ui.set_min_height(body_h - 12.0);
                                    ui.label(
                                        egui::RichText::new(format!("LANES {}/{}", lanes.len(), MAX_AUTOMATION_LANES))
                                            .font(font_ui_bold(fs - 0.6))
                                            .color(pal.lblue),
                                    );
                                    egui::ScrollArea::vertical()
                                        .id_salt("lt_rt_lanes")
                                        .max_height(body_h - 62.0 * sc)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 3.0;
                                            if lanes.is_empty() {
                                                ui.add_space(12.0);
                                                ui.label(egui::RichText::new("No lanes yet.").font(font_ui(fs - 0.5)).color(pal.dgray));
                                                ui.label(egui::RichText::new("Click + LANE to start.").font(font_ui(fs - 0.8)).color(pal.dgray));
                                            }
                                            let target_id = egui::Id::new(ROUTING_AUTO_TARGET_ID);
                                            let viewing_empty = ctx
                                                .data(|d| d.get_temp::<Option<(usize, AutomationParam)>>(target_id))
                                                .flatten()
                                                .is_some_and(|(tc, tp)| {
                                                    tc < channels
                                                        && !lanes.iter().any(|l| {
                                                            l.channel as usize == tc && l.param == tp
                                                        })
                                                });
                                            let sel_l = if lanes.is_empty() || viewing_empty {
                                                None
                                            } else {
                                                Some(state.lane.min(lanes.len() - 1))
                                            };
                                            for (li, lane) in lanes.iter().enumerate() {
                                                let active = sel_l == Some(li);
                                                let pc = param_color(lane.param, pal);
                                                let (lr, lresp) = ui.allocate_exact_size(
                                                    Vec2::new(lw - 16.0, (32.0 * sc).round()),
                                                    Sense::click(),
                                                );
                                                let lp = ui.painter();
                                                lp.rect_filled(lr, 0.0, if active { pal.select_bg } else if lresp.hovered() { pal.btn_bg_hover } else { mix(pal.scope_bg, pal.panel_bg, 0.4) });
                                                lp.rect_stroke(lr, 0.0, Stroke::new(1.0_f32, if active { pal.yellow } else { pal.panel_line_dim }));
                                                lp.rect_filled(Rect::from_min_size(lr.min, Vec2::new(3.0, lr.height())), 0.0, pc);
                                                lp.text(
                                                    Pos2::new(lr.min.x + 8.0, lr.min.y + 9.0 * sc),
                                                    Align2::LEFT_CENTER,
                                                    format!("CH{:02} · {}", lane.channel + 1, lane.param.label()),
                                                    font_ui_bold((fs - 1.2).max(8.0)),
                                                    if active { pal.yellow } else { pal.white },
                                                );
                                                lp.text(
                                                    Pos2::new(lr.max.x - 5.0, lr.min.y + 9.0 * sc),
                                                    Align2::RIGHT_CENTER,
                                                    format!("{}pt", lane.points.len()),
                                                    font_mono((mono_fs - 1.5).max(7.0)),
                                                    pal.dgray,
                                                );
                                                let spark_r = Rect::from_min_max(
                                                    Pos2::new(lr.min.x + 7.0, lr.min.y + 17.0 * sc),
                                                    Pos2::new(lr.max.x - 4.0, lr.max.y - 3.0),
                                                );
                                                draw_lane_sparkline(lp, spark_r, lane, pc);
                                                if lresp.clicked() {
                                                    ctx.data_mut(|d| {
                                                        d.remove_temp::<Option<(usize, AutomationParam)>>(
                                                            egui::Id::new(ROUTING_AUTO_TARGET_ID),
                                                        );
                                                    });
                                                    *act = Some(Action::RoutingSelectLane(li));
                                                }
                                            }
                                        });
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        if bevel_button(ui, "+ LANE [N]", pal, false, Some(pal.lgreen), None, Vec2::new(98.0 * sc, bh), fs - 1.0).clicked() {
                                            ctx.data_mut(|d| {
                                                d.remove_temp::<Option<(usize, AutomationParam)>>(
                                                    egui::Id::new(ROUTING_AUTO_TARGET_ID),
                                                );
                                            });
                                            *act = Some(Action::RoutingNewLane);
                                        }
                                        if bevel_button(ui, "DEL [X]", pal, false, Some(pal.lred), None, Vec2::new(92.0 * sc, bh), fs - 1.0).clicked() {
                                            ctx.data_mut(|d| {
                                                d.remove_temp::<Option<(usize, AutomationParam)>>(
                                                    egui::Id::new(ROUTING_AUTO_TARGET_ID),
                                                );
                                            });
                                            *act = Some(Action::RoutingDeleteLane);
                                        }
                                    });
                                });
                            });

                        // Right interactive automation canvas.
                        let rw = (ui.available_width() - 4.0).max(320.0);
                        egui::Frame::none()
                            .fill(pal.panel_bg)
                            .stroke(Stroke::new(1.0_f32, pal.panel_line))
                            .inner_margin(egui::Margin::same(8.0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width((rw - 16.0).max(300.0));
                                    ui.set_min_height(body_h - 18.0);
                                    let target_id = egui::Id::new(ROUTING_AUTO_TARGET_ID);
                                    let pending_target = ctx
                                        .data(|d| d.get_temp::<Option<(usize, AutomationParam)>>(target_id))
                                        .flatten()
                                        .filter(|&(c, _)| c < channels);
                                    if lanes.is_empty() && pending_target.is_none() {
                                        ui.add_space(40.0);
                                        ui.vertical_centered(|ui| {
                                            ui.label(egui::RichText::new("DRAW YOUR AUTOMATION").font(font_ui_bold(fs + 1.5)).color(pal.yellow));
                                            ui.add_space(6.0);
                                            ui.label(egui::RichText::new("Create a lane, then click anywhere on the graph to place points,").font(font_ui(fs - 0.4)).color(pal.lgray));
                                            ui.label(egui::RichText::new("drag them in X/Y to shape curves, and right-click to delete.").font(font_ui(fs - 0.4)).color(pal.lgray));
                                            ui.add_space(10.0);
                                            if bevel_button(ui, "+ CREATE FIRST LANE", pal, true, Some(pal.black), Some(pal.lgreen), Vec2::new(180.0 * sc, (24.0 * sc).round()), fs - 0.4).clicked() {
                                                *act = Some(Action::RoutingNewLane);
                                            }
                                        });
                                        return;
                                    }

                                    let (sel_l_opt, ch_val, cur_param) = if let Some((tc, tp)) = pending_target {
                                        if let Some(found) = lanes
                                            .iter()
                                            .position(|l| l.channel as usize == tc && l.param == tp)
                                        {
                                            ctx.data_mut(|d| {
                                                d.remove_temp::<Option<(usize, AutomationParam)>>(target_id);
                                            });
                                            (Some(found), tc, tp)
                                        } else {
                                            (None, tc, tp)
                                        }
                                    } else {
                                        let li = state.lane.min(lanes.len() - 1);
                                        let l = &lanes[li];
                                        (Some(li), l.channel as usize, l.param)
                                    };
                                    let active_pts: &[AutomationPoint] = sel_l_opt
                                        .and_then(|li| lanes.get(li))
                                        .map(|l| l.points.as_slice())
                                        .unwrap_or(&[]);
                                    let sel_pt = state.point.min(active_pts.len().saturating_sub(1));

                                    // Compact channel stepper + parameter pills + ALL|PAT zoom toggle.
                                    let zoom_id = egui::Id::new(ROUTING_AUTO_ZOOM_PAT_ID);
                                    let zoom_pat = ctx
                                        .data(|d| d.get_temp::<bool>(zoom_id))
                                        .unwrap_or(false);
                                    let mut switch_target_req: Option<(usize, AutomationParam)> =
                                        None;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 3.0;
                                        if bevel_button(ui, "<", pal, false, Some(pal.white), None, Vec2::new(18.0 * sc, bh), fs - 1.0).clicked() {
                                            switch_target_req = Some(((ch_val + channels - 1) % channels, cur_param));
                                        }
                                        ui.label(
                                            egui::RichText::new(format!("CH{:02}", ch_val + 1))
                                                .font(font_mono(fs))
                                                .color(pal.yellow),
                                        );
                                        if bevel_button(ui, ">", pal, false, Some(pal.white), None, Vec2::new(18.0 * sc, bh), fs - 1.0).clicked() {
                                            switch_target_req = Some(((ch_val + 1) % channels, cur_param));
                                        }
                                        ui.add_space(6.0);
                                        for param in AutomationParam::ALL {
                                            let active = param == cur_param;
                                            let has_lane = lanes
                                                .iter()
                                                .any(|l| l.channel as usize == ch_val && l.param == param);
                                            let pc = param_color(param, pal);
                                            let resp = bevel_button(
                                                ui,
                                                param.label(),
                                                pal,
                                                active,
                                                Some(if active {
                                                    pal.black
                                                } else if has_lane {
                                                    pc
                                                } else {
                                                    mix(pc, pal.dgray, 0.5)
                                                }),
                                                active.then_some(pc),
                                                Vec2::new(46.0 * sc, bh),
                                                fs - 1.2,
                                            );
                                            if has_lane && !active {
                                                let dr = Rect::from_center_size(
                                                    Pos2::new(resp.rect.max.x - 4.5, resp.rect.min.y + 4.5),
                                                    Vec2::splat(3.5),
                                                );
                                                ui.painter().rect_filled(dr, 0.0, pc);
                                            }
                                            if resp.clicked() && !active {
                                                switch_target_req = Some((ch_val, param));
                                            }
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.spacing_mut().item_spacing.x = 2.0;
                                            if bevel_button(
                                                ui,
                                                "PAT",
                                                pal,
                                                zoom_pat,
                                                Some(if zoom_pat { pal.black } else { pal.lcyan }),
                                                zoom_pat.then_some(pal.lcyan),
                                                Vec2::new(34.0 * sc, bh),
                                                fs - 1.2,
                                            )
                                            .clicked()
                                            {
                                                ctx.data_mut(|d| d.insert_temp(zoom_id, true));
                                                dirty = true;
                                            }
                                            if bevel_button(
                                                ui,
                                                "ALL",
                                                pal,
                                                !zoom_pat,
                                                Some(if !zoom_pat { pal.black } else { pal.lgray }),
                                                (!zoom_pat).then_some(pal.yellow),
                                                Vec2::new(34.0 * sc, bh),
                                                fs - 1.2,
                                            )
                                            .clicked()
                                            {
                                                ctx.data_mut(|d| d.insert_temp(zoom_id, false));
                                                dirty = true;
                                            }
                                        });
                                    });
                                    if let Some((next_ch, next_param)) = switch_target_req {
                                        if let Some(idx) = lanes.iter().position(|l| {
                                            l.channel as usize == next_ch && l.param == next_param
                                        }) {
                                            ctx.data_mut(|d| {
                                                d.remove_temp::<Option<(usize, AutomationParam)>>(
                                                    target_id,
                                                );
                                            });
                                            *act = Some(Action::RoutingSelectLane(idx));
                                        } else {
                                            ctx.data_mut(|d| {
                                                d.insert_temp(
                                                    target_id,
                                                    Some((next_ch, next_param)),
                                                );
                                            });
                                            dirty = true;
                                        }
                                    }
                                    ui.add_space(6.0);

                                    dirty |= draw_interactive_automation_canvas(
                                        ctx,
                                        ui,
                                        app,
                                        eng,
                                        sel_l_opt,
                                        (ch_val, cur_param),
                                        (!active_pts.is_empty()).then_some(sel_pt),
                                        zoom_pat,
                                        (body_h - 86.0 * sc).max(200.0),
                                        pal,
                                        mono_fs,
                                    );

                                    // Target segment for one-click curve preset pills.
                                    let active_seg = if active_pts.len() >= 2 {
                                        let last_seg = sel_l_opt.and_then(|sel_l| {
                                            ctx.data(|d| {
                                                d.get_temp::<(usize, usize)>(egui::Id::new(
                                                    ROUTING_AUTO_LAST_SEG_ID,
                                                ))
                                            })
                                            .filter(|&(li, si)| li == sel_l && si + 1 < active_pts.len())
                                            .map(|(_, si)| si)
                                        });
                                        last_seg.unwrap_or_else(|| {
                                            if sel_pt + 1 < active_pts.len() {
                                                sel_pt
                                            } else {
                                                active_pts.len() - 2
                                            }
                                        })
                                    } else {
                                        0
                                    };
                                    let cur_curve = if active_pts.len() >= 2 {
                                        active_pts[active_seg].curve
                                    } else {
                                        0
                                    };

                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 3.0;
                                        if bevel_button(ui, &format!("+@{edit_row:03X}"), pal, false, Some(pal.white), None, Vec2::new(56.0 * sc, bh), fs - 1.2).clicked() {
                                            if sel_l_opt.is_some() {
                                                *act = Some(Action::RoutingAddPoint);
                                            } else {
                                                let before = eng.module.clone();
                                                let mut created = None;
                                                {
                                                    let arc = Arc::clone(&app.engine);
                                                    let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
                                                    if let Some(li) = ensure_auto_lane(&mut e.module, None, (ch_val, cur_param)) {
                                                        if let Some(l) = e.module.automation.get_mut(li) {
                                                            l.points.push(AutomationPoint {
                                                                row: edit_row,
                                                                value: 50,
                                                                curve: 0,
                                                            });
                                                            e.module.modified = true;
                                                            created = Some(li);
                                                        }
                                                    }
                                                }
                                                if let Some(li) = created {
                                                    ctx.data_mut(|d| {
                                                        d.remove_temp::<Option<(usize, AutomationParam)>>(target_id);
                                                    });
                                                    if let Some(crate::ui::app::Dialog::Routing(st)) = app.dialog.as_mut() {
                                                        st.lane = li;
                                                        st.point = 0;
                                                    }
                                                    app.record_module_undo_labeled(before, "add auto point");
                                                    dirty = true;
                                                }
                                            }
                                        }
                                        if bevel_button(ui, "DEL PT", pal, false, Some(if sel_l_opt.is_some() { pal.lgray } else { pal.dgray }), None, Vec2::new(48.0 * sc, bh), fs - 1.2).clicked() && sel_l_opt.is_some() {
                                            *act = Some(Action::RoutingDeletePoint);
                                        }
                                        if bevel_button(ui, "CLR", pal, false, Some(if sel_l_opt.is_some() { pal.lred } else { pal.dgray }), None, Vec2::new(34.0 * sc, bh), fs - 1.2).clicked() {
                                            if let Some(sel_l) = sel_l_opt {
                                                let before = eng.module.clone();
                                                {
                                                    let arc = Arc::clone(&app.engine);
                                                    let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
                                                    if let Some(l) = e.module.automation.get_mut(sel_l) {
                                                        l.points.clear();
                                                        e.module.modified = true;
                                                    }
                                                }
                                                app.record_module_undo_labeled(before, "clear automation lane");
                                                dirty = true;
                                            }
                                        }
                                        ui.add_space(4.0);
                                        for (lbl, preset_c) in [
                                            ("LIN", 0i8),
                                            ("EXP", -60i8),
                                            ("LOG", 60i8),
                                            ("HARD", -95i8),
                                        ] {
                                            let has_seg = active_pts.len() >= 2;
                                            let is_on = has_seg && cur_curve == preset_c;
                                            if bevel_button(
                                                ui,
                                                lbl,
                                                pal,
                                                is_on,
                                                Some(if is_on { pal.black } else if has_seg { pal.lcyan } else { pal.dgray }),
                                                is_on.then_some(pal.lcyan),
                                                Vec2::new(38.0 * sc, bh),
                                                fs - 1.3,
                                            )
                                            .clicked()
                                                && has_seg
                                                && cur_curve != preset_c
                                            {
                                                if let Some(sel_l) = sel_l_opt {
                                                    let before = eng.module.clone();
                                                    {
                                                        let arc = Arc::clone(&app.engine);
                                                        let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
                                                        if let Some(l) = e.module.automation.get_mut(sel_l) {
                                                            if let Some(pt) = l.points.get_mut(active_seg) {
                                                                pt.curve = preset_c;
                                                                e.module.modified = true;
                                                            }
                                                        }
                                                    }
                                                    app.record_module_undo_labeled(before, "curve preset");
                                                    dirty = true;
                                                }
                                            }
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.spacing_mut().item_spacing.x = 3.0;
                                            if bevel_button(ui, "REDO", pal, false, Some(pal.lgray), None, Vec2::new(40.0 * sc, bh), fs - 1.2).clicked() {
                                                *act = Some(Action::Redo);
                                            }
                                            if bevel_button(ui, "UNDO", pal, false, Some(pal.lcyan), None, Vec2::new(40.0 * sc, bh), fs - 1.2).clicked() {
                                                *act = Some(Action::Undo);
                                            }
                                        });
                                    });
                                });
                            });
                    });
                }

                // ── TAB 4: MACROS — 4×2 Performance Knob Console ───────────────
                _ => {
                    let sel = state.macro_idx.min(MAX_MACROS - 1);
                    let macro_drag_id = egui::Id::new("lt_rt_macro_drag");
                    let cols = 4usize;
                    let card_w =
                        ((ui.available_width() - (cols - 1) as f32 * 8.0) / cols as f32).floor();
                    let k_r = (24.0 * sc).clamp(18.0, 28.0);
                    let colors = [
                        pal.lcyan,
                        pal.lgreen,
                        pal.yellow,
                        pal.lmagenta,
                        pal.lblue,
                        mapped(app.theme, 0xFF8833),
                        pal.lcyan,
                        pal.lgreen,
                    ];

                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        for row in 0..2 {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                for col in 0..cols {
                                    let i = row * cols + col;
                                    if i >= MAX_MACROS {
                                        break;
                                    }
                                    let mac = eng.module.macros[i];
                                    let active = i == sel;
                                    let armed = app.midi_learn == Some(MidiTarget::Macro(i as u8));
                                    let accent = colors[i % colors.len()];
                                    let map_txt = macro_mapping_label(&eng.module, i);

                                    let inner_w = (card_w - 16.0).max(100.0);
                                    let arrow_w = (16.0 * sc).round();
                                    let field_w = (inner_w - arrow_w * 2.0 - 4.0).max(60.0);

                                    egui::Frame::none()
                                        .fill(if active {
                                            mix(pal.scope_bg, pal.select_bg, 0.55)
                                        } else {
                                            pal.scope_bg
                                        })
                                        .stroke(Stroke::new(
                                            if active || armed { 1.4_f32 } else { 1.0_f32 },
                                            if armed {
                                                pal.yellow
                                            } else if active {
                                                accent
                                            } else {
                                                pal.panel_line
                                            },
                                        ))
                                        .inner_margin(egui::Margin::symmetric(8.0, 8.0))
                                        .show(ui, |ui| {
                                            ui.set_width(inner_w);
                                            ui.set_max_width(inner_w);
                                            ui.vertical_centered(|ui| {
                                                let ev = rotary_knob_ex(
                                                    ui,
                                                    ("rt_mac_k", i),
                                                    &format!("MACRO {}", i + 1),
                                                    &format!("{}%", mac.value),
                                                    mac.value as i32,
                                                    0,
                                                    100,
                                                    if armed { pal.yellow } else { accent },
                                                    k_r,
                                                    pal,
                                                    sc * 0.90,
                                                    Some(0),
                                                    active,
                                                );
                                                if ev.clicked || ev.drag_started {
                                                    *act = Some(Action::RoutingSelectMacro(i));
                                                }
                                                if ev.drag_started {
                                                    drag_begin(ctx, macro_drag_id, "macro knob", &eng.module);
                                                }
                                                if let Some(nv) = ev.value {
                                                    if nv as u8 != mac.value {
                                                        let val_u8 = nv.clamp(0, 100) as u8;
                                                        let before_wheel = (ev.wheel_changed && !ev.drag_started && !ev.drag_stopped).then(|| eng.module.clone());
                                                        {
                                                            let arc = Arc::clone(&app.engine);
                                                            let mut e = arc.lock().unwrap_or_else(|p| p.into_inner());
                                                            e.module.set_macro_value(i, val_u8);
                                                            e.module.modified = true;
                                                        }
                                                        if mac.target.kind
                                                            == crate::model::MacroTargetKind::ChannelFilter
                                                        {
                                                            app.record_live_automation(
                                                                mac.target.index as usize,
                                                                AutomationParam::Filter,
                                                                val_u8,
                                                            );
                                                        }
                                                        if let Some(b) = before_wheel {
                                                            app.record_module_undo_labeled(b, "macro knob");
                                                        } else {
                                                            drag_mark_changed(ctx, macro_drag_id);
                                                        }
                                                        dirty = true;
                                                    }
                                                }
                                                if ev.drag_stopped {
                                                    dirty |= drag_end(ctx, macro_drag_id, app);
                                                }

                                                ui.add_space(4.0);
                                                // Kind selector.
                                                ui.allocate_ui(Vec2::new(inner_w, (16.0 * sc).round()), |ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 2.0;
                                                        if bevel_button(ui, "<", pal, false, Some(pal.white), None, Vec2::new(arrow_w, (16.0 * sc).round()), fs - 1.2).clicked() {
                                                            *act = Some(Action::RoutingStepMacro(i, 1, -1));
                                                        }
                                                        let (kr, _) = ui.allocate_exact_size(Vec2::new(field_w, (16.0 * sc).round()), Sense::hover());
                                                        let kp = ui.painter();
                                                        kp.rect_filled(kr, 0.0, pal.black);
                                                        kp.rect_stroke(kr, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
                                                        kp.with_clip_rect(kr.shrink(2.0)).text(
                                                            kr.center(),
                                                            Align2::CENTER_CENTER,
                                                            mac.target.kind.label(),
                                                            font_mono((mono_fs - 1.0).max(7.5)),
                                                            pal.white,
                                                        );
                                                        if bevel_button(ui, ">", pal, false, Some(pal.white), None, Vec2::new(arrow_w, (16.0 * sc).round()), fs - 1.2).clicked() {
                                                            *act = Some(Action::RoutingStepMacro(i, 1, 1));
                                                        }
                                                    });
                                                });
                                                // Target selector.
                                                let idx_en = mac.target.kind.target_count() > 1;
                                                ui.allocate_ui(Vec2::new(inner_w, (16.0 * sc).round()), |ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 2.0;
                                                        if bevel_button(ui, "<", pal, false, Some(if idx_en { pal.white } else { pal.dgray }), None, Vec2::new(arrow_w, (16.0 * sc).round()), fs - 1.2).clicked() && idx_en {
                                                            *act = Some(Action::RoutingStepMacro(i, 2, -1));
                                                        }
                                                        let (tr, _) = ui.allocate_exact_size(Vec2::new(field_w, (16.0 * sc).round()), Sense::hover());
                                                        let tp = ui.painter();
                                                        tp.rect_filled(tr, 0.0, pal.black);
                                                        tp.rect_stroke(tr, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
                                                        tp.with_clip_rect(tr.shrink(2.0)).text(
                                                            tr.center(),
                                                            Align2::CENTER_CENTER,
                                                            mac.target.label(),
                                                            font_mono((mono_fs - 1.1).max(7.2)),
                                                            if idx_en { accent } else { pal.dgray },
                                                        );
                                                        if bevel_button(ui, ">", pal, false, Some(if idx_en { pal.white } else { pal.dgray }), None, Vec2::new(arrow_w, (16.0 * sc).round()), fs - 1.2).clicked() && idx_en {
                                                            *act = Some(Action::RoutingStepMacro(i, 2, 1));
                                                        }
                                                    });
                                                });
                                                ui.add_space(4.0);
                                                // MIDI Learn button + clear.
                                                let midi_btn_w = if !map_txt.is_empty() {
                                                    (inner_w - 21.0 * sc).max(60.0)
                                                } else {
                                                    inner_w
                                                };
                                                ui.allocate_ui(Vec2::new(inner_w, (16.0 * sc).round()), |ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 3.0;
                                                        let lbl = if armed {
                                                            "MOVE CC...".to_string()
                                                        } else if !map_txt.is_empty() {
                                                            map_txt.clone()
                                                        } else {
                                                            "MIDI LEARN".to_string()
                                                        };
                                                        if bevel_button(
                                                            ui,
                                                            &lbl,
                                                            pal,
                                                            armed,
                                                            Some(if armed { pal.black } else if !map_txt.is_empty() { pal.lcyan } else { pal.lgray }),
                                                            armed.then_some(pal.yellow),
                                                            Vec2::new(midi_btn_w, (16.0 * sc).round()),
                                                            fs - 1.5,
                                                        )
                                                        .clicked()
                                                        {
                                                            app.routing_select_macro(i);
                                                            app.routing_arm_macro_learn();
                                                            dirty = true;
                                                        }
                                                        if !map_txt.is_empty()
                                                            && bevel_button(
                                                                ui,
                                                                "X",
                                                                pal,
                                                                false,
                                                                Some(pal.lred),
                                                                None,
                                                                Vec2::new(18.0 * sc, (16.0 * sc).round()),
                                                                fs - 1.4,
                                                            )
                                                            .clicked()
                                                        {
                                                            app.routing_select_macro(i);
                                                            app.routing_clear_macro_midi();
                                                            dirty = true;
                                                        }
                                                    });
                                                });
                                            });
                                        });
                                }
                            });
                        }
                    });
                }
            }

            // Footer.
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let hint = match state.tab {
                    0 => "Drag knobs or scroll wheel · Double-click knob to reset · Click DLY A / REV B node to open bus",
                    1 => "Drag knobs live · Click any incoming channel chip to jump straight to that channel",
                    2 => "Click: add · Ctrl+Drag empty area: approximate curve · Drag line: bend · R-click: del",
                    _ => "Twist knobs live · Double-click to zero · Click MIDI LEARN to bind a CC controller",
                };
                ui.label(
                    egui::RichText::new(hint)
                        .font(font_ui(fs - 1.1))
                        .color(mix(pal.lblue, pal.lgray, 0.38)),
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
            }
        },
    );

    if let Some(target) = jump_target {
        match target {
            FlowJump::Bus(bus) => {
                app.routing_select_bus(bus);
                app.routing_tab(1);
            }
            FlowJump::Channel(ch) => {
                app.routing_select_channel(ch);
            }
        }
        dirty = true;
    }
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
