//! Live Jam screen state, playback helpers and action handling.

use super::*;

/// Clip-launcher state owned by the Live Jam screen.
pub struct JamState {
    pub page: usize,
    pub quantize: crate::engine::JamQuantize,
    pub auto_chain: bool,
    pub stems_mode: bool,
    pub stems_scroll: usize,
    pub capture: bool,
    pub captured: Vec<usize>,
    pub last_launch_seq: u32,
    pub last_note: Option<u8>,
}

impl Default for JamState {
    fn default() -> Self {
        Self {
            page: 0,
            quantize: crate::engine::JamQuantize::Pattern,
            auto_chain: false,
            stems_mode: false,
            stems_scroll: 0,
            capture: false,
            captured: Vec::new(),
            last_launch_seq: 0,
            last_note: None,
        }
    }
}

impl App {
    pub fn jam_page_count(&self, order_count: usize) -> usize {
        order_count.div_ceil(JAM_PER_PAGE).max(1)
    }

    /// Point the Jam page at the playing clip (when Jam is active) or at the
    /// selected order otherwise.
    pub fn sync_jam_page_to_focus(&mut self) {
        let (playing_jam, song_pos, len) = {
            let a = Arc::clone(&self.engine);
            let eng = a.lock().unwrap_or_else(|p| p.into_inner());
            (
                eng.playing && eng.mode == PlayMode::Jam,
                eng.song_pos,
                eng.module.orders.len().max(1),
            )
        };
        let focus = if playing_jam {
            song_pos
        } else {
            self.selected_order
        };
        let pages = self.jam_page_count(len);
        self.jam.page = (focus / JAM_PER_PAGE).min(pages - 1);
    }

    pub fn jam_change_page(&mut self, delta: i32) {
        let len = self.lock().module.orders.len().max(1);
        let pages = self.jam_page_count(len).max(1);
        let new_page = (self.jam.page as i32 + delta).clamp(0, pages as i32 - 1) as usize;
        if new_page != self.jam.page {
            if self.lock().playing && self.pattern.follow_playback {
                self.pattern.follow_playback = false;
                self.set_status(FOLLOW_PAUSED_HINT);
            }
            self.jam.page = new_page;
            self.set_status(format!("Jam page {}/{}", new_page + 1, pages));
        }
    }

    pub fn jam_clip(&mut self, order: usize, immediate: bool) {
        let len = self.lock().module.orders.len().max(1);
        let target = order.min(len - 1);
        let pages = self.jam_page_count(len);
        let already_jam = {
            let a = Arc::clone(&self.engine);
            let eng = a.lock().unwrap_or_else(|p| p.into_inner());
            eng.playing && eng.mode == PlayMode::Jam
        };
        if already_jam && !immediate && self.jam.quantize != crate::engine::JamQuantize::Immediate {
            let a = Arc::clone(&self.engine);
            let mut eng = a.lock().unwrap_or_else(|p| p.into_inner());
            eng.jam_quantize = self.jam.quantize;
            eng.jam_auto_chain = self.jam.auto_chain;
            eng.queue_jam_order(target);
            drop(eng);
            let pat = self.lock().module.pattern_for_order(target);
            self.set_status(format!(
                "Queued clip {:02X} (P{:02X}) at next {}",
                target,
                pat,
                self.jam.quantize.label()
            ));
        } else {
            let a = Arc::clone(&self.engine);
            let mut eng = a.lock().unwrap_or_else(|p| p.into_inner());
            eng.jam_quantize = self.jam.quantize;
            eng.jam_auto_chain = self.jam.auto_chain;
            eng.stop();
            eng.play_jam(target);
            let seq = eng.jam_launch_seq;
            drop(eng);
            self.selected_order = target;
            self.jam.page = (target / JAM_PER_PAGE).min(pages - 1);
            self.pattern.follow_playback = true;
            if self.jam.capture && self.jam.captured.len() < MAX_ORDERS {
                self.jam.captured.push(target);
                self.jam.last_launch_seq = seq;
            }
            let pat = self.lock().module.pattern_for_order(target);
            self.set_status(format!(
                "Jam: playing clip {:02X} (pattern {:02X})",
                target, pat
            ));
        }
    }

    /// Poll engine launch transitions to record live clip changes when Capture
    /// Performance is armed.
    pub fn jam_poll_capture(&mut self) {
        if !self.jam.capture {
            return;
        }
        let (playing_jam, seq, pos) = {
            let eng = self.lock();
            (
                eng.playing && eng.mode == PlayMode::Jam,
                eng.jam_launch_seq,
                eng.song_pos,
            )
        };
        if playing_jam && seq != self.jam.last_launch_seq {
            self.jam.last_launch_seq = seq;
            if self.jam.captured.len() < MAX_ORDERS {
                self.jam.captured.push(pos);
            }
        }
    }

    /// Commit the captured Jam clip sequence as the song's order list
    /// (undoable, preserving each source slot's arranger lane overrides).
    pub fn jam_commit_capture(&mut self) {
        if self.jam.captured.is_empty() {
            self.set_status("No Jam clips captured yet - toggle CAP ON and play clips");
            return;
        }
        let captured = self.jam.captured.clone();
        let count = {
            let arc = Arc::clone(&self.engine);
            let mut eng = arc.lock().unwrap_or_else(|p| p.into_inner());
            let old_orders = eng.module.orders.clone();
            if old_orders.is_empty() {
                return;
            }
            let before = eng.module.clone();
            let channels = eng.module.channels.max(1);
            let old_lanes: Vec<Vec<LaneRef>> = (0..old_orders.len())
                .map(|slot| {
                    (0..channels)
                        .map(|ch| eng.module.lane_ref(slot, ch))
                        .collect()
                })
                .collect();
            let mut new_orders = Vec::with_capacity(captured.len().min(MAX_ORDERS));
            let mut new_sources = Vec::with_capacity(captured.len().min(MAX_ORDERS));
            for &src in captured.iter().take(MAX_ORDERS) {
                let s = src.min(old_orders.len() - 1);
                new_orders.push(old_orders[s]);
                new_sources.push(s);
            }
            eng.module.orders = new_orders;
            eng.module.arranger_sync();
            for (dst, src) in new_sources.iter().enumerate() {
                for (ch, &lane) in old_lanes[*src].iter().enumerate() {
                    eng.module.set_lane_ref(dst, ch, lane);
                }
            }
            eng.module.sanitize_arranger();
            if eng.module.restart_pos as usize >= eng.module.orders.len() {
                eng.module.restart_pos = 0;
            }
            eng.module.modified = true;
            let count = eng.module.orders.len();
            drop(eng);
            self.record_module_undo_labeled(before, "capture jam performance");
            count
        };
        self.jam.capture = false;
        self.jam.captured.clear();
        self.selected_order = 0;
        self.set_status(format!(
            "Committed {count} captured Jam clip(s) to song orders"
        ));
    }

    /// Preview a note in the Jam screen using the shared song scale-lock settings.
    pub fn jam_preview_note(&mut self, raw_note: u8) {
        let a = Arc::clone(&self.engine);
        let mut eng = a.lock().unwrap_or_else(|p| p.into_inner());
        let note = eng.module.snap_note(raw_note);
        eng.preview_note_on(self.selected_instrument, note);
        drop(eng);
        self.jam.last_note = Some(note);
        self.begin_held_preview(note);
    }

    /// Preview a note from a mouse-clicked Jam pad / scale audition button.
    /// Uses one-shot voice tracking so `update_preview_hold` does not cut the
    /// note off on the next frame when no keyboard or MIDI key is held.
    pub fn jam_preview_pad_note(&mut self, raw_note: u8) {
        let (note, started) = {
            let a = Arc::clone(&self.engine);
            let mut eng = a.lock().unwrap_or_else(|p| p.into_inner());
            let note = eng.module.snap_note(raw_note);
            eng.preview_note_oneshot(self.selected_instrument, note, 1.5);
            (note, eng.preview_voice_active())
        };
        self.jam.last_note = Some(note);
        if started {
            self.begin_oneshot_preview();
        } else {
            self.clear_preview_flags();
            self.set_status(format!(
                "Instrument {:02X} has no sound for {}",
                self.selected_instrument,
                note_to_string(note)
            ));
        }
    }

    pub(crate) fn handle_jam_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::JamClip(order) => self.jam_clip(order, false),
            Action::JamLaunch(order) => self.jam_clip(order, true),
            Action::JamPlaySelected => {
                let order = self.selected_order;
                self.jam_clip(order, true);
            }
            Action::JamPagePrev => self.jam_change_page(-1),
            Action::JamPageNext => self.jam_change_page(1),
            Action::JamViewToggle => {
                self.jam.stems_mode = !self.jam.stems_mode;
                self.set_status(if self.jam.stems_mode {
                    "Jam view: STEMS (scene x channel mute matrix)"
                } else {
                    "Jam view: CLIPS"
                });
            }
            Action::JamQuantizeCycle => {
                self.jam.quantize = self.jam.quantize.next();
                self.lock().jam_quantize = self.jam.quantize;
                self.set_status(format!(
                    "Jam launch quantize: {}",
                    self.jam.quantize.label()
                ));
            }
            Action::JamAutoChainToggle => {
                self.jam.auto_chain = !self.jam.auto_chain;
                self.lock().jam_auto_chain = self.jam.auto_chain;
                self.set_status(if self.jam.auto_chain {
                    "Jam auto-chain: SEQ (advance to next clip)"
                } else {
                    "Jam auto-chain: LOOP (stay on current clip)"
                });
            }
            Action::JamCaptureToggle => {
                self.jam.capture = !self.jam.capture;
                if self.jam.capture {
                    let (seq, playing_pos) = {
                        let eng = self.lock();
                        let pos =
                            (eng.playing && eng.mode == PlayMode::Jam).then_some(eng.song_pos);
                        (eng.jam_launch_seq, pos)
                    };
                    self.jam.last_launch_seq = seq;
                    if let Some(pos) = playing_pos {
                        if self.jam.captured.len() < MAX_ORDERS {
                            self.jam.captured.push(pos);
                        }
                    }
                    self.set_status("Jam capture ON - launched clips record into sequence");
                } else {
                    self.set_status(format!(
                        "Jam capture OFF ({} clip(s) captured)",
                        self.jam.captured.len()
                    ));
                }
            }
            Action::JamCaptureCommit => self.jam_commit_capture(),
            Action::JamCaptureClear => {
                self.jam.captured.clear();
                self.set_status("Cleared captured Jam sequence");
            }
            Action::JamPadNote(note) => self.jam_preview_pad_note(note),
            Action::JamStemToggleMute(ch) => self.execute_action(Action::ChannelMute(ch)),
            Action::JamStemLaunch(order, ch) => {
                let (playing_jam, song_pos) = {
                    let eng = self.lock();
                    (eng.playing && eng.mode == PlayMode::Jam, eng.song_pos)
                };
                if !playing_jam || song_pos != order {
                    self.jam_clip(order, false);
                } else {
                    self.execute_action(Action::ChannelMute(ch));
                }
            }
            Action::JamUnmuteAll => {
                {
                    let mut eng = self.lock();
                    let ch_count = eng.module.channels;
                    for ch in 0..ch_count {
                        eng.set_channel_mute(ch, false);
                    }
                    eng.clear_solo();
                }
                self.set_status("All channels unmuted");
            }
            other => return Err(other),
        }
        Ok(())
    }
}
