//! Application state, editing operations, file workflows and action dispatch.
//!
//! `App` holds shared services and cross-screen state; per-screen interaction
//! state and the handlers for that screen's actions live in `screens`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::audiofile;
use crate::demo::build_demo_song;
use crate::engine::{
    Engine, PlayMode, DEFAULT_CHANNEL_PAN, DEFAULT_CHANNEL_VOLUME, DEFAULT_CHANNEL_WIDTH,
    DEFAULT_MASTER_VOLUME, MAX_CHANNEL_VOLUME, MAX_CHANNEL_WIDTH, MAX_MASTER_VOLUME,
};
use crate::model::*;
use crate::starter;
use crate::synth;
use crate::wavexport::{self, WavExportHandle, WavExportOutcome};

use super::context_help::{ContextHelpState, HelpTarget};
use super::fx_assist::{self, FxAssistState};
use super::layout::*;
use super::pattern_tools::{ParamKind, PatternToolsState, ToolKind};
use super::sound_lab::SoundLabState;
use super::theme::Theme;
use super::tutorial;
use super::visualizer::VisState;

mod actions;
mod ai_assist_ops;
mod analysis_ops;
pub use ai_assist_ops::{
    ai_chat_lines, AiAssistState, AiChatEntry, AiField, AiPendingWrite, AiTab, AiWorkerEvent,
    AI_CHAT_LOG_H, AI_FIELD_MAX_VIS, AI_LOG_VISIBLE, AI_MODAL_H, AI_MODAL_W, AI_PROMPT_MAX_VIS,
    AI_PROVIDER_PRESETS, AI_STARTER_PROMPTS,
};
pub(crate) use analysis_ops::MIX_ANALYSIS_TABS;
mod arranger;
mod autosave;
mod background;
mod editing;
mod export_studio;
pub use export_studio::{
    sanitize_export_prefix, ExportDescription, ExportMode, ExportPreset, ExportProgressSnapshot,
    ExportRange, ExportRunSummary, ExportSfxSource, ExportStemMode, ExportStudioJobHandle,
    ExportStudioState,
};
mod files;
mod fx_assist_ops;
pub(crate) mod grid_ops;
mod groups;
mod instrument_groups;
mod layers;
mod master_fx_ops;
mod mixer_ops;
mod pattern_tools_ops;
mod playback;
mod record_render;
mod routing_ops;
mod sample_view;
mod samples;
mod screens;
mod slice;
pub use slice::SLICE_GRID_DIVS;
mod scale_editor;
mod welcome;
pub use welcome::{UpdateEvent, UpdateStatus, MAX_RECENT_PROJECTS, PROJECT_TEMPLATES};
mod sound_lab_ops;
mod undo;
pub use screens::{
    ArrangerState, GridState, HelpState, InstrumentState, JamState, PatternState, SampleEditorState,
};

mod types;
pub use types::*;
pub(crate) use types::{clear_scoped_cell, merge_scoped_cell, scope_has_content};

pub struct App {
    pub engine: Arc<Mutex<Engine>>,
    pub screen: Screen,
    pub dialog: Option<Dialog>,
    pub hotspots: Vec<Hotspot>,
    pub quit: bool,
    /// Set while a close-save flow is waiting on the Save/Overwrite dialog.
    pub pending_quit_after_save: bool,
    /// Ctrl modifier sampled for the current mouse event (multi-select clicks).
    pub mouse_ctrl: bool,
    /// True when the most recent click focused the sidebar INSTRUMENTS list.
    pub instrument_list_focus: bool,
    /// Colour palette preset remapped over the rendered frame.
    pub theme: Theme,
    /// When set, theme changes are saved to this per-user preference file.
    pub theme_config_path: Option<PathBuf>,
    /// Per-user settings file (audio device, window size, last folder...).
    pub settings_path: Option<PathBuf>,
    /// Remembered recording input device (`None` = system default).
    pub input_audio_device: Option<String>,
    /// Top-bar theme dropdown state.
    pub theme_menu_open: bool,
    pub theme_menu_hover: Option<usize>,

    // Pattern editor
    pub pattern: PatternState,
    /// Active channel cursor (shared by Pattern, Arranger, Sample and mixer).
    pub cursor_channel: usize,
    pub scroll_channel: usize,
    /// Remember the last Sound Lab preset selection.
    pub last_sound_lab_preset: usize,
    /// Arm live recording of MIDI/computer-keyboard notes during playback.
    pub live_record: bool,
    pub octave: u8,
    pub selected_order: usize,
    pub order_scroll: usize,
    pub deck_order_scroll: usize,
    /// First channel shown in the deck ORDER lane matrix (horizontal scroll).
    pub deck_ch_scroll: usize,
    /// Independent viewport offset for the persistent sidebar Instruments list.
    pub side_instr_scroll: usize,
    /// Selected channel-group header in the Pattern editor, if any.
    pub selected_group: Option<usize>,
    /// Selected instrument-group header in the INSTRUMENTS sidebar, if any.
    pub selected_instrument_group: Option<usize>,
    /// Sidebar instrument range selection as (anchor, end) 0-based slots.
    pub instrument_sel: Option<(usize, usize)>,
    /// Non-contiguous cherry-picked sidebar instruments (Ctrl+click), sorted
    /// 0-based slots. Contiguous selections live in `instrument_sel`.
    pub instrument_multi: Vec<usize>,
    /// Active drag-and-drop of an instrument row in the sidebar list.
    pub instrument_drag: Option<InstrumentDrag>,
    // Live Jam
    pub jam: JamState,
    /// Unified scale popup dropdown state (shared by Pattern, Jam, Song, Grid).
    pub scale_menu_anchor: Option<ScaleMenuAnchor>,
    pub jam_scale_menu_open: bool,
    pub jam_scale_menu_hover: Option<usize>,
    pub scale_menu_scroll: usize,
    pub selected_instrument: u16,
    pub selected_sample: usize,
    pub inst_list_scroll: usize,
    // GRID screen
    pub grid: GridState,
    /// First channel shown in the sidebar mixer panel (page of 10).
    pub ch_page: usize,
    /// Sidebar mixer strip mode: volume, pan/balance, or stereo width.
    pub mixer_mode: MixerMode,

    // Instrument editor
    pub instrument: InstrumentState,

    // Sample editor
    pub sample: SampleEditorState,
    pub drag: DragState,

    // Sidebar mixer fader drag (master or a channel), scrollbars and channel bar
    pub mixer_drag: Option<MixerTarget>,
    pub scroll_drag: Option<ScrollDrag>,
    pub pat_ch_drag: Option<i32>,
    /// Active horizontal thumb drag in the deck ORDER lane matrix.
    pub deck_ch_drag: Option<i32>,
    pub fx_assist_last_def: Option<usize>,
    pub fx_drag: Option<usize>,
    /// Active vertical drag on a Loom3 rotary knob: `(control_idx, start_y, start_val)`.
    pub acid_knob_drag: Option<(usize, i32, i32)>,
    /// Active vertical drag on a Master FX Rack knob: `(knob_idx, start_y, start_val, undo_before)`.
    pub master_fx_knob_drag: Option<(usize, i32, i32, Option<Module>)>,
    /// Slice sensitivity knob drag: `(start_y, start_sensitivity)`.
    pub slice_sensitivity_drag: Option<(i32, f32)>,
    /// Active Slice dialog slice audition (single slice or full sequence).
    pub slice_preview: Option<SlicePreviewState>,
    /// Active vertical drag on a Routing CHANNELS knob:
    /// `(channel, field, start_y, start_value, undo_before)`.
    pub routing_knob_drag: Option<(usize, usize, i32, i32, Module)>,
    /// Currently selected Master FX knob (Left/Right, click, scroll) for MIDI learn.
    pub master_fx_selected: usize,
    /// Armed MIDI-learn target, captured by the next incoming CC.
    pub midi_learn: Option<MidiTarget>,
    /// FX Assist audition: auto-preview on changes, active loop state and the
    /// auto-stop deadline for short previews.
    pub fx_assist_auto_preview: bool,
    pub fx_assist_preview_active: bool,
    pub fx_assist_preview_loop: bool,
    pub fx_assist_preview_deadline: Option<Instant>,

    // Background WAV export job (while Dialog::WavExport is open)
    pub wav_export: Option<WavExportHandle>,
    /// Background Export Studio job (non-blocking, cancellable, live progress).
    pub export_studio_job: Option<ExportStudioJobHandle>,
    /// Last MIDI export options chosen in the scope dialog.
    pub midi_export: MidiExportState,

    // Song Arranger viewport (channels reuse the shared scroll_channel)
    pub arranger: ArrangerState,
    // Contextual help overlay and guided tutorial state
    pub help: HelpState,

    // Undo / redo (global module history; pattern edits use cheap snapshots)
    pub undo: Vec<UndoEntry>,
    pub redo: Vec<UndoEntry>,
    /// One module snapshot per envelope/sample-loop mouse drag.
    pub drag_undo_pushed: bool,

    // Input state
    pub mouse_prev_down: bool,
    pub mouse_prev_right_down: bool,
    /// Set by Action::RescanMidi; the UI loop owns the MIDI handles.
    pub midi_rescan_requested: bool,
    pub preview_active: bool,
    pub sample_preview_active: bool,
    /// Sample-preview playhead shown while paused; LMB on the preview
    /// waveform moves it, Space toggles play/pause from it.
    pub preview_cursor: Option<PreviewCursor>,
    /// True while the left button is dragging the preview playhead.
    pub preview_scrub_active: bool,
    /// Pattern-cell click audition currently sounding through the engine.
    pub pattern_preview_active: bool,
    pub preview_note: Option<u8>,
    /// True when the active engine preview was started by a MIDI note-on, so
    /// release always clears it even if another UI flag changed meanwhile.
    pub midi_preview_owned: bool,

    // MIDI keyboard input state
    pub midi_keys_down: Vec<u8>,
    pub midi_sustained: Vec<u8>,
    pub midi_sustain: bool,
    pub midi_active_note: Option<u8>,
    /// Notes recorded live and still held (for note-off insertion on release).
    pub live_recorded: Vec<LiveRecordedNote>,

    // Novation Launchkey Mini integration state
    pub launchkey_connected: bool,
    pub launchkey_shift: bool,
    /// Last pad layout reported by the Launchkey (1 Drum, 2 Session, ...).
    pub launchkey_pad_mode: u8,
    /// Stop/Solo/Mute pad-row mode: 0 Clips, 1 Stop, 2 Solo, 3 Mute.
    pub launchkey_ssm_mode: u8,
    pub launchkey_knob_last: [u8; 8],
    /// Last pad LED color sent per physical pad slot (0..16) and pad mode.
    pub launchkey_led_cache: [u8; 16],
    pub launchkey_led_mode: u8,

    // Status / environment
    pub status: Option<(String, Instant)>,
    pub last_dir: PathBuf,
    pub audio_ok: bool,
    pub audio_label: String,
    /// Owns the output stream; polled every frame to notice a lost device.
    pub audio: crate::audio::Audio,
    /// Input stream owned by the audio record dialog while it is open.
    pub recorder: Option<crate::recorder::Recorder>,
    pub recorder_open: Option<RecorderOpenPending>,
    pub recorder_list: Option<RecorderListPending>,
    pub recorder_default_failed: bool,
    /// Signed extra shift applied to live-recorded MIDI notes in
    /// milliseconds: positive moves them earlier, negative later. The
    /// output latency is compensated on top of it.
    pub midi_record_offset_ms: i32,
    /// Audio files dropped together with a song; imported once it has loaded.
    pub pending_drop_audio: Option<Vec<PathBuf>>,
    /// File-browser bookmarks (persisted in the settings file).
    pub bookmarks: Vec<PathBuf>,
    /// Decode module loads and audio imports on worker threads (interactive
    /// runs). Off in tests and headless runs, where results are synchronous.
    pub async_io: bool,
    pending_load: Option<PendingModuleLoad>,
    pending_audio_import: Option<PendingAudioImport>,
    /// Autosave of unsaved work for crash recovery (`None` in screenshots
    /// and tests until one is set).
    pub autosave_path: Option<PathBuf>,
    /// Orphaned autosave file discovered at startup (may be a legacy
    /// `autosave.ltstudio` or a crashed `autosave-<pid>.ltstudio`).
    pub autosave_recovery_path: Option<PathBuf>,
    /// Welcome dialog & update checker state.
    pub show_welcome: bool,
    pub check_updates_enabled: bool,
    pub last_update_check: Option<u64>,
    pub last_update_tag: Option<String>,
    pub recent_projects: Vec<PathBuf>,
    pub update_status: UpdateStatus,
    update_rx: Option<std::sync::mpsc::Receiver<UpdateEvent>>,
    /// Live MCP loopback bridge handle (interactive sessions only).
    pub mcp_bridge: Option<crate::mcp_bridge::McpBridgeHandle>,
    /// Live MCP requests queued behind the single worker-thread tool job.
    mcp_pending: std::collections::VecDeque<crate::mcp_bridge::LiveMcpRequest>,
    mcp_inflight: Option<ai_assist_ops::McpInFlight>,
    /// In-app AI Assist panel state & worker channel.
    pub ai_state: AiAssistState,
    ai_rx: Option<std::sync::mpsc::Receiver<AiWorkerEvent>>,
    /// Edit serial of the module as last successfully autosaved; module edits bump it.
    autosave_serial: u64,
    /// Edit serial of the in-flight background autosave, committed only on `Ok(())`.
    autosave_pending_serial: Option<u64>,
    autosave_due: Instant,
    autosave_write: Option<std::thread::JoinHandle<Result<(), String>>>,
    autosave_clear_when_done: bool,

    /// Spectrum analyzer / correlation state for the VIS screen and deck.
    pub vis: VisState,
    /// State for the unified EXPORT Studio screen.
    pub export_studio: ExportStudioState,
    /// Deck master view shows the spectrum instead of the waveform.
    pub deck_spectrum: bool,

    /// Position of the loaded song among supported modules in its folder
    /// (0-based index, total count) for prev/next folder navigation.
    pub song_folder_nav: Option<(usize, usize)>,
    /// File most recently targeted by folder navigation (Ctrl+PgUp/PgDn).
    /// Stays set when that file fails to load so the next step moves on from
    /// it instead of retrying the same unreadable song forever.
    pub folder_nav_anchor: Option<PathBuf>,
    /// Legacy source file (XM/MOD/S3M/IT/SID) the current native project was
    /// converted from on load. Session-only: drives folder navigation, format
    /// info and the suggested `<stem>.ltstudio` first-save name.
    pub imported_from: Option<PathBuf>,

    /// Start time of the top-bar title marquee animation (reset when a new
    /// module is loaded so long titles start scrolling from the beginning).
    pub title_scroll_epoch: Instant,
    /// When true, present the 960x540 framebuffer using crisp nearest-neighbor
    /// integer scaling inside themed letterbox borders instead of stretching.
    pub integer_scale: bool,
    /// When true, suppress non-essential decorative animations (e.g. scrolling
    /// song-title marquee).
    pub reduced_motion: bool,
    /// Set by the GPU host when `egui::Event::Text` supplies layout-aware
    /// Unicode text characters for dialogs.
    pub text_callback_active: bool,
    /// Currently held repeatable text-editing key in the AI Assist dialog
    /// (Backspace/Delete/Left/Right) and when it should fire next.
    pub(in crate::ui) key_repeat_key: Option<crate::ui::key::Key>,
    pub(in crate::ui) key_repeat_next: Option<Instant>,
    /// Short contextual hint for the hotspot currently under the mouse cursor,
    /// displayed in the status bar when no fresh status message is showing.
    pub hover_hint: Option<String>,
    /// Action of the hotspot currently under the mouse cursor (for hover visuals).
    pub hover_action: Option<Action>,

    /// Last order-row click (order index, timestamp) for double-click jumps.
    last_order_click: Option<(usize, Instant)>,
    pub(in crate::ui) last_pattern_list_click: Option<(usize, Instant)>,

    /// Last instrument-group header click (group index, timestamp) for
    /// double-click renaming directly from the sidebar INSTRUMENTS list.
    pub(crate) last_instrument_group_click: Option<(usize, Instant)>,

    /// Last sidebar instrument-row click (slot index, timestamp) for
    /// double-click renaming directly from the INSTRUMENTS list.
    pub(crate) last_instrument_click: Option<(usize, Instant)>,
    /// Last F3 layer-row click for double-click-to-edit detection.
    pub(super) last_layer_click: Option<(usize, Instant)>,

    /// Lossy conversion notes recorded while importing the loaded S3M/IT/SID
    /// module (readable from Song Info -> NOTES).
    pub import_notes: Vec<String>,
}

impl App {
    pub fn new(
        engine: Arc<Mutex<Engine>>,
        audio_ok: bool,
        audio_label: String,
        module_path: Option<&Path>,
    ) -> Self {
        let last_dir = module_path
            .and_then(|p| p.parent().map(|x| x.to_path_buf()))
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let mut app = App {
            audio: crate::audio::Audio::muted(Arc::clone(&engine)),
            recorder: None,
            recorder_open: None,
            recorder_list: None,
            recorder_default_failed: false,
            engine,
            screen: Screen::Pattern,
            dialog: None,
            hotspots: Vec::new(),
            quit: false,
            pending_quit_after_save: false,
            mouse_ctrl: false,
            instrument_list_focus: false,
            theme: Theme::StudioSlate,
            theme_config_path: None,
            settings_path: None,
            input_audio_device: None,
            theme_menu_open: false,
            theme_menu_hover: None,
            pattern: PatternState::default(),
            cursor_channel: 0,
            scroll_channel: 0,
            last_sound_lab_preset: 0,
            live_record: false,
            octave: 4,
            selected_order: 0,
            order_scroll: 0,
            deck_order_scroll: 0,
            deck_ch_scroll: 0,
            side_instr_scroll: 0,
            selected_group: None,
            selected_instrument_group: None,
            instrument_sel: None,
            instrument_multi: Vec::new(),
            instrument_drag: None,
            jam: JamState::default(),
            scale_menu_anchor: None,
            jam_scale_menu_open: false,
            jam_scale_menu_hover: None,
            scale_menu_scroll: 0,
            selected_instrument: 1,
            selected_sample: 0,
            inst_list_scroll: 0,
            grid: GridState::default(),
            ch_page: 0,
            mixer_mode: MixerMode::Volume,
            instrument: InstrumentState::default(),
            sample: SampleEditorState::default(),
            drag: DragState::None,
            mixer_drag: None,
            scroll_drag: None,
            pat_ch_drag: None,
            deck_ch_drag: None,
            fx_assist_last_def: None,
            fx_drag: None,
            acid_knob_drag: None,
            master_fx_knob_drag: None,
            slice_sensitivity_drag: None,
            slice_preview: None,
            routing_knob_drag: None,
            master_fx_selected: 0,
            midi_learn: None,
            fx_assist_auto_preview: true,
            fx_assist_preview_active: false,
            fx_assist_preview_loop: false,
            fx_assist_preview_deadline: None,
            wav_export: None,
            midi_export: MidiExportState::default(),
            arranger: ArrangerState::default(),
            help: HelpState::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            drag_undo_pushed: false,
            mouse_prev_down: false,
            mouse_prev_right_down: false,
            midi_rescan_requested: false,
            preview_active: false,
            sample_preview_active: false,
            preview_cursor: None,
            preview_scrub_active: false,
            pattern_preview_active: false,
            preview_note: None,
            midi_preview_owned: false,
            midi_keys_down: Vec::new(),
            midi_sustained: Vec::new(),
            midi_sustain: false,
            midi_active_note: None,
            live_recorded: Vec::new(),
            launchkey_connected: false,
            launchkey_shift: false,
            launchkey_pad_mode: 2,
            launchkey_ssm_mode: 0,
            launchkey_knob_last: [0xFF; 8],
            launchkey_led_cache: [0xFF; 16],
            launchkey_led_mode: 0xFF,
            status: None,
            last_dir,
            audio_ok,
            audio_label,
            midi_record_offset_ms: 0,
            pending_drop_audio: None,
            bookmarks: Vec::new(),
            async_io: false,
            pending_load: None,
            pending_audio_import: None,
            autosave_path: None,
            autosave_recovery_path: None,
            show_welcome: true,
            check_updates_enabled: true,
            last_update_check: None,
            last_update_tag: None,
            recent_projects: Vec::new(),
            update_status: UpdateStatus::Idle,
            update_rx: None,
            mcp_bridge: None,
            mcp_pending: std::collections::VecDeque::new(),
            mcp_inflight: None,
            ai_state: AiAssistState::default(),
            ai_rx: None,
            autosave_serial: 0,
            autosave_pending_serial: None,
            autosave_due: Instant::now(),
            autosave_write: None,
            autosave_clear_when_done: false,
            vis: VisState::new(),
            export_studio: ExportStudioState::default(),
            export_studio_job: None,
            deck_spectrum: false,
            song_folder_nav: None,
            folder_nav_anchor: None,
            imported_from: None,
            title_scroll_epoch: Instant::now(),
            integer_scale: false,
            reduced_motion: false,
            text_callback_active: false,
            key_repeat_key: None,
            key_repeat_next: None,
            hover_hint: None,
            hover_action: None,
            last_order_click: None,
            last_pattern_list_click: None,
            last_instrument_group_click: None,
            last_instrument_click: None,
            last_layer_click: None,
            import_notes: Vec::new(),
        };
        app.clamp_all();
        app.refresh_song_folder_nav();
        app
    }

    pub fn lock(&self) -> std::sync::MutexGuard<'_, Engine> {
        self.engine.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), Instant::now()));
    }

    /// Persist welcome/update/recent-project preferences when a settings path is set.
    pub(super) fn persist_settings(&self) {
        let Some(path) = self.settings_path.as_ref() else {
            return;
        };
        let show_welcome = self.show_welcome;
        let check_updates = self.check_updates_enabled;
        let last_check = self.last_update_check;
        let last_tag = self.last_update_tag.clone();
        let recents = self.recent_projects.clone();
        crate::ui::settings::update(path, |s| {
            s.show_welcome = Some(show_welcome);
            s.check_updates = Some(check_updates);
            s.last_update_check = last_check;
            s.last_update_tag = last_tag;
            s.recent_projects = recents;
        });
    }

    pub fn undo_label(&self) -> Option<&'static str> {
        self.undo.last().map(|e| e.label)
    }

    pub fn redo_label(&self) -> Option<&'static str> {
        self.redo.last().map(|e| e.label)
    }

    /// Concise status-bar hint for a UI hotspot under the pointer.
    pub fn hotspot_hint(&self, action: &Action) -> Option<String> {
        let s = match action {
            Action::PlaySong => {
                if self.screen == Screen::Grid {
                    "Play GRID page preview (F5/Space); Shift+Space restarts the page"
                } else if self.screen == Screen::Pattern && self.pattern.sel_loop {
                    "Loop selected pattern block (F5/Space); Shift+Space restarts it"
                } else {
                    "Play song from start (F5); Space toggles, Shift+Space restarts pattern"
                }
            }
            Action::PlayPattern => {
                if self.screen == Screen::Grid {
                    "Play full current pattern incl. GRID (F6)"
                } else {
                    "Loop current pattern from row 0 (F6); Shift+Space restarts it"
                }
            }
            Action::ToggleSelectionLoop => {
                "Toggle Loop? for the selected block (F5/Space loops it)"
            }
            Action::SelectionTranspose(d) if *d > 0 => {
                "Transpose selected notes up: +1 scale step/note (Shift+click = +1 octave)"
            }
            Action::SelectionTranspose(_) => {
                "Transpose selected notes down: -1 scale step/note (Shift+click = -1 octave)"
            }
            Action::GroupSelect(_) => {
                "Select channel group (Shift+click mutes all; Enter fold, R rename, Del ungroup)"
            }
            Action::GroupMute(_) => "Mute or unmute all channels in this group",
            Action::GroupToggle(_) => "Collapse or expand this channel group",
            Action::MixerMode(MixerMode::Volume) => "Mixer strips: channel volume (0-200%)",
            Action::MixerMode(MixerMode::Pan) => {
                "Mixer strips: channel pan/balance (0-255, 128 = center)"
            }
            Action::MixerMode(MixerMode::Width) => {
                "Mixer strips: stereo width (0 = mono, 100 = normal, 200 = wide)"
            }
            Action::MixerVolumeReset(_) => {
                "Reset channel volume / pan / width to default (click value)"
            }
            Action::Stop => "Stop playback (F8); Shift+F8 = Panic / All Notes Off",
            Action::PauseResume => "Pause or resume playback (P)",
            Action::ToggleRecord => "Arm live note recording while playing (Ctrl+R)",
            Action::ToggleLinear => "Toggle linear vs Amiga period pitch mode",
            Action::SongList => "Open song actions & folder song list",
            Action::SongPrev => "Previous song in folder (Ctrl+PgUp)",
            Action::SongNext => "Next song in folder (Ctrl+PgDn)",
            Action::SongInfo => "Song info, duration & import notes (I)",
            Action::ThemeMenu => "Choose colour theme (Ctrl+Shift+T cycles)",
            Action::OpenContextHelp => "Contextual help for this screen (F1)",
            Action::Undo => {
                return Some(match self.undo_label() {
                    Some(lbl) => format!("Undo: {lbl} (Ctrl+Z)"),
                    None => "Nothing to undo (Ctrl+Z)".to_string(),
                });
            }
            Action::Redo => {
                return Some(match self.redo_label() {
                    Some(lbl) => format!("Redo: {lbl} (Ctrl+Y)"),
                    None => "Nothing to redo (Ctrl+Y)".to_string(),
                });
            }
            Action::PatternMenu => "Pick pattern (detached), New, or Delete",
            Action::ToggleEditMode => "Toggle pattern edit mode (Ctrl+Space)",
            Action::TogglePatternWrap => "Toggle cursor wrap to next channel at end",
            Action::CycleCopyScope => "Cycle copy/paste field scope (Ctrl+Shift+F)",
            Action::ToggleChordMode => "Toggle chord entry mode (Ctrl+H)",
            Action::ChordTypeMenu => "Select chord type (Ctrl+Shift+H cycles)",
            Action::OpenPatternTools => "Pattern transform tools (Ctrl+P)",
            Action::OpenSoundLab => "Sound Lab generator / SID editor (Ctrl+Shift+D)",
            Action::InstrumentTab(0) => {
                "Instrument envelope & vibrato (Tab switches VOL/PAN; PgUp/PgDn tabs)"
            }
            Action::InstrumentTab(1) => {
                "Instrument sample map: click cycles layers, drag paints the selected layer"
            }
            Action::OpenSelectedLayerEditor => {
                "Open selected layer editor (audio: Sample editor; generated/SID: Sound Lab)"
            }
            Action::StarterLayerSelect(_) => {
                "Select and preview this Starter Kit sound (Enter/ADD LAYER adds it)"
            }
            Action::StarterLayerPreview => "Replay selected Starter Kit sound preview (Space)",
            Action::StarterLayerAdd(_) => "Add selected sound as a new audio layer (Enter)",
            Action::PreviewScrub => {
                "Preview waveform: click/drag to move playhead; Space plays/pauses"
            }
            Action::OpenMidiExport => "Export MIDI: song, current pattern or selected block",
            Action::MidiExportScope(0) => "MIDI: whole song order list",
            Action::MidiExportScope(1) => "MIDI: current pattern from row 0",
            Action::MidiExportScope(2) => "MIDI: selected pattern block (rows/channels)",
            Action::MidiExportToggleChannel => "MIDI: export only the pattern cursor channel",
            Action::MidiExportConfirm => "Choose MIDI filename and write the .mid file (Enter)",
            Action::MidiExportCancel => "Cancel MIDI export (Esc)",
            Action::OpenMixAnalysis => {
                "Analyze mix, spectrum, masking, clipping, stems & arrangement"
            }
            Action::MixAnalysisTab(idx) => match idx {
                0 => "Mix report: levels, loudness, stereo, clipping & feedback",
                1 => "Spectrum: 10 bands, third-octave bands, peaks",
                2 => "Masking: per-channel stems & pairwise overlap/conflict",
                3 => "Clipping: clip events, limiter hits, bypass overload",
                4 => "Stems: master vs stem sum vs pre-master render",
                _ => "Arrangement: per-order energy, activity & structure",
            },
            Action::MixAnalysisRefresh => "Recompute the current analysis report (R)",
            Action::MixAnalysisClose => "Close the mix analysis report (Esc)",
            Action::OpenRouting => {
                "Channel sends, filter, ducking, send buses, automation & macros"
            }
            Action::RoutingClose => "Close routing (Esc)",
            Action::RoutingTab(_) => "Switch routing tab (1-4 / Tab)",
            Action::RoutingSelectChannel(_) => "Select this channel for routing edits",
            Action::RoutingSelectField(_) => {
                "Select routing knob (Up/Down); drag knob, wheel, or Left/Right adjusts"
            }
            Action::RoutingStepChannel(_, _, _) => "Adjust channel routing value",
            Action::RoutingSelectBus(_) => "Select send bus (Delay A / Reverb B)",
            Action::RoutingSelectBusField(_) => "Select bus parameter (Up/Down)",
            Action::RoutingStepBus(_, _, _) => "Adjust send bus parameter",
            Action::RoutingSelectLane(_) => "Select automation lane",
            Action::RoutingSelectLaneField(_) => "Select lane field (Up/Down)",
            Action::RoutingStepLane(_, _) => "Adjust lane channel/param/point/row/value",
            Action::RoutingNewLane => "Add a new automation lane (N)",
            Action::RoutingDeleteLane => "Delete selected automation lane (X)",
            Action::RoutingAddPoint => "Add automation point at edit row (Ins)",
            Action::RoutingDeletePoint => "Delete selected automation point (Del)",
            Action::RoutingSelectMacro(_) => "Select macro control",
            Action::RoutingStepMacro(_, _, _) => "Adjust macro value, target kind or target index",
            Action::MasterFxSelectKnob(_) => "Select Master FX knob for MIDI learn",
            Action::MasterFxLearnMidi => "Arm MIDI learn for the selected knob (move a CC)",
            Action::MasterFxClearMidi => "Clear MIDI mappings for the selected knob",
            Action::OpenAudioMonitor => "Audio monitor, limiter & DSP load",
            Action::OpenAudioDevices => "Choose the audio output device (D)",
            Action::OpenAudioRecord => {
                "Record mic / line-in / wave into a new sample or instrument"
            }
            Action::RecorderDeviceSelect(_) => "Use this audio input device",
            Action::RecorderRescan => "Look for audio input devices again (R)",
            Action::RecorderSetTarget(true) => "Recording target: create a new instrument",
            Action::RecorderSetTarget(false) => "Recording target: add to the current instrument",
            Action::RecorderToggleSliceAfter => {
                "Open the Slice planner automatically after stopping the take (S)"
            }
            Action::RecorderToggle => "Start or stop recording (Enter/Space)",
            Action::AudioRecordClose => "Close the record dialog (Esc discards the take)",
            Action::OpenSampleRender => {
                "Resample current pattern, one channel or the whole song to a sample"
            }
            Action::SampleRenderScope(0) => "Render the current pattern through the mixer",
            Action::SampleRenderScope(1) => "Render only one channel of the current pattern",
            Action::SampleRenderScope(2) => "Render the whole song (2:00 cap)",
            Action::SampleRenderChannel(_) => "Previous / next channel to render",
            Action::SampleRenderSetTarget(true) => "Rendered sample goes to a new instrument",
            Action::SampleRenderSetTarget(false) => {
                "Rendered sample is added to the current instrument"
            }
            Action::SampleRenderToggleNormalize => "Normalize rendered sample to 0.95 peak",
            Action::SampleRenderConfirm => "Render and add the sample (Enter)",
            Action::SampleRenderCancel => "Cancel rendering (Esc)",
            Action::SampleTrim => "Auto-trim leading and trailing silence",
            Action::SampleTab(0) => "Sample inspector: edit operations",
            Action::SampleTab(1) => "Sample inspector: loop, bit depth and stereo tools",
            Action::SampleTab(2) => "Sample inspector: volume/finetune/pan/relnote/loop fields",
            Action::SampleTab(3) => "Sample inspector: stats, view range and shortcuts",
            Action::SampleZoom(_) => "Zoom waveform in/out (- / + or Shift+Wheel)",
            Action::SampleZoomFit => "Fit the whole sample in the waveform view (0)",
            Action::SampleScroll(_) => "Scroll the zoomed waveform view ([ / ] or Wheel)",
            Action::OpenSampleSlice => {
                "Open Slice: transient, beat-grid, equal or manual slices -> instrument group / GRID"
            }
            Action::SliceMode(0) => "Slice by detected transients",
            Action::SliceMode(1) => "Slice on a beat grid at the song BPM",
            Action::SliceMode(2) => "Slice into equal-length parts",
            Action::SliceMode(3) => "Place slice markers manually on the waveform",
            Action::SliceSensitivityKnob => {
                "Transient sensitivity knob: drag or wheel (1.0 strongest .. 9.0 quiet hits)"
            }
            Action::SlicePreviewToggle => {
                "Play/stop slice preview (Space); click a slice bar cell to audition just that slice"
            }
            Action::SliceMaxSlices(_) => "Maximum number of transient slices (2-16)",
            Action::SliceGridDiv(_) => "Beat-grid step: 1/16, 1/8, 1/4, 1/2 or 1 bar",
            Action::SliceEqualParts(_) => "Number of equal slices (2-16)",
            Action::SliceToggleRegion => "Slice just the waveform selection or the whole sample",
            Action::SliceToggleNormalize => "Normalize every slice to 0.95 peak",
            Action::SliceToggleZeroSnap => "Snap slice boundaries to nearby zero crossings",
            Action::SliceToggleEdgeFade => "Apply short fade-in/out edges to each slice",
            Action::SliceRemove => "Remove the selected slice from the plan (Delete)",
            Action::SliceDestination(0) => "Put all slices in one new instrument as a sample map",
            Action::SliceDestination(1) => {
                "Put every slice in its own instrument inside a sidebar instrument group"
            }
            Action::SliceToggleCreateGrid => {
                "Create a GRID for the slice group and jump straight to it"
            }
            Action::SliceConfirm => "Apply slices (Enter)",
            Action::SliceCancel => "Cancel slicing (Esc)",
            Action::OpenMasterFx => "Open Master FX Rack (Drive/Crush, Delay, Reverb)",
            Action::MasterFxToggle => "Enable or bypass the Master FX bus",
            Action::MasterFxStageToggle(_) => "Toggle this FX stage on or off",
            Action::MasterFxDelaySyncToggle => "Toggle tempo-synced vs free ms delay time",
            Action::MasterFxPreset(_) => "Load this Master FX preset",
            Action::AudioDeviceSelect(_) => "Use this audio output device",
            Action::AudioDeviceRescan => "Look for audio devices again (R)",
            Action::AudioDevicesClose => "Close the device picker (Esc)",
            Action::AudioRecordOffset(_) => "MIDI record offset (- / +, 0 resets)",
            Action::AudioRecordOffsetReset => "Reset the MIDI record offset (0)",
            Action::AudioSetBuffer(_) => "Set audio buffer size (AUTO/512/1024/2048/4096)",
            Action::GridColumnAdd => "Append a channel column to GRID (Ins)",
            Action::GridColumnRemove => {
                "Remove last GRID column (- LAST); Ctrl+Del removes selected"
            }
            Action::GridNotePickerOpen => "Pick paint note & scale/key",
            Action::GridFxOpen => "Open FX Assist for selected GRID step",
            Action::GridColumnRoot => "Latch root-note editing for selected column",
            Action::GridPaintVelocityStep(_) => {
                "Adjust selected GRID step velocity (empty step: paint velocity for new steps)"
            }
            Action::GridStep(_, _) => {
                "Click/drag paints; double-click clears; Del clears step/selection"
            }
            Action::GridStepPage(_, _, _) => {
                "Click/drag edits this page's step; click another page column to switch pages"
            }
            Action::GridPageSelect(_) => "Select and preview just this GRID page (click again still loops it)",
            Action::GridPaletteOff => {
                "Select OFF key-off: click/drag steps to stop sustained SID notes"
            }
            Action::GridSetupOpen => "Add another GRID from recording, group, kit or acid",
            Action::GridOpenAt(_) => "Click to open this channel in GRID editor (F4)",
            Action::GridCreateSidKit(_) => {
                "Create this ChipTune/SID kit: live SID instruments, Group + 16-step GRID"
            }
            Action::GridSidCustom => "Pick SID presets to build a custom Group + GRID (C)",
            Action::GridSidToggle(_) => "Click to mark/unmark and audition this SID preset",
            Action::GridSidClear => "Clear all marked SID presets (C)",
            Action::GridSidDefault => "Restore the default CHIP CLASSIC SID presets (D)",
            Action::GridSidConfirm => "Build Group + GRID from the marked SID presets (Enter)",
            Action::GridSidCancel => "Close without creating a SID kit (Esc)",
            Action::GridCreateLoom3Acid => "Create a Loom3 Classic bassline + 16-step acid GRID (A)",
            Action::GridCreateLoom3Preset(_) => {
                "Create a 1-channel LOOM3 acid GRID from this featured preset"
            }
            Action::GridLoom3PresetPicker => {
                "Pick any built-in or custom LOOM3 preset to create a 1ch acid GRID (L)"
            }
            Action::GridRecordAudio => {
                "Record audio, slice the take, and build an Instrument Group + GRID (R)"
            }
            Action::GridSliceSelected => {
                "Slice the selected audio sample and build a new Instrument Group + GRID (S)"
            }
            Action::GridToggleAcidView => "Switch between horizontal ACID and vertical STEP views",
            Action::GridPreviewToggle => "Play/stop just this GRID page (Space / F5)",
            Action::GridAcidRand => "Generate a scale-aware 16-step acid line",
            Action::GridAcidMutate => "Mutate a few steps while keeping the groove",
            Action::GridAcidRotate(_) => "Rotate all 16 steps left or right",
            Action::GridAcidTranspose(_) => "Transpose lit acid notes",
            Action::GridAcidClearPage => "Clear all 16 steps on this page",
            Action::GridAcidPresetPrev => "Previous LOOM3 preset (built-in + custom)",
            Action::GridAcidPresetNext => "Next LOOM3 preset (built-in + custom)",
            Action::GridAcidPresetOpen => "Click preset name to open the full LOOM3 preset list",
            Action::GridSelectOpen => "Click GRID name to open the list of existing GRID instruments",
            Action::GridSelectClose => "Close the GRID instrument list (Esc)",
            Action::GridAcidLockModeToggle => {
                "Switch lock bar lane between CUT (Zxx) and RES (Yxx)"
            }
            Action::GridStepToggleAccent => "Toggle Loom3 accent on selected step (Shift+A)",
            Action::GridStepToggleSlide => "Toggle Loom3 slide on selected step (Shift+S)",
            Action::InstrumentAddNew => "Add instrument, import WAV/FLAC/MP3, Loom3 or drum kit",
            Action::InstrumentAddLoom3 => "Create a new LOOM3 instrument from a built-in or custom preset",
            Action::RemoveInstrument => "Remove/clear selected instrument (undoable)",
            Action::InstrumentSelect(_) => {
                "Click=preview  2x=edit sound  R-click=rename  Shift=range  Ctrl=multi  Del=remove  Drag=reorder"
            }
            Action::Tab(Screen::Pattern) => "Pattern editor (F2)",
            Action::Tab(Screen::Instrument) => "Instrument & layers editor (F3)",
            Action::Tab(Screen::Grid) => "GRID step sequencer (F4 / Ctrl+Shift+B)",
            Action::Tab(Screen::Orders) => "Order list (F12)",
            Action::Tab(Screen::Arranger) => "Song Arranger lane matrix (Ctrl+Shift+M)",
            Action::ArrangerInsertNewSlot => "Insert a new empty pattern slot below",
            Action::ArrangerCopySlot => "Copy selected slot and lane overrides (Ctrl+C)",
            Action::ArrangerCutSlot => "Cut selected slot and lane overrides (Ctrl+X)",
            Action::ArrangerPasteSlot => "Paste copied slot over selected slot (Ctrl+V)",
            Action::ArrangerPasteInsertSlot => "Insert copied slot below cursor (Ctrl+Shift+V)",
            Action::ArrangerPlaySlot(_) => "Play from this slot",
            Action::ArrangerSlotMenuAction(_) => "Run slot action",
            Action::Tab(Screen::Jam) => "Live Jam clip & stem launcher (Ctrl+J)",
            Action::JamViewToggle => "Switch between CLIPS launcher and STEMS matrix (Tab)",
            Action::JamQuantizeCycle => {
                "Cycle clip launch quantize: PAT / 16r / 32r / NOW (Shift+Q)"
            }
            Action::JamAutoChainToggle => "Toggle LOOP current clip vs SEQ auto-chain (Shift+C)",
            Action::JamCaptureToggle => "Record live clip launches to capture a song (Shift+R)",
            Action::JamCaptureCommit => "Apply captured Jam sequence to song orders (Shift+A)",
            Action::JamCaptureClear => "Clear captured Jam sequence",
            Action::JamPadNote(_) => "Play this scale-locked pad note",
            Action::JamStemLaunch(_, _) => "Queue scene or toggle stem mute when playing",
            Action::JamStemToggleMute(_) => "Mute or unmute this channel stem",
            Action::JamUnmuteAll => "Unmute all channels",
            Action::Tab(Screen::Visualizer) => "Scopes & spectrum analyzer (Ctrl+K)",
            Action::Tab(Screen::Export) => "Export Studio: WAV, loops, stems, engines & variations",
            Action::Tab(Screen::Help) => "Full manual & shortcut reference",
            Action::Tab(Screen::Tutorial) => "Guided tutorial (Ctrl+T)",
            Action::DeckScopeToggle => "Toggle deck oscilloscope / spectrum view",
            Action::OpenWelcome => "Open LoomTrak Studio welcome / quick-start dialog",
            Action::RescanMidi => "Rescan MIDI input devices",
            Action::ExportPatternWav => "Export current pattern to WAV",
            Action::OpenAiAssist => "Open AI Assist",
            Action::OpenAddInstrument => "Add a new instrument or sample",
            Action::InstrumentGroupSelect(_) => {
                "Select instrument group (2x click=rename; drag onto header=append)"
            }
            Action::InstrumentGroupToggle(_) => "Collapse or expand this instrument group",
            Action::MixerMasterStep(d) if *d < 0 => "Decrease master volume (-5%)",
            Action::MixerMasterStep(_) => "Increase master volume (+5%)",
            Action::MixerMasterReset => "Reset master volume to 100%",
            Action::MixerMute(_) => "Mute or unmute this channel",
            Action::MixerSolo(_) => "Solo or unsolo this channel",
            Action::InstrPrev => "Select previous instrument",
            Action::InstrNext => "Select next instrument",
            Action::SamplePrev => "Select previous sample layer",
            Action::SampleNext => "Select next sample layer",
            Action::OrderAdd => "Add order slot",
            Action::OrderRemove => "Remove selected order slot",
            Action::NewPattern => "Create a new empty pattern",
            Action::OrderPatternDec => "Decrement pattern number for selected order",
            Action::OrderPatternInc => "Increment pattern number for selected order",
            Action::OrderSelect(_) => "Select order slot",
            _ => return None,
        };
        Some(s.to_string())
    }

    /// Apply a built-in theme preset and persist it when configured.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
        if let Some(path) = &self.theme_config_path {
            let _ = super::theme::save_to_path(path, self.theme);
        }
        self.set_status(format!("Theme: {}", self.theme.name()));
    }

    /// Advance to the next built-in colour theme preset.
    pub fn cycle_theme(&mut self) {
        let next = self.theme.next();
        self.set_theme(next);
    }

    /// Open/close the top-bar theme dropdown.
    pub fn theme_menu_toggle(&mut self) {
        self.theme_menu_open = !self.theme_menu_open;
        self.theme_menu_hover = if self.theme_menu_open {
            Some(self.theme.index())
        } else {
            None
        };
    }

    /// Pick a theme from the dropdown by index and close it.
    pub fn theme_select(&mut self, idx: usize) {
        if let Some(&theme) = Theme::all().get(idx) {
            self.set_theme(theme);
        }
        self.theme_menu_open = false;
        self.theme_menu_hover = None;
    }

    /// Advance the spectrum analyzer once per UI frame.
    pub fn update_visuals(&mut self) {
        let engine = Arc::clone(&self.engine);
        let eng = engine.lock().unwrap_or_else(|p| p.into_inner());
        self.vis.update(&eng);
    }

    /// Advance the spectrum analyzer from a lock-free shadow [`Engine`].
    pub fn update_visuals_from(&mut self, eng: &Engine) {
        self.vis.update(eng);
    }

    /// Topic for F1 / `?` based on the active dialog, or the active screen.
    pub fn current_help_target(&self) -> HelpTarget {
        if let Some(dialog) = &self.dialog {
            HelpTarget::for_dialog(dialog)
        } else {
            HelpTarget::for_screen(self.screen)
        }
    }

    /// Record a held keyboard preview note so `update_preview_hold` releases it
    /// once no keyboard or MIDI key remains held.
    pub(in crate::ui) fn begin_held_preview(&mut self, note: u8) {
        self.sample_preview_active = false;
        self.preview_active = true;
        self.preview_note = Some(note);
        self.midi_preview_owned = false;
    }

    /// Record a MIDI-owned held preview note so MIDI release always clears it.
    pub(in crate::ui) fn begin_midi_preview(&mut self, note: u8) {
        self.sample_preview_active = false;
        self.preview_active = true;
        self.preview_note = Some(note);
        self.midi_preview_owned = true;
    }

    /// Record a bounded/self-stopping one-shot preview (mouse-clicked pads,
    /// sample audition, scale editor clicks) so `update_preview_hold` lets it
    /// finish naturally instead of cutting it off on the next frame.
    pub(in crate::ui) fn begin_oneshot_preview(&mut self) {
        self.sample_preview_active = true;
        self.preview_active = false;
        self.preview_note = None;
        self.midi_preview_owned = false;
        self.midi_active_note = None;
        self.midi_keys_down.clear();
        self.midi_sustained.clear();
    }

    /// Clear all UI preview ownership flags (without touching the engine).
    pub(in crate::ui) fn clear_preview_flags(&mut self) {
        self.preview_active = false;
        self.sample_preview_active = false;
        self.pattern_preview_active = false;
        self.preview_note = None;
        self.midi_preview_owned = false;
        self.midi_active_note = None;
    }

    /// Open the contextual visual help overlay for the current screen/dialog.
    pub fn open_context_help(&mut self) {
        if self.help.overlay.is_some() {
            return;
        }
        let target = self.current_help_target();
        self.lock().stop_preview();
        self.clear_preview_flags();
        self.midi_keys_down.clear();
        self.midi_sustained.clear();
        self.midi_sustain = false;
        self.mixer_drag = None;
        self.fx_drag = None;
        self.scale_menu_anchor = None;
        self.jam_scale_menu_open = false;
        self.jam_scale_menu_hover = None;
        self.pattern.chord_type_menu_open = false;
        self.pattern.chord_type_menu_hover = None;
        self.theme_menu_open = false;
        self.theme_menu_hover = None;
        // Always remember the active tab, even when a dialog supplies the
        // initial help topic. That keeps F1 aware of the currently open tab.
        let mut state = ContextHelpState::new(target);
        state.origin_topic = HelpTarget::for_screen(self.screen);
        self.help.overlay = Some(state);
    }

    pub fn close_context_help(&mut self) {
        self.help.overlay = None;
    }

    pub fn cycle_context_help(&mut self, delta: i32) {
        if let Some(state) = self.help.overlay.as_mut() {
            state.step(delta);
        }
    }

    pub fn open_context_help_item(&mut self, idx: usize) {
        if let Some(state) = self.help.overlay.as_mut() {
            state.open_item(idx);
        }
    }

    pub fn context_help_back(&mut self) {
        if let Some(state) = self.help.overlay.as_mut() {
            if !state.back() {
                self.help.overlay = None;
            }
        }
    }

    pub fn context_help_step_item(&mut self, delta: i32) {
        if let Some(state) = self.help.overlay.as_mut() {
            state.step_item(delta);
        }
    }

    pub fn context_help_jump_to_origin(&mut self) {
        if let Some(state) = self.help.overlay.as_mut() {
            state.jump_to_origin();
        }
    }

    pub fn status_message(&self) -> Option<&str> {
        match &self.status {
            Some((s, t)) if t.elapsed() < Duration::from_secs(4) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn current_instrument_number(&self) -> u16 {
        self.selected_instrument.clamp(1, MAX_INSTRUMENTS as u16)
    }

    pub fn clamp_selection(&mut self) {
        let __engine_arc = Arc::clone(&self.engine);
        let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let ch = eng.module.channels.max(1);
        if let Some(idx) = self.pattern.edit {
            if idx >= eng.module.patterns.len() {
                self.pattern.edit = None;
            }
        }
        if let Some(idx) = self.selected_group {
            if idx >= eng.module.channel_groups.len() {
                self.selected_group = None;
            }
        }
        if let Some(idx) = self.selected_instrument_group {
            if idx >= eng.module.instrument_groups.len() {
                self.selected_instrument_group = None;
            }
        }
        if let Some((a, b)) = self.instrument_sel {
            let max = eng.module.instruments.len().saturating_sub(1);
            if a > max || b > max {
                self.instrument_sel = None;
            }
        }
        if !self.instrument_multi.is_empty() {
            let max = eng.module.instruments.len().min(MAX_INSTRUMENTS);
            self.instrument_multi.retain(|&i| i < max);
            self.instrument_multi.sort_unstable();
            self.instrument_multi.dedup();
        }
        if self.cursor_channel >= ch {
            self.cursor_channel = ch - 1;
        }
        let pat_idx = self.current_pattern_index(&eng.module);
        let rows = eng.module.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(64);
        if self.pattern.cursor_row >= rows {
            self.pattern.cursor_row = rows.saturating_sub(1);
        }
        if eng.module.grids.is_empty() {
            self.grid.index = 0;
            self.grid.row = 0;
            self.grid.col = 0;
            self.grid.page = 0;
            self.grid.col_scroll = 0;
            self.grid.sel = None;
            self.grid.drag_active = false;
            self.grid.drag_moved = false;
            self.grid.note_latch = false;
            self.grid.paint = None;
            self.grid.paint_note = None;
            self.grid.palette_popup = None;
            self.grid.note_picker = None;
            self.grid.last_click = None;
            self.grid.paint_drag = false;
            self.grid.paint_last = None;
            self.grid.paint_before = None;
        } else {
            if self.grid.index >= eng.module.grids.len() {
                self.grid.index = eng.module.grids.len() - 1;
            }
            let cols = eng.module.grids[self.grid.index].columns.len();
            if self.grid.col >= cols {
                self.grid.col = cols.saturating_sub(1);
            }
            let pages = crate::grid::page_count(rows);
            if self.grid.page >= pages {
                self.grid.page = pages.saturating_sub(1);
            }
            self.grid.row = self.grid.row.min(crate::grid::GRID_STEPS.saturating_sub(1));
            if self.grid.col < self.grid.col_scroll {
                self.grid.col_scroll = self.grid.col;
            } else if self.grid.col >= self.grid.col_scroll + crate::grid::GRID_VISIBLE_COLS {
                self.grid.col_scroll = self.grid.col + 1 - crate::grid::GRID_VISIBLE_COLS;
            }
            let max_scroll = cols.saturating_sub(crate::grid::GRID_VISIBLE_COLS);
            self.grid.col_scroll = self.grid.col_scroll.min(max_scroll);
            if let Some(sel) = self.grid.sel {
                let steps = crate::grid::GRID_STEPS;
                if cols == 0
                    || sel.anchor_col >= cols
                    || sel.col >= cols
                    || sel.anchor_row >= steps
                    || sel.row >= steps
                {
                    self.grid.sel = None;
                }
            }
        }
        if self.screen == Screen::Pattern {
            let lanes = eng.module.pattern_lanes();
            let max_scroll = lanes.len().saturating_sub(PAT_VISIBLE_CHANNELS);
            if self.scroll_channel > max_scroll {
                self.scroll_channel = max_scroll;
            }
            let visible: Vec<(usize, usize)> = lanes
                .iter()
                .enumerate()
                .filter_map(|(li, lane)| match lane {
                    PatternLane::Channel(ch) => Some((li, *ch)),
                    PatternLane::Group(_) => None,
                })
                .collect();
            if !visible.is_empty() {
                let chosen = visible
                    .iter()
                    .find(|(_, c)| *c == self.cursor_channel)
                    .copied()
                    .or_else(|| {
                        visible
                            .iter()
                            .find(|(_, c)| *c >= self.cursor_channel)
                            .copied()
                    })
                    .unwrap_or_else(|| *visible.last().unwrap());
                self.cursor_channel = chosen.1;
                if chosen.0 < self.scroll_channel {
                    self.scroll_channel = chosen.0;
                } else if chosen.0 >= self.scroll_channel + PAT_VISIBLE_CHANNELS {
                    self.scroll_channel = chosen.0 + 1 - PAT_VISIBLE_CHANNELS;
                }
            }
        } else {
            let max_scroll_ch = ch.saturating_sub(PAT_VISIBLE_CHANNELS);
            if self.scroll_channel > max_scroll_ch {
                self.scroll_channel = max_scroll_ch;
            }
            if self.cursor_channel < self.scroll_channel {
                self.scroll_channel = self.cursor_channel;
            } else if self.cursor_channel >= self.scroll_channel + PAT_VISIBLE_CHANNELS {
                self.scroll_channel = self.cursor_channel + 1 - PAT_VISIBLE_CHANNELS;
            }
        }
        if self.pattern.cursor_row < self.pattern.scroll_row {
            self.pattern.scroll_row = self.pattern.cursor_row;
        } else if self.pattern.cursor_row >= self.pattern.scroll_row + PAT_VISIBLE_ROWS {
            self.pattern.scroll_row = self.pattern.cursor_row + 1 - PAT_VISIBLE_ROWS;
        }
        if self.selected_order >= eng.module.orders.len() {
            self.selected_order = eng.module.orders.len().saturating_sub(1);
        }
        let ins = eng
            .module
            .instruments
            .get((self.selected_instrument.max(1) - 1) as usize);
        let n_samples = ins.map(|i| i.samples.len()).unwrap_or(0);
        if n_samples == 0 {
            self.selected_sample = 0;
        } else if self.selected_sample >= n_samples {
            self.selected_sample = n_samples - 1;
        }
        self.selected_instrument = self.selected_instrument.clamp(1, MAX_INSTRUMENTS as u16);
        let pages = ch.div_ceil(SIDEBAR_MIX_CHANNELS).max(1);
        if self.ch_page >= pages {
            self.ch_page = pages - 1;
        }
        let deck_visible = DECK_ORDER_VISIBLE_CHANNELS;
        self.deck_ch_scroll = self.deck_ch_scroll.min(ch.saturating_sub(deck_visible));
    }

    pub fn clamp_all(&mut self) {
        self.clamp_selection();
    }

    // ---- Pattern block operations ------------------------------------------

    // ---- Sound Lab (offline sample designer) ------------------------------

    // ---- Pattern Tools (selection batch operations) ------------------------

    // ---- FX Assist ---------------------------------------------------------

    /// Active sub-row pixel offset for the pattern grid (zero when follow is
    /// off or the pattern screen is not showing).
    pub fn pattern_scroll_offset(&self) -> i32 {
        if self.pattern.follow_playback && self.screen == Screen::Pattern {
            self.pattern.scroll_offset_px
        } else {
            0
        }
    }

    /// Signed top row index of the pattern grid currently drawn on screen.
    pub fn pattern_view_top_row(&self) -> i32 {
        if self.pattern.follow_playback
            && self.screen == Screen::Pattern
            && self.pattern.centered_follow
        {
            self.pattern.view_top
        } else {
            self.pattern.scroll_row as i32
        }
    }

    pub fn current_pattern_index(&self, module: &Module) -> usize {
        if let Some(idx) = self.pattern.edit {
            if idx < module.patterns.len() {
                return idx;
            }
        }
        module.pattern_for_order(
            self.selected_order
                .min(module.orders.len().saturating_sub(1)),
        )
    }

    pub fn visible_channels(&self) -> usize {
        PAT_VISIBLE_CHANNELS
    }

    // ---- Selection helpers -------------------------------------------------

    /// Visible screen-space frame rect and Loop? toggle for the current
    /// pattern block selection, clipped to the shown rows/channels. Returns
    /// `None` when there is no selection or it is scrolled out of view.
    pub fn pattern_selection_frame(&self, module: &Module) -> Option<PatternSelectionFrame> {
        self.pattern_selection_frame_at(
            module,
            self.pattern_view_top_row(),
            self.pattern_scroll_offset(),
        )
    }

    /// Like [`pattern_selection_frame`](Self::pattern_selection_frame), using
    /// an explicit `(view_top, row_px)` origin so rendering stays exact with
    /// the rows drawn in the same frame during smooth follow playback.
    pub fn pattern_selection_frame_at(
        &self,
        module: &Module,
        view_top: i32,
        row_px: i32,
    ) -> Option<PatternSelectionFrame> {
        if self.screen != Screen::Pattern {
            return None;
        }
        let sel = self.pattern.sel?;
        let pat_idx = self.current_pattern_index(module);
        let rows = module.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(0);
        if rows == 0 {
            return None;
        }
        let (r0, mut r1, c0, c1) = sel.bounds();
        if r0 >= rows {
            return None;
        }
        // A single clicked cell is a note audition, not a block selection:
        // only multi-cell selections show the outline and Loop? checkbox.
        if r0 == r1 && c0 == c1 {
            return None;
        }
        r1 = r1.min(rows - 1);
        let lanes = module.pattern_lanes();
        let mut slot_min: Option<usize> = None;
        let mut slot_max: Option<usize> = None;
        for slot in 0..PAT_VISIBLE_CHANNELS {
            let Some(lane) = lanes.get(self.scroll_channel + slot).copied() else {
                break;
            };
            if let PatternLane::Channel(ch) = lane {
                if ch >= c0 && ch <= c1 {
                    slot_min.get_or_insert(slot);
                    slot_max = Some(slot);
                }
            }
        }
        let (slot_min, slot_max) = (slot_min?, slot_max?);
        let grid_top = PAT_ROWS_Y;
        let grid_bottom = PAT_ROWS_Y + PAT_VISIBLE_ROWS as i32 * PAT_ROW_H;
        let raw_y0 = PAT_ROWS_Y + (r0 as i32 - view_top) * PAT_ROW_H - row_px;
        let raw_y1 = PAT_ROWS_Y + (r1 as i32 + 1 - view_top) * PAT_ROW_H - row_px;
        let y0 = raw_y0.max(grid_top);
        let y1 = raw_y1.min(grid_bottom);
        if y1 <= y0 {
            return None;
        }
        let x = PAT_GUTTER + slot_min as i32 * PAT_CELL_W - 1;
        let w = (slot_max - slot_min + 1) as i32 * PAT_CELL_W;
        let h = y1 - y0;
        // Button bar anchored inside the frame's bottom-right corner:
        // [Loop? x] [▼] [▲]
        const LOOP_W: i32 = 52;
        const BTN_W: i32 = 12;
        const BOX_H: i32 = 12;
        const GAP: i32 = 2;
        const BAR_W: i32 = LOOP_W + GAP + BTN_W + GAP + BTN_W;
        let bx = (x + w - BAR_W - 2).max(x + 1);
        let by = (y0 + h - BOX_H - 2)
            .max(y0)
            .min(grid_bottom - BOX_H)
            .max(grid_top);
        let down_x = bx + LOOP_W + GAP;
        let up_x = down_x + BTN_W + GAP;
        Some(PatternSelectionFrame {
            x,
            y: y0,
            w,
            h,
            toggle: (bx, by, LOOP_W, BOX_H),
            transpose_down: (down_x, by, BTN_W, BOX_H),
            transpose_up: (up_x, by, BTN_W, BOX_H),
        })
    }

    // ---- Pattern editing ---------------------------------------------------

    pub const UNDO_MAX_ENTRIES: usize = 100;
    /// Approximate memory budget for the undo/redo history (64 MiB). Sample
    /// PCM shared with the live module or other snapshots is not counted.
    pub const UNDO_MAX_BYTES: usize = 64 * 1024 * 1024;

    // ---- Edit step, live record and line operations ------------------------

    // ---- Launchkey pad LED feedback ---------------------------------------

    const LK_OFF: u8 = 0;
    const LK_RED: u8 = 5;
    const LK_ORANGE: u8 = 9;
    const LK_YELLOW: u8 = 13;
    const LK_GREEN: u8 = 19;
    const LK_CYAN: u8 = 37;
    const LK_BLUE: u8 = 45;

    // ---- Numeric field helpers --------------------------------------------

    // ---- Instrument screen actions ----------------------------------------

    // ---- Sample operations -------------------------------------------------

    // ---- File workflows ----------------------------------------------------

    // ---- File workflows ----------------------------------------------------

    // ---- Song Arranger -----------------------------------------------------

    pub fn module_modified(&self) -> bool {
        self.lock().module.modified
    }

    // ---- Order / song settings ---------------------------------------------

    // ---- Prompts ------------------------------------------------------------

    // ---- Live Jam clip launcher -------------------------------------------

    // ---- Action dispatch ----------------------------------------------------
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SampleOp {
    Normalize,
    Reverse,
    Crop,
    Silence,
    FadeIn,
    FadeOut,
    AmpUp,
    AmpDown,
    LoopSel,
    LoopOff,
    ClearSel,
    StereoMono,
    SwapChannels,
    MsEncode,
    MsDecode,
    Narrow,
    Widen,
    Trim,
}

/// Wrap text into lines of at most `width` characters for dialogs.
/// Wrap import notes into display lines with a leading "- " (continuation
/// lines get two spaces). Shared by the notes dialog renderer and scroller.
pub fn import_notes_lines(notes: &[String], width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let wrap = width.saturating_sub(2).max(8);
    for note in notes {
        for (i, line) in wrap_text(note, wrap).into_iter().enumerate() {
            if i == 0 {
                out.push(format!("- {line}"));
            } else {
                out.push(format!("  {line}"));
            }
        }
    }
    out
}

pub fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let mut line = String::new();
        for word in raw.split_whitespace() {
            if line.is_empty() {
                if word.chars().count() > width {
                    let mut chunk = String::new();
                    for ch in word.chars() {
                        chunk.push(ch);
                        if chunk.chars().count() >= width {
                            lines.push(std::mem::take(&mut chunk));
                        }
                    }
                    line = chunk;
                } else {
                    line.push_str(word);
                }
            } else if line.chars().count() + 1 + word.chars().count() <= width {
                line.push(' ');
                line.push_str(word);
            } else {
                lines.push(std::mem::take(&mut line));
                if word.chars().count() > width {
                    let mut chunk = String::new();
                    for ch in word.chars() {
                        chunk.push(ch);
                        if chunk.chars().count() >= width {
                            lines.push(std::mem::take(&mut chunk));
                        }
                    }
                    line = chunk;
                } else {
                    line.push_str(word);
                }
            }
        }
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Create the default startup module ("Midnight Acid").
pub fn startup_module() -> Module {
    crate::project::parse_project(crate::demo::EMBEDDED_MIDNIGHT_ACID)
        .unwrap_or_else(|_| build_demo_song())
}

/// Filename extensions LoomTrak Studio can open (also used for folder navigation).
pub fn is_module_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".xm")
        || lower.ends_with(".mod")
        || lower.ends_with(".s3m")
        || lower.ends_with(".it")
        || lower.ends_with(".sid")
        || crate::project::is_project_filename(name)
}

/// Sorted supported module/project files next to `path` (same folder, using
/// the same case-insensitive filename order as the file browser).
fn module_files_in_dir(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(is_module_filename)
        })
        .collect();
    files.sort_by(|a, b| {
        let an = a
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let bn = b
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        an.cmp(&bn).then_with(|| a.cmp(b))
    });
    files
}

fn sibling_module_files(path: &Path) -> Vec<PathBuf> {
    let Some(dir) = path.parent() else {
        return Vec::new();
    };
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    module_files_in_dir(dir)
}

/// Index of `path` in a folder listing from [`sibling_module_files`].
fn sibling_module_position(files: &[PathBuf], path: &Path) -> Option<usize> {
    let name = path.file_name()?;
    files.iter().position(|p| p.file_name() == Some(name))
}
