//! Horizontal 16-step `LOOM3 ACID` GRID operations and live Loom3 knob edits.

use super::*;
use crate::grid::{self, AcidGate};
use crate::synth::SoundParam;

impl App {
    /// True when the active GRID should render as the horizontal 16-step
    /// `LOOM3 ACID` sequencer (auto-on for 1-column Loom3 GRIDs unless the user
    /// toggled back to vertical `STEP` view).
    pub fn grid_acid_view_active(&self, module: &Module) -> bool {
        let Some(grid_idx) = Self::active_grid_index(module, self.grid.index) else {
            return false;
        };
        let grid = &module.grids[grid_idx];
        if let Some((idx, forced)) = self.grid.acid_view_override {
            if idx == grid_idx {
                return forced && !grid.columns.is_empty() && grid::grid_has_acid(module, grid);
            }
        }
        grid::grid_is_acid(module, grid)
    }

    /// Column index controlled by the `LOOM3 ACID` horizontal view (first
    /// Loom3 column, usually 0).
    pub fn grid_acid_column(&self, module: &Module) -> Option<usize> {
        let grid_idx = Self::active_grid_index(module, self.grid.index)?;
        let grid = &module.grids[grid_idx];
        grid.columns
            .iter()
            .position(|&ins| grid::is_acid_instrument(module, ins))
    }

    /// Create a fresh Loom3 Classic instrument + 1-channel acid GRID.
    pub fn create_grid_loom3_acid(&mut self) {
        self.create_grid_loom3_preset(0);
    }

    /// Create a fresh LOOM3 instrument + 1-channel acid GRID from a featured
    /// preset card in `grid::LOOM3_FEATURED_PRESETS`.
    pub fn create_grid_loom3_preset(&mut self, card_idx: usize) {
        let target = self.grid.target_channel;
        let card = &grid::LOOM3_FEATURED_PRESETS[card_idx % grid::LOOM3_FEATURED_PRESETS.len()];
        let (before, res) = {
            let mut eng = self.lock();
            let before = eng.module.clone();
            let res = grid::create_loom3_acid_featured(&mut eng.module, target, card_idx);
            if res.is_ok() {
                eng.ensure_channel_state();
            }
            (before, res)
        };
        self.finish_create_grid_loom3(before, res, card.preset_name);
    }

    fn create_grid_loom3_with_preset(
        &mut self,
        preset_name: &str,
        params: crate::synth::SoundParams,
    ) {
        let target = self.grid.target_channel;
        let (before, res) = {
            let mut eng = self.lock();
            let before = eng.module.clone();
            let res =
                grid::create_loom3_acid_with_preset(&mut eng.module, target, preset_name, params);
            if res.is_ok() {
                eng.ensure_channel_state();
            }
            (before, res)
        };
        self.finish_create_grid_loom3(before, res, preset_name);
    }

    fn finish_create_grid_loom3(
        &mut self,
        before: Module,
        res: Result<usize, String>,
        preset_name: &str,
    ) {
        match res {
            Ok(grid_idx) => {
                self.grid.setup_error = None;
                self.stop_grid_preview_if_active();
                self.record_module_undo_labeled(before, "create LOOM3 ACID grid");
                self.dialog = None;
                self.grid.index = grid_idx;
                self.grid.setup_mode = false;
                self.grid.row = 0;
                self.grid.col = 0;
                self.grid.page = 0;
                self.grid.col_scroll = 0;
                self.grid.target_channel = None;
                self.grid.sel = None;
                self.grid.clip = None;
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
                self.grid.acid_view_override = Some((grid_idx, true));
                self.grid.acid_knob_drag = None;
                self.grid.acid_note_drag = None;
                self.grid.acid_lock_before = None;
                self.selected_group = None;
                self.selected_instrument_group = None;
                self.instrument_sel = None;
                self.instrument_multi.clear();
                let (ch, ins) = {
                    let eng = self.lock();
                    eng.module
                        .grids
                        .get(grid_idx)
                        .map(|g| (g.base_channel + 1, g.columns.first().copied().unwrap_or(1)))
                        .unwrap_or((1, 1))
                };
                self.selected_instrument = ins;
                self.set_status(format!(
                    "{preset_name} created on CH{:02} (I{:02X}) - click RAND, Space to play",
                    ch, ins
                ));
            }
            Err(msg) => self.grid_creation_failed(msg),
        }
    }

    /// Open the full LOOM3 preset list from GRID setup to create a new
    /// 1-channel acid GRID using any built-in or custom preset.
    pub fn open_grid_loom3_preset_picker(&mut self) {
        let user_presets = crate::preset_store::load_presets();
        self.grid.acid_presets = user_presets.clone();
        let state = GridAcidPresetState::for_new_grid(user_presets);
        self.dialog = Some(Dialog::GridAcidPreset(state));
    }

    /// Switch the active Loom3 GRID between horizontal `ACID` and vertical `STEP` views.
    pub fn grid_toggle_acid_view(&mut self) {
        let info = {
            let eng = self.lock();
            Self::active_grid_index(&eng.module, self.grid.index).map(|gi| {
                let has_acid = grid::grid_has_acid(&eng.module, &eng.module.grids[gi]);
                let active = self.grid_acid_view_active(&eng.module);
                (gi, has_acid, active)
            })
        };
        let Some((gi, has_acid, active)) = info else {
            return;
        };
        if !has_acid {
            self.set_status("Assign a Loom3 instrument to use ACID view");
            return;
        }
        let next = !active;
        self.grid.acid_view_override = Some((gi, next));
        self.grid.acid_knob_drag = None;
        self.grid.acid_note_drag = None;
        self.grid.acid_lock_before = None;
        self.set_status(if next {
            "GRID view: LOOM3 ACID (16 horizontal steps)"
        } else {
            "GRID view: STEP (vertical columns)"
        });
    }

    fn grid_acid_context(&self) -> Option<(usize, usize, usize, usize, usize)> {
        let eng = self.lock();
        let gi = Self::active_grid_index(&eng.module, self.grid.index)?;
        let col = self.grid_acid_column(&eng.module)?;
        let (pat_idx, rows) =
            Self::grid_pattern_info(&eng.module, self.selected_order, self.pattern.edit);
        let pages = grid::page_count(rows);
        let page = self.grid.page.min(pages - 1);
        Some((gi, col, pat_idx, page, rows))
    }

    pub(crate) fn grid_acid_apply_param(&mut self, param: SoundParam, val: i32) -> bool {
        let mut eng = self.lock();
        let Some(gi) = Self::active_grid_index(&eng.module, self.grid.index) else {
            return false;
        };
        let Some(col) = self.grid_acid_column(&eng.module) else {
            return false;
        };
        let ins_num = eng.module.grids[gi].columns[col];
        let Some((smp_idx, _)) = grid::acid_instrument_patch(&eng.module, ins_num) else {
            return false;
        };
        let Some(ins) = eng.module.instruments.get_mut((ins_num - 1) as usize) else {
            return false;
        };
        let Some(smp) = ins.samples.get_mut(smp_idx) else {
            return false;
        };
        let Some(recipe) = smp.generator.as_deref_mut() else {
            return false;
        };
        let before = recipe.acid;
        recipe.set_param(param, val);
        if recipe.acid == before {
            return false;
        }
        eng.module.modified = true;
        true
    }

    pub fn grid_acid_wave_toggle(&mut self) {
        let (before, cur) = {
            let eng = self.lock();
            let Some(gi) = Self::active_grid_index(&eng.module, self.grid.index) else {
                return;
            };
            let Some(col) = self.grid_acid_column(&eng.module) else {
                return;
            };
            let ins_num = eng.module.grids[gi].columns[col];
            let Some((_, patch)) = grid::acid_instrument_patch(&eng.module, ins_num) else {
                return;
            };
            (eng.module.clone(), patch.waveform)
        };
        let next = if cur == 0 { 1 } else { 0 };
        if self.grid_acid_apply_param(SoundParam::AcidWave, next) {
            self.record_module_undo_labeled(before, "LOOM3 wave");
            self.set_status(format!(
                "LOOM3 waveform: {}",
                crate::acid::ACID_WAVEFORMS[next as usize]
            ));
        }
    }

    pub fn grid_acid_tune_step(&mut self, delta: i32) {
        let (before, cur) = {
            let eng = self.lock();
            let Some(gi) = Self::active_grid_index(&eng.module, self.grid.index) else {
                return;
            };
            let Some(col) = self.grid_acid_column(&eng.module) else {
                return;
            };
            let ins_num = eng.module.grids[gi].columns[col];
            let Some((_, patch)) = grid::acid_instrument_patch(&eng.module, ins_num) else {
                return;
            };
            (eng.module.clone(), patch.tuning as i32)
        };
        let next = (cur + delta).clamp(-24, 24);
        if next != cur && self.grid_acid_apply_param(SoundParam::AcidTuning, next) {
            self.record_module_undo_labeled(before, "LOOM3 tune");
            self.set_status(format!("LOOM3 tune: {:+} st", next));
        }
    }

    /// Current acid patch + layer name of the active LOOM3 GRID instrument.
    fn grid_acid_patch_and_name(&self) -> Option<(crate::model::AcidPatch, String)> {
        let eng = self.lock();
        let gi = Self::active_grid_index(&eng.module, self.grid.index)?;
        let col = self.grid_acid_column(&eng.module)?;
        let ins_num = eng.module.grids.get(gi)?.columns.get(col).copied()?;
        let (smp_idx, patch) = grid::acid_instrument_patch(&eng.module, ins_num)?;
        let name = eng
            .module
            .instruments
            .get((ins_num.saturating_sub(1)) as usize)?
            .samples
            .get(smp_idx)?
            .name
            .clone();
        Some((patch, name))
    }

    /// Open the LOOM3 preset picker for the horizontal ACID view, starting on
    /// the preset currently loaded in the active instrument.
    pub fn open_grid_acid_preset_picker(&mut self) {
        if self.grid_acid_context().is_none() {
            self.set_status("Activate the LOOM3 ACID view first (STEP toggles back)");
            return;
        }
        let Some((patch, fallback)) = self.grid_acid_patch_and_name() else {
            self.set_status("No LOOM3 instrument in the active column");
            return;
        };
        let user_presets = crate::preset_store::load_presets();
        let lookup = crate::preset_store::acid_preset_lookup(&patch, &fallback, &user_presets);
        let mut state = GridAcidPresetState::with_presets(user_presets.clone());
        if let Some(pos) = lookup.position {
            state.select(pos, crate::ui::layout::GRID_ACID_PRESET_VISIBLE);
        }
        self.grid.acid_presets = user_presets;
        self.dialog = Some(Dialog::GridAcidPreset(state));
    }

    /// Step to the previous/next LOOM3 preset (built-in + custom) directly from
    /// the header arrows, applying it as one undoable change.
    pub fn grid_acid_cycle_preset(&mut self, delta: i32) {
        let Some((patch, fallback)) = self.grid_acid_patch_and_name() else {
            self.set_status("Activate the LOOM3 ACID view first (STEP toggles back)");
            return;
        };
        // Cycle the same cached built-in + custom list the header displays.
        let lookup =
            crate::preset_store::acid_preset_lookup(&patch, &fallback, &self.grid.acid_presets);
        let total = lookup.entries.len();
        if total == 0 {
            return;
        }
        let pos = match lookup.position {
            Some(cur) => (cur as i32 + delta).rem_euclid(total as i32) as usize,
            None if delta >= 0 => 0,
            None => total - 1,
        };
        let idx = lookup.entries[pos];
        self.grid_acid_preset_apply(idx);
    }

    /// Open the LOOM3 preset list to create a standalone Loom3 instrument
    /// from the chosen built-in or custom preset (Add Instrument -> Loom3).
    pub fn open_add_loom3_instrument_picker(&mut self) {
        let cur = (self.current_instrument_number() - 1) as usize;
        let target = {
            let eng = self.lock();
            if eng
                .module
                .instruments
                .get(cur)
                .is_some_and(Self::instrument_is_empty)
            {
                Some(cur)
            } else {
                Self::first_empty_instrument_except(&eng.module, Some(cur))
            }
        };
        let user_presets = crate::preset_store::load_presets();
        self.grid.acid_presets = user_presets.clone();
        let mut state = GridAcidPresetState::for_new_instrument(user_presets, target);
        if target.is_none() {
            state.message = "All 255 instruments are in use".into();
        }
        self.dialog = Some(Dialog::GridAcidPreset(state));
    }

    fn set_loom3_picker_error(&mut self, msg: impl Into<String>) {
        if let Some(Dialog::GridAcidPreset(st)) = self.dialog.as_mut() {
            st.message = msg.into();
        }
    }

    fn create_loom3_instrument_from_preset(
        &mut self,
        name: String,
        params: crate::synth::SoundParams,
        target: Option<usize>,
    ) {
        let Some(slot) = target else {
            self.set_loom3_picker_error("All 255 instruments are in use");
            return;
        };
        let layer_name: String = name.chars().take(22).collect();
        let before = {
            let mut eng = self.lock();
            if eng
                .module
                .instruments
                .get(slot)
                .is_none_or(|ins| !ins.is_unused_slot())
            {
                drop(eng);
                self.set_loom3_picker_error(format!("Slot I{:02X} is no longer free", slot + 1));
                return;
            }
            let before = eng.module.clone();
            let mut ins = Instrument::default();
            ins.name = layer_name.clone();
            let sample = crate::synth::generate_sound(&params, &layer_name);
            ins.sample_map = [0; 96];
            ins.samples.push(sample);
            eng.module.instruments[slot] = ins;
            eng.module.modified = true;
            before
        };
        self.record_module_undo_labeled(before, "Add LOOM3 instrument");
        self.dialog = None;
        self.apply_instrument_selection((slot + 1) as u16);
        self.selected_sample = 0;
        self.sample.wave_sel = None;
        self.instrument.env_point_sel = None;
        self.instrument.selected_field = None;
        self.instrument.num_edit = None;
        self.set_status(format!("Created LOOM3 '{}' in I{:02X}", name, slot + 1));
    }

    pub fn grid_acid_preset_cancel(&mut self) {
        if matches!(self.dialog, Some(Dialog::GridAcidPreset(_))) {
            self.dialog = None;
            self.set_status("LOOM3 preset picker closed");
        }
    }

    /// Apply a built-in or custom LOOM3 preset to the GRID's acid instrument.
    pub fn grid_acid_preset_apply(&mut self, idx: usize) {
        let target = match self.dialog.as_ref() {
            Some(Dialog::GridAcidPreset(st)) => st.target,
            _ => crate::ui::app::AcidPresetTarget::Grid,
        };
        let user_presets = match self.dialog.as_ref() {
            Some(Dialog::GridAcidPreset(st)) => st.user_presets.clone(),
            _ => self.grid.acid_presets.clone(),
        };
        self.grid.acid_presets = user_presets.clone();
        let Some((name, params)) = crate::preset_store::resolve_preset(idx, &user_presets) else {
            if let Some(Dialog::GridAcidPreset(st)) = self.dialog.as_mut() {
                st.message = "Preset not found".into();
            }
            return;
        };
        if params.model != crate::synth::SoundModel::Acid {
            self.set_loom3_picker_error("Not a LOOM3 preset");
            return;
        }
        if let crate::ui::app::AcidPresetTarget::NewInstrument { instrument } = target {
            self.create_loom3_instrument_from_preset(name, params, instrument);
            return;
        }
        if target == crate::ui::app::AcidPresetTarget::NewGrid {
            self.create_grid_loom3_with_preset(&name, params);
            return;
        }
        let before = {
            let mut eng = self.lock();
            let Some(gi) = Self::active_grid_index(&eng.module, self.grid.index) else {
                return;
            };
            let Some(col) = self.grid_acid_column(&eng.module) else {
                return;
            };
            let ins_num = eng.module.grids[gi].columns[col];
            let Some((smp_idx, _)) = grid::acid_instrument_patch(&eng.module, ins_num) else {
                return;
            };
            let before = eng.module.clone();
            let Some(ins) = eng.module.instruments.get_mut((ins_num - 1) as usize) else {
                return;
            };
            let Some(smp) = ins.samples.get_mut(smp_idx) else {
                return;
            };
            let (vol, pan, fine, rel) = (smp.volume, smp.panning, smp.finetune, smp.rel_note);
            // The layer name follows the applied preset (clipped to 22 chars by
            // generate_sound), and doubles as the edited-patch fallback label in
            // the header preset selector.
            let mut rebuilt = crate::synth::generate_sound(&params, &name);
            rebuilt.volume = vol;
            rebuilt.panning = pan;
            rebuilt.finetune = fine;
            rebuilt.rel_note = rel;
            rebuilt.generator = Some(Box::new(params));
            *smp = rebuilt;
            eng.module.modified = true;
            before
        };
        self.record_module_undo_labeled(before, "LOOM3 preset");
        self.dialog = None;
        self.set_status(format!("LOOM3 preset: {name}"));
    }

    pub fn grid_acid_toggle_lock_mode(&mut self) {
        self.grid.acid_lock_mode = !self.grid.acid_lock_mode;
        self.set_status(if self.grid.acid_lock_mode {
            "Acid lock lane: RES (Yxx)"
        } else {
            "Acid lock lane: CUT (Zxx)"
        });
    }

    pub fn grid_acid_toggle_accent(&mut self, step: usize) {
        let Some((gi, col, pat_idx, page, rows)) = self.grid_acid_context() else {
            return;
        };
        let step = step.min(grid::GRID_STEPS - 1);
        if grid::step_row(page, step) >= rows {
            return;
        }
        self.grid.row = step;
        self.grid.col = col;
        let (before, res) = {
            let mut eng = self.lock();
            let before = eng.module.patterns.get(pat_idx).cloned();
            let res = grid::toggle_cell_acid_accent(&mut eng.module, gi, pat_idx, col, page, step);
            (before, res)
        };
        match res {
            Some(on) => {
                if let Some(before) = before {
                    self.push_undo_labeled(pat_idx, &before, "acid accent");
                }
                self.set_status(format!(
                    "Step {:02} accent {}",
                    step + 1,
                    if on { "ON" } else { "OFF" }
                ));
            }
            None => self.set_status("Step has no note hit to accent"),
        }
    }

    pub fn grid_acid_toggle_slide(&mut self, step: usize) {
        let Some((gi, col, pat_idx, page, rows)) = self.grid_acid_context() else {
            return;
        };
        let step = step.min(grid::GRID_STEPS - 1);
        if grid::step_row(page, step) >= rows {
            return;
        }
        self.grid.row = step;
        self.grid.col = col;
        let (before, res) = {
            let mut eng = self.lock();
            let before = eng.module.patterns.get(pat_idx).cloned();
            let res = grid::toggle_cell_acid_slide(&mut eng.module, gi, pat_idx, col, page, step);
            (before, res)
        };
        match res {
            Some(on) => {
                if let Some(before) = before {
                    self.push_undo_labeled(pat_idx, &before, "acid slide");
                }
                self.set_status(format!(
                    "Step {:02} slide {}",
                    step + 1,
                    if on { "ON" } else { "OFF" }
                ));
            }
            None => self.set_status("Step has no note hit to slide"),
        }
    }

    pub fn grid_acid_cycle_octave(&mut self, step: usize) {
        let Some((gi, col, pat_idx, page, rows)) = self.grid_acid_context() else {
            return;
        };
        let step = step.min(grid::GRID_STEPS - 1);
        if grid::step_row(page, step) >= rows {
            return;
        }
        self.grid.row = step;
        self.grid.col = col;
        let (before, next_note) = {
            let mut eng = self.lock();
            let before = eng.module.patterns.get(pat_idx).cloned();
            let mut cur = grid::read_acid_step(&eng.module, gi, pat_idx, col, page, step);
            let root = eng.module.grids[gi].root_note(col) as i32;
            if cur.gate != AcidGate::Hit {
                cur.gate = AcidGate::Hit;
                cur.note = root.clamp(1, 96) as u8;
            } else {
                let rel = cur.note as i32 - root;
                let oct = if rel >= 6 {
                    1
                } else if rel <= -6 {
                    -1
                } else {
                    0
                };
                let target_oct = match oct {
                    0 => 1,
                    1 => -1,
                    _ => 0,
                };
                let delta = (target_oct - oct) * 12;
                cur.note = (cur.note as i32 + delta).clamp(1, 96) as u8;
            }
            let changed = grid::write_acid_step(&mut eng.module, gi, pat_idx, col, page, step, cur);
            (before.filter(|_| changed), cur.note)
        };
        if let Some(before) = before {
            self.push_undo_labeled(pat_idx, &before, "acid octave");
            self.set_status(format!(
                "Step {:02} -> {}",
                step + 1,
                note_to_string(next_note)
            ));
        }
    }

    pub fn grid_acid_cycle_gate(&mut self, step: usize) {
        self.grid_acid_set_gate_cycle(step, false);
    }

    pub fn grid_acid_set_gate_off(&mut self, step: usize) {
        self.grid_acid_set_gate_cycle(step, true);
    }

    fn grid_acid_set_gate_cycle(&mut self, step: usize, force_off: bool) {
        let Some((gi, col, pat_idx, page, rows)) = self.grid_acid_context() else {
            return;
        };
        let step = step.min(grid::GRID_STEPS - 1);
        if grid::step_row(page, step) >= rows {
            return;
        }
        self.grid.row = step;
        self.grid.col = col;
        let (before, gate, note) = {
            let mut eng = self.lock();
            let before = eng.module.patterns.get(pat_idx).cloned();
            let mut cur = grid::read_acid_step(&eng.module, gi, pat_idx, col, page, step);
            let next_gate = if force_off {
                AcidGate::Off
            } else {
                match cur.gate {
                    AcidGate::Hit => AcidGate::Tie,
                    AcidGate::Tie => AcidGate::Off,
                    AcidGate::Off => AcidGate::Hit,
                }
            };
            cur.gate = next_gate;
            if next_gate == AcidGate::Hit && !(1..=96).contains(&cur.note) {
                cur.note = eng.module.grids[gi].root_note(col);
            }
            let changed = grid::write_acid_step(&mut eng.module, gi, pat_idx, col, page, step, cur);
            (before.filter(|_| changed), next_gate, cur.note)
        };
        if let Some(before) = before {
            self.push_undo_labeled(pat_idx, &before, "acid gate");
            let label = match gate {
                AcidGate::Hit => note_to_string(note),
                AcidGate::Tie => "TIE".to_string(),
                AcidGate::Off => "OFF".to_string(),
            };
            self.set_status(format!("Step {:02} gate -> {}", step + 1, label));
        }
    }

    pub fn grid_acid_set_note(&mut self, step: usize, note: u8, record_undo: bool) {
        let Some((gi, col, pat_idx, page, rows)) = self.grid_acid_context() else {
            return;
        };
        let step = step.min(grid::GRID_STEPS - 1);
        if grid::step_row(page, step) >= rows {
            return;
        }
        let (before, snapped) = {
            let mut eng = self.lock();
            let before = eng.module.patterns.get(pat_idx).cloned();
            let snapped = eng
                .module
                .grid_snap_note(&eng.module.grids[gi], note.clamp(1, 96));
            let mut cur = grid::read_acid_step(&eng.module, gi, pat_idx, col, page, step);
            cur.gate = AcidGate::Hit;
            cur.note = snapped;
            let changed = grid::write_acid_step(&mut eng.module, gi, pat_idx, col, page, step, cur);
            (before.filter(|_| changed && record_undo), snapped)
        };
        if let Some(before) = before {
            self.push_undo_labeled(pat_idx, &before, "acid note");
        }
        self.grid.row = step;
        self.set_status(format!(
            "Step {:02} -> {}",
            step + 1,
            note_to_string(snapped)
        ));
    }

    pub fn grid_acid_step_note(&mut self, step: usize, delta_semis: i32) {
        let Some((gi, col, pat_idx, page, rows)) = self.grid_acid_context() else {
            return;
        };
        let step = step.min(grid::GRID_STEPS - 1);
        if grid::step_row(page, step) >= rows {
            return;
        }
        let (before, next_note) = {
            let mut eng = self.lock();
            let before = eng.module.patterns.get(pat_idx).cloned();
            let mut cur = grid::read_acid_step(&eng.module, gi, pat_idx, col, page, step);
            let grid_clone = eng.module.grids[gi].clone();
            let base = if cur.gate == AcidGate::Hit {
                cur.note
            } else {
                grid_clone.root_note(col)
            };
            let next = if delta_semis.abs() == 12 {
                (base as i32 + delta_semis).clamp(1, 96) as u8
            } else {
                let mut n = (base as i32 + delta_semis.signum()).clamp(1, 96) as u8;
                let mut guard = 0;
                while guard < 12 {
                    let s = eng.module.grid_snap_note(&grid_clone, n);
                    if s != base {
                        n = s;
                        break;
                    }
                    let cand = n as i32 + delta_semis.signum();
                    if !(1..=96).contains(&cand) {
                        break;
                    }
                    n = cand as u8;
                    guard += 1;
                }
                n
            };
            cur.gate = AcidGate::Hit;
            cur.note = next;
            let changed = grid::write_acid_step(&mut eng.module, gi, pat_idx, col, page, step, cur);
            (before.filter(|_| changed), next)
        };
        if let Some(before) = before {
            self.push_undo_labeled(pat_idx, &before, "acid pitch");
            self.set_status(format!(
                "Step {:02} -> {}",
                step + 1,
                note_to_string(next_note)
            ));
        }
    }

    pub fn grid_acid_set_lock(&mut self, step: usize, value: Option<u8>, record_undo: bool) {
        let Some((gi, col, pat_idx, page, rows)) = self.grid_acid_context() else {
            return;
        };
        let step = step.min(grid::GRID_STEPS - 1);
        if grid::step_row(page, step) >= rows {
            return;
        }
        let is_res = self.grid.acid_lock_mode;
        let before = {
            let mut eng = self.lock();
            let before = eng.module.patterns.get(pat_idx).cloned();
            let cur = grid::read_acid_step(&eng.module, gi, pat_idx, col, page, step);
            if cur.gate == AcidGate::Hit && cur.accent && cur.slide && value.is_some() {
                drop(eng);
                self.set_status(
                    "ACC+SLD uses both vol & FX slot - lock works on adjacent/tie step",
                );
                return;
            }
            let mut next = cur;
            if is_res {
                next.lock_res = value.map(|v| v.min(100));
                if value.is_some() {
                    next.lock_cutoff = None;
                }
            } else {
                next.lock_cutoff = value.map(|v| v.min(100));
                if value.is_some() {
                    next.lock_res = None;
                }
            }
            let changed =
                grid::write_acid_step(&mut eng.module, gi, pat_idx, col, page, step, next);
            before.filter(|_| changed && record_undo)
        };
        if let Some(before) = before {
            self.push_undo_labeled(pat_idx, &before, "acid lock");
        }
        let tag = if is_res { "RES Y" } else { "CUT Z" };
        match value {
            Some(v) => self.set_status(format!(
                "Step {:02} {}{:02X} ({}%)",
                step + 1,
                tag,
                v.min(100),
                v.min(100)
            )),
            None => self.set_status(format!("Step {:02} {} lock cleared", step + 1, tag)),
        }
    }

    pub fn grid_acid_toggle_accent_at_selected(&mut self, col: usize, row: usize) {
        let info = {
            let eng = self.lock();
            Self::active_grid_index(&eng.module, self.grid.index).and_then(|gi| {
                let grid = &eng.module.grids[gi];
                let &ins = grid.columns.get(col)?;
                if !grid::is_acid_instrument(&eng.module, ins) {
                    return None;
                }
                let (pat_idx, rows) =
                    Self::grid_pattern_info(&eng.module, self.selected_order, self.pattern.edit);
                let page = self.grid.page.min(grid::page_count(rows) - 1);
                Some((gi, pat_idx, page, rows))
            })
        };
        let Some((gi, pat_idx, page, rows)) = info else {
            self.set_status("Select a Loom3 step to toggle accent");
            return;
        };
        if grid::step_row(page, row) >= rows {
            return;
        }
        let (before, res) = {
            let mut eng = self.lock();
            let before = eng.module.patterns.get(pat_idx).cloned();
            let res = grid::toggle_cell_acid_accent(&mut eng.module, gi, pat_idx, col, page, row);
            (before, res)
        };
        if let Some(on) = res {
            if let Some(before) = before {
                self.push_undo_labeled(pat_idx, &before, "acid accent");
            }
            self.set_status(format!("Loom3 accent {}", if on { "ON" } else { "OFF" }));
        }
    }

    pub fn grid_acid_toggle_slide_at_selected(&mut self, col: usize, row: usize) {
        let info = {
            let eng = self.lock();
            Self::active_grid_index(&eng.module, self.grid.index).and_then(|gi| {
                let grid = &eng.module.grids[gi];
                let &ins = grid.columns.get(col)?;
                if !grid::is_acid_instrument(&eng.module, ins) {
                    return None;
                }
                let (pat_idx, rows) =
                    Self::grid_pattern_info(&eng.module, self.selected_order, self.pattern.edit);
                let page = self.grid.page.min(grid::page_count(rows) - 1);
                Some((gi, pat_idx, page, rows))
            })
        };
        let Some((gi, pat_idx, page, rows)) = info else {
            self.set_status("Select a Loom3 step to toggle slide");
            return;
        };
        if grid::step_row(page, row) >= rows {
            return;
        }
        let (before, res) = {
            let mut eng = self.lock();
            let before = eng.module.patterns.get(pat_idx).cloned();
            let res = grid::toggle_cell_acid_slide(&mut eng.module, gi, pat_idx, col, page, row);
            (before, res)
        };
        if let Some(on) = res {
            if let Some(before) = before {
                self.push_undo_labeled(pat_idx, &before, "acid slide");
            }
            self.set_status(format!("Loom3 slide {}", if on { "ON" } else { "OFF" }));
        }
    }

    pub fn grid_toggle_selected_accent(&mut self) {
        self.grid_acid_toggle_accent_at_selected(self.grid.col, self.grid.row);
    }

    pub fn grid_toggle_selected_slide(&mut self) {
        self.grid_acid_toggle_slide_at_selected(self.grid.col, self.grid.row);
    }

    pub fn grid_acid_rand(&mut self) {
        let Some((gi, _col, pat_idx, page, _)) = self.grid_acid_context() else {
            return;
        };
        self.grid.acid_seed = self.grid.acid_seed.wrapping_add(1).max(1);
        let seed = self.grid.acid_seed;
        let (before, changed) = {
            let mut eng = self.lock();
            let before = eng.module.patterns.get(pat_idx).cloned();
            let changed = grid::generate_acid_line(&mut eng.module, gi, pat_idx, page, seed);
            (before, changed)
        };
        if changed > 0 {
            if let Some(before) = before {
                self.push_undo_labeled(pat_idx, &before, "acid random line");
            }
            self.set_status(format!(
                "Generated acid line (page {}, seed #{seed})",
                page + 1
            ));
        }
    }

    pub fn grid_acid_mutate(&mut self) {
        let Some((gi, _col, pat_idx, page, _)) = self.grid_acid_context() else {
            return;
        };
        self.grid.acid_seed = self.grid.acid_seed.wrapping_add(7).max(1);
        let seed = self.grid.acid_seed;
        let (before, changed) = {
            let mut eng = self.lock();
            let before = eng.module.patterns.get(pat_idx).cloned();
            let changed = grid::mutate_acid_line(&mut eng.module, gi, pat_idx, page, seed);
            (before, changed)
        };
        if changed > 0 {
            if let Some(before) = before {
                self.push_undo_labeled(pat_idx, &before, "acid mutate");
            }
            self.set_status(format!("Mutated {changed} acid steps"));
        }
    }

    pub fn grid_acid_rotate(&mut self, delta: isize) {
        let Some((gi, _col, pat_idx, page, _)) = self.grid_acid_context() else {
            return;
        };
        let (before, changed) = {
            let mut eng = self.lock();
            let before = eng.module.patterns.get(pat_idx).cloned();
            let changed = grid::rotate_acid_page(&mut eng.module, gi, pat_idx, page, delta);
            (before, changed)
        };
        if changed > 0 {
            if let Some(before) = before {
                self.push_undo_labeled(pat_idx, &before, "acid rotate");
            }
            self.set_status(if delta < 0 {
                "Rotated acid page left"
            } else {
                "Rotated acid page right"
            });
        }
    }

    pub fn grid_acid_transpose(&mut self, semis: i32) {
        let Some((gi, _col, pat_idx, page, _)) = self.grid_acid_context() else {
            return;
        };
        let (before, changed, scale_step) = {
            let mut eng = self.lock();
            let before = eng.module.patterns.get(pat_idx).cloned();
            let scale_step = semis.abs() != 12
                && eng
                    .module
                    .grids
                    .get(gi)
                    .is_some_and(GridDevice::scale_snaps);
            let changed = grid::transpose_acid_page(&mut eng.module, gi, pat_idx, page, semis);
            (before, changed, scale_step)
        };
        if changed > 0 {
            if let Some(before) = before {
                self.push_undo_labeled(pat_idx, &before, "acid transpose");
            }
            if scale_step {
                self.set_status(format!(
                    "Transposed acid page {:+} scale step",
                    semis.signum()
                ));
            } else {
                self.set_status(format!("Transposed acid page {:+} st", semis));
            }
        }
    }

    pub fn grid_acid_clear_page(&mut self) {
        let Some((gi, _col, pat_idx, page, _)) = self.grid_acid_context() else {
            return;
        };
        let (before, changed) = {
            let mut eng = self.lock();
            let before = eng.module.patterns.get(pat_idx).cloned();
            let changed = grid::clear_acid_page(&mut eng.module, gi, pat_idx, page);
            (before, changed)
        };
        if changed > 0 {
            if let Some(before) = before {
                self.push_undo_labeled(pat_idx, &before, "acid clear page");
            }
            self.set_status(format!("Cleared acid page {}", page + 1));
        }
    }
}
