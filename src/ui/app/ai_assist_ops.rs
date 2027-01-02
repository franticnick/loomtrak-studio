//! In-app AI Assist panel actions + live MCP bridge polling.

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::Instant;

use super::*;
use crate::agent_api::AgentSession;
use crate::ai_assist::{self, AiConfig, AiProgress, AiTurnResult, DiscoveredModel};
use crate::json::Json;
use crate::mcp_bridge::LiveMcpRequest;
use crate::ui::fb::{LCYAN, LGREEN, LRED, YELLOW};
use crate::ui::key::Key;

/// Hold delay before a text-editing key starts auto-repeating in AI Assist.
pub const KEY_REPEAT_DELAY_MS: u64 = 400;
/// Interval between repeated text-editing key events while held.
pub const KEY_REPEAT_INTERVAL_MS: u64 = 45;

pub const AI_LOG_VISIBLE: usize = 16;
pub const AI_MODAL_W: i32 = 684;
pub const AI_MODAL_H: i32 = 436;
pub const AI_CHAT_LOG_H: i32 = 262;
/// Visible character window for the Chat prompt input bar and Settings fields.
pub const AI_PROMPT_MAX_VIS: usize = 55;
pub const AI_FIELD_MAX_VIS: usize = 65;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiTab {
    Chat,
    Settings,
}

/// One live MCP tool call currently executing on a worker thread. Only one
/// call is in flight at a time so edits stay ordered and do not race.
pub(super) struct McpInFlight {
    tool: String,
    before: Module,
    module_serial: u64,
    stateless: bool,
    reply: Sender<Result<Json, String>>,
    result_rx: Receiver<Result<(Json, Module), String>>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AiField {
    #[default]
    Prompt,
    BaseUrl,
    Model,
    ApiKey,
}

#[derive(Clone, Debug)]
pub struct AiChatEntry {
    pub role: &'static str, // "YOU", "AI", "TOOL", "ERR"
    pub text: String,
}

/// A file-writing AI tool call waiting for the user to allow or deny it.
/// The AI worker thread blocks on `reply` until the UI answers.
pub struct AiPendingWrite {
    pub request: ai_assist::AiFileWrite,
    pub reply: mpsc::Sender<bool>,
}

impl Clone for AiPendingWrite {
    fn clone(&self) -> Self {
        Self {
            request: self.request.clone(),
            reply: self.reply.clone(),
        }
    }
}

impl std::fmt::Debug for AiPendingWrite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiPendingWrite")
            .field("request", &self.request)
            .finish()
    }
}

pub enum AiWorkerEvent {
    Progress(Box<AiProgress>),
    Turn(Box<Result<AiTurnResult, String>>),
    Discovered(Vec<DiscoveredModel>),
    ConfirmWrite(ai_assist::AiFileWrite, mpsc::Sender<bool>),
}

#[derive(Clone, Debug)]
pub struct AiAssistState {
    pub tab: AiTab,
    pub focus: AiField,
    pub prompt: String,
    /// Caret offset in characters within the currently focused text field.
    pub cursor: usize,
    /// Sent prompt history for Up/Down recall in the prompt bar.
    pub history: Vec<String>,
    pub history_idx: Option<usize>,
    /// Chat log top line when detached from the bottom (mouse-wheel scroll).
    pub scroll: usize,
    /// True while the chat log follows newly arriving lines at the bottom.
    pub log_follow: bool,
    /// True while dragging the chat log's vertical scrollbar thumb.
    pub log_scroll_drag: bool,
    /// First visible character column of the focused text field.
    pub text_scroll: usize,
    pub config: AiConfig,
    pub configured: bool,
    pub discovered: Vec<DiscoveredModel>,
    pub busy: bool,
    pub scanning: bool,
    pub started_at: Option<Instant>,
    pub progress: Option<AiProgress>,
    pub last_stats: Option<String>,
    pub live_tools_logged: bool,
    /// Optional top-left position when the user drags the AI Assist dialog.
    pub pos: Option<(i32, i32)>,
    /// Active title-bar drag offset `(mouse_x - win_x, mouse_y - win_y)`.
    pub drag: Option<(i32, i32)>,
    pub log: Vec<AiChatEntry>,
    /// Pending confirmation for an AI file-writing tool (`save_song`/exports).
    pub pending_write: Option<AiPendingWrite>,
}

impl AiAssistState {
    /// Current modal rectangle `(x, y, w, h)`, clamped inside the viewport.
    pub fn modal_rect(&self) -> (i32, i32, i32, i32) {
        let max_x = (crate::ui::SCREEN_W as i32 - AI_MODAL_W).max(0);
        let max_y = (crate::ui::SCREEN_H as i32 - AI_MODAL_H).max(0);
        let (x, y) = self.pos.unwrap_or((
            (crate::ui::SCREEN_W as i32 - AI_MODAL_W) / 2,
            (crate::ui::SCREEN_H as i32 - AI_MODAL_H) / 2,
        ));
        (x.clamp(0, max_x), y.clamp(0, max_y), AI_MODAL_W, AI_MODAL_H)
    }

    /// Chat log drawing/clipping rectangle `(x, y, w, h)`.
    pub fn chat_log_rect(&self) -> (i32, i32, i32, i32) {
        let (x, y, _, _) = self.modal_rect();
        (x + 10, y + 46, AI_MODAL_W - 20, AI_CHAT_LOG_H)
    }

    /// Displayed character count for a text field (API key shows up to 32
    /// mask stars while focused).
    pub fn text_shown_len(&self, field: AiField) -> usize {
        match field {
            AiField::Prompt => self.prompt.chars().count(),
            AiField::BaseUrl => self.config.base_url.chars().count(),
            AiField::Model => self.config.model.chars().count(),
            AiField::ApiKey => self.config.api_key.chars().count().min(32),
        }
    }
}

/// Flatten the AI chat log (including live busy progress) into wrapped display
/// lines with colours, shared by rendering and scroll calculations.
pub fn ai_chat_lines(st: &AiAssistState) -> Vec<(u32, String)> {
    let mut lines: Vec<(u32, String)> = Vec::new();
    for entry in &st.log {
        let (prefix, col) = match entry.role {
            "YOU" => ("YOU> ", YELLOW),
            "TOOL" => ("  ", LCYAN),
            "ERR" => ("ERR> ", LRED),
            _ => ("AI > ", LGREEN),
        };
        let wrapped = super::wrap_text(&entry.text, 74);
        for (i, line) in wrapped.into_iter().enumerate() {
            if i == 0 {
                lines.push((col, format!("{prefix}{line}")));
            } else {
                lines.push((col, format!("     {line}")));
            }
        }
    }
    if st.busy {
        let elapsed = st
            .started_at
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0);
        let spin = ['|', '/', '-', '\\'][((elapsed * 8.0) as usize) % 4];
        if let Some(p) = &st.progress {
            if !p.stream_text.is_empty() {
                let wrapped = super::wrap_text(&p.stream_text, 74);
                for (i, line) in wrapped.into_iter().enumerate() {
                    if i == 0 {
                        lines.push((LGREEN, format!("AI > {line}")));
                    } else {
                        lines.push((LGREEN, format!("     {line}")));
                    }
                }
            } else {
                lines.push((
                    YELLOW,
                    format!(
                        "AI > [{spin}] R{}/{} {} ({:.1}s)",
                        p.round, p.max_rounds, p.phase, elapsed
                    ),
                ));
            }
        } else {
            lines.push((YELLOW, format!("AI > [{spin}] Working... ({elapsed:.1}s)")));
        }
    }
    lines
}

const AI_INTRO_CONFIGURED: &str = "Ask me to compose, edit patterns, switch scales, add LOOM3 acid, or analyze your mix. Every edit is 1-click undoable (Ctrl+Z).";
const AI_INTRO_SETUP: &str = "No AI is configured yet (LoomTrak Studio works fully without it). Open SETTINGS to scan local AI (Ollama / llama.cpp / LM Studio) or enter a URL + API key. External agents can also use 'loomtrak-studio mcp --live'.";

impl Default for AiAssistState {
    fn default() -> Self {
        let configured = AiConfig::is_configured_default();
        Self {
            tab: AiTab::Chat,
            focus: AiField::Prompt,
            prompt: String::new(),
            cursor: 0,
            history: Vec::new(),
            history_idx: None,
            scroll: 0,
            log_follow: true,
            log_scroll_drag: false,
            text_scroll: 0,
            config: AiConfig::load_default(),
            configured,
            discovered: Vec::new(),
            busy: false,
            scanning: false,
            started_at: None,
            progress: None,
            last_stats: None,
            live_tools_logged: false,
            pos: None,
            drag: None,
            log: vec![AiChatEntry {
                role: "AI",
                text: if configured {
                    AI_INTRO_CONFIGURED
                } else {
                    AI_INTRO_SETUP
                }
                .into(),
            }],
            pending_write: None,
        }
    }
}

pub const AI_PROVIDER_PRESETS: [(&str, &str, &str); 4] = [
    ("Ollama", "http://127.0.0.1:11434/v1", "qwen2.5:7b"),
    ("llama.cpp", "http://127.0.0.1:8080/v1", "local-model"),
    ("LM Studio", "http://127.0.0.1:1234/v1", "local-model"),
    ("OpenAI", "https://api.openai.com/v1", "gpt-4o-mini"),
];

pub const AI_STARTER_PROMPTS: [&str; 3] = [
    "Create a 126 BPM C Minor acid bassline with drums",
    "Analyze my mix levels and suggest fixes",
    "Build intro/A/B sections, add groove, then analyze the mix and fix clipping or masking",
];

impl App {
    /// Poll pending live MCP requests from `loomtrak-studio mcp --live`.
    ///
    /// Live-only commands (undo/redo/transport/set_mixer) run immediately on
    /// the UI thread, while every other tool runs on a single background
    /// worker thread. Offline analysis/renders/exports therefore keep the UI
    /// and audio loop responsive, and queued calls stay strictly ordered.
    pub fn poll_mcp_bridge(&mut self) -> bool {
        let mut changed = self.poll_mcp_tool_result();
        if let Some(bridge) = self.mcp_bridge.as_ref() {
            while let Ok(req) = bridge.rx.try_recv() {
                if req.cancel.load(std::sync::atomic::Ordering::Relaxed) {
                    let _ = req
                        .reply
                        .send(Err("MCP request expired before queuing".into()));
                    continue;
                }
                if self.mcp_pending.len() >= 64 {
                    let _ = req.reply.send(Err("MCP queue is full; retry later".into()));
                    continue;
                }
                self.mcp_pending.push_back(req);
            }
        }
        while self.mcp_inflight.is_none() {
            let Some(req) = self.mcp_pending.pop_front() else {
                break;
            };
            if self.handle_mcp_request(req) {
                changed = true;
            }
        }
        changed
    }

    /// Whether live MCP work is queued or currently running on the worker thread.
    pub fn mcp_busy(&self) -> bool {
        self.mcp_inflight.is_some() || !self.mcp_pending.is_empty()
    }

    /// Collect the result of the in-flight MCP worker job, if it has finished.
    fn poll_mcp_tool_result(&mut self) -> bool {
        let finished = match self.mcp_inflight.as_ref() {
            None => return false,
            Some(job) => match job.result_rx.try_recv() {
                Ok(res) => res,
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => {
                    Err("MCP worker stopped unexpectedly".to_string())
                }
            },
        };
        let Some(job) = self.mcp_inflight.take() else {
            return false;
        };
        let McpInFlight {
            tool,
            before,
            module_serial,
            stateless,
            reply,
            cancel,
            ..
        } = job;
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            // Timed out while running: never mutate the live song after the
            // caller already got a timeout (and may already have retried).
            let _ = reply.send(Err("MCP request timed out; result discarded".into()));
            self.set_status(format!("MCP live: {tool} (timed out, discarded)"));
            return true;
        }
        match finished {
            Ok((val, updated)) => {
                let is_dry_run = val.get("dry_run").and_then(Json::as_bool) == Some(true);
                if stateless || is_dry_run {
                    let _ = reply.send(Ok(val));
                    self.set_status(format!("MCP live: {tool}"));
                    return true;
                }
                // Refuse to overwrite edits made in the UI while the worker
                // held its snapshot. The caller can simply retry.
                let committed = {
                    let mut eng = self.lock();
                    if eng.module.edit_serial() != module_serial {
                        false
                    } else {
                        eng.set_module(updated);
                        true
                    }
                };
                if committed {
                    self.record_module_undo_labeled(before, "MCP edit");
                    self.clamp_all();
                    self.set_status(format!("MCP live: {tool}"));
                    let _ = reply.send(Ok(val));
                } else {
                    let _ = reply.send(Err(format!(
                        "song changed while '{tool}' was running; retry the tool call"
                    )));
                    self.set_status(format!("MCP live: {tool} (song changed, retry)"));
                }
                true
            }
            Err(e) => {
                let _ = reply.send(Err(e));
                self.set_status(format!("MCP live: {tool}"));
                true
            }
        }
    }

    /// Dispatch one live MCP request. Returns `true` when UI/song state changed.
    fn handle_mcp_request(&mut self, req: LiveMcpRequest) -> bool {
        let LiveMcpRequest {
            method,
            tool_name,
            arguments: args,
            reply,
            cancel,
        } = req;
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = reply.send(Err(
                "MCP request expired or was cancelled before execution".into()
            ));
            return false;
        }
        let mut changed = false;
        let response = match method.as_str() {
            "ping" => Ok(Json::obj(vec![("pong", Json::Bool(true))])),
            "tools/list" => Ok(Json::obj(vec![(
                "tools",
                crate::agent_api::tool_definitions(),
            )])),
            "tools/call" => {
                let name = tool_name.unwrap_or_default();
                // Live-GUI-only tools wired directly into the open App/Engine.
                match name.as_str() {
                    "undo" => {
                        if !self.undo.is_empty() {
                            self.do_undo();
                            self.clamp_all();
                            self.set_status("MCP live: undo");
                            changed = true;
                            Ok(Json::obj(vec![("undone", Json::Bool(true))]))
                        } else {
                            Err("GUI undo stack is empty".into())
                        }
                    }
                    "redo" => {
                        if !self.redo.is_empty() {
                            self.do_redo();
                            self.clamp_all();
                            self.set_status("MCP live: redo");
                            changed = true;
                            Ok(Json::obj(vec![("redone", Json::Bool(true))]))
                        } else {
                            Err("GUI redo stack is empty".into())
                        }
                    }
                    "transport" => {
                        let r = self.mcp_live_transport(&args);
                        if r.is_ok() {
                            changed = true;
                        }
                        r
                    }
                    "set_mixer" => {
                        let r = self.mcp_live_set_mixer(&args);
                        if r.is_ok() {
                            changed = true;
                        }
                        r
                    }
                    _ => {
                        let stateless = crate::agent_api::is_stateless_tool(&name);
                        // Snapshot under the engine lock, then release it before
                        // handing the tool to the worker so the audio thread and
                        // UI keep running.
                        let (before, mix, limiter_enabled, limiter_ceiling_db, module_serial) = {
                            let eng = self.lock();
                            (
                                eng.module.clone(),
                                eng.mix_snapshot(),
                                eng.limiter_enabled(),
                                eng.limiter_ceiling_db() as f64,
                                eng.module.edit_serial(),
                            )
                        };
                        let worker_module = before.clone();
                        let worker_name = name.clone();
                        let (tx, rx) = mpsc::channel();
                        thread::spawn(move || {
                            let res = crate::catch_worker("MCP worker tool", || {
                                let mut session = AgentSession::with_mix(
                                    worker_module,
                                    mix,
                                    limiter_enabled,
                                    limiter_ceiling_db,
                                );
                                session
                                    .call_tool(&worker_name, &args)
                                    .map(|v| (v, session.module))
                            })
                            .and_then(|inner| inner);
                            let _ = tx.send(res);
                        });
                        self.mcp_inflight = Some(McpInFlight {
                            tool: name.clone(),
                            before,
                            module_serial,
                            stateless,
                            reply,
                            result_rx: rx,
                            cancel,
                        });
                        self.set_status(format!("MCP live: {name}..."));
                        return true;
                    }
                }
            }
            other => Err(format!("unknown live MCP method: {other}")),
        };
        let _ = reply.send(response);
        changed
    }

    fn mcp_live_transport(&mut self, args: &Json) -> Result<Json, String> {
        let act = args
            .get("action")
            .and_then(Json::as_str)
            .ok_or("missing 'action'")?
            .trim()
            .to_ascii_lowercase();
        match act.as_str() {
            "play_song" => {
                let order = args.get("order").and_then(Json::as_usize).unwrap_or(0);
                let mut eng = self.lock();
                let ord = order.min(eng.module.orders.len().saturating_sub(1));
                eng.play_song(ord, 0);
            }
            "play_pattern" => {
                let pat = args.get("pattern").and_then(Json::as_usize).unwrap_or(0);
                let mut eng = self.lock();
                let p = pat.min(eng.module.patterns.len().saturating_sub(1));
                eng.play_pattern(p, 0);
            }
            "stop" => self.execute_action(Action::Stop),
            "pause" => self.execute_action(Action::PauseResume),
            "jump_order" => {
                let order = args.get("order").and_then(Json::as_usize).unwrap_or(0);
                let mut eng = self.lock();
                let ord = order.min(eng.module.orders.len().saturating_sub(1));
                eng.play_song(ord, 0);
            }
            "switch_screen" => {
                let s = args
                    .get("screen")
                    .and_then(Json::as_str)
                    .unwrap_or("pattern")
                    .to_ascii_lowercase();
                let scr = match s.as_str() {
                    "pattern" | "pat" => Screen::Pattern,
                    "instrument" | "inst" => Screen::Instrument,
                    "sample" | "smp" => Screen::Sample,
                    "song" | "orders" => Screen::Orders,
                    "matrix" | "arranger" => Screen::Arranger,
                    "grid" => Screen::Grid,
                    "jam" => Screen::Jam,
                    "export" => Screen::Export,
                    "vis" | "visualizer" => Screen::Visualizer,
                    other => return Err(format!("unknown screen '{other}'")),
                };
                self.execute_action(Action::Tab(scr));
            }
            "mute" => {
                let ch = args
                    .get("ch")
                    .and_then(Json::as_usize)
                    .ok_or("missing 'ch'")?;
                let mut eng = self.lock();
                if ch >= eng.module.channels {
                    return Err(format!("channel {ch} out of range"));
                }
                let next = args
                    .get("enabled")
                    .and_then(Json::as_bool)
                    .unwrap_or(!eng.channel_muted(ch));
                eng.set_channel_mute(ch, next);
            }
            "solo" => {
                let ch = args
                    .get("ch")
                    .and_then(Json::as_usize)
                    .ok_or("missing 'ch'")?;
                let mut eng = self.lock();
                if ch >= eng.module.channels {
                    return Err(format!("channel {ch} out of range"));
                }
                let next = args
                    .get("enabled")
                    .and_then(Json::as_bool)
                    .unwrap_or(!eng.channel_soloed(ch));
                for c in 0..eng.module.channels {
                    eng.set_channel_solo(c, next && c == ch);
                }
            }
            "unsolo_all" => {
                let mut eng = self.lock();
                eng.clear_solo();
            }
            other => return Err(format!("unknown transport action '{other}'")),
        }
        self.set_status(format!("MCP live: transport {act}"));
        Ok(Json::obj(vec![
            ("action", Json::str(act)),
            ("ok", Json::Bool(true)),
        ]))
    }

    fn mcp_live_set_mixer(&mut self, args: &Json) -> Result<Json, String> {
        use crate::engine::{
            MAX_CHANNEL_PAN, MAX_CHANNEL_VOLUME, MAX_CHANNEL_WIDTH, MAX_MASTER_VOLUME,
        };
        let mut eng = self.lock();
        if let Some(gv) = args.get("global_volume").and_then(Json::as_u64) {
            eng.set_global_volume(gv.min(64) as u8);
        }
        if let Some(mv) = args.get("master_volume").and_then(Json::as_u64) {
            eng.set_master_volume(mv.min(MAX_MASTER_VOLUME as u64) as u8);
        }
        if let Some(sw) = args.get("swing").and_then(Json::as_u64) {
            eng.swing = sw.clamp(20, 80) as u8;
        }
        if let Some(rp) = args.get("restart_pos").and_then(Json::as_u64) {
            let max_ord = eng.module.orders.len().saturating_sub(1);
            eng.module.restart_pos = (rp as usize).min(max_ord) as u16;
            eng.module.modified = true;
        }
        if let Some(le) = args.get("limiter_enabled").and_then(Json::as_bool) {
            eng.set_limiter_enabled(le);
        }
        if let Some(cdb) = args.get("limiter_ceiling_db").and_then(Json::as_f64) {
            let lin = 10.0f32.powf((cdb.clamp(-24.0, 0.0) / 20.0) as f32);
            eng.set_limiter_ceiling(lin);
        }
        if let Some(chs) = args.get("channels").and_then(Json::as_array) {
            let n = eng.module.channels;
            for item in chs {
                let Some(ch) = item.get("ch").and_then(Json::as_usize) else {
                    continue;
                };
                if ch >= n {
                    continue;
                }
                if let Some(vol) = crate::agent_api::parse_mixer_volume_alias(item) {
                    eng.set_channel_volume(ch, vol.min(MAX_CHANNEL_VOLUME));
                }
                if let Some(pan) = item.get("pan").and_then(Json::as_u64) {
                    eng.set_channel_pan(ch, pan.min(MAX_CHANNEL_PAN as u64) as u8);
                }
                if let Some(width) = item.get("width").and_then(Json::as_u64) {
                    eng.set_channel_width(ch, width.min(MAX_CHANNEL_WIDTH as u64) as u8);
                }
                if let Some(m) = item.get("mute").and_then(Json::as_bool) {
                    eng.set_channel_mute(ch, m);
                }
                if let Some(s) = item.get("solo").and_then(Json::as_bool) {
                    eng.set_channel_solo(ch, s);
                }
            }
        }
        let summary = Json::obj(vec![
            ("global_volume", Json::int(eng.global_volume as i64)),
            ("master_volume", Json::int(eng.master_volume as i64)),
            ("swing", Json::int(eng.swing as i64)),
            ("restart_pos", Json::int(eng.module.restart_pos as i64)),
            ("limiter_enabled", Json::Bool(eng.limiter_enabled())),
            (
                "limiter_ceiling_db",
                Json::Number((eng.limiter_ceiling_db() as f64 * 100.0).round() / 100.0),
            ),
        ]);
        drop(eng);
        self.set_status("MCP live: set_mixer");
        Ok(summary)
    }

    pub fn open_ai_assist(&mut self) {
        if matches!(self.dialog, Some(Dialog::AiAssist)) {
            self.ai_resolve_write(false);
            self.dialog = None;
            return;
        }
        if !self.ai_state.config.base_url.starts_with("http") {
            self.ai_state.config = AiConfig::load_default();
        }
        if !self.ai_state.configured && AiConfig::is_configured_default() {
            self.ai_state.configured = true;
        }
        self.dialog = Some(Dialog::AiAssist);
        self.set_status(if self.ai_state.configured {
            "AI Assist (Ctrl+Shift+I) - Tab switches fields, Esc closes"
        } else {
            "AI Assist not configured - open SETTINGS to scan local AI or add an API key"
        });
    }

    pub fn ai_set_tab(&mut self, tab: AiTab) {
        self.ai_state.tab = tab;
        self.ai_state.focus = match tab {
            AiTab::Chat => AiField::Prompt,
            AiTab::Settings => AiField::BaseUrl,
        };
        self.ai_cursor_end();
    }

    pub fn ai_focus_field(&mut self, field: AiField) {
        self.ai_state.focus = field;
        self.ai_cursor_end();
    }

    /// Keep the focused text field's visible character window anchored while
    /// following the caret (pins to the right edge when the caret is at end).
    fn ai_sync_text_scroll(&mut self) {
        let max_vis = match self.ai_state.focus {
            AiField::Prompt => AI_PROMPT_MAX_VIS,
            _ => AI_FIELD_MAX_VIS,
        };
        let shown = self.ai_state.text_shown_len(self.ai_state.focus);
        let cur = self.ai_state.cursor.min(shown);
        let mut s = self.ai_state.text_scroll.min(shown);
        if shown <= max_vis {
            s = 0;
        } else if cur >= shown {
            s = cur + 1 - max_vis;
        } else if cur < s {
            s = cur;
        } else if cur >= s + max_vis {
            s = cur + 1 - max_vis;
        }
        self.ai_state.text_scroll = s.min(shown);
    }

    pub fn ai_cycle_field(&mut self) {
        self.ai_state.focus = match self.ai_state.tab {
            AiTab::Chat => AiField::Prompt,
            AiTab::Settings => match self.ai_state.focus {
                AiField::BaseUrl => AiField::Model,
                AiField::Model => AiField::ApiKey,
                _ => AiField::BaseUrl,
            },
        };
        self.ai_cursor_end();
    }

    fn ai_active_text_mut(&mut self) -> (&mut String, usize) {
        match self.ai_state.focus {
            AiField::Prompt => (&mut self.ai_state.prompt, 240),
            AiField::BaseUrl => (&mut self.ai_state.config.base_url, 128),
            AiField::Model => (&mut self.ai_state.config.model, 80),
            AiField::ApiKey => (&mut self.ai_state.config.api_key, 160),
        }
    }

    fn ai_active_len(&self) -> usize {
        match self.ai_state.focus {
            AiField::Prompt => self.ai_state.prompt.chars().count(),
            AiField::BaseUrl => self.ai_state.config.base_url.chars().count(),
            AiField::Model => self.ai_state.config.model.chars().count(),
            AiField::ApiKey => self.ai_state.config.api_key.chars().count(),
        }
    }

    pub(crate) fn ai_move_cursor(&mut self, delta: isize) {
        let len = self.ai_active_len() as isize;
        let next = (self.ai_state.cursor as isize + delta).clamp(0, len);
        self.ai_state.cursor = next as usize;
        self.ai_sync_text_scroll();
    }

    pub(crate) fn ai_cursor_home(&mut self) {
        self.ai_state.cursor = 0;
        self.ai_sync_text_scroll();
    }

    pub(crate) fn ai_cursor_end(&mut self) {
        self.ai_state.cursor = self.ai_active_len();
        self.ai_sync_text_scroll();
    }

    pub(crate) fn ai_history_prev(&mut self) {
        if self.ai_state.focus != AiField::Prompt || self.ai_state.history.is_empty() {
            return;
        }
        let next = match self.ai_state.history_idx {
            None => self.ai_state.history.len() - 1,
            Some(i) => i.saturating_sub(1),
        };
        self.ai_state.history_idx = Some(next);
        self.ai_state.prompt = self.ai_state.history[next].clone();
        self.ai_cursor_end();
    }

    pub(crate) fn ai_history_next(&mut self) {
        if self.ai_state.focus != AiField::Prompt {
            return;
        }
        let Some(idx) = self.ai_state.history_idx else {
            return;
        };
        if idx + 1 < self.ai_state.history.len() {
            self.ai_state.history_idx = Some(idx + 1);
            self.ai_state.prompt = self.ai_state.history[idx + 1].clone();
        } else {
            self.ai_state.history_idx = None;
            self.ai_state.prompt.clear();
        }
        self.ai_cursor_end();
    }

    pub(crate) fn ai_text_push(&mut self, ch: char) {
        let cur = self.ai_state.cursor;
        let (s, max_len) = self.ai_active_text_mut();
        let len = s.chars().count();
        if len >= max_len {
            return;
        }
        let pos = cur.min(len);
        let byte_idx = s.char_indices().nth(pos).map(|(i, _)| i).unwrap_or(s.len());
        s.insert(byte_idx, ch);
        self.ai_state.cursor = pos + 1;
        self.ai_sync_text_scroll();
        self.ai_state.history_idx = None;
    }

    pub(crate) fn ai_text_backspace(&mut self) {
        let cur = self.ai_state.cursor;
        let (s, _) = self.ai_active_text_mut();
        let len = s.chars().count();
        let pos = cur.min(len);
        if pos == 0 {
            return;
        }
        if let Some((byte_idx, _)) = s.char_indices().nth(pos - 1) {
            s.remove(byte_idx);
            self.ai_state.cursor = pos - 1;
            self.ai_sync_text_scroll();
            self.ai_state.history_idx = None;
        }
    }

    pub(crate) fn ai_text_delete(&mut self) {
        let cur = self.ai_state.cursor;
        let (s, _) = self.ai_active_text_mut();
        let len = s.chars().count();
        let pos = cur.min(len);
        if pos >= len {
            return;
        }
        if let Some((byte_idx, _)) = s.char_indices().nth(pos) {
            s.remove(byte_idx);
            self.ai_state.cursor = pos;
            self.ai_sync_text_scroll();
            self.ai_state.history_idx = None;
        }
    }

    pub fn ai_apply_preset(&mut self, idx: usize) {
        if let Some((name, url, model)) = AI_PROVIDER_PRESETS.get(idx) {
            self.ai_state.config.base_url = (*url).to_string();
            self.ai_state.config.model = (*model).to_string();
            self.ai_cursor_end();
            self.set_status(format!("AI preset: {name} ({url})"));
        }
    }

    pub fn ai_save_config(&mut self) {
        if let Some(path) = AiConfig::default_path() {
            match self.ai_state.config.save(&path) {
                Ok(()) => {
                    self.ai_state.configured = true;
                    self.set_status(format!("Saved AI settings to {}", path.display()));
                }
                Err(e) => self.set_status(format!("Failed to save AI settings: {e}")),
            }
        } else {
            self.set_status("No OS config directory available for AI settings");
        }
    }

    pub fn ai_clear_chat(&mut self) {
        self.ai_state.log.clear();
        self.ai_state.scroll = 0;
        self.ai_state.log_follow = true;
        self.ai_state.last_stats = None;
        self.ai_state.log.push(AiChatEntry {
            role: "AI",
            text: if self.ai_state.configured {
                "Chat cleared.".into()
            } else {
                AI_INTRO_SETUP.into()
            },
        });
    }

    pub fn ai_use_starter(&mut self, idx: usize) {
        if let Some(&prompt) = AI_STARTER_PROMPTS.get(idx) {
            self.ai_state.prompt = prompt.to_string();
            self.ai_state.focus = AiField::Prompt;
            self.ai_state.history_idx = None;
            self.ai_cursor_end();
        }
    }

    pub fn ai_scan_local(&mut self) {
        if self.ai_state.scanning || self.ai_state.busy {
            return;
        }
        let (tx, rx): (mpsc::Sender<AiWorkerEvent>, Receiver<AiWorkerEvent>) = mpsc::channel();
        self.ai_rx = Some(rx);
        self.ai_state.scanning = true;
        self.set_status("Scanning local AI servers (Ollama, llama.cpp, LM Studio)...");
        thread::spawn(move || {
            let found =
                crate::catch_worker("AI local model scan", ai_assist::discover_local_models)
                    .unwrap_or_default();
            let _ = tx.send(AiWorkerEvent::Discovered(found));
        });
    }

    pub fn ai_select_discovered(&mut self, idx: usize) {
        if let Some(m) = self.ai_state.discovered.get(idx).cloned() {
            self.ai_state.config.base_url = m.base_url;
            self.ai_state.config.model = m.model.clone();
            self.ai_state.configured = true;
            self.set_status(format!("Selected {} model: {}", m.provider, m.model));
        }
    }

    pub fn ai_send_prompt(&mut self) {
        if self.ai_state.busy {
            return;
        }
        let prompt = self.ai_state.prompt.trim().to_string();
        if prompt.is_empty() {
            return;
        }
        let cfg = self.ai_state.config.clone();
        let (module_snapshot, mix_snapshot, limiter_enabled, limiter_ceiling_db) = {
            let eng = self.lock();
            (
                eng.module.clone(),
                eng.mix_snapshot(),
                eng.limiter_enabled(),
                eng.limiter_ceiling_db() as f64,
            )
        };
        self.ai_state.log.push(AiChatEntry {
            role: "YOU",
            text: prompt.clone(),
        });
        if self.ai_state.history.last().map(String::as_str) != Some(prompt.as_str()) {
            self.ai_state.history.push(prompt.clone());
            if self.ai_state.history.len() > 40 {
                self.ai_state.history.remove(0);
            }
        }
        self.ai_state.history_idx = None;
        self.ai_state.prompt.clear();
        self.ai_state.cursor = 0;
        self.ai_state.text_scroll = 0;
        self.ai_state.scroll = 0;
        self.ai_state.log_follow = true;
        self.ai_state.busy = true;
        self.ai_state.started_at = Some(Instant::now());
        self.ai_state.progress = Some(AiProgress {
            round: 1,
            max_rounds: ai_assist::MAX_TOOL_ROUNDS,
            phase: format!("Connecting to {}...", cfg.model.trim()),
            tokens: 0,
            tok_per_sec: 0.0,
            stream_text: String::new(),
            tool_entry: None,
        });
        self.ai_state.last_stats = None;
        self.ai_state.live_tools_logged = false;
        let (tx, rx) = mpsc::channel();
        self.ai_rx = Some(rx);
        thread::spawn(move || {
            let tx_prog = tx.clone();
            let tx_confirm = tx.clone();
            let res = crate::catch_worker("AI Assist turn", || {
                ai_assist::run_prompt_with_progress(
                    &cfg,
                    module_snapshot,
                    mix_snapshot,
                    limiter_enabled,
                    limiter_ceiling_db,
                    &prompt,
                    |p| {
                        let _ = tx_prog.send(AiWorkerEvent::Progress(Box::new(p)));
                    },
                    |req| {
                        let (reply_tx, reply_rx) = mpsc::channel();
                        if tx_confirm
                            .send(AiWorkerEvent::ConfirmWrite(req.clone(), reply_tx))
                            .is_err()
                        {
                            return false;
                        }
                        reply_rx.recv().unwrap_or(false)
                    },
                )
            })
            .and_then(|inner| inner);
            let _ = tx.send(AiWorkerEvent::Turn(Box::new(res)));
        });
        self.set_status("AI Assist working...");
    }

    /// Answer the pending AI file-write confirmation (allow or deny).
    pub fn ai_resolve_write(&mut self, allow: bool) {
        let Some(pending) = self.ai_state.pending_write.take() else {
            return;
        };
        let _ = pending.reply.send(allow);
        self.set_status(if allow {
            format!("AI file write allowed: {}", pending.request.action)
        } else {
            format!("AI file write denied: {}", pending.request.action)
        });
    }

    /// Poll background AI Assist worker. Returns `true` when UI state changed.
    pub fn poll_ai_assist(&mut self) -> bool {
        let mut events = Vec::new();
        let mut disconnected = false;
        if let Some(rx) = self.ai_rx.as_ref() {
            loop {
                match rx.try_recv() {
                    Ok(ev) => events.push(ev),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        } else {
            return false;
        }
        if events.is_empty() && !disconnected {
            return false;
        }
        let mut clear_rx = disconnected;
        for ev in events {
            match ev {
                AiWorkerEvent::Progress(p) => {
                    if let Some(line) = p.tool_entry.clone() {
                        self.ai_state.live_tools_logged = true;
                        self.ai_state.log.push(AiChatEntry {
                            role: "TOOL",
                            text: line,
                        });
                    }
                    self.ai_state.progress = Some(*p);
                }
                AiWorkerEvent::Discovered(models) => {
                    clear_rx = true;
                    self.ai_state.scanning = false;
                    let count = models.len();
                    self.ai_state.discovered = models;
                    self.set_status(if count == 0 {
                        "No local AI servers found on :11434, :8080, or :1234"
                    } else {
                        "Found local AI model(s) - click one to select"
                    });
                }
                AiWorkerEvent::ConfirmWrite(req, reply) => {
                    if matches!(self.dialog, Some(Dialog::AiAssist))
                        && self.ai_state.pending_write.is_none()
                    {
                        let path = req.path.replace(['\r', '\n'], " ");
                        self.set_status(format!(
                            "AI wants to {} -> {path} (Enter = ALLOW, Esc = DENY)",
                            req.action
                        ));
                        self.ai_state.pending_write = Some(AiPendingWrite {
                            request: req,
                            reply,
                        });
                    } else {
                        // Dialog closed or another confirmation is active: deny safely.
                        let _ = reply.send(false);
                    }
                }
                AiWorkerEvent::Turn(boxed) => {
                    clear_rx = true;
                    self.ai_state.busy = false;
                    self.ai_state.started_at = None;
                    self.ai_state.progress = None;
                    match *boxed {
                        Ok(turn) => {
                            if !self.ai_state.live_tools_logged {
                                for line in turn.tool_log {
                                    self.ai_state.log.push(AiChatEntry {
                                        role: "TOOL",
                                        text: line,
                                    });
                                }
                            }
                            self.ai_state.last_stats = Some(if turn.tokens > 0 {
                                if turn.tok_per_sec > 0.0 {
                                    format!(
                                        "{} tok | {:.1} tok/s | {:.1}s",
                                        turn.tokens, turn.tok_per_sec, turn.elapsed_secs
                                    )
                                } else {
                                    format!("{} tok | {:.1}s", turn.tokens, turn.elapsed_secs)
                                }
                            } else {
                                format!("{:.1}s", turn.elapsed_secs)
                            });
                            if let Some(updated) = turn.updated_module {
                                let before = {
                                    let mut eng = self.lock();
                                    let before = eng.module.clone();
                                    eng.set_module(updated);
                                    before
                                };
                                self.record_module_undo_labeled(before, "AI Assist");
                                self.clamp_all();
                            }
                            self.ai_state.log.push(AiChatEntry {
                                role: "AI",
                                text: turn.reply,
                            });
                            self.set_status("AI Assist finished (Ctrl+Z to undo edits)");
                        }
                        Err(e) => {
                            self.ai_state.log.push(AiChatEntry {
                                role: "ERR",
                                text: e.clone(),
                            });
                            self.set_status(format!("AI Assist error: {e}"));
                        }
                    }
                }
            }
        }
        if clear_rx {
            self.ai_rx = None;
            if self.ai_state.busy {
                self.ai_state.busy = false;
                self.ai_state.started_at = None;
                self.ai_state.progress = None;
                self.ai_state.log.push(AiChatEntry {
                    role: "ERR",
                    text: "AI worker stopped unexpectedly.".into(),
                });
            }
            self.ai_state.scanning = false;
        }
        true
    }
}

impl App {
    /// Poll held-key auto-repeat for text editing keys in the AI Assist
    /// dialog. Returns extra key presses to feed to `handle_keys` this frame
    /// (the initial press still comes from the window).
    pub fn poll_key_repeat(&mut self, held: &[Key], now: Instant) -> Vec<Key> {
        let active =
            matches!(self.dialog, Some(Dialog::AiAssist)) && self.ai_state.pending_write.is_none();
        if !active {
            self.key_repeat_key = None;
            self.key_repeat_next = None;
            return Vec::new();
        }
        const REPEAT_KEYS: [Key; 4] = [Key::Backspace, Key::Delete, Key::Left, Key::Right];
        let held_key = REPEAT_KEYS.iter().copied().find(|k| held.contains(k));
        match (self.key_repeat_key, held_key) {
            (Some(cur), Some(hk)) if cur == hk => {
                if let Some(next) = self.key_repeat_next {
                    if now >= next {
                        let mut next_at = next + Duration::from_millis(KEY_REPEAT_INTERVAL_MS);
                        if next_at <= now {
                            next_at = now + Duration::from_millis(KEY_REPEAT_INTERVAL_MS);
                        }
                        self.key_repeat_next = Some(next_at);
                        return vec![hk];
                    }
                }
                Vec::new()
            }
            (_, Some(hk)) => {
                self.key_repeat_key = Some(hk);
                self.key_repeat_next = Some(now + Duration::from_millis(KEY_REPEAT_DELAY_MS));
                Vec::new()
            }
            _ => {
                self.key_repeat_key = None;
                self.key_repeat_next = None;
                Vec::new()
            }
        }
    }
}

impl App {
    pub(crate) fn handle_ai_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::OpenAiAssist => self.open_ai_assist(),
            Action::AiClose => {
                self.ai_resolve_write(false);
                self.ai_state.drag = None;
                self.dialog = None;
            }
            Action::AiTab(tab) => self.ai_set_tab(tab),
            Action::AiFocus(field) => self.ai_focus_field(field),
            Action::AiSend => self.ai_send_prompt(),
            Action::AiClear => self.ai_clear_chat(),
            Action::AiUseStarter(idx) => self.ai_use_starter(idx),
            Action::AiPreset(idx) => self.ai_apply_preset(idx),
            Action::AiSaveConfig => self.ai_save_config(),
            Action::AiScanLocal => self.ai_scan_local(),
            Action::AiSelectDiscovered(idx) => self.ai_select_discovered(idx),
            Action::AiWriteAllow => self.ai_resolve_write(true),
            Action::AiWriteDeny => self.ai_resolve_write(false),
            other => return Err(other),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn test_app() -> App {
        let engine = Arc::new(Mutex::new(crate::engine::Engine::new(
            crate::model::Module::new(4),
            44_100,
        )));
        App::new(engine, false, "test".into(), None)
    }

    fn sample_request() -> ai_assist::AiFileWrite {
        ai_assist::AiFileWrite {
            tool: "save_song".into(),
            action: "Save song (.xm module)".into(),
            path: "/tmp/loomtrak-studio-denied.xm".into(),
        }
    }

    #[test]
    fn confirm_write_is_auto_denied_when_ai_dialog_is_closed() {
        let mut app = test_app();
        let (reply_tx, reply_rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        app.ai_rx = Some(ev_rx);
        let _ = ev_tx.send(AiWorkerEvent::ConfirmWrite(sample_request(), reply_tx));
        assert!(app.poll_ai_assist());
        assert!(!reply_rx.try_recv().unwrap());
        assert!(app.ai_state.pending_write.is_none());
    }

    #[test]
    fn confirm_write_becomes_pending_while_ai_dialog_is_open() {
        let mut app = test_app();
        app.open_ai_assist();
        let (reply_tx, reply_rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        app.ai_rx = Some(ev_rx);
        let _ = ev_tx.send(AiWorkerEvent::ConfirmWrite(sample_request(), reply_tx));
        assert!(app.poll_ai_assist());
        let pending = app.ai_state.pending_write.as_ref().unwrap();
        assert_eq!(pending.request.path, "/tmp/loomtrak-studio-denied.xm");
        app.ai_resolve_write(false);
        assert!(!reply_rx.try_recv().unwrap());
        assert!(app.ai_state.pending_write.is_none());
    }

    fn enqueue_tool(
        tx: &Sender<LiveMcpRequest>,
        name: &str,
        args: Json,
    ) -> Receiver<Result<Json, String>> {
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(LiveMcpRequest {
            method: "tools/call".into(),
            tool_name: Some(name.into()),
            arguments: args,
            reply: reply_tx,
            cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        })
        .unwrap();
        reply_rx
    }

    fn wait_mcp_reply(app: &mut App, rx: &Receiver<Result<Json, String>>) -> Result<Json, String> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            app.poll_mcp_bridge();
            match rx.try_recv() {
                Ok(reply) => return reply,
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => panic!("MCP reply channel dropped"),
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for MCP worker"
            );
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn live_mcp_tools_run_off_the_ui_thread_and_commit_with_undo() {
        let mut app = test_app();
        let (bridge, tx) = crate::mcp_bridge::McpBridgeHandle::test_pair();
        app.mcp_bridge = Some(bridge);
        let rx = enqueue_tool(&tx, "set_song_meta", Json::parse(r#"{"bpm":143}"#).unwrap());
        let started = Instant::now();
        assert!(app.poll_mcp_bridge());
        assert!(
            started.elapsed() < Duration::from_millis(100),
            "poll must dispatch the worker without waiting for the tool"
        );
        assert!(app.mcp_inflight.is_some());
        assert!(
            rx.try_recv().is_err(),
            "reply must arrive only after a later poll collects the worker result"
        );

        wait_mcp_reply(&mut app, &rx).unwrap();
        assert_eq!(app.lock().module.bpm, 143);
        assert!(app.mcp_inflight.is_none());
        assert!(app.can_undo());
        assert_eq!(app.undo.last().unwrap().label, "MCP edit");
    }

    #[test]
    fn live_mcp_requests_run_one_at_a_time_and_keep_order() {
        let mut app = test_app();
        let (bridge, tx) = crate::mcp_bridge::McpBridgeHandle::test_pair();
        app.mcp_bridge = Some(bridge);
        let first = enqueue_tool(&tx, "set_song_meta", Json::parse(r#"{"bpm":128}"#).unwrap());
        let second = enqueue_tool(&tx, "get_song_summary", Json::obj(vec![]));

        app.poll_mcp_bridge();
        assert!(app.mcp_inflight.is_some());
        assert_eq!(app.mcp_pending.len(), 1, "second call waits for the first");
        assert!(first.try_recv().is_err());
        assert!(second.try_recv().is_err());

        wait_mcp_reply(&mut app, &first).unwrap();
        let summary = wait_mcp_reply(&mut app, &second).unwrap();
        assert_eq!(
            summary.get("bpm").and_then(Json::as_u64),
            Some(128),
            "the queued read must observe the committed first edit"
        );
    }

    #[test]
    fn live_mcp_mutation_refuses_to_overwrite_concurrent_ui_edit() {
        let mut app = test_app();
        let (bridge, tx) = crate::mcp_bridge::McpBridgeHandle::test_pair();
        app.mcp_bridge = Some(bridge);
        let rx = enqueue_tool(&tx, "set_song_meta", Json::parse(r#"{"bpm":150}"#).unwrap());
        app.poll_mcp_bridge();
        assert!(app.mcp_inflight.is_some());
        {
            let mut eng = app.lock();
            eng.module.bpm = 111;
        }
        let err = wait_mcp_reply(&mut app, &rx).unwrap_err();
        assert!(err.contains("song changed"), "unexpected error: {err}");
        assert_eq!(app.lock().module.bpm, 111, "UI edit must be preserved");
        assert!(!app.can_undo(), "stale result must not push an undo step");
    }

    #[test]
    fn live_mcp_exposes_tools_list_directly() {
        let mut app = test_app();
        let (bridge, tx) = crate::mcp_bridge::McpBridgeHandle::test_pair();
        app.mcp_bridge = Some(bridge);
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(LiveMcpRequest {
            method: "tools/list".into(),
            tool_name: None,
            arguments: Json::obj(vec![]),
            reply: reply_tx,
            cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        })
        .unwrap();
        let res = wait_mcp_reply(&mut app, &reply_rx).unwrap();
        let tools = res.get("tools").and_then(Json::as_array).unwrap();
        assert!(tools
            .iter()
            .any(|t| { t.get("name").and_then(Json::as_str) == Some("apply_song_patch") }));
    }

    #[test]
    fn mcp_cancelled_requests_are_skipped_and_never_commit_late() {
        use std::sync::atomic::{AtomicBool, Ordering};

        // 1) Pre-cancelled request in queue is rejected before executing worker.
        let mut app = test_app();
        let (bridge, tx) = crate::mcp_bridge::McpBridgeHandle::test_pair();
        app.mcp_bridge = Some(bridge);
        let (reply_tx, reply_rx) = mpsc::channel();
        let cancel = std::sync::Arc::new(AtomicBool::new(true));
        tx.send(LiveMcpRequest {
            method: "tools/call".into(),
            tool_name: Some("set_song_meta".into()),
            arguments: Json::parse(r#"{"name":"SHOULD_NOT_APPLY"}"#).unwrap(),
            reply: reply_tx,
            cancel,
        })
        .unwrap();
        app.poll_mcp_bridge();
        let err = reply_rx.try_recv().expect("immediate reply").unwrap_err();
        assert!(err.contains("expired"), "{err}");
        assert!(
            app.mcp_inflight.is_none(),
            "cancelled job must not spawn worker"
        );
        assert_ne!(app.lock().module.name, "SHOULD_NOT_APPLY");

        // 2) Job that starts on worker but gets cancelled (timeout) before GUI
        //    collects result never commits to live engine.
        let orig_name = app.lock().module.name.clone();
        let (reply_tx2, reply_rx2) = mpsc::channel();
        let cancel2 = std::sync::Arc::new(AtomicBool::new(false));
        app.mcp_pending.push_back(LiveMcpRequest {
            method: "tools/call".into(),
            tool_name: Some("set_song_meta".into()),
            arguments: Json::parse(r#"{"name":"LATE_TIMED_OUT_EDIT"}"#).unwrap(),
            reply: reply_tx2,
            cancel: std::sync::Arc::clone(&cancel2),
        });
        app.poll_mcp_bridge();
        assert!(app.mcp_inflight.is_some(), "mutating tool runs on worker");
        cancel2.store(true, Ordering::Relaxed); // simulate 180s bridge timeout firing

        let deadline = Instant::now() + Duration::from_secs(10);
        let final_res = loop {
            app.poll_mcp_tool_result();
            if let Ok(res) = reply_rx2.try_recv() {
                break res;
            }
            assert!(
                Instant::now() < deadline,
                "timed-out MCP job never finished"
            );
            std::thread::sleep(Duration::from_millis(2));
        };
        assert!(
            final_res.is_err(),
            "cancelled result must return error to caller"
        );
        assert_eq!(
            app.lock().module.name,
            orig_name,
            "late result must NOT overwrite live song"
        );
        assert!(app.mcp_inflight.is_none());
    }
}
