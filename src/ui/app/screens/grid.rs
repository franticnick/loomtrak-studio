//! GRID screen state and action handling.

use super::*;

/// Interaction state owned by the GRID screen (view-only; GRID instruments
/// live in the song module).
pub struct GridState {
    /// Active GRID instrument index.
    pub index: usize,
    /// Selected time-row within the active page.
    pub row: usize,
    /// Selected column within the active GRID instrument.
    pub col: usize,
    /// Active page of the GRID pattern.
    pub page: usize,
    pub col_scroll: usize,
    /// True while the GRID setup chooser is shown even though GRID devices exist.
    pub setup_mode: bool,
    /// Last GRID creation error, shown inline in the setup screen.
    pub setup_error: Option<String>,
    /// Active Record Audio launch was started from GRID setup: the completed
    /// take must open Slice with Instrument Group + Create GRID defaults and
    /// return to the GRID editor/setup rather than the Sample screen.
    pub record_intent: bool,
    /// GRID setup target start channel (0-based); `None` appends at the end.
    /// Choosing existing channels overwrites them when the GRID is created.
    pub target_channel: Option<usize>,
    /// GRID beat-block selection and clipboard (page-local columns/steps).
    pub sel: Option<GridSelection>,
    pub clip: Option<GridClip>,
    pub drag_active: bool,
    pub drag_moved: bool,
    /// True while the GRID column root-note latch waits for a piano key.
    pub note_latch: bool,
    /// Selected GRID paint color (instrument slot, 1-based). `None` falls back
    /// to the selected column's default instrument.
    pub paint: Option<u16>,
    /// Explicit GRID pencil pitch selected from the note picker; `None` uses the
    /// selected column's root note.
    pub paint_note: Option<u8>,
    /// Velocity level (1..=8) written into newly painted GRID steps.
    pub paint_velocity: u8,
    /// Right-click GRID sound palette popup (floating over the grid).
    pub palette_popup: Option<GridPalettePopup>,
    /// Floating GRID note & scale picker popup.
    pub note_picker: Option<GridNotePicker>,
    /// Timestamp/position of the last plain GRID cell click, used to detect a
    /// double-click that clears the cell (a single click only selects/paints).
    /// `(col, step, page, time)` of the last plain GRID cell click.
    pub last_click: Option<(usize, usize, usize, Instant)>,
    /// Active GRID paint stroke (plain left drag) state and its pre-stroke
    /// pattern snapshot for one-step undo.
    pub paint_drag: bool,
    /// Last painted GRID cell `(page, col, step)` in the active stroke.
    pub paint_last: Option<(usize, usize, usize)>,
    pub paint_before: Option<(usize, Pattern)>,
    /// Optional per-grid override forcing horizontal `ACID` (`true`) or
    /// vertical `STEP` (`false`) view.
    pub acid_view_override: Option<(usize, bool)>,
    /// Acid lock lane mode: `false` = cutoff (`Zxx`), `true` = resonance (`Yxx`).
    pub acid_lock_mode: bool,
    /// Active vertical drag on an inline `LOOM3 ACID` rotary knob:
    /// `(param_idx, start_y, start_val, undo_before)`.
    pub acid_knob_drag: Option<(usize, i32, i32, Option<Module>)>,
    /// Active vertical drag on a `LOOM3 ACID` note cell:
    /// `(step, start_y, start_note, undo_before)`.
    pub acid_note_drag: Option<(usize, i32, u8, Option<Pattern>)>,
    /// Active drag across the 16 `CUT`/`RES` lock bars with pre-drag undo snapshot.
    pub acid_lock_before: Option<(usize, Pattern)>,
    /// Rolling seed for `RAND` / `MUT` acid line generators.
    pub acid_seed: u32,
    /// Cached user-created Sound Lab presets for GRID LOOM3 header cycling.
    pub acid_presets: Vec<crate::preset_store::UserPreset>,
}

impl Default for GridState {
    fn default() -> Self {
        Self {
            index: 0,
            row: 0,
            col: 0,
            page: 0,
            col_scroll: 0,
            setup_mode: false,
            setup_error: None,
            record_intent: false,
            target_channel: None,
            sel: None,
            clip: None,
            drag_active: false,
            drag_moved: false,
            note_latch: false,
            paint: None,
            paint_note: None,
            paint_velocity: 8,
            palette_popup: None,
            note_picker: None,
            last_click: None,
            paint_drag: false,
            paint_last: None,
            paint_before: None,
            acid_view_override: None,
            acid_lock_mode: false,
            acid_knob_drag: None,
            acid_note_drag: None,
            acid_lock_before: None,
            acid_seed: 1,
            acid_presets: crate::preset_store::load_presets(),
        }
    }
}

impl App {
    pub(crate) fn handle_grid_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::GridCreateGroup(idx) => self.create_grid_from_group(idx),
            Action::GridCreateKit(idx) => self.create_grid_from_kit(idx),
            Action::GridCreateSidKit(idx) => self.create_grid_from_sid_kit(idx),
            Action::GridSidCustom => self.open_grid_sid_picker(),
            Action::GridSidToggle(pi) => self.grid_sid_picker_toggle(pi),
            Action::GridSidClear => self.grid_sid_picker_clear(),
            Action::GridSidDefault => self.grid_sid_picker_default(),
            Action::GridSidConfirm => self.grid_sid_picker_confirm(),
            Action::GridSidCancel => self.grid_sid_picker_cancel(),
            Action::GridCreateLoom3Acid => self.create_grid_loom3_acid(),
            Action::GridCreateLoom3Preset(idx) => self.create_grid_loom3_preset(idx),
            Action::GridLoom3PresetPicker => self.open_grid_loom3_preset_picker(),
            Action::GridRecordAudio => self.open_audio_record_for_grid(),
            Action::GridSliceSelected => self.grid_slice_selected_sample(),
            Action::GridToggleAcidView => self.grid_toggle_acid_view(),
            Action::GridPreviewToggle => {
                let playing_grid = {
                    let eng = self.lock();
                    eng.playing && eng.preview_grid_only
                };
                if playing_grid {
                    self.execute_action(Action::Stop);
                } else {
                    self.play_grid_preview();
                }
            }
            Action::GridAcidWaveToggle => self.grid_acid_wave_toggle(),
            Action::GridAcidPresetOpen => self.open_grid_acid_preset_picker(),
            Action::GridAcidPresetApply(idx) => self.grid_acid_preset_apply(idx),
            Action::GridAcidPresetCancel => self.grid_acid_preset_cancel(),
            Action::GridAcidPresetPrev => self.grid_acid_cycle_preset(-1),
            Action::GridAcidPresetNext => self.grid_acid_cycle_preset(1),
            Action::GridSelectOpen => self.open_grid_select_dialog(),
            Action::GridSelectClose => self.close_grid_select_dialog(),
            Action::GridAcidTuneStep(delta) => self.grid_acid_tune_step(delta),
            Action::GridAcidRand => self.grid_acid_rand(),
            Action::GridAcidMutate => self.grid_acid_mutate(),
            Action::GridAcidRotate(delta) => self.grid_acid_rotate(delta),
            Action::GridAcidTranspose(semis) => self.grid_acid_transpose(semis),
            Action::GridAcidClearPage => self.grid_acid_clear_page(),
            Action::GridAcidLockModeToggle => self.grid_acid_toggle_lock_mode(),
            Action::GridAcidToggleAccent(step) => self.grid_acid_toggle_accent(step),
            Action::GridAcidToggleSlide(step) => self.grid_acid_toggle_slide(step),
            Action::GridAcidCycleOctave(step) => self.grid_acid_cycle_octave(step),
            Action::GridAcidCycleGate(step) => self.grid_acid_cycle_gate(step),
            Action::GridStepToggleAccent => self.grid_toggle_selected_accent(),
            Action::GridStepToggleSlide => self.grid_toggle_selected_slide(),
            Action::GridSelect(idx) => self.grid_select_grid(idx),
            Action::GridOpenAt(idx) => {
                self.stop_preview_if_active();
                self.screen = Screen::Grid;
                self.grid_select_grid(idx);
            }
            Action::GridPrev => self.grid_cycle_grid(-1),
            Action::GridNext => self.grid_cycle_grid(1),
            Action::GridSetupOpen => self.grid_open_setup(),
            Action::GridSetupClose => self.grid_close_setup(),
            Action::GridTargetPrev => self.grid_target_step(-1),
            Action::GridTargetNext => self.grid_target_step(1),
            Action::GridTargetAuto => self.grid_target_auto(),
            Action::GridStep(col, row) => self.grid_toggle_step(col, row),
            Action::GridStepPage(page, col, row) => {
                self.grid.page = page;
                self.grid.sel = None;
                self.grid.last_click = None;
                self.grid_toggle_step(col, row);
            }
            Action::GridColumnAdd => self.grid_append_column(),
            Action::GridColumnRemove => self.grid_remove_last_column(),
            Action::GridPalette(ins) => self.grid_select_palette(ins),
            Action::GridPaletteOff => self.grid_choose_palette_off(),
            Action::GridNotePickerOpen => self.grid_open_note_picker(),
            Action::GridNoteSelect(note) => self.grid_note_select(note),
            Action::GridNoteAuto => self.grid_note_auto(),
            Action::GridNoteRootStep(delta) => self.grid_note_root_step(delta),
            Action::GridNoteScaleStep(delta) => self.grid_note_scale_step(delta),
            Action::GridNoteScaleMenu => self.grid_note_scale_menu_toggle(),
            Action::GridNoteScaleSelect(idx) => self.grid_note_scale_select(idx),
            Action::GridNoteOctStep(delta) => self.grid_note_oct_step(delta),
            Action::GridFxOpen => self.open_grid_fx_assist(),
            Action::GridColumnRoot => self.grid_toggle_root_latch(),
            Action::GridPaintVelocityStep(delta) => self.grid_velocity_stepper(delta),
            Action::GridPagePrev => self.grid_page_step(-1),
            Action::GridPageNext => self.grid_page_step(1),
            Action::GridPageSelect(page) => self.grid_page_header_click(page),
            Action::GridGenApply => self.grid_generate_apply(),
            Action::GridGenCancel => {
                self.dialog = None;
                self.set_status("GRID generator closed");
            }
            Action::GridGenAdjust(field, delta) => self.grid_gen_adjust_field(field, delta),
            other => return Err(other),
        }
        Ok(())
    }
}
