//! Channel-group and instrument-group actions.

use super::*;

impl App {
    pub(super) fn handle_groups_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::GroupCreate => self.create_channel_group(),
            Action::GroupSelect(idx) => self.select_channel_group(idx),
            Action::GroupMute(idx) => self.toggle_channel_group_mute(idx),
            Action::GroupToggle(idx) => self.toggle_channel_group(idx),
            Action::GroupToggleSelected => self.toggle_current_group(),
            Action::GroupRemoveSelected => self.remove_selected_group(),
            Action::GroupRenameSelected => self.open_rename_group(),
            Action::InstrumentGroupCreate => self.create_instrument_group(),
            Action::InstrumentGroupSelect(idx) => self.click_instrument_group_header(idx),
            Action::InstrumentGroupToggle(idx) => self.toggle_instrument_group(idx),
            Action::InstrumentGroupToggleSelected => self.toggle_current_instrument_group(),
            Action::InstrumentGroupRemoveSelected => self.remove_selected_instrument_group(),
            Action::InstrumentGroupRenameSelected => self.open_rename_instrument_group(),
            other => return Err(other),
        }
        Ok(())
    }
}
