//! Routing / send bus / automation / macro / MIDI-learn UI workflows.

use super::*;

use crate::ui::key::Key;

use crate::midi::MidiEvent;

impl App {
    /// Absolute song row under the playhead (or Pattern cursor when stopped)
    /// used as the default automation edit row. Computed live so it follows
    /// playback while the Routing modal stays open.
    pub(crate) fn routing_edit_row_for(&self, eng: &Engine) -> u32 {
        if eng.playing && !eng.paused {
            (eng.module.rows_before_order(eng.song_pos) + eng.row as u64).min(u32::MAX as u64)
                as u32
        } else {
            let order = self
                .selected_order
                .min(eng.module.orders.len().saturating_sub(1));
            (eng.module.rows_before_order(order) + self.pattern.cursor_row as u64)
                .min(u32::MAX as u64) as u32
        }
    }

    fn routing_current_edit_row(&self) -> u32 {
        let eng = self.lock();
        if eng.playing && !eng.paused {
            self.routing_edit_row_for(&eng)
        } else if let Some(Dialog::Routing(st)) = &self.dialog {
            st.edit_row
        } else {
            self.routing_edit_row_for(&eng)
        }
    }

    pub fn open_routing(&mut self) {
        let ch = self.cursor_channel;
        self.open_routing_for_channel(ch);
    }

    /// Open the Routing modal on the CHANNELS tab focused on `channel`.
    pub fn open_routing_for_channel(&mut self, channel: usize) {
        let (channels, channel, edit_row) = {
            let eng = self.lock();
            let channels = eng.module.channels.max(1);
            let channel = channel.min(channels - 1);
            let edit_row = if eng.playing && !eng.paused {
                eng.module.rows_before_order(eng.song_pos) + eng.row as u64
            } else {
                let order = self
                    .selected_order
                    .min(eng.module.orders.len().saturating_sub(1));
                eng.module.rows_before_order(order) + self.pattern.cursor_row as u64
            };
            (channels, channel, edit_row.min(u32::MAX as u64) as u32)
        };
        self.arranger.slot_menu = None;
        self.arranger.slot_menu_hover = None;
        self.routing_knob_drag = None;
        self.cursor_channel = channel;
        if self.screen == Screen::Arranger {
            self.ensure_cursor_visible();
        }
        let mut state = RoutingState {
            channel,
            edit_row,
            ..RoutingState::default()
        };
        state.ensure_channel_visible(channels);
        self.dialog = Some(Dialog::Routing(state));
        self.set_status(format!(
            "Routing CH{:02}: CHANNELS | BUSES | AUTOMATION | MACROS (1-4 or Tab)",
            channel + 1
        ));
    }

    /// Open the Routing modal directly on the MACROS tab (Tab 4).
    pub fn open_routing_macros(&mut self, macro_idx: usize) {
        self.open_routing_for_channel(self.cursor_channel);
        if let Some(Dialog::Routing(st)) = self.dialog.as_mut() {
            st.tab = 3;
            st.macro_idx = macro_idx.min(MAX_MACROS - 1);
            st.routing_clamp_fields();
        }
    }

    /// Jump straight to (or create) the automation lane for `(channel, param)`
    /// seeded at the current cursor/playhead song row with the channel's live value.
    pub fn open_automation_lane(&mut self, channel: usize, param: AutomationParam) {
        let (ch, edit_row, seed_val, lane_idx) = {
            let mut eng = self.lock();
            let channels = eng.module.channels.max(1);
            let ch = channel.min(channels - 1);
            let edit_row = self.routing_edit_row_for(&eng);
            let seed_val = match param {
                AutomationParam::Volume => ((eng
                    .channel_volume_at(ch)
                    .min(crate::engine::MAX_CHANNEL_VOLUME)
                    as f32
                    / crate::engine::MAX_CHANNEL_VOLUME as f32)
                    * 100.0)
                    .round()
                    .clamp(0.0, 100.0) as u8,
                AutomationParam::Pan => ((eng.channel_pan_at(ch) as f32 / 255.0) * 100.0)
                    .round()
                    .clamp(0.0, 100.0) as u8,
                AutomationParam::Filter => eng.module.channel_filter[ch].min(100),
                AutomationParam::Hpf => eng.module.channel_hpf[ch].min(100),
                AutomationParam::Pwm => param.default_value(),
            };
            let existing = eng
                .module
                .automation
                .iter()
                .position(|l| l.channel == ch && l.param == param);
            let idx = if let Some(pos) = existing {
                Some(pos)
            } else if eng.module.automation.len() < MAX_AUTOMATION_LANES {
                eng.module.automation.push(AutomationLane {
                    channel: ch,
                    param,
                    points: vec![AutomationPoint {
                        row: edit_row,
                        value: seed_val,
                        curve: 0,
                    }],
                });
                eng.module.modified = true;
                Some(eng.module.automation.len() - 1)
            } else {
                None
            };
            (ch, edit_row, seed_val, idx)
        };
        let _ = seed_val;
        self.arranger.slot_menu = None;
        self.arranger.slot_menu_hover = None;
        self.routing_knob_drag = None;
        self.cursor_channel = ch;
        let mut state = RoutingState {
            channel: ch,
            edit_row,
            tab: 2,
            ..RoutingState::default()
        };
        if let Some(idx) = lane_idx {
            state.lane = idx;
            state.point = 0;
            state.lane_field = 4;
            self.dialog = Some(Dialog::Routing(state));
            self.set_status(format!(
                "Automation CH{:02} · {} (Ctrl+Drag empty area to approximate curve)",
                ch + 1,
                param.label()
            ));
        } else {
            self.dialog = Some(Dialog::Routing(state));
            self.set_status("Automation lane limit reached");
        }
    }

    /// Record a live automation breakpoint at the current playhead song row
    /// when `REC` (`live_record`) is armed and transport is actively playing.
    /// Returns `true` if a lane was created or updated.
    pub fn record_live_automation(
        &mut self,
        channel: usize,
        param: AutomationParam,
        norm_val: u8,
    ) -> bool {
        if !self.live_record {
            return false;
        }
        let val = norm_val.min(100);
        let mut eng = self.lock();
        if !eng.playing || eng.paused {
            return false;
        }
        let channels = eng.module.channels.max(1);
        if channel >= channels {
            return false;
        }
        let row = (eng.module.rows_before_order(eng.song_pos) + eng.row as u64).min(u32::MAX as u64)
            as u32;
        let lane_pos = if let Some(pos) = eng
            .module
            .automation
            .iter()
            .position(|l| l.channel == channel && l.param == param)
        {
            pos
        } else if eng.module.automation.len() < MAX_AUTOMATION_LANES {
            eng.module.automation.push(AutomationLane {
                channel,
                param,
                points: Vec::new(),
            });
            eng.module.automation.len() - 1
        } else {
            return false;
        };
        let lane = &mut eng.module.automation[lane_pos];
        if let Some(ex) = lane.points.iter_mut().find(|pt| pt.row == row) {
            if ex.value == val {
                return false;
            }
            ex.value = val;
        } else if lane.points.len() < MAX_AUTOMATION_POINTS {
            lane.points.push(AutomationPoint {
                row,
                value: val,
                curve: 0,
            });
            lane.points.sort_by_key(|pt| pt.row);
        } else {
            return false;
        }
        eng.module.modified = true;
        true
    }

    pub fn close_routing(&mut self) {
        self.routing_knob_drag = None;
        self.dialog = None;
        self.set_status("Routing closed");
    }

    pub fn routing_tab(&mut self, tab: usize) {
        self.routing_knob_drag = None;
        if let Some(Dialog::Routing(st)) = self.dialog.as_mut() {
            st.tab = tab % ROUTING_TABS.len();
            st.routing_clamp_fields();
        }
    }

    pub fn routing_select_channel(&mut self, ch: usize) {
        let channels = self.lock().module.channels.max(1);
        if let Some(Dialog::Routing(st)) = self.dialog.as_mut() {
            st.channel = ch.min(channels - 1);
            st.ensure_channel_visible(channels);
        }
    }

    pub fn routing_select_field(&mut self, field: usize) {
        if let Some(Dialog::Routing(st)) = self.dialog.as_mut() {
            st.ch_field = field.min(ROUTING_CH_FIELDS - 1);
        }
    }

    pub fn routing_select_bus(&mut self, bus: usize) {
        if let Some(Dialog::Routing(st)) = self.dialog.as_mut() {
            let next = bus.min(1);
            if st.bus != next {
                st.bus_field = 0;
            }
            st.bus = next;
            st.routing_clamp_fields();
        }
    }

    pub fn routing_select_bus_field(&mut self, field: usize) {
        if let Some(Dialog::Routing(st)) = self.dialog.as_mut() {
            let max = if st.bus == 0 {
                ROUTING_BUS_DELAY_FIELDS
            } else {
                ROUTING_BUS_REVERB_FIELDS
            };
            st.bus_field = field.min(max - 1);
        }
    }

    pub fn routing_select_lane(&mut self, lane: usize) {
        let count = self.lock().module.automation.len();
        if let Some(Dialog::Routing(st)) = self.dialog.as_mut() {
            st.lane = if count == 0 { 0 } else { lane.min(count - 1) };
            st.point = 0;
            st.routing_clamp_fields();
        }
    }

    pub fn routing_select_lane_field(&mut self, field: usize) {
        if let Some(Dialog::Routing(st)) = self.dialog.as_mut() {
            st.lane_field = field.min(ROUTING_LANE_FIELDS - 1);
        }
    }

    pub fn routing_select_macro(&mut self, idx: usize) {
        if let Some(Dialog::Routing(st)) = self.dialog.as_mut() {
            st.macro_idx = idx.min(MAX_MACROS - 1);
        }
    }

    /// Run a module mutation as one undo step when it reports a change.
    fn routing_edit<T>(
        &mut self,
        label: &'static str,
        f: impl FnOnce(&mut Module) -> (bool, T),
    ) -> T {
        let before = { self.lock().module.clone() };
        let (changed, out) = {
            let mut eng = self.lock();
            let (changed, out) = f(&mut eng.module);
            if changed {
                eng.module.modified = true;
            }
            (changed, out)
        };
        if changed {
            self.record_module_undo_labeled(before, label);
        }
        out
    }

    pub fn routing_step_channel(&mut self, ch: usize, field: usize, units: i32) {
        if units == 0 || field >= ROUTING_CH_FIELDS {
            return;
        }
        let channels = self.lock().module.channels.max(1);
        let ch = ch.min(channels - 1);
        self.routing_edit("routing", |m| {
            let mut changed = false;
            match field {
                0 => {
                    let old = m.channel_send_a[ch];
                    let new = (old as i32 + units * 5).clamp(0, 100) as u8;
                    if new != old {
                        m.channel_send_a[ch] = new;
                        changed = true;
                    }
                }
                1 => {
                    let old = m.channel_send_b[ch];
                    let new = (old as i32 + units * 5).clamp(0, 100) as u8;
                    if new != old {
                        m.channel_send_b[ch] = new;
                        changed = true;
                    }
                }
                2 => {
                    let old = m.channel_filter[ch];
                    let new = (old as i32 + units * 5).clamp(0, 100) as u8;
                    if new != old {
                        m.channel_filter[ch] = new;
                        changed = true;
                    }
                }
                3 => {
                    let old = m.channel_duck[ch].source;
                    let new = if old == DUCK_OFF || old >= channels {
                        if units > 0 {
                            0
                        } else {
                            channels - 1
                        }
                    } else if units > 0 {
                        if old + 1 < channels {
                            old + 1
                        } else {
                            DUCK_OFF
                        }
                    } else if old == 0 {
                        DUCK_OFF
                    } else {
                        old - 1
                    };
                    if new != old {
                        m.channel_duck[ch].source = new;
                        changed = true;
                    }
                }
                4 => {
                    let old = m.channel_duck[ch].depth;
                    let new = (old as i32 + units * 5).clamp(0, 100) as u8;
                    if new != old {
                        m.channel_duck[ch].depth = new;
                        changed = true;
                    }
                }
                5 => {
                    let old = m.channel_duck[ch].release_ms;
                    let new = (old as i32 + units * 10).clamp(10, 2000) as u16;
                    if new != old {
                        m.channel_duck[ch].release_ms = new;
                        changed = true;
                    }
                }
                _ => {}
            }
            (changed, ())
        });
    }

    pub fn routing_step_bus(&mut self, bus: usize, field: usize, units: i32) {
        if units == 0 {
            return;
        }
        self.routing_edit("routing", |m| {
            let mut changed = false;
            if bus == 0 {
                if field >= ROUTING_BUS_DELAY_FIELDS {
                    return (false, ());
                }
                let b = &mut m.send_buses.delay;
                match field {
                    0 => {
                        b.enabled = !b.enabled;
                        changed = true;
                    }
                    1 => {
                        b.sync = !b.sync;
                        changed = true;
                    }
                    2 => {
                        let new = (b.div as i32 + units).rem_euclid(6) as u8;
                        if new != b.div {
                            b.div = new;
                            changed = true;
                        }
                    }
                    3 => {
                        let old = b.ms;
                        let new = (old as i32 + units * 10).clamp(40, 1500) as u16;
                        if new != old {
                            b.ms = new;
                            changed = true;
                        }
                    }
                    4 => {
                        let old = b.feedback;
                        let new = (old as i32 + units * 2).clamp(0, 92) as u8;
                        if new != old {
                            b.feedback = new;
                            changed = true;
                        }
                    }
                    5 => {
                        let old = b.tone;
                        let new = (old as i32 + units * 2).clamp(0, 100) as u8;
                        if new != old {
                            b.tone = new;
                            changed = true;
                        }
                    }
                    6 => {
                        let old = b.return_level;
                        let new = (old as i32 + units * 2).clamp(0, 100) as u8;
                        if new != old {
                            b.return_level = new;
                            changed = true;
                        }
                    }
                    _ => {}
                }
            } else if field < ROUTING_BUS_REVERB_FIELDS {
                let b = &mut m.send_buses.reverb;
                match field {
                    0 => {
                        b.enabled = !b.enabled;
                        changed = true;
                    }
                    1 => {
                        let old = b.size;
                        let new = (old as i32 + units * 2).clamp(0, 100) as u8;
                        if new != old {
                            b.size = new;
                            changed = true;
                        }
                    }
                    2 => {
                        let old = b.damp;
                        let new = (old as i32 + units * 2).clamp(0, 100) as u8;
                        if new != old {
                            b.damp = new;
                            changed = true;
                        }
                    }
                    3 => {
                        let old = b.predelay;
                        let new = (old as i32 + units * 2).clamp(0, 80) as u8;
                        if new != old {
                            b.predelay = new;
                            changed = true;
                        }
                    }
                    4 => {
                        let old = b.return_level;
                        let new = (old as i32 + units * 2).clamp(0, 100) as u8;
                        if new != old {
                            b.return_level = new;
                            changed = true;
                        }
                    }
                    _ => {}
                }
            }
            (changed, ())
        });
    }

    pub fn routing_new_lane(&mut self) {
        let Some(Dialog::Routing(st)) = self.dialog.as_ref() else {
            return;
        };
        let mut st = st.clone();
        let channels = self.lock().module.channels.max(1);
        let ch = st.channel.min(channels - 1);
        let edit_row = self.routing_current_edit_row();
        let out = self.routing_edit("routing", |m| {
            let param = AutomationParam::Volume;
            if let Some(pos) = m
                .automation
                .iter()
                .position(|l| l.channel == ch && l.param == param)
            {
                return (false, Some(pos));
            }
            if m.automation.len() >= MAX_AUTOMATION_LANES {
                return (false, None);
            }
            m.automation.push(AutomationLane {
                channel: ch,
                param,
                points: vec![AutomationPoint {
                    row: edit_row,
                    value: param.default_value(),
                    curve: 0,
                }],
            });
            (true, Some(m.automation.len() - 1))
        });
        st.channel = ch;
        if let Some(idx) = out {
            st.lane = idx;
            st.point = 0;
            st.lane_field = 4;
            st.tab = 2;
            if let Some(Dialog::Routing(cur)) = self.dialog.as_mut() {
                *cur = st;
            }
        } else {
            self.set_status("Automation lane limit reached");
        }
    }

    pub fn routing_delete_lane(&mut self) {
        let Some(Dialog::Routing(st)) = self.dialog.as_ref() else {
            return;
        };
        let mut st = st.clone();
        let idx = st.lane;
        let removed = self.routing_edit("delete automation lane", |m| {
            if idx < m.automation.len() {
                m.automation.remove(idx);
                (true, true)
            } else {
                (false, false)
            }
        });
        if removed {
            st.lane = idx.saturating_sub(1);
            st.point = 0;
            st.routing_clamp_fields();
            if let Some(Dialog::Routing(cur)) = self.dialog.as_mut() {
                *cur = st;
            }
        }
    }

    pub fn routing_add_point(&mut self) {
        let Some(Dialog::Routing(st)) = self.dialog.as_ref() else {
            return;
        };
        let mut st = st.clone();
        let lane_idx = st.lane;
        let edit_row = self.routing_current_edit_row();
        let result = self.routing_edit("automation point", |m| {
            let Some(lane) = m.automation.get_mut(lane_idx) else {
                return (false, None);
            };
            if lane.points.len() >= MAX_AUTOMATION_POINTS {
                return (false, None);
            }
            if let Some(pos) = lane.points.iter().position(|p| p.row == edit_row) {
                return (false, Some(pos));
            }
            let value = lane
                .points
                .last()
                .map(|p| p.value)
                .unwrap_or_else(|| lane.param.default_value());
            lane.points.push(AutomationPoint {
                row: edit_row,
                value,
                curve: 0,
            });
            let clean = lane.clone().sanitized();
            *lane = clean;
            let pos = lane
                .points
                .iter()
                .rposition(|p| p.row == edit_row)
                .unwrap_or(0);
            (true, Some(pos))
        });
        if let Some(pos) = result {
            st.point = pos;
            st.lane_field = 4;
            if let Some(Dialog::Routing(cur)) = self.dialog.as_mut() {
                *cur = st;
            }
        } else if self.lock().module.automation.get(lane_idx).is_some() {
            self.set_status("Automation point limit reached (or row already used)");
        }
    }

    pub fn routing_delete_point(&mut self) {
        let Some(Dialog::Routing(st)) = self.dialog.as_ref() else {
            return;
        };
        let mut st = st.clone();
        let lane_idx = st.lane;
        let point_idx = st.point;
        let remapped = self.routing_edit("delete automation point", |m| {
            let Some(lane) = m.automation.get_mut(lane_idx) else {
                return (false, None);
            };
            if point_idx >= lane.points.len() {
                return (false, None);
            }
            lane.points.remove(point_idx);
            if lane.points.is_empty() {
                m.automation.remove(lane_idx);
                return (true, Some((lane_idx.saturating_sub(1), 0)));
            }
            let next_point = point_idx.min(lane.points.len() - 1);
            (true, Some((lane_idx, next_point)))
        });
        if let Some((lane, point)) = remapped {
            st.lane = lane;
            st.point = point;
            st.routing_clamp_fields();
            if let Some(Dialog::Routing(cur)) = self.dialog.as_mut() {
                *cur = st;
            }
        }
    }

    /// Step the selected automation lane field. `coarse` selects larger
    /// row/value increments (Shift held).
    pub fn routing_step_lane(&mut self, field: usize, units: i32, coarse: bool) {
        if field >= ROUTING_LANE_FIELDS {
            return;
        }
        let Some(Dialog::Routing(st)) = self.dialog.as_ref() else {
            return;
        };
        let mut st = st.clone();
        if st.lane >= self.lock().module.automation.len() {
            st.lane = 0;
            st.point = 0;
        }
        let lane_ok = st.lane < self.lock().module.automation.len();
        if !lane_ok {
            return;
        }
        let lane_idx = st.lane;
        let channels = self.lock().module.channels.max(1);
        match field {
            0 => {
                // target channel
                if units == 0 {
                    return;
                }
                self.routing_edit("routing", |m| {
                    let Some(lane) = m.automation.get_mut(lane_idx) else {
                        return (false, ());
                    };
                    let old = lane.channel;
                    let new = (old as i32 + units.signum()).rem_euclid(channels as i32) as usize;
                    if new != old {
                        lane.channel = new;
                        (true, ())
                    } else {
                        (false, ())
                    }
                });
            }
            1 => {
                // parameter cycle
                if units == 0 {
                    return;
                }
                self.routing_edit("routing", |m| {
                    let Some(lane) = m.automation.get_mut(lane_idx) else {
                        return (false, ());
                    };
                    let new = if units > 0 {
                        lane.param.next()
                    } else {
                        lane.param.prev()
                    };
                    if new != lane.param {
                        lane.param = new;
                        (true, ())
                    } else {
                        (false, ())
                    }
                });
            }
            2 => {
                // selected point
                let len = {
                    let eng = self.lock();
                    eng.module
                        .automation
                        .get(lane_idx)
                        .map(|l| l.points.len())
                        .unwrap_or(0)
                };
                if len > 0 && units != 0 {
                    let cur = st.point.min(len - 1) as i32;
                    st.point = (cur + units.signum()).rem_euclid(len as i32) as usize;
                }
            }
            3 => {
                // point row
                if units == 0 {
                    return;
                }
                let delta = units.signum() * if coarse { 16 } else { 4 };
                let point_idx = st.point;
                let new_point = self.routing_edit("automation row", |m| {
                    let Some(lane) = m.automation.get_mut(lane_idx) else {
                        return (false, None);
                    };
                    if point_idx >= lane.points.len() {
                        return (false, None);
                    }
                    let old_row = lane.points[point_idx].row;
                    let new_row = (old_row as i64 + delta as i64).clamp(0, u32::MAX as i64) as u32;
                    if new_row == old_row {
                        return (false, Some(point_idx));
                    }
                    lane.points[point_idx].row = new_row;
                    let value = lane.points[point_idx].value;
                    let clean = lane.clone().sanitized();
                    *lane = clean;
                    let pos = lane
                        .points
                        .iter()
                        .rposition(|p| p.row == new_row && p.value == value)
                        .or_else(|| lane.points.iter().rposition(|p| p.row == new_row))
                        .unwrap_or(0);
                    (true, Some(pos))
                });
                if let Some(pos) = new_point {
                    st.point = pos;
                }
            }
            4 => {
                // point value
                if units == 0 {
                    return;
                }
                let delta = units.signum() * if coarse { 10 } else { 1 };
                let point_idx = st.point;
                self.routing_edit("automation value", |m| {
                    let Some(lane) = m.automation.get_mut(lane_idx) else {
                        return (false, ());
                    };
                    let Some(p) = lane.points.get_mut(point_idx) else {
                        return (false, ());
                    };
                    let old = p.value;
                    let new = (old as i32 + delta).clamp(0, 100) as u8;
                    if new != old {
                        p.value = new;
                        (true, ())
                    } else {
                        (false, ())
                    }
                });
            }
            _ => {}
        }
        // Keep state valid after module edits.
        let len = {
            let eng = self.lock();
            eng.module
                .automation
                .get(st.lane)
                .map(|l| l.points.len())
                .unwrap_or(0)
        };
        if len == 0 {
            st.point = 0;
        } else {
            st.point = st.point.min(len - 1);
        }
        st.routing_clamp_fields();
        if let Some(Dialog::Routing(cur)) = self.dialog.as_mut() {
            *cur = st;
        }
    }

    pub fn routing_step_macro(&mut self, field: usize, units: i32) {
        if units == 0 {
            return;
        }
        let Some(Dialog::Routing(st)) = self.dialog.as_ref() else {
            return;
        };
        let idx = st.macro_idx.min(MAX_MACROS - 1);
        match field {
            0 => {
                // value
                self.routing_edit("macro", |m| {
                    let old = m.macros[idx].value;
                    let new = (old as i32 + units * 5).clamp(0, 100) as u8;
                    if new == old {
                        return (false, ());
                    }
                    m.set_macro_value(idx, new);
                    (true, ())
                });
            }
            1 => {
                // target kind cycle
                self.routing_edit("macro target", |m| {
                    let old = m.macros[idx].target.sanitized();
                    let kind = if units > 0 {
                        old.kind.next()
                    } else {
                        old.kind.prev()
                    };
                    let target = MacroTarget {
                        kind,
                        index: old.index,
                    }
                    .sanitized();
                    if target == old {
                        return (false, ());
                    }
                    m.set_macro_target(idx, target);
                    (true, ())
                });
            }
            2 => {
                // target index
                self.routing_edit("macro target", |m| {
                    let old = m.macros[idx].target.sanitized();
                    let count = old.kind.target_count_for(m.channels).max(1) as i32;
                    if count <= 1 {
                        return (false, ());
                    }
                    let new_idx = (old.index as i32 + units.signum()).rem_euclid(count) as usize;
                    let target = MacroTarget {
                        kind: old.kind,
                        index: new_idx,
                    }
                    .sanitized();
                    if target == old {
                        return (false, ());
                    }
                    m.set_macro_target(idx, target);
                    (true, ())
                });
            }
            _ => {}
        }
    }

    // ---- MIDI learn / CC mapping ----------------------------------------

    pub fn master_fx_select_knob(&mut self, idx: usize) {
        self.master_fx_selected = idx.min(11);
    }

    pub fn master_fx_arm_learn(&mut self) {
        let target = MidiTarget::MasterFx(self.master_fx_selected.min(11) as u8);
        self.midi_learn = Some(target);
        self.set_status(format!(
            "MIDI learn: move a controller for {} (Esc cancels)",
            target.label()
        ));
    }

    pub fn master_fx_clear_midi(&mut self) {
        let target = MidiTarget::MasterFx(self.master_fx_selected.min(11) as u8);
        let removed = self.routing_edit("clear MIDI mapping", |m| {
            let n = m.clear_midi_target(target);
            (n > 0, n)
        });
        if removed > 0 {
            self.set_status(format!("Cleared MIDI mapping for {}", target.label()));
        } else {
            self.set_status(format!("{} has no MIDI mapping", target.label()));
        }
    }

    pub fn routing_arm_macro_learn(&mut self) {
        let Some(Dialog::Routing(st)) = self.dialog.as_ref() else {
            return;
        };
        let target = MidiTarget::Macro(st.macro_idx.min(MAX_MACROS - 1) as u8);
        self.midi_learn = Some(target);
        self.set_status(format!(
            "MIDI learn: move a controller for {} (Esc cancels)",
            target.label()
        ));
    }

    pub fn routing_clear_macro_midi(&mut self) {
        let Some(Dialog::Routing(st)) = self.dialog.as_ref() else {
            return;
        };
        let target = MidiTarget::Macro(st.macro_idx.min(MAX_MACROS - 1) as u8);
        let removed = self.routing_edit("clear MIDI mapping", |m| {
            let n = m.clear_midi_target(target);
            (n > 0, n)
        });
        if removed > 0 {
            self.set_status(format!("Cleared MIDI mapping for {}", target.label()));
        } else {
            self.set_status(format!("{} has no MIDI mapping", target.label()));
        }
    }

    /// Consume a control-change event for MIDI learn / learned mappings.
    /// Returns true when the event was handled (and should not reach notes,
    /// Launchkey defaults or dialog handling).
    pub fn handle_midi_mapping(&mut self, event: MidiEvent) -> bool {
        let MidiEvent::ControlChange {
            channel,
            controller,
            value,
        } = event
        else {
            return false;
        };
        if let Some(target) = self.midi_learn.take() {
            let mapping = MidiMapping {
                channel: channel.min(15),
                controller: controller.min(127),
                target: target.sanitized(),
            };
            let before = { self.lock().module.clone() };
            let stored = {
                let mut eng = self.lock();
                let ok = eng.module.midi_map.len() < MAX_MIDI_MAPPINGS
                    || eng.module.midi_map.iter().any(|m| {
                        m.channel == mapping.channel && m.controller == mapping.controller
                    });
                if ok {
                    eng.module.set_midi_mapping(mapping);
                    eng.module.modified = true;
                }
                ok
            };
            if stored {
                self.record_module_undo_labeled(before, "MIDI learn");
                self.set_status(format!(
                    "MIDI learn: {} <- CH{} CC{}",
                    mapping.target.label(),
                    mapping.channel + 1,
                    mapping.controller
                ));
            } else {
                self.set_status("MIDI map full (64 mappings)");
            }
            return true;
        }
        let mapping = {
            let eng = self.lock();
            eng.module
                .midi_map
                .iter()
                .find(|m| m.channel == channel && m.controller == controller)
                .copied()
        };
        if let Some(m) = mapping {
            {
                let mut eng = self.lock();
                eng.module.apply_midi_target(m.target, value);
                eng.module.modified = true;
            }
            return true;
        }
        false
    }

    pub(crate) fn handle_routing_key(&mut self, key: Key, shift: bool, ctrl: bool) {
        if ctrl {
            match key {
                Key::Z => {
                    if shift {
                        self.do_redo();
                    } else {
                        self.do_undo();
                    }
                    self.clamp_all();
                }
                Key::Y => {
                    self.do_redo();
                    self.clamp_all();
                }
                _ => {}
            }
            return;
        }
        let Some(Dialog::Routing(st)) = self.dialog.as_ref() else {
            return;
        };
        let mut st = st.clone();
        match key {
            Key::Escape => {
                if self.midi_learn.is_some() {
                    self.midi_learn = None;
                    self.set_status("MIDI learn cancelled");
                } else {
                    self.execute_action(Action::RoutingClose);
                }
                return;
            }
            Key::Key1 => {
                self.execute_action(Action::RoutingTab(0));
                return;
            }
            Key::Key2 => {
                self.execute_action(Action::RoutingTab(1));
                return;
            }
            Key::Key3 => {
                self.execute_action(Action::RoutingTab(2));
                return;
            }
            Key::Key4 => {
                self.execute_action(Action::RoutingTab(3));
                return;
            }
            Key::Tab => {
                let next =
                    (st.tab + if shift { ROUTING_TABS.len() - 1 } else { 1 }) % ROUTING_TABS.len();
                self.execute_action(Action::RoutingTab(next));
                return;
            }
            _ => {}
        }
        match st.tab {
            0 => {
                let channels = self.lock().module.channels.max(1);
                match key {
                    Key::Up => {
                        st.ch_field = (st.ch_field + ROUTING_CH_FIELDS - 1) % ROUTING_CH_FIELDS;
                        if let Some(Dialog::Routing(cur)) = self.dialog.as_mut() {
                            *cur = st;
                        }
                    }
                    Key::Down => {
                        st.ch_field = (st.ch_field + 1) % ROUTING_CH_FIELDS;
                        if let Some(Dialog::Routing(cur)) = self.dialog.as_mut() {
                            *cur = st;
                        }
                    }
                    Key::Left | Key::Right => {
                        let units =
                            if key == Key::Left { -1 } else { 1 } * if shift { 5 } else { 1 };
                        self.routing_step_channel(st.channel, st.ch_field, units);
                    }
                    Key::PageUp => {
                        let next = (st.channel as i32 - 1).rem_euclid(channels as i32) as usize;
                        self.routing_select_channel(next);
                    }
                    Key::PageDown => {
                        let next = (st.channel as i32 + 1).rem_euclid(channels as i32) as usize;
                        self.routing_select_channel(next);
                    }
                    Key::Home => self.routing_select_channel(0),
                    Key::End => self.routing_select_channel(channels - 1),
                    _ => {}
                }
            }
            1 => {
                let max_fields = if st.bus == 0 {
                    ROUTING_BUS_DELAY_FIELDS
                } else {
                    ROUTING_BUS_REVERB_FIELDS
                };
                match key {
                    Key::Up => {
                        st.bus_field = (st.bus_field + max_fields - 1) % max_fields;
                        if let Some(Dialog::Routing(cur)) = self.dialog.as_mut() {
                            *cur = st;
                        }
                    }
                    Key::Down => {
                        st.bus_field = (st.bus_field + 1) % max_fields;
                        if let Some(Dialog::Routing(cur)) = self.dialog.as_mut() {
                            *cur = st;
                        }
                    }
                    Key::Left | Key::Right => {
                        let units =
                            if key == Key::Left { -1 } else { 1 } * if shift { 5 } else { 1 };
                        self.routing_step_bus(st.bus, st.bus_field, units);
                    }
                    Key::B | Key::PageUp | Key::PageDown => {
                        self.routing_select_bus(1 - st.bus.min(1));
                    }
                    _ => {}
                }
            }
            2 => {
                let lanes = self.lock().module.automation.len();
                match key {
                    Key::Up => {
                        st.lane_field =
                            (st.lane_field + ROUTING_LANE_FIELDS - 1) % ROUTING_LANE_FIELDS;
                        if let Some(Dialog::Routing(cur)) = self.dialog.as_mut() {
                            *cur = st;
                        }
                    }
                    Key::Down => {
                        st.lane_field = (st.lane_field + 1) % ROUTING_LANE_FIELDS;
                        if let Some(Dialog::Routing(cur)) = self.dialog.as_mut() {
                            *cur = st;
                        }
                    }
                    Key::Left | Key::Right => {
                        let units = if key == Key::Left { -1 } else { 1 };
                        self.routing_step_lane(st.lane_field, units, shift);
                    }
                    Key::PageUp if lanes > 0 => {
                        let next = (st.lane as i32 - 1).rem_euclid(lanes as i32) as usize;
                        self.routing_select_lane(next);
                    }
                    Key::PageDown if lanes > 0 => {
                        let next = (st.lane as i32 + 1).rem_euclid(lanes as i32) as usize;
                        self.routing_select_lane(next);
                    }
                    Key::N => self.routing_new_lane(),
                    Key::Insert | Key::A => self.routing_add_point(),
                    Key::Delete | Key::Backspace => self.routing_delete_point(),
                    Key::X => self.routing_delete_lane(),
                    _ => {}
                }
            }
            _ => {
                let idx = st.macro_idx.min(MAX_MACROS - 1);
                match key {
                    Key::Up => {
                        st.macro_idx = (idx + MAX_MACROS - 1) % MAX_MACROS;
                        if let Some(Dialog::Routing(cur)) = self.dialog.as_mut() {
                            *cur = st;
                        }
                    }
                    Key::Down => {
                        st.macro_idx = (idx + 1) % MAX_MACROS;
                        if let Some(Dialog::Routing(cur)) = self.dialog.as_mut() {
                            *cur = st;
                        }
                    }
                    Key::Left | Key::Right => {
                        let units =
                            if key == Key::Left { -1 } else { 1 } * if shift { 4 } else { 1 };
                        self.routing_step_macro(0, units);
                    }
                    Key::T => {
                        let units = if shift { -1 } else { 1 };
                        self.routing_step_macro(1, units);
                    }
                    Key::LeftBracket => self.routing_step_macro(2, -1),
                    Key::RightBracket => self.routing_step_macro(2, 1),
                    Key::L => self.routing_arm_macro_learn(),
                    Key::U => self.routing_clear_macro_midi(),
                    _ => {}
                }
            }
        }
    }
}

impl RoutingState {
    /// Keep the selected channel inside the 12-row CHANNELS overview window.
    pub(super) fn ensure_channel_visible(&mut self, channels: usize) {
        let channels = channels.max(1);
        self.channel = self.channel.min(channels - 1);
        let visible = ROUTING_VISIBLE_CHANNELS;
        let max_scroll = channels.saturating_sub(visible);
        if self.channel < self.ch_scroll {
            self.ch_scroll = self.channel;
        } else if self.channel >= self.ch_scroll + visible {
            self.ch_scroll = self.channel + 1 - visible;
        }
        self.ch_scroll = self.ch_scroll.min(max_scroll);
    }

    pub(super) fn routing_clamp_fields(&mut self) {
        self.tab = self.tab.min(ROUTING_TABS.len() - 1);
        self.ch_field = self.ch_field.min(ROUTING_CH_FIELDS - 1);
        let max_bus = if self.bus == 0 {
            ROUTING_BUS_DELAY_FIELDS
        } else {
            ROUTING_BUS_REVERB_FIELDS
        };
        self.bus_field = self.bus_field.min(max_bus - 1);
        self.lane_field = self.lane_field.min(ROUTING_LANE_FIELDS - 1);
    }
}

impl App {
    pub(crate) fn handle_routing_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::OpenRouting => self.open_routing(),
            Action::RoutingClose => self.close_routing(),
            Action::RoutingTab(tab) => self.routing_tab(tab),
            Action::RoutingSelectChannel(ch) => {
                self.routing_select_channel(ch);
                self.routing_select_field(0);
            }
            Action::RoutingSelectField(field) => self.routing_select_field(field),
            Action::RoutingStepChannel(ch, field, units) => {
                self.routing_select_channel(ch);
                self.routing_select_field(field);
                self.routing_step_channel(ch, field, units);
            }
            Action::RoutingSelectBus(bus) => self.routing_select_bus(bus),
            Action::RoutingSelectBusField(field) => self.routing_select_bus_field(field),
            Action::RoutingStepBus(bus, field, units) => {
                self.routing_select_bus(bus);
                self.routing_select_bus_field(field);
                self.routing_step_bus(bus, field, units);
            }
            Action::RoutingSelectLane(lane) => self.routing_select_lane(lane),
            Action::RoutingSelectLaneField(field) => self.routing_select_lane_field(field),
            Action::RoutingStepLane(field, units) => {
                self.routing_select_lane_field(field);
                self.routing_step_lane(field, units, false);
            }
            Action::RoutingNewLane => self.routing_new_lane(),
            Action::RoutingDeleteLane => self.routing_delete_lane(),
            Action::RoutingAddPoint => self.routing_add_point(),
            Action::RoutingDeletePoint => self.routing_delete_point(),
            Action::RoutingSelectMacro(idx) => self.routing_select_macro(idx),
            Action::RoutingStepMacro(macro_idx, field, units) => {
                self.routing_select_macro(macro_idx);
                self.routing_step_macro(field, units);
            }
            other => return Err(other),
        }
        Ok(())
    }
}
