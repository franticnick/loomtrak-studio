//! Screen navigation, context help, tutorial and theme actions.

use super::*;

impl App {
    pub(super) fn handle_navigation_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::Tab(s) => {
                let leaving_grid = self.screen == Screen::Grid && s != Screen::Grid;
                if s != self.screen {
                    self.stop_preview_if_active();
                    if leaving_grid {
                        self.stop_grid_preview_if_active();
                    }
                }
                self.pattern.menu_open = false;
                self.pattern.menu_hover = None;
                if s != Screen::Pattern {
                    self.pattern.edit = None;
                }
                self.screen = s;
                self.instrument.num_edit = None;
                self.instrument.selected_field = None;
                // Keep the pattern block/selection preview loop alive across
                // screen switches (only transient drag/preview state is
                // cleared) so changing tabs never restarts or stops playback.
                self.pattern.drag_active = false;
                self.pattern.drag_moved = false;
                self.pattern.row_drag = false;
                self.grid.sel = None;
                self.grid.drag_active = false;
                self.grid.drag_moved = false;
                self.grid.note_latch = false;
                self.grid.palette_popup = None;
                self.grid.note_picker = None;
                self.grid.last_click = None;
                self.grid.paint_drag = false;
                self.grid.paint_last = None;
                self.grid.paint_before = None;
                if leaving_grid {
                    self.grid.setup_mode = false;
                    self.grid.setup_error = None;
                }
                self.sample.map_drag_active = false;
                self.sample.map_drag_moved = false;
                self.sample.map_drag_changed = false;
                self.sample.map_drag_before = None;
                self.scale_menu_anchor = None;
                self.jam_scale_menu_open = false;
                self.jam_scale_menu_hover = None;
                self.pattern.chord_type_menu_open = false;
                self.arranger.slot_menu = None;
                self.arranger.slot_menu_hover = None;
                self.pattern.chord_type_menu_hover = None;
                self.theme_menu_open = false;
                self.theme_menu_hover = None;
                self.instrument_list_focus = false;
                if s == Screen::Jam {
                    self.sync_jam_page_to_focus();
                } else if s == Screen::Export {
                    self.export_sync_defaults();
                }
            }
            Action::DeckScopeToggle => {
                self.deck_spectrum = !self.deck_spectrum;
                self.set_status(if self.deck_spectrum {
                    "Deck view: SPECTRUM (click again for the waveform scope)"
                } else {
                    "Deck view: SCOPE waveform (click again for the spectrum)"
                });
            }
            Action::ThemeCycle => self.cycle_theme(),
            Action::ThemeMenu => self.theme_menu_toggle(),
            Action::ThemeSelect(idx) => self.theme_select(idx),
            Action::InstrPrev => self.step_instrument(-1),
            Action::InstrNext => self.step_instrument(1),
            Action::InstrumentSelect(idx) => self.click_instrument_row(idx),
            Action::RenameModule => self.open_rename_module(),
            other => return Err(other),
        }
        Ok(())
    }
}
