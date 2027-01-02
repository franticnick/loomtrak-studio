//! Shared two-row channel header widget (CHxx + voice badge + live scope;
//! `M`/`S`, inline pan bar, `RT` + FX dots, volume hairline) and the compact
//! channel popovers it opens. Used by both the Pattern Editor and the Song
//! Arranger so both screens render the exact same header code.

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::engine::{Engine, VisTap, MAX_CHANNEL_VOLUME};
use crate::model::{AutomationParam, Cell, LaneRef, Module, Pattern, DUCK_OFF};
use crate::synth::SoundModel;
use crate::ui::app::{Action, App};
use crate::ui::fx_assist;
use crate::ui::shared::{pattern_channel_grid_badge, set_routing_knob_value};

use crate::ui_gpu::theme::{
    classic_group_accent, font_mono, font_ui, font_ui_bold, mapped, mix, Palette,
};
use crate::ui_gpu::widgets::{
    bevel_button, draw_mini_scope, draw_sid_wave_icon, popup_backdrop, popup_menu,
    scroll_wheel_steps,
};

const HIT_LAMP_FADE_SECS: f64 = 0.16;

#[derive(Clone, Copy)]
struct HitLampState {
    last_serial: u32,
    last_hit_time: f64,
}

/// Pure visual mapping for the Sample/Kit hit lamp: returns `(fill, outline)`.
/// `decay` is 1.0 right at a note trigger fading linearly to 0.0 after ~160 ms.
/// Normal channels draw a solid square; solo-silenced channels draw `pal.scope_bg`
/// fill with a pulsing outline (`Some`).
fn hit_lamp_style(
    level: f32,
    decay: f32,
    solo_silenced: bool,
    pal: &Palette,
) -> (Color32, Option<Color32>) {
    let level = level.clamp(0.0, 1.0);
    let decay = decay.clamp(0.0, 1.0);
    let strength = (decay * (0.45 + 0.55 * level)).clamp(0.0, 1.0);
    if solo_silenced {
        let dim_outline = mix(pal.panel_line_dim, pal.lgray, 0.35);
        (pal.scope_bg, Some(mix(dim_outline, pal.yellow, strength)))
    } else {
        let base = mix(pal.panel_line_dim, pal.scope_bg, 0.45);
        (mix(base, pal.yellow, strength), None)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VoiceKind {
    Acid(usize),
    Sid(usize),
    Sample,
}

/// Detect the primary synth voice (LOOM3 / SID) on channel `ch` for channel-header
/// personality and the contextual 1-row live synth tweak strip.
pub(crate) fn channel_voice_kind(module: &Module, pat: Option<&Pattern>, ch: usize) -> VoiceKind {
    let inspect_ins = |ins_idx: usize| -> Option<VoiceKind> {
        let ins = module.instruments.get(ins_idx)?;
        if ins.samples.iter().any(|s| {
            s.generator
                .as_deref()
                .is_some_and(|g| g.model == SoundModel::Acid)
        }) {
            return Some(VoiceKind::Acid(ins_idx));
        }
        if ins.sid.is_some()
            || ins.samples.iter().any(|s| {
                s.generator
                    .as_deref()
                    .is_some_and(|g| g.model == SoundModel::Sid)
            })
        {
            return Some(VoiceKind::Sid(ins_idx));
        }
        None
    };

    if let Some(p) = pat {
        for r in 0..p.rows {
            let cell = p.get(r, ch, module.channels);
            if cell.instrument > 0 {
                if let Some(v) = inspect_ins((cell.instrument - 1) as usize) {
                    return v;
                }
            }
        }
    }
    for grid in &module.grids {
        if ch >= grid.base_channel && ch < grid.base_channel + grid.columns.len() {
            let col = ch - grid.base_channel;
            if let Some(&ins_num) = grid.columns.get(col) {
                if ins_num > 0 {
                    if let Some(v) = inspect_ins((ins_num - 1) as usize) {
                        return v;
                    }
                }
            }
        }
    }
    VoiceKind::Sample
}

pub(crate) const CHAR_OFFS: [f32; 10] = [0.0, 1.0, 2.0, 3.25, 4.25, 5.5, 6.5, 7.75, 8.75, 9.75];

pub(crate) fn draw_quick_mix_popover(
    ctx: &egui::Context,
    app: &mut App,
    eng: &Engine,
    mut pop: QuickMixPopover,
    pal: &Palette,
    sc: f32,
    fs: f32,
) -> bool {
    let mut dirty = false;
    let mut close = false;
    let mut open_routing = false;

    let dismissed = if pop.just_opened {
        pop.just_opened = false;
        let _ = popup_backdrop(ctx, "lt_pat_qmix_backdrop");
        false
    } else {
        popup_backdrop(ctx, "lt_pat_qmix_backdrop")
    };
    let (esc, enter) = ctx.input(|i| {
        (
            i.key_pressed(egui::Key::Escape),
            i.key_pressed(egui::Key::Enter),
        )
    });
    if esc || enter || dismissed {
        close = true;
    } else {
        let ch = pop.ch;
        let module = &eng.module;
        let ch_count = module.channels.max(1);
        let cur_vol = eng.channel_volume_at(ch).min(MAX_CHANNEL_VOLUME);
        let cur_pan = eng.channel_pan_at(ch);
        let pan_lbl = if cur_pan == 128 {
            "C".to_string()
        } else if cur_pan < 128 {
            format!("L{}", 128 - cur_pan)
        } else {
            format!("R{}", cur_pan - 128)
        };
        let cur_send_a = module.channel_send_a[ch].min(100);
        let cur_send_b = module.channel_send_b[ch].min(100);
        let cur_lpf = module.channel_filter[ch].min(100);
        let cur_hpf = module.channel_hpf[ch].min(100);
        let cur_drv = module.channel_drive[ch].min(100);
        let eq = (
            module.channel_eq_low[ch],
            module.channel_eq_mid[ch],
            module.channel_eq_high[ch],
        );
        let duck_src = module
            .channel_duck
            .get(ch)
            .map(|d| d.source)
            .unwrap_or(DUCK_OFF);
        let duck_lbl = if duck_src == DUCK_OFF || duck_src >= ch_count {
            "OFF".to_string()
        } else {
            format!("CH{:02}", duck_src + 1)
        };

        let title = format!("CH{:02} MIX & ROUTING", ch + 1);
        let w = (242.0 * sc).round();
        let est_h = (324.0 * sc).round();
        let pos = popover_pos(pop.anchor, w, est_h, ctx.viewport_rect());
        let bh = (17.0 * sc).round();

        let mut next_vol: Option<u8> = None;
        let mut next_pan: Option<u8> = None;
        let mut next_send_a: Option<u8> = None;
        let mut next_send_b: Option<u8> = None;
        let mut next_lpf: Option<u8> = None;
        let mut next_hpf: Option<u8> = None;
        let mut next_drv: Option<u8> = None;
        let mut open_auto: Option<AutomationParam> = None;

        let auto_btn = |ui: &mut egui::Ui,
                        param: AutomationParam,
                        has_lane: bool,
                        pal: &Palette,
                        sc: f32,
                        fs: f32|
         -> bool {
            let pcol = crate::ui_gpu::dialogs::routing::param_color(param, pal);
            let r = bevel_button(
                ui,
                "A",
                pal,
                has_lane,
                Some(if has_lane { pal.black } else { pcol }),
                has_lane.then_some(pcol),
                Vec2::new(16.0 * sc, (14.0 * sc).round()),
                (fs - 1.8).max(7.0),
            );
            r.clicked()
        };

        popup_menu(
            ctx,
            "lt_pat_qmix_menu",
            pos,
            w,
            &title,
            Some(&pan_lbl),
            pal,
            sc,
            |ui| {
                let has_lane = |param: AutomationParam| {
                    module
                        .automation
                        .iter()
                        .any(|l| l.channel == ch && l.param == param)
                };
                ui.add_space(3.0);
                if let Some(nv) = draw_popover_slider(
                    ui,
                    pal,
                    sc,
                    fs,
                    bh,
                    pal.lgreen,
                    "Volume",
                    &format!("{cur_vol}%"),
                    cur_vol,
                    MAX_CHANNEL_VOLUME,
                    5,
                    "lt_pat_qmix_vol",
                ) {
                    next_vol = Some(nv);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (pv, lbl) in [(0u8, "0"), (50, "50%"), (100, "100%"), (150, "150%")] {
                        if bevel_button(
                            ui,
                            lbl,
                            pal,
                            cur_vol == pv,
                            Some(pal.lgray),
                            None,
                            Vec2::new(40.0 * sc, (14.0 * sc).round()),
                            fs - 1.6,
                        )
                        .clicked()
                        {
                            next_vol = Some(pv);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if auto_btn(
                            ui,
                            AutomationParam::Volume,
                            has_lane(AutomationParam::Volume),
                            pal,
                            sc,
                            fs,
                        ) {
                            open_auto = Some(AutomationParam::Volume);
                        }
                    });
                });
                ui.add_space(3.0);
                if let Some(np) = draw_popover_slider(
                    ui,
                    pal,
                    sc,
                    fs,
                    bh,
                    pal.lcyan,
                    "Pan",
                    &pan_lbl,
                    cur_pan,
                    255,
                    8,
                    "lt_pat_qmix_pan",
                ) {
                    next_pan = Some(np);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (pp, lbl) in [
                        (0u8, "L"),
                        (64, "L50"),
                        (128, "C"),
                        (192, "R50"),
                        (255, "R"),
                    ] {
                        if bevel_button(
                            ui,
                            lbl,
                            pal,
                            cur_pan == pp,
                            Some(pal.lgray),
                            None,
                            Vec2::new(34.0 * sc, (14.0 * sc).round()),
                            fs - 1.6,
                        )
                        .clicked()
                        {
                            next_pan = Some(pp);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if auto_btn(
                            ui,
                            AutomationParam::Pan,
                            has_lane(AutomationParam::Pan),
                            pal,
                            sc,
                            fs,
                        ) {
                            open_auto = Some(AutomationParam::Pan);
                        }
                    });
                });
                ui.add_space(4.0);
                if let Some(v) = draw_popover_slider(
                    ui,
                    pal,
                    sc,
                    fs,
                    bh,
                    pal.lcyan,
                    "Delay Send",
                    &format!("{cur_send_a}%"),
                    cur_send_a,
                    100,
                    5,
                    "lt_pat_qmix_sa",
                ) {
                    next_send_a = Some(v);
                }
                if let Some(v) = draw_popover_slider(
                    ui,
                    pal,
                    sc,
                    fs,
                    bh,
                    pal.lblue,
                    "Reverb Send",
                    &format!("{cur_send_b}%"),
                    cur_send_b,
                    100,
                    5,
                    "lt_pat_qmix_sb",
                ) {
                    next_send_b = Some(v);
                }
                let lpf_txt = if cur_lpf >= 100 {
                    "OPEN".to_string()
                } else {
                    format!("{cur_lpf}%")
                };
                ui.horizontal(|ui| {
                    let has_lpf = has_lane(AutomationParam::Filter);
                    ui.vertical(|ui| {
                        ui.set_width((w - 34.0 * sc).max(120.0));
                        if let Some(v) = draw_popover_slider(
                            ui,
                            pal,
                            sc,
                            fs,
                            bh,
                            pal.lgreen,
                            "LPF Cutoff",
                            &lpf_txt,
                            cur_lpf,
                            100,
                            5,
                            "lt_pat_qmix_lpf",
                        ) {
                            next_lpf = Some(v);
                        }
                    });
                    if auto_btn(ui, AutomationParam::Filter, has_lpf, pal, sc, fs) {
                        open_auto = Some(AutomationParam::Filter);
                    }
                });
                let hpf_txt = if cur_hpf == 0 {
                    "OFF".to_string()
                } else {
                    format!("{cur_hpf}%")
                };
                ui.horizontal(|ui| {
                    let has_hpf = has_lane(AutomationParam::Hpf);
                    ui.vertical(|ui| {
                        ui.set_width((w - 34.0 * sc).max(120.0));
                        if let Some(v) = draw_popover_slider(
                            ui,
                            pal,
                            sc,
                            fs,
                            bh,
                            pal.lgreen,
                            "HPF Cutoff",
                            &hpf_txt,
                            cur_hpf,
                            100,
                            5,
                            "lt_pat_qmix_hpf",
                        ) {
                            next_hpf = Some(v);
                        }
                    });
                    if auto_btn(ui, AutomationParam::Hpf, has_hpf, pal, sc, fs) {
                        open_auto = Some(AutomationParam::Hpf);
                    }
                });
                let drv_txt = if cur_drv == 0 {
                    "OFF".to_string()
                } else {
                    format!("{cur_drv}%")
                };
                if let Some(v) = draw_popover_slider(
                    ui,
                    pal,
                    sc,
                    fs,
                    bh,
                    mapped(app.theme, 0xFF8833),
                    "Drive",
                    &drv_txt,
                    cur_drv,
                    100,
                    5,
                    "lt_pat_qmix_drv",
                ) {
                    next_drv = Some(v);
                }
                ui.add_space(3.0);
                ui.label(
                    egui::RichText::new(format!(
                        "EQ  {:+} / {:+} / {:+} dB   DUCK  {}",
                        eq.0, eq.1, eq.2, duck_lbl
                    ))
                    .font(font_mono((fs - 1.5).max(8.0)))
                    .color(pal.lgray),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if bevel_button(
                        ui,
                        "ROUTING...",
                        pal,
                        false,
                        Some(pal.yellow),
                        None,
                        Vec2::new(78.0 * sc, bh),
                        fs - 1.0,
                    )
                    .clicked()
                    {
                        open_routing = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if bevel_button(
                            ui,
                            "OK",
                            pal,
                            true,
                            Some(pal.yellow),
                            Some(mix(pal.scope_bg, pal.lcyan, 0.16)),
                            Vec2::new(38.0 * sc, bh),
                            fs - 1.0,
                        )
                        .clicked()
                        {
                            close = true;
                        }
                    });
                });
            },
        );

        if let Some(nv) = next_vol {
            app.set_channel_mix_volume(ch, nv);
            let norm = ((nv.min(MAX_CHANNEL_VOLUME) as f32 / MAX_CHANNEL_VOLUME as f32) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8;
            app.record_live_automation(ch, AutomationParam::Volume, norm);
            dirty = true;
        }
        if let Some(np) = next_pan {
            app.set_channel_mix_pan(ch, np);
            let norm = ((np as f32 / 255.0) * 100.0).round().clamp(0.0, 100.0) as u8;
            app.record_live_automation(ch, AutomationParam::Pan, norm);
            dirty = true;
        }
        if next_send_a.is_some()
            || next_send_b.is_some()
            || next_lpf.is_some()
            || next_hpf.is_some()
            || next_drv.is_some()
        {
            {
                let mut e = app.lock();
                let mut changed = false;
                if let Some(v) = next_send_a {
                    changed |= set_routing_knob_value(&mut e.module, ch_count, ch, 0, v as i32);
                }
                if let Some(v) = next_send_b {
                    changed |= set_routing_knob_value(&mut e.module, ch_count, ch, 1, v as i32);
                }
                if let Some(v) = next_lpf {
                    changed |= set_routing_knob_value(&mut e.module, ch_count, ch, 2, v as i32);
                }
                if let Some(v) = next_hpf {
                    let v = v.min(100);
                    if e.module.channel_hpf[ch] != v {
                        e.module.channel_hpf[ch] = v;
                        changed = true;
                    }
                }
                if let Some(v) = next_drv {
                    let v = v.min(100);
                    if e.module.channel_drive[ch] != v {
                        e.module.channel_drive[ch] = v;
                        changed = true;
                    }
                }
                if changed {
                    e.module.modified = true;
                    dirty = true;
                }
            }
            if let Some(v) = next_lpf {
                app.record_live_automation(ch, AutomationParam::Filter, v.min(100));
            }
            if let Some(v) = next_hpf {
                app.record_live_automation(ch, AutomationParam::Hpf, v.min(100));
            }
        }
        if let Some(param) = open_auto {
            clear_cell_popover(ctx);
            app.open_automation_lane(ch, param);
            return true;
        }
    }

    if open_routing {
        clear_cell_popover(ctx);
        app.open_routing_for_channel(pop.ch);
        dirty = true;
    } else if close {
        clear_cell_popover(ctx);
        dirty = true;
    } else {
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique(FX_VALUE_POPOVER_ID),
                CellPopover::QuickMix(pop),
            );
            d.insert_temp(egui::Id::unique(FX_VALUE_POPOVER_OPEN_ID), true);
        });
    }
    dirty
}

fn format_channel_pan(pan: u8) -> String {
    if pan == 128 {
        "C".to_string()
    } else if pan < 128 {
        format!("L{}", 128 - pan)
    } else {
        format!("R{}", pan - 128)
    }
}

fn format_channel_mix_summary(eng: &Engine, module: &Module, ch: usize) -> String {
    let ch_count = module.channels.max(1);
    let mut parts = vec![
        format!("CH{:02}", ch + 1),
        format!("Vol {}%", eng.channel_volume_at(ch).min(MAX_CHANNEL_VOLUME)),
        format!("Pan {}", format_channel_pan(eng.channel_pan_at(ch))),
    ];
    if module.channel_send_a[ch] > 0 {
        parts.push(format!("Dly {}%", module.channel_send_a[ch]));
    }
    if module.channel_send_b[ch] > 0 {
        parts.push(format!("Rev {}%", module.channel_send_b[ch]));
    }
    if module.channel_filter[ch] < 100 {
        parts.push(format!("LPF {}%", module.channel_filter[ch]));
    }
    if module.channel_hpf[ch] > 0 {
        parts.push(format!("HPF {}%", module.channel_hpf[ch]));
    }
    if module.channel_eq_low[ch] != 0
        || module.channel_eq_mid[ch] != 0
        || module.channel_eq_high[ch] != 0
    {
        parts.push(format!(
            "EQ {:+}/{:+}/{:+}",
            module.channel_eq_low[ch], module.channel_eq_mid[ch], module.channel_eq_high[ch]
        ));
    }
    if module.channel_drive[ch] > 0 {
        parts.push(format!("Drv {}%", module.channel_drive[ch]));
    }
    if let Some(d) = module.channel_duck.get(ch) {
        if d.source != DUCK_OFF && d.source < ch_count {
            parts.push(format!("Duck<-CH{:02}", d.source + 1));
        }
    }
    parts.join(" · ")
}

/// Map an effect number/parameter to its theme-mapped FX Assist category color.
pub(crate) fn effect_category_color(
    effect: u8,
    param: u8,
    pal: &Palette,
    theme: crate::ui::theme::Theme,
) -> Color32 {
    fx_assist::find_def_for(effect, param)
        .and_then(|idx| fx_assist::defs().get(idx))
        .map(|def| mapped(theme, fx_assist::category_color(def.category)))
        .unwrap_or(pal.lmagenta)
}

pub(crate) const FX_VALUE_POPOVER_ID: &str = "lt_pat_fx_value_popover";
pub(crate) const FX_VALUE_POPOVER_OPEN_ID: &str = "lt_pat_fx_value_popover_open";
pub(crate) const MIX_ROW_COLLAPSED_ID: &str = "lt_pat_mix_row_collapsed";

#[derive(Clone, Debug)]
pub(crate) enum CellPopover {
    FxValue(FxValuePopover),
    Volume(VolumePopover),
    QuickMix(QuickMixPopover),
}

#[derive(Clone, Debug)]
pub(crate) struct QuickMixPopover {
    pub(crate) ch: usize,
    pub(crate) just_opened: bool,
    pub(crate) anchor: Rect,
}

#[derive(Clone, Debug)]
pub(crate) struct FxValuePopover {
    pub(crate) pat_idx: usize,
    pub(crate) row: usize,
    pub(crate) ch: usize,
    pub(crate) effect: u8,
    pub(crate) def_index: Option<usize>,
    pub(crate) orig_param: u8,
    pub(crate) orig_modified: bool,
    pub(crate) param: u8,
    pub(crate) undo_pushed: bool,
    pub(crate) just_opened: bool,
    pub(crate) anchor: Rect,
}

#[derive(Clone, Debug)]
pub(crate) struct VolumePopover {
    pub(crate) pat_idx: usize,
    pub(crate) row: usize,
    pub(crate) ch: usize,
    pub(crate) orig_volume: u8,
    pub(crate) orig_modified: bool,
    pub(crate) volume: u8,
    pub(crate) undo_pushed: bool,
    pub(crate) just_opened: bool,
    pub(crate) anchor: Rect,
}

fn write_fx_param(app: &mut App, pop: &mut FxValuePopover, new_param: u8) -> bool {
    if new_param == pop.param {
        return false;
    }
    let before = if !pop.undo_pushed {
        let eng = app.lock();
        let Some(pat) = eng.module.patterns.get(pop.pat_idx) else {
            return false;
        };
        if pat.rows <= pop.row || eng.module.channels <= pop.ch {
            return false;
        }
        let cell = pat.get(pop.row, pop.ch, eng.module.channels);
        if cell.effect != pop.effect {
            return false;
        }
        Some(pat.clone())
    } else {
        None
    };
    if let Some(pat) = before {
        app.push_undo_labeled(pop.pat_idx, &pat, "FX Value");
        pop.undo_pushed = true;
    }
    let mut eng = app.lock();
    let channels = eng.module.channels;
    let Some(pat) = eng.module.patterns.get_mut(pop.pat_idx) else {
        return false;
    };
    let Some(cell) = pat.get_mut(pop.row, pop.ch, channels) else {
        return false;
    };
    if cell.effect != pop.effect {
        return false;
    }
    cell.param = new_param;
    eng.module.modified = true;
    pop.param = new_param;
    true
}

fn restore_fx_param(app: &mut App, pop: &FxValuePopover) {
    if pop.param == pop.orig_param {
        return;
    }
    let mut eng = app.lock();
    let channels = eng.module.channels;
    if let Some(pat) = eng.module.patterns.get_mut(pop.pat_idx) {
        if let Some(cell) = pat.get_mut(pop.row, pop.ch, channels) {
            if cell.effect == pop.effect {
                cell.param = pop.orig_param;
                eng.module.modified = pop.orig_modified;
            }
        }
    }
}

fn write_cell_volume(app: &mut App, pop: &mut VolumePopover, new_vol: u8) -> bool {
    if new_vol == pop.volume {
        return false;
    }
    let before = if !pop.undo_pushed {
        let eng = app.lock();
        let Some(pat) = eng.module.patterns.get(pop.pat_idx) else {
            return false;
        };
        if pat.rows <= pop.row || eng.module.channels <= pop.ch {
            return false;
        }
        Some(pat.clone())
    } else {
        None
    };
    if let Some(pat) = before {
        app.push_undo_labeled(pop.pat_idx, &pat, "Volume");
        pop.undo_pushed = true;
    }
    let mut eng = app.lock();
    let channels = eng.module.channels;
    let Some(pat) = eng.module.patterns.get_mut(pop.pat_idx) else {
        return false;
    };
    let Some(cell) = pat.get_mut(pop.row, pop.ch, channels) else {
        return false;
    };
    cell.volume = new_vol;
    eng.module.modified = true;
    pop.volume = new_vol;
    true
}

fn restore_cell_volume(app: &mut App, pop: &VolumePopover) {
    if pop.volume == pop.orig_volume {
        return;
    }
    let mut eng = app.lock();
    let channels = eng.module.channels;
    if let Some(pat) = eng.module.patterns.get_mut(pop.pat_idx) {
        if let Some(cell) = pat.get_mut(pop.row, pop.ch, channels) {
            cell.volume = pop.orig_volume;
            eng.module.modified = pop.orig_modified;
        }
    }
}

fn volume_cell_code(volume: u8) -> String {
    let tmp = Cell {
        volume,
        ..Cell::default()
    };
    tmp.volume_label().iter().collect()
}

fn volume_fx_title(volume: u8) -> &'static str {
    match volume {
        0x60..=0x6F => "VOL SLIDE DOWN",
        0x70..=0x7F => "VOL SLIDE UP",
        0x80..=0x8F => "FINE VOL DOWN",
        0x90..=0x9F => "FINE VOL UP",
        0xA0..=0xAF => "VIBRATO SPEED",
        0xB0..=0xBF => "VIBRATO DEPTH",
        0xC0..=0xCF => "SET PAN",
        0xD0..=0xDF => "PAN SLIDE LEFT",
        0xE0..=0xEF => "PAN SLIDE RIGHT",
        0xF0..=0xFF => "TONE PORTA",
        _ => "VOLUME",
    }
}

pub(crate) fn clear_cell_popover(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<CellPopover>(egui::Id::unique(FX_VALUE_POPOVER_ID));
        d.remove::<bool>(egui::Id::unique(FX_VALUE_POPOVER_OPEN_ID));
    });
}

fn popover_pos(anchor: Rect, w: f32, est_h: f32, win: Rect) -> Pos2 {
    let x = (anchor.center().x - w * 0.5)
        .clamp(win.min.x + 8.0, (win.max.x - w - 8.0).max(win.min.x + 8.0));
    let y = if anchor.max.y + 4.0 + est_h <= win.max.y - 6.0 {
        anchor.max.y + 4.0
    } else {
        (anchor.min.y - est_h - 4.0).max(win.min.y + 8.0)
    };
    Pos2::new(x, y)
}

#[allow(clippy::too_many_arguments)]
fn draw_popover_slider(
    ui: &mut egui::Ui,
    pal: &Palette,
    sc: f32,
    fs: f32,
    bh: f32,
    border_col: Color32,
    label: &str,
    vtxt: &str,
    val: u8,
    max_v: u8,
    step: i32,
    wheel_id: &str,
) -> Option<u8> {
    let max_v = max_v.max(1);
    let step = step.max(1);
    let mut next_val: Option<u8> = None;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .font(font_ui_bold(fs - 0.8))
                .color(pal.lblue),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(vtxt)
                    .font(font_mono(fs - 0.6))
                    .color(pal.white),
            );
        });
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        if bevel_button(
            ui,
            "-",
            pal,
            false,
            None,
            None,
            Vec2::new(22.0 * sc, bh - 2.0),
            fs - 0.6,
        )
        .clicked()
        {
            next_val = Some((val as i32 - step).clamp(0, max_v as i32) as u8);
        }
        let sl_w = (ui.available_width() - 25.0 * sc).max(60.0);
        let (sr, s_resp) = ui.allocate_exact_size(
            Vec2::new(sl_w, (14.0 * sc).round()),
            Sense::click_and_drag(),
        );
        let sp = ui.painter();
        sp.rect_filled(sr, 0.0, pal.scope_bg);
        sp.rect_stroke(
            sr,
            0.0,
            Stroke::new(1.0_f32, border_col),
            egui::StrokeKind::Inside,
        );
        for k in 1..4 {
            let gx = sr.min.x + sr.width() * (k as f32 / 4.0);
            sp.line_segment(
                [Pos2::new(gx, sr.max.y - 3.0), Pos2::new(gx, sr.max.y - 1.0)],
                Stroke::new(1.0_f32, pal.panel_line_dim),
            );
        }
        let frac = (val as f32 / max_v as f32).clamp(0.0, 1.0);
        let fill_w = (frac * (sr.width() - 2.0)).round();
        if fill_w > 0.0 {
            sp.rect_filled(
                Rect::from_min_size(
                    Pos2::new(sr.min.x + 1.0, sr.min.y + 1.0),
                    Vec2::new(fill_w, sr.height() - 2.0),
                ),
                0.0,
                pal.lcyan,
            );
        }
        let tx = (sr.min.x + fill_w - 2.5).clamp(sr.min.x, sr.max.x - 5.0);
        sp.rect_filled(
            Rect::from_min_size(
                Pos2::new(tx, sr.min.y - 1.0),
                Vec2::new(5.0, sr.height() + 2.0),
            ),
            0.0,
            pal.yellow,
        );
        if s_resp.clicked() || s_resp.dragged() {
            if let Some(ptr) = s_resp.interact_pointer_pos() {
                let f = ((ptr.x - sr.min.x) / sr.width().max(1.0)).clamp(0.0, 1.0);
                let raw = (f * max_v as f32).round() as i32;
                let snapped = ((raw + step / 2) / step) * step;
                next_val = Some(snapped.clamp(0, max_v as i32) as u8);
            }
        } else if s_resp.hovered() {
            let sy = ui.input(|i| i.smooth_scroll_delta.y);
            let wheel = scroll_wheel_steps(ui, wheel_id, sy);
            if wheel != 0 {
                next_val = Some((val as i32 + wheel * step).clamp(0, max_v as i32) as u8);
            }
        }
        if bevel_button(
            ui,
            "+",
            pal,
            false,
            None,
            None,
            Vec2::new(22.0 * sc, bh - 2.0),
            fs - 0.6,
        )
        .clicked()
        {
            next_val = Some((val as i32 + step).clamp(0, max_v as i32) as u8);
        }
    });
    next_val
}

fn fx_cell_code(effect: u8, param: u8) -> String {
    let tmp = Cell {
        effect,
        param,
        ..Cell::default()
    };
    tmp.effect_label().iter().collect()
}

pub(crate) fn draw_fx_value_popover(
    ctx: &egui::Context,
    app: &mut App,
    mut pop: FxValuePopover,
    pal: &Palette,
    sc: f32,
    fs: f32,
) -> bool {
    let mut dirty = false;
    let mut close_keep = false;
    let mut close_cancel = false;
    let mut open_full = false;
    let mut pending_param: Option<u8> = None;

    let dismissed = if pop.just_opened {
        pop.just_opened = false;
        let _ = popup_backdrop(ctx, "lt_pat_fx_value_backdrop");
        false
    } else {
        popup_backdrop(ctx, "lt_pat_fx_value_backdrop")
    };
    let (esc, enter) = ctx.input(|i| {
        (
            i.key_pressed(egui::Key::Escape),
            i.key_pressed(egui::Key::Enter),
        )
    });
    if esc {
        close_cancel = true;
    } else if enter || dismissed {
        close_keep = true;
    } else {
        let defs = fx_assist::defs();
        let def = pop.def_index.and_then(|i| defs.get(i));
        let cell_code = fx_cell_code(pop.effect, pop.param);
        let cat_col = def
            .map(|d| mapped(app.theme, fx_assist::category_color(d.category)))
            .unwrap_or(pal.lmagenta);
        let title_left = match def {
            Some(d) => format!("{}  {}", d.code, d.name.to_uppercase()),
            None => format!("FX {:X}", pop.effect),
        };
        let n_ctls = def.map(|d| d.controls.len()).unwrap_or(1);
        let w = (228.0 * sc).round();
        let est_h = (22.0 + n_ctls as f32 * 48.0 + 46.0) * sc;
        let pos = popover_pos(pop.anchor, w, est_h, ctx.viewport_rect());
        let bh = (18.0 * sc).round();

        popup_menu(
            ctx,
            "lt_pat_fx_value_menu",
            pos,
            w,
            &title_left,
            Some(&cell_code),
            pal,
            sc,
            |ui| {
                ui.add_space(3.0);
                if let Some(d) = def {
                    for (ci, cdef) in d.controls.iter().enumerate() {
                        let val = cdef.field.get(pop.param);
                        let vtxt = fx_assist::format_control_value(d, cdef, val);
                        let max_v = cdef.field.max().max(1);
                        let wid = if ci == 0 {
                            "lt_pat_fx_val_w0"
                        } else {
                            "lt_pat_fx_val_w1"
                        };
                        if let Some(nv) = draw_popover_slider(
                            ui,
                            pal,
                            sc,
                            fs,
                            bh,
                            cat_col,
                            cdef.label,
                            &vtxt,
                            val,
                            max_v,
                            cdef.step as i32,
                            wid,
                        ) {
                            pending_param = Some(cdef.field.set(pop.param, nv));
                        }
                        let fracs = fx_assist::fraction_presets(max_v);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                            for fv in fracs {
                                let chip_lbl =
                                    fx_assist::fraction_chip_label(cdef.field, fv, max_v);
                                if bevel_button(
                                    ui,
                                    &chip_lbl,
                                    pal,
                                    fv == val,
                                    Some(pal.lgray),
                                    None,
                                    Vec2::new(38.0 * sc, (15.0 * sc).round()),
                                    fs - 1.5,
                                )
                                .clicked()
                                {
                                    pending_param = Some(cdef.field.set(pop.param, fv));
                                }
                            }
                        });
                        if ci + 1 < d.controls.len() {
                            ui.add_space(4.0);
                        }
                    }
                    ui.add_space(3.0);
                    ui.label(
                        egui::RichText::new(fx_assist::effect_summary(d, pop.param))
                            .font(font_ui(fs - 1.2))
                            .color(pal.lcyan),
                    );
                } else {
                    let vtxt = format!("{:02X} ({})", pop.param, pop.param);
                    if let Some(nv) = draw_popover_slider(
                        ui,
                        pal,
                        sc,
                        fs,
                        bh,
                        cat_col,
                        "Value",
                        &vtxt,
                        pop.param,
                        255,
                        1,
                        "lt_pat_fx_val_raw",
                    ) {
                        pending_param = Some(nv);
                    }
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if bevel_button(
                        ui,
                        "FX...",
                        pal,
                        false,
                        Some(pal.yellow),
                        None,
                        Vec2::new(40.0 * sc, bh),
                        fs - 1.0,
                    )
                    .clicked()
                    {
                        open_full = true;
                    }
                    let changed = pop.param != pop.orig_param;
                    if bevel_button(
                        ui,
                        "RESET",
                        pal,
                        false,
                        Some(if changed { pal.white } else { pal.dgray }),
                        None,
                        Vec2::new(48.0 * sc, bh),
                        fs - 1.0,
                    )
                    .clicked()
                        && changed
                    {
                        pending_param = Some(pop.orig_param);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if bevel_button(
                            ui,
                            "OK",
                            pal,
                            true,
                            Some(pal.yellow),
                            Some(mix(pal.scope_bg, pal.lcyan, 0.16)),
                            Vec2::new(38.0 * sc, bh),
                            fs - 1.0,
                        )
                        .clicked()
                        {
                            close_keep = true;
                        }
                    });
                });
            },
        );
    }

    if let Some(np) = pending_param {
        if write_fx_param(app, &mut pop, np) {
            dirty = true;
        }
    }

    if close_cancel {
        restore_fx_param(app, &pop);
        clear_cell_popover(ctx);
        app.set_status("FX value edit cancelled");
        dirty = true;
    } else if open_full {
        clear_cell_popover(ctx);
        app.pattern.cursor_row = pop.row;
        app.cursor_channel = pop.ch;
        app.pattern.cursor_pos = 5;
        app.open_fx_assist();
        dirty = true;
    } else if close_keep {
        clear_cell_popover(ctx);
        if pop.param != pop.orig_param {
            let code = fx_cell_code(pop.effect, pop.param);
            app.set_status(format!(
                "Set FX {} at row {:02X} ch {:02X}",
                code,
                pop.row,
                pop.ch + 1
            ));
        }
        dirty = true;
    } else {
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique(FX_VALUE_POPOVER_ID),
                CellPopover::FxValue(pop),
            );
            d.insert_temp(egui::Id::unique(FX_VALUE_POPOVER_OPEN_ID), true);
        });
    }
    dirty
}

pub(crate) fn draw_volume_popover(
    ctx: &egui::Context,
    app: &mut App,
    mut pop: VolumePopover,
    pal: &Palette,
    sc: f32,
    fs: f32,
) -> bool {
    let mut dirty = false;
    let mut close_keep = false;
    let mut close_cancel = false;
    let mut pending_vol: Option<u8> = None;

    let dismissed = if pop.just_opened {
        pop.just_opened = false;
        let _ = popup_backdrop(ctx, "lt_pat_vol_backdrop");
        false
    } else {
        popup_backdrop(ctx, "lt_pat_vol_backdrop")
    };
    let (esc, enter) = ctx.input(|i| {
        (
            i.key_pressed(egui::Key::Escape),
            i.key_pressed(egui::Key::Enter),
        )
    });
    if esc {
        close_cancel = true;
    } else if enter || dismissed {
        close_keep = true;
    } else {
        let is_vol_fx = pop.volume >= 0x60;
        let title_left = volume_fx_title(pop.volume);
        let code = volume_cell_code(pop.volume);
        let w = (224.0 * sc).round();
        let est_h = (96.0 * sc).round();
        let pos = popover_pos(pop.anchor, w, est_h, ctx.viewport_rect());
        let bh = (18.0 * sc).round();

        popup_menu(
            ctx,
            "lt_pat_vol_menu",
            pos,
            w,
            title_left,
            Some(&code),
            pal,
            sc,
            |ui| {
                ui.add_space(3.0);
                if is_vol_fx {
                    let val = pop.volume & 0x0F;
                    let vtxt = format!("{val:X} ({val}/15)");
                    if let Some(nv) = draw_popover_slider(
                        ui,
                        pal,
                        sc,
                        fs,
                        bh,
                        pal.lcyan,
                        "Strength",
                        &vtxt,
                        val,
                        15,
                        1,
                        "lt_pat_vol_wheel",
                    ) {
                        pending_vol = Some((pop.volume & 0xF0) | nv);
                    }
                } else {
                    let vol = if (0x10..=0x50).contains(&pop.volume) {
                        pop.volume - 0x10
                    } else {
                        0
                    };
                    let vtxt = if pop.volume == 0 {
                        "-- (default)".to_string()
                    } else {
                        let pct = (vol as u16 * 100 + 32) / 64;
                        format!("{vol:02X} ({vol}/64, {pct}%)")
                    };
                    if let Some(nv) = draw_popover_slider(
                        ui,
                        pal,
                        sc,
                        fs,
                        bh,
                        pal.lcyan,
                        "Volume",
                        &vtxt,
                        vol,
                        64,
                        1,
                        "lt_pat_vol_wheel",
                    ) {
                        pending_vol = Some(0x10 + nv);
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                        for (pv, lbl) in [
                            (0u8, "0"),
                            (16, "25%"),
                            (32, "50%"),
                            (48, "75%"),
                            (64, "100%"),
                        ] {
                            let active = pop.volume == 0x10 + pv;
                            if bevel_button(
                                ui,
                                lbl,
                                pal,
                                active,
                                Some(pal.lgray),
                                None,
                                Vec2::new(38.0 * sc, (15.0 * sc).round()),
                                fs - 1.5,
                            )
                            .clicked()
                            {
                                pending_vol = Some(0x10 + pv);
                            }
                        }
                    });
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let has_vol = pop.volume != 0;
                    if bevel_button(
                        ui,
                        "CLEAR",
                        pal,
                        false,
                        Some(if has_vol { pal.white } else { pal.dgray }),
                        None,
                        Vec2::new(46.0 * sc, bh),
                        fs - 1.0,
                    )
                    .clicked()
                        && has_vol
                    {
                        pending_vol = Some(0);
                    }
                    let changed = pop.volume != pop.orig_volume;
                    if bevel_button(
                        ui,
                        "RESET",
                        pal,
                        false,
                        Some(if changed { pal.white } else { pal.dgray }),
                        None,
                        Vec2::new(46.0 * sc, bh),
                        fs - 1.0,
                    )
                    .clicked()
                        && changed
                    {
                        pending_vol = Some(pop.orig_volume);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if bevel_button(
                            ui,
                            "OK",
                            pal,
                            true,
                            Some(pal.yellow),
                            Some(mix(pal.scope_bg, pal.lcyan, 0.16)),
                            Vec2::new(38.0 * sc, bh),
                            fs - 1.0,
                        )
                        .clicked()
                        {
                            close_keep = true;
                        }
                    });
                });
            },
        );
    }

    if let Some(nv) = pending_vol {
        if write_cell_volume(app, &mut pop, nv) {
            dirty = true;
        }
    }

    if close_cancel {
        restore_cell_volume(app, &pop);
        clear_cell_popover(ctx);
        app.set_status("Volume edit cancelled");
        dirty = true;
    } else if close_keep {
        clear_cell_popover(ctx);
        if pop.volume != pop.orig_volume {
            if pop.volume == 0 {
                app.set_status(format!(
                    "Cleared volume at row {:02X} ch {:02X}",
                    pop.row,
                    pop.ch + 1
                ));
            } else {
                let code = volume_cell_code(pop.volume);
                app.set_status(format!(
                    "Set volume {} at row {:02X} ch {:02X}",
                    code,
                    pop.row,
                    pop.ch + 1
                ));
            }
        }
        dirty = true;
    } else {
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique(FX_VALUE_POPOVER_ID),
                CellPopover::Volume(pop),
            );
            d.insert_temp(egui::Id::unique(FX_VALUE_POPOVER_OPEN_ID), true);
        });
    }
    dirty
}

/// Geometry and caller context for one shared channel-header column.
pub(crate) struct ChannelHeader<'a> {
    pub ch: usize,
    pub x0: f32,
    pub x1: f32,
    pub ch_top: f32,
    pub ch_hdr_h: f32,
    pub mix_top: f32,
    pub mix_h: f32,
    pub mix_row_collapsed: bool,
    pub header_slot: usize,
    /// Pattern used to classify the channel's synth voice (scope colour and icon).
    pub voice_pat: Option<&'a Pattern>,
    /// Optional painter clip (the Arranger clips its header to the column strip).
    pub clip: Option<Rect>,
}

/// Result of drawing one channel header column.
pub(crate) struct ChannelHeaderOutcome {
    pub dirty: bool,
    pub action: Option<Action>,
    pub hovered_sc: Option<(usize, Option<usize>, Vec<usize>)>,
    /// Horizontal centre of the header column (sidechain arc endpoint).
    pub center_x: f32,
    /// Click on the header body (outside the grid badge and sidechain pill):
    /// the screen decides what selecting the channel means. Shift+click mutes
    /// directly and comes back through `action` instead.
    pub body_click: Option<usize>,
}

/// Draw the shared two-row channel header for one channel column.
pub(crate) fn draw_channel_header(
    ui: &mut Ui,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
    args: ChannelHeader<'_>,
) -> ChannelHeaderOutcome {
    let ChannelHeader {
        ch,
        x0,
        x1,
        ch_top,
        ch_hdr_h,
        mix_top,
        mix_h,
        mix_row_collapsed,
        header_slot,
        voice_pat,
        clip,
    } = args;
    let module = &eng.module;
    let rows_top = mix_top + mix_h;
    let hdr_r = Rect::from_min_max(Pos2::new(x0, ch_top), Pos2::new(x1 - 1.0, mix_top - 1.0));
    let mono_fs = (11.5 * sc).clamp(10.0, 15.0);
    let ui_fs = (10.5 * sc).clamp(9.5, 13.0);
    let shift_down = ui.input(|i| i.modifiers.shift);
    let p = match clip {
        Some(r) => ui.painter().with_clip_rect(r),
        None => ui.painter().clone(),
    };
    let mut dirty = false;
    let mut pending_action: Option<Action> = None;
    let mut hovered_sc_arcs: Option<(usize, Option<usize>, Vec<usize>)> = None;
    let mut body_click: Option<usize> = None;

    let show_ch_badge = pattern_channel_grid_badge(module, ch);
    let in_expanded_group = module.channel_group_at(ch).and_then(|gi| {
        module
            .channel_groups
            .get(gi)
            .filter(|g| !g.collapsed)
            .map(|_| gi)
    });

    // Tinted bg + 2px left accent bar for expanded group members & ungrouped GR/L3.
    if let Some(gi) = in_expanded_group {
        let accent = classic_group_accent(app.theme, gi);
        p.rect_filled(hdr_r, 0.0, mix(pal.panel_bg2, accent, 0.20));
        p.rect_filled(
            Rect::from_min_size(hdr_r.min, Vec2::new(2.0, hdr_r.height())),
            0.0,
            mix(accent, pal.black, 0.25),
        );
    } else if let Some((_gidx, is_acid)) = show_ch_badge {
        let accent = if is_acid {
            mapped(app.theme, 0xFF8833)
        } else {
            pal.lcyan
        };
        p.rect_filled(hdr_r, 0.0, mix(pal.panel_bg2, accent, 0.22));
        p.rect_filled(
            Rect::from_min_size(hdr_r.min, Vec2::new(2.0, hdr_r.height())),
            0.0,
            accent,
        );
    }

    let active_ch = ch == app.cursor_channel;
    if active_ch {
        p.rect_filled(hdr_r, 0.0, mix(pal.panel_bg2, pal.select_bg, 0.40));
    }
    p.text(
        Pos2::new(x0 + 4.0, ch_top + ch_hdr_h * 0.5),
        Align2::LEFT_CENTER,
        format!("CH{:02}", ch + 1),
        font_mono(mono_fs - 1.5),
        if active_ch { pal.yellow } else { pal.lblue },
    );

    // Optional GR/L3 grid badge.
    let mut badge_clicked = false;
    let compact_vu = show_ch_badge.is_some();
    let mut info_x = x0 + 43.0 * sc;
    if let Some((gidx, is_acid)) = show_ch_badge {
        let accent = if is_acid {
            mapped(app.theme, 0xFF8833)
        } else {
            pal.lcyan
        };
        let badge_bg = if is_acid {
            mapped(app.theme, 0x331600)
        } else {
            mapped(app.theme, 0x062834)
        };
        let bw = (22.0 * sc).round();
        let br = Rect::from_min_size(
            Pos2::new(info_x, ch_top + 2.0),
            Vec2::new(bw, (ch_hdr_h - 4.0).max(10.0)),
        );
        if br.max.x < hdr_r.max.x - 16.0 * sc {
            p.rect_filled(br, 0.0, badge_bg);
            p.rect_stroke(
                br,
                0.0,
                Stroke::new(1.0_f32, accent),
                egui::StrokeKind::Inside,
            );
            p.text(
                br.center(),
                Align2::CENTER_CENTER,
                if is_acid { "L3" } else { "GR" },
                font_ui_bold((ui_fs - 2.5).max(8.0)),
                accent,
            );
            if ui
                .interact(br, ui.scope_id().with(("ch_hdr_grid", ch)), Sense::click())
                .clicked()
            {
                pending_action = Some(Action::GridOpenAt(gidx));
                badge_clicked = true;
            }
            info_x = br.max.x + 3.0;
        }
    }

    // Right-of-CHxx slot: LaneRef override badge > explicit MUTE/SOLO badge > 5-seg VU meter.
    let lane_ref = if app.pattern.edit.is_some() {
        LaneRef::Primary
    } else {
        module.lane_ref(header_slot, ch)
    };
    // Explicitly check eng.mute (NOT is_muted_by_user) so solo-silenced channels don't show red MUTE.
    let explicit_mute = eng.mute.get(ch).copied().unwrap_or(false);
    let soloed = eng.solo.get(ch).copied().unwrap_or(false);
    if !matches!(lane_ref, LaneRef::Primary) {
        let (label, col) = match lane_ref {
            LaneRef::Off => ("OFF".to_string(), pal.lred),
            LaneRef::Pattern(p_idx) => (format!("P{:02X}", p_idx), pal.yellow),
            LaneRef::Primary => (String::new(), pal.lgray),
        };
        p.text(
            Pos2::new(info_x, ch_top + ch_hdr_h * 0.5),
            Align2::LEFT_CENTER,
            label,
            font_mono((mono_fs - 2.0).max(8.5)),
            col,
        );
    } else if explicit_mute {
        p.text(
            Pos2::new(info_x, ch_top + ch_hdr_h * 0.5),
            Align2::LEFT_CENTER,
            if compact_vu { "MT" } else { "MUTE" },
            font_ui_bold((ui_fs - 2.0).max(8.0)),
            pal.red,
        );
    } else if soloed {
        p.text(
            Pos2::new(info_x, ch_top + ch_hdr_h * 0.5),
            Align2::LEFT_CENTER,
            if compact_vu { "SL" } else { "SOLO" },
            font_ui_bold((ui_fs - 2.0).max(8.0)),
            pal.yellow,
        );
    } else {
        let level = if eng.playing { eng.channel_vu(ch) } else { 0.0 };
        let voice = channel_voice_kind(module, voice_pat, ch);
        let wave_col = if level > 0.85 {
            pal.lred
        } else if level > 0.65 {
            pal.yellow
        } else {
            match voice {
                VoiceKind::Acid(_) => mapped(app.theme, 0xFF8833),
                VoiceKind::Sid(_) => pal.lcyan,
                VoiceKind::Sample => pal.lgreen,
            }
        };
        let scope_w = (hdr_r.max.x - 3.0 - info_x).max(0.0);
        let scope_h = (ch_hdr_h - 6.0).max(8.0);
        if scope_w >= 18.0 {
            // Voice-typed micro badge right before the oscilloscope:
            // - SID: live morphing waveform icon
            // - LOOM3: tiny pulsing cutoff/reso bar
            // - Sample/Kit: miniature pad dot that flashes on hit
            let mut sx = info_x;
            if scope_w >= 34.0 {
                let icon_r = Rect::from_min_size(
                    Pos2::new(sx, ch_top + (ch_hdr_h - scope_h) * 0.5),
                    Vec2::new(13.0, scope_h),
                );
                match voice {
                    VoiceKind::Sid(idx) => {
                        let wf = module
                            .instruments
                            .get(idx)
                            .and_then(|ins| {
                                ins.samples
                                    .iter()
                                    .find_map(|s| {
                                        s.generator
                                            .as_deref()
                                            .filter(|g| g.model == SoundModel::Sid)
                                            .map(|g| g.sid.waveform)
                                    })
                                    .or_else(|| ins.sid.map(|s| s.waveform))
                            })
                            .unwrap_or(3);
                        draw_sid_wave_icon(&p, icon_r, wf, pal.lcyan);
                    }
                    VoiceKind::Acid(idx) => {
                        let acid_col = mapped(app.theme, 0xFF8833);
                        let (cut, res) = module
                            .instruments
                            .get(idx)
                            .and_then(|ins| {
                                ins.samples.iter().find_map(|s| {
                                    s.generator
                                        .as_deref()
                                        .filter(|g| g.model == SoundModel::Acid)
                                        .map(|g| {
                                            (
                                                g.acid.cutoff as f32 / 100.0,
                                                g.acid.resonance as f32 / 100.0,
                                            )
                                        })
                                })
                            })
                            .unwrap_or((0.5, 0.5));
                        let glow = if level > 0.45 && !app.reduced_motion {
                            pal.yellow
                        } else {
                            acid_col
                        };
                        p.rect_filled(icon_r, 0.0, pal.scope_bg);
                        let bw = ((icon_r.width() - 3.0) * 0.5).max(2.0);
                        let ch_h = (icon_r.height() - 2.0) * cut.clamp(0.1, 1.0);
                        let rs_h = (icon_r.height() - 2.0) * res.clamp(0.1, 1.0);
                        p.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(icon_r.min.x + 1.0, icon_r.max.y - 1.0 - ch_h),
                                Vec2::new(bw, ch_h),
                            ),
                            0.0,
                            glow,
                        );
                        p.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(icon_r.min.x + 2.0 + bw, icon_r.max.y - 1.0 - rs_h),
                                Vec2::new(bw, rs_h),
                            ),
                            0.0,
                            acid_col,
                        );
                    }
                    VoiceKind::Sample => {
                        let pad_r = Rect::from_center_size(
                            icon_r.center(),
                            Vec2::splat((scope_h - 3.0).clamp(5.0, 8.0)),
                        );
                        // Hit lamp: flashes on EVERY note trigger (via `note_serial`
                        // telemetry) for ~160 ms; loudness scales brightness rather
                        // than gating whether it lights. Channels silenced by another
                        // channel's solo draw a hollow outline that still pulses on
                        // each note so hidden pattern notes remain visible.
                        let serial = eng.channel_note_serial(ch);
                        let now_t = ui.input(|i| i.time);
                        let lamp_id = egui::Id::unique(("lt_ch_hit_lamp", ch));
                        let mut st = ui
                            .ctx()
                            .data(|d| d.get_temp::<HitLampState>(lamp_id))
                            .unwrap_or(HitLampState {
                                last_serial: serial,
                                last_hit_time: now_t - 10.0,
                            });
                        let delta = serial.wrapping_sub(st.last_serial);
                        if delta != 0 {
                            if delta <= 64 {
                                st.last_hit_time = now_t;
                            }
                            st.last_serial = serial;
                        }
                        ui.ctx().data_mut(|d| d.insert_temp(lamp_id, st));
                        let elapsed = (now_t - st.last_hit_time).max(0.0);
                        let decay = (1.0 - elapsed / HIT_LAMP_FADE_SECS).clamp(0.0, 1.0) as f32;
                        if decay > 0.0 {
                            ui.ctx().request_repaint();
                        }
                        let any_solo = eng.solo.iter().any(|&s| s);
                        let solo_silenced = any_solo && !soloed;
                        let (fill, outline) =
                            hit_lamp_style(eng.channel_vu(ch), decay, solo_silenced, pal);
                        p.rect_filled(pad_r, 0.0, fill);
                        if let Some(outline_col) = outline {
                            p.rect_stroke(
                                pad_r,
                                0.0,
                                Stroke::new(1.5_f32, outline_col),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if ui.rect_contains_pointer(pad_r) {
                            app.hover_hint = Some(if solo_silenced {
                                format!(
                                    "CH{:02} silenced by solo — hollow outline pulses on each note in pattern",
                                    ch + 1
                                )
                            } else {
                                format!(
                                    "CH{:02} hit lamp — flashes on every note trigger (brightness = level)",
                                    ch + 1
                                )
                            });
                        }
                    }
                }
                sx = icon_r.max.x + 2.0;
            }
            let scope_r = Rect::from_min_size(
                Pos2::new(sx, ch_top + (ch_hdr_h - scope_h) * 0.5),
                Vec2::new((hdr_r.max.x - 3.0 - sx).max(8.0), scope_h),
            );
            let mut scope_buf = [0.0_f32; 512];
            if eng.playing && !eng.paused {
                VisTap::latest(eng.vis.channel(ch), eng.vis.pos, &mut scope_buf);
            }
            draw_mini_scope(&p, scope_r, &scope_buf, wave_col, pal);
        }
    }

    // Compact sidechain indicator pill on top-right edge when active (zero extra row height).
    let sc_ch_count = module.channels.max(1);
    let sc_src = module
        .channel_duck
        .get(ch)
        .filter(|d| d.source != DUCK_OFF && d.source < sc_ch_count && d.depth > 0)
        .map(|d| d.source);
    let sc_targets: Vec<usize> = (0..sc_ch_count)
        .filter(|&c| {
            c != ch
                && module
                    .channel_duck
                    .get(c)
                    .is_some_and(|d| d.source == ch && d.depth > 0)
        })
        .collect();
    let mut sc_pill_clicked = false;
    if sc_src.is_some() || !sc_targets.is_empty() {
        let (sc_lbl, sc_col, sc_jump) = match (sc_src, sc_targets.len()) {
            (Some(src), n) if n > 0 => (format!("<{}>{}", src + 1, n), pal.lmagenta, src),
            (Some(src), _) => (format!("<{}", src + 1), pal.lmagenta, src),
            (None, n) => (format!(">{n}"), mapped(app.theme, 0xFF8833), ch),
        };
        let pw = ((sc_lbl.len() as f32 * 5.2 + 6.0) * sc).round();
        let ph = (11.5 * sc).round();
        let pr = Rect::from_min_size(
            Pos2::new(hdr_r.max.x - pw - 2.0, hdr_r.min.y + 1.5),
            Vec2::new(pw, ph),
        );
        p.rect_filled(pr, 0.0, mix(pal.scope_bg, sc_col, 0.30));
        p.rect_stroke(
            pr,
            0.0,
            Stroke::new(1.0_f32, sc_col),
            egui::StrokeKind::Inside,
        );
        p.text(
            pr.center(),
            Align2::CENTER_CENTER,
            sc_lbl,
            font_mono((ui_fs - 3.2).max(6.8)),
            pal.white,
        );
        let sc_resp = ui.interact(pr, ui.scope_id().with(("ch_hdr_sc", ch)), Sense::click());
        if sc_resp.hovered() {
            hovered_sc_arcs = Some((ch, sc_src, sc_targets.clone()));
            let mut parts = Vec::new();
            if let Some(src) = sc_src {
                parts.push(format!(
                    "Ducked by CH{:02} ({}%)",
                    src + 1,
                    module.channel_duck[ch].depth
                ));
            }
            if !sc_targets.is_empty() {
                let list = sc_targets
                    .iter()
                    .map(|c| format!("CH{:02}", c + 1))
                    .collect::<Vec<_>>()
                    .join(", ");
                parts.push(format!("Triggers duck -> {list}"));
            }
            app.hover_hint = Some(format!(
                "CH{:02} Sidechain: {} · Click: Routing",
                ch + 1,
                parts.join(" · ")
            ));
        }
        if sc_resp.clicked() {
            app.open_routing_for_channel(sc_jump);
            sc_pill_clicked = true;
            dirty = true;
        }
    }

    if !badge_clicked
        && !sc_pill_clicked
        && ui
            .interact(hdr_r, ui.scope_id().with(("ch_hdr", ch)), Sense::click())
            .clicked()
    {
        app.selected_group = None;
        app.cursor_channel = ch;
        dirty = true;
        if shift_down {
            pending_action = Some(Action::ChannelMute(ch));
        } else {
            body_click = Some(ch);
        }
    }

    // ── Compact 2nd header strip: M/S, Pan bar, RT + active FX dots, Vol hairline ──
    if !mix_row_collapsed {
        let mix_r = Rect::from_min_max(Pos2::new(x0, mix_top), Pos2::new(x1 - 1.0, rows_top - 1.0));
        if let Some(gi) = in_expanded_group {
            let accent = classic_group_accent(app.theme, gi);
            p.rect_filled(
                mix_r,
                0.0,
                mix(mix(pal.scope_bg, pal.panel_bg, 0.55), accent, 0.14),
            );
            p.rect_filled(
                Rect::from_min_size(mix_r.min, Vec2::new(2.0, mix_r.height())),
                0.0,
                mix(accent, pal.black, 0.30),
            );
        }
        let inner_top = mix_r.min.y + 1.5;
        let inner_h = (mix_r.height() - 5.0).max(8.0);
        let vol_h = 2.5_f32;
        let mut cx = mix_r.min.x + 3.0;
        let right_edge = mix_r.max.x - 2.0;

        // 1) Micro Mute [M] / Solo [S] buttons
        let ms_w = (12.5 * sc).round();
        let m_r = Rect::from_min_size(Pos2::new(cx, inner_top), Vec2::new(ms_w, inner_h));
        let m_resp = ui.interact(m_r, ui.scope_id().with(("ch_mix_m", ch)), Sense::click());
        p.rect_filled(
            m_r,
            0.0,
            if explicit_mute {
                pal.red
            } else if m_resp.hovered() {
                pal.btn_bg_hover
            } else {
                pal.scope_bg
            },
        );
        p.rect_stroke(
            m_r,
            0.0,
            Stroke::new(
                1.0_f32,
                if explicit_mute {
                    pal.lred
                } else {
                    pal.panel_line_dim
                },
            ),
            egui::StrokeKind::Inside,
        );
        p.text(
            m_r.center(),
            Align2::CENTER_CENTER,
            "M",
            font_ui_bold((ui_fs - 2.8).max(7.0)),
            if explicit_mute { pal.white } else { pal.dgray },
        );
        if m_resp.hovered() {
            app.hover_hint = Some(format!(
                "CH{:02} {}: click to toggle mute",
                ch + 1,
                if explicit_mute { "muted" } else { "active" }
            ));
        }
        if m_resp.clicked() {
            pending_action = Some(Action::ChannelMute(ch));
        }
        cx = m_r.max.x + 1.5;

        let s_r = Rect::from_min_size(Pos2::new(cx, inner_top), Vec2::new(ms_w, inner_h));
        let s_resp = ui.interact(s_r, ui.scope_id().with(("ch_mix_s", ch)), Sense::click());
        p.rect_filled(
            s_r,
            0.0,
            if soloed {
                pal.yellow
            } else if s_resp.hovered() {
                pal.btn_bg_hover
            } else {
                pal.scope_bg
            },
        );
        p.rect_stroke(
            s_r,
            0.0,
            Stroke::new(
                1.0_f32,
                if soloed {
                    pal.yellow
                } else {
                    pal.panel_line_dim
                },
            ),
            egui::StrokeKind::Inside,
        );
        p.text(
            s_r.center(),
            Align2::CENTER_CENTER,
            "S",
            font_ui_bold((ui_fs - 2.8).max(7.0)),
            if soloed { pal.black } else { pal.dgray },
        );
        if s_resp.hovered() {
            app.hover_hint = Some(format!(
                "CH{:02} {}: click to toggle solo",
                ch + 1,
                if soloed { "soloed" } else { "normal" }
            ));
        }
        if s_resp.clicked() {
            pending_action = Some(Action::ChannelSolo(ch));
        }
        cx = s_r.max.x + 2.5;

        // 2) Right-aligned Routing [RT] button + 6 micro-indicator dots (D/R/F/E/V/K)
        let dots_w = (12.0 * sc).round();
        let rt_w = (17.5 * sc).round();
        let dots_r = Rect::from_min_size(
            Pos2::new(right_edge - dots_w, inner_top),
            Vec2::new(dots_w, inner_h),
        );
        let rt_r = Rect::from_min_size(
            Pos2::new(dots_r.min.x - 1.5 - rt_w, inner_top),
            Vec2::new(rt_w, inner_h),
        );

        let ch_count = module.channels.max(1);
        let dly_on = module.channel_send_a[ch] > 0;
        let rev_on = module.channel_send_b[ch] > 0;
        let flt_on = module.channel_filter[ch] < 100 || module.channel_hpf[ch] > 0;
        let eq_on = module.channel_eq_low[ch] != 0
            || module.channel_eq_mid[ch] != 0
            || module.channel_eq_high[ch] != 0;
        let drv_on = module.channel_drive[ch] > 0;
        let duck_on = module
            .channel_duck
            .get(ch)
            .is_some_and(|d| d.source != DUCK_OFF && d.source < ch_count);
        let any_routing = dly_on || rev_on || flt_on || eq_on || drv_on || duck_on;
        let duck_gr = if eng.playing && duck_on {
            (1.0 - eng.channel_duck_gain(ch)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if duck_on {
            p.line_segment(
                [
                    Pos2::new(mix_r.min.x + 1.0, mix_r.min.y + 0.5),
                    Pos2::new(mix_r.max.x - 1.0, mix_r.min.y + 0.5),
                ],
                Stroke::new(1.0_f32, mix(pal.scope_bg, pal.lmagenta, 0.55)),
            );
            if duck_gr > 0.01 {
                let pw = (mix_r.width() - 2.0) * duck_gr;
                p.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(mix_r.min.x + 1.0, mix_r.min.y),
                        Vec2::new(pw, 2.5),
                    ),
                    0.0,
                    pal.lmagenta,
                );
            }
        }

        // 3) Inline center-zero Pan bar filling remaining middle space
        let pan_w = (rt_r.min.x - 2.5 - cx).max(0.0);
        if pan_w >= 14.0 {
            let pan_r = Rect::from_min_size(
                Pos2::new(cx, inner_top + 1.0),
                Vec2::new(pan_w, (inner_h - 2.0).max(6.0)),
            );
            let pan_resp = ui.interact(
                pan_r,
                ui.scope_id().with(("ch_mix_pan", ch)),
                Sense::click_and_drag(),
            );
            let cur_pan = eng.channel_pan_at(ch);
            p.rect_filled(pan_r, 0.0, pal.scope_bg);
            p.rect_stroke(
                pan_r,
                0.0,
                Stroke::new(
                    1.0_f32,
                    if pan_resp.hovered() || pan_resp.dragged() {
                        pal.yellow
                    } else {
                        pal.panel_line_dim
                    },
                ),
                egui::StrokeKind::Inside,
            );
            let mid_x = pan_r.center().x;
            let frac = cur_pan as f32 / 255.0;
            let tx = (pan_r.min.x + 1.5 + frac * (pan_r.width() - 3.0))
                .clamp(pan_r.min.x + 1.5, pan_r.max.x - 1.5);
            if cur_pan != 128 {
                let (fx0, fx1) = if tx < mid_x { (tx, mid_x) } else { (mid_x, tx) };
                p.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(fx0, pan_r.min.y + 1.5),
                        Pos2::new(fx1, pan_r.max.y - 1.5),
                    ),
                    0.0,
                    mix(pal.scope_bg, pal.lcyan, 0.55),
                );
            }
            p.line_segment(
                [
                    Pos2::new(mid_x, pan_r.min.y + 1.0),
                    Pos2::new(mid_x, pan_r.max.y - 1.0),
                ],
                Stroke::new(1.0_f32, pal.panel_line),
            );
            p.rect_filled(
                Rect::from_center_size(
                    Pos2::new(tx, pan_r.center().y),
                    Vec2::new(3.0, (pan_r.height() - 1.0).max(4.0)),
                ),
                0.0,
                if pan_resp.dragged() || pan_resp.hovered() {
                    pal.yellow
                } else if cur_pan == 128 {
                    pal.lgray
                } else {
                    pal.lcyan
                },
            );
            if pan_resp.hovered() {
                app.hover_hint = Some(format!(
                    "CH{:02} Pan {} · Drag to pan · Dbl/R-click: Center · Wheel: nudge",
                    ch + 1,
                    format_channel_pan(cur_pan)
                ));
                let sy = ui.input(|i| i.smooth_scroll_delta.y);
                let wheel = scroll_wheel_steps(ui, format!("ch_pan_w_{ch}"), sy);
                if wheel != 0 {
                    let np = (cur_pan as i32 + wheel * 8).clamp(0, 255) as u8;
                    app.set_channel_mix_pan(ch, np);
                    let norm = ((np as f32 / 255.0) * 100.0).round().clamp(0.0, 100.0) as u8;
                    app.record_live_automation(ch, AutomationParam::Pan, norm);
                    dirty = true;
                }
            }
            if pan_resp.double_clicked() || pan_resp.secondary_clicked() {
                app.set_channel_mix_pan(ch, 128);
                app.record_live_automation(ch, AutomationParam::Pan, 50);
                dirty = true;
            } else if pan_resp.dragged() || pan_resp.clicked() {
                if let Some(pos) = pan_resp.interact_pointer_pos() {
                    let f = ((pos.x - (pan_r.min.x + 1.5)) / (pan_r.width() - 3.0).max(1.0))
                        .clamp(0.0, 1.0);
                    let np = (f * 255.0).round() as u8;
                    if np != cur_pan {
                        app.set_channel_mix_pan(ch, np);
                        let norm = ((np as f32 / 255.0) * 100.0).round().clamp(0.0, 100.0) as u8;
                        app.record_live_automation(ch, AutomationParam::Pan, norm);
                        dirty = true;
                    }
                }
            }
        }

        // Draw RT button
        let rt_resp = ui.interact(rt_r, ui.scope_id().with(("ch_mix_rt", ch)), Sense::click());
        p.rect_filled(
            rt_r,
            0.0,
            if any_routing {
                mix(pal.scope_bg, pal.lcyan, 0.24)
            } else if rt_resp.hovered() {
                pal.btn_bg_hover
            } else {
                pal.scope_bg
            },
        );
        p.rect_stroke(
            rt_r,
            0.0,
            Stroke::new(
                1.0_f32,
                if rt_resp.hovered() {
                    pal.yellow
                } else if any_routing {
                    pal.lcyan
                } else {
                    pal.panel_line_dim
                },
            ),
            egui::StrokeKind::Inside,
        );
        p.text(
            rt_r.center(),
            Align2::CENTER_CENTER,
            "RT",
            font_ui_bold((ui_fs - 3.0).max(6.5)),
            if any_routing { pal.yellow } else { pal.lgray },
        );

        // Draw 6 active-processing micro-dots (3 cols × 2 rows: D/R/F top, E/V/K bottom).
        // Hovering opens an interactive magnified card that stays open while moving onto it.
        let dot_flags = [
            (dly_on, pal.lcyan),
            (rev_on, pal.lblue),
            (flt_on, pal.lgreen),
            (eq_on, pal.yellow),
            (drv_on, mapped(app.theme, 0xFF8833)),
            (duck_on, pal.lmagenta),
        ];
        let dots_hit_r = dots_r.expand(2.0);
        let dots_resp = ui.interact(
            dots_hit_r,
            ui.scope_id().with(("ch_mix_dots", ch)),
            Sense::click(),
        );
        let tip_open_id = egui::Id::unique("lt_pat_ch_dots_tip_open");
        let popover_open = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(egui::Id::unique(FX_VALUE_POPOVER_OPEN_ID)))
            .unwrap_or(false);
        let mut tip_open_ch = if popover_open || app.dialog.is_some() || app.help.overlay.is_some()
        {
            None
        } else {
            ui.ctx()
                .data(|d| d.get_temp::<Option<usize>>(tip_open_id))
                .flatten()
        };
        if dots_resp.hovered() && !popover_open {
            tip_open_ch = Some(ch);
            ui.ctx().data_mut(|d| d.insert_temp(tip_open_id, Some(ch)));
        }
        let tip_active = tip_open_ch == Some(ch);
        if dots_resp.hovered() || tip_active {
            p.rect_stroke(
                dots_hit_r,
                0.0,
                Stroke::new(1.0_f32, pal.yellow),
                egui::StrokeKind::Inside,
            );
        }
        let off_dot = mix(pal.scope_bg, pal.panel_line_dim, 0.55);
        let dw = ((dots_r.width() - 3.0) / 3.0).clamp(2.0, 3.5);
        let dh = ((dots_r.height() - 3.0) * 0.5).clamp(2.0, 3.5);
        let dy0 = dots_r.center().y - dh - 0.75;
        for (i, (on, col)) in dot_flags.iter().enumerate() {
            let c = (i % 3) as f32;
            let r = (i / 3) as f32;
            let dx = dots_r.min.x + 0.5 + c * (dw + 1.0);
            let dy = dy0 + r * (dh + 1.5);
            let dr = Rect::from_min_size(Pos2::new(dx, dy), Vec2::new(dw, dh));
            p.rect_filled(dr, 0.0, if *on { *col } else { off_dot });
        }
        let mut open_quick_mix = false;
        let mut open_full_routing = false;
        if tip_active {
            let dly_txt = if dly_on {
                format!("{}%", module.channel_send_a[ch])
            } else {
                "OFF".to_string()
            };
            let rev_txt = if rev_on {
                format!("{}%", module.channel_send_b[ch])
            } else {
                "OFF".to_string()
            };
            let flt_txt = match (module.channel_filter[ch] < 100, module.channel_hpf[ch] > 0) {
                (true, true) => {
                    format!("{}%/{}%", module.channel_filter[ch], module.channel_hpf[ch])
                }
                (true, false) => format!("LP {}%", module.channel_filter[ch]),
                (false, true) => format!("HP {}%", module.channel_hpf[ch]),
                (false, false) => "OFF".to_string(),
            };
            let eq_txt = if eq_on {
                format!(
                    "{}/{}/{}",
                    module.channel_eq_low[ch],
                    module.channel_eq_mid[ch],
                    module.channel_eq_high[ch]
                )
            } else {
                "OFF".to_string()
            };
            let drv_txt = if drv_on {
                format!("{}%", module.channel_drive[ch])
            } else {
                "OFF".to_string()
            };
            let duck_txt = if duck_on {
                format!("CH{:02}", module.channel_duck[ch].source + 1)
            } else {
                "OFF".to_string()
            };
            let items = [
                ("DLY", dly_txt, dly_on, pal.lcyan),
                ("REV", rev_txt, rev_on, pal.lblue),
                ("FLT", flt_txt, flt_on, pal.lgreen),
                ("EQ", eq_txt, eq_on, pal.yellow),
                ("DRV", drv_txt, drv_on, mapped(app.theme, 0xFF8833)),
                ("DCK", duck_txt, duck_on, pal.lmagenta),
            ];
            let tip_w = (244.0 * sc).round();
            let tip_h = (76.0 * sc).round();
            let tip_pos = popover_pos(dots_hit_r, tip_w, tip_h, ui.ctx().viewport_rect());
            let mut tip_action: Option<(usize, i32)> = None;
            let area_resp = egui::Area::new(ui.scope_id().with(("ch_mix_dots_tip", ch)))
                .order(egui::Order::Foreground)
                .interactable(true)
                .fixed_pos(tip_pos)
                .show(ui.ctx(), |ui| {
                    egui::Frame::NONE
                        .fill(pal.panel_bg)
                        .stroke(Stroke::new(1.2_f32, pal.yellow))
                        .inner_margin(egui::Margin::symmetric(7, 5))
                        .show(ui, |ui| {
                            ui.set_width(tip_w - 14.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("CH{:02} FX", ch + 1))
                                        .font(font_ui_bold((ui_fs - 0.8).max(8.0)))
                                        .color(pal.yellow),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 3.0;
                                        if bevel_button(
                                            ui,
                                            "RT",
                                            pal,
                                            false,
                                            Some(pal.lcyan),
                                            None,
                                            Vec2::new(26.0 * sc, (15.0 * sc).round()),
                                            (ui_fs - 2.0).max(7.2),
                                        )
                                        .clicked()
                                        {
                                            open_full_routing = true;
                                        }
                                        if bevel_button(
                                            ui,
                                            "MIX",
                                            pal,
                                            false,
                                            Some(pal.yellow),
                                            None,
                                            Vec2::new(32.0 * sc, (15.0 * sc).round()),
                                            (ui_fs - 2.0).max(7.2),
                                        )
                                        .clicked()
                                        {
                                            open_quick_mix = true;
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);
                            let gap = 4.0;
                            let cw = ((tip_w - 14.0 - gap * 2.0) / 3.0).floor();
                            let ch_h = (21.0 * sc).round();
                            for row in 0..2 {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for col_i in 0..3 {
                                        let idx = row * 3 + col_i;
                                        let (lbl, ref val, on, col) = items[idx];
                                        let (cr, c_resp) = ui.allocate_exact_size(
                                            Vec2::new(cw, ch_h),
                                            Sense::click(),
                                        );
                                        let cp = ui.painter();
                                        cp.rect_filled(
                                            cr,
                                            0.0,
                                            if c_resp.hovered() {
                                                mix(pal.btn_bg_hover, col, 0.22)
                                            } else if on {
                                                mix(pal.scope_bg, col, 0.20)
                                            } else {
                                                pal.scope_bg
                                            },
                                        );
                                        cp.rect_stroke(
                                            cr,
                                            0.0,
                                            Stroke::new(
                                                1.0_f32,
                                                if c_resp.hovered() {
                                                    pal.yellow
                                                } else if on {
                                                    col
                                                } else {
                                                    pal.panel_line_dim
                                                },
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        let sq = Rect::from_center_size(
                                            Pos2::new(cr.min.x + 7.0, cr.center().y),
                                            Vec2::splat(6.0),
                                        );
                                        cp.rect_filled(sq, 0.0, if on { col } else { off_dot });
                                        cp.text(
                                            Pos2::new(cr.min.x + 13.0, cr.center().y),
                                            Align2::LEFT_CENTER,
                                            lbl,
                                            font_ui_bold((ui_fs - 1.6).max(7.5)),
                                            if on || c_resp.hovered() {
                                                pal.white
                                            } else {
                                                pal.dgray
                                            },
                                        );
                                        cp.text(
                                            Pos2::new(cr.max.x - 4.0, cr.center().y),
                                            Align2::RIGHT_CENTER,
                                            val,
                                            font_mono((ui_fs - 2.0).max(7.0)),
                                            if on { col } else { pal.dgray },
                                        );
                                        if c_resp.hovered() {
                                            let sy = ui.input(|i| i.smooth_scroll_delta.y);
                                            let w = scroll_wheel_steps(
                                                ui,
                                                format!("ch_tip_w_{ch}_{idx}"),
                                                sy,
                                            );
                                            if w != 0 {
                                                tip_action = Some((idx, w));
                                            }
                                        }
                                        if c_resp.clicked() {
                                            tip_action = Some((idx, 0));
                                        }
                                    }
                                });
                                if row == 0 {
                                    ui.add_space(3.0);
                                }
                            }
                        });
                });
            if let Some((idx, wheel)) = tip_action {
                if idx == 3 && wheel == 0 && !eq_on {
                    open_quick_mix = true;
                } else {
                    let before = eng.module.clone();
                    let mut changed = false;
                    let mut undo_lbl = "channel FX";
                    {
                        let mut e = app.lock();
                        match idx {
                            0 => {
                                undo_lbl = "delay send";
                                let cur = e.module.channel_send_a[ch];
                                let next = if wheel == 0 {
                                    if cur > 0 {
                                        0
                                    } else {
                                        35
                                    }
                                } else {
                                    (cur as i32 + wheel * 5).clamp(0, 100) as u8
                                };
                                if next != cur {
                                    e.module.channel_send_a[ch] = next;
                                    changed = true;
                                }
                            }
                            1 => {
                                undo_lbl = "reverb send";
                                let cur = e.module.channel_send_b[ch];
                                let next = if wheel == 0 {
                                    if cur > 0 {
                                        0
                                    } else {
                                        35
                                    }
                                } else {
                                    (cur as i32 + wheel * 5).clamp(0, 100) as u8
                                };
                                if next != cur {
                                    e.module.channel_send_b[ch] = next;
                                    changed = true;
                                }
                            }
                            2 => {
                                undo_lbl = "channel filter";
                                let cur = e.module.channel_filter[ch];
                                if wheel == 0 {
                                    if flt_on {
                                        e.module.channel_filter[ch] = 100;
                                        e.module.channel_hpf[ch] = 0;
                                    } else {
                                        e.module.channel_filter[ch] = 60;
                                    }
                                    changed = true;
                                } else {
                                    let next = (cur as i32 + wheel * 5).clamp(5, 100) as u8;
                                    if next != cur {
                                        e.module.channel_filter[ch] = next;
                                        changed = true;
                                    }
                                }
                            }
                            3 => {
                                undo_lbl = "channel EQ";
                                if wheel == 0 && eq_on {
                                    e.module.channel_eq_low[ch] = 0;
                                    e.module.channel_eq_mid[ch] = 0;
                                    e.module.channel_eq_high[ch] = 0;
                                    changed = true;
                                }
                            }
                            4 => {
                                undo_lbl = "channel drive";
                                let cur = e.module.channel_drive[ch];
                                let next = if wheel == 0 {
                                    if cur > 0 {
                                        0
                                    } else {
                                        25
                                    }
                                } else {
                                    (cur as i32 + wheel * 5).clamp(0, 100) as u8
                                };
                                if next != cur {
                                    e.module.channel_drive[ch] = next;
                                    changed = true;
                                }
                            }
                            5 => {
                                undo_lbl = "sidechain duck";
                                if let Some(d) = e.module.channel_duck.get_mut(ch) {
                                    if wheel == 0 {
                                        if duck_on {
                                            d.source = DUCK_OFF;
                                        } else {
                                            d.source = if ch == 0 { 1 } else { 0 };
                                            if d.depth == 0 {
                                                d.depth = 50;
                                            }
                                            if d.release_ms == 0 {
                                                d.release_ms = 180;
                                            }
                                        }
                                        changed = true;
                                    } else if ch_count > 1 {
                                        let cur = if duck_on { d.source as i32 } else { 0 };
                                        let next =
                                            (cur + wheel).rem_euclid(ch_count as i32) as usize;
                                        d.source = next;
                                        if d.depth == 0 {
                                            d.depth = 50;
                                        }
                                        if d.release_ms == 0 {
                                            d.release_ms = 180;
                                        }
                                        changed = true;
                                    }
                                }
                            }
                            _ => {}
                        }
                        if changed {
                            e.module.modified = true;
                        }
                    }
                    if changed {
                        app.record_module_undo_labeled(before, undo_lbl);
                        dirty = true;
                    }
                }
            }
            let card_r = area_resp.response.rect;
            let bridge_r = dots_hit_r.union(card_r).expand(4.0);
            let pointer_in = ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| {
                dots_hit_r.expand(4.0).contains(p)
                    || card_r.expand(4.0).contains(p)
                    || bridge_r.contains(p)
            });
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if !pointer_in || esc || open_quick_mix || open_full_routing {
                ui.ctx()
                    .data_mut(|d| d.remove_temp::<Option<usize>>(tip_open_id));
            }
        }
        if rt_resp.hovered() || dots_resp.hovered() {
            app.hover_hint = Some(format!(
                "{} · Click: Quick Mix · R-click: Full Routing",
                format_channel_mix_summary(eng, module, ch)
            ));
        }
        if rt_resp.clicked() || dots_resp.clicked() || open_quick_mix {
            ui.ctx()
                .data_mut(|d| d.remove_temp::<Option<usize>>(tip_open_id));
            app.stop_pattern_preview();
            let pop = CellPopover::QuickMix(QuickMixPopover {
                ch,
                just_opened: true,
                anchor: mix_r,
            });
            ui.ctx().data_mut(|d| {
                d.insert_temp(egui::Id::unique(FX_VALUE_POPOVER_ID), pop);
                d.insert_temp(egui::Id::unique(FX_VALUE_POPOVER_OPEN_ID), true);
            });
            dirty = true;
        } else if rt_resp.secondary_clicked() || dots_resp.secondary_clicked() || open_full_routing
        {
            ui.ctx()
                .data_mut(|d| d.remove_temp::<Option<usize>>(tip_open_id));
            app.open_routing_for_channel(ch);
            dirty = true;
        }

        // 4) Bottom hairline channel volume bar (0..=200%, tick at 100% unity)
        let vol_r = Rect::from_min_max(
            Pos2::new(mix_r.min.x + 1.0, mix_r.max.y - vol_h),
            Pos2::new(mix_r.max.x - 1.0, mix_r.max.y),
        );
        let vol_val = eng.channel_volume_at(ch).min(MAX_CHANNEL_VOLUME);
        let vol_frac = (vol_val as f32 / MAX_CHANNEL_VOLUME as f32).clamp(0.0, 1.0);
        p.rect_filled(vol_r, 0.0, pal.scope_bg);
        let vol_col = if explicit_mute {
            pal.dgray
        } else if vol_val > 125 {
            pal.yellow
        } else if vol_val >= 95 {
            pal.lgreen
        } else {
            pal.lblue
        };
        let fill_w = (vol_r.width() * vol_frac).round();
        if fill_w > 0.0 {
            p.rect_filled(
                Rect::from_min_size(vol_r.min, Vec2::new(fill_w, vol_r.height())),
                0.0,
                vol_col,
            );
        }
        let unity_x = vol_r.min.x + vol_r.width() * (100.0 / MAX_CHANNEL_VOLUME as f32);
        p.line_segment(
            [
                Pos2::new(unity_x, vol_r.min.y),
                Pos2::new(unity_x, vol_r.max.y),
            ],
            Stroke::new(1.0_f32, pal.white),
        );
        let vol_resp = ui.interact(
            vol_r,
            ui.scope_id().with(("ch_mix_vol", ch)),
            Sense::click(),
        );
        if vol_resp.hovered() {
            app.hover_hint = Some(format!(
                "CH{:02} Volume {}% · Click: Quick Mix",
                ch + 1,
                vol_val
            ));
        }
        if vol_resp.clicked() {
            app.stop_pattern_preview();
            let pop = CellPopover::QuickMix(QuickMixPopover {
                ch,
                just_opened: true,
                anchor: mix_r,
            });
            ui.ctx().data_mut(|d| {
                d.insert_temp(egui::Id::unique(FX_VALUE_POPOVER_ID), pop);
                d.insert_temp(egui::Id::unique(FX_VALUE_POPOVER_OPEN_ID), true);
            });
            dirty = true;
        }
    }

    ChannelHeaderOutcome {
        dirty,
        action: pending_action,
        hovered_sc: hovered_sc_arcs,
        center_x: hdr_r.center().x,
        body_click,
    }
}

/// Draw the sidechain hover connection arcs linking trigger and ducked
/// channel headers (foreground layer; identical in Pattern and Arranger).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_sidechain_arcs(
    ui: &Ui,
    hovered: Option<(usize, Option<usize>, Vec<usize>)>,
    centers: &[(usize, f32)],
    ch_top: f32,
    clip_top: f32,
    pal: &Palette,
    sc: f32,
    theme: crate::ui::theme::Theme,
) {
    let Some((hov_ch, sc_src, sc_targets)) = hovered else {
        return;
    };
    let find_x =
        |c: usize| -> Option<f32> { centers.iter().find(|&&(ch, _)| ch == c).map(|&(_, x)| x) };
    let draw_arc = |x_a: f32, x_b: f32, col: Color32| {
        let y_base = ch_top + 2.0;
        let span = (x_b - x_a).abs();
        let arch = (14.0 * sc + span * 0.08).clamp(14.0, 34.0);
        let p0 = Pos2::new(x_a, y_base);
        let p2 = Pos2::new(x_b, y_base);
        let pc = Pos2::new((x_a + x_b) * 0.5, (y_base - arch).max(clip_top - 24.0));
        let mut pts = Vec::with_capacity(21);
        for s in 0..=20 {
            let t = s as f32 / 20.0;
            let omt = 1.0 - t;
            pts.push(Pos2::new(
                omt * omt * p0.x + 2.0 * omt * t * pc.x + t * t * p2.x,
                omt * omt * p0.y + 2.0 * omt * t * pc.y + t * t * p2.y,
            ));
        }
        let glow = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 80);
        let fg = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("lt_pat_sc_arcs"),
        ));
        fg.add(egui::Shape::line(pts.clone(), Stroke::new(4.0_f32, glow)));
        fg.add(egui::Shape::line(pts, Stroke::new(1.8_f32, col)));
        fg.circle_filled(p0, 3.0, pal.white);
        fg.circle_filled(p2, 3.5, col);
    };
    if let Some(hx) = find_x(hov_ch) {
        if let Some(src) = sc_src {
            if let Some(sx) = find_x(src) {
                draw_arc(sx, hx, pal.lmagenta);
            }
        }
        let orange = mapped(theme, 0xFF8833);
        for tgt in sc_targets {
            if let Some(tx) = find_x(tgt) {
                draw_arc(hx, tx, orange);
            }
        }
    }
}

/// Draw the gutter `MIX` collapse/expand toggle for the second header row.
/// Returns `true` when clicked (the caller flips `MIX_ROW_COLLAPSED_ID`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_mix_row_toggle(
    ui: &mut Ui,
    app: &mut App,
    pal: &Palette,
    sc: f32,
    gutter_x: f32,
    gutter_w: f32,
    ch_top: f32,
    ch_hdr_h: f32,
    mix_top: f32,
    mix_h: f32,
    mix_row_collapsed: bool,
) -> bool {
    let ui_fs = (10.5 * sc).clamp(9.5, 13.0);
    let p = ui.painter().clone();
    let tog_r = if mix_row_collapsed {
        Rect::from_min_size(
            Pos2::new(gutter_x + gutter_w - 14.0 * sc, ch_top + 2.0),
            Vec2::new(12.0 * sc, ch_hdr_h - 4.0),
        )
    } else {
        Rect::from_min_size(
            Pos2::new(gutter_x + 1.0, mix_top + 1.0),
            Vec2::new((gutter_w - 2.0).max(16.0), (mix_h - 2.0).max(10.0)),
        )
    };
    let tog_resp = ui.interact(
        tog_r,
        ui.scope_id().with("pat_mix_row_toggle"),
        Sense::click(),
    );
    if tog_resp.hovered() {
        p.rect_filled(tog_r, 0.0, pal.btn_bg_hover);
        app.hover_hint = Some(
            if mix_row_collapsed {
                "Show channel Mute/Solo/Pan/Routing header row"
            } else {
                "Hide channel Mute/Solo/Pan/Routing header row"
            }
            .into(),
        );
    }
    if mix_row_collapsed {
        crate::ui_gpu::widgets::draw_triangle_down(
            &p,
            tog_r.center(),
            (ui_fs * 0.65).clamp(5.5, 8.0),
            if tog_resp.hovered() {
                pal.yellow
            } else {
                pal.lblue
            },
        );
    } else {
        p.text(
            Pos2::new(tog_r.min.x + 4.0, tog_r.center().y),
            Align2::LEFT_CENTER,
            "MIX",
            font_ui_bold((ui_fs - 2.4).max(7.0)),
            if tog_resp.hovered() {
                pal.yellow
            } else {
                pal.dgray
            },
        );
        crate::ui_gpu::widgets::draw_triangle_up(
            &p,
            Pos2::new(tog_r.max.x - 6.0 * sc, tog_r.center().y),
            (ui_fs * 0.6).clamp(5.0, 7.5),
            if tog_resp.hovered() {
                pal.yellow
            } else {
                pal.lblue
            },
        );
    }
    tog_resp.clicked()
}

#[cfg(test)]
mod hit_lamp_tests {
    use super::*;
    use crate::ui::theme::Theme;

    #[test]
    fn hit_lamp_flashes_on_trigger_not_on_idle_loudness() {
        let pal = Palette::from_theme(Theme::StudioSlate);
        let base = mix(pal.panel_line_dim, pal.scope_bg, 0.45);

        // At rest (decay = 0) even a loud VU level does NOT light the square.
        let (idle_loud, out_idle) = hit_lamp_style(1.0, 0.0, false, &pal);
        assert_eq!(idle_loud, base);
        assert!(out_idle.is_none());

        // At trigger (decay = 1), even zero meter level lights visibly (~45% strength).
        let (quiet_hit, _) = hit_lamp_style(0.0, 1.0, false, &pal);
        assert_ne!(quiet_hit, base);
        assert_ne!(quiet_hit, pal.yellow);
        let (loud_hit, _) = hit_lamp_style(1.0, 1.0, false, &pal);
        assert_eq!(loud_hit, pal.yellow);

        // Solo-silenced channels are hollow at rest and pulse their outline on hit.
        let (rest_fill, rest_out) = hit_lamp_style(0.0, 0.0, true, &pal);
        let (quiet_fill, quiet_out) = hit_lamp_style(0.0, 1.0, true, &pal);
        let (hit_fill, hit_out) = hit_lamp_style(1.0, 1.0, true, &pal);
        assert_eq!(rest_fill, pal.scope_bg);
        assert_eq!(quiet_fill, pal.scope_bg);
        assert_eq!(hit_fill, pal.scope_bg);
        assert_ne!(
            rest_out, quiet_out,
            "quiet hit still pulses solo-silenced outline"
        );
        assert_eq!(hit_out, Some(pal.yellow));
    }
}
