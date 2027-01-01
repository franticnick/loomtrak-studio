//! Transport, undo/redo and playback actions.

use super::*;

impl App {
    pub(super) fn handle_transport_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::PlaySong => {
                if self.screen == Screen::Grid
                    && !self.grid.setup_mode
                    && !self.lock().module.grids.is_empty()
                {
                    self.play_grid_preview();
                    return Ok(());
                }
                if self.screen == Screen::Pattern
                    && self.pattern.sel_loop
                    && self.pattern.sel.is_some_and(|sel| !sel.is_single_cell())
                {
                    self.play_selection_preview();
                    return Ok(());
                }
                if self.screen == Screen::Pattern && self.pattern.sel.is_none() {
                    self.pattern.sel_loop = false;
                }
                self.pattern.edit = None;
                self.pattern.menu_open = false;
                self.pattern.menu_hover = None;
                self.stop_preview_if_active();
                self.clear_live_record_state();
                self.pattern.follow_playback = true;
                let (order, _) = {
                    let __engine_arc = Arc::clone(&self.engine);
                    let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                    eng.stop();
                    let _len = eng.module.orders.len().max(1);
                    let start = 0;
                    eng.play_song(start, 0);
                    (start, 0)
                };
                self.selected_order = order;
                self.set_status("Playing song");
            }
            Action::PlayPattern => {
                if self.screen == Screen::Pattern
                    && self.pattern.sel_loop
                    && self.pattern.sel.is_some_and(|sel| !sel.is_single_cell())
                {
                    self.play_selection_preview();
                    return Ok(());
                }
                self.stop_preview_if_active();
                self.clear_live_record_state();
                self.pattern.follow_playback = true;
                let pat = {
                    let __engine_arc = Arc::clone(&self.engine);
                    let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                    eng.stop();
                    let pat = self.current_pattern_index(&eng.module);
                    eng.play_pattern(pat, 0);
                    pat
                };
                self.set_status(format!("Playing pattern {:02X}", pat));
            }
            Action::PlaySelection => self.play_selection_preview(),
            Action::PlayFromCursor => {
                self.pattern.edit = None;
                self.pattern.menu_open = false;
                self.pattern.menu_hover = None;
                self.stop_preview_if_active();
                self.clear_live_record_state();
                self.pattern.follow_playback = true;
                let (order, row) = (self.selected_order, self.pattern.cursor_row);
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                eng.stop();
                eng.play_song(order, row);
                drop(eng);
                self.set_status(format!("Playing from order {:02X}, row {:02X}", order, row));
            }
            Action::PauseResume => self.toggle_pause(),
            Action::ToggleRecord => self.toggle_live_record(),
            Action::Undo => {
                self.do_undo();
                self.clamp_all();
            }
            Action::Redo => {
                self.do_redo();
                self.clamp_all();
            }
            Action::ToggleEditMode => self.toggle_edit_mode(),
            Action::EditStepDec => self.adjust_edit_step(-1),
            Action::EditStepInc => self.adjust_edit_step(1),
            Action::Stop => {
                self.lock().stop();
                self.clear_live_record_state();
                self.preview_active = false;
                self.sample_preview_active = false;
                self.pattern_preview_active = false;
                self.preview_note = None;
                self.midi_preview_owned = false;
                self.set_status("Stopped");
            }
            other => return Err(other),
        }
        Ok(())
    }
}
