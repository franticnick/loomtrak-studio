//! Flagship live stereo **Studio** synthesizer (`SoundModel::Studio`).
//!
//! Designed to break free of XM's 8363 Hz mono sample limits while running
//! natively inside the LoomTrak Studio real-time mixer:
//! - Dual band-limited PolyBLEP oscillators (Saw, Pulse, Triangle, Sine, Fold)
//! - Up to 5x unison detune with true stereo pan spread
//! - Sub-oscillator (-1 octave) and deterministic white noise
//! - Stereo zero-delay-feedback (TPT) multimode SVF (LP / BP / HP / Notch)
//!   with pre-filter soft saturation and keyboard tracking
//! - Dedicated Amp ADSR + bipolar Filter ADSR
//! - Two assignable LFO modulators (6 waveforms, any Studio knob/global target)
//!   plus exponential portamento glide

use std::f32::consts::{PI, TAU};

use crate::error::{format_err, Result};
use crate::model::{
    Instrument, LoopType, Sample, StudioLfo, StudioPatch, STUDIO_LFO_AMPLITUDE,
    STUDIO_LFO_AMP_ATTACK, STUDIO_LFO_AMP_DECAY, STUDIO_LFO_AMP_RELEASE, STUDIO_LFO_AMP_SUSTAIN,
    STUDIO_LFO_CUTOFF, STUDIO_LFO_FILTER_DRIVE, STUDIO_LFO_FILT_ATTACK, STUDIO_LFO_FILT_DECAY,
    STUDIO_LFO_FILT_ENV_AMT, STUDIO_LFO_FILT_RELEASE, STUDIO_LFO_FILT_SUSTAIN, STUDIO_LFO_GAIN,
    STUDIO_LFO_GLIDE, STUDIO_LFO_KEY_TRACK, STUDIO_LFO_NOISE_LEVEL, STUDIO_LFO_OFF,
    STUDIO_LFO_OSC1_PW, STUDIO_LFO_OSC2_DETUNE, STUDIO_LFO_OSC2_MIX, STUDIO_LFO_OSC2_PW,
    STUDIO_LFO_PAN, STUDIO_LFO_PITCH, STUDIO_LFO_PW_BOTH, STUDIO_LFO_RESONANCE,
    STUDIO_LFO_STEREO_SPREAD, STUDIO_LFO_SUB_LEVEL, STUDIO_LFO_TARGETS, STUDIO_LFO_TUNING,
    STUDIO_LFO_UNISON, STUDIO_LFO_UNISON_DETUNE, STUDIO_LFO_WAVEFORMS,
};
use crate::wav;

/// Maximum unison voices supported per oscillator.
pub const MAX_UNISON: usize = 5;

/// Binary length of an encoded [`StudioPatch`] inside a Sound Lab recipe.
pub const STUDIO_PATCH_BYTES: usize = 38;

/// Length of the pre-LFO-modulator Studio patch blob (recipe format v4).
pub const STUDIO_LEGACY_PATCH_BYTES: usize = 33;

/// Studio-quality preview render rate (Hz).
pub const STUDIO_RATE: u32 = 44_100;

fn push_lfo(out: &mut Vec<u8>, lfo: StudioLfo) {
    let lfo = lfo.clamped();
    out.push(lfo.waveform);
    out.push(lfo.rate);
    out.push(lfo.depth);
    out.push(lfo.target);
}

fn read_lfo(s: &[u8]) -> StudioLfo {
    StudioLfo {
        waveform: s[0],
        rate: s[1],
        depth: s[2],
        target: s[3],
    }
    .clamped()
}

/// Encode a [`StudioPatch`] into 38 compact bytes.
pub fn encode_patch(p: &StudioPatch, out: &mut Vec<u8>) {
    let p = p.clamped();
    out.push(p.osc1_wave);
    out.push(p.osc1_octave as u8);
    out.push(p.osc1_pw);
    out.push(p.osc2_wave);
    out.push(p.osc2_octave as u8);
    out.push(p.osc2_detune as u8);
    out.push(p.osc2_mix);
    out.push(p.osc2_pw);
    out.push(p.unison);
    out.push(p.unison_detune);
    out.push(p.stereo_spread);
    out.push(p.sub_level);
    out.push(p.noise_level);
    out.push(p.filter_mode);
    out.push(p.cutoff);
    out.push(p.resonance);
    out.push(p.key_track);
    out.push(p.filter_drive);
    out.push(p.filt_env_amt as u8);
    out.push(p.filt_attack);
    out.push(p.filt_decay);
    out.push(p.filt_sustain);
    out.push(p.filt_release);
    out.push(p.amp_attack);
    out.push(p.amp_decay);
    out.push(p.amp_sustain);
    out.push(p.amp_release);
    push_lfo(out, p.lfo1);
    push_lfo(out, p.lfo2);
    out.push(p.glide);
    out.push(p.tuning as u8);
    out.push(p.gain);
}

/// Decode a [`StudioPatch`] written by [`encode_patch`].
pub fn decode_patch(data: &[u8], pos: &mut usize) -> Result<StudioPatch> {
    if *pos + STUDIO_PATCH_BYTES > data.len() {
        return format_err("truncated Studio synth patch");
    }
    let s = &data[*pos..*pos + STUDIO_PATCH_BYTES];
    *pos += STUDIO_PATCH_BYTES;
    Ok(StudioPatch {
        osc1_wave: s[0],
        osc1_octave: s[1] as i8,
        osc1_pw: s[2],
        osc2_wave: s[3],
        osc2_octave: s[4] as i8,
        osc2_detune: s[5] as i8,
        osc2_mix: s[6],
        osc2_pw: s[7],
        unison: s[8],
        unison_detune: s[9],
        stereo_spread: s[10],
        sub_level: s[11],
        noise_level: s[12],
        filter_mode: s[13],
        cutoff: s[14],
        resonance: s[15],
        key_track: s[16],
        filter_drive: s[17],
        filt_env_amt: s[18] as i8,
        filt_attack: s[19],
        filt_decay: s[20],
        filt_sustain: s[21],
        filt_release: s[22],
        amp_attack: s[23],
        amp_decay: s[24],
        amp_sustain: s[25],
        amp_release: s[26],
        lfo1: read_lfo(&s[27..31]),
        lfo2: read_lfo(&s[31..35]),
        glide: s[35],
        tuning: s[36] as i8,
        gain: s[37],
    }
    .clamped())
}

/// Decode a legacy 33-byte Studio patch (recipe format v4). The original
/// single LFO becomes LFO 1 with the equivalent destination id.
pub fn decode_patch_legacy(data: &[u8], pos: &mut usize) -> Result<StudioPatch> {
    if *pos + STUDIO_LEGACY_PATCH_BYTES > data.len() {
        return format_err("truncated Studio synth patch");
    }
    let s = &data[*pos..*pos + STUDIO_LEGACY_PATCH_BYTES];
    *pos += STUDIO_LEGACY_PATCH_BYTES;
    let old_target = s[29].min(3);
    // Legacy dests 0=CUT,1=PIT,2=PW,3=PAN map to ids 1..=4 (0 is Off).
    let lfo1 = StudioLfo {
        waveform: 0,
        rate: s[27],
        depth: s[28],
        target: if s[28] > 0 {
            old_target + 1
        } else {
            STUDIO_LFO_OFF
        },
    };
    Ok(StudioPatch {
        osc1_wave: s[0],
        osc1_octave: s[1] as i8,
        osc1_pw: s[2],
        osc2_wave: s[3],
        osc2_octave: s[4] as i8,
        osc2_detune: s[5] as i8,
        osc2_mix: s[6],
        osc2_pw: s[7],
        unison: s[8],
        unison_detune: s[9],
        stereo_spread: s[10],
        sub_level: s[11],
        noise_level: s[12],
        filter_mode: s[13],
        cutoff: s[14],
        resonance: s[15],
        key_track: s[16],
        filter_drive: s[17],
        filt_env_amt: s[18] as i8,
        filt_attack: s[19],
        filt_decay: s[20],
        filt_sustain: s[21],
        filt_release: s[22],
        amp_attack: s[23],
        amp_decay: s[24],
        amp_sustain: s[25],
        amp_release: s[26],
        lfo1: lfo1.clamped(),
        lfo2: StudioLfo {
            rate: 20,
            ..StudioLfo::default()
        },
        glide: s[30],
        tuning: s[31] as i8,
        gain: s[32],
    }
    .clamped())
}

/// Return the live Studio patch attached to a sample layer, if present.
pub fn sample_studio_patch(sample: &Sample) -> Option<StudioPatch> {
    sample
        .generator
        .as_deref()
        .filter(|p| p.model == crate::synth::SoundModel::Studio)
        .map(|p| p.studio)
}

/// True when any layer on `ins` carries a live Studio synth patch.
pub fn instrument_has_studio(ins: &Instrument) -> bool {
    ins.samples.iter().any(|s| sample_studio_patch(s).is_some())
}

/// Short display label for a Studio oscillator waveform.
pub fn wave_name(wave: u8) -> &'static str {
    match wave {
        0 => "SAW",
        1 => "PLS",
        2 => "TRI",
        3 => "SIN",
        _ => "FLD",
    }
}

/// Short display label for a Studio filter mode.
pub fn filter_mode_name(mode: u8) -> &'static str {
    match mode {
        0 => "LP",
        1 => "BP",
        2 => "HP",
        _ => "NCH",
    }
}

/// Short display label for a Studio LFO target.
pub fn lfo_target_name(target: u8) -> &'static str {
    STUDIO_LFO_TARGETS[(target as usize).min(STUDIO_LFO_TARGETS.len() - 1)].0
}

/// Compact display label for a Studio LFO target.
pub fn lfo_target_short(target: u8) -> &'static str {
    STUDIO_LFO_TARGETS[(target as usize).min(STUDIO_LFO_TARGETS.len() - 1)].1
}

/// Short display label for a Studio LFO waveform.
pub fn lfo_wave_name(waveform: u8) -> &'static str {
    STUDIO_LFO_WAVEFORMS[(waveform as usize).min(STUDIO_LFO_WAVEFORMS.len() - 1)].0
}

/// Compact display label for a Studio LFO waveform.
pub fn lfo_wave_short(waveform: u8) -> &'static str {
    STUDIO_LFO_WAVEFORMS[(waveform as usize).min(STUDIO_LFO_WAVEFORMS.len() - 1)].1
}

/// Exponential LFO rate mapping: 0..=100 -> ~0.05..20 Hz.
pub fn lfo_rate_hz(rate: u8) -> f32 {
    0.05 * 400.0_f32.powf(rate.min(100) as f32 / 100.0)
}

/// Evaluate one bipolar LFO waveform at `phase` (0..1).
#[inline]
fn lfo_wave(waveform: u8, phase: f32, hold: f32) -> f32 {
    match waveform {
        0 => (TAU * phase).sin(),
        1 => 1.0 - 4.0 * (phase - 0.5).abs(),
        2 => 2.0 * phase - 1.0,
        3 => 1.0 - 2.0 * phase,
        4 => {
            if phase < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        _ => hold,
    }
}

#[inline]
fn note_to_hz(note: u8) -> f32 {
    // Tracker note 49 = C-4 (MIDI 60, ~261.6256 Hz).
    let midi = note.clamp(1, 119) as f32 + 11.0;
    440.0 * 2.0_f32.powf((midi - 69.0) / 12.0)
}

#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

#[inline]
fn osc_sample(wave: u8, t: f32, dt: f32, pw: f32, tri_int: &mut f32) -> f32 {
    let dt = dt.clamp(1e-6, 0.45);
    match wave {
        0 => {
            // Anti-aliased sawtooth.
            2.0 * t - 1.0 - poly_blep(t, dt)
        }
        1 => {
            // Anti-aliased variable-width pulse (DC-compensated).
            let raw = if t < pw { 1.0 } else { -1.0 };
            let mut y = raw + poly_blep(t, dt);
            let t2 = (t + 1.0 - pw).fract();
            y -= poly_blep(t2, dt);
            y - (2.0 * pw - 1.0) * 0.5
        }
        2 => {
            // Leaky-integrated BLEP square -> smooth band-limited triangle.
            let mut sq = if t < 0.5 { 1.0 } else { -1.0 };
            sq += poly_blep(t, dt);
            let t2 = (t + 0.5).fract();
            sq -= poly_blep(t2, dt);
            *tri_int = (dt * 4.0 * sq + (1.0 - dt * 2.0) * *tri_int).clamp(-1.5, 1.5);
            *tri_int
        }
        3 => (TAU * t).sin(),
        _ => {
            // Soft harmonic wavefolder over sine/saw blend for modern FM-like edge.
            let base = (TAU * t).sin() * 0.65 + (2.0 * t - 1.0 - poly_blep(t, dt)) * 0.35;
            (base * 2.1).sin() * 0.9
        }
    }
}

#[inline]
fn adsr_time_secs(v: u8, min_s: f32, max_s: f32) -> f32 {
    let x = v.min(100) as f32 / 100.0;
    min_s * (max_s / min_s).powf(x)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EnvStage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy, Debug)]
struct Adsr {
    stage: EnvStage,
    level: f32,
}

impl Adsr {
    fn new() -> Self {
        Self {
            stage: EnvStage::Idle,
            level: 0.0,
        }
    }

    fn trigger(&mut self) {
        self.stage = EnvStage::Attack;
    }

    fn release(&mut self) {
        if self.stage != EnvStage::Idle {
            self.stage = EnvStage::Release;
        }
    }

    #[inline]
    fn tick(&mut self, sr: f32, a: u8, d: u8, s: u8, r: u8) -> f32 {
        let sus = s.min(100) as f32 / 100.0;
        match self.stage {
            EnvStage::Idle => 0.0,
            EnvStage::Attack => {
                let atk_s = if a == 0 {
                    0.0005
                } else {
                    adsr_time_secs(a, 0.001, 2.5)
                };
                self.level += 1.0 / (atk_s * sr).max(1.0);
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = EnvStage::Decay;
                }
                self.level
            }
            EnvStage::Decay => {
                let dec_s = adsr_time_secs(d, 0.008, 3.5);
                let coeff = (-1.0 / (dec_s * sr * 0.25).max(1.0)).exp();
                self.level = sus + (self.level - sus) * coeff;
                if (self.level - sus).abs() < 0.001 {
                    self.level = sus;
                    self.stage = EnvStage::Sustain;
                }
                self.level
            }
            EnvStage::Sustain => {
                self.level = sus;
                self.level
            }
            EnvStage::Release => {
                let rel_s = adsr_time_secs(r, 0.004, 4.0);
                let coeff = (-1.0 / (rel_s * sr * 0.25).max(1.0)).exp();
                self.level *= coeff;
                if self.level < 0.0008 {
                    self.level = 0.0;
                    self.stage = EnvStage::Idle;
                }
                self.level
            }
        }
    }
}

/// Stereo zero-delay-feedback (TPT) state-variable filter.
#[derive(Clone, Copy, Debug, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    #[inline]
    fn process(&mut self, x: f32, cutoff_hz: f32, res: f32, sr: f32, mode: u8) -> f32 {
        let fc = cutoff_hz.clamp(25.0, (sr * 0.45).max(40.0));
        let g = (PI * fc / sr).tan();
        let k = (2.0 - 1.92 * res.clamp(0.0, 0.99)).max(0.08);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = (2.0 * v1 - self.ic1).clamp(-16.0, 16.0);
        self.ic2 = (2.0 * v2 - self.ic2).clamp(-16.0, 16.0);
        match mode {
            0 => v2,              // LP
            1 => v1,              // BP
            2 => x - k * v1 - v2, // HP
            _ => x - k * v1,      // Notch
        }
    }
}

/// Live stereo polyBLEP synthesizer voice.
#[derive(Clone, Debug)]
pub struct StudioVoice {
    patch: StudioPatch,
    sample_rate: f32,
    freq: f32,
    target_freq: f32,
    phase1: [f32; MAX_UNISON],
    phase2: [f32; MAX_UNISON],
    tri1: [f32; MAX_UNISON],
    tri2: [f32; MAX_UNISON],
    sub_phase: f32,
    lfo_phase: [f32; 2],
    lfo_hold: [f32; 2],
    lfo_rng: u32,
    rng: u32,
    amp_env: Adsr,
    filt_env: Adsr,
    svf_l: Svf,
    svf_r: Svf,
    gate: bool,
}

impl StudioVoice {
    pub fn new(patch: StudioPatch, note: u8, sample_rate: f32) -> Self {
        let patch = patch.clamped();
        let hz = note_to_hz(note) * 2.0_f32.powf(patch.tuning as f32 / 12.0);
        // Spread initial oscillator phases deterministically to avoid clicky unison spikes.
        let mut phase1 = [0.0f32; MAX_UNISON];
        let mut phase2 = [0.0f32; MAX_UNISON];
        for i in 0..MAX_UNISON {
            phase1[i] = (i as f32 * 0.19).fract();
            phase2[i] = (0.37 + i as f32 * 0.23).fract();
        }
        let mut voice = Self {
            patch,
            sample_rate: sample_rate.max(8_000.0),
            freq: hz,
            target_freq: hz,
            phase1,
            phase2,
            tri1: [0.0; MAX_UNISON],
            tri2: [0.0; MAX_UNISON],
            sub_phase: 0.0,
            lfo_phase: [0.0; 2],
            lfo_hold: [0.35, -0.35],
            lfo_rng: 0x7A3C_91E5 ^ ((note as u32).wrapping_mul(0x85EB_CA6B)) | 1,
            rng: 0x51F7_D3A1 ^ ((note as u32).wrapping_mul(0x9E37_79B1)) | 1,
            amp_env: Adsr::new(),
            filt_env: Adsr::new(),
            svf_l: Svf::default(),
            svf_r: Svf::default(),
            gate: true,
        };
        voice.amp_env.trigger();
        voice.filt_env.trigger();
        voice
    }

    pub fn retrigger(&mut self, patch: StudioPatch, note: u8, sample_rate: f32) {
        self.patch = patch.clamped();
        self.sample_rate = sample_rate.max(8_000.0);
        let hz = note_to_hz(note) * 2.0_f32.powf(self.patch.tuning as f32 / 12.0);
        self.target_freq = hz;
        if self.patch.glide == 0 {
            self.freq = hz;
        }
        self.amp_env.trigger();
        self.filt_env.trigger();
        self.gate = true;
    }

    pub fn set_patch_live(&mut self, patch: StudioPatch) {
        self.patch = patch.clamped();
    }

    pub fn set_frequency_hz(&mut self, hz: f32) {
        if hz.is_finite() && hz > 5.0 {
            let tuned = hz * 2.0_f32.powf(self.patch.tuning as f32 / 12.0);
            self.target_freq = tuned.clamp(16.0, self.sample_rate * 0.44);
            if self.patch.glide == 0 {
                self.freq = self.target_freq;
            }
        }
    }

    pub fn note_off(&mut self) {
        self.gate = false;
        self.amp_env.release();
        self.filt_env.release();
    }

    pub fn gate_on(&self) -> bool {
        self.gate
    }

    pub fn finished(&self) -> bool {
        self.amp_env.stage == EnvStage::Idle && self.amp_env.level <= 0.0001
    }

    /// Live modulator readout for the UI: per LFO `(phase 0..1, depth-scaled
    /// bipolar value)`. A pure function of the voice's current LFO state, so it
    /// can be sampled between buffers without touching the audio path.
    pub fn lfo_state(&self) -> [(f32, f32); 2] {
        let mut out = [(0.0f32, 0.0f32); 2];
        for (i, lfo) in [self.patch.lfo1, self.patch.lfo2].iter().enumerate() {
            let value = if lfo.active() {
                lfo_wave(lfo.waveform, self.lfo_phase[i], self.lfo_hold[i])
                    * (lfo.depth as f32 / 100.0)
            } else {
                0.0
            };
            out[i] = (self.lfo_phase[i], value);
        }
        out
    }

    /// True when both LFOs match `patch`, i.e. a readout taken from this voice
    /// shows how that patch's modulators are moving right now.
    pub fn lfos_match(&self, patch: &StudioPatch) -> bool {
        self.patch.lfo1 == patch.lfo1.clamped() && self.patch.lfo2 == patch.lfo2.clamped()
    }

    #[inline]
    fn next_noise(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x as i32) as f32 / i32::MAX as f32
    }

    #[inline]
    fn next_lfo_noise(&mut self) -> f32 {
        let mut x = self.lfo_rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.lfo_rng = x;
        (x as i32) as f32 / i32::MAX as f32
    }

    /// Advance both LFOs and return their bipolar depth-scaled values.
    fn evaluate_lfos(&mut self, p: &StudioPatch, sr: f32) -> [f32; 2] {
        let mut out = [0.0f32; 2];
        for (i, lfo) in [p.lfo1, p.lfo2].iter().enumerate() {
            let prev = self.lfo_phase[i];
            let next = (prev + lfo_rate_hz(lfo.rate) / sr).fract();
            self.lfo_phase[i] = next;
            if next < prev {
                self.lfo_hold[i] = self.next_lfo_noise();
            }
            if lfo.active() {
                out[i] =
                    lfo_wave(lfo.waveform, next, self.lfo_hold[i]) * (lfo.depth as f32 / 100.0);
            }
        }
        out
    }

    /// Generate the next stereo sample frame `(left, right)`.
    pub fn next_frame(&mut self) -> (f32, f32) {
        let p = self.patch;
        let sr = self.sample_rate;

        let lfo_vals = self.evaluate_lfos(&p, sr);
        let mut m_cutoff = 0.0f32;
        let mut m_pitch = 0.0f32;
        let mut m_pw_both = 0.0f32;
        let mut m_pan = 0.0f32;
        let mut m_res = 0.0f32;
        let mut m_o2_detune = 0.0f32;
        let mut m_o2_mix = 0.0f32;
        let mut m_uni_detune = 0.0f32;
        let mut m_spread = 0.0f32;
        let mut m_sub = 0.0f32;
        let mut m_noise = 0.0f32;
        let mut m_drive = 0.0f32;
        let mut m_fenv = 0.0f32;
        let mut m_amp = 0.0f32;
        let mut m_pw1 = 0.0f32;
        let mut m_pw2 = 0.0f32;
        let mut m_fdecay = 0.0f32;
        let mut m_aattack = 0.0f32;
        let mut m_arelease = 0.0f32;
        let mut m_unison = 0.0f32;
        let mut m_keytrack = 0.0f32;
        let mut m_fattack = 0.0f32;
        let mut m_fsustain = 0.0f32;
        let mut m_frelease = 0.0f32;
        let mut m_adecay = 0.0f32;
        let mut m_asustain = 0.0f32;
        let mut m_glide = 0.0f32;
        let mut m_tuning = 0.0f32;
        let mut m_gain = 0.0f32;
        let mut pan_active = false;
        for (i, lfo) in [p.lfo1, p.lfo2].iter().enumerate() {
            if !lfo.active() {
                continue;
            }
            let v = lfo_vals[i];
            match lfo.target {
                STUDIO_LFO_CUTOFF => m_cutoff += v,
                STUDIO_LFO_PITCH => m_pitch += v,
                STUDIO_LFO_PW_BOTH => m_pw_both += v,
                STUDIO_LFO_PAN => {
                    m_pan += v;
                    pan_active = true;
                }
                STUDIO_LFO_RESONANCE => m_res += v,
                STUDIO_LFO_OSC2_DETUNE => m_o2_detune += v,
                STUDIO_LFO_OSC2_MIX => m_o2_mix += v,
                STUDIO_LFO_UNISON_DETUNE => m_uni_detune += v,
                STUDIO_LFO_STEREO_SPREAD => m_spread += v,
                STUDIO_LFO_SUB_LEVEL => m_sub += v,
                STUDIO_LFO_NOISE_LEVEL => m_noise += v,
                STUDIO_LFO_FILTER_DRIVE => m_drive += v,
                STUDIO_LFO_FILT_ENV_AMT => m_fenv += v,
                STUDIO_LFO_AMPLITUDE => m_amp += v,
                STUDIO_LFO_OSC1_PW => m_pw1 += v,
                STUDIO_LFO_OSC2_PW => m_pw2 += v,
                STUDIO_LFO_FILT_DECAY => m_fdecay += v,
                STUDIO_LFO_AMP_ATTACK => m_aattack += v,
                STUDIO_LFO_AMP_RELEASE => m_arelease += v,
                STUDIO_LFO_UNISON => m_unison += v,
                STUDIO_LFO_KEY_TRACK => m_keytrack += v,
                STUDIO_LFO_FILT_ATTACK => m_fattack += v,
                STUDIO_LFO_FILT_SUSTAIN => m_fsustain += v,
                STUDIO_LFO_FILT_RELEASE => m_frelease += v,
                STUDIO_LFO_AMP_DECAY => m_adecay += v,
                STUDIO_LFO_AMP_SUSTAIN => m_asustain += v,
                STUDIO_LFO_GLIDE => m_glide += v,
                STUDIO_LFO_TUNING => m_tuning += v,
                STUDIO_LFO_GAIN => m_gain += v,
                _ => {}
            }
        }
        let mod_u8 = |base: u8, m: f32, span: f32| -> u8 {
            (base as f32 + m * span).round().clamp(0.0, 100.0) as u8
        };

        // Exponential portamento glide.
        let glide = mod_u8(p.glide, m_glide, 50.0);
        if glide > 0 {
            let tau = adsr_time_secs(glide, 0.004, 0.6);
            let k = 1.0 - (-1.0 / (tau * sr).max(1.0)).exp();
            self.freq += (self.target_freq - self.freq) * k;
        } else {
            self.freq = self.target_freq;
        }

        let pitch_mod = 2.0_f32.powf((m_pitch * 2.0 + m_tuning * 12.0) / 12.0);
        let pw1 = (p.osc1_pw as f32 / 100.0 + m_pw_both * 0.35 + m_pw1 * 0.35).clamp(0.05, 0.95);
        let pw2 = (p.osc2_pw as f32 / 100.0 + m_pw_both * 0.35 + m_pw2 * 0.35).clamp(0.05, 0.95);

        let osc2_detune = (p.osc2_detune as f32 + m_o2_detune * 100.0).clamp(-100.0, 100.0);
        let f1_base = self.freq * pitch_mod * 2.0_f32.powf(p.osc1_octave as f32);
        let f2_base =
            self.freq * pitch_mod * 2.0_f32.powf(p.osc2_octave as f32 + osc2_detune / 1200.0);
        let osc2_mix = (p.osc2_mix as f32 / 100.0 + m_o2_mix * 0.5).clamp(0.0, 1.0);

        let uni = ((p.unison as f32 + m_unison * 2.0)
            .round()
            .clamp(1.0, MAX_UNISON as f32)) as usize;
        let uni_cents = (p.unison_detune as f32 + m_uni_detune * 50.0).clamp(0.0, 100.0);
        let spread = (p.stereo_spread as f32 / 100.0 + m_spread * 0.5).clamp(0.0, 1.0);

        let mut acc_l = 0.0f32;
        let mut acc_r = 0.0f32;
        let inv_uni = 1.0 / (uni as f32).sqrt();

        for u in 0..uni {
            let norm = if uni == 1 {
                0.0
            } else {
                (u as f32 / (uni - 1) as f32) * 2.0 - 1.0
            };
            let detune_ratio = 2.0_f32.powf((norm * uni_cents) / 1200.0);
            let dt1 = (f1_base * detune_ratio / sr).clamp(1e-6, 0.45);
            let dt2 = (f2_base * detune_ratio / sr).clamp(1e-6, 0.45);
            self.phase1[u] = (self.phase1[u] + dt1).fract();
            self.phase2[u] = (self.phase2[u] + dt2).fract();
            let s1 = osc_sample(p.osc1_wave, self.phase1[u], dt1, pw1, &mut self.tri1[u]);
            let s2 = if osc2_mix > 0.001 {
                osc_sample(p.osc2_wave, self.phase2[u], dt2, pw2, &mut self.tri2[u]) * osc2_mix
            } else {
                0.0
            };
            let sig = s1 + s2;
            let pan = (0.5 + 0.5 * norm * spread).clamp(0.0, 1.0);
            let gl = (pan * PI * 0.5).cos();
            let gr = (pan * PI * 0.5).sin();
            acc_l += sig * gl;
            acc_r += sig * gr;
        }
        acc_l *= inv_uni * 0.55;
        acc_r *= inv_uni * 0.55;

        // Sub oscillator (-1 octave sine) + noise.
        let sub_amt = (p.sub_level as f32 / 100.0 + m_sub * 0.5).clamp(0.0, 1.0);
        if sub_amt > 0.001 {
            let sub_dt = (self.freq * pitch_mod * 0.5 / sr).clamp(1e-6, 0.45);
            self.sub_phase = (self.sub_phase + sub_dt).fract();
            let sub = (TAU * self.sub_phase).sin() * sub_amt * 0.45;
            acc_l += sub;
            acc_r += sub;
        }
        let noise_amt = (p.noise_level as f32 / 100.0 + m_noise * 0.5).clamp(0.0, 1.0);
        if noise_amt > 0.001 {
            let n = self.next_noise() * noise_amt * 0.32;
            acc_l += n;
            acc_r += n;
        }

        // Envelopes with optional LFO modulation on timing/stages.
        let a_env = self.amp_env.tick(
            sr,
            mod_u8(p.amp_attack, m_aattack, 50.0),
            mod_u8(p.amp_decay, m_adecay, 50.0),
            mod_u8(p.amp_sustain, m_asustain, 50.0),
            mod_u8(p.amp_release, m_arelease, 50.0),
        );
        let f_env = self.filt_env.tick(
            sr,
            mod_u8(p.filt_attack, m_fattack, 50.0),
            mod_u8(p.filt_decay, m_fdecay, 50.0),
            mod_u8(p.filt_sustain, m_fsustain, 50.0),
            mod_u8(p.filt_release, m_frelease, 50.0),
        );

        // Pre-filter drive.
        let drive_amt = (p.filter_drive as f32 / 100.0 + m_drive * 0.5).clamp(0.0, 1.0);
        if drive_amt > 0.001 {
            let drv = 1.0 + drive_amt * 4.5;
            let norm = drv.tanh();
            acc_l = (acc_l * drv).tanh() / norm;
            acc_r = (acc_r * drv).tanh() / norm;
        }

        // Filter cutoff in Hz (exponential 40 Hz..18 kHz + env + keytrack + LFO).
        let base_cut_oct = (p.cutoff as f32 / 100.0) * 8.8; // 0..8.8 oct above 40 Hz
        let fenv_amt = (p.filt_env_amt as f32 / 100.0 + m_fenv * 0.5).clamp(-1.0, 1.0);
        let env_oct = fenv_amt * f_env * 6.0;
        let key_track = (p.key_track as f32 / 100.0 + m_keytrack * 0.5).clamp(0.0, 1.0);
        let key_oct = ((self.freq / 261.6256).max(0.0625)).log2() * key_track;
        let lfo_oct = m_cutoff * 3.0;
        let cut_hz =
            40.0 * 2.0_f32.powf((base_cut_oct + env_oct + key_oct + lfo_oct).clamp(0.0, 9.2));
        let res = (p.resonance as f32 / 100.0 + m_res * 0.5).clamp(0.0, 1.0) * 0.94;

        let mut fl = self.svf_l.process(acc_l, cut_hz, res, sr, p.filter_mode);
        let mut fr = self.svf_r.process(acc_r, cut_hz, res, sr, p.filter_mode);

        // Optional LFO pan modulation / tremolo.
        if pan_active {
            let pan = (0.5 + 0.45 * m_pan).clamp(0.0, 1.0);
            fl *= (pan * PI * 0.5).cos() * 1.3;
            fr *= (pan * PI * 0.5).sin() * 1.3;
        }

        let amp_mod = (1.0 + m_amp * 0.9).clamp(0.0, 2.0);
        let gain_mod = (p.gain as f32 / 100.0 + m_gain * 0.5).clamp(0.0, 1.0);
        let gain = a_env * (gain_mod / 0.75) * 0.9 * amp_mod;
        let out_l = if fl.is_finite() {
            (fl * gain).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let out_r = if fr.is_finite() {
            (fr * gain).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        (out_l, out_r)
    }
}

/// Render a 44.1 kHz stereo preview/fallback sample for a [`StudioPatch`].
pub fn preview_sample(patch: &StudioPatch, name: &str) -> Sample {
    let sr = STUDIO_RATE;
    let hold_frames = (sr as f32 * 0.65) as usize;
    let rel_frames = (sr as f32 * 0.25) as usize;
    let total = hold_frames + rel_frames;
    let mut voice = StudioVoice::new(*patch, 49, sr as f32);
    let mut interleaved = Vec::with_capacity(total * 2);
    for i in 0..total {
        if i == hold_frames {
            voice.note_off();
        }
        let (l, r) = voice.next_frame();
        interleaved.push(l);
        interleaved.push(r);
    }
    let mut smp = wav::sample_from_interleaved_stereo_rate(&interleaved, name, Some(sr));
    smp.loop_type = LoopType::None;
    smp.loop_length = 0;
    smp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_round_trips() {
        let p = StudioPatch {
            osc1_wave: 4,
            osc1_octave: -1,
            osc1_pw: 32,
            osc2_wave: 1,
            osc2_octave: 1,
            osc2_detune: -17,
            osc2_mix: 70,
            osc2_pw: 68,
            unison: 5,
            unison_detune: 35,
            stereo_spread: 90,
            sub_level: 40,
            noise_level: 12,
            filter_mode: 2,
            cutoff: 55,
            resonance: 60,
            key_track: 75,
            filter_drive: 42,
            filt_env_amt: -35,
            filt_attack: 10,
            filt_decay: 50,
            filt_sustain: 25,
            filt_release: 45,
            amp_attack: 8,
            amp_decay: 40,
            amp_sustain: 70,
            amp_release: 55,
            lfo1: StudioLfo {
                waveform: 2,
                rate: 44,
                depth: 33,
                target: STUDIO_LFO_CUTOFF,
            },
            lfo2: StudioLfo {
                waveform: 5,
                rate: 17,
                depth: 21,
                target: STUDIO_LFO_PAN,
            },
            glide: 22,
            tuning: -5,
            gain: 82,
        };
        let mut bytes = Vec::new();
        encode_patch(&p, &mut bytes);
        assert_eq!(bytes.len(), STUDIO_PATCH_BYTES);
        let mut pos = 0;
        let decoded = decode_patch(&bytes, &mut pos).unwrap();
        assert_eq!(pos, STUDIO_PATCH_BYTES);
        assert_eq!(decoded, p);
    }

    #[test]
    fn stereo_unison_voice_renders_finite_wide_audio() {
        let p = StudioPatch {
            unison: 5,
            unison_detune: 28,
            stereo_spread: 100,
            ..StudioPatch::default()
        };
        let mut v = StudioVoice::new(p, 49, STUDIO_RATE as f32);
        let mut peak = 0.0f32;
        let mut diff_energy = 0.0f32;
        for _ in 0..4096 {
            let (l, r) = v.next_frame();
            assert!(l.is_finite() && r.is_finite());
            peak = peak.max(l.abs()).max(r.abs());
            diff_energy += (l - r).abs();
        }
        assert!(peak > 0.05, "expected audible output, peak={peak}");
        assert!(
            diff_energy > 1.0,
            "expected stereo spread difference, diff={diff_energy}"
        );
        v.note_off();
        for _ in 0..44100 {
            let _ = v.next_frame();
            if v.finished() {
                break;
            }
        }
        assert!(v.finished());
    }

    #[test]
    fn preview_sample_is_stereo_hd() {
        let p = StudioPatch::default();
        let hd = preview_sample(&p, "Studio HD");
        assert!(hd.is_stereo());
        assert!(hd.frames() > 20_000);
    }

    #[test]
    fn lfo_rate_mapping_and_waveforms_cover_full_ranges() {
        assert!((lfo_rate_hz(0) - 0.05).abs() < 1e-4);
        assert!((lfo_rate_hz(100) - 20.0).abs() < 1e-3);
        for wave in 0..=5u8 {
            if wave == 5 {
                // Random is a sample-and-hold value supplied per cycle.
                assert_eq!(lfo_wave(wave, 0.2, 0.4), 0.4);
                assert_eq!(lfo_wave(wave, 0.9, -0.3), -0.3);
                continue;
            }
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for i in 0..64 {
                let phase = i as f32 / 64.0;
                let v = lfo_wave(wave, phase, 0.4);
                assert!(v.is_finite());
                lo = lo.min(v);
                hi = hi.max(v);
            }
            assert!(lo < 0.0 && hi > 0.0, "wave {wave} range {lo}..{hi}");
        }
    }

    #[test]
    fn lfo_modulation_changes_audio_for_every_target_and_stays_finite() {
        let base = StudioPatch {
            cutoff: 52,
            resonance: 35,
            filter_drive: 22,
            filt_env_amt: 45,
            amp_attack: 18,
            amp_decay: 45,
            amp_sustain: 65,
            amp_release: 50,
            filt_attack: 14,
            filt_decay: 42,
            filt_sustain: 45,
            filt_release: 50,
            sub_level: 35,
            noise_level: 20,
            unison: 3,
            unison_detune: 24,
            stereo_spread: 80,
            key_track: 55,
            glide: 24,
            gain: 75,
            ..StudioPatch::default()
        };
        let render = |p: StudioPatch| -> Vec<(f32, f32)> {
            let mut v = StudioVoice::new(p, 49, STUDIO_RATE as f32);
            let mut out = Vec::with_capacity(5000);
            for i in 0..5000 {
                if i == 900 {
                    v.set_frequency_hz(196.0);
                }
                if i == 2800 {
                    v.note_off();
                }
                let (l, r) = v.next_frame();
                assert!(l.is_finite() && r.is_finite());
                out.push((l, r));
            }
            out
        };
        let baseline = render(base);
        for target in 1..=29u8 {
            let mut p = base;
            p.lfo1 = StudioLfo {
                waveform: target % 6,
                rate: 70,
                depth: 100,
                target,
            };
            // Two independent LFOs also sum cleanly.
            p.lfo2 = StudioLfo {
                waveform: (target + 2) % 6,
                rate: 55,
                depth: 35,
                target: 1,
            };
            let rendered = render(p);
            let diff: f32 = baseline
                .iter()
                .zip(&rendered)
                .map(|(a, b)| (a.0 - b.0).abs() + (a.1 - b.1).abs())
                .sum();
            assert!(
                diff > 0.01,
                "LFO target {target} produced no audible change (diff {diff})"
            );
        }
    }

    #[test]
    fn lfo_state_tracks_phase_and_depth_without_touching_audio() {
        let mut patch = StudioPatch::default();
        patch.lfo1 = StudioLfo {
            waveform: 0,
            rate: 100,
            depth: 50,
            target: STUDIO_LFO_CUTOFF,
        };
        let mut voice = StudioVoice::new(patch, 60, 44_100.0);
        let hz = lfo_rate_hz(100);
        let (p0, v0) = voice.lfo_state()[0];
        assert_eq!(p0, 0.0);
        assert!(v0.abs() < 1e-6, "sine starts at zero");
        assert_eq!(voice.lfo_state()[1], (0.0, 0.0), "idle LFO2 reads zero");

        let frames = 1_000usize;
        for _ in 0..frames {
            let _ = voice.next_frame();
        }
        let (p1, v1) = voice.lfo_state()[0];
        let expected = (frames as f32 * hz / 44_100.0).fract();
        assert!((p1 - expected).abs() < 1e-3, "phase {p1} vs {expected}");
        assert!(v1.abs() <= 0.5 + 1e-6, "value stays within the depth");
        assert!((v1 - (TAU * p1).sin() * 0.5).abs() < 1e-6);

        assert!(voice.lfos_match(&patch));
        patch.lfo1.rate = 7;
        assert!(
            !voice.lfos_match(&patch),
            "a different LFO is not represented"
        );
    }

    #[test]
    fn legacy_single_lfo_patch_decodes_to_lfo1() {
        let p = StudioPatch::default();
        let mut encoded = Vec::new();
        encode_patch(&p, &mut encoded);
        let mut old = encoded[..27].to_vec();
        old.push(73); // old rate
        old.push(58); // old depth
        old.push(2); // old target: 0=cut,1=pit,2=pw,3=pan
        old.push(p.glide);
        old.push(p.tuning as u8);
        old.push(p.gain);
        assert_eq!(old.len(), STUDIO_LEGACY_PATCH_BYTES);
        let mut pos = 0;
        let decoded = decode_patch_legacy(&old, &mut pos).unwrap();
        assert_eq!(pos, STUDIO_LEGACY_PATCH_BYTES);
        assert_eq!(decoded.lfo1.waveform, 0);
        assert_eq!(decoded.lfo1.rate, 73);
        assert_eq!(decoded.lfo1.depth, 58);
        assert_eq!(decoded.lfo1.target, STUDIO_LFO_PW_BOTH);
        assert!(!decoded.lfo2.active());
    }
}
