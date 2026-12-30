//! Native real-resolution Pattern Editor screen (`F2 PATTERN`).
//!
//! Renders the pattern grid with zero `960×540` framebuffer and zero `8×8` grid:
//! - `ProFont Bold` for group banners, headers, badges, and tool buttons.
//! - Monospace `ProFont Bold` for aligned note/inst/vol/fx columns.
//! - Responsive column and row counts scaling cleanly from compact windows to 4K.

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::engine::{Engine, VisTap};
use crate::model::{
    note_label, LaneRef, Module, Pattern, PatternLane, JAM_ROOT_NAMES, MAX_CHANNELS, NOTE_OFF,
};
use crate::synth::{param_def, SoundModel, SoundParam};
use crate::ui::app::{Action, App, CopyScope, PatternSelection, FOLLOW_PAUSED_HINT};
use crate::ui::fx_assist;
use crate::ui::layout::ScaleMenuAnchor;
use crate::ui::shared::{
    pattern_channel_grid_badge, GROUP_MEMBER_TINT, LANE_EVEN_AMOUNT, PLAY_ROW_NUMBER_GLOW,
};

use crate::ui_gpu::theme::{
    classic_group_accent, font_mono, font_ui_bold, mapped, mix, snap_px, snap_rect, Palette,
};
use crate::ui_gpu::widgets::{
    bevel_button, draw_bevel, draw_checkmark, draw_led_slit, draw_mini_scope, draw_sid_wave_icon,
    draw_triangle_down, draw_triangle_up, popup_backdrop, popup_menu, scroll_wheel_steps,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VoiceKind {
    Acid(usize),
    Sid(usize),
    Sample,
}

/// Detect the primary synth voice (LOOM3 / SID) on channel `ch` for channel-header
/// personality and the contextual 1-row live synth tweak strip.
fn channel_voice_kind(module: &Module, pat: Option<&Pattern>, ch: usize) -> VoiceKind {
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

/// Update one `SoundParam` on an instrument's primary Acid/SID sample recipe
/// (pushing one undo snapshot on drag start so live tweaking stays undoable).
fn set_live_synth_param(
    app: &mut App,
    ins_idx: usize,
    model: SoundModel,
    param: SoundParam,
    value: i32,
    push_undo: bool,
) -> bool {
    if push_undo {
        app.push_module_undo(match model {
            SoundModel::Acid => "Tweak LOOM3",
            SoundModel::Sid => "Tweak SID",
            _ => "Tweak synth",
        });
    }
    let mut eng = app.lock();
    let mut changed = false;
    if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
        if let Some(smp) = ins
            .samples
            .iter_mut()
            .find(|s| s.generator.as_deref().is_some_and(|g| g.model == model))
        {
            if let Some(gen) = smp.generator.as_deref_mut() {
                let old = gen.get_param(param);
                gen.set_param(param, value);
                if gen.get_param(param) != old {
                    changed = true;
                    eng.module.modified = true;
                }
            }
        } else if model == SoundModel::Sid {
            if let Some(sid) = ins.sid.as_mut() {
                let mut tmp = crate::synth::SoundParams::defaults(SoundModel::Sid);
                tmp.sid = *sid;
                let old = tmp.get_param(param);
                tmp.set_param(param, value);
                if tmp.get_param(param) != old {
                    *sid = tmp.sid;
                    changed = true;
                    eng.module.modified = true;
                }
            }
        }
    }
    changed
}

fn pinned_synth_key() -> egui::Id {
    egui::Id::new("lt_pinned_synth_voice")
}

fn diff_flash_key() -> egui::Id {
    egui::Id::new("lt_pattern_diff_flash")
}

#[derive(Clone)]
struct PatternDiffFlash {
    pat_idx: usize,
    cells: Vec<(usize, usize)>,
    expires_at: f64,
}

fn load_diff_flash(
    ctx: &egui::Context,
    pat_idx: usize,
    now: f64,
) -> Option<(Vec<(usize, usize)>, f32)> {
    let flash = ctx.data(|d| d.get_temp::<PatternDiffFlash>(diff_flash_key()))?;
    if flash.pat_idx != pat_idx || now >= flash.expires_at {
        return None;
    }
    let alpha = ((flash.expires_at - now) / 1.4).clamp(0.0, 1.0) as f32;
    Some((flash.cells, alpha))
}

fn cycle_live_synth_wave(app: &mut App, ins_idx: usize, model: SoundModel) -> bool {
    app.push_module_undo(match model {
        SoundModel::Acid => "Cycle LOOM3 wave",
        SoundModel::Sid => "Cycle SID wave",
        _ => "Cycle wave",
    });
    let mut eng = app.lock();
    let mut changed = false;
    if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
        if let Some(smp) = ins
            .samples
            .iter_mut()
            .find(|s| s.generator.as_deref().is_some_and(|g| g.model == model))
        {
            if let Some(gen) = smp.generator.as_deref_mut() {
                match model {
                    SoundModel::Acid => {
                        gen.acid.waveform = if gen.acid.waveform == 0 { 1 } else { 0 };
                        changed = true;
                    }
                    SoundModel::Sid => {
                        gen.sid.waveform = (gen.sid.waveform + 1) % 8;
                        changed = true;
                    }
                    _ => {}
                }
                if changed {
                    eng.module.modified = true;
                }
            }
        } else if model == SoundModel::Sid {
            if let Some(sid) = ins.sid.as_mut() {
                sid.waveform = (sid.waveform + 1) % 8;
                changed = true;
                eng.module.modified = true;
            }
        }
    }
    changed
}

/// Apply a one-click playful "Studio Dice" transform to the active selection or
/// cursor channel, pushing one undo snapshot and flashing changed cells.
fn apply_studio_dice(ctx: &egui::Context, app: &mut App, kind: &str) -> bool {
    use crate::json::Json;
    let now = ctx.input(|i| i.time);
    let seed = ((now * 1000.0) as u64 ^ (app.cursor_row as u64).wrapping_mul(2654435761)) & 0xFFFF;
    let (pat_idx, before_pat, new_pat, changed_cells, msg) = {
        let mut eng = app.lock();
        let pat_idx = app.current_pattern_index(&eng.module);
        let Some(before_pat) = eng.module.pattern_at(pat_idx).cloned() else {
            return false;
        };
        let (r0, r1, c0, c1) = if let Some(sel) = app.pattern_sel {
            if !sel.is_single_cell() {
                sel.bounds()
            } else {
                (
                    0,
                    before_pat.rows.saturating_sub(1),
                    app.cursor_channel,
                    app.cursor_channel,
                )
            }
        } else {
            (
                0,
                before_pat.rows.saturating_sub(1),
                app.cursor_channel,
                app.cursor_channel,
            )
        };
        let channels: Vec<Json> = (c0..=c1).map(|c| Json::int(c as i64)).collect();
        let args = match kind {
            "humanize" => Json::obj(vec![
                ("pattern", Json::int(pat_idx as i64)),
                ("op", Json::str("humanize")),
                ("row_start", Json::int(r0 as i64)),
                ("row_end", Json::int((r1 + 1) as i64)),
                ("channels", Json::Array(channels)),
                ("amount", Json::int(10)),
                ("timing", Json::int(2)),
                ("pan_jitter", Json::int(18)),
                ("seed", Json::int(seed as i64)),
            ]),
            "groove" => Json::obj(vec![
                ("pattern", Json::int(pat_idx as i64)),
                ("op", Json::str("groove")),
                ("row_start", Json::int(r0 as i64)),
                ("row_end", Json::int((r1 + 1) as i64)),
                ("channels", Json::Array(channels)),
                ("swing_ticks", Json::int(2)),
                ("accent_every", Json::int(4)),
                ("accent_offset", Json::int(0)),
                ("accent", Json::int(12)),
                ("ghost_every", Json::int(4)),
                ("ghost_offset", Json::int(2)),
                ("ghost_vel", Json::int(22)),
            ]),
            _ => Json::obj(vec![
                ("pattern", Json::int(pat_idx as i64)),
                ("op", Json::str("diatonic_shift")),
                ("row_start", Json::int(r0 as i64)),
                ("row_end", Json::int((r1 + 1) as i64)),
                ("channels", Json::Array(channels)),
                ("steps", Json::int(if seed % 2 == 0 { 1 } else { -1 })),
            ]),
        };
        let mut session = crate::agent_api::AgentSession::new(eng.module.clone());
        let res = session.call_tool("transform_pattern", &args);
        let Ok(_) = res else {
            return false;
        };
        let Some(after_pat) = session.module.patterns.get(pat_idx).cloned() else {
            return false;
        };
        let mut changed_cells = Vec::new();
        for r in r0..=r1.min(before_pat.rows.saturating_sub(1)) {
            for ch in c0..=c1.min(eng.module.channels.saturating_sub(1)) {
                if before_pat.get(r, ch, eng.module.channels)
                    != after_pat.get(r, ch, eng.module.channels)
                {
                    changed_cells.push((r, ch));
                }
            }
        }
        if changed_cells.is_empty() {
            return false;
        }
        if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
            *p = after_pat.clone();
        }
        eng.module.modified = true;
        let label = match kind {
            "humanize" => "Humanized",
            "groove" => "Grooved",
            _ => "Shifted",
        };
        let msg = format!(
            "Dice {label} {} cell(s) (Ctrl+Z to undo)",
            changed_cells.len()
        );
        (pat_idx, before_pat, after_pat, changed_cells, msg)
    };
    let _ = new_pat;
    app.push_undo_labeled(pat_idx, &before_pat, "studio dice");
    app.set_status(msg);
    if !app.reduced_motion {
        ctx.data_mut(|d| {
            d.insert_temp(
                diff_flash_key(),
                PatternDiffFlash {
                    pat_idx,
                    cells: changed_cells,
                    expires_at: now + 1.4,
                },
            );
        });
        ctx.request_repaint();
    }
    true
}

/// Compact 1-row contextual live tweak strip shown above the Pattern toolbar
/// when the cursor sits on a `LOOM3` acid or `SID` synth channel (or pinned).
fn draw_synth_tweak_strip(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    eng: &Engine,
    voice: VoiceKind,
    pal: &Palette,
    sc: f32,
) -> bool {
    let (ins_idx, model, title, accent, params): (
        usize,
        SoundModel,
        &str,
        Color32,
        &[(SoundParam, &str)],
    ) = match voice {
        VoiceKind::Acid(idx) => (
            idx,
            SoundModel::Acid,
            "LOOM3",
            mapped(app.theme, 0xFF8833),
            &[
                (SoundParam::AcidCutoff, "CUT"),
                (SoundParam::AcidResonance, "RES"),
                (SoundParam::AcidEnvMod, "ENV"),
                (SoundParam::AcidDecay, "DEC"),
                (SoundParam::AcidAccent, "ACC"),
                (SoundParam::AcidDrive, "DRV"),
            ],
        ),
        VoiceKind::Sid(idx) => (
            idx,
            SoundModel::Sid,
            "SID",
            pal.lcyan,
            &[
                (SoundParam::SidCutoff, "CUT"),
                (SoundParam::SidResonance, "RES"),
                (SoundParam::SidPulseWidth, "PW"),
                (SoundParam::SidAttack, "ATK"),
                (SoundParam::SidDecay, "DEC"),
                (SoundParam::SidRelease, "REL"),
            ],
        ),
        VoiceKind::Sample => return false,
    };

    let Some(ins) = eng.module.instruments.get(ins_idx) else {
        return false;
    };
    let current_params = ins
        .samples
        .iter()
        .find_map(|s| s.generator.as_deref().filter(|g| g.model == model))
        .cloned()
        .or_else(|| {
            if model == SoundModel::Sid {
                ins.sid.map(|sid| {
                    let mut sp = crate::synth::SoundParams::defaults(SoundModel::Sid);
                    sp.sid = sid;
                    sp
                })
            } else {
                None
            }
        });
    let Some(sp) = current_params else {
        return false;
    };

    let mut dirty = false;
    let p = ui.painter();
    let strip_bg = mix(
        pal.panel_bg2,
        accent,
        if pal.is_light { 0.08 } else { 0.12 },
    );
    p.rect_filled(rect, 0.0, strip_bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, mix(pal.panel_line, accent, 0.55)),
    );
    p.rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
        0.0,
        accent,
    );

    let fs = (9.5 * sc).clamp(8.5, 11.5);
    let badge_w = (44.0 * sc).round();
    let badge_r = Rect::from_min_size(
        Pos2::new(rect.min.x + 6.0, rect.min.y + 3.0),
        Vec2::new(badge_w, (rect.height() - 6.0).max(10.0)),
    );
    p.rect_filled(badge_r, 0.0, accent);
    p.text(
        badge_r.center(),
        Align2::CENTER_CENTER,
        title,
        font_ui_bold(fs),
        if pal.is_light { pal.bg } else { pal.black },
    );

    // WAVE toggle chip (LOOM3: SAW/SQR, SID: 8 waveforms)
    let wave_label: &str = match model {
        SoundModel::Acid => {
            if sp.acid.waveform == 0 {
                "SAW"
            } else {
                "SQR"
            }
        }
        SoundModel::Sid => {
            const SID_SHORT: [&str; 8] = ["TRI", "SAW", "S+T", "PLS", "P+T", "P+S", "ALL", "NOI"];
            SID_SHORT[(sp.sid.waveform as usize) % 8]
        }
        _ => "---",
    };
    let wave_r = Rect::from_min_size(
        Pos2::new(badge_r.max.x + 4.0, rect.min.y + 3.0),
        Vec2::new((34.0 * sc).round(), (rect.height() - 6.0).max(10.0)),
    );
    let wave_resp = ui.interact(
        wave_r,
        ui.id().with(("pat_synth_wave", ins_idx)),
        Sense::click(),
    );
    p.rect_filled(
        wave_r,
        0.0,
        if wave_resp.hovered() {
            mix(pal.btn_bg, accent, 0.25)
        } else {
            pal.scope_bg
        },
    );
    p.rect_stroke(wave_r, 0.0, Stroke::new(1.0_f32, accent));
    p.text(
        wave_r.center(),
        Align2::CENTER_CENTER,
        wave_label,
        font_mono((fs - 0.5).max(8.0)),
        accent,
    );
    if wave_resp.hovered() {
        app.hover_hint = Some(format!("Click to cycle {title} waveform"));
    }
    let wave_clicked = wave_resp.clicked();

    // PIN toggle on the right end so the strip stays open across channels.
    let pinned = ui
        .ctx()
        .data(|d| d.get_temp::<Option<VoiceKind>>(pinned_synth_key()))
        .flatten()
        == Some(voice);
    let pin_w = (32.0 * sc).round();
    let pin_r = Rect::from_min_size(
        Pos2::new(rect.max.x - pin_w - 5.0, rect.min.y + 3.0),
        Vec2::new(pin_w, (rect.height() - 6.0).max(10.0)),
    );
    let pin_resp = ui.interact(
        pin_r,
        ui.id().with(("pat_synth_pin", ins_idx)),
        Sense::click(),
    );
    p.rect_filled(
        pin_r,
        0.0,
        if pinned {
            accent
        } else if pin_resp.hovered() {
            pal.btn_bg_hover
        } else {
            pal.btn_bg
        },
    );
    p.rect_stroke(
        pin_r,
        0.0,
        Stroke::new(1.0_f32, if pinned { accent } else { pal.panel_line_dim }),
    );
    p.text(
        pin_r.center(),
        Align2::CENTER_CENTER,
        "PIN",
        font_ui_bold((fs - 1.0).max(7.5)),
        if pinned {
            if pal.is_light {
                pal.bg
            } else {
                pal.black
            }
        } else {
            pal.lgray
        },
    );
    if pin_resp.hovered() {
        app.hover_hint = Some(if pinned {
            "Unpin synth strip (follow cursor channel)".into()
        } else {
            "Pin synth strip open while browsing other channels".into()
        });
    }
    if pin_resp.clicked() {
        ui.ctx().data_mut(|d| {
            if pinned {
                d.remove::<Option<VoiceKind>>(pinned_synth_key());
            } else {
                d.insert_temp(pinned_synth_key(), Some(voice));
            }
        });
        dirty = true;
    }

    let start_x = wave_r.max.x + 8.0;
    let avail = (pin_r.min.x - start_x - 6.0).max(120.0);
    let slot_w = (avail / params.len() as f32).floor();
    let mut pending_edit: Option<(SoundParam, i32, bool)> = None;

    for (i, &(param, short)) in params.iter().enumerate() {
        let def = param_def(param);
        let cur = sp.get_param(param).clamp(def.min, def.max);
        let span = (def.max - def.min).max(1) as f32;
        let frac = (cur - def.min) as f32 / span;
        let sx = start_x + i as f32 * slot_w;
        let lbl_w = (26.0 * sc).round();
        let val_w = (28.0 * sc).round();
        let bar_x = sx + lbl_w;
        let bar_w = (slot_w - lbl_w - val_w - 8.0).max(20.0);
        let bar_h = (rect.height() - 8.0).clamp(8.0, 14.0);
        let bar_r = Rect::from_min_size(
            Pos2::new(bar_x, rect.center().y - bar_h * 0.5),
            Vec2::new(bar_w, bar_h),
        );

        let p = ui.painter();
        p.text(
            Pos2::new(sx, rect.center().y),
            Align2::LEFT_CENTER,
            short,
            font_ui_bold((fs - 0.5).max(8.0)),
            pal.lgray,
        );
        p.rect_filled(bar_r, 0.0, pal.scope_bg);
        p.rect_stroke(bar_r, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
        if frac > 0.0 {
            let fill_r = Rect::from_min_size(
                Pos2::new(bar_r.min.x + 1.0, bar_r.min.y + 1.0),
                Vec2::new(
                    ((bar_r.width() - 2.0) * frac).max(1.0),
                    (bar_r.height() - 2.0).max(1.0),
                ),
            );
            p.rect_filled(fill_r, 0.0, accent);
        }
        p.text(
            Pos2::new(bar_r.max.x + 3.0, rect.center().y),
            Align2::LEFT_CENTER,
            format!("{cur}"),
            font_mono((fs - 0.5).max(8.0)),
            pal.white,
        );

        let resp = ui.interact(
            bar_r,
            ui.id().with(("pat_synth_strip", ins_idx, i)),
            Sense::click_and_drag(),
        );
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            app.hover_hint = Some(format!("{title} {} — drag to tweak live", def.label));
        }
        if resp.dragged() || resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let nf = ((pos.x - bar_r.min.x) / bar_r.width().max(1.0)).clamp(0.0, 1.0);
                let nv = (def.min as f32 + nf * span).round() as i32;
                pending_edit = Some((param, nv, resp.drag_started() || resp.clicked()));
            }
        }
    }

    if wave_clicked {
        dirty |= cycle_live_synth_wave(app, ins_idx, model);
    }
    if let Some((param, nv, push_undo)) = pending_edit {
        dirty |= set_live_synth_param(app, ins_idx, model, param, nv, push_undo);
    }
    dirty
}

const CHAR_OFFS: [f32; 10] = [0.0, 1.0, 2.0, 3.25, 4.25, 5.5, 6.5, 7.75, 8.75, 9.75];

/// Map an effect number/parameter to its theme-mapped FX Assist category color.
fn effect_category_color(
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

/// Compute aggregate live activity level (`0.0..=1.0`) for each channel group,
/// matching classic `src/ui/render/pattern/header.rs:99-117`.
fn compute_group_levels(eng: &Engine, module: &Module) -> Vec<f32> {
    let mut levels = vec![0.0f32; module.channel_groups.len()];
    if !eng.playing {
        return levels;
    }
    for (gi, g) in module.channel_groups.iter().enumerate() {
        let end = g.start.saturating_add(g.count).min(module.channels);
        let mut level = 0.0f32;
        for ch in g.start..end {
            if eng.is_muted_by_user(ch) {
                continue;
            }
            level = level.max(eng.vu_l[ch].max(eng.vu_r[ch]));
        }
        levels[gi] = level.clamp(0.0, 1.0);
    }
    levels
}

/// Adjust `app.scroll_channel` so `ch` is visible within `vis_cols` lanes.
fn ensure_channel_visible_gpu(
    app: &mut App,
    lanes: &[PatternLane],
    ch: usize,
    max_vis_cols: usize,
) {
    let Some(lane_idx) = lanes
        .iter()
        .position(|lane| matches!(lane, PatternLane::Channel(c) if *c == ch))
    else {
        return;
    };
    let max_scroll = lanes.len().saturating_sub(max_vis_cols);
    let mut scroll = app.scroll_channel.min(max_scroll);
    if lane_idx < scroll {
        scroll = lane_idx;
    } else if lane_idx >= scroll + max_vis_cols {
        scroll = lane_idx + 1 - max_vis_cols;
    }
    app.scroll_channel = scroll.min(max_scroll);
}

/// Adjust `app.scroll_row` so `row` is visible within `vis_rows`.
fn ensure_row_visible_gpu(app: &mut App, row: usize, rows: usize, vis_rows: usize) {
    let max_scroll = rows.saturating_sub(vis_rows);
    let mut scroll = app.scroll_row.min(max_scroll);
    if row < scroll {
        scroll = row;
    } else if row >= scroll + vis_rows {
        scroll = row + 1 - vis_rows;
    }
    app.scroll_row = scroll.min(max_scroll);
}

/// Draw the native Pattern editor + channel scrollbar + bottom tools bar into `rect`.
pub fn draw_pattern_screen(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) -> bool {
    let mut dirty = false;
    let gap = 3.0;
    let wrap_tools = rect.width() < 760.0 * sc;
    let row_h_tb = (25.0 * sc).round();
    let tools_h = if wrap_tools {
        row_h_tb * 2.0 - 2.0
    } else {
        row_h_tb
    };
    let hscroll_h = (16.0 * sc).round();

    let module = &eng.module;
    let lanes = module.pattern_lanes();
    let grouped = !module.channel_groups.is_empty();
    let pat_idx = app.current_pattern_index(module);
    let pinned_voice = ui
        .ctx()
        .data(|d| d.get_temp::<Option<VoiceKind>>(pinned_synth_key()))
        .flatten()
        .filter(|v| match *v {
            VoiceKind::Acid(idx) | VoiceKind::Sid(idx) => idx < module.instruments.len(),
            VoiceKind::Sample => false,
        });
    let active_voice = pinned_voice.unwrap_or_else(|| {
        channel_voice_kind(module, module.pattern_at(pat_idx), app.cursor_channel)
    });
    let strip_h = if matches!(active_voice, VoiceKind::Acid(_) | VoiceKind::Sid(_)) {
        (22.0 * sc).round()
    } else {
        0.0
    };
    let gutter_w = (44.0 * sc).round();
    let min_ch_w = (116.0 * sc).round();
    // Wide enough to double as a VS Code-style 2D note minimap + scrollbar.
    let vscroll_w = (24.0 * sc).round();
    // Keep exact same avail_w calculation as draw_pattern_grid (no 1px mismatch).
    let avail_w = (rect.width() - 1.0 - vscroll_w - gutter_w).max(min_ch_w);
    let max_vis_cols = (avail_w / min_ch_w).floor().max(1.0) as usize;

    let tools_rect = Rect::from_min_size(
        Pos2::new(rect.min.x, rect.max.y - tools_h),
        Vec2::new(rect.width(), tools_h),
    );
    let strip_rect = if strip_h > 0.0 {
        Rect::from_min_size(
            Pos2::new(rect.min.x, tools_rect.min.y - gap - strip_h),
            Vec2::new(rect.width(), strip_h),
        )
    } else {
        Rect::NOTHING
    };
    let hscroll_y = if strip_h > 0.0 {
        strip_rect.min.y - gap - hscroll_h
    } else {
        tools_rect.min.y - gap - hscroll_h
    };
    let hscroll_rect = Rect::from_min_size(
        Pos2::new(rect.min.x, hscroll_y),
        Vec2::new(rect.width(), hscroll_h),
    );
    let grid_rect = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, hscroll_rect.min.y - gap));

    dirty |= draw_pattern_grid(
        ui,
        grid_rect,
        app,
        eng,
        pal,
        sc,
        gutter_w,
        min_ch_w,
        vscroll_w,
        max_vis_cols,
    );
    dirty |= draw_channel_scrollbar(
        ui,
        hscroll_rect,
        app,
        lanes.len(),
        max_vis_cols,
        grouped,
        pal,
        sc,
    );
    if strip_h > 0.0 {
        dirty |= draw_synth_tweak_strip(ui, strip_rect, app, eng, active_voice, pal, sc);
    }
    dirty |= draw_tools_bar(ui, tools_rect, app, eng, pal, sc, wrap_tools);
    dirty
}

#[allow(clippy::too_many_arguments)]
fn draw_pattern_grid(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
    gutter_w: f32,
    min_ch_w: f32,
    vscroll_w: f32,
    max_vis_cols: usize,
) -> bool {
    let mut dirty = false;
    let mut pending_action: Option<Action> = None;
    let p = ui.painter().clone();
    p.rect_filled(rect, 0.0, pal.panel_bg);
    p.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, pal.panel_line));

    let module = &eng.module;
    let pat_idx = app.current_pattern_index(module);
    let pat_opt = module.pattern_at(pat_idx);
    let rows = pat_opt.map(|pt| pt.rows.max(1)).unwrap_or(0);
    let lanes = module.pattern_lanes();
    let group_levels = compute_group_levels(eng, module);

    let row_h = (18.5 * sc).clamp(15.0, 24.0).round();
    let grp_h = (18.0 * sc).round();
    let ch_hdr_h = (19.0 * sc).round();
    let mono_fs = (11.5 * sc).clamp(10.0, 15.0);
    let ui_fs = (10.5 * sc).clamp(9.5, 13.0);

    let grid_right = rect.max.x - 1.0 - vscroll_w;
    let avail_w = (grid_right - (rect.min.x + gutter_w)).max(min_ch_w);
    let max_scroll_ch = lanes.len().saturating_sub(max_vis_cols);
    let scroll_ch = app.scroll_channel.min(max_scroll_ch);
    let vis_cols = max_vis_cols.min(lanes.len().saturating_sub(scroll_ch).max(1));
    let ch_w = (avail_w / vis_cols as f32).floor();

    let hdr_top = rect.min.y + 1.0;
    let ch_top = hdr_top + grp_h;
    let rows_top = ch_top + ch_hdr_h;
    let rows_bottom = rect.max.y - 1.0;
    let rows_h = (rows_bottom - rows_top).max(row_h);
    let vis_rows = (rows_h / row_h).floor().max(1.0) as usize;
    let ppp = ui.ctx().pixels_per_point();
    let shift_down = ui.input(|i| i.modifiers.shift);

    // ── Group banner row ────────────────────────────────────────────────
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.min.x + 1.0, hdr_top),
            Vec2::new(rect.width() - 2.0, grp_h),
        ),
        0.0,
        mapped(app.theme, 0x000014),
    );
    p.line_segment(
        [
            Pos2::new(rect.min.x + 1.0, ch_top - 0.5),
            Pos2::new(rect.max.x - 1.0, ch_top - 0.5),
        ],
        Stroke::new(1.0_f32, pal.panel_line_dim),
    );
    if !module.channel_groups.is_empty() {
        p.text(
            Pos2::new(rect.min.x + 5.0, hdr_top + grp_h * 0.5),
            Align2::LEFT_CENTER,
            "GRP",
            font_ui_bold(ui_fs - 1.0),
            pal.lblue,
        );
    }

    // Expanded group spanning banners matching classic header.rs:297-395.
    for (gi, group) in module.channel_groups.iter().enumerate() {
        if group.collapsed || group.count == 0 {
            continue;
        }
        let start = group.start.min(module.channels);
        let end = group.start.saturating_add(group.count).min(module.channels);
        if start >= end {
            continue;
        }
        let mut first_slot: Option<usize> = None;
        let mut last_slot: Option<usize> = None;
        for slot in 0..vis_cols {
            if let Some(PatternLane::Channel(ch)) = lanes.get(scroll_ch + slot).copied() {
                if (start..end).contains(&ch) {
                    first_slot.get_or_insert(slot);
                    last_slot = Some(slot);
                }
            }
        }
        let (Some(first), Some(last)) = (first_slot, last_slot) else {
            continue;
        };
        let x0 = rect.min.x + gutter_w + first as f32 * ch_w;
        let x1 = (rect.min.x + gutter_w + (last + 1) as f32 * ch_w - 2.0).min(grid_right);
        let w = x1 - x0;
        if w <= 2.0 {
            continue;
        }
        let selected = app.selected_group == Some(gi);
        let accent = classic_group_accent(app.theme, gi);
        let lvl = group_levels.get(gi).copied().unwrap_or(0.0);
        let base_bg = if selected {
            mapped(app.theme, 0x1B2A55)
        } else {
            mapped(app.theme, 0x0E1C33)
        };
        let bg = mix(base_bg, accent, 0.16 + lvl * 0.20);
        let border_col = if selected {
            pal.yellow
        } else {
            mix(accent, pal.black, 0.40)
        };
        let b_rect = Rect::from_min_size(Pos2::new(x0, hdr_top + 1.0), Vec2::new(w, grp_h - 2.0));
        p.rect_filled(b_rect, 0.0, bg);
        p.rect_stroke(b_rect, 0.0, Stroke::new(1.0_f32, border_col));

        let arrow_col = if selected { pal.yellow } else { accent };
        draw_triangle_down(
            &p,
            Pos2::new(b_rect.min.x + 8.0 * sc, b_rect.center().y),
            (ui_fs * 0.72).clamp(6.0, 9.5),
            arrow_col,
        );

        let group_grid =
            crate::grid::overlapping_grid(module, group.start, group.count, None).map(|gidx| {
                let is_acid = crate::grid::grid_is_acid(module, &module.grids[gidx]);
                (gidx, is_acid)
            });
        let mut right = b_rect.max.x - 3.0;
        let mut badge_hit: Option<Rect> = None;
        if let Some((gidx, is_acid)) = group_grid {
            let badge_accent = if is_acid {
                mapped(app.theme, 0xFF8833)
            } else {
                pal.lcyan
            };
            let badge_bg = if is_acid {
                mapped(app.theme, 0x331600)
            } else {
                mapped(app.theme, 0x062834)
            };
            let tag = if is_acid { "L3" } else { "GR" };
            let bw = (22.0 * sc).round();
            if right - bw > b_rect.min.x + 14.0 * sc {
                let br = Rect::from_min_size(
                    Pos2::new(right - bw, b_rect.min.y + 1.0),
                    Vec2::new(bw, b_rect.height() - 2.0),
                );
                p.rect_filled(br, 0.0, badge_bg);
                p.rect_stroke(br, 0.0, Stroke::new(1.0_f32, badge_accent));
                p.text(
                    br.center(),
                    Align2::CENTER_CENTER,
                    tag,
                    font_ui_bold((ui_fs - 2.0).max(8.0)),
                    badge_accent,
                );
                if ui
                    .interact(br, ui.id().with(("grp_band_grid", gi)), Sense::click())
                    .clicked()
                {
                    pending_action = Some(Action::GridOpenAt(gidx));
                }
                badge_hit = Some(br);
                right = br.min.x - 4.0;
            }
        }

        // 5-segment horizontal green/yellow/red aggregate meter.
        const SEGMENTS: usize = 5;
        let seg_w = (4.0 * sc).round().max(3.0);
        let seg_gap = (1.5 * sc).round().max(1.0);
        let meter_w = SEGMENTS as f32 * (seg_w + seg_gap) - seg_gap;
        let meter_x = right - meter_w;
        if meter_x > b_rect.min.x + 15.0 * sc {
            let lit = (lvl * SEGMENTS as f32).round() as usize;
            let unlit = mix(mapped(app.theme, 0x081420), accent, 0.12);
            for s in 0..SEGMENTS {
                let frac = (s as f32 + 0.5) / SEGMENTS as f32;
                let col = if s < lit {
                    if frac > 0.80 {
                        pal.lred
                    } else if frac > 0.55 {
                        pal.yellow
                    } else {
                        pal.lgreen
                    }
                } else {
                    unlit
                };
                let sr = Rect::from_min_size(
                    Pos2::new(meter_x + s as f32 * (seg_w + seg_gap), b_rect.min.y + 2.0),
                    Vec2::new(seg_w, (b_rect.height() - 4.0).max(3.0)),
                );
                p.rect_filled(sr, 0.0, col);
            }
            right = meter_x - 4.0;
        }

        let name_x = b_rect.min.x + 15.0 * sc;
        if right > name_x {
            let name_clip = Rect::from_min_max(
                Pos2::new(name_x, b_rect.min.y),
                Pos2::new(right, b_rect.max.y),
            );
            p.with_clip_rect(name_clip).text(
                Pos2::new(name_x, b_rect.center().y),
                Align2::LEFT_CENTER,
                &group.name,
                font_ui_bold(ui_fs - 0.5),
                if selected { pal.yellow } else { pal.white },
            );
        }

        let body_max_x = badge_hit.map_or(b_rect.max.x, |br| br.min.x - 1.0);
        let arrow_r = Rect::from_min_max(
            b_rect.min,
            Pos2::new((b_rect.min.x + 14.0 * sc).min(body_max_x), b_rect.max.y),
        );
        let body_r = Rect::from_min_max(
            Pos2::new(arrow_r.max.x, b_rect.min.y),
            Pos2::new(body_max_x, b_rect.max.y),
        );
        if ui
            .interact(arrow_r, ui.id().with(("grp_band_fold", gi)), Sense::click())
            .clicked()
        {
            pending_action = Some(Action::GroupToggle(gi));
        }
        if body_r.width() > 2.0
            && ui
                .interact(body_r, ui.id().with(("grp_band_body", gi)), Sense::click())
                .clicked()
        {
            pending_action = Some(if shift_down {
                Action::GroupMute(gi)
            } else {
                Action::GroupSelect(gi)
            });
        }
    }

    // ── Channel header row ──────────────────────────────────────────────
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.min.x + 1.0, ch_top),
            Vec2::new(rect.width() - 2.0, ch_hdr_h),
        ),
        0.0,
        pal.panel_bg2,
    );
    p.line_segment(
        [
            Pos2::new(rect.min.x + 1.0, rows_top - 0.5),
            Pos2::new(rect.max.x - 1.0, rows_top - 0.5),
        ],
        Stroke::new(1.0_f32, pal.panel_line),
    );
    p.text(
        Pos2::new(rect.min.x + 5.0, ch_top + ch_hdr_h * 0.5),
        Align2::LEFT_CENTER,
        "ROW",
        font_ui_bold(ui_fs - 1.0),
        pal.lblue,
    );

    let header_slot = app
        .selected_order
        .min(module.orders.len().saturating_sub(1));

    for slot in 0..vis_cols {
        let Some(lane) = lanes.get(scroll_ch + slot).copied() else {
            break;
        };
        let x0 = snap_px(rect.min.x + gutter_w + slot as f32 * ch_w, ppp);
        let x1 = snap_px(rect.min.x + gutter_w + (slot + 1) as f32 * ch_w, ppp);
        p.line_segment(
            [Pos2::new(x0, ch_top), Pos2::new(x0, rows_bottom)],
            Stroke::new(1.0_f32, pal.panel_line_dim),
        );
        match lane {
            PatternLane::Channel(ch) => {
                let hdr_r =
                    Rect::from_min_max(Pos2::new(x0, ch_top), Pos2::new(x1 - 1.0, rows_top - 1.0));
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
                        p.rect_stroke(br, 0.0, Stroke::new(1.0_f32, accent));
                        p.text(
                            br.center(),
                            Align2::CENTER_CENTER,
                            if is_acid { "L3" } else { "GR" },
                            font_ui_bold((ui_fs - 2.5).max(8.0)),
                            accent,
                        );
                        if ui
                            .interact(br, ui.id().with(("ch_hdr_grid", ch)), Sense::click())
                            .clicked()
                        {
                            pending_action = Some(Action::GridOpenAt(gidx));
                            badge_clicked = true;
                        }
                        info_x = br.max.x + 3.0;
                    }
                }

                // Right-of-CHxx slot: LaneRef override badge > explicit MUTE/SOLO badge > 5-seg VU meter.
                let lane_ref = if app.pattern_edit.is_some() {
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
                    let level = if eng.playing {
                        eng.vu_l[ch].max(eng.vu_r[ch])
                    } else {
                        0.0
                    };
                    let voice = channel_voice_kind(module, pat_opt, ch);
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
                                            Pos2::new(
                                                icon_r.min.x + 1.0,
                                                icon_r.max.y - 1.0 - ch_h,
                                            ),
                                            Vec2::new(bw, ch_h),
                                        ),
                                        0.0,
                                        glow,
                                    );
                                    p.rect_filled(
                                        Rect::from_min_size(
                                            Pos2::new(
                                                icon_r.min.x + 2.0 + bw,
                                                icon_r.max.y - 1.0 - rs_h,
                                            ),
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
                                    let pad_col = if level > 0.42 && !app.reduced_motion {
                                        pal.yellow
                                    } else if level > 0.12 {
                                        pal.lgreen
                                    } else {
                                        mix(pal.panel_line_dim, pal.scope_bg, 0.45)
                                    };
                                    p.rect_filled(pad_r, 0.0, pad_col);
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

                if !badge_clicked
                    && ui
                        .interact(hdr_r, ui.id().with(("ch_hdr", ch)), Sense::click())
                        .clicked()
                {
                    app.selected_group = None;
                    app.cursor_channel = ch;
                    ensure_channel_visible_gpu(app, &lanes, ch, max_vis_cols);
                    dirty = true;
                    if shift_down {
                        pending_action = Some(Action::ChannelMute(ch));
                    } else if rows > 0 {
                        let last_row = rows.saturating_sub(1);
                        app.pattern_sel = Some(PatternSelection {
                            anchor_row: 0,
                            anchor_ch: ch,
                            row: last_row,
                            ch,
                        });
                        app.pattern_drag_active = false;
                        app.pattern_drag_moved = false;
                        app.pattern_row_drag = false;
                        let solo_status = {
                            let mut e = app.lock();
                            if e.transport_playing() {
                                let ch_count = e.module.channels.min(MAX_CHANNELS);
                                let already_sole = e.solo[ch]
                                    && e.solo
                                        .iter()
                                        .take(ch_count)
                                        .enumerate()
                                        .all(|(i, &s)| i == ch || !s);
                                e.clear_solo();
                                if already_sole {
                                    Some(format!("Selected CH{:02} - all channels playing", ch + 1))
                                } else {
                                    e.set_channel_solo(ch, true);
                                    e.set_channel_mute(ch, false);
                                    Some(format!(
                                        "Solo CH{:02} (click again for all channels)",
                                        ch + 1
                                    ))
                                }
                            } else {
                                None
                            }
                        };
                        app.set_status(solo_status.unwrap_or_else(|| {
                            format!(
                                "Selected track CH{:02} ({} rows) - Ctrl+C copy",
                                ch + 1,
                                rows
                            )
                        }));
                    }
                }
            }
            PatternLane::Group(gi) => {
                let Some(group) = module.channel_groups.get(gi) else {
                    continue;
                };
                let hdr_r =
                    Rect::from_min_max(Pos2::new(x0, ch_top), Pos2::new(x1 - 2.0, rows_top - 1.0));
                let selected = app.selected_group == Some(gi);
                let accent = classic_group_accent(app.theme, gi);
                let lvl = group_levels.get(gi).copied().unwrap_or(0.0);
                let base_bg = if selected {
                    mapped(app.theme, 0x1B2A55)
                } else if group.collapsed {
                    mapped(app.theme, 0x0A1424)
                } else {
                    mapped(app.theme, 0x0E1C33)
                };
                let bg = mix(base_bg, accent, 0.10 + lvl * 0.20);
                p.rect_filled(hdr_r, 0.0, bg);
                p.rect_stroke(
                    hdr_r,
                    0.0,
                    Stroke::new(
                        1.0_f32,
                        if selected {
                            pal.yellow
                        } else {
                            mix(accent, pal.black, 0.45)
                        },
                    ),
                );
                let arrow_col = if selected {
                    pal.yellow
                } else if group.collapsed {
                    mix(accent, pal.black, 0.30)
                } else {
                    accent
                };
                p.text(
                    Pos2::new(hdr_r.min.x + 4.0, hdr_r.center().y),
                    Align2::LEFT_CENTER,
                    if group.collapsed { ">" } else { "v" },
                    font_ui_bold(ui_fs - 0.5),
                    arrow_col,
                );
                let group_grid =
                    crate::grid::overlapping_grid(module, group.start, group.count, None).map(
                        |gidx| {
                            let is_acid = crate::grid::grid_is_acid(module, &module.grids[gidx]);
                            (gidx, is_acid)
                        },
                    );
                let mut body_max_x = hdr_r.max.x;
                if let Some((gidx, is_acid)) = group_grid {
                    let b_accent = if is_acid {
                        mapped(app.theme, 0xFF8833)
                    } else {
                        pal.lcyan
                    };
                    let b_bg = if is_acid {
                        mapped(app.theme, 0x331600)
                    } else {
                        mapped(app.theme, 0x062834)
                    };
                    let bw = (22.0 * sc).round();
                    let br = Rect::from_min_size(
                        Pos2::new(hdr_r.max.x - bw - 2.0, hdr_r.min.y + 2.0),
                        Vec2::new(bw, (hdr_r.height() - 4.0).max(10.0)),
                    );
                    p.rect_filled(br, 0.0, b_bg);
                    p.rect_stroke(br, 0.0, Stroke::new(1.0_f32, b_accent));
                    p.text(
                        br.center(),
                        Align2::CENTER_CENTER,
                        if is_acid { "L3" } else { "GR" },
                        font_ui_bold((ui_fs - 2.5).max(8.0)),
                        b_accent,
                    );
                    if ui
                        .interact(br, ui.id().with(("grp_lane_grid", gi)), Sense::click())
                        .clicked()
                    {
                        pending_action = Some(Action::GridOpenAt(gidx));
                    }
                    body_max_x = br.min.x - 2.0;
                }
                let name_x = hdr_r.min.x + 14.0 * sc;
                if body_max_x > name_x {
                    let name_clip = Rect::from_min_max(
                        Pos2::new(name_x, hdr_r.min.y),
                        Pos2::new(body_max_x, hdr_r.max.y),
                    );
                    p.with_clip_rect(name_clip).text(
                        Pos2::new(name_x, hdr_r.center().y),
                        Align2::LEFT_CENTER,
                        &group.name,
                        font_ui_bold(ui_fs - 0.5),
                        if selected { pal.yellow } else { pal.white },
                    );
                }
                let arrow_r = Rect::from_min_max(
                    hdr_r.min,
                    Pos2::new((hdr_r.min.x + 14.0 * sc).min(body_max_x), hdr_r.max.y),
                );
                let body_r = Rect::from_min_max(
                    Pos2::new(arrow_r.max.x, hdr_r.min.y),
                    Pos2::new(body_max_x, hdr_r.max.y),
                );
                if ui
                    .interact(arrow_r, ui.id().with(("grp_lane_fold", gi)), Sense::click())
                    .clicked()
                {
                    pending_action = Some(Action::GroupToggle(gi));
                }
                if body_r.width() > 2.0
                    && ui
                        .interact(body_r, ui.id().with(("grp_lane_body", gi)), Sense::click())
                        .clicked()
                {
                    pending_action = Some(if shift_down {
                        Action::GroupMute(gi)
                    } else {
                        Action::GroupSelect(gi)
                    });
                }
            }
        }
    }

    // Group member outer rails extended across the channel header row (header.rs:647-653).
    draw_group_member_rails_gpu(
        &p,
        module,
        &lanes,
        scroll_ch,
        vis_cols,
        rect.min.x + gutter_w,
        ch_w,
        ch_top,
        rows_top,
        ppp,
        app.theme,
        pal.black,
    );

    // ── Empty pattern state (still shows headers, toolbar, scrollbar) ───
    let Some(pat) = pat_opt else {
        let rows_rect = Rect::from_min_max(
            Pos2::new(rect.min.x + 1.0, rows_top),
            Pos2::new(grid_right, rows_bottom),
        );
        p.rect_filled(rows_rect, 0.0, pal.black);
        p.text(
            rows_rect.center(),
            Align2::CENTER_CENTER,
            "Empty pattern",
            font_ui_bold(ui_fs + 1.0),
            pal.dgray,
        );
        if vscroll_w > 2.0 {
            let track_r = Rect::from_min_max(
                Pos2::new(grid_right + 1.0, rows_top),
                Pos2::new(rect.max.x - 1.0, rows_bottom),
            );
            p.rect_filled(track_r, 0.0, pal.scope_bg);
            p.rect_stroke(track_r, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
        }
        if let Some(a) = pending_action {
            app.execute_action(a);
            dirty = true;
        }
        return dirty;
    };

    // ── Pattern rows interaction (wheel scrolling with accumulator) ─────
    let grid_interact_rect = Rect::from_min_max(
        Pos2::new(rect.min.x + 1.0, rows_top),
        Pos2::new(grid_right, rows_bottom),
    );
    let grid_resp = ui.allocate_rect(grid_interact_rect, Sense::click_and_drag());
    if grid_resp.hovered() {
        let (scroll_x, scroll_y) = ui.input(|i| (i.smooth_scroll_delta.x, i.smooth_scroll_delta.y));
        if shift_down && scroll_y.abs() > 0.01 && max_scroll_ch > 0 {
            let steps = scroll_wheel_steps(ui, "pat_grid_sx", -scroll_y);
            if steps != 0 {
                app.scroll_channel =
                    (scroll_ch as i32 + steps).clamp(0, max_scroll_ch as i32) as usize;
                dirty = true;
            }
        } else if scroll_x.abs() > 0.01 && max_scroll_ch > 0 {
            let steps = scroll_wheel_steps(ui, "pat_grid_x", -scroll_x);
            if steps != 0 {
                app.scroll_channel =
                    (scroll_ch as i32 + steps).clamp(0, max_scroll_ch as i32) as usize;
                dirty = true;
            }
        } else if scroll_y.abs() > 0.01 {
            let steps = scroll_wheel_steps(ui, "pat_grid_y", -scroll_y);
            if steps != 0 {
                let max_sr = rows.saturating_sub(vis_rows) as i32;
                let next = (app.scroll_row as i32 + steps * 2).clamp(0, max_sr) as usize;
                if next != app.scroll_row {
                    app.scroll_row = next;
                    if eng.transport_playing() && app.follow_playback {
                        app.follow_playback = false;
                        app.set_status(FOLLOW_PAUSED_HINT);
                    }
                    dirty = true;
                }
            }
        }
    }

    // ── Pattern rows (continuous centered smooth-follow like v1.1.3) ────
    let playing_here = eng.transport_playing() && eng.pattern_index == pat_idx;
    let center_slot = vis_rows / 2;
    let centered_follow = playing_here && app.follow_playback;
    let progress = if !playing_here || eng.paused {
        0.0
    } else {
        eng.row_progress()
    };
    let scroll_f: f32 = if centered_follow {
        eng.row as f32 + progress - center_slot as f32
    } else {
        app.scroll_row.min(rows.saturating_sub(1)) as f32
    };
    let view_top = scroll_f.floor() as i32;
    let sub_px = (scroll_f - view_top as f32) * row_h;

    let (prev_pat_idx, next_pat_idx) = if centered_follow {
        match eng.mode {
            crate::engine::PlayMode::Pattern | crate::engine::PlayMode::Jam => {
                (Some(pat_idx), Some(pat_idx))
            }
            crate::engine::PlayMode::Song => {
                let orders = &module.orders;
                if orders.is_empty() {
                    (None, None)
                } else {
                    let len = orders.len();
                    let pos = eng.song_pos.min(len - 1);
                    let restart = (module.restart_pos as usize).min(len - 1);
                    let prev_pos = if pos > 0 {
                        Some(pos - 1)
                    } else if restart == 0 {
                        Some(len - 1)
                    } else {
                        None
                    };
                    let next_pos = if pos + 1 < len {
                        Some(pos + 1)
                    } else {
                        Some(restart)
                    };
                    let resolve = |op: Option<usize>| {
                        op.and_then(|p| {
                            let pi = orders[p] as usize;
                            module.pattern_at(pi).filter(|pt| pt.rows > 0).map(|_| pi)
                        })
                    };
                    (resolve(prev_pos), resolve(next_pos))
                }
            }
        }
    } else {
        (None, None)
    };

    let char_step = (mono_fs * 0.66).round().max(6.5);

    let row_at_y = |py: f32| -> Option<usize> {
        if py < rows_top || py >= rows_bottom {
            return None;
        }
        let gidx = view_top + ((py - rows_top + sub_px) / row_h).floor() as i32;
        (gidx >= 0 && (gidx as usize) < rows).then_some(gidx as usize)
    };
    let cell_at_pos = |pos: Pos2| -> Option<(usize, usize, usize)> {
        let row = row_at_y(pos.y)?;
        let gx0 = rect.min.x + gutter_w;
        if pos.x < gx0 || pos.x >= grid_right {
            return None;
        }
        let slot = ((pos.x - gx0) / ch_w).floor() as usize;
        if slot >= vis_cols {
            return None;
        }
        let PatternLane::Channel(ch) = lanes.get(scroll_ch + slot).copied()? else {
            return None;
        };
        if ch >= module.channels {
            return None;
        }
        let x0 = gx0 + slot as f32 * ch_w;
        let rel_c = (pos.x - (x0 + 5.0)) / char_step;
        // Exact sub-column hit-test matching CHAR_OFFS = [0, 1, 2, 3.25, 4.25, 5.5, 6.5, 7.75, 8.75, 9.75].
        let cursor_pos = if rel_c < 3.125 {
            0
        } else if rel_c < 4.25 {
            1
        } else if rel_c < 5.375 {
            2
        } else if rel_c < 6.5 {
            3
        } else if rel_c < 7.625 {
            4
        } else if rel_c < 8.75 {
            5
        } else if rel_c < 9.75 {
            6
        } else {
            7
        };
        Some((row, ch, cursor_pos))
    };

    let bar_w = (94.0 * sc).round();
    let bar_h = (17.0 * sc).round();
    let rows_clip = snap_rect(
        Rect::from_min_max(
            Pos2::new(rect.min.x + 1.0, rows_top),
            Pos2::new(grid_right, rows_bottom),
        ),
        ppp,
    );
    // Position the Loop? / Transpose mini-bar *outside* the selection so it never
    // obscures the bottom row's notes: prefer just below, else just above, and
    // only fall back inside if the selection fills the entire viewport height.
    let sel_bar_rect_for = |sr: Rect| {
        let bx =
            (sr.max.x - bar_w).clamp(rect.min.x + 2.0, (grid_right - bar_w).max(rect.min.x + 2.0));
        let by = if sr.max.y + bar_h + 1.0 <= rows_clip.max.y {
            sr.max.y + 1.0
        } else if sr.min.y - bar_h - 1.0 >= rows_clip.min.y {
            sr.min.y - bar_h - 1.0
        } else {
            (sr.max.y - bar_h).max(rows_clip.min.y)
        };
        Rect::from_min_size(Pos2::new(bx, by), Vec2::new(bar_w, bar_h))
    };

    let cur_sel_bar = app
        .pattern_sel
        .filter(|s| !s.is_single_cell())
        .and_then(|sel| {
            let (r0, r1, c0, c1) = sel.bounds();
            let y0 = rows_top + (r0 as f32 - scroll_f) * row_h;
            let y1 = rows_top + (r1 as f32 + 1.0 - scroll_f) * row_h;
            let mut x_min: Option<f32> = None;
            let mut x_max: Option<f32> = None;
            for slot in 0..vis_cols {
                if let Some(PatternLane::Channel(ch)) = lanes.get(scroll_ch + slot).copied() {
                    if ch >= c0 && ch <= c1 {
                        let sx0 = rect.min.x + gutter_w + slot as f32 * ch_w;
                        x_min = Some(x_min.map_or(sx0, |m: f32| m.min(sx0)));
                        x_max = Some(x_max.map_or(sx0 + ch_w, |m: f32| m.max(sx0 + ch_w)));
                    }
                }
            }
            let (x0, x1) = (x_min?, x_max?);
            let sr = Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1)).intersect(rows_clip);
            sr.is_positive().then(|| sel_bar_rect_for(sr))
        });

    // Right-click on a pattern grid cell loop-plays the selected block (not gutter/group lane).
    if grid_resp.secondary_clicked() {
        let on_cell = grid_resp
            .interact_pointer_pos()
            .is_some_and(|pos| cell_at_pos(pos).is_some());
        if on_cell {
            if app.pattern_sel.is_some() {
                app.play_selection_preview();
            } else {
                app.pattern_sel_loop = false;
                app.set_status(
                    "Drag-select a pattern block, then right-click or PLAY SEL to loop it",
                );
            }
            dirty = true;
        }
    }

    // Left mouse press, drag (cells + row-number gutter with auto-scroll), and release.
    let (primary_pressed, primary_down, ptr_pos) = ui.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.interact_pos().or_else(|| i.pointer.hover_pos()),
        )
    });
    let drag_origin_id = egui::Id::new("lt_pat_drag_origin");
    const DRAG_DEADZONE_PX: f32 = 6.0;
    if app.pattern_sel.is_none() {
        app.pattern_sel_loop = false;
        app.pattern_row_drag = false;
    }
    let interactive = app.dialog.is_none()
        && app.context_help.is_none()
        && !app.chord_type_menu_open
        && !app.jam_scale_menu_open
        && !app.pattern_menu_open;
    if !interactive && !primary_down && app.pattern_drag_active {
        app.pattern_drag_active = false;
        app.pattern_drag_moved = false;
        app.pattern_row_drag = false;
        ui.ctx().data_mut(|d| d.remove::<Pos2>(drag_origin_id));
    }
    if primary_pressed && interactive {
        if let Some(pos) = ptr_pos {
            let over_bar = cur_sel_bar.is_some_and(|b| b.contains(pos));
            if !over_bar && grid_interact_rect.contains(pos) {
                ui.ctx().data_mut(|d| d.insert_temp(drag_origin_id, pos));
                let in_gutter = pos.x < rect.min.x + gutter_w;
                if in_gutter {
                    if let Some(row) = row_at_y(pos.y) {
                        app.selected_group = None;
                        let anchor_row = if shift_down {
                            app.pattern_sel.map(|s| s.anchor_row).unwrap_or(row)
                        } else {
                            row
                        };
                        app.cursor_row = row;
                        if !centered_follow {
                            ensure_row_visible_gpu(app, row, rows, vis_rows);
                        }
                        app.retarget_paused_resume_row(row);
                        app.pattern_sel = Some(PatternSelection {
                            anchor_row,
                            anchor_ch: 0,
                            row,
                            ch: module.channels.saturating_sub(1),
                        });
                        app.pattern_drag_active = true;
                        app.pattern_drag_moved = anchor_row != row;
                        app.pattern_row_drag = true;
                        dirty = true;
                    }
                } else if let Some((row, ch, cursor_pos)) = cell_at_pos(pos) {
                    app.selected_group = None;
                    let (anchor_row, anchor_ch, extend) = if shift_down {
                        if let Some(sel) = app.pattern_sel {
                            (sel.anchor_row, sel.anchor_ch, true)
                        } else {
                            (row, ch, false)
                        }
                    } else {
                        (row, ch, false)
                    };
                    app.cursor_channel = ch;
                    app.cursor_row = row;
                    app.cursor_pos = cursor_pos;
                    ensure_channel_visible_gpu(app, &lanes, ch, max_vis_cols);
                    if !centered_follow {
                        ensure_row_visible_gpu(app, row, rows, vis_rows);
                    }
                    app.pattern_sel = Some(PatternSelection {
                        anchor_row,
                        anchor_ch,
                        row,
                        ch,
                    });
                    app.pattern_drag_active = true;
                    app.pattern_drag_moved = extend && (anchor_row != row || anchor_ch != ch);
                    app.pattern_row_drag = false;
                    if !shift_down {
                        app.preview_pattern_cell(pat_idx, row, ch);
                    }
                    dirty = true;
                }
            }
        }
    } else if app.pattern_drag_active {
        if primary_down {
            if let Some(pos) = ptr_pos {
                let past_deadzone = ui
                    .ctx()
                    .data(|d| d.get_temp::<Pos2>(drag_origin_id))
                    .is_none_or(|orig| orig.distance(pos) >= DRAG_DEADZONE_PX);
                let max_sr = rows.saturating_sub(vis_rows);
                if app.pattern_row_drag {
                    if !past_deadzone && !app.pattern_drag_moved {
                        // Ignore micro-jitter during a plain row-gutter click.
                    } else {
                        let mut drag_row = row_at_y(pos.y);
                        if drag_row.is_none() {
                            if pos.y < rows_top {
                                if app.scroll_row > 0 {
                                    app.scroll_row -= 1;
                                    if eng.transport_playing() && app.follow_playback {
                                        app.follow_playback = false;
                                        app.set_status(FOLLOW_PAUSED_HINT);
                                    }
                                }
                                drag_row = Some(app.scroll_row.min(rows - 1));
                            } else if pos.y >= rows_bottom {
                                if app.scroll_row < max_sr {
                                    app.scroll_row += 1;
                                    if eng.transport_playing() && app.follow_playback {
                                        app.follow_playback = false;
                                        app.set_status(FOLLOW_PAUSED_HINT);
                                    }
                                }
                                drag_row = Some((app.scroll_row + vis_rows - 1).min(rows - 1));
                            }
                        }
                        if let Some(row) = drag_row {
                            if let Some(sel) = app.pattern_sel.as_mut() {
                                if sel.row != row {
                                    sel.row = row;
                                    app.pattern_drag_moved = true;
                                }
                                sel.anchor_ch = 0;
                                sel.ch = module.channels.saturating_sub(1);
                            }
                            app.cursor_row = row;
                            if !centered_follow {
                                ensure_row_visible_gpu(app, row, rows, vis_rows);
                            }
                            dirty = true;
                        }
                    }
                } else if !past_deadzone && !app.pattern_drag_moved {
                    // Require real mouse movement before turning a plain click into a block
                    // selection (prevents accidental boxes from micro-jitter or scrolling playback).
                } else {
                    let mut target = cell_at_pos(pos).map(|(r, c, _)| (r, c));
                    if target.is_none() && pos.x >= rect.min.x && pos.x <= rect.max.x {
                        if pos.y < rows_top && app.scroll_row > 0 {
                            app.scroll_row -= 1;
                            if eng.transport_playing() && app.follow_playback {
                                app.follow_playback = false;
                                app.set_status(FOLLOW_PAUSED_HINT);
                            }
                        } else if pos.y >= rows_bottom && app.scroll_row < max_sr {
                            app.scroll_row += 1;
                            if eng.transport_playing() && app.follow_playback {
                                app.follow_playback = false;
                                app.set_status(FOLLOW_PAUSED_HINT);
                            }
                        }
                        let row = if pos.y < rows_top {
                            app.scroll_row.min(rows - 1)
                        } else if pos.y >= rows_bottom {
                            (app.scroll_row + vis_rows - 1).min(rows - 1)
                        } else {
                            row_at_y(pos.y).unwrap_or(app.cursor_row)
                        };
                        let rel_x = (pos.x - (rect.min.x + gutter_w))
                            .clamp(0.0, (vis_cols as f32 * ch_w) - 1.0);
                        let slot = (rel_x / ch_w).floor() as usize;
                        if let Some(PatternLane::Channel(ch)) = lanes.get(scroll_ch + slot).copied()
                        {
                            target = Some((row, ch.min(module.channels.saturating_sub(1))));
                        }
                    }
                    if let Some((row, ch)) = target {
                        if let Some(sel) = app.pattern_sel.as_mut() {
                            if sel.row != row || sel.ch != ch {
                                sel.row = row;
                                sel.ch = ch;
                                dirty = true;
                            }
                            if sel.row != sel.anchor_row || sel.ch != sel.anchor_ch {
                                app.pattern_drag_moved = true;
                            }
                        }
                        app.cursor_row = row;
                        app.cursor_channel = ch;
                        ensure_channel_visible_gpu(app, &lanes, ch, max_vis_cols);
                        if !centered_follow {
                            ensure_row_visible_gpu(app, row, rows, vis_rows);
                        }
                    }
                }
            }
        } else {
            if app.pattern_row_drag {
                if let Some(sel) = app.pattern_sel {
                    let (r0, r1, _, _) = sel.bounds();
                    if r0 == r1 && !app.pattern_drag_moved {
                        // A plain click on a row number auditions every
                        // channel's note on that line unless real playback is
                        // already running.
                        let can_preview = {
                            let eng = app.lock();
                            !eng.playing || eng.paused || eng.row_preview_active()
                        };
                        if !can_preview {
                            app.set_status(format!(
                                "Selected row {:02X} (all channels) - Loop? + F5 previews",
                                r0
                            ));
                        } else if !app.preview_pattern_row(pat_idx, r0) {
                            app.set_status(format!(
                                "Selected row {:02X} (all channels) - no playable notes",
                                r0
                            ));
                        }
                    } else if r0 == r1 {
                        app.set_status(format!(
                            "Selected row {:02X} (all channels) - Loop? + F5 previews",
                            r0
                        ));
                    } else {
                        app.set_status(format!(
                            "Selected rows {:02X}-{:02X} ({} lines, all channels) - Loop? + F5 previews",
                            r0,
                            r1,
                            r1 - r0 + 1
                        ));
                    }
                }
            } else if app.pattern_drag_moved {
                if let Some(sel) = app.pattern_sel {
                    let (r0, r1, c0, c1) = sel.bounds();
                    app.set_status(format!(
                        "Selected {}x{} block (Ctrl+C copy, Ctrl+X cut)",
                        r1 - r0 + 1,
                        c1 - c0 + 1
                    ));
                }
            } else {
                app.clear_pattern_block();
            }
            app.pattern_drag_active = false;
            app.pattern_drag_moved = false;
            app.pattern_row_drag = false;
            ui.ctx().data_mut(|d| d.remove::<Pos2>(drag_origin_id));
            dirty = true;
        }
    }

    let sel_bounds = app.pattern_sel.map(|s| s.bounds());
    let mut sel_rect: Option<Rect> = None;
    let rp = p.with_clip_rect(rows_clip);

    let play_band_y = if playing_here {
        Some(snap_px(
            if centered_follow {
                rows_top + center_slot as f32 * row_h
            } else {
                rows_top + (eng.row as f32 - scroll_f) * row_h
            },
            ppp,
        ))
    } else {
        None
    };

    let band_active = play_band_y.is_some();
    let play_glow_color = pal.play_glow;
    let adj_empty_col = mapped(app.theme, 0x253446);
    let adj_tint_col = mapped(app.theme, 0x3A4E64);
    let adj_row_bar_col = mapped(app.theme, 0x4E6278);
    let adj_row_beat_col = mapped(app.theme, 0x3E5064);
    let adj_row_col = mapped(app.theme, 0x334253);

    let lane_stripe_for = |base: Color32, lane: PatternLane| -> Color32 {
        match lane {
            PatternLane::Channel(ch) => {
                let mut c = if ch % 2 == 0 {
                    base
                } else {
                    mix(base, pal.lane_even_tint, LANE_EVEN_AMOUNT)
                };
                if let Some(gi) = module.channel_group_at(ch) {
                    if module.channel_groups.get(gi).is_some_and(|g| !g.collapsed) {
                        c = mix(c, classic_group_accent(app.theme, gi), GROUP_MEMBER_TINT);
                    }
                }
                c
            }
            PatternLane::Group(gi) => {
                let lvl = group_levels.get(gi).copied().unwrap_or(0.0);
                mix(base, classic_group_accent(app.theme, gi), 0.12 + lvl * 0.14)
            }
        }
    };

    if let Some(by) = play_band_y {
        let band = Rect::from_min_size(
            Pos2::new(rows_clip.min.x, by),
            Vec2::new(rows_clip.width(), row_h),
        );
        rp.rect_filled(band, 0.0, pal.play_row_bg);
    }

    let mf = font_mono(mono_fs);
    let diff_now = ui.ctx().input(|i| i.time);
    let diff_flash = if app.reduced_motion {
        None
    } else {
        load_diff_flash(ui.ctx(), pat_idx, diff_now)
    };
    if diff_flash.is_some() {
        ui.ctx().request_repaint();
    }
    let is_high_contrast = app.theme == crate::ui::theme::Theme::HighContrast;
    let is_phosphor = matches!(
        app.theme,
        crate::ui::theme::Theme::GreenPhosphor | crate::ui::theme::Theme::AmberPhosphor
    );
    let draw_rows = vis_rows + usize::from(sub_px > 0.001) + 1;
    let bar_divider_stroke = Stroke::new(1.0_f32, pal.panel_line_dim);
    for r_off in 0..draw_rows {
        let gidx = view_top + r_off as i32;
        let (src_pat_idx, row, adjacent) = if gidx >= 0 && (gidx as usize) < rows {
            (pat_idx, gidx as usize, false)
        } else if gidx < 0 {
            let Some(pp_idx) = prev_pat_idx else {
                continue;
            };
            let Some(pp) = module.pattern_at(pp_idx) else {
                continue;
            };
            if pp.rows == 0 {
                continue;
            }
            (pp_idx, gidx.rem_euclid(pp.rows as i32) as usize, true)
        } else {
            let Some(np_idx) = next_pat_idx else {
                continue;
            };
            let Some(np) = module.pattern_at(np_idx) else {
                continue;
            };
            if np.rows == 0 {
                continue;
            }
            (np_idx, (gidx as usize - rows) % np.rows, true)
        };
        let Some(src_pat) = module.pattern_at(src_pat_idx) else {
            continue;
        };

        let ry = snap_px(rows_top + r_off as f32 * row_h - sub_px, ppp);
        let row_rect = Rect::from_min_size(
            Pos2::new(rows_clip.min.x, ry),
            Vec2::new(rows_clip.width(), row_h),
        );
        let is_cur = !adjacent && row == app.cursor_row;
        let row_bg = if is_cur {
            pal.cursor_row_bg
        } else if adjacent {
            if row % 16 == 0 {
                pal.adj_bar_row_bg
            } else if row % 4 == 0 {
                pal.adj_beat_row_bg
            } else {
                pal.black
            }
        } else if row % 16 == 0 {
            pal.row_bar
        } else if row % 4 == 0 {
            pal.row_beat
        } else {
            pal.black
        };
        rp.rect_filled(row_rect, 0.0, row_bg);
        if is_cur {
            rp.rect_filled(
                Rect::from_min_size(
                    Pos2::new(rows_clip.min.x, ry),
                    Vec2::new(gutter_w - 1.0, row_h),
                ),
                0.0,
                pal.black,
            );
        }

        let mut row_glow = 0.0f32;
        let mut overlap_y: Option<(f32, f32)> = None;
        if let Some(band_y) = play_band_y {
            let oy0 = ry.max(band_y);
            let oy1 = (ry + row_h).min(band_y + row_h);
            if oy1 > oy0 {
                rp.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(rows_clip.min.x, oy0),
                        Pos2::new(rows_clip.max.x, oy1),
                    ),
                    0.0,
                    pal.play_row_bg,
                );
                row_glow = ((oy1 - oy0) / row_h).clamp(0.0, 1.0);
                overlap_y = Some((oy0, oy1));
            }
        }

        let base_r_col = if adjacent {
            if row == 0 || row % 16 == 0 {
                adj_row_bar_col
            } else if row % 4 == 0 {
                adj_row_beat_col
            } else {
                adj_row_col
            }
        } else if row == 0 || row % 16 == 0 {
            pal.yellow
        } else if row % 4 == 0 {
            pal.lgray
        } else {
            pal.dgray
        };
        let paused_line = playing_here && eng.paused && !adjacent && row == eng.row;
        let stopped_selected = !eng.transport_playing() && !adjacent && row == app.cursor_row;
        let r_col = if paused_line || stopped_selected {
            pal.yellow
        } else if row_glow > 0.0 {
            mix(
                base_r_col,
                pal.yellow,
                row_glow.sqrt() * PLAY_ROW_NUMBER_GLOW,
            )
        } else {
            base_r_col
        };
        rp.text(
            Pos2::new(rect.min.x + 5.0, ry + row_h * 0.5),
            Align2::LEFT_CENTER,
            format!("{row:03X}"),
            font_mono(mono_fs - 1.0),
            r_col,
        );

        let glow_fg = |base: Color32, has_content: bool, highlighted: bool| -> Color32 {
            let mut fg = if adjacent {
                if !has_content {
                    adj_empty_col
                } else {
                    mix(mix(base, pal.black, 0.55), adj_tint_col, 0.28)
                }
            } else {
                base
            };
            if band_active && has_content {
                if adjacent {
                    if row_glow > 0.0 {
                        fg = mix(fg, play_glow_color, row_glow.sqrt() * 0.8);
                    }
                } else {
                    let lit = if row_glow > 0.0 {
                        row_glow.sqrt() * 0.9
                    } else {
                        0.0
                    };
                    if !highlighted {
                        fg = mix(fg, pal.black, 0.2 * (1.0 - lit));
                    }
                    if lit > 0.0 {
                        fg = mix(fg, play_glow_color, lit);
                    }
                }
            }
            fg
        };

        for slot in 0..vis_cols {
            let Some(lane) = lanes.get(scroll_ch + slot).copied() else {
                break;
            };
            let x0 = snap_px(rect.min.x + gutter_w + slot as f32 * ch_w, ppp);
            let x1 = snap_px(rect.min.x + gutter_w + (slot + 1) as f32 * ch_w, ppp);
            let cell_rect = Rect::from_min_max(Pos2::new(x0, ry), Pos2::new(x1, ry + row_h));
            let is_cursor_col = matches!(lane, PatternLane::Channel(c) if c == app.cursor_channel);
            let stripe_bg = lane_stripe_for(row_bg, lane);
            let cell_bg = if is_cursor_col && !adjacent {
                mix(
                    stripe_bg,
                    pal.select_bg,
                    if band_active { 0.14 } else { 0.22 },
                )
            } else {
                stripe_bg
            };
            if cell_bg != row_bg {
                rp.rect_filled(cell_rect, 0.0, cell_bg);
            }
            if let Some((oy0, oy1)) = overlap_y {
                let play_stripe_bg = lane_stripe_for(pal.play_row_bg, lane);
                if play_stripe_bg != pal.play_row_bg || cell_bg != row_bg {
                    rp.rect_filled(
                        Rect::from_min_max(Pos2::new(x0, oy0), Pos2::new(x1, oy1)),
                        0.0,
                        play_stripe_bg,
                    );
                }
            }

            let ch = match lane {
                PatternLane::Channel(ch) => ch,
                PatternLane::Group(gi) => {
                    // Vertical divider line modulated by live activity level.
                    let lvl = group_levels.get(gi).copied().unwrap_or(0.0);
                    let div_col = mix(
                        classic_group_accent(app.theme, gi),
                        pal.black,
                        (0.58 - lvl * 0.25).clamp(0.0, 1.0),
                    );
                    rp.line_segment(
                        [Pos2::new(x0 + 0.5, ry), Pos2::new(x0 + 0.5, ry + row_h)],
                        Stroke::new(1.0_f32, div_col),
                    );
                    continue;
                }
            };
            if ch >= module.channels {
                continue;
            }
            if !adjacent {
                let in_sel = sel_bounds
                    .is_some_and(|(r0, r1, c0, c1)| row >= r0 && row <= r1 && ch >= c0 && ch <= c1);
                if in_sel {
                    rp.rect_filled(
                        cell_rect.shrink2(Vec2::new(1.0, 0.0)),
                        0.0,
                        mapped(app.theme, 0x0D2B55),
                    );
                    sel_rect = Some(match sel_rect {
                        Some(prev) => prev.union(cell_rect),
                        None => cell_rect,
                    });
                }
            }

            let cell = src_pat.get(row, ch, module.channels);
            if !adjacent {
                if let Some((ref dcells, dalpha)) = diff_flash {
                    if dcells.iter().any(|&(dr, dc)| dr == row && dc == ch) {
                        let fc = pal.yellow;
                        rp.rect_filled(
                            cell_rect.shrink2(Vec2::new(1.0, 0.5)),
                            0.0,
                            Color32::from_rgba_unmultiplied(
                                fc.r(),
                                fc.g(),
                                fc.b(),
                                (dalpha * 95.0).round() as u8,
                            ),
                        );
                    }
                }
            }
            let mut chars = [' '; 10];
            let mut colors = [pal.dgray; 10];
            let nl = note_label(cell.note);
            chars[0..3].copy_from_slice(&nl);
            let ncol = if cell.note == 0 {
                pal.dgray
            } else if cell.note == NOTE_OFF {
                pal.lred
            } else {
                // Subtle octave pitch heat: bass warm/rich, mid crisp primary, high sparkly cyan.
                let octave = (cell.note.saturating_sub(1)) / 12;
                if octave <= 2 {
                    mix(
                        pal.white,
                        pal.yellow,
                        if pal.is_light { 0.45 } else { 0.30 },
                    )
                } else if octave >= 5 {
                    mix(pal.white, pal.lcyan, if pal.is_light { 0.55 } else { 0.42 })
                } else {
                    pal.white
                }
            };
            colors[0..3].fill(ncol);
            let il = cell.instrument_label();
            chars[3] = il[0];
            chars[4] = il[1];
            let icol = if cell.instrument == 0 {
                pal.dgray
            } else {
                pal.yellow
            };
            colors[3] = icol;
            colors[4] = icol;
            let vl = cell.volume_label();
            chars[5] = vl[0];
            chars[6] = vl[1];
            let vcol = if cell.volume == 0 {
                pal.dgray
            } else {
                pal.lcyan
            };
            colors[5] = vcol;
            colors[6] = vcol;
            if cell.has_effect() {
                let el = cell.effect_label();
                chars[7] = el[0];
                chars[8] = el[1];
                chars[9] = el[2];
                colors[7] = effect_category_color(cell.effect, cell.param, pal, app.theme);
                colors[8] = pal.lgray;
                colors[9] = pal.lgray;
            } else {
                chars[7..10].fill('.');
                colors[7..10].fill(pal.dgray);
            }

            let cursor_col = if is_cur && ch == app.cursor_channel {
                Some(match app.cursor_pos {
                    0 => 0,
                    1 => 3,
                    2 => 4,
                    3 => 5,
                    4 => 6,
                    5 => 7,
                    6 => 8,
                    _ => 9,
                })
            } else {
                None
            };

            let tx = x0 + 5.0;
            let ty = ry + row_h * 0.5;

            // Inline FX & volume sparkline bars behind active cells (subtle visual music curve).
            if !adjacent {
                if (0x10..=0x50).contains(&cell.volume) {
                    let frac = ((cell.volume - 0x10) as f32 / 64.0).clamp(0.0, 1.0);
                    let vx = tx + CHAR_OFFS[5] * char_step;
                    let vw = char_step * 2.0;
                    rp.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(vx, ry + row_h - 3.0),
                            Vec2::new((vw * frac).max(1.0), 2.0),
                        ),
                        0.0,
                        Color32::from_rgba_unmultiplied(
                            pal.lcyan.r(),
                            pal.lcyan.g(),
                            pal.lcyan.b(),
                            if pal.is_light { 130 } else { 150 },
                        ),
                    );
                }
                if cell.has_effect() {
                    let (frac, spark_col): (Option<f32>, Color32) = match cell.effect {
                        0x0C => (Some((cell.param as f32 / 64.0).clamp(0.0, 1.0)), pal.lgreen),
                        0x22 | 0x23 => (
                            Some(cell.param as f32 / 255.0),
                            effect_category_color(cell.effect, cell.param, pal, app.theme),
                        ), // Yxx / Zxx (SID/LOOM3 PWM & cutoff)
                        0x03 => (
                            Some((cell.param as f32 / 64.0).clamp(0.15, 1.0)),
                            pal.lmagenta,
                        ),
                        _ => (None, pal.lmagenta),
                    };
                    if let Some(f) = frac {
                        let fx = tx + CHAR_OFFS[7] * char_step;
                        let fw = char_step * 3.0;
                        rp.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(fx, ry + row_h - 3.0),
                                Vec2::new((fw * f).max(1.5), 2.0),
                            ),
                            0.0,
                            Color32::from_rgba_unmultiplied(
                                spark_col.r(),
                                spark_col.g(),
                                spark_col.b(),
                                if pal.is_light { 145 } else { 170 },
                            ),
                        );
                    }
                }
            }

            let quiet_dot_col = mix(pal.dgray, pal.black, 0.42);
            for c in 0..10 {
                let highlighted = match cursor_col {
                    Some(0) if app.cursor_pos == 0 => c < 3,
                    Some(cc) => c == cc,
                    None => false,
                };
                let cx = tx + CHAR_OFFS[c] * char_step;
                if highlighted {
                    let cur_rect = Rect::from_min_size(
                        Pos2::new(snap_px(cx - 0.5, ppp), ry),
                        Vec2::new(char_step + 1.0, row_h),
                    );
                    rp.rect_filled(cur_rect, 0.0, pal.cursor_bg);
                }
                let content = chars[c] != ' ' && (colors[c] != pal.dgray || highlighted);
                let base = if highlighted {
                    if chars[c] == '.' {
                        pal.lgray
                    } else {
                        pal.yellow
                    }
                } else if chars[c] == '.' && !adjacent {
                    quiet_dot_col
                } else {
                    colors[c]
                };
                let fg = glow_fg(base, content, highlighted);
                let mut buf = [0u8; 4];
                let s = chars[c].encode_utf8(&mut buf);
                rp.text(
                    Pos2::new(snap_px(cx + char_step * 0.5, ppp), ty),
                    Align2::CENTER_CENTER,
                    s,
                    mf.clone(),
                    fg,
                );
            }
        }
        // Crisp bar-row divider hairline on top of every 16th row (outside playhead band).
        if !adjacent && row % 16 == 0 {
            let hy = snap_px(ry, ppp) + 0.5;
            let on_playhead = overlap_y.is_some_and(|(oy0, oy1)| hy >= oy0 && hy <= oy1);
            if !on_playhead {
                rp.line_segment(
                    [
                        Pos2::new(rows_clip.min.x, hy),
                        Pos2::new(rows_clip.max.x, hy),
                    ],
                    if is_high_contrast {
                        Stroke::new(2.0_f32, pal.yellow)
                    } else {
                        bar_divider_stroke
                    },
                );
                if is_high_contrast {
                    // Geometric diamond marker in the row gutter for accessibility.
                    let dx = rect.min.x + 3.0;
                    let dy = ry + row_h * 0.5;
                    rp.add(egui::Shape::convex_polygon(
                        vec![
                            Pos2::new(dx, dy - 3.0),
                            Pos2::new(dx + 3.0, dy),
                            Pos2::new(dx, dy + 3.0),
                            Pos2::new(dx - 3.0, dy),
                        ],
                        pal.yellow,
                        Stroke::NONE,
                    ));
                }
            }
        }
    }

    // Full-height vertical LED activity ladder inside collapsed PatternLane::Group(gi) columns
    // (matching classic header.rs:204-242).
    {
        let seg_h = (4.0 * sc).round().max(2.0);
        let seg_pitch = (6.0 * sc).round().max(4.0);
        let ladder_w = (6.0 * sc).round().max(4.0);
        let top = rows_clip.min.y + 4.0;
        let segs = ((rows_clip.height() - 8.0) / seg_pitch).floor().max(1.0) as usize;
        for slot in 0..vis_cols {
            let Some(PatternLane::Group(gi)) = lanes.get(scroll_ch + slot).copied() else {
                continue;
            };
            if module.channel_groups.get(gi).is_none() {
                continue;
            }
            let accent = classic_group_accent(app.theme, gi);
            let level = group_levels.get(gi).copied().unwrap_or(0.0);
            let lit = (level * segs as f32).round() as usize;
            let x1 = snap_px(rect.min.x + gutter_w + (slot + 1) as f32 * ch_w, ppp);
            let lx = snap_px(x1 - (14.0 * sc).round(), ppp);
            let unlit = mix(mapped(app.theme, 0x081420), accent, 0.10);
            for s in 0..segs {
                let ly = top + (segs - 1 - s) as f32 * seg_pitch;
                let frac = s as f32 / segs as f32;
                let col = if s < lit {
                    if frac > 0.80 {
                        pal.lred
                    } else if frac > 0.55 {
                        pal.yellow
                    } else {
                        pal.lgreen
                    }
                } else {
                    unlit
                };
                rp.rect_filled(
                    Rect::from_min_size(Pos2::new(lx, ly), Vec2::new(ladder_w, seg_h)),
                    0.0,
                    col,
                );
            }
        }
    }

    // Group member outer rails across the rows region.
    draw_group_member_rails_gpu(
        &rp,
        module,
        &lanes,
        scroll_ch,
        vis_cols,
        rect.min.x + gutter_w,
        ch_w,
        rows_clip.min.y,
        rows_clip.max.y,
        ppp,
        app.theme,
        pal.black,
    );

    // Rock-solid glowing playhead frame centered in the viewport.
    if let Some(by) = play_band_y {
        let band = Rect::from_min_size(
            Pos2::new(rows_clip.min.x, by),
            Vec2::new(rows_clip.width(), row_h),
        );
        if is_phosphor && !app.reduced_motion {
            // Soft phosphor afterglow trail behind the active playhead row.
            let bloom_col = Color32::from_rgba_unmultiplied(
                pal.play_glow.r(),
                pal.play_glow.g(),
                pal.play_glow.b(),
                36,
            );
            rp.rect_filled(band.expand2(Vec2::new(0.0, row_h * 0.45)), 0.0, bloom_col);
        }
        let beat1_pulse = eng.playing && !eng.paused && !app.reduced_motion && (eng.row % 16 == 0);
        rp.rect_filled(
            Rect::from_min_size(
                band.min,
                Vec2::new(
                    if is_high_contrast {
                        6.0
                    } else if beat1_pulse {
                        5.0
                    } else {
                        4.0
                    },
                    row_h,
                ),
            ),
            0.0,
            if beat1_pulse { pal.yellow } else { pal.lred },
        );
        let edge_stroke = Stroke::new(
            if is_high_contrast || beat1_pulse {
                2.0_f32
            } else {
                1.0_f32
            },
            if beat1_pulse {
                pal.yellow
            } else {
                mix(pal.yellow, pal.lred, 0.35)
            },
        );
        rp.line_segment([band.left_top(), band.right_top()], edge_stroke);
        rp.line_segment([band.left_bottom(), band.right_bottom()], edge_stroke);
    }

    // Classic edit / live-record border around the pattern rows area.
    let border_col = if app.live_record {
        Some(pal.lred)
    } else if app.edit_mode {
        Some(mapped(app.theme, 0xCC8800))
    } else {
        None
    };
    if let Some(col) = border_col {
        p.rect_stroke(rows_clip, 0.0, Stroke::new(1.0_f32, col));
    }

    // ── Block selection border + Loop? / Transpose mini-bar ─────────────
    if let (Some(sel), Some(sr)) = (app.pattern_sel, sel_rect) {
        if !sel.is_single_cell() {
            let armed = app.pattern_sel_loop;
            let col = if armed { pal.yellow } else { pal.white };
            p.rect_stroke(sr, 0.0, Stroke::new(1.0_f32, col));
            let bar_r = sel_bar_rect_for(sr);
            let by = bar_r.min.y;
            let loop_r = Rect::from_min_size(bar_r.min, Vec2::new(54.0 * sc, bar_h));
            let dn_r =
                Rect::from_min_size(Pos2::new(loop_r.max.x, by), Vec2::new(20.0 * sc, bar_h));
            let up_r = Rect::from_min_max(Pos2::new(dn_r.max.x, by), bar_r.max);
            p.rect_filled(
                loop_r,
                0.0,
                if armed { pal.select_bg } else { pal.scope_bg },
            );
            p.rect_stroke(loop_r, 0.0, Stroke::new(1.0_f32, col));
            if armed {
                p.text(
                    Pos2::new(loop_r.center().x - 5.0, loop_r.center().y),
                    Align2::CENTER_CENTER,
                    "Loop",
                    font_ui_bold((ui_fs - 1.5).max(8.5)),
                    col,
                );
                draw_checkmark(
                    &p,
                    Pos2::new(loop_r.max.x - 11.0 * sc, loop_r.center().y),
                    (ui_fs * 0.78).clamp(7.0, 10.0),
                    col,
                );
            } else {
                p.text(
                    loop_r.center(),
                    Align2::CENTER_CENTER,
                    "Loop?",
                    font_ui_bold((ui_fs - 1.5).max(8.5)),
                    col,
                );
            }
            for (r, is_up, delta) in [(dn_r, false, -1), (up_r, true, 1)] {
                p.rect_filled(r, 0.0, pal.scope_bg);
                p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, col));
                let tri_sz = (ui_fs * 0.72).clamp(6.5, 9.5);
                if is_up {
                    draw_triangle_up(&p, r.center(), tri_sz, pal.white);
                } else {
                    draw_triangle_down(&p, r.center(), tri_sz, pal.white);
                }
                if ui
                    .interact(r, ui.id().with(("sel_tr", is_up)), Sense::click())
                    .clicked()
                {
                    let step = if shift_down { delta * 12 } else { delta };
                    pending_action = Some(Action::SelectionTranspose(step));
                }
            }
            if ui
                .interact(loop_r, ui.id().with("sel_loop_toggle"), Sense::click())
                .clicked()
            {
                pending_action = Some(Action::ToggleSelectionLoop);
            }
        }
    }

    // ── Vertical row scrollbar on right edge (with minimap ticks + grab offset) ──
    if vscroll_w > 2.0 {
        let track_r = Rect::from_min_max(
            Pos2::new(grid_right + 1.0, rows_top),
            Pos2::new(rect.max.x - 1.0, rows_bottom),
        );
        p.rect_filled(track_r, 0.0, pal.scope_bg);
        p.rect_stroke(track_r, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));

        // 2D pattern minimap (channels × rows note overview + playhead line).
        let inner_track = track_r.shrink(1.0);
        if rows > 0 && inner_track.width() >= 2.0 && inner_track.height() >= 2.0 {
            let n_ch = module.channels.max(1);
            let it_x = inner_track.min.x;
            let it_y = inner_track.min.y;
            let it_w = inner_track.width();
            let it_h = inner_track.height();
            let col_w = (it_w / n_ch as f32).max(1.0);
            let bar_mark_col = mix(pal.scope_bg, pal.panel_line_dim, 0.55);
            for row in 0..rows {
                let y0 = it_y + (row as f32 / rows as f32) * it_h;
                let y1 = it_y + ((row + 1) as f32 / rows as f32) * it_h;
                let th = (y1 - y0).max(1.5);
                if row % 16 == 0 {
                    p.rect_filled(
                        Rect::from_min_size(Pos2::new(it_x, y0), Vec2::new(it_w, 1.0)),
                        0.0,
                        bar_mark_col,
                    );
                }
                for ch in 0..n_ch {
                    let cell = pat.get(row, ch, n_ch);
                    if cell.is_empty() {
                        continue;
                    }
                    let px = it_x + ch as f32 * col_w;
                    let pw = (col_w - 0.5).max(1.5).min(it_w - (px - it_x));
                    let col = if cell.note > 0 && cell.note < NOTE_OFF {
                        match channel_voice_kind(module, Some(pat), ch) {
                            VoiceKind::Acid(_) => mapped(app.theme, 0xFF8833),
                            VoiceKind::Sid(_) => pal.lcyan,
                            VoiceKind::Sample => {
                                if ch % 2 == 0 {
                                    pal.lgreen
                                } else {
                                    pal.yellow
                                }
                            }
                        }
                    } else if cell.note == NOTE_OFF {
                        pal.lred
                    } else {
                        pal.dgray
                    };
                    p.rect_filled(
                        Rect::from_min_size(Pos2::new(px, y0), Vec2::new(pw, th)),
                        0.0,
                        col,
                    );
                }
            }
            if playing_here {
                let py = it_y + (eng.row as f32 / rows as f32) * it_h;
                p.line_segment(
                    [Pos2::new(it_x, py), Pos2::new(it_x + it_w, py)],
                    Stroke::new(2.0_f32, pal.yellow),
                );
            }
        }

        if rows > vis_rows {
            let max_sr = rows - vis_rows;
            let cur_sr = if centered_follow {
                eng.row.min(max_sr)
            } else {
                app.scroll_row.min(max_sr)
            };
            let thumb_frac = (vis_rows as f32 / rows as f32).clamp(0.06, 1.0);
            let thumb_h = (track_r.height() * thumb_frac).max(16.0);
            let travel = (track_r.height() - thumb_h).max(0.0);
            let pos_frac = cur_sr as f32 / max_sr as f32;
            let thumb = Rect::from_min_size(
                Pos2::new(track_r.min.x + 1.0, track_r.min.y + travel * pos_frac),
                Vec2::new((track_r.width() - 2.0).max(2.0), thumb_h),
            );
            let tf = pal.btn_bg_hover;
            p.rect_filled(
                thumb,
                0.0,
                Color32::from_rgba_unmultiplied(tf.r(), tf.g(), tf.b(), 150),
            );
            p.rect_stroke(thumb, 0.0, Stroke::new(1.0_f32, pal.lblue));

            let tr = ui.interact(
                track_r,
                ui.id().with("pat_vscroll"),
                Sense::click_and_drag(),
            );
            let grab_id = egui::Id::new("lt_pat_vscroll_grab");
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
            if tr.clicked() || tr.dragged() {
                if let Some(pos) = tr.interact_pointer_pos() {
                    let offset = ui
                        .ctx()
                        .data(|d| d.get_temp::<f32>(grab_id))
                        .unwrap_or(thumb_h * 0.5);
                    let f = ((pos.y - track_r.min.y - offset) / travel.max(1.0)).clamp(0.0, 1.0);
                    let next = (f * max_sr as f32).round() as usize;
                    if next != app.scroll_row || tr.clicked() {
                        app.scroll_row = next;
                        if eng.transport_playing() && app.follow_playback {
                            app.follow_playback = false;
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
    }

    if let Some(a) = pending_action {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}

#[allow(clippy::too_many_arguments)]
fn draw_group_member_rails_gpu(
    p: &egui::Painter,
    module: &Module,
    lanes: &[PatternLane],
    scroll_ch: usize,
    vis_cols: usize,
    gx0: f32,
    ch_w: f32,
    y0: f32,
    y1: f32,
    ppp: f32,
    theme: crate::ui::theme::Theme,
    black: Color32,
) {
    if y1 <= y0 {
        return;
    }
    for slot in 0..vis_cols {
        let lane_idx = scroll_ch + slot;
        let Some(PatternLane::Channel(ch)) = lanes.get(lane_idx).copied() else {
            continue;
        };
        let Some(gi) = module.channel_group_at(ch) else {
            continue;
        };
        let Some(group) = module.channel_groups.get(gi) else {
            continue;
        };
        if group.collapsed {
            continue;
        }
        let x0 = snap_px(gx0 + slot as f32 * ch_w, ppp);
        let x1 = snap_px(gx0 + (slot + 1) as f32 * ch_w, ppp);
        let rail = mix(classic_group_accent(theme, gi), black, 0.35);
        if ch == group.start && slot > 0 {
            p.rect_filled(
                Rect::from_min_max(Pos2::new(x0 - 2.0, y0), Pos2::new(x0, y1)),
                0.0,
                rail,
            );
        }
        let last_ch = group.start.saturating_add(group.count).saturating_sub(1);
        if ch == last_ch && slot + 1 < vis_cols && lanes.get(lane_idx + 1).is_some() {
            p.rect_filled(
                Rect::from_min_max(Pos2::new(x1 - 2.0, y0), Pos2::new(x1, y1)),
                0.0,
                rail,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_channel_scrollbar(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    total_lanes: usize,
    vis_cols: usize,
    grouped: bool,
    pal: &Palette,
    sc: f32,
) -> bool {
    let mut dirty = false;
    let total = total_lanes.max(1);
    let max_scroll = total.saturating_sub(vis_cols);
    let enabled = max_scroll > 0;
    let shown = vis_cols.min(total);
    let scroll = app.scroll_channel.min(max_scroll);
    let p = ui.painter();
    p.rect_filled(rect, 0.0, pal.scope_bg);
    p.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
    let arrow_w = (18.0 * sc).round();
    let l_btn = Rect::from_min_size(rect.min, Vec2::new(arrow_w, rect.height()));
    let r_btn = Rect::from_min_size(
        Pos2::new(rect.max.x - arrow_w, rect.min.y),
        Vec2::new(arrow_w, rect.height()),
    );
    let lbl_w = (92.0 * sc).round();
    let lbl_r = Rect::from_min_size(
        Pos2::new(l_btn.max.x + 2.0, rect.min.y),
        Vec2::new(lbl_w, rect.height()),
    );
    let track = Rect::from_min_max(
        Pos2::new(lbl_r.max.x + 4.0, rect.min.y + 3.0),
        Pos2::new(r_btn.min.x - 4.0, rect.max.y - 3.0),
    );
    let fs = (9.5 * sc).clamp(8.5, 11.5);
    let btn_bg = if enabled { pal.btn_bg } else { pal.scope_bg };
    p.rect_filled(l_btn, 0.0, btn_bg);
    p.text(
        l_btn.center(),
        Align2::CENTER_CENTER,
        "<",
        font_ui_bold(fs),
        if enabled && scroll > 0 {
            pal.white
        } else {
            pal.dgray
        },
    );
    p.rect_filled(r_btn, 0.0, btn_bg);
    p.text(
        r_btn.center(),
        Align2::CENTER_CENTER,
        ">",
        font_ui_bold(fs),
        if enabled && scroll < max_scroll {
            pal.white
        } else {
            pal.dgray
        },
    );
    let first = scroll + 1;
    let last = (first + shown - 1).min(total);
    let prefix = if grouped { "LN" } else { "CH" };
    p.text(
        lbl_r.center(),
        Align2::CENTER_CENTER,
        format!("{prefix} {first:02}-{last:02}/{total:02}"),
        font_mono(fs),
        if enabled { pal.lblue } else { pal.dgray },
    );

    let thumb_frac = (shown as f32 / total as f32).clamp(0.08, 1.0);
    let thumb_w = (track.width() * thumb_frac).max(16.0);
    let travel = (track.width() - thumb_w).max(0.0);
    let pos_frac = if max_scroll == 0 {
        0.0
    } else {
        scroll as f32 / max_scroll as f32
    };
    let thumb = Rect::from_min_size(
        Pos2::new(track.min.x + travel * pos_frac, track.min.y),
        Vec2::new(thumb_w, track.height()),
    );
    p.rect_filled(track, 0.0, mix(pal.scope_bg, pal.panel_bg2, 0.5));
    p.rect_filled(
        thumb,
        0.0,
        if enabled {
            pal.btn_bg_hover
        } else {
            mix(pal.scope_bg, pal.panel_line_dim, 0.35)
        },
    );
    p.rect_stroke(
        thumb,
        0.0,
        Stroke::new(
            1.0_f32,
            if enabled {
                pal.lblue
            } else {
                pal.panel_line_dim
            },
        ),
    );

    if enabled {
        if ui
            .interact(l_btn, ui.id().with("pat_hscroll_l"), Sense::click())
            .clicked()
            && scroll > 0
        {
            app.scroll_channel = scroll - 1;
            dirty = true;
        }
        if ui
            .interact(r_btn, ui.id().with("pat_hscroll_r"), Sense::click())
            .clicked()
            && scroll < max_scroll
        {
            app.scroll_channel = scroll + 1;
            dirty = true;
        }
        let tr = ui.interact(track, ui.id().with("pat_hscroll"), Sense::click_and_drag());
        let grab_id = egui::Id::new("lt_pat_hscroll_grab");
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
        if tr.clicked() || tr.dragged() {
            if let Some(pos) = tr.interact_pointer_pos() {
                let offset = ui
                    .ctx()
                    .data(|d| d.get_temp::<f32>(grab_id))
                    .unwrap_or(thumb_w * 0.5);
                let f = ((pos.x - track.min.x - offset) / travel.max(1.0)).clamp(0.0, 1.0);
                let next = (f * max_scroll as f32).round() as usize;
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
    dirty
}

fn draw_tools_bar(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
    wrap_tools: bool,
) -> bool {
    let mut dirty = false;
    let mut act = None;
    let mut pending_dice: Option<&'static str> = None;
    let mut dice_hint: Option<&'static str> = None;
    let fs = (10.5 * sc).clamp(9.0, 13.0);
    let p = ui.painter();
    p.rect_filled(rect, 0.0, pal.panel_bg2);
    p.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, pal.panel_line));

    let bh = if wrap_tools {
        ((rect.height() - 8.0) * 0.5).clamp(16.0, 24.0)
    } else {
        (rect.height() - 4.0).clamp(16.0, 26.0)
    };
    let mut child =
        ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(4.0, 2.0))));

    let mut draw_left_controls = |ui: &mut Ui, act: &mut Option<Action>| {
        if bevel_button(
            ui,
            "TOOLS",
            pal,
            false,
            Some(pal.lcyan),
            None,
            Vec2::new(46.0 * sc, bh),
            fs,
        )
        .clicked()
        {
            *act = Some(Action::OpenPatternTools);
        }
        ui.label(
            egui::RichText::new("STEP")
                .font(font_ui_bold(fs - 0.5))
                .color(pal.lblue),
        );
        if bevel_button(
            ui,
            "-",
            pal,
            false,
            None,
            None,
            Vec2::new(16.0 * sc, bh),
            fs,
        )
        .clicked()
        {
            *act = Some(Action::EditStepDec);
        }
        let (step_r, _) = ui.allocate_exact_size(Vec2::new(24.0 * sc, bh), Sense::hover());
        ui.painter().rect_filled(step_r, 0.0, pal.black);
        ui.painter()
            .rect_stroke(step_r, 0.0, Stroke::new(1.0_f32, pal.panel_line_dim));
        ui.painter().text(
            step_r.center(),
            Align2::CENTER_CENTER,
            format!("{:>2}", app.edit_step),
            font_mono(fs),
            pal.yellow,
        );
        if bevel_button(
            ui,
            "+",
            pal,
            false,
            None,
            None,
            Vec2::new(16.0 * sc, bh),
            fs,
        )
        .clicked()
        {
            *act = Some(Action::EditStepInc);
        }
        if bevel_button(
            ui,
            "WRAP",
            pal,
            app.pattern_wrap_next,
            None,
            None,
            Vec2::new(42.0 * sc, bh),
            fs,
        )
        .clicked()
        {
            *act = Some(Action::TogglePatternWrap);
        }
        if bevel_button(
            ui,
            &format!("CP:{}", app.copy_scope.short_label()),
            pal,
            app.copy_scope != CopyScope::All,
            None,
            None,
            Vec2::new(48.0 * sc, bh),
            fs,
        )
        .clicked()
        {
            *act = Some(Action::CycleCopyScope);
        }
        if bevel_button(
            ui,
            "CHORD",
            pal,
            app.chord_mode,
            None,
            None,
            Vec2::new(46.0 * sc, bh),
            fs,
        )
        .clicked()
        {
            *act = Some(Action::ToggleChordMode);
        }
        let chord_resp = bevel_button(
            ui,
            app.chord_name(),
            pal,
            app.chord_mode || app.chord_type_menu_open,
            Some(pal.lcyan),
            None,
            Vec2::new(46.0 * sc, bh),
            fs,
        );
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::new(("lt_anchor_rect", "chord_menu")),
                chord_resp.rect,
            );
        });
        if chord_resp.clicked() {
            *act = Some(Action::ChordTypeMenu);
        }
        // Studio Dice one-click creative chips (undoable + decaying diff highlight).
        for (lbl, kind, hint) in [
            (
                "HUM",
                "humanize",
                "Dice: humanize velocity/timing/pan (Ctrl+Z undo)",
            ),
            (
                "GRV",
                "groove",
                "Dice: apply swing + accents + ghosts (Ctrl+Z undo)",
            ),
            (
                "VRY",
                "vary",
                "Dice: shift notes 1 scale step for variation (Ctrl+Z undo)",
            ),
        ] {
            let dr = bevel_button(
                ui,
                lbl,
                pal,
                false,
                Some(pal.lmagenta),
                None,
                Vec2::new(32.0 * sc, bh),
                (fs - 1.0).max(8.5),
            );
            if dr.hovered() {
                dice_hint = Some(hint);
            }
            if dr.clicked() {
                pending_dice = Some(kind);
            }
        }
        // Amber EDIT ON matching classic (0x553300 bg, 0xCC8800 border, pal.yellow fg).
        let edit_label = if app.edit_mode { "EDIT ON" } else { "EDIT OFF" };
        let edit_w = (62.0 * sc).round();
        let (edit_r, edit_resp) = ui.allocate_exact_size(Vec2::new(edit_w, bh), Sense::click());
        let (e_bg, e_border, e_fg) = if app.edit_mode {
            (
                mapped(app.theme, 0x553300),
                mapped(app.theme, 0xCC8800),
                pal.yellow,
            )
        } else if edit_resp.hovered() {
            (mix(pal.btn_bg, pal.white, 0.14), pal.yellow, pal.white)
        } else {
            (pal.btn_bg, pal.panel_line_dim, pal.lgray)
        };
        let ep = ui.painter();
        ep.rect_filled(edit_r, 0.0, e_bg);
        if app.edit_mode {
            ep.rect_stroke(edit_r, 0.0, Stroke::new(1.0_f32, e_border));
        } else {
            draw_bevel(ep, edit_r, e_border, pal.btn_lo);
        }
        ep.text(
            Pos2::new(edit_r.center().x, edit_r.center().y + 1.5),
            Align2::CENTER_CENTER,
            edit_label,
            font_ui_bold(fs),
            e_fg,
        );
        draw_led_slit(ep, edit_r, pal.yellow, app.edit_mode, pal);
        if edit_resp.clicked() {
            *act = Some(Action::ToggleEditMode);
        }
        // PLAY SEL style aligned to classic (dimmed when no multi-cell selection).
        let has_sel = app.pattern_sel.is_some_and(|sel| !sel.is_single_cell());
        let ps_resp = bevel_button(
            ui,
            "PLAY SEL",
            pal,
            false,
            if has_sel {
                Some(pal.lgray)
            } else {
                Some(pal.dgray)
            },
            if has_sel {
                None
            } else {
                Some(mapped(app.theme, 0x000014))
            },
            Vec2::new(58.0 * sc, bh),
            fs,
        );
        if ps_resp.clicked() {
            *act = Some(Action::PlaySelection);
        }
        let sel_txt = match app.pattern_sel {
            Some(sel) => {
                let (r0, r1, c0, c1) = sel.bounds();
                format!("SEL {}x{}", r1 - r0 + 1, c1 - c0 + 1)
            }
            None => "SEL --".to_string(),
        };
        ui.label(
            egui::RichText::new(sel_txt)
                .font(font_mono(fs - 0.5))
                .color(pal.dgray),
        );
    };

    let mut root_hint: Option<&'static str> = None;
    let mut draw_scale_controls = |ui: &mut Ui, act: &mut Option<Action>| {
        let snaps = eng.module.scale_snaps();
        let lock_bg = if eng.module.scale_lock && snaps {
            Some(mapped(app.theme, 0x553300))
        } else {
            None
        };
        let lock_resp = bevel_button(
            ui,
            "LOCK",
            pal,
            eng.module.scale_lock,
            if snaps { Some(pal.yellow) } else { None },
            lock_bg,
            Vec2::new(40.0 * sc, bh),
            fs,
        );
        draw_led_slit(
            ui.painter(),
            lock_resp.rect,
            pal.yellow,
            eng.module.scale_lock && snaps,
            pal,
        );
        if lock_resp.clicked() {
            *act = Some(Action::JamScaleLockToggle);
        }
        let root_open_id = egui::Id::new("lt_pat_root_piano_open");
        let root_open = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(root_open_id))
            .unwrap_or(false);
        let root_label = JAM_ROOT_NAMES[eng.module.scale_root_pc() as usize];
        let root_resp = bevel_button(
            ui,
            root_label,
            pal,
            snaps || root_open,
            if root_open { Some(pal.yellow) } else { None },
            None,
            Vec2::new(28.0 * sc, bh),
            fs,
        );
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::new(("lt_anchor_rect", "root_piano_pattern")),
                root_resp.rect,
            );
        });
        if root_resp.hovered() {
            root_hint =
                Some("Root note — Click: piano picker · Right-click: -1 semitone · Wheel: ±1");
        }
        if root_resp.secondary_clicked() {
            *act = Some(Action::JamRootStep(-1));
        } else if root_resp.clicked() {
            ui.ctx()
                .data_mut(|d| d.insert_temp(root_open_id, !root_open));
        }
        let sc_name = eng.module.scale_short();
        let scale_resp = bevel_button(
            ui,
            &sc_name,
            pal,
            snaps
                || (app.jam_scale_menu_open
                    && app.scale_menu_anchor == Some(ScaleMenuAnchor::Pattern)),
            Some(pal.yellow),
            None,
            Vec2::new(50.0 * sc, bh),
            fs,
        );
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::new(("lt_anchor_rect", "scale_pattern")),
                scale_resp.rect,
            );
        });
        if scale_resp.clicked() {
            *act = Some(Action::ScaleMenuToggle(ScaleMenuAnchor::Pattern));
        }
        let fit_pending =
            crate::ui_gpu::dialogs::scale_fit_pending(ui.ctx(), &eng.module).is_some();
        let fit_resp = bevel_button(
            ui,
            "FIT",
            pal,
            fit_pending,
            Some(if fit_pending { pal.yellow } else { pal.lgray }),
            if fit_pending {
                Some(mix(pal.scope_bg, pal.yellow, 0.22))
            } else {
                None
            },
            Vec2::new(30.0 * sc, bh),
            fs - 0.5,
        );
        draw_led_slit(ui.painter(), fit_resp.rect, pal.yellow, fit_pending, pal);
        if fit_resp.clicked() {
            crate::ui_gpu::dialogs::open_fit_scale_dialog(ui.ctx(), &eng.module);
        }
    };

    child.spacing_mut().item_spacing = Vec2::new(3.0, 2.0);
    if wrap_tools {
        child.horizontal_wrapped(|ui| {
            draw_left_controls(ui, &mut act);
            draw_scale_controls(ui, &mut act);
        });
    } else {
        child.horizontal_centered(|ui| {
            draw_left_controls(ui, &mut act);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Reverse order inside right_to_left so visual order is LOCK | root | scale | FIT.
                let fit_pending = crate::ui_gpu::dialogs::scale_fit_pending(ui.ctx(), &eng.module).is_some();
                let fit_resp = bevel_button(
                    ui,
                    "FIT",
                    pal,
                    fit_pending,
                    Some(if fit_pending { pal.yellow } else { pal.lgray }),
                    if fit_pending { Some(mix(pal.scope_bg, pal.yellow, 0.22)) } else { None },
                    Vec2::new(30.0 * sc, bh),
                    fs - 0.5,
                );
                draw_led_slit(ui.painter(), fit_resp.rect, pal.yellow, fit_pending, pal);
                if fit_resp.hovered() {
                    root_hint = Some("Fit existing song or pattern notes to the current root & scale (1 undo step)");
                }
                if fit_resp.clicked() {
                    crate::ui_gpu::dialogs::open_fit_scale_dialog(ui.ctx(), &eng.module);
                    dirty = true;
                }
                let snaps = eng.module.scale_snaps();
                let sc_name = eng.module.scale_short();
                let scale_resp = bevel_button(
                    ui,
                    &sc_name,
                    pal,
                    snaps
                        || (app.jam_scale_menu_open
                            && app.scale_menu_anchor == Some(ScaleMenuAnchor::Pattern)),
                    Some(pal.yellow),
                    None,
                    Vec2::new(50.0 * sc, bh),
                    fs,
                );
                ui.ctx().data_mut(|d| {
                    d.insert_temp(
                        egui::Id::new(("lt_anchor_rect", "scale_pattern")),
                        scale_resp.rect,
                    );
                });
                if scale_resp.clicked() {
                    act = Some(Action::ScaleMenuToggle(ScaleMenuAnchor::Pattern));
                }
                let root_open_id = egui::Id::new("lt_pat_root_piano_open");
                let root_open = ui.ctx().data(|d| d.get_temp::<bool>(root_open_id)).unwrap_or(false);
                let root_label = JAM_ROOT_NAMES[eng.module.scale_root_pc() as usize];
                let root_resp = bevel_button(
                    ui,
                    root_label,
                    pal,
                    snaps || root_open,
                    if root_open { Some(pal.yellow) } else { None },
                    None,
                    Vec2::new(28.0 * sc, bh),
                    fs,
                );
                ui.ctx().data_mut(|d| {
                    d.insert_temp(
                        egui::Id::new(("lt_anchor_rect", "root_piano_pattern")),
                        root_resp.rect,
                    );
                });
                if root_resp.hovered() {
                    root_hint = Some("Root note — Click: piano picker · Right-click: -1 semitone · Wheel: ±1");
                }
                if root_resp.secondary_clicked() {
                    act = Some(Action::JamRootStep(-1));
                } else if root_resp.clicked() {
                    ui.ctx().data_mut(|d| d.insert_temp(root_open_id, !root_open));
                    dirty = true;
                }
                let lock_bg = if eng.module.scale_lock && snaps {
                    Some(mapped(app.theme, 0x553300))
                } else {
                    None
                };
                let lock_resp = bevel_button(
                    ui,
                    "LOCK",
                    pal,
                    eng.module.scale_lock,
                    if snaps { Some(pal.yellow) } else { None },
                    lock_bg,
                    Vec2::new(40.0 * sc, bh),
                    fs,
                );
                draw_led_slit(ui.painter(), lock_resp.rect, pal.yellow, eng.module.scale_lock && snaps, pal);
                if lock_resp.clicked() {
                    act = Some(Action::JamScaleLockToggle);
                }
            });
        });
    }

    if let Some(h) = dice_hint.or(root_hint) {
        app.hover_hint = Some(h.into());
    }
    if let Some(kind) = pending_dice {
        dirty |= apply_studio_dice(ui.ctx(), app, kind);
    }

    // ── Tactile 1-octave Piano Key Root Note Picker popup ──────────────
    let root_open_id = egui::Id::new("lt_pat_root_piano_open");
    let root_anchor_id = egui::Id::new(("lt_anchor_rect", "root_piano_pattern"));
    if let Some(ar) = ui.ctx().data(|d| d.get_temp::<Rect>(root_anchor_id)) {
        if ui.rect_contains_pointer(ar) && app.dialog.is_none() && app.context_help.is_none() {
            let sy = ui.input(|i| i.smooth_scroll_delta.y);
            let steps = scroll_wheel_steps(ui, "lt_pat_root_wheel", -sy);
            if steps != 0 {
                act = Some(Action::JamRootStep(steps));
            }
        }
    }
    let root_open = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(root_open_id))
        .unwrap_or(false);
    if root_open && (app.dialog.is_some() || app.context_help.is_some() || app.jam_scale_menu_open)
    {
        ui.ctx().data_mut(|d| d.remove::<bool>(root_open_id));
    } else if root_open {
        let dismissed = popup_backdrop(ui.ctx(), "lt_pat_root_piano_backdrop");
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if dismissed || esc {
            ui.ctx().data_mut(|d| d.remove::<bool>(root_open_id));
            dirty = true;
        } else {
            let cur_pc = eng.module.scale_root_pc();
            let scale_mask = eng.module.scale_mask();
            let w = (224.0 * sc).round();
            let est_h = (118.0 * sc).round();
            let win = ui.ctx().screen_rect();
            let anchor = ui.ctx().data(|d| d.get_temp::<Rect>(root_anchor_id));
            let pos = if let Some(ar) = anchor {
                let x = (ar.center().x - w * 0.5)
                    .clamp(win.min.x + 8.0, (win.max.x - w - 8.0).max(win.min.x + 8.0));
                let y = if ar.max.y + 4.0 + est_h <= win.max.y {
                    ar.max.y + 4.0
                } else {
                    (ar.min.y - est_h - 4.0).max(win.min.y + 8.0)
                };
                Pos2::new(x, y)
            } else {
                Pos2::new(win.center().x - w * 0.5, win.center().y - est_h * 0.5)
            };
            let title_right = format!(
                "{} {}",
                JAM_ROOT_NAMES[cur_pc as usize],
                eng.module.scale_short()
            );
            popup_menu(
                ui.ctx(),
                "lt_pat_root_piano_popup",
                pos,
                w,
                "ROOT NOTE",
                Some(&title_right),
                pal,
                sc,
                |ui| {
                    ui.add_space(4.0);
                    let kb_w = w - 10.0;
                    let kb_h = (68.0 * sc).round();
                    let (kb_r, _) = ui.allocate_exact_size(Vec2::new(kb_w, kb_h), Sense::hover());
                    const WHITE_PCS: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
                    const BLACK_KEYS: [(u8, usize); 5] = [(1, 0), (3, 1), (6, 3), (8, 4), (10, 5)];
                    let ww = (kb_w / 7.0).floor();
                    let bw = (ww * 0.64).round();
                    let bh_blk = (kb_h * 0.60).round();

                    let mut picked_pc: Option<u8> = None;
                    let mut audition_pc: Option<u8> = None;
                    let mut black_hovered = false;
                    let mut black_rects = Vec::with_capacity(5);
                    for (pc, wi) in BLACK_KEYS {
                        let bx = kb_r.min.x + (wi as f32 + 1.0) * ww - bw * 0.5;
                        let br =
                            Rect::from_min_size(Pos2::new(bx, kb_r.min.y), Vec2::new(bw, bh_blk));
                        if ui.rect_contains_pointer(br) {
                            black_hovered = true;
                        }
                        black_rects.push((pc, br));
                    }

                    let kp = ui.painter();
                    for (wi, pc) in WHITE_PCS.into_iter().enumerate() {
                        let wr = Rect::from_min_size(
                            Pos2::new(kb_r.min.x + wi as f32 * ww, kb_r.min.y),
                            Vec2::new(ww - 1.0, kb_h),
                        );
                        let resp = ui.interact(wr, ui.id().with(("root_wk", pc)), Sense::click());
                        let is_root = pc == cur_pc;
                        let in_scale = (scale_mask
                            & (1u16 << ((pc as i32 - cur_pc as i32).rem_euclid(12) as u8)))
                            != 0;
                        let hov = resp.hovered() && !black_hovered;
                        let bg = if is_root {
                            pal.yellow
                        } else if hov {
                            pal.lcyan
                        } else if pal.is_light {
                            rgb_white_key_light(in_scale, pal)
                        } else if in_scale {
                            mix(pal.lgray, pal.white, 0.55)
                        } else {
                            pal.lgray
                        };
                        kp.rect_filled(wr, 0.0, bg);
                        kp.rect_stroke(
                            wr,
                            0.0,
                            Stroke::new(
                                1.0_f32,
                                if is_root {
                                    pal.white
                                } else {
                                    pal.panel_line_dim
                                },
                            ),
                        );
                        if in_scale && !is_root {
                            kp.rect_filled(
                                Rect::from_center_size(
                                    Pos2::new(wr.center().x, wr.max.y - 18.0 * sc),
                                    Vec2::splat(4.0),
                                ),
                                0.0,
                                pal.lcyan,
                            );
                        }
                        kp.text(
                            Pos2::new(wr.center().x, wr.max.y - 8.0 * sc),
                            Align2::CENTER_CENTER,
                            JAM_ROOT_NAMES[pc as usize],
                            font_mono((fs - 1.5).max(8.0)),
                            if is_root || !pal.is_light {
                                Color32::from_rgb(0x14, 0x16, 0x1B)
                            } else {
                                pal.white
                            },
                        );
                        if !black_hovered {
                            if resp.clicked() {
                                picked_pc = Some(pc);
                            } else if resp.secondary_clicked() {
                                audition_pc = Some(pc);
                            }
                        }
                    }

                    for (pc, br) in black_rects {
                        let resp = ui.interact(br, ui.id().with(("root_bk", pc)), Sense::click());
                        let is_root = pc == cur_pc;
                        let in_scale = (scale_mask
                            & (1u16 << ((pc as i32 - cur_pc as i32).rem_euclid(12) as u8)))
                            != 0;
                        let hov = resp.hovered();
                        let bg = if is_root {
                            pal.yellow
                        } else if hov {
                            pal.lcyan
                        } else if pal.is_light {
                            Color32::from_rgb(0x2E, 0x2C, 0x28)
                        } else {
                            Color32::from_rgb(0x14, 0x16, 0x1C)
                        };
                        kp.rect_filled(br, 0.0, bg);
                        kp.rect_stroke(
                            br,
                            0.0,
                            Stroke::new(
                                1.0_f32,
                                if is_root || hov {
                                    pal.white
                                } else {
                                    pal.panel_line
                                },
                            ),
                        );
                        if in_scale && !is_root {
                            kp.rect_filled(
                                Rect::from_center_size(
                                    Pos2::new(br.center().x, br.max.y - 14.0 * sc),
                                    Vec2::splat(3.5),
                                ),
                                0.0,
                                pal.lcyan,
                            );
                        }
                        kp.text(
                            Pos2::new(br.center().x, br.max.y - 6.5 * sc),
                            Align2::CENTER_CENTER,
                            JAM_ROOT_NAMES[pc as usize],
                            font_mono((fs - 2.6).max(7.0)),
                            if is_root || hov {
                                Color32::from_rgb(0x12, 0x12, 0x16)
                            } else {
                                Color32::from_rgb(0xE8, 0xE6, 0xE0)
                            },
                        );
                        if resp.clicked() {
                            picked_pc = Some(pc);
                        } else if resp.secondary_clicked() {
                            audition_pc = Some(pc);
                        }
                    }

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if bevel_button(
                            ui,
                            "< -1",
                            pal,
                            false,
                            Some(pal.white),
                            None,
                            Vec2::new(42.0 * sc, (17.0 * sc).round()),
                            fs - 1.2,
                        )
                        .clicked()
                        {
                            act = Some(Action::JamRootStep(-1));
                        }
                        if bevel_button(
                            ui,
                            "+1 >",
                            pal,
                            false,
                            Some(pal.white),
                            None,
                            Vec2::new(42.0 * sc, (17.0 * sc).round()),
                            fs - 1.2,
                        )
                        .clicked()
                        {
                            act = Some(Action::JamRootStep(1));
                        }
                        if bevel_button(
                            ui,
                            "FIT",
                            pal,
                            true,
                            Some(pal.yellow),
                            Some(mix(pal.scope_bg, pal.yellow, 0.18)),
                            Vec2::new(34.0 * sc, (17.0 * sc).round()),
                            fs - 1.2,
                        )
                        .clicked()
                        {
                            crate::ui_gpu::dialogs::open_fit_scale_dialog(ui.ctx(), &eng.module);
                            ui.ctx().data_mut(|d| d.remove::<bool>(root_open_id));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new("R-click: preview")
                                    .font(font_ui_bold((fs - 2.2).max(7.5)))
                                    .color(pal.dgray),
                            );
                        });
                    });

                    if let Some(pc) = picked_pc {
                        let delta = (pc as i32 - cur_pc as i32).rem_euclid(12);
                        if delta != 0 {
                            act = Some(Action::JamRootStep(delta));
                        }
                        ui.ctx().data_mut(|d| d.remove::<bool>(root_open_id));
                    }
                    if let Some(pc) = audition_pc {
                        act = Some(Action::JamPadNote(49u8 + pc));
                    }
                },
            );
        }
    }

    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}

fn rgb_white_key_light(in_scale: bool, pal: &Palette) -> Color32 {
    if in_scale {
        mix(pal.scope_bg, pal.lcyan, 0.14)
    } else {
        pal.scope_bg
    }
}
