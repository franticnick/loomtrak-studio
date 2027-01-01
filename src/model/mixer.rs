//! Mixer state, send buses, ducking, automation lanes, macros and Master FX.

use super::*;

/// Retro Send/Master FX bus settings stored in `.ltstudio` projects (`MFX1`).
///
/// Runs right before the master lookahead limiter so live playback, previews,
/// and offline WAV export sound identical. Disabled by default so existing
/// modules remain bit-exact.
/// Per-channel sidechain ducking configuration: when the source channel
/// receives a note-on, this channel is attenuated by `depth` percent and
/// recovers exponentially over `release_ms`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelDucking {
    /// Source channel index (0-based) or `DUCK_OFF`.
    pub source: usize,
    /// Instant attenuation at trigger, 0..=100 (percent).
    pub depth: u8,
    /// Exponential recovery time in milliseconds (10..=2000).
    pub release_ms: u16,
}

impl Default for ChannelDucking {
    fn default() -> Self {
        Self {
            source: DUCK_OFF,
            depth: 0,
            release_ms: DEFAULT_DUCK_RELEASE_MS,
        }
    }
}

impl ChannelDucking {
    pub fn sanitized(self) -> Self {
        Self {
            source: self.source,
            depth: self.depth.min(100),
            release_ms: self.release_ms.clamp(10, 2000),
        }
    }

    pub fn source_channel(&self, channels: usize) -> Option<usize> {
        (self.source != DUCK_OFF && self.source < channels).then_some(self.source)
    }

    pub fn is_active(&self) -> bool {
        self.source != DUCK_OFF && self.depth > 0
    }
}

/// Shared tempo-synced stereo delay send bus (wet-only return).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DelayBus {
    pub enabled: bool,
    /// Sync delay time to module BPM when true.
    pub sync: bool,
    /// Beat division index when synced: 0=1/16, 1=1/8D, 2=1/8, 3=1/4, 4=3/8, 5=1/2.
    pub div: u8,
    /// Free delay time in milliseconds (40..=1500) when not synced.
    pub ms: u16,
    /// Ping-pong feedback (0..=92%).
    pub feedback: u8,
    /// Tape-style HF damping on the feedback loop (0..=100).
    pub tone: u8,
    /// Return level into the mix (0..=100%).
    pub return_level: u8,
}

impl Default for DelayBus {
    fn default() -> Self {
        Self {
            enabled: true,
            sync: true,
            div: 1, // 1/8D
            ms: 320,
            feedback: 42,
            tone: 62,
            return_level: 80,
        }
    }
}

impl DelayBus {
    pub fn sanitized(self) -> Self {
        Self {
            enabled: self.enabled,
            sync: self.sync,
            div: self.div.min(5),
            ms: self.ms.clamp(40, 1500),
            feedback: self.feedback.min(92),
            tone: self.tone.min(100),
            return_level: self.return_level.min(100),
        }
    }
}

/// Shared stereo reverb send bus (wet-only return).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReverbBus {
    pub enabled: bool,
    /// Room/hall decay size (0..=100%).
    pub size: u8,
    /// High-frequency absorption damping (0..=100%).
    pub damp: u8,
    /// Pre-delay in milliseconds (0..=80).
    pub predelay: u8,
    /// Return level into the mix (0..=100%).
    pub return_level: u8,
}

impl Default for ReverbBus {
    fn default() -> Self {
        Self {
            enabled: true,
            size: 64,
            damp: 48,
            predelay: 12,
            return_level: 72,
        }
    }
}

impl ReverbBus {
    pub fn sanitized(self) -> Self {
        Self {
            enabled: self.enabled,
            size: self.size.min(100),
            damp: self.damp.min(100),
            predelay: self.predelay.min(80),
            return_level: self.return_level.min(100),
        }
    }
}

/// The two shared send buses fed by per-channel send levels (`channel_send_a`
/// and `channel_send_b`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SendBuses {
    pub delay: DelayBus,
    pub reverb: ReverbBus,
}

impl SendBuses {
    pub fn sanitized(self) -> Self {
        Self {
            delay: self.delay.sanitized(),
            reverb: self.reverb.sanitized(),
        }
    }
}

/// Automatable channel parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutomationParam {
    Volume,
    Pan,
    Filter,
    Pwm,
    Hpf,
}

impl AutomationParam {
    pub const ALL: [AutomationParam; 5] = [
        AutomationParam::Volume,
        AutomationParam::Pan,
        AutomationParam::Filter,
        AutomationParam::Pwm,
        AutomationParam::Hpf,
    ];

    pub fn index(self) -> usize {
        match self {
            AutomationParam::Volume => 0,
            AutomationParam::Pan => 1,
            AutomationParam::Filter => 2,
            AutomationParam::Pwm => 3,
            AutomationParam::Hpf => 4,
        }
    }

    pub fn from_index(i: usize) -> Self {
        match i {
            1 => AutomationParam::Pan,
            2 => AutomationParam::Filter,
            3 => AutomationParam::Pwm,
            4 => AutomationParam::Hpf,
            _ => AutomationParam::Volume,
        }
    }

    pub fn next(self) -> Self {
        Self::from_index((self.index() + 1) % Self::ALL.len())
    }

    pub fn prev(self) -> Self {
        Self::from_index((self.index() + Self::ALL.len() - 1) % Self::ALL.len())
    }

    pub fn label(self) -> &'static str {
        match self {
            AutomationParam::Volume => "VOLUME",
            AutomationParam::Pan => "PAN",
            AutomationParam::Filter => "FILTER",
            AutomationParam::Pwm => "PWM",
            AutomationParam::Hpf => "HPF",
        }
    }

    /// Neutral/default value (percent 0..=100) for a fresh point.
    pub fn default_value(self) -> u8 {
        match self {
            AutomationParam::Volume => 100,
            AutomationParam::Pan => 50,
            AutomationParam::Filter => 100,
            AutomationParam::Pwm => 50,
            AutomationParam::Hpf => 0,
        }
    }
}

/// One automation breakpoint at an absolute song row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutomationPoint {
    pub row: u32,
    /// Normalized 0..=100 percent (see [`AutomationParam`] for meaning).
    pub value: u8,
    /// Segment curve tension leaving this point (`-100..=100`, `0` = linear).
    /// Positive eases out (t^exp with exp < 1); negative eases in (exp > 1).
    pub curve: i8,
}

/// Apply normalized segment curve tension (`-100..=100`, `0` = linear) to `t` in `0.0..=1.0`.
pub fn apply_automation_curve(t: f32, curve: i8) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if curve == 0 {
        return t;
    }
    let c = (curve.clamp(-100, 100) as f32) / 100.0;
    let exp = 2.0_f32.powf(-c * 2.0);
    t.powf(exp)
}

/// A song-timeline automation envelope for one channel parameter. Values
/// interpolate between points (linear or curved via `curve`) and hold the
/// first/last value outside the point range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutomationLane {
    pub channel: usize,
    pub param: AutomationParam,
    pub points: Vec<AutomationPoint>,
}

impl AutomationLane {
    pub fn sanitized(mut self) -> Self {
        self.points.truncate(MAX_AUTOMATION_POINTS);
        for p in &mut self.points {
            p.value = p.value.min(100);
            p.curve = p.curve.clamp(-100, 100);
        }
        self.points.sort_by_key(|p| p.row);
        // Keep the last point written at a duplicate row.
        let mut dedup: Vec<AutomationPoint> = Vec::with_capacity(self.points.len());
        for p in self.points.drain(..) {
            if let Some(last) = dedup.last_mut() {
                if last.row == p.row {
                    *last = p;
                    continue;
                }
            }
            dedup.push(p);
        }
        self.points = dedup;
        self
    }

    /// Evaluate the envelope at a fractional song row.
    pub fn value_at(&self, row: f32) -> Option<f32> {
        let first = self.points.first()?;
        let last = self.points.last()?;
        if row <= first.row as f32 {
            return Some(first.value as f32);
        }
        if row >= last.row as f32 {
            return Some(last.value as f32);
        }
        for pair in self.points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if row <= b.row as f32 {
                if b.row == a.row {
                    return Some(b.value as f32);
                }
                let t = (row - a.row as f32) / (b.row - a.row) as f32;
                let shaped = apply_automation_curve(t, a.curve);
                return Some(a.value as f32 + (b.value as f32 - a.value as f32) * shaped);
            }
        }
        Some(last.value as f32)
    }
}

/// What a macro control writes when its value changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacroTargetKind {
    None,
    MasterFx,
    SendA,
    SendB,
    ChannelFilter,
    BusReturn,
    DuckDepth,
}

impl MacroTargetKind {
    pub const ALL: [MacroTargetKind; 7] = [
        MacroTargetKind::None,
        MacroTargetKind::MasterFx,
        MacroTargetKind::SendA,
        MacroTargetKind::SendB,
        MacroTargetKind::ChannelFilter,
        MacroTargetKind::BusReturn,
        MacroTargetKind::DuckDepth,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&k| k == self).unwrap_or(0)
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL
            .get(i % Self::ALL.len())
            .copied()
            .unwrap_or(Self::None)
    }

    pub fn next(self) -> Self {
        Self::from_index(self.index() + 1)
    }

    pub fn prev(self) -> Self {
        Self::from_index((self.index() + Self::ALL.len() - 1) % Self::ALL.len())
    }

    pub fn label(self) -> &'static str {
        match self {
            MacroTargetKind::None => "NONE",
            MacroTargetKind::MasterFx => "MASTER FX",
            MacroTargetKind::SendA => "SEND A",
            MacroTargetKind::SendB => "SEND B",
            MacroTargetKind::ChannelFilter => "CH FILTER",
            MacroTargetKind::BusReturn => "BUS RETURN",
            MacroTargetKind::DuckDepth => "DUCK DEPTH",
        }
    }

    /// Number of distinct targets for this kind when it does not depend on
    /// the song's channel count (channel-targeted kinds return 0 here; use
    /// [`MacroTargetKind::target_count_for`] with the song's channel count).
    pub fn target_count(self) -> usize {
        match self {
            MacroTargetKind::None => 1,
            MacroTargetKind::MasterFx => 12,
            MacroTargetKind::SendA
            | MacroTargetKind::SendB
            | MacroTargetKind::ChannelFilter
            | MacroTargetKind::DuckDepth => 0,
            MacroTargetKind::BusReturn => MAX_SEND_BUSES,
        }
    }

    /// Number of distinct targets for this kind given the song channel count.
    pub fn target_count_for(self, channels: usize) -> usize {
        match self {
            MacroTargetKind::SendA
            | MacroTargetKind::SendB
            | MacroTargetKind::ChannelFilter
            | MacroTargetKind::DuckDepth => channels.max(1),
            other => other.target_count(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MacroTarget {
    pub kind: MacroTargetKind,
    pub index: usize,
}

impl Default for MacroTarget {
    fn default() -> Self {
        Self {
            kind: MacroTargetKind::None,
            index: 0,
        }
    }
}

impl MacroTarget {
    pub fn sanitized(self) -> Self {
        let count = match self.kind {
            MacroTargetKind::None => 1,
            MacroTargetKind::MasterFx => 12,
            MacroTargetKind::BusReturn => MAX_SEND_BUSES,
            MacroTargetKind::SendA
            | MacroTargetKind::SendB
            | MacroTargetKind::ChannelFilter
            | MacroTargetKind::DuckDepth => 0,
        };
        let index = if count == 0 {
            self.index
        } else {
            self.index.min(count - 1)
        };
        Self {
            kind: self.kind,
            index,
        }
    }

    /// Human-readable target including the target index.
    pub fn label(self) -> String {
        match self.kind {
            MacroTargetKind::None => "NONE".to_string(),
            MacroTargetKind::MasterFx => {
                let name = MASTER_FX_KNOB_NAMES.get(self.index).copied().unwrap_or("?");
                format!("MFX {}", name)
            }
            MacroTargetKind::SendA => format!("SEND A CH{:02}", self.index + 1),
            MacroTargetKind::SendB => format!("SEND B CH{:02}", self.index + 1),
            MacroTargetKind::ChannelFilter => format!("FILTER CH{:02}", self.index + 1),
            MacroTargetKind::BusReturn => {
                format!(
                    "RETURN {}",
                    if self.index == 0 { "DELAY" } else { "REVERB" }
                )
            }
            MacroTargetKind::DuckDepth => format!("DUCK CH{:02}", self.index + 1),
        }
    }
}

/// Fixed names for the 12 Master FX rack knobs (shared by macro labels).
pub const MASTER_FX_KNOB_NAMES: [&str; 12] = [
    "DRIVE",
    "BITS",
    "CRUSH",
    "DRIVE TONE",
    "DELAY TIME",
    "DELAY FEEDBACK",
    "DELAY TONE",
    "DELAY MIX",
    "REVERB SIZE",
    "REVERB DAMP",
    "REVERB PREDELAY",
    "REVERB MIX",
];

/// One assignable macro control (value 0..=100, writes its target absolutely).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Macro {
    pub value: u8,
    pub target: MacroTarget,
}

impl Macro {
    pub fn sanitized(self) -> Self {
        Self {
            value: self.value.min(100),
            target: self.target.sanitized(),
        }
    }
}

/// What a MIDI CC mapping drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiTarget {
    /// One of the 12 Master FX rack knobs (0..=11).
    MasterFx(u8),
    /// One of the 8 macro controls (0..=7).
    Macro(u8),
}

impl MidiTarget {
    pub fn sanitized(self) -> Self {
        match self {
            MidiTarget::MasterFx(k) => MidiTarget::MasterFx(k.min(11)),
            MidiTarget::Macro(m) => MidiTarget::Macro(m.min((MAX_MACROS - 1) as u8)),
        }
    }

    pub fn label(self) -> String {
        match self {
            MidiTarget::MasterFx(k) => format!(
                "MFX {}",
                MASTER_FX_KNOB_NAMES.get(k as usize).copied().unwrap_or("?")
            ),
            MidiTarget::Macro(m) => format!("MACRO {}", m + 1),
        }
    }
}

/// MIDI CC binding: an incoming (channel, controller) pair drives `target`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiMapping {
    /// MIDI channel 0..=15.
    pub channel: u8,
    /// MIDI continuous controller 0..=127.
    pub controller: u8,
    pub target: MidiTarget,
}

impl MidiMapping {
    pub fn sanitized(self) -> Self {
        Self {
            channel: self.channel.min(15),
            controller: self.controller.min(127),
            target: self.target.sanitized(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MasterFx {
    pub enabled: bool,
    // Drive / Bitcrush
    pub drive_on: bool,
    /// Asymmetric soft saturation drive (0..=100).
    pub drive: u8,
    /// Bit depth quantization (4..=16; 16 = clean).
    pub bits: u8,
    /// Sample-rate hold factor (1..=16; 1 = clean).
    pub crush: u8,
    /// Post-drive low-pass warmth (0..=100; 100 = bright/open).
    pub drive_tone: u8,
    // Stereo Ping-Pong Delay
    pub delay_on: bool,
    /// Tempo-sync delay time to module BPM when true.
    pub delay_sync: bool,
    /// Beat division index when synced: 0=1/16, 1=1/8D, 2=1/8, 3=1/4, 4=3/8, 5=1/2.
    pub delay_div: u8,
    /// Free delay time in milliseconds (40..=1500) when not synced.
    pub delay_ms: u16,
    /// Ping-pong feedback (0..=92%).
    pub delay_fb: u8,
    /// Tape-style HF damping on feedback loop (0..=100; 100 = bright).
    pub delay_tone: u8,
    /// Delay wet mix (0..=100%).
    pub delay_mix: u8,
    // Stereo Reverb
    pub reverb_on: bool,
    /// Room/hall decay size (0..=100%).
    pub reverb_size: u8,
    /// High-frequency absorption damping (0..=100%).
    pub reverb_damp: u8,
    /// Pre-delay in milliseconds (0..=80).
    pub reverb_predelay: u8,
    /// Reverb wet mix (0..=100%).
    pub reverb_mix: u8,
}

impl Default for MasterFx {
    fn default() -> Self {
        Self {
            enabled: false,
            drive_on: false,
            drive: 25,
            bits: 16,
            crush: 1,
            drive_tone: 82,
            delay_on: true,
            delay_sync: true,
            delay_div: 2, // 1/8
            delay_ms: 320,
            delay_fb: 38,
            delay_tone: 60,
            delay_mix: 22,
            reverb_on: true,
            reverb_size: 58,
            reverb_damp: 45,
            reverb_predelay: 14,
            reverb_mix: 24,
        }
    }
}

impl MasterFx {
    /// Return a copy with every field clamped to its safe DSP range.
    pub fn clamped(&self) -> Self {
        Self {
            enabled: self.enabled,
            drive_on: self.drive_on,
            drive: self.drive.min(100),
            bits: self.bits.clamp(4, 16),
            crush: self.crush.clamp(1, 16),
            drive_tone: self.drive_tone.min(100),
            delay_on: self.delay_on,
            delay_sync: self.delay_sync,
            delay_div: self.delay_div.min(5),
            delay_ms: self.delay_ms.clamp(40, 1500),
            delay_fb: self.delay_fb.min(92),
            delay_tone: self.delay_tone.min(100),
            delay_mix: self.delay_mix.min(100),
            reverb_on: self.reverb_on,
            reverb_size: self.reverb_size.min(100),
            reverb_damp: self.reverb_damp.min(100),
            reverb_predelay: self.reverb_predelay.min(80),
            reverb_mix: self.reverb_mix.min(100),
        }
    }
}

/// Per-song mixer and master-limiter state persisted in `.ltstudio` (`MIXS`
/// chunk). Volumes are percentages (100 = unity), pan is 0..=255 (128 =
/// center), width is 0..=200% (100 = normal), and the limiter ceiling is a
/// linear gain (0.98 default ≈ -0.2 dBFS).
#[derive(Clone, Debug, PartialEq)]
pub struct MixerState {
    pub master_volume: u8,
    pub channel_volume: Vec<u8>,
    pub channel_pan: Vec<u8>,
    pub channel_width: Vec<u8>,
    pub mute: Vec<bool>,
    pub solo: Vec<bool>,
    pub limiter_enabled: bool,
    pub limiter_ceiling: f32,
}

impl Default for MixerState {
    fn default() -> Self {
        Self::for_channels(0)
    }
}

impl MixerState {
    pub fn for_channels(channels: usize) -> Self {
        Self {
            master_volume: crate::engine::DEFAULT_MASTER_VOLUME,
            channel_volume: vec![crate::engine::DEFAULT_CHANNEL_VOLUME; channels],
            channel_pan: vec![crate::engine::DEFAULT_CHANNEL_PAN; channels],
            channel_width: vec![crate::engine::DEFAULT_CHANNEL_WIDTH; channels],
            mute: vec![false; channels],
            solo: vec![false; channels],
            limiter_enabled: true,
            limiter_ceiling: crate::engine::LIMITER_CEILING,
        }
    }

    pub fn sanitized(mut self) -> Self {
        self.master_volume = self.master_volume.min(crate::engine::MAX_MASTER_VOLUME);
        for v in &mut self.channel_volume {
            *v = (*v).min(crate::engine::MAX_CHANNEL_VOLUME);
        }
        for w in &mut self.channel_width {
            *w = (*w).min(crate::engine::MAX_CHANNEL_WIDTH);
        }
        self.limiter_ceiling = if self.limiter_ceiling.is_finite() {
            self.limiter_ceiling.clamp(0.05, 1.0)
        } else {
            crate::engine::LIMITER_CEILING
        };
        self
    }

    /// Grow/shrink the per-channel vectors while preserving existing values.
    pub fn resize_channels(&mut self, channels: usize) {
        self.channel_volume
            .resize(channels, crate::engine::DEFAULT_CHANNEL_VOLUME);
        self.channel_pan
            .resize(channels, crate::engine::DEFAULT_CHANNEL_PAN);
        self.channel_width
            .resize(channels, crate::engine::DEFAULT_CHANNEL_WIDTH);
        self.mute.resize(channels, false);
        self.solo.resize(channels, false);
    }

    pub fn is_default(&self) -> bool {
        let s = self.clone().sanitized();
        s.master_volume == crate::engine::DEFAULT_MASTER_VOLUME
            && s.limiter_enabled
            && s.limiter_ceiling == crate::engine::LIMITER_CEILING
            && s.channel_volume
                .iter()
                .all(|&v| v == crate::engine::DEFAULT_CHANNEL_VOLUME)
            && s.channel_pan
                .iter()
                .all(|&v| v == crate::engine::DEFAULT_CHANNEL_PAN)
            && s.channel_width
                .iter()
                .all(|&v| v == crate::engine::DEFAULT_CHANNEL_WIDTH)
            && s.mute.iter().all(|&v| !v)
            && s.solo.iter().all(|&v| !v)
    }
}
