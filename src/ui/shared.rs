//! Palette accents, row tints, labels, and parameter descriptors shared by
//! the native GPU UI (migrated from the retired 960x540 classic renderer).

use crate::model::{MasterFx, Module, DUCK_OFF, MAX_CHANNELS};

use super::fb::{LBLUE, LCYAN, LGREEN, LMAGENTA, WHITE, YELLOW};

pub(crate) const PLAY_GLOW_COLOR: u32 = 0xFFF0B8;
pub(crate) const PLAY_ROW_NUMBER_GLOW: f32 = 0.65;
pub(crate) const LANE_EVEN_TINT: u32 = 0x6A8CAE;
pub(crate) const LANE_EVEN_AMOUNT: f32 = 0.14;
/// Group accent mixed into a member channel's lane background (on top of the
/// alternating lane shade).
pub(crate) const GROUP_MEMBER_TINT: f32 = 0.16;
pub(crate) const CURSOR_ROW_BG: u32 = 0x001A40;
pub(crate) const BEAT_ROW_BG: u32 = 0x0D1A24;
pub(crate) const BAR_ROW_BG: u32 = 0x152A38;
pub(crate) const ADJ_BEAT_ROW_BG: u32 = 0x08121A;
pub(crate) const ADJ_BAR_ROW_BG: u32 = 0x0E1D28;

pub(crate) const GROUP_ACCENTS: [u32; 4] = [LCYAN, LGREEN, LMAGENTA, 0xFFAA55];

pub(crate) fn group_accent(gi: usize) -> u32 {
    GROUP_ACCENTS[gi % GROUP_ACCENTS.len()]
}

pub(crate) fn pattern_color(idx: usize) -> u32 {
    const PALETTE: [u32; 8] = [
        LCYAN, LGREEN, LBLUE, YELLOW, LMAGENTA, WHITE, 0x66CCFF, 0xCCAA66,
    ];
    PALETTE[idx % PALETTE.len()]
}

/// Returns `(grid_idx, is_acid)` when channel `ch` should show an inline
/// `GR`/`L3` badge in its Pattern header (hidden when its expanded group
/// header already owns the GRID badge).
pub(crate) fn pattern_channel_grid_badge(module: &Module, ch: usize) -> Option<(usize, bool)> {
    let gidx = crate::grid::grid_index_at_channel(module, ch)?;
    let ch_group = module
        .channel_group_at(ch)
        .and_then(|gi| module.channel_groups.get(gi))
        .filter(|g| !g.collapsed);
    if ch_group.and_then(|g| crate::grid::overlapping_grid(module, g.start, g.count, None))
        == Some(gidx)
    {
        return None;
    }
    let is_acid = crate::grid::grid_is_acid(module, &module.grids[gidx]);
    Some((gidx, is_acid))
}

pub fn source_format_label(module: &Module) -> &'static str {
    let path_ext = module
        .path
        .as_ref()
        .and_then(|p| p.extension())
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match path_ext.as_str() {
        "ltstudio" => "LoomTrak Studio project (.ltstudio: XM data + arranger matrix)",
        "xm" => "FastTracker II XM 1.04 module",
        "mod" => "ProTracker 31-sample MOD (loaded as LoomTrak Studio module)",
        "s3m" => "Scream Tracker 3 S3M (converted; saves as .ltstudio)",
        "it" => "Impulse Tracker IT (converted; saves as .ltstudio)",
        "sid" => "Commodore 64 SID/PSID (imported; saves as XM)",
        _ if module.path.is_some() && module.tracker == "S3M import" => {
            "Scream Tracker 3 S3M (converted; saves as XM)"
        }
        _ if module.path.is_some() && module.tracker == "IT import" => {
            "Impulse Tracker IT (converted; saves as XM)"
        }
        _ => "New / unsaved LoomTrak Studio module",
    }
}

/// Parameter descriptor for each of the 12 rotary knobs in the Master FX Rack.
#[derive(Clone, Copy, Debug)]
pub struct MasterFxKnobDef {
    pub label: &'static str,
    pub min: i32,
    pub max: i32,
    pub step: i32,
    pub color: u32,
}

pub const MASTER_FX_KNOBS: [MasterFxKnobDef; 12] = [
    // Drive / Crush (0..4)
    MasterFxKnobDef {
        label: "DRIVE",
        min: 0,
        max: 100,
        step: 2,
        color: 0xFF8833,
    },
    MasterFxKnobDef {
        label: "BITS",
        min: 4,
        max: 16,
        step: 1,
        color: 0xFF8833,
    },
    MasterFxKnobDef {
        label: "CRUSH",
        min: 1,
        max: 16,
        step: 1,
        color: 0xFF8833,
    },
    MasterFxKnobDef {
        label: "TONE",
        min: 0,
        max: 100,
        step: 2,
        color: 0xFF8833,
    },
    // Ping-Pong Delay (4..8)
    MasterFxKnobDef {
        label: "TIME",
        min: 40,
        max: 1500,
        step: 10,
        color: LCYAN,
    },
    MasterFxKnobDef {
        label: "FEEDBK",
        min: 0,
        max: 92,
        step: 2,
        color: LCYAN,
    },
    MasterFxKnobDef {
        label: "TONE",
        min: 0,
        max: 100,
        step: 2,
        color: LCYAN,
    },
    MasterFxKnobDef {
        label: "MIX",
        min: 0,
        max: 100,
        step: 2,
        color: LCYAN,
    },
    // Stereo Reverb (8..12)
    MasterFxKnobDef {
        label: "SIZE",
        min: 0,
        max: 100,
        step: 2,
        color: LMAGENTA,
    },
    MasterFxKnobDef {
        label: "DAMP",
        min: 0,
        max: 100,
        step: 2,
        color: LMAGENTA,
    },
    MasterFxKnobDef {
        label: "PREDLY",
        min: 0,
        max: 80,
        step: 2,
        color: LMAGENTA,
    },
    MasterFxKnobDef {
        label: "MIX",
        min: 0,
        max: 100,
        step: 2,
        color: LMAGENTA,
    },
];

pub fn master_fx_knob_value(fx: &MasterFx, idx: usize) -> i32 {
    match idx {
        0 => fx.drive as i32,
        1 => fx.bits as i32,
        2 => fx.crush as i32,
        3 => fx.drive_tone as i32,
        4 => {
            if fx.delay_sync {
                fx.delay_div as i32
            } else {
                fx.delay_ms as i32
            }
        }
        5 => fx.delay_fb as i32,
        6 => fx.delay_tone as i32,
        7 => fx.delay_mix as i32,
        8 => fx.reverb_size as i32,
        9 => fx.reverb_damp as i32,
        10 => fx.reverb_predelay as i32,
        11 => fx.reverb_mix as i32,
        _ => 0,
    }
}

pub fn set_master_fx_knob_value(fx: &mut MasterFx, idx: usize, val: i32) {
    match idx {
        0 => fx.drive = val.clamp(0, 100) as u8,
        1 => fx.bits = val.clamp(4, 16) as u8,
        2 => fx.crush = val.clamp(1, 16) as u8,
        3 => fx.drive_tone = val.clamp(0, 100) as u8,
        4 => {
            if fx.delay_sync {
                fx.delay_div = val.clamp(0, 5) as u8;
            } else {
                fx.delay_ms = val.clamp(40, 1500) as u16;
            }
        }
        5 => fx.delay_fb = val.clamp(0, 92) as u8,
        6 => fx.delay_tone = val.clamp(0, 100) as u8,
        7 => fx.delay_mix = val.clamp(0, 100) as u8,
        8 => fx.reverb_size = val.clamp(0, 100) as u8,
        9 => fx.reverb_damp = val.clamp(0, 100) as u8,
        10 => fx.reverb_predelay = val.clamp(0, 80) as u8,
        11 => fx.reverb_mix = val.clamp(0, 100) as u8,
        _ => {}
    }
}

/// Current knob position for a CHANNELS routing field: 0..=100 for sends,
/// filter and duck depth; 0=OFF..=channels for duck source; milliseconds for
/// duck release.
pub fn routing_knob_value(module: &Module, channels: usize, ch: usize, field: usize) -> i32 {
    let channels = channels.clamp(1, MAX_CHANNELS);
    let ch = ch.min(channels - 1);
    match field {
        0 => module.channel_send_a[ch] as i32,
        1 => module.channel_send_b[ch] as i32,
        2 => module.channel_filter[ch] as i32,
        3 => {
            let src = module.channel_duck[ch].source;
            if src == DUCK_OFF || src as usize >= channels {
                0
            } else {
                src as i32 + 1
            }
        }
        4 => module.channel_duck[ch].depth as i32,
        5 => module.channel_duck[ch].release_ms as i32,
        _ => 0,
    }
}

/// Inclusive min/max knob positions for `field`.
pub fn routing_knob_range(channels: usize, field: usize) -> (i32, i32) {
    let channels = channels.clamp(1, MAX_CHANNELS) as i32;
    match field {
        3 => (0, channels),
        5 => (10, 2000),
        _ => (0, 100),
    }
}

/// Apply an absolute knob position; returns true when the module changed.
pub fn set_routing_knob_value(
    module: &mut Module,
    channels: usize,
    ch: usize,
    field: usize,
    value: i32,
) -> bool {
    let channels = channels.clamp(1, MAX_CHANNELS);
    let ch = ch.min(channels - 1);
    let (min, max) = routing_knob_range(channels, field);
    let v = value.clamp(min, max);
    let mut changed = false;
    match field {
        0 => {
            let new = v as u8;
            if module.channel_send_a[ch] != new {
                module.channel_send_a[ch] = new;
                changed = true;
            }
        }
        1 => {
            let new = v as u8;
            if module.channel_send_b[ch] != new {
                module.channel_send_b[ch] = new;
                changed = true;
            }
        }
        2 => {
            let new = v as u8;
            if module.channel_filter[ch] != new {
                module.channel_filter[ch] = new;
                changed = true;
            }
        }
        3 => {
            let new = if v == 0 { DUCK_OFF } else { (v - 1) as u8 };
            if module.channel_duck[ch].source != new {
                module.channel_duck[ch].source = new;
                changed = true;
            }
        }
        4 => {
            let new = v as u8;
            if module.channel_duck[ch].depth != new {
                module.channel_duck[ch].depth = new;
                changed = true;
            }
        }
        5 => {
            let new = v as u16;
            if module.channel_duck[ch].release_ms != new {
                module.channel_duck[ch].release_ms = new;
                changed = true;
            }
        }
        _ => {}
    }
    changed
}
