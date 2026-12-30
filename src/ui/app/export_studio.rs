//! State, presets, pre-flight file previews, and execution actions for the
//! unified `EXPORT` Studio tab (general DAW bounces + game-engine presets +
//! seeded Sound Lab variation packs).

use std::path::{Path, PathBuf};

use crate::audio_pack::{
    export_audio_pack, export_instrument_oneshots, export_sound_variations, LoopExportOptions,
    LoopQaReport, VariationOptions,
};
use crate::midi_export::{export_midi, MidiExportOptions, MidiExportScope};
use crate::model::Module;
use crate::modfile;
use crate::project::{write_file_atomic, write_project};
use crate::synth;

use super::App;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportMode {
    #[default]
    Music,
    Variations,
}

/// Source for the `SOUND VARIATIONS` / one-shot SFX exporter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportSfxSource {
    #[default]
    Preset,
    CurrentInstrument,
    InstrumentGroup(usize),
    AllInstruments,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportRange {
    #[default]
    FullSong,
    LoopRegion,
    CurrentPattern,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportStemMode {
    #[default]
    None,
    Channels,
    Groups,
}

/// One-click export presets spanning general DAW workflows and game engines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportPreset {
    #[default]
    MasterWav,
    SeamlessLoop,
    ChannelStems,
    GroupStems,
    SamplePack,
    Tracker,
    Midi,
    Godot,
    Unity,
    Unreal,
    Bevy,
    Web,
    Custom,
}

impl ExportPreset {
    pub const GENERAL: &'static [ExportPreset] = &[
        Self::MasterWav,
        Self::SeamlessLoop,
        Self::ChannelStems,
        Self::GroupStems,
        Self::SamplePack,
        Self::Tracker,
        Self::Midi,
    ];

    pub const ENGINES: &'static [ExportPreset] = &[
        Self::Godot,
        Self::Unity,
        Self::Unreal,
        Self::Bevy,
        Self::Web,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::MasterWav => "MASTER WAV",
            Self::SeamlessLoop => "LOOP",
            Self::ChannelStems => "CH STEMS",
            Self::GroupStems => "GRP STEMS",
            Self::SamplePack => "SAMPLE PACK",
            Self::Tracker => "XM / MOD",
            Self::Midi => "MIDI",
            Self::Godot => "GODOT",
            Self::Unity => "UNITY",
            Self::Unreal => "UNREAL",
            Self::Bevy => "BEVY",
            Self::Web => "WEB",
            Self::Custom => "CUSTOM",
        }
    }

    pub fn target_tag(self) -> &'static str {
        match self {
            Self::Godot => "godot",
            Self::Unity => "unity",
            Self::Unreal => "unreal",
            Self::Bevy => "bevy",
            Self::Web => "web",
            _ => "general",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::MasterWav => "Clean 44.1 kHz stereo WAV master of the full song.",
            Self::SeamlessLoop => "Tail-wrapped 44.1 kHz WAV loop with seam QA + manifest.",
            Self::ChannelStems => "Matched-length seamless WAV stem per active channel.",
            Self::GroupStems => "Phase-aligned seamless WAV stem per channel group.",
            Self::SamplePack => "44.1 kHz loop + group stems + MIDI + JSON manifest.",
            Self::Tracker => "Portable .ltstudio project, XM 1.04, and ProTracker MOD.",
            Self::Midi => "Type-1 Standard MIDI file with exact tracker tempo.",
            Self::Godot => "44.1 kHz intro+loop split, group stems, .import + .gd & JSON.",
            Self::Unity => "48 kHz intro+loop split, group stems, C# loader & JSON.",
            Self::Unreal => "48 kHz seamless loop, group stems, cue JSON & manifest.",
            Self::Bevy => "44.1 kHz intro+loop split, group stems, .rs constants & JSON.",
            Self::Web => "Compact 22.05 kHz tail-wrapped loop WAV, Web Audio JS & JSON.",
            Self::Custom => "Custom export combination configured below.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportDescription {
    /// `false` when the current option combination cannot produce any output.
    pub ok: bool,
    pub headline: String,
    pub details: Vec<(&'static str, String)>,
    pub notes: Vec<String>,
}

fn format_sample_rate(rate: u32) -> String {
    match rate {
        22_050 => "22.05 kHz".to_string(),
        44_100 => "44.1 kHz".to_string(),
        48_000 => "48 kHz".to_string(),
        96_000 => "96 kHz".to_string(),
        _ if rate % 1000 == 0 => format!("{} kHz", rate / 1000),
        _ => format!("{:.2} kHz", rate as f64 / 1000.0),
    }
}

#[derive(Clone, Debug)]
pub struct ExportRunSummary {
    pub ok: bool,
    pub headline: String,
    pub files: Vec<PathBuf>,
    pub manifest_path: Option<PathBuf>,
    pub loop_qa: Option<LoopQaReport>,
    pub intro_qa: Option<LoopQaReport>,
    pub sections: usize,
    pub beats: usize,
    pub stems: usize,
    pub tail_wrapped: bool,
}

#[derive(Clone, Debug)]
pub struct ExportStudioState {
    pub mode: ExportMode,
    pub preset: ExportPreset,
    pub out_dir: String,
    pub prefix: String,
    pub sample_rate: u32,
    pub range: ExportRange,
    pub loop_start_order: usize,
    pub loop_end_order: Option<usize>,
    pub warmup_loop: bool,
    pub split_intro: bool,
    pub stem_mode: ExportStemMode,
    pub write_manifest: bool,
    pub emit_engine_helpers: bool,
    pub export_wav: bool,
    pub export_xm: bool,
    pub export_mod: bool,
    pub export_midi: bool,
    pub export_project: bool,
    // Sound Lab variation / one-shot pack settings
    pub sfx_source: ExportSfxSource,
    pub sfx_preset_idx: usize,
    pub sfx_prefix: String,
    pub sfx_count: usize,
    pub sfx_seed: u64,
    pub sfx_sample_rate: Option<u32>,
    pub sfx_pitch_jitter: f32,
    pub sfx_tone_jitter: f32,
    pub sfx_decay_jitter: f32,
    pub sfx_trim: bool,
    pub sfx_norm_db: f32,
    pub sfx_manifest: bool,
    pub last_run: Option<ExportRunSummary>,
}

impl Default for ExportStudioState {
    fn default() -> Self {
        Self {
            mode: ExportMode::Music,
            preset: ExportPreset::MasterWav,
            out_dir: "exports".to_string(),
            prefix: String::new(),
            sample_rate: 44_100,
            range: ExportRange::FullSong,
            loop_start_order: 0,
            loop_end_order: None,
            warmup_loop: false,
            split_intro: false,
            stem_mode: ExportStemMode::None,
            write_manifest: false,
            emit_engine_helpers: false,
            export_wav: true,
            export_xm: false,
            export_mod: false,
            export_midi: false,
            export_project: false,
            sfx_source: ExportSfxSource::Preset,
            sfx_preset_idx: 0,
            sfx_prefix: String::new(),
            sfx_count: 5,
            sfx_seed: 1,
            sfx_sample_rate: None,
            sfx_pitch_jitter: 1.5,
            sfx_tone_jitter: 0.15,
            sfx_decay_jitter: 0.12,
            sfx_trim: true,
            sfx_norm_db: -1.0,
            sfx_manifest: true,
            last_run: None,
        }
    }
}

pub fn sanitize_export_prefix(raw: &str) -> String {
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
        "track".to_string()
    } else {
        trimmed
    }
}

impl ExportStudioState {
    pub fn apply_preset(&mut self, preset: ExportPreset) {
        self.preset = preset;
        if preset != ExportPreset::Custom {
            self.emit_engine_helpers = matches!(
                preset,
                ExportPreset::Godot
                    | ExportPreset::Unity
                    | ExportPreset::Unreal
                    | ExportPreset::Bevy
                    | ExportPreset::Web
            );
        }
        match preset {
            ExportPreset::MasterWav => {
                self.sample_rate = 44_100;
                self.range = ExportRange::FullSong;
                self.warmup_loop = false;
                self.split_intro = false;
                self.stem_mode = ExportStemMode::None;
                self.write_manifest = false;
                self.export_wav = true;
                self.export_xm = false;
                self.export_mod = false;
                self.export_midi = false;
                self.export_project = false;
            }
            ExportPreset::SeamlessLoop => {
                self.sample_rate = 44_100;
                self.range = ExportRange::LoopRegion;
                self.warmup_loop = true;
                self.split_intro = false;
                self.stem_mode = ExportStemMode::None;
                self.write_manifest = true;
                self.export_wav = true;
                self.export_xm = false;
                self.export_mod = false;
                self.export_midi = false;
                self.export_project = false;
            }
            ExportPreset::ChannelStems => {
                self.sample_rate = 44_100;
                self.range = ExportRange::LoopRegion;
                self.warmup_loop = true;
                self.split_intro = false;
                self.stem_mode = ExportStemMode::Channels;
                self.write_manifest = true;
                self.export_wav = true;
                self.export_xm = false;
                self.export_mod = false;
                self.export_midi = false;
                self.export_project = false;
            }
            ExportPreset::GroupStems => {
                self.sample_rate = 44_100;
                self.range = ExportRange::LoopRegion;
                self.warmup_loop = true;
                self.split_intro = false;
                self.stem_mode = ExportStemMode::Groups;
                self.write_manifest = true;
                self.export_wav = true;
                self.export_xm = false;
                self.export_mod = false;
                self.export_midi = false;
                self.export_project = false;
            }
            ExportPreset::SamplePack => {
                self.sample_rate = 44_100;
                self.range = ExportRange::LoopRegion;
                self.warmup_loop = true;
                self.split_intro = true;
                self.stem_mode = ExportStemMode::Groups;
                self.write_manifest = true;
                self.export_wav = true;
                self.export_xm = false;
                self.export_mod = false;
                self.export_midi = true;
                self.export_project = false;
            }
            ExportPreset::Tracker => {
                self.write_manifest = false;
                self.export_wav = false;
                self.export_xm = true;
                self.export_mod = true;
                self.export_midi = false;
                self.export_project = true;
                self.stem_mode = ExportStemMode::None;
            }
            ExportPreset::Midi => {
                self.write_manifest = false;
                self.export_wav = false;
                self.export_xm = false;
                self.export_mod = false;
                self.export_midi = true;
                self.export_project = false;
                self.stem_mode = ExportStemMode::None;
            }
            ExportPreset::Godot => {
                self.sample_rate = 44_100;
                self.range = ExportRange::LoopRegion;
                self.warmup_loop = true;
                self.split_intro = true;
                self.stem_mode = ExportStemMode::Groups;
                self.write_manifest = true;
                self.export_wav = true;
                self.export_xm = false;
                self.export_mod = false;
                self.export_midi = false;
                self.export_project = false;
            }
            ExportPreset::Unity => {
                self.sample_rate = 48_000;
                self.range = ExportRange::LoopRegion;
                self.warmup_loop = true;
                self.split_intro = true;
                self.stem_mode = ExportStemMode::Groups;
                self.write_manifest = true;
                self.export_wav = true;
                self.export_xm = false;
                self.export_mod = false;
                self.export_midi = false;
                self.export_project = false;
            }
            ExportPreset::Unreal => {
                self.sample_rate = 48_000;
                self.range = ExportRange::LoopRegion;
                self.warmup_loop = true;
                self.split_intro = false;
                self.stem_mode = ExportStemMode::Groups;
                self.write_manifest = true;
                self.export_wav = true;
                self.export_xm = false;
                self.export_mod = false;
                self.export_midi = false;
                self.export_project = false;
            }
            ExportPreset::Bevy => {
                self.sample_rate = 44_100;
                self.range = ExportRange::LoopRegion;
                self.warmup_loop = true;
                self.split_intro = true;
                self.stem_mode = ExportStemMode::Groups;
                self.write_manifest = true;
                self.export_wav = true;
                self.export_xm = false;
                self.export_mod = false;
                self.export_midi = false;
                self.export_project = false;
            }
            ExportPreset::Web => {
                self.sample_rate = 22_050;
                self.range = ExportRange::LoopRegion;
                self.warmup_loop = true;
                self.split_intro = false;
                self.stem_mode = ExportStemMode::None;
                self.write_manifest = true;
                self.export_wav = true;
                self.export_xm = false;
                self.export_mod = false;
                self.export_midi = false;
                self.export_project = false;
            }
            ExportPreset::Custom => {}
        }
    }

    pub fn effective_prefix(&self, module: &Module) -> String {
        if !self.prefix.trim().is_empty() {
            sanitize_export_prefix(&self.prefix)
        } else if !module.name.trim().is_empty() {
            sanitize_export_prefix(&module.name)
        } else if let Some(stem) = module
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
        {
            sanitize_export_prefix(&stem)
        } else {
            "track".to_string()
        }
    }

    pub fn effective_sfx_prefix(&self) -> String {
        if !self.sfx_prefix.trim().is_empty() {
            sanitize_export_prefix(&self.sfx_prefix)
        } else {
            let count = synth::preset_count().max(1);
            let info = synth::preset_info(self.sfx_preset_idx % count);
            sanitize_export_prefix(info.name)
        }
    }

    pub fn resolved_orders(&self, module: &Module, selected_order: usize) -> (usize, usize) {
        let total = module.orders.len().max(1);
        match self.range {
            ExportRange::FullSong => (0, total),
            ExportRange::LoopRegion => {
                let start = self.loop_start_order.min(total - 1);
                let end = self.loop_end_order.unwrap_or(total).clamp(start + 1, total);
                (start, end)
            }
            ExportRange::CurrentPattern => {
                let o = selected_order.min(total - 1);
                (o, o + 1)
            }
        }
    }

    pub fn sfx_target_slots(&self, module: &Module, selected_ins_1based: u8) -> Vec<usize> {
        let has_sample = |slot: usize| {
            module
                .instruments
                .get(slot)
                .and_then(|ins| ins.samples.first())
                .map(|s| !s.data.is_empty())
                .unwrap_or(false)
        };
        match self.sfx_source {
            ExportSfxSource::Preset => Vec::new(),
            ExportSfxSource::CurrentInstrument => {
                let slot = selected_ins_1based.saturating_sub(1) as usize;
                if has_sample(slot) {
                    vec![slot]
                } else {
                    Vec::new()
                }
            }
            ExportSfxSource::InstrumentGroup(gi) => module
                .instrument_groups
                .get(gi)
                .map(|g| {
                    let end = g
                        .start
                        .saturating_add(g.count)
                        .min(module.instruments.len());
                    (g.start.min(module.instruments.len())..end)
                        .filter(|&s| has_sample(s))
                        .collect()
                })
                .unwrap_or_default(),
            ExportSfxSource::AllInstruments => (0..module.instruments.len())
                .filter(|&s| has_sample(s))
                .collect(),
        }
    }

    /// Exact filenames that will be emitted given the current options.
    pub fn preview_files(
        &self,
        module: &Module,
        selected_order: usize,
        selected_ins_1based: u8,
    ) -> Vec<String> {
        let mut out = Vec::new();
        match self.mode {
            ExportMode::Music => {
                let pfx = self.effective_prefix(module);
                let (start, _) = self.resolved_orders(module, selected_order);
                let will_split = self.export_wav && self.split_intro && start > 0;
                if self.export_wav {
                    if will_split {
                        out.push(format!("{pfx}_intro.wav"));
                        out.push(format!("{pfx}_loop.wav"));
                    } else {
                        out.push(format!("{pfx}.wav"));
                    }
                    match self.stem_mode {
                        ExportStemMode::None => {}
                        ExportStemMode::Channels => {
                            out.push(format!("{pfx}_stem_ch01..ch{:02}.wav", module.channels));
                        }
                        ExportStemMode::Groups => {
                            if module.channel_groups.is_empty() {
                                out.push(format!("{pfx}_stem_ch01..ch{:02}.wav", module.channels));
                            } else {
                                for (gi, g) in module.channel_groups.iter().enumerate() {
                                    let gname = if g.name.trim().is_empty() {
                                        format!("group{:02}", gi + 1)
                                    } else {
                                        sanitize_export_prefix(&g.name)
                                    };
                                    out.push(format!("{pfx}_stem_{gname}.wav"));
                                }
                            }
                        }
                    }
                    if self.write_manifest {
                        out.push(format!("{pfx}.manifest.json"));
                    }
                    if self.emit_engine_helpers {
                        let loop_file = if will_split {
                            format!("{pfx}_loop.wav")
                        } else {
                            format!("{pfx}.wav")
                        };
                        for helper in crate::audio_pack::engine_helper_filenames(
                            &pfx,
                            &loop_file,
                            self.preset.target_tag(),
                        ) {
                            if !out.contains(&helper) {
                                out.push(helper);
                            }
                        }
                    }
                }
                if self.export_project {
                    out.push(format!("{pfx}.ltstudio"));
                }
                if self.export_xm {
                    out.push(format!("{pfx}.xm"));
                }
                if self.export_mod {
                    out.push(format!("{pfx}.mod"));
                }
                if self.export_midi {
                    out.push(format!("{pfx}.mid"));
                }
            }
            ExportMode::Variations => {
                let n = self.sfx_count.clamp(1, 32);
                match self.sfx_source {
                    ExportSfxSource::Preset => {
                        let pfx = self.effective_sfx_prefix();
                        if n == 1 {
                            out.push(format!("{pfx}_01.wav"));
                        } else {
                            out.push(format!("{pfx}_01.wav .. {pfx}_{n:02}.wav"));
                        }
                        if self.sfx_manifest {
                            out.push(format!("{pfx}.variations.json"));
                        }
                    }
                    _ => {
                        let slots = self.sfx_target_slots(module, selected_ins_1based);
                        if slots.is_empty() {
                            return out;
                        }
                        let single = slots.len() == 1;
                        let custom = if self.sfx_prefix.trim().is_empty() {
                            None
                        } else {
                            Some(sanitize_export_prefix(&self.sfx_prefix))
                        };
                        for &slot in slots.iter().take(12) {
                            let ins = &module.instruments[slot];
                            let base = if single {
                                custom.clone().unwrap_or_else(|| {
                                    if ins.name.trim().is_empty() {
                                        format!("ins_{:02}", slot + 1)
                                    } else {
                                        sanitize_export_prefix(&ins.name)
                                    }
                                })
                            } else {
                                let nm = if ins.name.trim().is_empty() {
                                    "sample".to_string()
                                } else {
                                    sanitize_export_prefix(&ins.name)
                                };
                                format!("{:02}_{nm}", slot + 1)
                            };
                            if n == 1 {
                                out.push(format!("{base}.wav"));
                            } else {
                                out.push(format!("{base}_01.wav .. {base}_{n:02}.wav"));
                            }
                        }
                        if slots.len() > 12 {
                            out.push(format!("... +{} more instrument(s)", slots.len() - 12));
                        }
                        if self.sfx_manifest {
                            let mp = custom.unwrap_or_else(|| "oneshots".to_string());
                            out.push(format!("{mp}.variations.json"));
                        }
                    }
                }
            }
        }
        out
    }

    /// Live human-readable summary of what the currently selected combination
    /// of export options will do, including interactions and edge-case notes.
    pub fn describe_selection(
        &self,
        module: &Module,
        selected_order: usize,
        selected_ins_1based: u8,
        limiter_enabled: bool,
    ) -> ExportDescription {
        match self.mode {
            ExportMode::Music => {
                let mut details = Vec::new();
                let mut notes = Vec::new();
                let (start_o, end_o) = self.resolved_orders(module, selected_order);
                let total_orders = module.orders.len().max(1);
                let full_span = start_o == 0 && end_o == total_orders;
                let rate_str = format_sample_rate(self.sample_rate);
                let will_split = self.export_wav && self.split_intro && start_o > 0;
                let tag = self.preset.target_tag();
                let mut extras = Vec::new();
                if self.export_project {
                    extras.push(".ltstudio".to_string());
                }
                if self.export_xm {
                    extras.push(".xm".to_string());
                }
                if self.export_mod {
                    extras.push(".mod".to_string());
                }
                if self.export_midi {
                    if self.range == ExportRange::CurrentPattern {
                        extras.push(".mid (current pattern)".to_string());
                    } else {
                        extras.push(".mid (full song)".to_string());
                    }
                }

                if !self.export_wav && extras.is_empty() {
                    return ExportDescription {
                        ok: false,
                        headline:
                            "Nothing will be exported — enable at least one output format above."
                                .to_string(),
                        details,
                        notes,
                    };
                }

                let headline = if self.export_wav {
                    let mut parts = Vec::new();
                    if will_split {
                        parts.push(format!(
                            "Splits orders 00..{start_o:02X} to _intro.wav and renders a {} {rate_str} _loop.wav for orders {start_o:02X}..{end_o:02X}",
                            if self.warmup_loop {
                                "tail-wrapped"
                            } else {
                                "straight"
                            }
                        ));
                    } else if self.warmup_loop {
                        parts.push(format!(
                            "Renders a tail-wrapped {rate_str} stereo WAV loop of orders {start_o:02X}..{end_o:02X}"
                        ));
                    } else {
                        parts.push(format!(
                            "Renders a {rate_str} stereo WAV bounce of orders {start_o:02X}..{end_o:02X}"
                        ));
                    }

                    match self.stem_mode {
                        ExportStemMode::None => {}
                        ExportStemMode::Channels => {
                            parts.push("with per-channel stems".to_string())
                        }
                        ExportStemMode::Groups => {
                            if module.channel_groups.is_empty() {
                                parts
                                    .push("with per-channel stems (no groups defined)".to_string());
                            } else {
                                parts.push("with group stems".to_string());
                            }
                        }
                    }

                    let mut sentence = parts.join(" ");
                    if self.write_manifest {
                        sentence.push_str(" + manifest JSON");
                    }
                    if self.emit_engine_helpers && tag != "general" {
                        sentence.push_str(&format!(" + {} helpers", tag.to_ascii_uppercase()));
                    }
                    if !extras.is_empty() {
                        sentence.push_str(&format!(" + {}", extras.join(", ")));
                    }
                    sentence.push('.');
                    sentence
                } else {
                    format!("Saves {} without rendering WAV audio.", extras.join(", "))
                };

                if self.export_wav {
                    details.push((
                        "AUDIO",
                        format!(
                            "16-bit stereo PCM at {rate_str} (master limiter {}).",
                            if limiter_enabled { "ON" } else { "OFF" }
                        ),
                    ));
                    let range_desc = match self.range {
                        ExportRange::FullSong => {
                            format!("Full song (orders 00..{end_o:02X}).")
                        }
                        ExportRange::LoopRegion => {
                            if full_span {
                                format!("Loop region covers all orders (00..{end_o:02X}).")
                            } else {
                                format!("Loop region: orders {start_o:02X}..{end_o:02X}.")
                            }
                        }
                        ExportRange::CurrentPattern => {
                            format!("Current pattern only (order {start_o:02X}).")
                        }
                    };
                    let tail_desc = if will_split {
                        if self.warmup_loop {
                            " Intro plays once with no warmup; loop warms up tails for a seamless seam."
                        } else {
                            " Intro and loop both render straight with no tail-wrap warmup."
                        }
                    } else if self.warmup_loop {
                        " Warmup pass wraps reverb/delay tails into the start of the loop."
                    } else {
                        " Single straight pass — no tail-wrap warmup."
                    };
                    details.push(("RANGE", format!("{range_desc}{tail_desc}")));

                    match self.stem_mode {
                        ExportStemMode::None => {}
                        ExportStemMode::Channels => details.push((
                            "STEMS",
                            "One matched-length WAV per active channel (silent stems under -80 dB are skipped)."
                                .to_string(),
                        )),
                        ExportStemMode::Groups => {
                            if module.channel_groups.is_empty() {
                                details.push((
                                    "STEMS",
                                    "No channel groups defined — falls back to one WAV per active channel (silent stems skipped)."
                                        .to_string(),
                                ));
                                notes.push(
                                    "Add channel groups to bundle tracks into group stems; otherwise per-channel stems are written."
                                        .to_string(),
                                );
                            } else {
                                details.push((
                                    "STEMS",
                                    format!(
                                        "One phase-aligned WAV for each of {} channel group(s) plus any uncovered active channels (silent stems skipped).",
                                        module.channel_groups.len()
                                    ),
                                ));
                            }
                        }
                    }

                    if self.write_manifest {
                        details.push((
                            "META",
                            format!(
                                "Writes .manifest.json ({} profile) with loop frames, beat grid, sections, key/BPM, and seam QA.",
                                tag.to_ascii_uppercase()
                            ),
                        ));
                    }
                    if self.emit_engine_helpers && tag != "general" {
                        let helper_desc = match tag {
                            "godot" => "Godot .import sidecar and .gd audio helper script",
                            "unity" => "Unity C# loader script",
                            "unreal" => "Unreal cue JSON helper",
                            "bevy" => "Bevy .rs constants manifest",
                            "web" => "Web Audio JS loader helper",
                            _ => "engine companion files",
                        };
                        details.push(("ENGINE", format!("Adds {helper_desc}.")));
                    }
                    if self.split_intro && start_o == 0 {
                        notes.push(
                            "Split Intro + Loop has no effect when starting at order 00 — pick Loop Region with START ORD > 00 to split an intro."
                                .to_string(),
                        );
                    }
                    if self.warmup_loop && self.range == ExportRange::FullSong {
                        notes.push(
                            "Tail-wrap warmup is active on Full Song: ending reverb/decay wraps back into order 00."
                                .to_string(),
                        );
                    }
                } else {
                    if self.stem_mode != ExportStemMode::None {
                        notes.push(
                            "Stems require WAV output — enable WAV to export stem files."
                                .to_string(),
                        );
                    }
                    if self.write_manifest {
                        notes.push("Manifest JSON requires WAV output — enable WAV to emit .manifest.json.".to_string());
                    }
                    notes.push(
                        "Sample rate, range looping, and limiter apply only to WAV output."
                            .to_string(),
                    );
                }

                if !extras.is_empty() && self.export_wav {
                    details.push(("EXTRA", format!("Also writes {}.", extras.join(", "))));
                }
                if self.export_midi && self.range == ExportRange::LoopRegion && !full_span {
                    notes.push(
                        "MIDI exports the full song (Loop Region only slices WAV audio)."
                            .to_string(),
                    );
                }
                if (self.export_xm || self.export_mod || self.export_project)
                    && self.range != ExportRange::FullSong
                    && !full_span
                {
                    notes.push(
                        ".xm / .mod / .ltstudio always save the full song regardless of range."
                            .to_string(),
                    );
                }

                ExportDescription {
                    ok: true,
                    headline,
                    details,
                    notes,
                }
            }
            ExportMode::Variations => {
                let mut details = Vec::new();
                let mut notes = Vec::new();
                let count = self.sfx_count.clamp(1, 32);
                let rate_str = match self.sfx_sample_rate {
                    None => "native rate".to_string(),
                    Some(r) => format_sample_rate(r),
                };

                let (src_ok, headline) = match self.sfx_source {
                    ExportSfxSource::Preset => {
                        let preset_count = synth::preset_count().max(1);
                        let info = synth::preset_info(self.sfx_preset_idx % preset_count);
                        if count == 1 {
                            (
                                true,
                                format!(
                                    "Exports 1 clean one-shot WAV from preset '{}'.",
                                    info.name
                                ),
                            )
                        } else {
                            (
                                true,
                                format!(
                                    "Exports {count} deterministic round-robin WAVs from preset '{}' (seed {}).",
                                    info.name, self.sfx_seed
                                ),
                            )
                        }
                    }
                    _ => {
                        let slots = self.sfx_target_slots(module, selected_ins_1based);
                        if slots.is_empty() {
                            (
                                false,
                                "No non-empty instruments match this source — pick another source or load a sample."
                                    .to_string(),
                            )
                        } else if count == 1 {
                            (
                                true,
                                format!(
                                    "Exports 1 one-shot WAV from each of {} selected instrument(s).",
                                    slots.len()
                                ),
                            )
                        } else {
                            (
                                true,
                                format!(
                                    "Exports {count} deterministic takes per instrument across {} slot(s) (seed {}).",
                                    slots.len(),
                                    self.sfx_seed
                                ),
                            )
                        }
                    }
                };

                if src_ok {
                    details.push((
                        "FORMAT",
                        format!(
                            "{rate_str}, peak-normalized to {:.1} dBFS, silence {}.",
                            self.sfx_norm_db,
                            if self.sfx_trim { "trimmed" } else { "kept" }
                        ),
                    ));
                    if count == 1 {
                        details.push((
                            "JITTER",
                            "Single take exports the unmodified base sound.".to_string(),
                        ));
                        if self.sfx_pitch_jitter > 0.0
                            || self.sfx_tone_jitter > 0.0
                            || self.sfx_decay_jitter > 0.0
                        {
                            notes.push(
                                "Jitter sliders only affect take #02 and above — raise COUNT > 1 to generate variations."
                                    .to_string(),
                            );
                        }
                    } else {
                        let tone_pct = (self.sfx_tone_jitter * 100.0).round() as i32;
                        let decay_pct = (self.sfx_decay_jitter * 100.0).round() as i32;
                        details.push((
                            "JITTER",
                            format!(
                                "#01 is unmodified; #02..#{count:02} apply ±{:.1} st pitch, ±{tone_pct}% tone, ±{decay_pct}% decay (raw samples use pitch only).",
                                self.sfx_pitch_jitter
                            ),
                        ));
                    }
                    if self.sfx_manifest {
                        details.push((
                            "META",
                            "Writes .variations.json with per-take seeds, filenames, durations, and peak levels."
                                .to_string(),
                        ));
                    }
                }

                ExportDescription {
                    ok: src_ok,
                    headline,
                    details,
                    notes,
                }
            }
        }
    }
}

impl App {
    /// Ensure the Export Studio state is initialized from the active song/folder.
    pub fn export_sync_defaults(&mut self) {
        let (restart, last_dir) = {
            let eng = self.lock();
            (eng.module.restart_pos as usize, self.last_dir.clone())
        };
        if self.export_studio.out_dir == "exports" && last_dir.is_dir() {
            self.export_studio.out_dir = last_dir.join("exports").to_string_lossy().into_owned();
        }
        if self.export_studio.loop_start_order == 0 && restart > 0 {
            self.export_studio.loop_start_order = restart;
        }
    }

    pub fn export_run_active(&mut self) {
        match self.export_studio.mode {
            ExportMode::Music => self.export_run_music(),
            ExportMode::Variations => self.export_run_variations(),
        }
    }

    pub fn export_run_music(&mut self) {
        let st = self.export_studio.clone();
        let (module, mix, limiter_enabled, limiter_ceiling_db) = {
            let eng = self.lock();
            let ceiling_db = if eng.limiter_ceiling() <= 1e-5 {
                -24.0
            } else {
                20.0 * eng.limiter_ceiling().log10()
            };
            (
                eng.module.clone(),
                eng.mix_snapshot(),
                eng.limiter_enabled(),
                ceiling_db,
            )
        };
        let out_dir = PathBuf::from(if st.out_dir.trim().is_empty() {
            "exports"
        } else {
            st.out_dir.trim()
        });
        if let Err(e) = std::fs::create_dir_all(&out_dir) {
            self.export_studio.last_run = Some(ExportRunSummary {
                ok: false,
                headline: format!("Cannot create folder: {e}"),
                files: Vec::new(),
                manifest_path: None,
                loop_qa: None,
                intro_qa: None,
                sections: 0,
                beats: 0,
                stems: 0,
                tail_wrapped: false,
            });
            self.set_status(format!("Export failed: {e}"));
            return;
        }

        let pfx = st.effective_prefix(&module);
        let (start_order, end_order) = st.resolved_orders(&module, self.selected_order);
        let mut files = Vec::new();
        let mut manifest_path = None;
        let mut loop_qa = None;
        let mut intro_qa = None;
        let mut sections = 0;
        let mut beats = 0;
        let mut stems = 0;
        let mut tail_wrapped = false;

        let fail = |app: &mut App, msg: String| {
            app.export_studio.last_run = Some(ExportRunSummary {
                ok: false,
                headline: msg.clone(),
                files: Vec::new(),
                manifest_path: None,
                loop_qa: None,
                intro_qa: None,
                sections: 0,
                beats: 0,
                stems: 0,
                tail_wrapped: false,
            });
            app.set_status(format!("Export failed: {msg}"));
        };

        if st.export_wav {
            let opts = LoopExportOptions {
                sample_rate: st.sample_rate,
                max_seconds: 600.0,
                warmup_loop: st.warmup_loop,
                split_intro: st.split_intro,
                loop_start_order: Some(start_order),
                loop_end_order: Some(end_order),
                export_stems: st.stem_mode != ExportStemMode::None,
                stem_by_group: st.stem_mode == ExportStemMode::Groups,
                write_manifest: st.write_manifest,
                profile: st.preset.target_tag().to_string(),
                emit_engine_helpers: st.emit_engine_helpers,
                mix,
                limiter_enabled,
                limiter_ceiling_db,
            };
            match export_audio_pack(&module, &out_dir, &pfx, &opts) {
                Ok(res) => {
                    if let Some(ip) = res.intro_path {
                        files.push(ip);
                    }
                    files.push(res.loop_path);
                    for s in &res.stems {
                        files.push(s.path.clone());
                    }
                    for h in res.helper_files {
                        files.push(h);
                    }
                    manifest_path = res.manifest_path;
                    loop_qa = Some(res.loop_qa);
                    intro_qa = res.intro_qa;
                    sections = res.sections.len();
                    beats = res.beat_frames.len();
                    stems = res.stems.len();
                    tail_wrapped = res.tail_wrapped;
                }
                Err(e) => {
                    fail(self, e.to_string());
                    return;
                }
            }
        }
        if st.export_project {
            let p = out_dir.join(format!("{pfx}.ltstudio"));
            if let Err(e) = write_project(&p, &module) {
                fail(self, e.to_string());
                return;
            }
            files.push(p);
        }
        if st.export_xm {
            let p = out_dir.join(format!("{pfx}.xm"));
            if let Err(e) = crate::save_module(&p, &module) {
                fail(self, e.to_string());
                return;
            }
            files.push(p);
        }
        if st.export_mod {
            let p = out_dir.join(format!("{pfx}.mod"));
            if let Err(e) = modfile::save_mod(&p, &module) {
                fail(self, e.to_string());
                return;
            }
            files.push(p);
        }
        if st.export_midi {
            let p = out_dir.join(format!("{pfx}.mid"));
            let scope = if st.range == ExportRange::CurrentPattern {
                MidiExportScope::Pattern {
                    pattern: module.pattern_for_order(self.selected_order),
                }
            } else {
                MidiExportScope::Song
            };
            match export_midi(
                &module,
                &MidiExportOptions {
                    scope,
                    ..MidiExportOptions::default()
                },
            ) {
                Ok(res) => {
                    if let Err(e) = write_file_atomic(&p, &res.bytes) {
                        fail(self, e.to_string());
                        return;
                    }
                    files.push(p);
                }
                Err(e) => {
                    fail(self, e);
                    return;
                }
            }
        }

        if files.is_empty() && manifest_path.is_none() {
            fail(self, "Select at least one output format".to_string());
            return;
        }
        let count = files.len() + usize::from(manifest_path.is_some());
        let headline = format!("Exported {count} file(s) ({})", st.preset.label());
        self.set_status(format!("{headline} -> {}", out_dir.display()));
        self.export_studio.last_run = Some(ExportRunSummary {
            ok: true,
            headline,
            files,
            manifest_path,
            loop_qa,
            intro_qa,
            sections,
            beats,
            stems,
            tail_wrapped,
        });
    }

    pub fn export_run_variations(&mut self) {
        let st = self.export_studio.clone();
        let out_dir = PathBuf::from(if st.out_dir.trim().is_empty() {
            "exports"
        } else {
            st.out_dir.trim()
        });
        let opts = VariationOptions {
            count: st.sfx_count,
            seed: st.sfx_seed,
            pitch_jitter_st: st.sfx_pitch_jitter,
            tone_jitter: st.sfx_tone_jitter,
            decay_jitter: st.sfx_decay_jitter,
            trim_silence: st.sfx_trim,
            normalize_db: Some(st.sfx_norm_db),
            write_manifest: st.sfx_manifest,
            target_sample_rate: st.sfx_sample_rate,
        };
        let (result, label) = match st.sfx_source {
            ExportSfxSource::Preset => {
                let count = synth::preset_count();
                if count == 0 {
                    return;
                }
                let idx = st.sfx_preset_idx % count;
                let info = synth::preset_info(idx);
                let params = synth::preset_params(idx);
                let pfx = st.effective_sfx_prefix();
                (
                    export_sound_variations(&params, &pfx, Path::new(&out_dir), &opts),
                    format!("preset '{}'", info.name),
                )
            }
            _ => {
                let module = self.lock().module.clone();
                let slots = st.sfx_target_slots(&module, self.selected_instrument);
                let prefix_override = if st.sfx_prefix.trim().is_empty() {
                    None
                } else {
                    Some(st.sfx_prefix.as_str())
                };
                let src_label = match st.sfx_source {
                    ExportSfxSource::CurrentInstrument => "current instrument".to_string(),
                    ExportSfxSource::InstrumentGroup(gi) => module
                        .instrument_groups
                        .get(gi)
                        .map(|g| format!("group '{}'", g.name))
                        .unwrap_or_else(|| "group".to_string()),
                    ExportSfxSource::AllInstruments => format!("{} instrument(s)", slots.len()),
                    ExportSfxSource::Preset => unreachable!(),
                };
                (
                    export_instrument_oneshots(
                        &module,
                        &slots,
                        prefix_override,
                        Path::new(&out_dir),
                        &opts,
                    ),
                    src_label,
                )
            }
        };
        match result {
            Ok((entries, manifest_path)) => {
                let files: Vec<PathBuf> = entries.into_iter().map(|e| e.path).collect();
                let n = files.len();
                let headline = format!("Exported {n} one-shot(s) ({label})");
                self.set_status(format!("{headline} -> {}", out_dir.display()));
                self.export_studio.last_run = Some(ExportRunSummary {
                    ok: true,
                    headline,
                    files,
                    manifest_path,
                    loop_qa: None,
                    intro_qa: None,
                    sections: 0,
                    beats: 0,
                    stems: 0,
                    tail_wrapped: false,
                });
            }
            Err(e) => {
                let msg = e.to_string();
                self.set_status(format!("One-shot export failed: {msg}"));
                self.export_studio.last_run = Some(ExportRunSummary {
                    ok: false,
                    headline: msg,
                    files: Vec::new(),
                    manifest_path: None,
                    loop_qa: None,
                    intro_qa: None,
                    sections: 0,
                    beats: 0,
                    stems: 0,
                    tail_wrapped: false,
                });
            }
        }
    }

    pub fn export_preview_sfx_preset(&mut self) {
        if self.export_studio.sfx_source == ExportSfxSource::Preset {
            let count = synth::preset_count();
            if count == 0 {
                return;
            }
            let idx = self.export_studio.sfx_preset_idx % count;
            let info = synth::preset_info(idx);
            let params = synth::preset_params(idx);
            let sample = synth::generate_sound(&params, info.name);
            {
                let mut eng = self.lock();
                eng.stop_preview();
                eng.preview_raw_sample(sample, 49);
            }
            self.sample_preview_active = true;
            self.preview_active = false;
            self.set_status(format!("Preview preset: {}", info.name));
        } else {
            let slot = self.selected_instrument.saturating_sub(1) as usize;
            let preview = {
                let eng = self.lock();
                eng.module.instruments.get(slot).and_then(|ins| {
                    ins.samples
                        .first()
                        .filter(|s| !s.data.is_empty())
                        .map(|s| (ins.name.clone(), s.clone()))
                })
            };
            let Some((name, sample)) = preview else {
                self.set_status("Selected instrument has no sample to preview");
                return;
            };
            {
                let mut eng = self.lock();
                eng.stop_preview();
                eng.preview_raw_sample(sample, 49);
            }
            self.sample_preview_active = true;
            self.preview_active = false;
            self.set_status(format!("Preview instrument {:02X}: {name}", slot + 1));
        }
    }
}
