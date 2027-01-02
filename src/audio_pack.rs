//! General-purpose seamless loop export, audio QA metrics, JSON sidecar
//! manifests, and seeded procedural sound-variation batch export.
//!
//! Designed for musicians, sample-pack creators, live performers, video
//! editors, and game-audio pipelines without cluttering the desktop DAW UI.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use crate::engine::{Engine, MixSnapshot};
use crate::error::{format_err, Ft2Error, Result};
use crate::json::Json;
use crate::model::{Module, Pcm, Sample, Storage, JAM_ROOT_NAMES};
use crate::project::write_file_atomic;
use crate::synth::{self, SoundModel, SoundParams};
use crate::wav::{write_sample_wav, WavStreamWriter};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Error returned by cancellable audio-pack / variation export functions.
#[derive(Debug)]
pub enum ExportPackError {
    Cancelled,
    Error(Ft2Error),
}

impl From<Ft2Error> for ExportPackError {
    fn from(e: Ft2Error) -> Self {
        Self::Error(e)
    }
}

impl From<std::io::Error> for ExportPackError {
    fn from(e: std::io::Error) -> Self {
        Self::Error(Ft2Error::Io(e))
    }
}

impl std::fmt::Display for ExportPackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "export cancelled"),
            Self::Error(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ExportPackError {}

/// Live progress snapshot emitted during background audio-pack or variation export.
#[derive(Clone, Debug, Default)]
pub struct ExportProgressSnapshot {
    pub stage: String,
    pub current_file: String,
    pub fraction: f32,
    pub step_index: usize,
    pub total_steps: usize,
    pub frames_done: u64,
    pub frames_total: u64,
    pub elapsed_secs: f64,
    pub eta_secs: Option<f64>,
    pub completed_files: Vec<String>,
    pub workers: usize,
    pub cancelling: bool,
}

impl ExportProgressSnapshot {
    fn with_eta(mut self, started: Instant) -> Self {
        let elapsed = started.elapsed().as_secs_f64();
        self.elapsed_secs = elapsed;
        let f = self.fraction.clamp(0.0, 1.0) as f64;
        self.eta_secs = if f >= 0.03 && elapsed >= 0.4 && f < 0.999 {
            Some((elapsed * (1.0 - f) / f).max(0.0))
        } else {
            None
        };
        self
    }
}

/// Streaming O(1)-memory accumulator matching [`LoopQaReport::analyze_stereo`].
struct LoopQaAccumulator {
    rate: u32,
    frames: u64,
    peak: f32,
    sum_sq: f64,
    sum: f64,
    clip_samples: u64,
    first_active: Option<u64>,
    last_active: u64,
    first_l: f32,
    first_r: f32,
    last_l: f32,
    last_r: f32,
}

impl LoopQaAccumulator {
    fn new(sample_rate: u32) -> Self {
        Self {
            rate: sample_rate.max(1),
            frames: 0,
            peak: 0.0,
            sum_sq: 0.0,
            sum: 0.0,
            clip_samples: 0,
            first_active: None,
            last_active: 0,
            first_l: 0.0,
            first_r: 0.0,
            last_l: 0.0,
            last_r: 0.0,
        }
    }

    fn push_interleaved(&mut self, pcm: &[f32]) {
        for frame in pcm.as_chunks::<2>().0 {
            let l = frame[0];
            let r = frame[1];
            if self.frames == 0 {
                self.first_l = l;
                self.first_r = r;
            }
            self.last_l = l;
            self.last_r = r;
            let f_peak = l.abs().max(r.abs());
            if f_peak > self.peak {
                self.peak = f_peak;
            }
            if l.abs() >= 0.9999 {
                self.clip_samples += 1;
            }
            if r.abs() >= 0.9999 {
                self.clip_samples += 1;
            }
            self.sum_sq += (l as f64) * (l as f64) + (r as f64) * (r as f64);
            self.sum += l as f64 + r as f64;
            if f_peak > SILENCE_THRESH {
                if self.first_active.is_none() {
                    self.first_active = Some(self.frames);
                }
                self.last_active = self.frames;
            }
            self.frames += 1;
        }
    }

    fn finish(self) -> LoopQaReport {
        if self.frames == 0 {
            return LoopQaReport {
                frames: 0,
                seconds: 0.0,
                sample_rate: self.rate,
                peak_db: -120.0,
                rms_db: -120.0,
                dc_offset: 0.0,
                clip_samples: 0,
                seam_delta: 0.0,
                seam_db: -120.0,
                click_warning: false,
                leading_silence_frames: 0,
                trailing_silence_frames: 0,
            };
        }
        let n_samples = (self.frames * 2) as f64;
        let rms = (self.sum_sq / n_samples).sqrt() as f32;
        let dc_offset = (self.sum / n_samples) as f32;
        let seam_delta = (self.last_l - self.first_l)
            .abs()
            .max((self.last_r - self.first_r).abs());
        let seam_db = amp_to_db(seam_delta);
        let (leading_silence_frames, trailing_silence_frames) = match self.first_active {
            Some(first) => (first, self.frames.saturating_sub(self.last_active + 1)),
            None => (self.frames, 0),
        };
        LoopQaReport {
            frames: self.frames,
            seconds: self.frames as f64 / self.rate as f64,
            sample_rate: self.rate,
            peak_db: amp_to_db(self.peak),
            rms_db: amp_to_db(rms),
            dc_offset,
            clip_samples: self.clip_samples,
            seam_delta,
            seam_db,
            click_warning: seam_db > CLICK_SEAM_THRESH_DB,
            leading_silence_frames,
            trailing_silence_frames,
        }
    }
}

/// Guard that deletes a temporary export file unless explicitly disarmed after rename.
struct TempFileGuard {
    path: PathBuf,
    active: bool,
}

impl TempFileGuard {
    fn for_target(target: &Path) -> PathBuf {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let name = target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "export.wav".to_string());
        target.with_file_name(format!(".{name}.lt_tmp_{pid}_{seq}_{nanos}"))
    }

    fn new(path: PathBuf) -> Self {
        Self { path, active: true }
    }

    fn disarm(&mut self) {
        self.active = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn channel_has_events(module: &Module, ch: usize) -> bool {
    if ch >= module.channels {
        return false;
    }
    for slot in 0..module.orders.len() {
        let pat_idx = module.pattern_for_order(slot);
        let rows = module.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(64);
        for row in 0..rows {
            if !module.arranger_cell(slot, ch, row).is_empty() {
                return true;
            }
        }
    }
    false
}

const CHUNK_FRAMES: usize = 1024;
const SILENCE_THRESH: f32 = 1e-4;
const CLICK_SEAM_THRESH_DB: f32 = -26.0;

#[inline]
fn amp_to_db(amp: f32) -> f32 {
    if amp <= 1e-6 {
        -120.0
    } else {
        20.0 * amp.log10()
    }
}

#[inline]
fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

#[inline]
fn round2(v: f32) -> f64 {
    ((v as f64) * 100.0).round() / 100.0
}

/// Objective quality & loop-seam metrics for a rendered stereo PCM buffer.
#[derive(Clone, Debug, PartialEq)]
pub struct LoopQaReport {
    pub frames: u64,
    pub seconds: f64,
    pub sample_rate: u32,
    pub peak_db: f32,
    pub rms_db: f32,
    pub dc_offset: f32,
    pub clip_samples: u64,
    /// Worst L/R sample jump from the final frame back to frame 0.
    pub seam_delta: f32,
    pub seam_db: f32,
    /// True when the loop wrap jump exceeds `-26 dBFS`.
    pub click_warning: bool,
    pub leading_silence_frames: u64,
    pub trailing_silence_frames: u64,
}

impl LoopQaReport {
    pub fn analyze_stereo(pcm: &[f32], sample_rate: u32) -> Self {
        let rate = sample_rate.max(1);
        let frames = (pcm.len() / 2) as u64;
        if frames == 0 {
            return Self {
                frames: 0,
                seconds: 0.0,
                sample_rate: rate,
                peak_db: -120.0,
                rms_db: -120.0,
                dc_offset: 0.0,
                clip_samples: 0,
                seam_delta: 0.0,
                seam_db: -120.0,
                click_warning: false,
                leading_silence_frames: 0,
                trailing_silence_frames: 0,
            };
        }
        let mut peak = 0.0f32;
        let mut sum_sq = 0.0f64;
        let mut sum = 0.0f64;
        let mut clip_samples = 0u64;
        let mut first_active: Option<u64> = None;
        let mut last_active: u64 = 0;

        for (i, frame) in pcm.as_chunks::<2>().0.iter().enumerate() {
            let l = frame[0];
            let r = frame[1];
            let f_peak = l.abs().max(r.abs());
            if f_peak > peak {
                peak = f_peak;
            }
            if l.abs() >= 0.9999 {
                clip_samples += 1;
            }
            if r.abs() >= 0.9999 {
                clip_samples += 1;
            }
            sum_sq += (l as f64) * (l as f64) + (r as f64) * (r as f64);
            sum += l as f64 + r as f64;
            if f_peak > SILENCE_THRESH {
                let idx = i as u64;
                if first_active.is_none() {
                    first_active = Some(idx);
                }
                last_active = idx;
            }
        }

        let n_samples = (frames * 2) as f64;
        let rms = (sum_sq / n_samples).sqrt() as f32;
        let dc_offset = (sum / n_samples) as f32;

        let last_l = pcm[pcm.len() - 2];
        let last_r = pcm[pcm.len() - 1];
        let first_l = pcm[0];
        let first_r = pcm[1];
        let seam_delta = (last_l - first_l).abs().max((last_r - first_r).abs());
        let seam_db = amp_to_db(seam_delta);

        let (leading_silence_frames, trailing_silence_frames) = match first_active {
            Some(first) => (first, frames.saturating_sub(last_active + 1)),
            None => (frames, 0),
        };

        Self {
            frames,
            seconds: frames as f64 / rate as f64,
            sample_rate: rate,
            peak_db: amp_to_db(peak),
            rms_db: amp_to_db(rms),
            dc_offset,
            clip_samples,
            seam_delta,
            seam_db,
            click_warning: seam_db > CLICK_SEAM_THRESH_DB,
            leading_silence_frames,
            trailing_silence_frames,
        }
    }

    pub fn to_json(&self) -> Json {
        Json::obj(vec![
            ("frames", Json::int(self.frames as i64)),
            ("seconds", Json::Number(round3(self.seconds))),
            ("sample_rate", Json::int(self.sample_rate as i64)),
            ("peak_db", Json::Number(round2(self.peak_db))),
            ("rms_db", Json::Number(round2(self.rms_db))),
            (
                "dc_offset",
                Json::Number((self.dc_offset as f64 * 10000.0).round() / 10000.0),
            ),
            ("clip_samples", Json::int(self.clip_samples as i64)),
            (
                "seam_delta",
                Json::Number((self.seam_delta as f64 * 10000.0).round() / 10000.0),
            ),
            ("seam_db", Json::Number(round2(self.seam_db))),
            ("click_warning", Json::Bool(self.click_warning)),
            (
                "leading_silence_frames",
                Json::int(self.leading_silence_frames as i64),
            ),
            (
                "trailing_silence_frames",
                Json::int(self.trailing_silence_frames as i64),
            ),
        ])
    }
}

/// Frame timing marker for one order slot inside an exported loop/song.
#[derive(Clone, Debug)]
pub struct SectionMarker {
    pub index: usize,
    pub order: usize,
    pub pattern: usize,
    pub label: String,
    pub start_frame: u64,
    pub frames: u64,
    pub seconds: f64,
}

#[derive(Clone, Debug)]
pub struct ExportedStem {
    pub name: String,
    pub kind: &'static str,
    pub channels: Vec<usize>,
    pub path: PathBuf,
    pub qa: LoopQaReport,
}

#[derive(Clone, Debug)]
pub struct LoopExportOptions {
    pub sample_rate: u32,
    pub max_seconds: f64,
    /// Render one full warm-up pass before capturing the loop so delay,
    /// reverb, and filter tails wrap seamlessly across the seam.
    pub warmup_loop: bool,
    /// When `loop_start_order > 0`, also render `<prefix>_intro.wav` for
    /// orders `0..loop_start_order`.
    pub split_intro: bool,
    /// First order of the loop region (`None` uses `module.restart_pos`).
    pub loop_start_order: Option<usize>,
    /// Exclusive end order of the loop region (`None` uses `module.orders.len()`).
    pub loop_end_order: Option<usize>,
    /// Also bounce phase-aligned seamless loop stems into the output directory.
    pub export_stems: bool,
    /// When `export_stems` is true and the module has channel groups, emit one
    /// stem per group (plus ungrouped channels) instead of raw per-channel stems.
    pub stem_by_group: bool,
    /// Write `<prefix>.manifest.json` next to the exported audio files.
    pub write_manifest: bool,
    /// Target export profile (`"general"`, `"godot"`, `"unity"`, `"unreal"`, `"bevy"`, `"web"`).
    pub profile: String,
    /// Emit lightweight, MIT-safe companion helper/config files for the selected engine profile.
    pub emit_engine_helpers: bool,
    pub mix: MixSnapshot,
    pub limiter_enabled: bool,
    pub limiter_ceiling_db: f32,
}

impl Default for LoopExportOptions {
    fn default() -> Self {
        Self {
            sample_rate: 44_100,
            max_seconds: 600.0,
            warmup_loop: true,
            split_intro: false,
            loop_start_order: None,
            loop_end_order: None,
            export_stems: false,
            stem_by_group: false,
            write_manifest: true,
            profile: "general".to_string(),
            emit_engine_helpers: false,
            mix: MixSnapshot::default(),
            limiter_enabled: true,
            limiter_ceiling_db: -0.2,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LoopExportResult {
    pub intro_path: Option<PathBuf>,
    pub loop_path: PathBuf,
    pub manifest_path: Option<PathBuf>,
    pub helper_files: Vec<PathBuf>,
    pub stems: Vec<ExportedStem>,
    pub sections: Vec<SectionMarker>,
    pub beat_frames: Vec<u64>,
    pub loop_qa: LoopQaReport,
    pub intro_qa: Option<LoopQaReport>,
    pub loop_start_order: usize,
    pub loop_end_order: usize,
    pub tail_wrapped: bool,
    pub profile: String,
}

impl LoopExportResult {
    pub fn to_manifest_json(&self, module: &Module, sample_rate: u32) -> Json {
        let root_name = JAM_ROOT_NAMES
            .get(module.scale_root_pc() as usize)
            .copied()
            .unwrap_or("C");
        let key_str = format!("{root_name} {}", module.scale_name());
        let intro_frames = self.intro_qa.as_ref().map(|q| q.frames).unwrap_or(0);
        let total_frames = intro_frames + self.loop_qa.frames;

        let stems_json = self
            .stems
            .iter()
            .map(|s| {
                Json::obj(vec![
                    ("name", Json::str(s.name.clone())),
                    ("kind", Json::str(s.kind)),
                    (
                        "channels",
                        Json::Array(
                            s.channels
                                .iter()
                                .map(|&c| Json::int((c + 1) as i64))
                                .collect(),
                        ),
                    ),
                    ("path", Json::str(file_name_or_full(&s.path))),
                    ("qa", s.qa.to_json()),
                ])
            })
            .collect();

        let sections_json = self
            .sections
            .iter()
            .map(|s| {
                Json::obj(vec![
                    ("index", Json::int(s.index as i64)),
                    ("order", Json::int(s.order as i64)),
                    ("pattern", Json::int(s.pattern as i64)),
                    ("label", Json::str(s.label.clone())),
                    ("start_frame", Json::int(s.start_frame as i64)),
                    ("frames", Json::int(s.frames as i64)),
                    ("seconds", Json::Number(round3(s.seconds))),
                ])
            })
            .collect();

        let beats_json = self
            .beat_frames
            .iter()
            .map(|&f| Json::int(f as i64))
            .collect();

        Json::obj(vec![
            ("format", Json::str("loomtrak-audio-manifest")),
            ("version", Json::int(1)),
            ("profile", Json::str(self.profile.clone())),
            (
                "title",
                Json::str(if module.name.is_empty() {
                    "untitled".to_string()
                } else {
                    module.name.clone()
                }),
            ),
            ("sample_rate", Json::int(sample_rate as i64)),
            ("channels", Json::int(module.channels as i64)),
            ("bpm", Json::int(module.bpm as i64)),
            ("speed", Json::int(module.speed as i64)),
            ("key", Json::str(key_str)),
            ("scale_locked", Json::Bool(module.scale_lock)),
            ("total_frames", Json::int(total_frames as i64)),
            (
                "duration_seconds",
                Json::Number(round3(total_frames as f64 / sample_rate.max(1) as f64)),
            ),
            ("loop_start_order", Json::int(self.loop_start_order as i64)),
            ("loop_end_order", Json::int(self.loop_end_order as i64)),
            ("loop_start_frame", Json::int(intro_frames as i64)),
            (
                "loop_end_frame",
                Json::int((intro_frames + self.loop_qa.frames) as i64),
            ),
            ("loop_frames", Json::int(self.loop_qa.frames as i64)),
            ("loop_seconds", Json::Number(round3(self.loop_qa.seconds))),
            ("tail_wrapped", Json::Bool(self.tail_wrapped)),
            (
                "intro_file",
                self.intro_path
                    .as_ref()
                    .map(|p| Json::str(file_name_or_full(p)))
                    .unwrap_or(Json::Null),
            ),
            ("loop_file", Json::str(file_name_or_full(&self.loop_path))),
            ("stems", Json::Array(stems_json)),
            ("sections", Json::Array(sections_json)),
            ("beat_frames", Json::Array(beats_json)),
            (
                "helper_files",
                Json::Array(
                    self.helper_files
                        .iter()
                        .map(|p| Json::str(file_name_or_full(p)))
                        .collect(),
                ),
            ),
            ("qa", self.loop_qa.to_json()),
        ])
    }
}

fn file_name_or_full(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn sanitize_stem_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            out.push(c.to_ascii_lowercase());
        } else if (c.is_whitespace() || c == '/' || c == '\\') && !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "sound".to_string()
    } else {
        trimmed
    }
}

fn build_scoped_module(module: &Module, start_order: usize, end_order: usize) -> Module {
    let mut scoped = module.clone();
    let total = scoped.orders.len().max(1);
    let s = start_order.min(total - 1);
    let e = end_order.clamp(s + 1, total);
    scoped.orders = scoped.orders[s..e].to_vec();
    scoped.restart_pos = 0;
    if let Some(arr) = scoped.arranger.as_mut() {
        if e <= arr.slots.len() {
            arr.slots = arr.slots[s..e].to_vec();
        }
    }
    scoped
}

fn configure_engine(
    module: Module,
    rate: u32,
    mix: &MixSnapshot,
    limiter_enabled: bool,
    limiter_ceiling_db: f32,
    solo_channels: Option<&[usize]>,
) -> Engine {
    let mut eng = Engine::new(module, rate);
    eng.apply_mix_snapshot(mix);
    eng.set_limiter_enabled(limiter_enabled);
    let ceiling = 10.0f32.powf(limiter_ceiling_db.clamp(-24.0, 0.0) / 20.0);
    eng.set_limiter_ceiling(ceiling);
    if let Some(chs) = solo_channels {
        eng.ensure_channel_state();
        eng.mute.fill(false);
        eng.solo.fill(false);
        for &c in chs {
            if c < eng.solo.len() {
                eng.solo[c] = true;
            }
        }
    }
    eng
}

/// Measure the exact frame count of one pass of `scoped_module` plus exact
/// per-order section markers and beat positions.
fn measure_pass_with_control(
    module: &Module,
    start_order: usize,
    rate: u32,
    max_frames: usize,
    mix: &MixSnapshot,
    limiter_enabled: bool,
    limiter_ceiling_db: f32,
    cancel: &AtomicBool,
    mut on_chunk: impl FnMut(usize),
) -> std::result::Result<(usize, Vec<SectionMarker>, Vec<u64>), ExportPackError> {
    let mut eng = configure_engine(
        module.clone(),
        rate,
        mix,
        limiter_enabled,
        limiter_ceiling_db,
        None,
    );
    eng.stop_at_end = true;
    eng.play_song(0, 0);

    let mut frame = 0usize;
    let mut sections: Vec<SectionMarker> = Vec::new();
    let mut beat_frames: Vec<u64> = Vec::new();
    let mut cur_order = eng.song_pos;
    let mut cur_pat = eng.pattern_index;
    let mut sec_start = 0u64;
    let mut last_beat_row: Option<(usize, usize)> = None;

    // Step in small chunks (exact order/beat boundaries within 1 row accuracy).
    const STEP: usize = 64;
    let mut step_buf = [0.0f32; STEP * 2];
    let mut since_report = 0usize;
    while eng.playing && frame < max_frames {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportPackError::Cancelled);
        }
        let take = (max_frames - frame).min(STEP);
        if take == STEP {
            eng.render(&mut step_buf);
        } else {
            let mut tail = vec![0.0f32; take * 2];
            eng.render(&mut tail);
        }
        if eng.song_pos != cur_order {
            let frames_len = (frame as u64).saturating_sub(sec_start);
            sections.push(SectionMarker {
                index: sections.len(),
                order: start_order + cur_order,
                pattern: cur_pat,
                label: format!("P{:02X}", cur_pat),
                start_frame: sec_start,
                frames: frames_len,
                seconds: frames_len as f64 / rate as f64,
            });
            cur_order = eng.song_pos;
            cur_pat = eng.pattern_index;
            sec_start = frame as u64;
        }
        if eng.row.is_multiple_of(4) && last_beat_row != Some((eng.song_pos, eng.row)) {
            beat_frames.push(frame as u64);
            last_beat_row = Some((eng.song_pos, eng.row));
        }
        frame += take;
        since_report += take;
        if since_report >= CHUNK_FRAMES * 4 {
            on_chunk(since_report);
            since_report = 0;
        }
    }
    if since_report > 0 {
        on_chunk(since_report);
    }
    let frames_len = (frame as u64).saturating_sub(sec_start);
    if frames_len > 0 || sections.is_empty() {
        sections.push(SectionMarker {
            index: sections.len(),
            order: start_order + cur_order,
            pattern: cur_pat,
            label: format!("P{:02X}", cur_pat),
            start_frame: sec_start,
            frames: frames_len,
            seconds: frames_len as f64 / rate as f64,
        });
    }
    Ok((frame.max(1), sections, beat_frames))
}

/// Stream a rendered loop directly to `out_path` via a temp file + atomic rename,
/// computing [`LoopQaReport`] in O(1) memory with chunk-level cancellation.
/// Returns `Ok(None)` when `skip_if_silent` is set and the render peak is `<= -80 dBFS`.
#[allow(clippy::too_many_arguments)]
fn render_loop_to_wav_with_control(
    module: &Module,
    rate: u32,
    loop_frames: usize,
    warmup: bool,
    mix: &MixSnapshot,
    limiter_enabled: bool,
    limiter_ceiling_db: f32,
    solo_channels: Option<&[usize]>,
    out_path: &Path,
    skip_if_silent: bool,
    cancel: &AtomicBool,
    on_frames: impl Fn(u64, bool),
) -> std::result::Result<Option<LoopQaReport>, ExportPackError> {
    if let Some(parent) = out_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let mut eng = configure_engine(
        module.clone(),
        rate,
        mix,
        limiter_enabled,
        limiter_ceiling_db,
        solo_channels,
    );
    eng.stop_at_end = false;
    eng.play_song(0, 0);

    let mut chunk = [0.0f32; CHUNK_FRAMES * 2];
    if warmup {
        let mut left = loop_frames;
        while left > 0 {
            if cancel.load(Ordering::Relaxed) {
                return Err(ExportPackError::Cancelled);
            }
            let take = left.min(CHUNK_FRAMES);
            eng.render(&mut chunk[..take * 2]);
            left -= take;
            on_frames(take as u64, true);
        }
    }

    let tmp_path = TempFileGuard::for_target(out_path);
    let mut guard = TempFileGuard::new(tmp_path.clone());
    guard.active = false; // declared before `writer` so `writer` closes first on Drop
    let mut writer = WavStreamWriter::create_new(&tmp_path, rate)?;
    guard.active = true;
    let mut qa_acc = LoopQaAccumulator::new(rate);

    let mut left = loop_frames;
    while left > 0 {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportPackError::Cancelled);
        }
        let take = left.min(CHUNK_FRAMES);
        let slice = &mut chunk[..take * 2];
        eng.render(slice);
        qa_acc.push_interleaved(slice);
        writer.write_interleaved(slice)?;
        left -= take;
        on_frames(take as u64, false);
    }
    writer.finish()?;

    let qa = qa_acc.finish();
    if skip_if_silent && qa.peak_db <= -80.0 {
        // TempFileGuard drops and deletes the temp file cleanly.
        return Ok(None);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(ExportPackError::Cancelled);
    }
    // Atomic replacement via shared helper (Unix rename replaces atomically;
    // Windows fallback handles replacement with rollback reporting).
    crate::project::commit_atomic_rename(&tmp_path, out_path)
        .map_err(|err| ExportPackError::Error(Ft2Error::Io(err)))?;
    guard.disarm();
    Ok(Some(qa))
}

/// Export a seamless (optionally tail-wrapped) WAV loop with optional intro
/// split, phase-aligned vertical stems, QA report, and JSON sidecar manifest.
pub fn export_audio_pack(
    module: &Module,
    out_dir: &Path,
    prefix: &str,
    opts: &LoopExportOptions,
) -> Result<LoopExportResult> {
    match export_audio_pack_with_control(
        module,
        out_dir,
        prefix,
        opts,
        &AtomicBool::new(false),
        |_| {},
    ) {
        Ok(res) => Ok(res),
        Err(ExportPackError::Cancelled) => format_err("export cancelled"),
        Err(ExportPackError::Error(e)) => Err(e),
    }
}

/// Cancellable, streaming, parallel-stem variant of [`export_audio_pack`].
/// Reports live progress snapshots including stage, ETA, and completed files.
pub fn export_audio_pack_with_control(
    module: &Module,
    out_dir: &Path,
    prefix: &str,
    opts: &LoopExportOptions,
    cancel: &AtomicBool,
    on_progress: impl Fn(ExportProgressSnapshot) + Sync,
) -> std::result::Result<LoopExportResult, ExportPackError> {
    let started = Instant::now();
    if module.orders.is_empty() {
        return Err(ExportPackError::Error(Ft2Error::Format(
            "module has no orders to export".into(),
        )));
    }
    let rate = opts.sample_rate.clamp(8_000, 192_000);
    let max_frames = (opts.max_seconds.clamp(0.1, 7200.0) * rate as f64) as usize;
    let total_orders = module.orders.len();
    let start_order = opts
        .loop_start_order
        .unwrap_or(module.restart_pos as usize)
        .min(total_orders - 1);
    let end_order = opts
        .loop_end_order
        .unwrap_or(total_orders)
        .clamp(start_order + 1, total_orders);

    let safe_prefix = sanitize_stem_name(prefix);
    std::fs::create_dir_all(out_dir)?;

    let will_split = opts.split_intro && start_order > 0;
    let loop_mod = build_scoped_module(module, start_order, end_order);

    // Build stem specs up front and skip completely empty channels immediately.
    let stem_specs: Vec<(String, &'static str, Vec<usize>)> = if opts.export_stems {
        let ch_count = module.channels;
        let raw_specs: Vec<(String, &'static str, Vec<usize>)> =
            if opts.stem_by_group && !module.channel_groups.is_empty() {
                let mut specs = Vec::new();
                let mut covered = vec![false; ch_count];
                for (gi, g) in module.channel_groups.iter().enumerate() {
                    let g_end = g.start.saturating_add(g.count).min(ch_count);
                    let chs: Vec<usize> = (g.start.min(ch_count)..g_end).collect();
                    if chs.is_empty() {
                        continue;
                    }
                    for &c in &chs {
                        covered[c] = true;
                    }
                    let label = if g.name.trim().is_empty() {
                        format!("group{:02}", gi + 1)
                    } else {
                        sanitize_stem_name(&g.name)
                    };
                    specs.push((label, "group", chs));
                }
                for (c, &is_cov) in covered.iter().enumerate() {
                    if !is_cov {
                        specs.push((format!("ch{:02}", c + 1), "channel", vec![c]));
                    }
                }
                specs
            } else {
                (0..ch_count)
                    .map(|c| (format!("ch{:02}", c + 1), "channel", vec![c]))
                    .collect()
            };
        raw_specs
            .into_iter()
            .filter(|(_, _, chs)| chs.iter().any(|&c| channel_has_events(&loop_mod, c)))
            .collect()
    } else {
        Vec::new()
    };

    let workers = if stem_specs.len() > 1 {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(stem_specs.len())
            .clamp(1, 4)
    } else {
        1
    };

    let loop_filename = if will_split {
        format!("{safe_prefix}_loop.wav")
    } else {
        format!("{safe_prefix}.wav")
    };
    let total_steps =
        1 + usize::from(will_split) + 1 + stem_specs.len() + usize::from(opts.write_manifest);
    let completed = Mutex::new(Vec::<String>::new());

    // Estimate total frames up front (updated accurately once measure finishes).
    let rough_secs = module.rough_duration_secs().max(0.5) as f64;
    let loop_frac = (end_order.saturating_sub(start_order) as f64 / total_orders as f64).max(0.05);
    let intro_frac = if will_split {
        (start_order as f64 / total_orders as f64).max(0.01)
    } else {
        0.0
    };
    let est_loop_f = (rough_secs * loop_frac * rate as f64) as u64;
    let est_intro_f = (rough_secs * intro_frac * rate as f64) as u64;
    let mult = if opts.warmup_loop { 2u64 } else { 1u64 };
    let frames_total_atom = AtomicU64::new(
        (est_loop_f + est_intro_f * 2 + est_loop_f * mult * (1 + stem_specs.len() as u64)).max(1),
    );
    let frames_done_atom = AtomicU64::new(0);

    let emit = |stage: String, current_file: String, step_index: usize| {
        let done = frames_done_atom.load(Ordering::Relaxed);
        let tot = frames_total_atom.load(Ordering::Relaxed).max(1);
        let frac = (done as f64 / tot as f64).clamp(0.0, 0.995) as f32;
        let files_done = completed.lock().unwrap_or_else(|e| e.into_inner()).clone();
        on_progress(
            ExportProgressSnapshot {
                stage,
                current_file,
                fraction: frac,
                step_index,
                total_steps,
                frames_done: done,
                frames_total: tot,
                completed_files: files_done,
                workers,
                cancelling: cancel.load(Ordering::Relaxed),
                ..Default::default()
            }
            .with_eta(started),
        );
    };

    // Optional intro WAV (`0..start_order`).
    let mut step_idx = 0usize;
    let (intro_path, intro_qa) = if will_split {
        let intro_name = format!("{safe_prefix}_intro.wav");
        let intro_mod = build_scoped_module(module, 0, start_order);
        emit(
            format!("Measuring intro (orders 00..{start_order:02X})..."),
            intro_name.clone(),
            step_idx,
        );
        let (intro_frames, _, _) = measure_pass_with_control(
            &intro_mod,
            0,
            rate,
            max_frames,
            &opts.mix,
            opts.limiter_enabled,
            opts.limiter_ceiling_db,
            cancel,
            |d| {
                frames_done_atom.fetch_add(d as u64, Ordering::Relaxed);
                emit(
                    format!("Measuring intro (orders 00..{start_order:02X})..."),
                    intro_name.clone(),
                    step_idx,
                );
            },
        )?;
        let p = out_dir.join(&intro_name);
        let qa = render_loop_to_wav_with_control(
            &intro_mod,
            rate,
            intro_frames,
            false,
            &opts.mix,
            opts.limiter_enabled,
            opts.limiter_ceiling_db,
            None,
            &p,
            false,
            cancel,
            |d, _| {
                let prev = frames_done_atom.fetch_add(d, Ordering::Relaxed);
                if (prev / (CHUNK_FRAMES as u64 * 4)) != ((prev + d) / (CHUNK_FRAMES as u64 * 4)) {
                    emit(
                        format!("Rendering intro ({intro_name})..."),
                        intro_name.clone(),
                        step_idx,
                    );
                }
            },
        )?
        .expect("intro render never skips silent");
        completed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(intro_name);
        step_idx += 1;
        (Some(p), Some(qa))
    } else {
        (None, None)
    };

    // Main loop pass measurement (`start_order..end_order`).
    emit(
        format!("Measuring loop & beat grid (orders {start_order:02X}..{end_order:02X})..."),
        loop_filename.clone(),
        step_idx,
    );
    let (loop_frames, sections, beat_frames) = measure_pass_with_control(
        &loop_mod,
        start_order,
        rate,
        max_frames,
        &opts.mix,
        opts.limiter_enabled,
        opts.limiter_ceiling_db,
        cancel,
        |d| {
            frames_done_atom.fetch_add(d as u64, Ordering::Relaxed);
            emit(
                format!(
                    "Measuring loop & beat grid (orders {start_order:02X}..{end_order:02X})..."
                ),
                loop_filename.clone(),
                step_idx,
            );
        },
    )?;

    // Now we know the EXACT remaining frame count across master + stems!
    let done_so_far = frames_done_atom.load(Ordering::Relaxed);
    let exact_remaining = (loop_frames as u64) * mult * (1 + stem_specs.len() as u64);
    frames_total_atom.store((done_so_far + exact_remaining).max(1), Ordering::Relaxed);
    step_idx += 1;

    // Master loop render.
    let loop_path = out_dir.join(&loop_filename);
    let loop_qa = render_loop_to_wav_with_control(
        &loop_mod,
        rate,
        loop_frames,
        opts.warmup_loop,
        &opts.mix,
        opts.limiter_enabled,
        opts.limiter_ceiling_db,
        None,
        &loop_path,
        false,
        cancel,
        |d, warming| {
            let prev = frames_done_atom.fetch_add(d, Ordering::Relaxed);
            if (prev / (CHUNK_FRAMES as u64 * 4)) != ((prev + d) / (CHUNK_FRAMES as u64 * 4)) {
                let stage = if warming {
                    format!("Warming up master loop ({loop_filename})...")
                } else {
                    format!("Rendering master loop ({loop_filename})...")
                };
                emit(stage, loop_filename.clone(), step_idx);
            }
        },
    )?
    .expect("master loop never skips silent");
    completed
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(loop_filename.clone());
    step_idx += 1;

    // Optional phase-aligned seamless stems (rendered in parallel when workers > 1!).
    let mut stems = Vec::new();
    if !stem_specs.is_empty() {
        let total_stems = stem_specs.len();
        let next_spec = AtomicU64::new(0);
        let stems_finished = AtomicU64::new(0);
        let results_slot: Mutex<Vec<(usize, Option<ExportedStem>)>> =
            Mutex::new(Vec::with_capacity(total_stems));
        let first_err: Mutex<Option<ExportPackError>> = Mutex::new(None);
        let abort_flag = AtomicBool::new(false);

        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    if cancel.load(Ordering::Relaxed) || abort_flag.load(Ordering::Relaxed) {
                        return;
                    }
                    let idx = next_spec.fetch_add(1, Ordering::Relaxed) as usize;
                    if idx >= total_stems {
                        return;
                    }
                    let (ref name, kind, ref chs) = stem_specs[idx];
                    let stem_file = format!("{safe_prefix}_stem_{name}.wav");
                    let p = out_dir.join(&stem_file);
                    let res = render_loop_to_wav_with_control(
                        &loop_mod,
                        rate,
                        loop_frames,
                        opts.warmup_loop,
                        &opts.mix,
                        opts.limiter_enabled,
                        opts.limiter_ceiling_db,
                        Some(chs),
                        &p,
                        true,
                        cancel,
                        |d, warming| {
                            if abort_flag.load(Ordering::Relaxed) {
                                return;
                            }
                            let prev = frames_done_atom.fetch_add(d, Ordering::Relaxed);
                            if (prev / (CHUNK_FRAMES as u64 * 8))
                                != ((prev + d) / (CHUNK_FRAMES as u64 * 8))
                            {
                                let done_stems = stems_finished.load(Ordering::Relaxed) as usize;
                                let verb = if warming { "Warming up" } else { "Rendering" };
                                let stage = if workers > 1 {
                                    format!(
                                        "{verb} stems ({done_stems}/{total_stems} done · {workers} threads)..."
                                    )
                                } else {
                                    format!("{verb} stem {}/{total_stems} ({name})...", idx + 1)
                                };
                                emit(
                                    stage,
                                    stem_file.clone(),
                                    step_idx + done_stems.min(total_stems),
                                );
                            }
                        },
                    );
                    match res {
                        Ok(Some(qa)) => {
                            let done_stems = stems_finished.fetch_add(1, Ordering::Relaxed) + 1;
                            completed
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push(stem_file.clone());
                            results_slot.lock().unwrap_or_else(|e| e.into_inner()).push((
                                idx,
                                Some(ExportedStem {
                                    name: name.clone(),
                                    kind,
                                    channels: chs.clone(),
                                    path: p,
                                    qa,
                                }),
                            ));
                            emit(
                                format!("Finished stem {done_stems}/{total_stems} ({name})"),
                                stem_file,
                                step_idx + (done_stems as usize).min(total_stems),
                            );
                        }
                        Ok(None) => {
                            stems_finished.fetch_add(1, Ordering::Relaxed);
                            results_slot
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push((idx, None));
                        }
                        Err(e) => {
                            let mut slot = first_err.lock().unwrap_or_else(|e| e.into_inner());
                            if slot.is_none() {
                                *slot = Some(e);
                            }
                            abort_flag.store(true, Ordering::Relaxed);
                            return;
                        }
                    }
                });
            }
        });

        if let Some(err) = first_err.into_inner().unwrap_or_else(|e| e.into_inner()) {
            return Err(err);
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportPackError::Cancelled);
        }
        let mut collected = results_slot.into_inner().unwrap_or_else(|e| e.into_inner());
        collected.sort_by_key(|(idx, _)| *idx);
        stems = collected.into_iter().filter_map(|(_, s)| s).collect();
        step_idx += total_stems;
    }

    let profile = normalize_profile(&opts.profile);
    let mut result = LoopExportResult {
        intro_path,
        loop_path,
        manifest_path: None,
        helper_files: Vec::new(),
        stems,
        sections,
        beat_frames,
        loop_qa,
        intro_qa,
        loop_start_order: start_order,
        loop_end_order: end_order,
        tail_wrapped: opts.warmup_loop,
        profile: profile.to_string(),
    };

    if opts.emit_engine_helpers {
        emit(
            "Writing engine helper files...".to_string(),
            String::new(),
            step_idx,
        );
        result.helper_files = write_engine_helpers(&result, module, out_dir, &safe_prefix, rate)?;
        let mut c = completed.lock().unwrap_or_else(|e| e.into_inner());
        for h in &result.helper_files {
            c.push(file_name_or_full(h));
        }
    }

    if opts.write_manifest {
        let mname = format!("{safe_prefix}.manifest.json");
        emit(
            "Writing manifest JSON...".to_string(),
            mname.clone(),
            step_idx,
        );
        let mp = out_dir.join(&mname);
        let json_str = result.to_manifest_json(module, rate).to_json_string();
        write_file_atomic(&mp, json_str.as_bytes())?;
        completed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(mname);
        result.manifest_path = Some(mp);
    }

    let tot = frames_total_atom.load(Ordering::Relaxed).max(1);
    on_progress(ExportProgressSnapshot {
        stage: "Export complete".to_string(),
        current_file: String::new(),
        fraction: 1.0,
        step_index: total_steps,
        total_steps,
        frames_done: tot,
        frames_total: tot,
        elapsed_secs: started.elapsed().as_secs_f64(),
        eta_secs: Some(0.0),
        completed_files: completed.into_inner().unwrap_or_else(|e| e.into_inner()),
        workers,
        cancelling: false,
    });

    Ok(result)
}

fn normalize_profile(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "godot" => "godot",
        "unity" => "unity",
        "unreal" | "ue" => "unreal",
        "bevy" | "rust" => "bevy",
        "web" | "html5" | "wasm" => "web",
        _ => "general",
    }
}

/// Companion helper filenames generated for an engine export profile.
pub fn engine_helper_filenames(prefix: &str, loop_file: &str, profile: &str) -> Vec<String> {
    let pfx = sanitize_stem_name(prefix);
    match normalize_profile(profile) {
        "godot" => vec![
            format!("{loop_file}.import"),
            format!("{pfx}_godot_audio.gd"),
        ],
        "unity" => vec![format!("{pfx}_unity_loader.cs")],
        "unreal" => vec![format!("{pfx}_unreal_cue.json")],
        "bevy" => vec![format!("{pfx}_bevy_manifest.rs")],
        "web" => vec![format!("{pfx}_web_audio.js")],
        _ => Vec::new(),
    }
}

fn write_engine_helpers(
    res: &LoopExportResult,
    module: &Module,
    out_dir: &Path,
    prefix: &str,
    rate: u32,
) -> Result<Vec<PathBuf>> {
    let loop_file = file_name_or_full(&res.loop_path);
    let intro_file = res.intro_path.as_ref().map(|p| file_name_or_full(p));
    let manifest_file = format!("{prefix}.manifest.json");
    let root_name = JAM_ROOT_NAMES
        .get(module.scale_root_pc() as usize)
        .copied()
        .unwrap_or("C");
    let key_str = format!("{root_name} {}", module.scale_name());
    let mut written = Vec::new();

    match res.profile.as_str() {
        "godot" => {
            // 1. Godot 4 AudioStreamWAV .import sidecar with exact forward loop points.
            let imp_path = out_dir.join(format!("{loop_file}.import"));
            let imp = format!(
                "[remap]\n\
importer=\"wav\"\n\
type=\"AudioStreamWAV\"\n\
\n\
[deps]\n\
source_file=\"res://{loop_file}\"\n\
\n\
[params]\n\
force/8_bit=false\n\
force/mono=false\n\
force/max_rate=false\n\
force/max_rate_hz={rate}\n\
edit/trim=false\n\
edit/normalize=false\n\
edit/loop_mode=1\n\
edit/loop_begin=0\n\
edit/loop_end={}\n\
compress/mode=0\n",
                res.loop_qa.frames
            );
            write_file_atomic(&imp_path, imp.as_bytes())?;
            written.push(imp_path);

            // 2. Original MIT-licensed GDScript helper for intro->loop & stem sync.
            let gd_path = out_dir.join(format!("{prefix}_godot_audio.gd"));
            let intro_expr = match &intro_file {
                Some(f) => format!("\"{f}\""),
                None => "\"\"".to_string(),
            };
            let stems_list = res
                .stems
                .iter()
                .map(|s| format!("\"{}\"", file_name_or_full(&s.path)))
                .collect::<Vec<_>>()
                .join(", ");
            let gd = format!(
                "# Generated by LoomTrak Studio (MIT). Not affiliated with Godot.\n\
extends Node\n\
\n\
const BPM := {}\n\
const KEY := \"{key_str}\"\n\
const SAMPLE_RATE := {rate}\n\
const LOOP_FRAMES := {}\n\
const LOOP_SECONDS := {:.6}\n\
const INTRO_FILE := {intro_expr}\n\
const LOOP_FILE := \"{loop_file}\"\n\
const STEM_FILES := [{stems_list}]\n\
\n\
@export var base_path := \"res://audio\"\n\
var _intro_player: AudioStreamPlayer\n\
var _loop_player: AudioStreamPlayer\n\
\n\
func play_track() -> void:\n\
\tif _loop_player == null:\n\
\t\t_loop_player = AudioStreamPlayer.new()\n\
\t\t_loop_player.stream = load(base_path.path_join(LOOP_FILE))\n\
\t\tadd_child(_loop_player)\n\
\tif INTRO_FILE != \"\":\n\
\t\t_intro_player = AudioStreamPlayer.new()\n\
\t\t_intro_player.stream = load(base_path.path_join(INTRO_FILE))\n\
\t\tadd_child(_intro_player)\n\
\t\t_intro_player.finished.connect(_loop_player.play, CONNECT_ONE_SHOT)\n\
\t\t_intro_player.play()\n\
\telse:\n\
\t\t_loop_player.play()\n\
\n\
func stop_track() -> void:\n\
\tif _intro_player != null: _intro_player.stop()\n\
\tif _loop_player != null: _loop_player.stop()\n",
                module.bpm, res.loop_qa.frames, res.loop_qa.seconds
            );
            write_file_atomic(&gd_path, gd.as_bytes())?;
            written.push(gd_path);
        }
        "unity" => {
            let cs_path = out_dir.join(format!("{prefix}_unity_loader.cs"));
            let class_name = to_pascal_ident(prefix);
            let cs = format!(
                "// Generated by LoomTrak Studio (MIT). Not affiliated with Unity.\n\
// Schedules sample-accurate intro -> loop playback using AudioSettings.dspTime.\n\
using UnityEngine;\n\
\n\
public class {class_name}TrackPlayer : MonoBehaviour\n\
{{\n\
    public const int Bpm = {};\n\
    public const string MusicalKey = \"{key_str}\";\n\
    public const int SampleRate = {rate};\n\
    public const long LoopFrames = {};\n\
    public const double LoopSeconds = {:.6};\n\
    public const string ManifestFile = \"{manifest_file}\";\n\
\n\
    public AudioSource introSource;\n\
    public AudioSource loopSource;\n\
\n\
    public void PlayScheduled()\n\
    {{\n\
        if (loopSource == null) return;\n\
        loopSource.loop = true;\n\
        double start = AudioSettings.dspTime + 0.05;\n\
        if (introSource != null && introSource.clip != null)\n\
        {{\n\
            introSource.loop = false;\n\
            introSource.PlayScheduled(start);\n\
            loopSource.PlayScheduled(start + introSource.clip.length);\n\
        }}\n\
        else\n\
        {{\n\
            loopSource.PlayScheduled(start);\n\
        }}\n\
    }}\n\
\n\
    public void StopTrack()\n\
    {{\n\
        if (introSource != null) introSource.Stop();\n\
        if (loopSource != null) loopSource.Stop();\n\
    }}\n\
}}\n",
                module.bpm, res.loop_qa.frames, res.loop_qa.seconds
            );
            write_file_atomic(&cs_path, cs.as_bytes())?;
            written.push(cs_path);
        }
        "unreal" => {
            let cue_path = out_dir.join(format!("{prefix}_unreal_cue.json"));
            let stems = res
                .stems
                .iter()
                .map(|s| {
                    Json::obj(vec![
                        ("name", Json::str(s.name.clone())),
                        ("file", Json::str(file_name_or_full(&s.path))),
                        ("loop_seconds", Json::Number(round3(s.qa.seconds))),
                    ])
                })
                .collect();
            let cue = Json::obj(vec![
                ("format", Json::str("loomtrak-unreal-cue")),
                (
                    "note",
                    Json::str("Import WAVs as SoundWave assets (bLooping=true) and wire stems inside a MetaSound or Quartz Clock."),
                ),
                ("bpm", Json::int(module.bpm as i64)),
                ("key", Json::str(key_str)),
                ("sample_rate", Json::int(rate as i64)),
                ("loop_file", Json::str(loop_file)),
                ("loop_start_seconds", Json::Number(0.0)),
                ("loop_end_seconds", Json::Number(round3(res.loop_qa.seconds))),
                ("loop_frames", Json::int(res.loop_qa.frames as i64)),
                ("stems", Json::Array(stems)),
                ("manifest", Json::str(manifest_file)),
            ]);
            write_file_atomic(&cue_path, cue.to_json_string().as_bytes())?;
            written.push(cue_path);
        }
        "bevy" => {
            let rs_path = out_dir.join(format!("{prefix}_bevy_manifest.rs"));
            let intro_const = match &intro_file {
                Some(f) => format!("Some(\"{f}\")"),
                None => "None".to_string(),
            };
            let stems_const = res
                .stems
                .iter()
                .map(|s| format!("    (\"{}\", \"{}\")", s.name, file_name_or_full(&s.path)))
                .collect::<Vec<_>>()
                .join(",\n");
            let beats_const = res
                .beat_frames
                .iter()
                .map(|f| f.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            let rs = format!(
                "// Generated by LoomTrak Studio (MIT). Not affiliated with Bevy.\n\
// Drop into your Rust/Bevy project with zero extra dependencies.\n\
\n\
pub const BPM: u16 = {};\n\
pub const KEY: &str = \"{key_str}\";\n\
pub const SAMPLE_RATE: u32 = {rate};\n\
pub const LOOP_FRAMES: u64 = {};\n\
pub const LOOP_SECONDS: f64 = {:.6};\n\
pub const INTRO_FILE: Option<&str> = {intro_const};\n\
pub const LOOP_FILE: &str = \"{loop_file}\";\n\
pub const MANIFEST_FILE: &str = \"{manifest_file}\";\n\
pub const STEMS: &[(&str, &str)] = &[\n{stems_const}\n];\n\
pub const BEAT_FRAMES: &[u64] = &[{beats_const}];\n",
                module.bpm, res.loop_qa.frames, res.loop_qa.seconds
            );
            write_file_atomic(&rs_path, rs.as_bytes())?;
            written.push(rs_path);
        }
        "web" => {
            let js_path = out_dir.join(format!("{prefix}_web_audio.js"));
            let js = format!(
                "// Generated by LoomTrak Studio (MIT).\n\
// Zero-dependency Web Audio API loader with sample-accurate intro -> loop playback.\n\
\n\
export async function loadTrack(baseUrl = \".\") {{\n\
  const ctx = new (window.AudioContext || window.webkitAudioContext)();\n\
  const manifest = await fetch(`${{baseUrl}}/{manifest_file}`).then((r) => r.json());\n\
  const decode = async (file) => ctx.decodeAudioData(await fetch(`${{baseUrl}}/${{file}}`).then((r) => r.arrayBuffer()));\n\
  const loopBuf = await decode(manifest.loop_file);\n\
  const introBuf = manifest.intro_file ? await decode(manifest.intro_file) : null;\n\
  const stemGain = new Map();\n\
  const stemBufs = new Map();\n\
  for (const s of manifest.stems || []) {{\n\
    stemBufs.set(s.name, await decode(s.path));\n\
    const g = ctx.createGain();\n\
    g.connect(ctx.destination);\n\
    stemGain.set(s.name, g);\n\
  }}\n\
  let active = [];\n\
  return {{\n\
    manifest,\n\
    play() {{\n\
      const t0 = ctx.currentTime + 0.05;\n\
      let loopStart = t0;\n\
      if (introBuf) {{\n\
        const src = ctx.createBufferSource();\n\
        src.buffer = introBuf;\n\
        src.connect(ctx.destination);\n\
        src.start(t0);\n\
        active.push(src);\n\
        loopStart = t0 + introBuf.duration;\n\
      }}\n\
      const loopSrc = ctx.createBufferSource();\n\
      loopSrc.buffer = loopBuf;\n\
      loopSrc.loop = true;\n\
      loopSrc.connect(ctx.destination);\n\
      loopSrc.start(loopStart);\n\
      active.push(loopSrc);\n\
      for (const [name, buf] of stemBufs.entries()) {{\n\
        const s = ctx.createBufferSource();\n\
        s.buffer = buf;\n\
        s.loop = true;\n\
        s.connect(stemGain.get(name));\n\
        s.start(loopStart);\n\
        active.push(s);\n\
      }}\n\
    }},\n\
    setStemVolume(name, value) {{\n\
      const g = stemGain.get(name);\n\
      if (g) g.gain.setTargetAtTime(value, ctx.currentTime, 0.02);\n\
    }},\n\
    stop() {{\n\
      for (const s of active) {{ try {{ s.stop(); }} catch {{}} }}\n\
      active = [];\n\
    }},\n\
  }};\n\
}}\n"
            );
            write_file_atomic(&js_path, js.as_bytes())?;
            written.push(js_path);
        }
        _ => {}
    }

    Ok(written)
}

fn to_pascal_ident(raw: &str) -> String {
    let mut out = String::new();
    for part in raw.split(|c: char| !c.is_ascii_alphanumeric()) {
        if part.is_empty() {
            continue;
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    if out.is_empty() || out.as_bytes()[0].is_ascii_digit() {
        format!("Loom{out}")
    } else {
        out
    }
}

// ---------------------------------------------------------------------------
// Seeded procedural sound-variation batch exporter (SFX / round-robin kits)
// ---------------------------------------------------------------------------

struct Rng64(u64);

impl Rng64 {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Uniform float in `[-1.0, 1.0]`.
    fn next_signed(&mut self) -> f32 {
        let u = (self.next_u64() >> 40) as f32 / ((1u32 << 24) as f32);
        u * 2.0 - 1.0
    }
}

#[derive(Clone, Debug)]
pub struct VariationOptions {
    pub count: usize,
    pub seed: u64,
    /// Random pitch jitter in semitones (`0.0..=12.0`).
    pub pitch_jitter_st: f32,
    /// Random filter/brightness/tone jitter fraction (`0.0..=0.5`).
    pub tone_jitter: f32,
    /// Random decay/length jitter fraction (`0.0..=0.5`).
    pub decay_jitter: f32,
    pub trim_silence: bool,
    pub normalize_db: Option<f32>,
    pub write_manifest: bool,
    /// Optional uniform output WAV sample rate (`None` keeps each sample's native rate).
    pub target_sample_rate: Option<u32>,
}

impl Default for VariationOptions {
    fn default() -> Self {
        Self {
            count: 4,
            seed: 1,
            pitch_jitter_st: 1.5,
            tone_jitter: 0.15,
            decay_jitter: 0.12,
            trim_silence: true,
            normalize_db: Some(-1.0),
            write_manifest: true,
            target_sample_rate: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct VariationEntry {
    pub index: usize,
    pub seed: u64,
    pub path: PathBuf,
    pub sample_rate: u32,
    pub frames: usize,
    pub seconds: f64,
    pub peak_db: f32,
}

/// Find a Sound Lab preset by case-insensitive name (exact match first, then substring).
pub fn find_sound_preset(query: &str) -> Option<(usize, &'static str, SoundParams)> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return None;
    }
    let count = synth::preset_count();
    for i in 0..count {
        let info = synth::preset_info(i);
        if info.name.to_ascii_lowercase() == q {
            return Some((i, info.name, synth::preset_params(i)));
        }
    }
    for i in 0..count {
        let info = synth::preset_info(i);
        if info.name.to_ascii_lowercase().contains(&q) {
            return Some((i, info.name, synth::preset_params(i)));
        }
    }
    None
}

fn jitter_sound_params(
    base: &SoundParams,
    rng: &mut Rng64,
    opts: &VariationOptions,
) -> SoundParams {
    let mut p = base.clone();
    let pitch_ratio =
        2.0f32.powf((rng.next_signed() * opts.pitch_jitter_st.clamp(0.0, 12.0)) / 12.0);
    let tone_mul = (1.0 + rng.next_signed() * opts.tone_jitter.clamp(0.0, 0.5)).clamp(0.4, 1.8);
    let decay_mul = (1.0 + rng.next_signed() * opts.decay_jitter.clamp(0.0, 0.5)).clamp(0.4, 1.8);
    p.seed = (rng.next_u64() & 0xFFFF) as u16;

    match p.model {
        SoundModel::Synth => {
            p.brightness = ((p.brightness as f32 * tone_mul).round() as i32).clamp(1, 16) as u8;
            p.decay_pct = ((p.decay_pct as f32 * decay_mul).round() as i32).clamp(10, 100) as u8;
            p.synth_length_ms =
                ((p.synth_length_ms as f32 * decay_mul).round() as i32).clamp(40, 4000) as u16;
            let st_shift =
                (rng.next_signed() * opts.pitch_jitter_st.clamp(0.0, 12.0)).round() as i32;
            p.pitch_start = (p.pitch_start as i32 + st_shift).clamp(-24, 24) as i8;
            p.pitch_end = (p.pitch_end as i32 + st_shift).clamp(-24, 24) as i8;
        }
        SoundModel::Drum => {
            p.drum_pitch_start =
                ((p.drum_pitch_start as f32 * pitch_ratio).round() as i32).clamp(20, 4000) as u16;
            p.drum_pitch_end =
                ((p.drum_pitch_end as f32 * pitch_ratio).round() as i32).clamp(20, 2000) as u16;
            p.drum_body_decay =
                ((p.drum_body_decay as f32 * decay_mul).round() as i32).clamp(10, 3000) as u16;
            p.drum_length_ms =
                ((p.drum_length_ms as f32 * decay_mul).round() as i32).clamp(20, 3000) as u16;
            p.noise_tone = ((p.noise_tone as f32 * tone_mul).round() as i32).clamp(0, 100) as u8;
        }
        SoundModel::Fx => {
            p.fx_start_hz =
                ((p.fx_start_hz as f32 * pitch_ratio).round() as i32).clamp(20, 16_000) as u16;
            p.fx_end_hz =
                ((p.fx_end_hz as f32 * pitch_ratio).round() as i32).clamp(20, 16_000) as u16;
            p.fx_filter = ((p.fx_filter as f32 * tone_mul).round() as i32).clamp(0, 100) as u8;
            p.fx_duration_ms =
                ((p.fx_duration_ms as f32 * decay_mul).round() as i32).clamp(20, 4000) as u16;
        }
        SoundModel::Sid => {
            p.sid.cutoff = ((p.sid.cutoff as f32 * tone_mul).round() as i32).clamp(0, 2047) as u16;
            p.sid.decay = ((p.sid.decay as f32 * decay_mul).round() as i32).clamp(0, 15) as u8;
            p.sid.release = ((p.sid.release as f32 * decay_mul).round() as i32).clamp(0, 15) as u8;
        }
        SoundModel::Acid => {
            p.acid.cutoff = ((p.acid.cutoff as f32 * tone_mul).round() as i32).clamp(0, 100) as u8;
            p.acid.decay = ((p.acid.decay as f32 * decay_mul).round() as i32).clamp(0, 100) as u8;
            let st_shift =
                (rng.next_signed() * opts.pitch_jitter_st.clamp(0.0, 12.0)).round() as i32;
            p.acid.tuning = (p.acid.tuning as i32 + st_shift).clamp(-24, 24) as i8;
        }
        SoundModel::Studio => {
            p.studio.cutoff =
                ((p.studio.cutoff as f32 * tone_mul).round() as i32).clamp(0, 100) as u8;
            p.studio.filt_decay =
                ((p.studio.filt_decay as f32 * decay_mul).round() as i32).clamp(0, 100) as u8;
            p.studio.amp_release =
                ((p.studio.amp_release as f32 * decay_mul).round() as i32).clamp(0, 100) as u8;
            let st_shift =
                (rng.next_signed() * opts.pitch_jitter_st.clamp(0.0, 12.0)).round() as i32;
            p.studio.tuning = (p.studio.tuning as i32 + st_shift).clamp(-24, 24) as i8;
        }
    }
    p
}

fn sample_rate_for(sample: &Sample) -> u32 {
    let semi = sample.rel_note as f64 + sample.finetune as f64 / 128.0;
    (8363.0 * 2.0f64.powf(semi / 12.0))
        .round()
        .clamp(4_000.0, 96_000.0) as u32
}

fn catmull_rom(y0: f32, y1: f32, y2: f32, y3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * y1)
        + (-y0 + y2) * t
        + (2.0 * y0 - 5.0 * y1 + 4.0 * y2 - y3) * t2
        + (-y0 + 3.0 * y1 - 3.0 * y2 + y3) * t3)
}

fn resample_channel(
    data: &[f32],
    stride: usize,
    ch: usize,
    src_frames: usize,
    dst_frames: usize,
    ratio: f64,
) -> Vec<f32> {
    let sample_at = |idx: isize| -> f32 {
        let clamped = idx.clamp(0, (src_frames.saturating_sub(1)) as isize) as usize;
        data[clamped * stride + ch]
    };
    let mut out = Vec::with_capacity(dst_frames);
    for i in 0..dst_frames {
        let pos = i as f64 * ratio;
        let idx = pos.floor() as isize;
        let frac = (pos - idx as f64) as f32;
        let v = catmull_rom(
            sample_at(idx - 1),
            sample_at(idx),
            sample_at(idx + 1),
            sample_at(idx + 2),
            frac,
        );
        out.push(v.clamp(-1.0, 1.0));
    }
    out
}

/// Resample mono or interleaved stereo PCM using 4-point Catmull-Rom interpolation.
fn resample_pcm(pcm: &Pcm, src_rate: u32, dst_rate: u32) -> Pcm {
    let src_frames = pcm.frames();
    if src_frames == 0 || src_rate == 0 || dst_rate == 0 || src_rate == dst_rate {
        return pcm.clone();
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let dst_frames = ((src_frames as f64 / ratio).round() as usize).max(1);
    match pcm.storage() {
        Storage::Mono(data) => {
            let out = resample_channel(data, 1, 0, src_frames, dst_frames, ratio);
            Pcm::from_vec(out)
        }
        Storage::InterleavedStereo(data) => {
            let l = resample_channel(data, 2, 0, src_frames, dst_frames, ratio);
            let r = resample_channel(data, 2, 1, src_frames, dst_frames, ratio);
            let mut interleaved = Vec::with_capacity(dst_frames * 2);
            for i in 0..dst_frames {
                interleaved.push(l[i]);
                interleaved.push(r[i]);
            }
            Pcm::from_interleaved_stereo(interleaved)
        }
    }
}

fn post_process_variation(sample: &mut Sample, opts: &VariationOptions) -> u32 {
    let src_rate = sample_rate_for(sample);
    let ch = sample.data.channels();
    let frames = sample.data.frames();
    if frames == 0 {
        return opts.target_sample_rate.unwrap_or(src_rate);
    }

    let mut raw = sample.data.raw().to_vec();
    if opts.trim_silence {
        let mut first = 0usize;
        let mut last = frames - 1;
        let mut found = false;
        for f in 0..frames {
            let mut peak = 0.0f32;
            for c in 0..ch {
                peak = peak.max(raw[f * ch + c].abs());
            }
            if peak > 2e-4 {
                if !found {
                    first = f;
                    found = true;
                }
                last = f;
            }
        }
        if found && first <= last {
            raw = raw[first * ch..(last + 1) * ch].to_vec();
        }
    }

    let cur_frames = raw.len() / ch;
    // 2 ms click-free linear fade-in/out.
    let fade = ((src_rate as f32 * 0.002).round() as usize)
        .max(4)
        .min(cur_frames / 2);
    for i in 0..fade {
        let g = i as f32 / fade as f32;
        let tail = cur_frames - 1 - i;
        for c in 0..ch {
            raw[i * ch + c] *= g;
            raw[tail * ch + c] *= g;
        }
    }

    if let Some(target_db) = opts.normalize_db {
        let peak = raw.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        if peak > 1e-5 {
            let target_amp = 10.0f32.powf(target_db.clamp(-24.0, 0.0) / 20.0);
            let gain = (target_amp / peak).min(8.0);
            for s in &mut raw {
                *s = (*s * gain).clamp(-1.0, 1.0);
            }
        }
    }

    let mut pcm = if ch == 2 {
        Pcm::from_interleaved_stereo(raw)
    } else {
        Pcm::from_vec(raw)
    };
    let out_rate = match opts.target_sample_rate {
        Some(dst) => {
            let dst = dst.clamp(8_000, 96_000);
            if dst != src_rate {
                pcm = resample_pcm(&pcm, src_rate, dst);
            }
            dst
        }
        None => src_rate,
    };

    sample.data = pcm;
    sample.loop_type = crate::model::LoopType::None;
    sample.loop_start = 0;
    sample.loop_length = 0;
    out_rate
}

fn write_variations_manifest(
    out_dir: &Path,
    safe_prefix: &str,
    base_seed: u64,
    entries: &[VariationEntry],
) -> Result<PathBuf> {
    let mp = out_dir.join(format!("{safe_prefix}.variations.json"));
    let items: Vec<Json> = entries
        .iter()
        .map(|e| {
            Json::obj(vec![
                ("index", Json::int(e.index as i64)),
                ("seed", Json::int((e.seed & 0xFFFF_FFFF) as i64)),
                ("file", Json::str(file_name_or_full(&e.path))),
                ("sample_rate", Json::int(e.sample_rate as i64)),
                ("frames", Json::int(e.frames as i64)),
                ("seconds", Json::Number(round3(e.seconds))),
                ("peak_db", Json::Number(round2(e.peak_db))),
            ])
        })
        .collect();
    let doc = Json::obj(vec![
        ("format", Json::str("loomtrak-variations-manifest")),
        ("version", Json::int(1)),
        ("prefix", Json::str(safe_prefix.to_string())),
        ("base_seed", Json::int((base_seed & 0xFFFF_FFFF) as i64)),
        ("variations", Json::Array(items)),
    ]);
    write_file_atomic(&mp, doc.to_json_string().as_bytes())?;
    Ok(mp)
}

/// Generate `count` seeded WAV variations of a Sound Lab parameter recipe
/// (useful for round-robin drum/instrument kits and procedural game SFX packs).
pub fn export_sound_variations(
    base_params: &SoundParams,
    prefix: &str,
    out_dir: &Path,
    opts: &VariationOptions,
) -> Result<(Vec<VariationEntry>, Option<PathBuf>)> {
    match export_sound_variations_with_control(
        base_params,
        prefix,
        out_dir,
        opts,
        &AtomicBool::new(false),
        |_| {},
    ) {
        Ok(res) => Ok(res),
        Err(ExportPackError::Cancelled) => format_err("export cancelled"),
        Err(ExportPackError::Error(e)) => Err(e),
    }
}

/// Cancellable, progress-reporting variant of [`export_sound_variations`].
pub fn export_sound_variations_with_control(
    base_params: &SoundParams,
    prefix: &str,
    out_dir: &Path,
    opts: &VariationOptions,
    cancel: &AtomicBool,
    on_progress: impl Fn(ExportProgressSnapshot),
) -> std::result::Result<(Vec<VariationEntry>, Option<PathBuf>), ExportPackError> {
    let started = Instant::now();
    let count = opts.count.clamp(1, 32);
    let total_steps = count + usize::from(opts.write_manifest);
    let safe_prefix = sanitize_stem_name(prefix);
    std::fs::create_dir_all(out_dir)?;

    let mut rng = Rng64::new(opts.seed);
    let mut entries = Vec::with_capacity(count);
    let mut completed = Vec::new();
    for i in 0..count {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportPackError::Cancelled);
        }
        let fname = format!("{safe_prefix}_{:02}.wav", i + 1);
        on_progress(
            ExportProgressSnapshot {
                stage: format!("Rendering variation {}/{count}...", i + 1),
                current_file: fname.clone(),
                fraction: (i as f32 / total_steps.max(1) as f32).clamp(0.0, 0.99),
                step_index: i,
                total_steps,
                completed_files: completed.clone(),
                workers: 1,
                cancelling: cancel.load(Ordering::Relaxed),
                ..Default::default()
            }
            .with_eta(started),
        );
        let v_seed = rng.next_u64();
        let mut vrng = Rng64::new(v_seed);
        let params = if i == 0 {
            base_params.clone()
        } else {
            jitter_sound_params(base_params, &mut vrng, opts)
        };
        let mut sample = synth::generate_sound(&params, &format!("{safe_prefix}_{:02}", i + 1));
        let rate = post_process_variation(&mut sample, opts);
        let out_path = out_dir.join(&fname);
        write_sample_wav(&out_path, rate, &sample.data)?;
        completed.push(fname);
        let peak = sample.data.raw().iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let frames = sample.frames();
        entries.push(VariationEntry {
            index: i + 1,
            seed: v_seed,
            path: out_path,
            sample_rate: rate,
            frames,
            seconds: frames as f64 / rate as f64,
            peak_db: amp_to_db(peak),
        });
    }

    let manifest_path = if opts.write_manifest {
        let mname = format!("{safe_prefix}.variations.json");
        on_progress(
            ExportProgressSnapshot {
                stage: "Writing variations manifest...".to_string(),
                current_file: mname.clone(),
                fraction: (count as f32 / total_steps.max(1) as f32).clamp(0.0, 0.99),
                step_index: count,
                total_steps,
                completed_files: completed.clone(),
                workers: 1,
                cancelling: cancel.load(Ordering::Relaxed),
                ..Default::default()
            }
            .with_eta(started),
        );
        let mp = write_variations_manifest(out_dir, &safe_prefix, opts.seed, &entries)?;
        completed.push(mname);
        Some(mp)
    } else {
        None
    };

    on_progress(ExportProgressSnapshot {
        stage: "Export complete".to_string(),
        current_file: String::new(),
        fraction: 1.0,
        step_index: total_steps,
        total_steps,
        elapsed_secs: started.elapsed().as_secs_f64(),
        eta_secs: Some(0.0),
        completed_files: completed,
        workers: 1,
        cancelling: false,
        ..Default::default()
    });

    Ok((entries, manifest_path))
}

/// Export one-shot WAVs (and optional seeded round-robin variations) from one
/// or more instrument slots in a [`Module`].
///
/// Instruments with a Sound Lab generator recipe vary synthesis parameters
/// across `count > 1`; raw/imported samples preserve stereo layout and apply
/// deterministic pitch-rate jitter across variants.
pub fn export_instrument_oneshots(
    module: &Module,
    slots: &[usize],
    prefix_override: Option<&str>,
    out_dir: &Path,
    opts: &VariationOptions,
) -> Result<(Vec<VariationEntry>, Option<PathBuf>)> {
    match export_instrument_oneshots_with_control(
        module,
        slots,
        prefix_override,
        out_dir,
        opts,
        &AtomicBool::new(false),
        |_| {},
    ) {
        Ok(res) => Ok(res),
        Err(ExportPackError::Cancelled) => format_err("export cancelled"),
        Err(ExportPackError::Error(e)) => Err(e),
    }
}

/// Cancellable, progress-reporting variant of [`export_instrument_oneshots`].
pub fn export_instrument_oneshots_with_control(
    module: &Module,
    slots: &[usize],
    prefix_override: Option<&str>,
    out_dir: &Path,
    opts: &VariationOptions,
    cancel: &AtomicBool,
    on_progress: impl Fn(ExportProgressSnapshot),
) -> std::result::Result<(Vec<VariationEntry>, Option<PathBuf>), ExportPackError> {
    let started = Instant::now();
    let count = opts.count.clamp(1, 32);
    std::fs::create_dir_all(out_dir)?;

    let valid_slots: Vec<usize> = slots
        .iter()
        .copied()
        .filter(|&slot| {
            module
                .instruments
                .get(slot)
                .and_then(|ins| ins.samples.first())
                .map(|s| !s.data.is_empty())
                .unwrap_or(false)
        })
        .collect();
    let total_files = valid_slots.len() * count;
    let total_steps = total_files + usize::from(opts.write_manifest);

    let mut rng = Rng64::new(opts.seed);
    let mut entries = Vec::with_capacity(total_files);
    let mut completed = Vec::new();
    let single_slot = valid_slots.len() == 1;
    let override_clean = prefix_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(sanitize_stem_name);

    let mut done_idx = 0usize;
    for &slot in &valid_slots {
        let Some(ins) = module.instruments.get(slot) else {
            continue;
        };
        let Some(primary) = ins.samples.first().filter(|s| !s.data.is_empty()) else {
            continue;
        };
        let base_name = if single_slot {
            override_clean.clone().unwrap_or_else(|| {
                let n = if ins.name.trim().is_empty() {
                    format!("ins_{:02}", slot + 1)
                } else {
                    ins.name.clone()
                };
                sanitize_stem_name(&n)
            })
        } else {
            let n = if ins.name.trim().is_empty() {
                "sample".to_string()
            } else {
                ins.name.clone()
            };
            format!("{:02}_{}", slot + 1, sanitize_stem_name(&n))
        };

        for i in 0..count {
            if cancel.load(Ordering::Relaxed) {
                return Err(ExportPackError::Cancelled);
            }
            let filename = if count == 1 {
                format!("{base_name}.wav")
            } else {
                format!("{base_name}_{:02}.wav", i + 1)
            };
            on_progress(
                ExportProgressSnapshot {
                    stage: format!("Rendering one-shot {}/{total_files}...", done_idx + 1),
                    current_file: filename.clone(),
                    fraction: (done_idx as f32 / total_steps.max(1) as f32).clamp(0.0, 0.99),
                    step_index: done_idx,
                    total_steps,
                    completed_files: completed.clone(),
                    workers: 1,
                    cancelling: cancel.load(Ordering::Relaxed),
                    ..Default::default()
                }
                .with_eta(started),
            );
            let v_seed = rng.next_u64();
            let mut vrng = Rng64::new(v_seed);
            let mut sample = if let Some(gen_params) = primary.generator.as_deref() {
                if i == 0 {
                    synth::generate_sound(gen_params, &base_name)
                } else {
                    let jittered = jitter_sound_params(gen_params, &mut vrng, opts);
                    synth::generate_sound(&jittered, &base_name)
                }
            } else {
                let mut cloned = primary.clone();
                if i > 0 && opts.pitch_jitter_st > 0.0 {
                    let st = vrng.next_signed() * opts.pitch_jitter_st.clamp(0.0, 12.0);
                    let src_rate = sample_rate_for(&cloned);
                    let shifted_rate = ((src_rate as f64) * 2.0f64.powf(st as f64 / 12.0))
                        .round()
                        .clamp(4_000.0, 96_000.0) as u32;
                    cloned.data = resample_pcm(&cloned.data, shifted_rate, src_rate);
                }
                cloned
            };

            let rate = post_process_variation(&mut sample, opts);
            let out_path = out_dir.join(&filename);
            write_sample_wav(&out_path, rate, &sample.data)?;
            completed.push(filename);
            let peak = sample.data.raw().iter().fold(0.0f32, |m, s| m.max(s.abs()));
            let frames = sample.frames();
            entries.push(VariationEntry {
                index: entries.len() + 1,
                seed: v_seed,
                path: out_path,
                sample_rate: rate,
                frames,
                seconds: frames as f64 / rate as f64,
                peak_db: amp_to_db(peak),
            });
            done_idx += 1;
        }
    }

    if entries.is_empty() {
        return Err(ExportPackError::Error(Ft2Error::Format(
            "no non-empty instruments found to export".into(),
        )));
    }

    let manifest_prefix = override_clean.unwrap_or_else(|| "oneshots".to_string());
    let manifest_path = if opts.write_manifest {
        let mname = format!("{manifest_prefix}.variations.json");
        on_progress(
            ExportProgressSnapshot {
                stage: "Writing variations manifest...".to_string(),
                current_file: mname.clone(),
                fraction: (done_idx as f32 / total_steps.max(1) as f32).clamp(0.0, 0.99),
                step_index: done_idx,
                total_steps,
                completed_files: completed.clone(),
                workers: 1,
                cancelling: cancel.load(Ordering::Relaxed),
                ..Default::default()
            }
            .with_eta(started),
        );
        let mp = write_variations_manifest(out_dir, &manifest_prefix, opts.seed, &entries)?;
        completed.push(mname);
        Some(mp)
    } else {
        None
    };

    on_progress(ExportProgressSnapshot {
        stage: "Export complete".to_string(),
        current_file: String::new(),
        fraction: 1.0,
        step_index: total_steps,
        total_steps,
        elapsed_secs: started.elapsed().as_secs_f64(),
        eta_secs: Some(0.0),
        completed_files: completed,
        workers: 1,
        cancelling: false,
        ..Default::default()
    });

    Ok((entries, manifest_path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Cell, Instrument, LoopType, Pattern};

    fn test_loop_module() -> Module {
        let mut m = Module::new(2);
        m.name = "Loop Test".into();
        m.bpm = 125;
        m.speed = 6;
        m.patterns = vec![Pattern::new(8, 2), Pattern::new(8, 2)];
        m.orders = vec![0, 1];
        m.restart_pos = 1;
        m.instruments[0] = Instrument {
            name: "Tone".into(),
            sample_map: [0; 96],
            samples: vec![Sample {
                name: "tone".into(),
                data: (0..256)
                    .map(|i| (i as f32 * 0.1).sin() * 0.4)
                    .collect::<Vec<_>>()
                    .into(),
                volume: 64,
                loop_type: LoopType::Forward,
                loop_start: 0,
                loop_length: 256,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
        m.patterns[0].set(
            0,
            0,
            2,
            Cell {
                note: 49,
                instrument: 1,
                ..Cell::default()
            },
        );
        m.patterns[1].set(
            0,
            1,
            2,
            Cell {
                note: 53,
                instrument: 1,
                ..Cell::default()
            },
        );
        m
    }

    #[test]
    fn qa_detects_clean_and_clicking_loop_seams() {
        let clean = vec![0.0f32; 200];
        let qa_clean = LoopQaReport::analyze_stereo(&clean, 44_100);
        assert!(!qa_clean.click_warning);
        assert_eq!(qa_clean.clip_samples, 0);

        let mut click = vec![0.0f32; 200];
        click[0] = 0.8;
        click[198] = -0.8;
        let qa_click = LoopQaReport::analyze_stereo(&click, 44_100);
        assert!(qa_click.click_warning);
        assert!(qa_click.seam_delta > 1.5);
    }

    #[test]
    fn export_audio_pack_writes_intro_loop_stems_and_manifest() {
        let dir =
            std::env::temp_dir().join(format!("loomtrak_audiopack_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let m = test_loop_module();
        let res = export_audio_pack(
            &m,
            &dir,
            "battle theme",
            &LoopExportOptions {
                sample_rate: 22_050,
                warmup_loop: true,
                split_intro: true,
                export_stems: true,
                write_manifest: true,
                ..LoopExportOptions::default()
            },
        )
        .expect("export_audio_pack");
        assert!(res.intro_path.as_ref().unwrap().is_file());
        assert!(res.loop_path.is_file());
        assert!(res.manifest_path.as_ref().unwrap().is_file());
        assert!(res.tail_wrapped);
        assert_eq!(res.loop_start_order, 1);
        assert_eq!(res.loop_end_order, 2);
        assert!(!res.sections.is_empty());
        assert!(!res.beat_frames.is_empty());
        for s in &res.stems {
            assert_eq!(s.qa.frames, res.loop_qa.frames);
            assert!(s.path.is_file());
        }
        let manifest_text = std::fs::read_to_string(res.manifest_path.unwrap()).unwrap();
        let parsed = Json::parse(&manifest_text).expect("valid manifest JSON");
        assert_eq!(
            parsed.get("format").and_then(Json::as_str),
            Some("loomtrak-audio-manifest")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_sound_variations_is_deterministic_and_writes_manifest() {
        let dir =
            std::env::temp_dir().join(format!("loomtrak_variations_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let params = synth::preset_params(0);
        let (entries, manifest) = export_sound_variations(
            &params,
            "coin",
            &dir,
            &VariationOptions {
                count: 3,
                seed: 42,
                ..VariationOptions::default()
            },
        )
        .expect("export_sound_variations");
        assert_eq!(entries.len(), 3);
        for e in &entries {
            assert!(e.path.is_file());
            assert!(e.frames > 0);
        }
        let manifest_text = std::fs::read_to_string(manifest.unwrap()).unwrap();
        let parsed = Json::parse(&manifest_text).expect("valid variations manifest JSON");
        assert_eq!(
            parsed
                .get("variations")
                .and_then(Json::as_array)
                .map(|a| a.len()),
            Some(3)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_instrument_oneshots_resamples_and_preserves_stereo() {
        let dir =
            std::env::temp_dir().join(format!("loomtrak_oneshots_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut m = test_loop_module();
        // Slot 0: mono synth recipe.
        let gen = synth::preset_params(0);
        m.instruments[0].samples[0].generator = Some(Box::new(gen));
        // Slot 1: raw stereo sample (no generator).
        let stereo: Vec<f32> = (0..600)
            .flat_map(|i| {
                let s = (i as f32 * 0.08).sin() * 0.5;
                [s, -s]
            })
            .collect();
        m.instruments[1] = Instrument {
            name: "Stereo Hit".into(),
            samples: vec![Sample {
                name: "stereo".into(),
                data: Pcm::from_interleaved_stereo(stereo),
                volume: 64,
                loop_type: LoopType::Forward,
                loop_start: 0,
                loop_length: 600,
                ..Sample::default()
            }],
            ..Instrument::default()
        };

        let (entries, manifest) = export_instrument_oneshots(
            &m,
            &[0, 1],
            Some("kit"),
            &dir,
            &VariationOptions {
                count: 2,
                seed: 7,
                target_sample_rate: Some(48_000),
                ..VariationOptions::default()
            },
        )
        .expect("export_instrument_oneshots");
        assert_eq!(entries.len(), 4);
        for e in &entries {
            assert!(e.path.is_file());
            assert_eq!(e.sample_rate, 48_000);
            assert!(e.frames > 0);
        }
        assert!(manifest.unwrap().is_file());
        // Verify stereo WAV header (channels = 2) on slot 1 output.
        let bytes = std::fs::read(&entries[2].path).unwrap();
        let channels = u16::from_le_bytes([bytes[22], bytes[23]]);
        let rate = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
        assert_eq!(channels, 2);
        assert_eq!(rate, 48_000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_audio_pack_emits_engine_helpers_and_stamps_profile() {
        let base = std::env::temp_dir().join(format!(
            "loomtrak_engine_helpers_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let m = test_loop_module();
        let cases: &[(&str, &[&str])] = &[
            ("godot", &["stage_loop.wav.import", "stage_godot_audio.gd"]),
            ("unity", &["stage_unity_loader.cs"]),
            ("unreal", &["stage_unreal_cue.json"]),
            ("bevy", &["stage_bevy_manifest.rs"]),
            ("web", &["stage_web_audio.js"]),
        ];
        for (profile, expected) in cases {
            let dir = base.join(profile);
            let res = export_audio_pack(
                &m,
                &dir,
                "stage",
                &LoopExportOptions {
                    sample_rate: 22_050,
                    split_intro: *profile == "godot",
                    write_manifest: true,
                    profile: (*profile).to_string(),
                    emit_engine_helpers: true,
                    ..LoopExportOptions::default()
                },
            )
            .expect("export_audio_pack with engine helpers");
            assert_eq!(res.profile, *profile);
            assert_eq!(res.helper_files.len(), expected.len());
            for name in *expected {
                let p = dir.join(name);
                assert!(p.is_file(), "missing {name} for profile {profile}");
                let body = std::fs::read_to_string(&p).unwrap();
                assert!(!body.trim().is_empty(), "empty {name}");
                if name.ends_with(".json") {
                    Json::parse(&body).expect("valid helper JSON");
                }
            }
            let manifest_text = std::fs::read_to_string(res.manifest_path.unwrap()).unwrap();
            let parsed = Json::parse(&manifest_text).expect("valid manifest JSON");
            assert_eq!(parsed.get("profile").and_then(Json::as_str), Some(*profile));
            let helpers = parsed
                .get("helper_files")
                .and_then(Json::as_array)
                .expect("helper_files array");
            assert_eq!(helpers.len(), expected.len());
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn streaming_qa_accumulator_matches_batch_analysis() {
        let mut pcm = Vec::new();
        for i in 0..2500usize {
            let l = if !(12..=2480).contains(&i) {
                0.0
            } else if i == 500 {
                1.0
            } else {
                ((i as f32) * 0.037).sin() * 0.65
            };
            let r = if !(12..=2480).contains(&i) {
                0.0
            } else {
                ((i as f32) * 0.053).cos() * 0.55
            };
            pcm.push(l);
            pcm.push(r);
        }
        let batch = LoopQaReport::analyze_stereo(&pcm, 44_100);
        let mut acc = LoopQaAccumulator::new(44_100);
        for chunk in pcm.chunks(256) {
            acc.push_interleaved(chunk);
        }
        let streamed = acc.finish();
        assert_eq!(streamed, batch);
    }
}
