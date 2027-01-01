//! Song Arranger screen state and action handling.

use super::*;

/// Viewport and interaction state owned by the Song Arranger screen.
#[derive(Default)]
pub struct ArrangerState {
    /// Vertical slot scroll; channels reuse the shared `scroll_channel`.
    pub scroll: usize,
    pub clip: Option<ArrangerSlotClip>,
    pub slot_menu: Option<(usize, i32, i32)>,
    pub slot_menu_hover: Option<usize>,
}

impl App {
    pub(crate) fn handle_arranger_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::ArrangerPickLane => self.open_lane_picker(),
            Action::ArrangerMaterializeSlot => self.arranger_materialize_slot(),
            Action::ArrangerInsertNewSlot => self.insert_new_arranger_slot(),
            Action::ArrangerCopySlot => self.copy_arranger_slot(),
            Action::ArrangerCutSlot => self.cut_arranger_slot(),
            Action::ArrangerPasteSlot => self.paste_arranger_slot(),
            Action::ArrangerPasteInsertSlot => self.paste_insert_arranger_slot(),
            Action::ArrangerPlaySlot(slot) => self.play_arranger_slot(slot),
            Action::ArrangerSlotMenuAction(idx) => self.run_arranger_slot_menu_action(idx),
            Action::LanePickChoose(choice) => self.lane_picker_apply(choice),
            Action::LanePickCancel => {
                self.dialog = None;
                self.set_status("Lane picker closed");
            }
            other => return Err(other),
        }
        Ok(())
    }
}
