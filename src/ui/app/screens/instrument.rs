//! Instrument editor state and action handling.

use super::*;

/// Interaction state owned by the Instrument / layers screen.
pub struct InstrumentState {
    /// Active tab in the left instrument-level panel (envelope vs sample map).
    pub tab: InstrumentTab,
    pub env_edit: EnvKind,
    pub env_point_sel: Option<usize>,
    pub selected_field: Option<NumField>,
    pub num_edit: Option<NumEditState>,
    /// One module snapshot per numeric-field editing session.
    pub num_edit_undo_pushed: bool,
}

impl Default for InstrumentState {
    fn default() -> Self {
        Self {
            tab: InstrumentTab::Envelope,
            env_edit: EnvKind::Vol,
            env_point_sel: None,
            selected_field: None,
            num_edit: None,
            num_edit_undo_pushed: false,
        }
    }
}

impl App {
    /// Switch the instrument-level left panel between ENVELOPE and MAP,
    /// cancelling any in-progress drag that belongs to the hidden tab.
    pub fn instrument_set_tab(&mut self, idx: usize) {
        let tab = InstrumentTab::from_index(idx);
        self.instrument.tab = tab;
        if tab != InstrumentTab::Envelope {
            self.instrument.env_point_sel = None;
            if matches!(self.drag, DragState::EnvPoint { .. }) {
                self.drag = DragState::None;
            }
            self.drag_undo_pushed = false;
        }
        if tab != InstrumentTab::Map {
            self.sample.map_drag_active = false;
            self.sample.map_drag_moved = false;
            self.sample.map_drag_changed = false;
            self.sample.map_drag_before = None;
        }
    }

    pub(crate) fn handle_instrument_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::InstrumentExtend(idx) => self.extend_instrument_selection(idx),
            Action::InstrumentTogglePick(idx) => self.toggle_instrument_pick(idx),
            Action::RenameInstrument => self.open_rename_instrument(),
            Action::RenameSample => self.open_rename_sample(),
            Action::EnvSelect(kind) => {
                self.instrument_set_tab(0);
                self.instrument.env_edit = kind;
                self.instrument.env_point_sel = None;
            }
            Action::EnvToggle(kind, flag) => self.env_toggle_flag(kind, flag),
            Action::InstrumentTab(idx) => self.instrument_set_tab(idx),
            Action::NumFieldSelect(field) => {
                self.instrument.selected_field = Some(field);
                self.instrument.num_edit_undo_pushed = false;
                self.instrument.num_edit = Some(NumEditState {
                    field,
                    buffer: [' '; 8],
                    len: 0,
                });
            }
            Action::VibTypeCycle => {
                let ins_idx = (self.selected_instrument - 1) as usize;
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                let before = eng.module.clone();
                let mut changed = false;
                if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                    ins.vibrato.kind = (ins.vibrato.kind + 1) & 3;
                    eng.module.modified = true;
                    changed = true;
                }
                drop(eng);
                if changed {
                    self.record_module_undo_labeled(before, "vibrato type");
                }
            }
            Action::OpenSelectedLayerEditor => self.open_selected_layer_editor(),
            Action::NewLayerTypeChoose(idx) => self.choose_new_layer_type(idx),
            Action::NewLayerRecord => self.open_audio_record_as_layer(),
            Action::OpenStarterLayerPicker => self.open_starter_layer_picker(),
            Action::StarterLayerAdd(idx) => self.add_starter_layer(idx),
            Action::StarterLayerSelect(idx) => self.starter_layer_select(idx),
            Action::StarterLayerPreview => self.starter_layer_preview_selected(),
            Action::StarterLayerCancel => self.close_starter_layer_picker(),
            Action::NewInstrument => self.new_instrument(),
            Action::OpenAddInstrument => self.open_add_instrument_dialog(),
            Action::InstrumentAddNew => {
                self.dialog = None;
                self.new_instrument();
            }
            Action::InstrumentAddSoundLab => {
                self.dialog = None;
                self.open_sound_lab_new_instrument();
            }
            Action::InstrumentAddWav => {
                self.dialog = None;
                self.open_import_new_instrument();
            }
            Action::InstrumentAddStarter => {
                self.dialog = None;
                self.request_load_starter_kit();
            }
            Action::InstrumentAddLoom3 => {
                self.dialog = None;
                self.open_add_loom3_instrument_picker();
            }
            Action::InstrumentAddKit(kit_idx) => {
                self.dialog = None;
                self.add_drum_kit_instruments(kit_idx);
            }
            Action::InstrumentAddCancel => {
                self.dialog = None;
            }
            Action::RemoveInstrument => self.request_remove_instrument(),
            Action::DuplicateInstrument => self.duplicate_instrument(),
            Action::MoveSampleNewInstrument => self.move_sample_to_new_instrument(),
            Action::LoadStarterKit => self.request_load_starter_kit(),
            other => return Err(other),
        }
        Ok(())
    }
}
