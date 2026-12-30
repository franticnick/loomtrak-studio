//! Bitwig-style contextual help overlay.
//!
//! F1 (or the `?` button on any dialog) opens a visual guide for the screen
//! or dialog currently in front of the user: an annotated schematic with
//! numbered pins plus a plain-language legend and key shortcuts.

use super::app::{Dialog, FileMode, Screen};

mod topics;

use topics::*;

/// Everything the contextual help knows how to explain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpTarget {
    Pattern,
    Instrument,
    Sample,
    Orders,
    Arranger,
    Jam,
    Grid,
    HelpScreen,
    Tutorial,
    Visualizer,
    FileOpen,
    FileSave,
    FileSaveProject,
    FileExportWav,
    FileExportPatternWav,
    FileExportMod,
    FileExportMidi,
    FileImport,
    FxAssist,
    PatternTools,
    SoundLab,
    WavExport,
    LanePicker,
    SongInfo,
    SongList,
    ImportNotes,
    AudioMonitor,
    /// Output device picker (Audio Monitor, D).
    AudioDevices,
    /// Audio input capture dialog (Sample editor Record).
    AudioRecord,
    /// Offline render-to-sample dialog (Sample editor Render).
    SampleRender,
    /// Sample slicing planner dialog (Sample editor Slice).
    SampleSlice,
    /// MIDI export options (song / pattern / selection).
    MidiExport,
    /// Mix & arrangement analysis report.
    MixAnalysis,
    /// Master FX Rack (Drive/Crush, Ping-Pong Delay, Stereo Reverb).
    MasterFx,
    /// Channel routing (sends/filter/ducking), send buses, automation & macros.
    Routing,
    Confirm,
    Prompt,
    Message,
}

impl HelpTarget {
    pub const SCREEN_TOPICS: &'static [HelpTarget] = &[
        HelpTarget::Pattern,
        HelpTarget::Instrument,
        HelpTarget::Sample,
        HelpTarget::Orders,
        HelpTarget::Arranger,
        HelpTarget::Jam,
        HelpTarget::Grid,
        HelpTarget::HelpScreen,
        HelpTarget::Tutorial,
        HelpTarget::Visualizer,
    ];

    pub const ALL: &'static [HelpTarget] = &[
        HelpTarget::Pattern,
        HelpTarget::Instrument,
        HelpTarget::Sample,
        HelpTarget::Orders,
        HelpTarget::Arranger,
        HelpTarget::Jam,
        HelpTarget::Grid,
        HelpTarget::HelpScreen,
        HelpTarget::Tutorial,
        HelpTarget::Visualizer,
        HelpTarget::FileOpen,
        HelpTarget::FileSave,
        HelpTarget::FileSaveProject,
        HelpTarget::FileExportWav,
        HelpTarget::FileExportPatternWav,
        HelpTarget::FileExportMod,
        HelpTarget::FileExportMidi,
        HelpTarget::FileImport,
        HelpTarget::FxAssist,
        HelpTarget::PatternTools,
        HelpTarget::SoundLab,
        HelpTarget::WavExport,
        HelpTarget::LanePicker,
        HelpTarget::SongInfo,
        HelpTarget::SongList,
        HelpTarget::ImportNotes,
        HelpTarget::AudioMonitor,
        HelpTarget::AudioDevices,
        HelpTarget::AudioRecord,
        HelpTarget::SampleRender,
        HelpTarget::SampleSlice,
        HelpTarget::MidiExport,
        HelpTarget::MixAnalysis,
        HelpTarget::MasterFx,
        HelpTarget::Routing,
        HelpTarget::Confirm,
        HelpTarget::Prompt,
        HelpTarget::Message,
    ];

    pub fn for_screen(screen: Screen) -> HelpTarget {
        match screen {
            Screen::Pattern => HelpTarget::Pattern,
            Screen::Instrument => HelpTarget::Instrument,
            Screen::Sample => HelpTarget::Sample,
            Screen::Orders => HelpTarget::Orders,
            Screen::Arranger => HelpTarget::Arranger,
            Screen::Jam => HelpTarget::Jam,
            Screen::Export => HelpTarget::FileExportWav,
            Screen::Grid => HelpTarget::Grid,
            Screen::Help => HelpTarget::HelpScreen,
            Screen::Tutorial => HelpTarget::Tutorial,
            Screen::Visualizer => HelpTarget::Visualizer,
        }
    }

    pub fn for_dialog(dialog: &Dialog) -> HelpTarget {
        match dialog {
            Dialog::File(st) => match st.mode {
                FileMode::OpenModule | FileMode::ImportSid => HelpTarget::FileOpen,
                FileMode::SaveModule => HelpTarget::FileSave,
                FileMode::SaveProject => HelpTarget::FileSaveProject,
                FileMode::ExportWav => HelpTarget::FileExportWav,
                FileMode::ExportPatternWav => HelpTarget::FileExportPatternWav,
                FileMode::ExportMod => HelpTarget::FileExportMod,
                FileMode::ExportMidi => HelpTarget::FileExportMidi,
                FileMode::ImportSample => HelpTarget::FileImport,
                FileMode::SelectExportDir => HelpTarget::FileExportWav,
            },
            Dialog::Confirm { .. } => HelpTarget::Confirm,
            Dialog::CloseConfirm { .. } => HelpTarget::Confirm,
            Dialog::DropImport { .. } => HelpTarget::Confirm,
            Dialog::Message { .. } => HelpTarget::Message,
            Dialog::Prompt { .. } => HelpTarget::Prompt,
            Dialog::FxAssist(_) => HelpTarget::FxAssist,
            Dialog::PatternTools(_) => HelpTarget::PatternTools,
            Dialog::SoundLab(_) => HelpTarget::SoundLab,
            Dialog::WavExport => HelpTarget::WavExport,
            Dialog::LanePicker(_) => HelpTarget::LanePicker,
            Dialog::SongList(_) => HelpTarget::SongList,
            Dialog::GridInstrument(_)
            | Dialog::GridGen(_)
            | Dialog::GridSidPicker(_)
            | Dialog::GridSelect(_) => HelpTarget::Grid,
            Dialog::GridAcidPreset(st) => match st.target {
                crate::ui::app::AcidPresetTarget::Grid
                | crate::ui::app::AcidPresetTarget::NewGrid => HelpTarget::Grid,
                crate::ui::app::AcidPresetTarget::NewInstrument { .. } => HelpTarget::Instrument,
            },
            Dialog::AddInstrument | Dialog::NewLayerType | Dialog::StarterLayerPicker(_) => {
                HelpTarget::Instrument
            }
            Dialog::ImportNotes(_) => HelpTarget::ImportNotes,
            Dialog::SongInfo => HelpTarget::SongInfo,
            Dialog::AudioMonitor => HelpTarget::AudioMonitor,
            Dialog::AudioDevices(_) => HelpTarget::AudioDevices,
            Dialog::AudioRecord(_) => HelpTarget::AudioRecord,
            Dialog::SampleRender(_) => HelpTarget::SampleRender,
            Dialog::SampleSlice(_) => HelpTarget::SampleSlice,
            Dialog::MidiExport(_) => HelpTarget::MidiExport,
            Dialog::MixAnalysis(_) => HelpTarget::MixAnalysis,
            Dialog::MasterFx => HelpTarget::MasterFx,
            Dialog::Routing(_) => HelpTarget::Routing,
            Dialog::ScaleEditor(_) => HelpTarget::Jam,
            Dialog::Welcome => HelpTarget::HelpScreen,
            Dialog::AiAssist => HelpTarget::HelpScreen,
        }
    }

    pub fn is_dialog(self) -> bool {
        !Self::SCREEN_TOPICS.contains(&self)
    }
}

/// State of the help overlay; the underlying screen/dialog stays untouched.
#[derive(Clone, Debug)]
pub struct ContextHelpState {
    pub target: HelpTarget,
    /// If help was opened over a dialog, keep that topic in the topic cycle.
    pub dialog_topic: Option<HelpTarget>,
    /// The top-level tab/screen underneath the help (even when a dialog opened
    /// it) so help can always show which tab the user came from.
    pub origin_topic: HelpTarget,
    /// When set, the overlay shows the deeper detail page for this item index
    /// of the current topic instead of the screen-map overview.
    pub detail_item: Option<usize>,
    /// When true, the overlay displays the full two-column cheat-sheet manual
    /// in place so Esc/BACK returns directly to the contextual help view.
    pub full_manual: bool,
}

impl ContextHelpState {
    pub fn new(target: HelpTarget) -> Self {
        Self {
            target,
            dialog_topic: if target.is_dialog() {
                Some(target)
            } else {
                None
            },
            origin_topic: target,
            detail_item: None,
            full_manual: false,
        }
    }

    pub fn nav_label(&self) -> String {
        if self.full_manual {
            return "FULL MANUAL".to_string();
        }
        if let Some(idx) = self.detail_item {
            let total = topic(self.target).items.len();
            return format!("DETAIL {:02}/{:02}", (idx + 1).min(total), total);
        }
        format!(
            "TOPIC {:02}/{:02}",
            self.position() + 1,
            self.total_topics()
        )
    }

    fn total_topics(&self) -> usize {
        HelpTarget::SCREEN_TOPICS.len() + usize::from(self.dialog_topic.is_some())
    }

    fn position(&self) -> usize {
        if self.dialog_topic == Some(self.target) {
            HelpTarget::SCREEN_TOPICS.len()
        } else {
            HelpTarget::SCREEN_TOPICS
                .iter()
                .position(|&t| t == self.target)
                .unwrap_or(0)
        }
    }

    /// Step forward/back through the screen topics (plus the dialog topic when
    /// help was opened over a dialog).
    pub fn step(&mut self, delta: i32) {
        let total = self.total_topics() as i32;
        let pos = (self.position() as i32 + delta).rem_euclid(total) as usize;
        self.target = if pos < HelpTarget::SCREEN_TOPICS.len() {
            HelpTarget::SCREEN_TOPICS[pos]
        } else {
            self.dialog_topic.unwrap_or(HelpTarget::Pattern)
        };
        self.detail_item = None;
        self.full_manual = false;
    }

    /// Open the deeper detail page for item `idx` of the current topic.
    pub fn open_item(&mut self, idx: usize) -> bool {
        let count = topic(self.target).items.len();
        if idx < count {
            self.detail_item = Some(idx);
            self.full_manual = false;
            true
        } else {
            false
        }
    }

    /// Return from the full manual or a detail page to the topic overview.
    /// Returns false when already on the overview.
    pub fn back(&mut self) -> bool {
        if self.full_manual {
            self.full_manual = false;
            return true;
        }
        self.detail_item.take().is_some()
    }

    /// Move between related items while on a detail page (wraps).
    pub fn step_item(&mut self, delta: i32) -> bool {
        let Some(idx) = self.detail_item else {
            return false;
        };
        let count = topic(self.target).items.len();
        if count == 0 {
            return false;
        }
        self.detail_item = Some((idx as i32 + delta).rem_euclid(count as i32) as usize);
        true
    }

    /// Return from a dialog/detail view to the active tab's topic.
    pub fn jump_to_origin(&mut self) {
        self.target = self.origin_topic;
        self.detail_item = None;
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Header,
    Panel,
    Accent,
    Sidebar,
    Status,
    Danger,
    Good,
    Muted,
}

#[derive(Clone, Copy, Debug)]
pub struct HelpBlock {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub label: &'static str,
    pub tone: Tone,
}

#[derive(Clone, Copy, Debug)]
pub struct HelpItem {
    pub title: &'static str,
    pub text: &'static str,
}

/// Deeper explanation shown when a user clicks a map pin or legend entry.
#[derive(Clone, Copy, Debug)]
pub struct HelpDetail {
    /// Extra explanation beyond the short legend text.
    pub body: &'static str,
    /// Plain-language steps for using this area.
    pub steps: &'static [&'static str],
    /// Short reminder shown at the bottom of the detail page.
    pub tip: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct HelpKey {
    pub keys: &'static str,
    pub desc: &'static str,
}

#[derive(Clone, Copy)]
pub struct HelpTopic {
    pub title: &'static str,
    pub tagline: &'static str,
    pub summary: &'static str,
    pub blocks: &'static [HelpBlock],
    pub items: &'static [HelpItem],
    pub keys: &'static [HelpKey],
}

pub(crate) const fn b(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &'static str,
    tone: Tone,
) -> HelpBlock {
    HelpBlock {
        x,
        y,
        w,
        h,
        label,
        tone,
    }
}

pub(crate) const fn i(title: &'static str, text: &'static str) -> HelpItem {
    HelpItem { title, text }
}

pub(crate) const fn k(keys: &'static str, desc: &'static str) -> HelpKey {
    HelpKey { keys, desc }
}

// ---------------------------------------------------------------------------
// Screen topics
// ---------------------------------------------------------------------------

pub fn topic(target: HelpTarget) -> HelpTopic {
    match target {
        HelpTarget::Pattern => HelpTopic {
            title: "PATTERN EDITOR",
            tagline: "Compose patterns by step or live recording",
            summary: "Write notes row by row or live-record while playing. EDIT (amber border) enters notes while stopped; REC (red border) captures MIDI/keyboard notes at the playhead.",
            blocks: PATTERN_BLOCKS,
            items: PATTERN_ITEMS,
            keys: PATTERN_KEYS,
        },
        HelpTarget::Instrument => HelpTopic {
            title: "INSTRUMENT EDITOR",
            tagline: "Shape volume/panning envelopes and sample maps",
            summary: "Define instrument behaviour: envelope points and flags, vibrato, a 96-note sample map and up to 16 mixed audio/Synth/Drum/FX/SID layers; double-click a layer to edit it, New picks a source type, and Starter Kit adds a kit sound as a layer.",
            blocks: INSTRUMENT_BLOCKS,
            items: INSTRUMENT_ITEMS,
            keys: INSTRUMENT_KEYS,
        },
        HelpTarget::Sample => HelpTopic {
            title: "SAMPLE EDITOR",
            tagline: "View, trim, loop and process audio samples",
            summary: "Inspect mono or stereo L/R waveforms, drag selection and loops, apply edits with undo (incl. stereo mid/side tools), and tune playback properties.",
            blocks: SAMPLE_BLOCKS,
            items: SAMPLE_ITEMS,
            keys: SAMPLE_KEYS,
        },
        HelpTarget::Orders => HelpTopic {
            title: "SONG SETTINGS & PATTERNS",
            tagline: "Tempo, engine, exports and pattern usage",
            summary: "Tune channels/speed/BPM/restart, switch the period engine, browse pattern usage and launch MIDI/WAV/MOD exports, Mix Analysis (ANALYZE, Ctrl+Shift+A) or Routing (ROUTE). Use the Arranger (Ctrl+Shift+M) to arrange slots and lanes.",
            blocks: ORDERS_BLOCKS,
            items: ORDERS_ITEMS,
            keys: ORDERS_KEYS,
        },
        HelpTarget::Arranger => HelpTopic {
            title: "SONG ARRANGER",
            tagline: "Layer patterns per channel without duplicating them",
            summary: "Every slot (song row) has one lane per channel: use the slot's primary pattern, borrow another pattern, or silence the lane. Lanes play in Song, Jam and WAV; .ltstudio keeps them.",
            blocks: ARRANGER_BLOCKS,
            items: ARRANGER_ITEMS,
            keys: ARRANGER_KEYS,
        },
        HelpTarget::Jam => HelpTopic {
            title: "LIVE JAM",
            tagline: "Color-coded clip & stem launcher with quantize",
            summary: "Launch clips on PAT/16r/32r/NOW boundaries, chain sequences (LOOP/SEQ), capture live sets into song orders (CAP -> APPLY), toggle STEMS mode for per-channel live muting, and jam on the clickable scale-locked pad strip.",
            blocks: JAM_BLOCKS,
            items: JAM_ITEMS,
            keys: JAM_KEYS,
        },
        HelpTarget::Grid => HelpTopic {
            title: "GRID STEP SEQUENCER",
            tagline: "Generic step grid over pattern channels",
            summary: "Create a GRID from a recording, selected audio sample, instrument group, built-in drum kit or LOOM3 ACID. Each column maps to one channel in a matching channel group while time runs top-to-bottom; steps write ordinary pattern notes with velocity and pitch into the current pattern, so playback and XM/MOD export need no special handling.",
            blocks: GRID_BLOCKS,
            items: GRID_ITEMS,
            keys: GRID_KEYS,
        },
        HelpTarget::HelpScreen => HelpTopic {
            title: "MANUAL / KEY REFERENCE",
            tagline: "Full-screen cheat sheet for LoomTrak Studio",
            summary: "Click MANUAL inside the F1 help overlay to keep the complete keyboard, mouse, effect and engine reference on one page without leaving your editor.",
            blocks: HELP_BLOCKS,
            items: HELP_ITEMS,
            keys: HELP_KEYS,
        },
        HelpTarget::Tutorial => HelpTopic {
            title: "GUIDED TUTORIAL",
            tagline: "LoomTrak Studio Academy in 10 short lessons",
            summary: "Interactive lessons cover transport, editing, blocks, FX Assist, instruments/samples, Orders/Arranger, Live Jam/mixer, files/export and the dual engine. OPEN buttons jump straight to each editor.",
            blocks: TUTORIAL_BLOCKS,
            items: TUTORIAL_ITEMS,
            keys: TUTORIAL_KEYS,
        },
        HelpTarget::Visualizer => HelpTopic {
            title: "VISUALIZER",
            tagline: "Watch every channel glow",
            summary: "Triggered oscilloscopes for every channel, an LED spectrum analyzer with peak hold, and a stereo vectorscope with phase correlation. Click a scope to mute its channel, or click the deck SCOPE box to switch it to a mini spectrum.",
            blocks: VIS_BLOCKS,
            items: VIS_ITEMS,
            keys: VIS_KEYS,
        },
        HelpTarget::FileOpen => HelpTopic {
            title: "OPEN MODULE / PROJECT",
            tagline: "Load XM, MOD, S3M, IT, SID or .ltstudio",
            summary: FILE_OPEN_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FileSave => HelpTopic {
            title: "SAVE MODULE AS XM",
            tagline: "Write standard FastTracker II XM",
            summary: FILE_SAVE_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FileSaveProject => HelpTopic {
            title: "SAVE LOOMTRAK STUDIO PROJECT",
            tagline: "Keep arranger lanes natively",
            summary: FILE_PROJECT_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FileExportWav => HelpTopic {
            title: "EXPORT SONG TO WAV",
            tagline: "Render a stereo mixdown",
            summary: FILE_WAV_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FileExportPatternWav => HelpTopic {
            title: "EXPORT PATTERN TO WAV",
            tagline: "Render one pattern once",
            summary: FILE_PATTERN_WAV_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FileExportMod => HelpTopic {
            title: "EXPORT AS PROTRACKER MOD",
            tagline: "Write a 4-channel 31-sample MOD",
            summary: FILE_MOD_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FileExportMidi => HelpTopic {
            title: "EXPORT MIDI FILE",
            tagline: "Choose the destination .mid filename",
            summary: FILE_MIDI_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FileImport => HelpTopic {
            title: "IMPORT AUDIO LAYER",
            tagline: "Turn an audio file into a tracker sample",
            summary: FILE_IMPORT_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FxAssist => HelpTopic {
            title: "FX ASSIST",
            tagline: "Pick and tune XM effects without hex",
            summary: "Choose any of 40 effects (38 XM commands plus SID pulse-width and filter-cutoff automation) by name, adjust semantic parameters, and preview the exact effect byte before writing it.",
            blocks: FX_BLOCKS,
            items: FX_ITEMS,
            keys: FX_KEYS,
        },
        HelpTarget::PatternTools => HelpTopic {
            title: "PATTERN TOOLS",
            tagline: "Transform the selected block in one action",
            summary: "Fill Down, Reverse, Fade Out, Fade In, Echo, Log Interp, Humanize and Groove operate on the Pattern block selection. Adjust parameters, preview the bounds, then apply (undoable).",
            blocks: TOOLS_BLOCKS,
            items: TOOLS_ITEMS,
            keys: TOOLS_KEYS,
        },
        HelpTarget::SoundLab => HelpTopic {
            title: "SOUND LAB",
            tagline: "Design or edit instrument sources non-destructively",
            summary: LAB_SUMMARY,
            blocks: LAB_BLOCKS,
            items: LAB_ITEMS,
            keys: LAB_KEYS,
        },
        HelpTarget::WavExport => HelpTopic {
            title: "EXPORTING WAV",
            tagline: "Background mixdown with progress and safe cancel",
            summary: "The song is rendered on a worker thread with the mixer state captured when export starts. Progress, extended-loop mode and safe cancellation are shown while the UI stays responsive.",
            blocks: WAV_BLOCKS,
            items: WAV_ITEMS,
            keys: WAV_KEYS,
        },
        HelpTarget::LanePicker => HelpTopic {
            title: "LANE SOURCE PICKER",
            tagline: "Choose what plays in one Arranger cell",
            summary: LANE_SUMMARY,
            blocks: LANE_BLOCKS,
            items: LANE_ITEMS,
            keys: LANE_KEYS,
        },
        HelpTarget::ImportNotes => HelpTopic {
            title: "IMPORT NOTES",
            tagline: "What changed during S3M/IT/SID import",
            summary: IMPORT_NOTES_SUMMARY,
            blocks: IMPORT_NOTES_BLOCKS,
            items: IMPORT_NOTES_ITEMS,
            keys: IMPORT_NOTES_KEYS,
        },
        HelpTarget::SongList => HelpTopic {
            title: "SONG / SONGS IN FOLDER",
            tagline: "Song actions and folder picker",
            summary: SONG_LIST_SUMMARY,
            blocks: SONG_LIST_BLOCKS,
            items: SONG_LIST_ITEMS,
            keys: SONG_LIST_KEYS,
        },
        HelpTarget::SongInfo => HelpTopic {
            title: "SONG INFO",
            tagline: "Inspect metadata and song statistics",
            summary: "Read song identity and format details, engine/timing, structure, content and length; step through songs in the same folder; rename the module or edit the author/tracker field.",
            blocks: INFO_BLOCKS,
            items: INFO_ITEMS,
            keys: INFO_KEYS,
        },
        HelpTarget::AudioMonitor => HelpTopic {
            title: "AUDIO MONITOR & LIMITER",
            tagline: "Watch DSP load, peaks, clipping and protection",
            summary: "Live diagnostics for the audio engine: engine DSP load, pre-limiter peak, limiter gain reduction, limiter hits and hard-clip counters, plus controls to prevent clipping and the output device picker.",
            blocks: AUDIO_BLOCKS,
            items: AUDIO_ITEMS,
            keys: AUDIO_KEYS,
        },
        HelpTarget::AudioDevices => HelpTopic {
            title: "AUDIO OUTPUT DEVICE",
            tagline: "Choose where LoomTrak Studio plays",
            summary: "Pick the audio output device. Switching keeps playback running, a device that disappears is rebuilt automatically, and the choice is remembered for the next start.",
            blocks: AUDIO_DEVICES_BLOCKS,
            items: AUDIO_DEVICES_ITEMS,
            keys: AUDIO_DEVICES_KEYS,
        },
        HelpTarget::AudioRecord => HelpTopic {
            title: "RECORD AUDIO",
            tagline: "Capture mic, line-in or wave into a sample",
            summary: "Choose an audio input, watch the live L/R meters and record straight into a new instrument or as a new sample on the current instrument. Stereo inputs stay stereo and the capture rate is folded into relative note/finetune.",
            blocks: RECORD_BLOCKS,
            items: RECORD_ITEMS,
            keys: RECORD_KEYS,
        },
        HelpTarget::SampleRender => HelpTopic {
            title: "RENDER TO SAMPLE",
            tagline: "Bounce a pattern, channel or song into a sample",
            summary: "Offline-render the current pattern, one soloed channel, or the whole song through the live mixer at stereo 44.1 kHz. The result becomes a new instrument or an extra sample, optionally normalized, with a 2:00 cap for songs.",
            blocks: RENDER_BLOCKS,
            items: RENDER_ITEMS,
            keys: RENDER_KEYS,
        },
        HelpTarget::SampleSlice => HelpTopic {
            title: "SLICE SAMPLE",
            tagline: "Cut a sample into an instrument group or GRID",
            summary: "Preview and adjust slice markers on the waveform, then slice by transient, beat grid, equal parts or manual markers. Output to one merged instrument, or one instrument per slice in a sidebar group with an optional ready-to-use GRID.",
            blocks: SLICE_BLOCKS,
            items: SLICE_ITEMS,
            keys: SLICE_KEYS,
        },
        HelpTarget::MidiExport => HelpTopic {
            title: "EXPORT MIDI",
            tagline: "Write song, pattern or selection as SMF",
            summary: "Choose Song, Pattern or Selection and optionally Current Channel Only, then pick a .mid destination. Arrangement lanes are flattened for Song scope; Selection compacts the selected rows and channels to start at row 0.",
            blocks: MIDI_BLOCKS,
            items: MIDI_ITEMS,
            keys: MIDI_KEYS,
        },
        HelpTarget::MixAnalysis => HelpTopic {
            title: "MIX ANALYSIS",
            tagline: "Measure loudness, spectrum, masking and stems",
            summary: "Read-only offline analysis with MIX, SPECTRUM, MASKING, CLIPPING, STEMS and ARRANGE tabs. Each report computes through the real engine using the current mixer and limiter state and includes actionable feedback.",
            blocks: ANALYSIS_BLOCKS,
            items: ANALYSIS_ITEMS,
            keys: ANALYSIS_KEYS,
        },
        HelpTarget::MasterFx => HelpTopic {
            title: "MASTER FX RACK",
            tagline: "Stereo Drive/Crush, Ping-Pong Delay & Reverb",
            summary: "Master bus effects processed before the limiter so playback and WAV export match. Left/Right selects a knob, L arms MIDI learn for it, U clears the mapping. Stored in .ltstudio (MFX1).",
            blocks: MASTER_FX_BLOCKS,
            items: MASTER_FX_ITEMS,
            keys: MASTER_FX_KEYS,
        },
        HelpTarget::Routing => HelpTopic {
            title: "ROUTING & AUTOMATION",
            tagline: "Sends, sidechain, envelopes and macros",
            summary: "Route channels to shared Delay/Reverb buses, per-channel low-pass filters, sidechain ducking, song-row volume/pan/filter/PWM automation and 8 macros. Undoable; saved in .ltstudio (MIXR).",
            blocks: ROUTING_BLOCKS,
            items: ROUTING_ITEMS,
            keys: ROUTING_KEYS,
        },
        HelpTarget::Confirm => HelpTopic {
            title: "CONFIRM ACTION",
            tagline: "Approve or cancel a consequential action",
            summary: "A confirmation question appears before discarding changes, overwriting files, deleting samples, replacing the Starter Kit instruments or choosing how to import multiple dropped audio files (grouped or separately). `?` or F1 explains this dialog.",
            blocks: CONFIRM_BLOCKS,
            items: CONFIRM_ITEMS,
            keys: CONFIRM_KEYS,
        },
        HelpTarget::Prompt => HelpTopic {
            title: "TEXT PROMPT",
            tagline: "Rename a module, instrument, sample or author",
            summary: "Type a new string within the shown character limit. The dialog remembers the original value if you cancel with Esc or Cancel.",
            blocks: PROMPT_BLOCKS,
            items: PROMPT_ITEMS,
            keys: PROMPT_KEYS,
        },
        HelpTarget::Message => HelpTopic {
            title: "MESSAGE",
            tagline: "Information, export summary or error details",
            summary: "Displays info, save/export details, conversion warnings or an error. Read the lines, then close with OK (Enter, Space or Esc).",
            blocks: MESSAGE_BLOCKS,
            items: MESSAGE_ITEMS,
            keys: MESSAGE_KEYS,
        },
    }
}

/// Hand-written deeper help pages for the selected topics. Topics without an
/// entry fall back to a generated detail page with the legend text, screen
/// summary, shortcuts and related entries.
pub fn details(target: HelpTarget) -> &'static [HelpDetail] {
    match target {
        HelpTarget::Pattern => PATTERN_DETAILS,
        HelpTarget::Instrument => INSTRUMENT_DETAILS,
        HelpTarget::Sample => SAMPLE_DETAILS,
        HelpTarget::Orders => ORDERS_DETAILS,
        HelpTarget::Arranger => ARRANGER_DETAILS,
        HelpTarget::Jam => JAM_DETAILS,
        HelpTarget::Grid => GRID_DETAILS,
        HelpTarget::HelpScreen => HELP_SCREEN_DETAILS,
        HelpTarget::Tutorial => TUTORIAL_DETAILS,
        HelpTarget::Visualizer => VIS_DETAILS,
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::app::wrap_text;

    const MODAL_H: i32 = 500;

    #[test]
    fn every_help_topic_is_complete_and_balanced() {
        for &target in HelpTarget::ALL {
            let t = topic(target);
            assert!(!t.title.is_empty(), "empty title for {target:?}");
            assert!(!t.tagline.is_empty(), "empty tagline for {target:?}");
            assert!(!t.summary.is_empty(), "empty summary for {target:?}");
            assert!(!t.items.is_empty(), "no items for {target:?}");
            assert!(!t.keys.is_empty(), "no keys for {target:?}");
            assert_eq!(
                t.blocks.len(),
                t.items.len(),
                "map pins/items mismatch for {target:?}"
            );
            assert!(
                t.blocks.len() <= 10,
                "too many legend items for {target:?}: {}",
                t.blocks.len()
            );
            for block in t.blocks {
                assert!(
                    block.x >= 0.0
                        && block.y >= 0.0
                        && block.w > 0.0
                        && block.h > 0.0
                        && block.x + block.w <= 1.001
                        && block.y + block.h <= 1.001,
                    "map block out of bounds in {target:?}: {}",
                    block.label
                );
            }
        }
    }

    #[test]
    fn every_help_topic_fits_its_columns() {
        // Mirror draw()'s layout estimate to catch text overflow in tests.
        for &target in HelpTarget::ALL {
            let t = topic(target);
            let summary_lines = wrap_text(t.summary, 60).len().min(3) as i32;
            let mut cy = 12 + summary_lines * 10 + 4 + 8;
            for item in t.items {
                let lines = wrap_text(item.text, 58).len() as i32;
                cy += 12 + lines * 10 + 5;
            }
            assert!(
                cy <= MODAL_H - 34 - 6 - 24,
                "help legend too tall for {target:?}: {cy} > {}",
                MODAL_H - 34 - 6 - 24
            );
            for key in t.keys {
                assert!(
                    key.keys.chars().count() <= 15,
                    "shortcut key too long for {target:?}: {}",
                    key.keys
                );
                assert!(
                    key.desc.chars().count() <= 31,
                    "shortcut description too long for {target:?}: {}",
                    key.desc
                );
            }
            assert!(t.keys.len() <= 9, "too many shortcuts for {target:?}");
        }
    }

    #[test]
    fn topic_cycle_visits_screens_and_dialog_topic() {
        let mut state = ContextHelpState::new(HelpTarget::Pattern);
        assert_eq!(state.target, HelpTarget::Pattern);
        state.step(1);
        assert_eq!(state.target, HelpTarget::Instrument);
        state.step(-1);
        assert_eq!(state.target, HelpTarget::Pattern);

        let mut over_dialog = ContextHelpState::new(HelpTarget::SoundLab);
        assert!(over_dialog.dialog_topic == Some(HelpTarget::SoundLab));
        assert_eq!(over_dialog.position(), HelpTarget::SCREEN_TOPICS.len());
        over_dialog.step(1);
        assert_eq!(over_dialog.target, HelpTarget::Pattern);
        over_dialog.step(-1);
        assert_eq!(over_dialog.target, HelpTarget::SoundLab);
    }

    #[test]
    fn help_details_match_items_and_fit_the_article_column() {
        for &target in HelpTarget::ALL {
            let ds = details(target);
            if ds.is_empty() {
                continue;
            }
            let t = topic(target);
            assert_eq!(
                ds.len(),
                t.items.len(),
                "detail/item mismatch for {target:?}"
            );
            for (idx, (det, item)) in ds.iter().zip(t.items.iter()).enumerate() {
                assert!(
                    !det.body.is_empty(),
                    "empty detail body for {target:?} item {idx}"
                );
                assert!(
                    !det.steps.is_empty(),
                    "no detail steps for {target:?} item {idx}"
                );
                assert!(
                    !det.tip.is_empty(),
                    "no detail tip for {target:?} item {idx}"
                );
                assert!(
                    !det.body.contains("**") && !det.body.contains('`'),
                    "markdown leaked into detail body for {target:?} item {idx}"
                );
                assert!(
                    !det.tip.contains("**") && !det.tip.contains('`'),
                    "markdown leaked into detail tip for {target:?} item {idx}"
                );
                // Rough column-fit estimate mirroring draw_detail().
                let lw = 584;
                let max_chars = (lw / 8) as usize - 2;
                let title_h = if item.title.chars().count() <= 34 {
                    22
                } else {
                    12
                };
                let mut used = 24 + 14 + title_h + 8;
                used += wrap_text(item.text, max_chars).len() as i32 * 10 + 5;
                used += 12;
                used += wrap_text(det.body, max_chars).len() as i32 * 10 + 6;
                used += 12;
                for step in det.steps {
                    used += wrap_text(step, max_chars - 3).len() as i32 * 10 + 2;
                }
                used += 4 + 12;
                used += wrap_text(det.tip, max_chars).len() as i32 * 10;
                let limit = MODAL_H - 34 - 6;
                assert!(
                    used <= limit,
                    "detail article overflows for {target:?} item {idx}: {used} > {limit}"
                );
            }
        }
    }

    #[test]
    fn map_pins_align_with_their_numbered_guide_items() {
        // Every map pin must open the guide item for the same region; clicking
        // a pin labelled STATUS BAR must not open e.g. Paint/note/FX.
        const PAIRS: &[(&str, &str)] = &[
            ("top bar", "top bar"),
            ("sidebar", "sidebar"),
            ("status bar", "status bar"),
            ("scale", "scale lock"),
            ("channel bar", "channel bar"),
            ("arranger actions", "arranger actions"),
            ("grid controls", "grid controls"),
            ("16-step column grid", "column grid"),
            ("sample map", "sample map"),
            ("envelope graph", "envelope graph"),
            ("clip grid", "clip grid"),
            ("channel scopes", "channel scopes"),
            ("spectrum", "spectrum"),
            ("stereo", "stereo"),
            ("order list", "order list"),
        ];
        for &target in HelpTarget::ALL {
            let t = topic(target);
            for (block, item) in t.blocks.iter().zip(t.items.iter()) {
                let label = block.label.to_ascii_lowercase();
                let title = item.title.to_ascii_lowercase();
                for &(pin_word, item_word) in PAIRS {
                    if label.contains(pin_word) {
                        assert!(
                            title.contains(item_word),
                            "map pin '{}' maps to unrelated guide item '{}' in {target:?}",
                            block.label,
                            item.title
                        );
                    }
                }
            }
        }
        let grid = topic(HelpTarget::Grid);
        assert_eq!(grid.items[3].title, "Sidebar");
        assert_eq!(grid.items[4].title, "Status bar");
        assert!(details(HelpTarget::Grid)[4]
            .body
            .to_ascii_lowercase()
            .contains("status bar"));

        let jam = topic(HelpTarget::Jam);
        assert_eq!(jam.blocks.len(), jam.items.len());
        assert_eq!(jam.items[2].title, "Jam panel");
        assert_eq!(jam.items[3].title, "Scale lock");
        assert_eq!(jam.items[4].title, "Sidebar");
        assert_eq!(jam.items[5].title, "Status bar");
    }

    #[test]
    fn detail_state_navigates_items_and_returns_to_overview() {
        let mut state = ContextHelpState::new(HelpTarget::Arranger);
        assert_eq!(state.origin_topic, HelpTarget::Arranger);
        assert!(!state.back());
        assert!(!state.step_item(1));
        assert!(state.open_item(1));
        assert_eq!(state.detail_item, Some(1));
        assert_eq!(state.nav_label(), "DETAIL 02/06");
        assert!(state.step_item(1));
        assert_eq!(state.detail_item, Some(2));
        assert!(state.step_item(-3));
        assert_eq!(state.detail_item, Some(5));
        assert!(state.step_item(1));
        assert_eq!(state.detail_item, Some(0));
        state.step(1);
        assert_eq!(state.target, HelpTarget::Jam);
        assert_eq!(state.detail_item, None);
        assert!(state.open_item(0));
        assert!(state.back());
        assert_eq!(state.detail_item, None);

        // A dialog-origin switch returns to the underlying tab topic.
        let mut over_dialog = ContextHelpState::new(HelpTarget::LanePicker);
        over_dialog.origin_topic = HelpTarget::Arranger;
        over_dialog.open_item(0);
        over_dialog.jump_to_origin();
        assert_eq!(over_dialog.target, HelpTarget::Arranger);
        assert_eq!(over_dialog.detail_item, None);
        assert_eq!(over_dialog.dialog_topic, Some(HelpTarget::LanePicker));
    }
}
