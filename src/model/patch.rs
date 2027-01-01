//! Instrument envelopes, vibrato and SID/acid patch parameter blocks.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvelopeFlag {
    On = 1,
    Sustain = 2,
    Loop = 4,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Envelope {
    /// Up to 12 points: (tick, value). Values are 0..=64.
    pub points: Vec<(u16, u16)>,
    /// Optional per-point segment curve tension (`-100..=100`, `0` = linear)
    /// leaving each point, parallel to `points`. Empty/all-zero means linear.
    pub curves: Vec<i8>,
    pub sustain: u8,
    pub loop_start: u8,
    pub loop_end: u8,
    pub flags: u8,
}

impl Envelope {
    pub fn enabled(&self) -> bool {
        self.flags & EnvelopeFlag::On as u8 != 0 && !self.points.is_empty()
    }

    pub fn sustain_enabled(&self) -> bool {
        self.enabled() && self.flags & EnvelopeFlag::Sustain as u8 != 0
    }

    pub fn loop_enabled(&self) -> bool {
        self.enabled() && self.flags & EnvelopeFlag::Loop as u8 != 0
    }

    pub fn point_count(&self) -> usize {
        self.points.len().min(MAX_ENVELOPE_POINTS)
    }

    /// Segment curve tension leaving point `idx` (`0` = linear).
    pub fn curve_at(&self, idx: usize) -> i8 {
        self.curves.get(idx).copied().unwrap_or(0)
    }

    /// True when any segment has a non-linear curve tension.
    pub fn has_curves(&self) -> bool {
        self.curves.iter().any(|&c| c != 0)
    }

    /// Keep `curves` parallel to `points` (normalizing all-zero vectors to
    /// empty so linear envelopes stay equal to their default representation).
    pub fn sync_curves(&mut self) {
        self.points.truncate(MAX_ENVELOPE_POINTS);
        let n = self.points.len();
        self.curves.truncate(n);
        for c in &mut self.curves {
            *c = (*c).clamp(-100, 100);
        }
        if self.curves.iter().all(|&c| c == 0) {
            self.curves.clear();
        } else if self.curves.len() < n {
            self.curves.resize(n, 0);
        }
    }

    /// Set the curve tension leaving point `idx`.
    pub fn set_curve(&mut self, idx: usize, curve: i8) {
        if idx >= self.points.len() {
            return;
        }
        self.sync_curves();
        self.curves.resize(self.points.len(), 0);
        self.curves[idx] = curve.clamp(-100, 100);
        self.sync_curves();
    }

    /// Insert a point in tick order, keeping its curve aligned; returns its index.
    pub fn insert_point(&mut self, tick: u16, value: u16, curve: i8) -> usize {
        self.sync_curves();
        if self.points.len() >= MAX_ENVELOPE_POINTS {
            return self.points.len();
        }
        self.curves.resize(self.points.len(), 0);
        let idx = self.points.partition_point(|p| p.0 < tick);
        self.points.insert(idx, (tick, value));
        self.curves.insert(idx, curve.clamp(-100, 100));
        self.sync_curves();
        idx
    }

    /// Remove a point together with its curve; returns true when removed.
    pub fn remove_point(&mut self, idx: usize) -> bool {
        if idx >= self.points.len() {
            return false;
        }
        self.sync_curves();
        self.curves.resize(self.points.len(), 0);
        self.points.remove(idx);
        self.curves.remove(idx);
        self.sync_curves();
        true
    }

    /// Ensure an envelope is always in a valid, editable state for the UI.
    pub fn normalized(&self) -> Envelope {
        let mut e = self.clone();
        e.points.truncate(MAX_ENVELOPE_POINTS);
        if e.points.is_empty() {
            e.points = vec![(0, 64), (63, 48)];
            e.curves.clear();
        }
        e.sync_curves();
        let last = e.points.len() as u8 - 1;
        e.sustain = e.sustain.min(last);
        e.loop_start = e.loop_start.min(last);
        e.loop_end = e.loop_end.min(last);
        if e.loop_end < e.loop_start {
            e.loop_end = e.loop_start;
        }
        e
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Vibrato {
    /// 0 = sine, 1 = square, 2 = ramp up, 3 = ramp down.
    pub kind: u8,
    pub sweep: u8,
    pub depth: u8,
    pub rate: u8,
}

/// Voice-level **Loom3** diode-ladder acid bass patch (`.ltstudio` only).
/// Stored as a `SoundModel::Acid` layer recipe in `Sample::generator`; XM/MOD
/// exports fall back to the rendered sample PCM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AcidPatch {
    /// 0 = Sawtooth, 1 = Hollow Square.
    pub waveform: u8,
    /// Semitone tuning offset (-24..=24).
    pub tuning: i8,
    /// Base filter cutoff (0..=100).
    pub cutoff: u8,
    /// Diode-ladder filter resonance (0..=100).
    pub resonance: u8,
    /// Filter envelope modulation depth (0..=100).
    pub env_mod: u8,
    /// Filter envelope decay time (0..=100).
    pub decay: u8,
    /// Non-linear accent depth (0..=100).
    pub accent: u8,
    /// Soft asymmetric overdrive amount (0..=100).
    pub drive: u8,
    /// Filter-envelope attack time (0..=100; 25 = classic ~2.5 ms snap).
    pub filter_attack: u8,
    /// Amplitude decay time while the gate is held (0..=100; 100 = hold/sustain).
    pub amp_decay: u8,
    /// Amplitude release time after note-off (0..=100; 25 = classic ~12 ms).
    pub amp_release: u8,
    /// RC pitch-glide time for slides (0..=100; 50 = classic ~22 ms).
    pub slide_time: u8,
    /// Filter key tracking (0..=100; 0 = fixed cutoff response).
    pub key_track: u8,
    /// Accent charge / excitation tail time (0..=100; 50 = classic ~0.28 s).
    pub accent_decay: u8,
    /// Square-wave pulse width percentage (5..=95; 56 = classic hollow square).
    pub pulse_width: u8,
    /// Sine sub-oscillator level one octave below the main oscillator (0..=100).
    pub sub_level: u8,
    /// Pre-filter saturation/drive (0..=100; 0 = clean filter input).
    pub pre_drive: u8,
}

impl Default for AcidPatch {
    fn default() -> Self {
        Self {
            waveform: 0,
            tuning: 0,
            cutoff: 32,
            resonance: 68,
            env_mod: 65,
            decay: 38,
            accent: 65,
            drive: 25,
            filter_attack: 25,
            amp_decay: 100,
            amp_release: 25,
            slide_time: 50,
            key_track: 0,
            accent_decay: 50,
            pulse_width: 56,
            sub_level: 0,
            pre_drive: 0,
        }
    }
}

impl AcidPatch {
    pub fn clamped(self) -> Self {
        Self {
            waveform: self.waveform.min(1),
            tuning: self.tuning.clamp(-24, 24),
            cutoff: self.cutoff.min(100),
            resonance: self.resonance.min(100),
            env_mod: self.env_mod.min(100),
            decay: self.decay.min(100),
            accent: self.accent.min(100),
            drive: self.drive.min(100),
            filter_attack: self.filter_attack.min(100),
            amp_decay: self.amp_decay.min(100),
            amp_release: self.amp_release.min(100),
            slide_time: self.slide_time.min(100),
            key_track: self.key_track.min(100),
            accent_decay: self.accent_decay.min(100),
            pulse_width: self.pulse_width.clamp(5, 95),
            sub_level: self.sub_level.min(100),
            pre_drive: self.pre_drive.min(100),
        }
    }
}

/// Voice-level ChipTune/SID patch (`.ltstudio` only). An instrument with this
/// set plays through the live MOS 6581/8580 voice engine; `samples` carries
/// baked multisamples for XM/MOD export and fallback playback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidPatch {
    /// 0 = MOS 6581, 1 = MOS 8580.
    pub model: u8,
    /// 0 = PAL (985248 Hz), 1 = NTSC (1022727 Hz).
    pub clock: u8,
    /// 0..=7: TRI, SAW, SAW+TRI, PULSE, PULSE+TRI, PULSE+SAW, ALL, NOISE.
    pub waveform: u8,
    /// Pulse width percentage (1..=99).
    pub pulse_width: u8,
    /// ADSR nibbles (0..=15).
    pub attack: u8,
    pub decay: u8,
    pub sustain: u8,
    pub release: u8,
    /// 11-bit filter cutoff register value.
    pub cutoff: u16,
    /// Filter resonance nibble (0..=15).
    pub resonance: u8,
    /// 0=off, 1=low-pass, 2=band-pass, 3=high-pass, 4=notch.
    pub filter_mode: u8,
    /// Per-note filter cutoff sweep in percent of full range (-100..=100).
    pub filter_env_amount: i16,
    /// Filter envelope decay in SID frames (0..=255; 50/60 Hz).
    pub filter_env_decay: u8,
    /// Pulse-width LFO speed (0..=255; 0 = off).
    pub pwm_rate: u8,
    /// Pulse-width LFO depth in percent (0..=100).
    pub pwm_depth: u8,
    /// When true (SID file import), pitch changes on an already-gated voice
    /// update the frequency legato-style without restarting ADSR/oscillator
    /// phase, matching how a SID player changes frequency on a held gate.
    pub legato: bool,
    /// Enable SID ring modulation (triangle waveform only).
    pub ring_mod: bool,
    /// Enable hard oscillator sync from the internal modulator oscillator.
    pub sync: bool,
    /// Modulator oscillator pitch relative to the played note, in semitones
    /// (-48..=48). Hardware ring/sync use the modulator accumulator, so tuning
    /// is the only modulator parameter that affects the target voice.
    pub mod_pitch: i8,
}

impl Default for SidPatch {
    fn default() -> Self {
        SidPatch {
            model: 0,
            clock: 0,
            waveform: 3,
            pulse_width: 50,
            attack: 0,
            decay: 8,
            sustain: 12,
            release: 8,
            cutoff: 1024,
            resonance: 0,
            filter_mode: 0,
            filter_env_amount: 0,
            filter_env_decay: 0,
            pwm_rate: 0,
            pwm_depth: 0,
            legato: false,
            ring_mod: false,
            sync: false,
            mod_pitch: 12,
        }
    }
}

/// Studio LFO waveform labels (cycle order in the UI).
pub const STUDIO_LFO_WAVEFORMS: [(&str, &str); 6] = [
    ("Sine", "SIN"),
    ("Triangle", "TRI"),
    ("Saw Up", "SAW+"),
    ("Saw Down", "SAW-"),
    ("Square", "SQR"),
    ("Random", "RND"),
];

/// Studio modulation destination ids. `0` is unassigned; the rest match the
/// Studio knobs and a few global targets.
pub const STUDIO_LFO_OFF: u8 = 0;
pub const STUDIO_LFO_CUTOFF: u8 = 1;
pub const STUDIO_LFO_PITCH: u8 = 2;
pub const STUDIO_LFO_PW_BOTH: u8 = 3;
pub const STUDIO_LFO_PAN: u8 = 4;
pub const STUDIO_LFO_RESONANCE: u8 = 5;
pub const STUDIO_LFO_OSC2_DETUNE: u8 = 6;
pub const STUDIO_LFO_OSC2_MIX: u8 = 7;
pub const STUDIO_LFO_UNISON_DETUNE: u8 = 8;
pub const STUDIO_LFO_STEREO_SPREAD: u8 = 9;
pub const STUDIO_LFO_SUB_LEVEL: u8 = 10;
pub const STUDIO_LFO_NOISE_LEVEL: u8 = 11;
pub const STUDIO_LFO_FILTER_DRIVE: u8 = 12;
pub const STUDIO_LFO_FILT_ENV_AMT: u8 = 13;
pub const STUDIO_LFO_AMPLITUDE: u8 = 14;
pub const STUDIO_LFO_OSC1_PW: u8 = 15;
pub const STUDIO_LFO_OSC2_PW: u8 = 16;
pub const STUDIO_LFO_FILT_DECAY: u8 = 17;
pub const STUDIO_LFO_AMP_ATTACK: u8 = 18;
pub const STUDIO_LFO_AMP_RELEASE: u8 = 19;
pub const STUDIO_LFO_UNISON: u8 = 20;
pub const STUDIO_LFO_KEY_TRACK: u8 = 21;
pub const STUDIO_LFO_FILT_ATTACK: u8 = 22;
pub const STUDIO_LFO_FILT_SUSTAIN: u8 = 23;
pub const STUDIO_LFO_FILT_RELEASE: u8 = 24;
pub const STUDIO_LFO_AMP_DECAY: u8 = 25;
pub const STUDIO_LFO_AMP_SUSTAIN: u8 = 26;
pub const STUDIO_LFO_GLIDE: u8 = 27;
pub const STUDIO_LFO_TUNING: u8 = 28;
pub const STUDIO_LFO_GAIN: u8 = 29;

/// Full and compact display names indexed by destination id.
pub const STUDIO_LFO_TARGETS: [(&str, &str); 30] = [
    ("Off", "OFF"),
    ("Cutoff", "CUT"),
    ("Pitch", "PIT"),
    ("Pulse Width", "PWS"),
    ("Pan", "PAN"),
    ("Resonance", "RES"),
    ("Osc 2 Detune", "O2D"),
    ("Osc 2 Mix", "O2M"),
    ("Unison Detune", "UDT"),
    ("Stereo Spread", "SPR"),
    ("Sub Level", "SUB"),
    ("Noise Level", "NOI"),
    ("Filter Drive", "DRV"),
    ("Filter Env Amt", "FEN"),
    ("Amplitude", "AMP"),
    ("Osc 1 PW", "1PW"),
    ("Osc 2 PW", "2PW"),
    ("Filter Decay", "FDK"),
    ("Amp Attack", "ATK"),
    ("Amp Release", "REL"),
    ("Unison", "UNI"),
    ("Key Track", "KTR"),
    ("Filter Attack", "FAT"),
    ("Filter Sustain", "FSU"),
    ("Filter Release", "FRL"),
    ("Amp Decay", "ADK"),
    ("Amp Sustain", "ASU"),
    ("Glide", "GLD"),
    ("Tuning", "TUN"),
    ("Gain", "GAN"),
];

/// One assignable Studio LFO modulator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StudioLfo {
    /// Waveform: 0=Sine, 1=Triangle, 2=Saw Up, 3=Saw Down, 4=Square, 5=Random.
    pub waveform: u8,
    /// Rate 0..=100 (~0.05..20 Hz exponential).
    pub rate: u8,
    /// Depth 0..=100.
    pub depth: u8,
    /// Destination id from `STUDIO_LFO_*` (0 = Off).
    pub target: u8,
}

impl Default for StudioLfo {
    fn default() -> Self {
        Self {
            waveform: 0,
            rate: 28,
            depth: 0,
            target: STUDIO_LFO_OFF,
        }
    }
}

impl StudioLfo {
    pub fn clamped(self) -> Self {
        Self {
            waveform: self.waveform.min(5),
            rate: self.rate.min(100),
            depth: self.depth.min(100),
            target: self.target.min(29),
        }
    }

    pub fn active(&self) -> bool {
        self.depth > 0 && self.target != STUDIO_LFO_OFF
    }

    pub fn wave_name(&self) -> &'static str {
        STUDIO_LFO_WAVEFORMS[self.waveform.min(5) as usize].0
    }

    pub fn wave_short(&self) -> &'static str {
        STUDIO_LFO_WAVEFORMS[self.waveform.min(5) as usize].1
    }

    pub fn target_name(&self) -> &'static str {
        STUDIO_LFO_TARGETS[self.target.min(29) as usize].0
    }

    pub fn target_short(&self) -> &'static str {
        STUDIO_LFO_TARGETS[self.target.min(29) as usize].1
    }
}

/// Flagship live stereo polyBLEP **Studio** synthesizer patch (`.ltstudio` only).
/// Stored as a `SoundModel::Studio` layer recipe in `Sample::generator`; XM/MOD
/// exports fall back to the rendered sample PCM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StudioPatch {
    /// Osc 1 waveform: 0=Saw, 1=Pulse, 2=Triangle, 3=Sine, 4=Fold.
    pub osc1_wave: u8,
    /// Osc 1 octave offset (-2..=2).
    pub osc1_octave: i8,
    /// Osc 1 pulse width (5..=95%).
    pub osc1_pw: u8,
    /// Osc 2 waveform: 0=Saw, 1=Pulse, 2=Triangle, 3=Sine, 4=Fold.
    pub osc2_wave: u8,
    /// Osc 2 octave offset (-2..=2).
    pub osc2_octave: i8,
    /// Osc 2 detune in cents (-100..=100).
    pub osc2_detune: i8,
    /// Osc 2 mix level (0..=100).
    pub osc2_mix: u8,
    /// Osc 2 pulse width (5..=95%).
    pub osc2_pw: u8,
    /// Unison voice count per oscillator (1..=5).
    pub unison: u8,
    /// Unison detune spread in cents (0..=100).
    pub unison_detune: u8,
    /// Stereo spread of unison voices (0..=100%).
    pub stereo_spread: u8,
    /// Sub-oscillator level one octave below Osc 1 (0..=100).
    pub sub_level: u8,
    /// White noise level (0..=100).
    pub noise_level: u8,
    /// Multimode SVF filter mode: 0=LP, 1=BP, 2=HP, 3=Notch.
    pub filter_mode: u8,
    /// Filter cutoff (0..=100; exponential ~40 Hz..18 kHz).
    pub cutoff: u8,
    /// Filter resonance (0..=100).
    pub resonance: u8,
    /// Filter keyboard tracking (0..=100%).
    pub key_track: u8,
    /// Pre-filter soft saturation/drive (0..=100).
    pub filter_drive: u8,
    /// Bipolar filter envelope depth (-100..=100).
    pub filt_env_amt: i8,
    /// Filter ADSR (0..=100).
    pub filt_attack: u8,
    pub filt_decay: u8,
    pub filt_sustain: u8,
    pub filt_release: u8,
    /// Amp ADSR (0..=100).
    pub amp_attack: u8,
    pub amp_decay: u8,
    pub amp_sustain: u8,
    pub amp_release: u8,
    /// Assignable LFO modulator 1.
    pub lfo1: StudioLfo,
    /// Assignable LFO modulator 2.
    pub lfo2: StudioLfo,
    /// Portamento/glide time (0..=100).
    pub glide: u8,
    /// Master semitone tuning (-24..=24).
    pub tuning: i8,
    /// Output gain scaling (0..=100; 75 = nominal unity).
    pub gain: u8,
}

impl Default for StudioPatch {
    fn default() -> Self {
        Self {
            osc1_wave: 0,
            osc1_octave: 0,
            osc1_pw: 50,
            osc2_wave: 0,
            osc2_octave: 0,
            osc2_detune: 9,
            osc2_mix: 55,
            osc2_pw: 50,
            unison: 3,
            unison_detune: 18,
            stereo_spread: 75,
            sub_level: 25,
            noise_level: 0,
            filter_mode: 0,
            cutoff: 68,
            resonance: 24,
            key_track: 50,
            filter_drive: 15,
            filt_env_amt: 45,
            filt_attack: 5,
            filt_decay: 42,
            filt_sustain: 30,
            filt_release: 38,
            amp_attack: 4,
            amp_decay: 35,
            amp_sustain: 80,
            amp_release: 32,
            lfo1: StudioLfo::default(),
            lfo2: StudioLfo {
                rate: 20,
                ..StudioLfo::default()
            },
            glide: 0,
            tuning: 0,
            gain: 75,
        }
    }
}

impl StudioPatch {
    pub fn clamped(self) -> Self {
        Self {
            osc1_wave: self.osc1_wave.min(4),
            osc1_octave: self.osc1_octave.clamp(-2, 2),
            osc1_pw: self.osc1_pw.clamp(5, 95),
            osc2_wave: self.osc2_wave.min(4),
            osc2_octave: self.osc2_octave.clamp(-2, 2),
            osc2_detune: self.osc2_detune.clamp(-100, 100),
            osc2_mix: self.osc2_mix.min(100),
            osc2_pw: self.osc2_pw.clamp(5, 95),
            unison: self.unison.clamp(1, 5),
            unison_detune: self.unison_detune.min(100),
            stereo_spread: self.stereo_spread.min(100),
            sub_level: self.sub_level.min(100),
            noise_level: self.noise_level.min(100),
            filter_mode: self.filter_mode.min(3),
            cutoff: self.cutoff.min(100),
            resonance: self.resonance.min(100),
            key_track: self.key_track.min(100),
            filter_drive: self.filter_drive.min(100),
            filt_env_amt: self.filt_env_amt.clamp(-100, 100),
            filt_attack: self.filt_attack.min(100),
            filt_decay: self.filt_decay.min(100),
            filt_sustain: self.filt_sustain.min(100),
            filt_release: self.filt_release.min(100),
            amp_attack: self.amp_attack.min(100),
            amp_decay: self.amp_decay.min(100),
            amp_sustain: self.amp_sustain.min(100),
            amp_release: self.amp_release.min(100),
            lfo1: self.lfo1.clamped(),
            lfo2: self.lfo2.clamped(),
            glide: self.glide.min(100),
            tuning: self.tuning.clamp(-24, 24),
            gain: self.gain.min(100),
        }
    }
}
