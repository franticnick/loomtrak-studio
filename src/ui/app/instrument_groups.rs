//! Generic INSTRUMENTS-sidebar groups (non-destructive `.ltstudio` metadata).

use super::*;

impl App {
    /// Lane index that the sidebar viewport should keep visible: the selected
    /// group header when one is selected, else the selected instrument's lane
    /// (or its group header if the group is collapsed).
    pub fn sidebar_instrument_focus_lane(&self, module: &Module) -> usize {
        let lanes = module.instrument_lanes();
        if let Some(gi) = self.selected_instrument_group {
            if let Some(pos) = lanes
                .iter()
                .position(|lane| matches!(lane, InstrumentLane::Group(g) if *g == gi))
            {
                return pos;
            }
        }
        let total = module.instruments.len().min(MAX_INSTRUMENTS).max(1);
        let sel = (self.selected_instrument.saturating_sub(1) as usize).min(total - 1);
        if let Some(pos) = lanes
            .iter()
            .position(|lane| matches!(lane, InstrumentLane::Instrument(i) if *i == sel))
        {
            return pos;
        }
        if let Some(gi) = module.instrument_group_at(sel) {
            if let Some(pos) = lanes
                .iter()
                .position(|lane| matches!(lane, InstrumentLane::Group(g) if *g == gi))
            {
                return pos;
            }
        }
        0
    }

    pub(super) fn ensure_instrument_scroll(&mut self) {
        let (total, focus) = {
            let eng = self.lock();
            let total = eng.module.instrument_lanes().len().max(1);
            let focus = self.sidebar_instrument_focus_lane(&eng.module);
            (total, focus)
        };
        self.side_instr_scroll = visible_scroll_offset(
            self.side_instr_scroll,
            focus,
            total,
            SIDEBAR_INSTRUMENTS_VISIBLE,
        );
    }

    /// Mouse-wheel scrolling on the INSTRUMENTS sidebar. Moves selection
    /// through visible instruments; once selection reaches an edge, remaining
    /// steps scroll the lane viewport so collapsed group headers above the
    /// first visible instrument stay reachable.
    pub fn wheel_instrument_list(&mut self, steps: i32, visible_rows: usize) -> bool {
        if steps == 0 {
            return false;
        }
        let visible = visible_rows.max(1);
        let (vis_ins, total_lanes) = {
            let eng = self.lock();
            (
                eng.module.visible_instruments(),
                eng.module.instrument_lanes().len().max(1),
            )
        };
        if vis_ins.is_empty() {
            self.set_status("All instruments are collapsed - expand a group header");
            return true;
        }
        let selected_idx = self.current_instrument_number().saturating_sub(1) as usize;
        let (next_idx, leftover) =
            if let Some(pos) = vis_ins.iter().position(|&i| i == selected_idx) {
                let target = (pos as i32 + steps).clamp(0, vis_ins.len() as i32 - 1);
                let leftover = steps - (target - pos as i32);
                (Some(vis_ins[target as usize]), leftover)
            } else if steps >= 0 {
                let at_edge = !vis_ins.iter().any(|&i| i > selected_idx);
                let next = vis_ins
                    .iter()
                    .copied()
                    .find(|&i| i > selected_idx)
                    .unwrap_or(*vis_ins.last().unwrap());
                (Some(next), if at_edge { steps } else { 0 })
            } else {
                let at_edge = !vis_ins.iter().any(|&i| i < selected_idx);
                let next = vis_ins
                    .iter()
                    .rev()
                    .copied()
                    .find(|&i| i < selected_idx)
                    .unwrap_or(vis_ins[0]);
                (Some(next), if at_edge { steps } else { 0 })
            };

        let mut changed = false;
        if let Some(next_idx) = next_idx {
            if next_idx != selected_idx {
                self.select_instrument((next_idx + 1) as u16);
                changed = true;
            }
        }
        if changed {
            let focus = {
                let eng = self.lock();
                self.sidebar_instrument_focus_lane(&eng.module)
            };
            self.side_instr_scroll =
                visible_scroll_offset(self.side_instr_scroll, focus, total_lanes, visible);
        }
        if leftover != 0 {
            let max_scroll = total_lanes.saturating_sub(visible);
            let cur = self.side_instr_scroll.min(max_scroll);
            let next_scroll = (cur as i32 + leftover).clamp(0, max_scroll as i32) as usize;
            if next_scroll != self.side_instr_scroll {
                self.side_instr_scroll = next_scroll;
                changed = true;
            }
        }
        changed
    }

    /// Resolve the sidebar instrument selection (Shift range + Ctrl picks, or
    /// the focused instrument) to sorted 0-based slot indices.
    pub fn instrument_selection_within(&self, total: usize) -> Vec<usize> {
        let total = total.min(MAX_INSTRUMENTS);
        if total == 0 {
            return Vec::new();
        }
        let mut out: Vec<usize> = Vec::new();
        if let Some((a, b)) = self.instrument_sel {
            let lo = a.min(b).min(total - 1);
            let hi = a.max(b).min(total - 1);
            out.extend(lo..=hi);
        }
        for &i in &self.instrument_multi {
            if i < total && !out.contains(&i) {
                out.push(i);
            }
        }
        if out.is_empty() {
            out.push((self.selected_instrument.saturating_sub(1) as usize).min(total - 1));
        }
        out.sort_unstable();
        out
    }

    /// Store a normalized selection set. Contiguous multi-selections become
    /// `instrument_sel` (so Ctrl+G can group them); discontiguous ones live in
    /// `instrument_multi`. `focus` is the newly clicked row (or a removed one,
    /// in which case the nearest remaining member becomes focused).
    fn set_instrument_selection_set(&mut self, set: &[usize], focus: usize, total: usize) {
        let mut sorted: Vec<usize> = set.iter().copied().filter(|&i| i < total).collect();
        sorted.sort_unstable();
        sorted.dedup();
        self.selected_instrument_group = None;
        self.selected_group = None;
        self.instrument_sel = None;
        self.instrument_multi.clear();
        if sorted.is_empty() {
            return;
        }
        if sorted.len() == 1 {
            self.apply_instrument_selection((sorted[0] + 1) as u16);
            return;
        }
        let lo = sorted[0];
        let hi = *sorted.last().unwrap();
        if hi - lo + 1 == sorted.len() {
            self.instrument_sel = Some((lo, hi));
        } else {
            self.instrument_multi = sorted.clone();
        }
        let focus = if sorted.contains(&focus) {
            focus
        } else {
            sorted
                .iter()
                .copied()
                .min_by_key(|&i| (i as isize - focus as isize).unsigned_abs())
                .unwrap_or(lo)
        };
        self.apply_instrument_selection((focus + 1) as u16);
    }

    /// Extend the sidebar instrument range selection (Shift+click). Keeps the
    /// original anchor so repeated Shift-clicks adjust one endpoint; replaces
    /// any Ctrl-picked rows.
    pub fn extend_instrument_selection(&mut self, idx: usize) {
        let total = self
            .lock()
            .module
            .instruments
            .len()
            .min(MAX_INSTRUMENTS)
            .max(1);
        let idx = idx.min(total - 1);
        let anchor = self
            .instrument_sel
            .map(|(a, _)| a)
            .unwrap_or(self.selected_instrument.saturating_sub(1) as usize)
            .min(total - 1);
        self.selected_instrument_group = None;
        self.selected_group = None;
        self.instrument_multi.clear();
        self.instrument_sel = Some((anchor, idx));
        self.apply_instrument_selection((idx + 1) as u16);
        let (lo, hi) = if anchor <= idx {
            (anchor, idx)
        } else {
            (idx, anchor)
        };
        self.set_status(format!(
            "Instruments {:02X}-{:02X} selected - Ctrl+G groups, Del removes (F3)",
            lo + 1,
            hi + 1
        ));
    }

    /// Ctrl+click an instrument row: toggle it in the multi-selection so any
    /// set of instruments can be cherry-picked (e.g. for Del/removal).
    pub fn toggle_instrument_pick(&mut self, idx: usize) {
        let total = self.lock().module.instruments.len().min(MAX_INSTRUMENTS);
        if total == 0 {
            return;
        }
        let idx = idx.min(total - 1);
        let mut set = self.instrument_selection_within(total);
        if set.contains(&idx) {
            if set.len() == 1 {
                self.set_instrument_selection_set(&set, idx, total);
                self.set_status(format!(
                    "Instrument {:02X} selected - Ctrl-click other rows to multi-select",
                    idx + 1
                ));
                return;
            }
            set.retain(|&i| i != idx);
        } else {
            set.push(idx);
        }
        set.sort_unstable();
        self.set_instrument_selection_set(&set, idx, total);
        if set.len() >= 2 {
            self.set_status(format!(
                "{} instruments selected - Ctrl-click toggles, Del removes",
                set.len()
            ));
        } else {
            self.set_status(format!(
                "Instrument {:02X} selected - Ctrl-click adds more",
                set[0] + 1
            ));
        }
    }

    /// Create an instrument group covering the contiguous sidebar selection
    /// (or the selected instrument when nothing is multi-selected).
    pub fn create_instrument_group(&mut self) {
        let total = self
            .lock()
            .module
            .instruments
            .len()
            .min(MAX_INSTRUMENTS)
            .max(1);
        let selection = self.instrument_selection_within(total);
        let i0 = selection[0];
        let i1 = *selection.last().unwrap();
        if selection.len() > 1 && i1 - i0 + 1 != selection.len() {
            self.set_status("Instrument group needs a contiguous selection - Shift-click a range");
            return;
        }
        let result = {
            let mut eng = self.lock();
            if let Some(other) = eng.module.instrument_groups.iter().find(|g| {
                let end = g.start.saturating_add(g.count);
                i0 < end && i1 + 1 > g.start
            }) {
                Err(format!(
                    "Selection overlaps group '{}' - ungroup it first",
                    other.name
                ))
            } else if eng.module.instrument_groups.len() >= MAX_INSTRUMENT_GROUPS {
                Err(format!(
                    "Instrument group limit reached ({MAX_INSTRUMENT_GROUPS})"
                ))
            } else {
                let mut n = 1usize;
                let name = loop {
                    let candidate = format!("GROUP {n}");
                    if !eng
                        .module
                        .instrument_groups
                        .iter()
                        .any(|g| g.name.eq_ignore_ascii_case(&candidate))
                    {
                        break candidate;
                    }
                    n += 1;
                };
                let before = eng.module.clone();
                let start = i0;
                let count = i1 - i0 + 1;
                eng.module.instrument_groups.push(InstrumentGroup {
                    name: name.clone(),
                    start,
                    count,
                    collapsed: false,
                });
                eng.module.sanitize_instrument_groups();
                let idx = eng
                    .module
                    .instrument_groups
                    .iter()
                    .position(|g| g.start == start && g.count == count && g.name == name)
                    .unwrap_or(0);
                eng.module.modified = true;
                Ok((before, idx, name, start, count))
            }
        };
        match result {
            Ok((before, idx, name, start, count)) => {
                self.record_module_undo_labeled(before, "group instruments");
                self.instrument_sel = None;
                self.instrument_multi.clear();
                self.selected_instrument_group = Some(idx);
                self.ensure_instrument_scroll();
                self.set_status(format!(
                    "Grouped I{:02X}-I{:02X} as '{}' (Enter fold, R rename, Del ungroup)",
                    start + 1,
                    start + count,
                    name
                ));
            }
            Err(msg) => self.set_status(msg),
        }
    }

    /// Click a sidebar instrument-group header: single click selects it; a
    /// second click within 400 ms opens the rename prompt directly from the
    /// INSTRUMENTS list (works from every screen, no F3 switch required).
    pub fn click_instrument_group_header(&mut self, idx: usize) {
        let now = Instant::now();
        let double = self
            .last_instrument_group_click
            .take()
            .is_some_and(|(gi, t)| {
                gi == idx && now.duration_since(t) <= Duration::from_millis(400)
            });
        if double {
            self.select_instrument_group(idx);
            self.open_rename_instrument_group();
            return;
        }
        self.last_instrument_group_click = Some((idx, now));
        self.select_instrument_group(idx);
    }

    pub fn select_instrument_group(&mut self, idx: usize) {
        let info = {
            let eng = self.lock();
            eng.module
                .instrument_groups
                .get(idx)
                .map(|g| (g.name.clone(), g.start, g.count, g.collapsed))
        };
        let Some((name, start, count, collapsed)) = info else {
            self.selected_instrument_group = None;
            return;
        };
        self.selected_instrument_group = Some(idx);
        self.instrument_sel = None;
        self.instrument_multi.clear();
        self.selected_group = None;
        self.ensure_instrument_scroll();
        let keys = if self.screen == Screen::Instrument {
            "dbl-click/R rename, Enter fold, Del ungroup"
        } else {
            "dbl-click rename; arrow folds; F3 for keys"
        };
        self.set_status(format!(
            "Group '{}' I{:02X}-I{:02X} ({}): {}",
            name,
            start + 1,
            start + count,
            if collapsed { "collapsed" } else { "expanded" },
            keys
        ));
    }

    pub fn toggle_instrument_group(&mut self, idx: usize) {
        let info = {
            let mut eng = self.lock();
            let Some(g) = eng.module.instrument_groups.get_mut(idx) else {
                return;
            };
            g.collapsed = !g.collapsed;
            let g = &eng.module.instrument_groups[idx];
            (g.name.clone(), g.start, g.count, g.collapsed)
        };
        let (name, start, count, collapsed) = info;
        self.instrument_sel = None;
        self.instrument_multi.clear();
        self.ensure_instrument_scroll();
        self.set_status(format!(
            "Group '{}' {} (I{:02X}-I{:02X})",
            name,
            if collapsed { "collapsed" } else { "expanded" },
            start + 1,
            start + count
        ));
    }

    /// Collapse/expand the selected instrument group or the group containing
    /// the selected instrument.
    pub fn toggle_current_instrument_group(&mut self) {
        if let Some(idx) = self.selected_instrument_group {
            let valid = self.lock().module.instrument_groups.get(idx).is_some();
            if valid {
                self.toggle_instrument_group(idx);
                return;
            }
            self.selected_instrument_group = None;
        }
        let idx = self
            .lock()
            .module
            .instrument_group_at(self.selected_instrument.saturating_sub(1) as usize);
        if let Some(idx) = idx {
            self.toggle_instrument_group(idx);
        } else {
            self.set_status("No instrument group at selected instrument");
        }
    }

    pub fn remove_instrument_group(&mut self, idx: usize) {
        let result = {
            let mut eng = self.lock();
            if idx >= eng.module.instrument_groups.len() {
                None
            } else {
                let before = eng.module.clone();
                let group = eng.module.instrument_groups.remove(idx);
                eng.module.modified = true;
                Some((before, group))
            }
        };
        let Some((before, group)) = result else {
            self.selected_instrument_group = None;
            self.set_status("No instrument group selected");
            return;
        };
        self.record_module_undo_labeled(before, "ungroup instruments");
        self.selected_instrument_group = None;
        self.instrument_sel = None;
        self.instrument_multi.clear();
        self.ensure_instrument_scroll();
        self.set_status(format!(
            "Ungrouped '{}' (I{:02X}-I{:02X} kept)",
            group.name,
            group.start + 1,
            group.start + group.count
        ));
    }

    pub fn remove_selected_instrument_group(&mut self) {
        if let Some(idx) = self.selected_instrument_group {
            self.remove_instrument_group(idx);
        } else {
            self.set_status("No instrument group selected");
        }
    }

    pub fn open_rename_instrument_group(&mut self) {
        let Some(idx) = self.selected_instrument_group else {
            self.set_status("No instrument group selected");
            return;
        };
        let info = {
            let eng = self.lock();
            eng.module
                .instrument_groups
                .get(idx)
                .map(|g| (g.name.clone(), g.start, g.start + g.count))
        };
        let Some((name, start, end)) = info else {
            self.selected_instrument_group = None;
            return;
        };
        self.dialog = Some(Dialog::Prompt {
            title: format!("Instrument group name (I{:02X}-I{:02X})", start + 1, end),
            value: name,
            action: PromptAction::RenameInstrumentGroup(idx),
            max_len: MAX_GROUP_NAME_CHARS,
            help: "Enter = accept   Esc = cancel".into(),
        });
    }

    fn instrument_slot_label(module: &Module, slot: usize) -> String {
        let name = module
            .instruments
            .get(slot)
            .map(|ins| {
                if !ins.name.is_empty() {
                    ins.name.clone()
                } else if let Some(s) = ins.samples.iter().find(|s| !s.name.is_empty()) {
                    s.name.clone()
                } else if ins.has_samples() {
                    "(unnamed)".to_string()
                } else {
                    "--".to_string()
                }
            })
            .unwrap_or_else(|| "--".to_string());
        let short: String = name.chars().take(18).collect();
        format!("I{:02X} '{}'", slot + 1, short)
    }

    /// Commit a sidebar drop: move the instrument to the drop boundary and
    /// group, remapping pattern/GRID references and recording one undo step.
    pub(crate) fn apply_instrument_drop(
        &mut self,
        from: usize,
        target: Option<InstrumentDropTarget>,
    ) {
        let Some(target) = target else {
            self.set_status("Instrument move cancelled");
            return;
        };
        let (before, from_label, target_name) = {
            let eng = self.lock();
            let from_label = Self::instrument_slot_label(&eng.module, from);
            let target_name = target
                .group
                .and_then(|gi| eng.module.instrument_groups.get(gi))
                .map(|g| g.name.clone());
            (eng.module.clone(), from_label, target_name)
        };
        self.stop_preview_if_active();
        let res = {
            let mut eng = self.lock();
            let res = eng
                .module
                .move_instrument_slot(from, target.insert_before, target.group);
            if res.as_ref().is_ok_and(|mv| mv.changed) {
                // Slot numbers changed and pattern/GRID references were
                // remapped; stop transport so live channels do not keep old
                // slot numbers.
                eng.stop();
            }
            res
        };
        match res {
            Ok(mv) if mv.changed => {
                self.clear_live_record_state();
                self.preview_active = false;
                self.sample_preview_active = false;
                self.pattern_preview_active = false;
                self.preview_note = None;
                self.midi_preview_owned = false;
                self.record_module_undo_labeled(before, "move instrument");
                let map = &mv.slot_map;
                let map_num = |n: u16| -> u16 {
                    let idx = n as usize;
                    if idx > 0 && idx < map.len() {
                        map[idx]
                    } else {
                        n
                    }
                };
                self.selected_instrument =
                    map_num(self.selected_instrument).clamp(1, MAX_INSTRUMENTS as u16);
                if let Some(paint) = self.grid.paint {
                    self.grid.paint = Some(map_num(paint));
                }
                self.selected_instrument_group = None;
                self.instrument_sel = None;
                self.instrument_multi.clear();
                self.last_instrument_click = None;
                self.last_instrument_group_click = None;
                self.grid.palette_popup = None;
                self.grid.note_picker = None;
                self.ensure_instrument_scroll();
                let dest = match target_name {
                    Some(name) => format!(" in group '{}'", name),
                    None => " (ungrouped)".to_string(),
                };
                self.set_status(format!(
                    "Moved {} to I{:02X}{}",
                    from_label,
                    mv.new_slot + 1,
                    dest
                ));
            }
            Ok(_) => self.set_status("Instrument is already in that position/group"),
            Err(msg) => self.set_status(msg),
        }
    }

    /// Step the selected instrument to the previous/next *visible* sidebar
    /// instrument, wrapping around (skips members of collapsed groups).
    pub fn step_instrument(&mut self, delta: isize) {
        let visible = self.lock().module.visible_instruments();
        if visible.is_empty() {
            self.set_status("All instruments are collapsed - expand a group header to browse");
            return;
        }
        let cur = (self.selected_instrument.saturating_sub(1) as usize).min(MAX_INSTRUMENTS - 1);
        let next = if let Some(pos) = visible.iter().position(|&i| i == cur) {
            let n = (pos as isize + delta).rem_euclid(visible.len() as isize) as usize;
            visible[n]
        } else if delta >= 0 {
            visible
                .iter()
                .copied()
                .find(|&i| i > cur)
                .unwrap_or(visible[0])
        } else {
            visible
                .iter()
                .rev()
                .copied()
                .find(|&i| i < cur)
                .unwrap_or(*visible.last().unwrap())
        };
        self.select_instrument((next + 1) as u16);
    }
}
