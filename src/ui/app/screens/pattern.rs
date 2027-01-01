//! Pattern editor state and action handling.

use super::*;

/// Interaction state owned by the Pattern editor screen.
pub struct PatternState {
    pub cursor_row: usize,
    /// Column position inside a pattern cell (0..=7):
    /// 0=note, 1..=2=instrument, 3..=4=volume, 5..=7=effect command/param hi/lo.
    pub cursor_pos: usize,
    pub scroll_row: usize,
    /// Sub-row pixel offset (0..PAT_ROW_H-1) for smooth follow scrolling.
    pub scroll_offset_px: i32,
    /// True while the pattern view is centered on the playing row (smooth
    /// follow with neighbouring pattern context).
    pub centered_follow: bool,
    /// Signed top row index of the centered follow viewport (may be negative
    /// to show the tail of the previous order/pattern above row 0).
    pub view_top: i32,
    pub edit_mode: bool,
    /// Rows to advance after step-entering a note or note-off (0 = stay).
    pub edit_step: usize,
    /// When stepping past the last row, continue into the next order/pattern.
    pub wrap_next: bool,
    /// Spread entered notes into chords across the current and following channels.
    pub chord_mode: bool,
    /// Index into `CHORD_TYPES`.
    pub chord_type: usize,
    /// Pattern chord-type drop-up menu state.
    pub chord_type_menu_open: bool,
    pub chord_type_menu_hover: Option<usize>,
    /// Direct pattern-editing target when chosen in the header pattern picker
    /// and not referenced by any order (None = selected order's pattern).
    pub edit: Option<usize>,
    /// Header Pattern selector drop-down state.
    pub menu_open: bool,
    pub menu_hover: Option<usize>,
    pub menu_scroll: usize,
    /// Pattern indices marked for batch deletion in the picker menu.
    pub menu_marks: Vec<usize>,
    /// Remember the last Pattern Tools selection.
    pub last_tool: usize,
    /// When true the pattern editor follows the playing order and row.
    pub follow_playback: bool,
    /// Pattern block selection and clipboard.
    pub sel: Option<PatternSelection>,
    /// Loop? checkbox on the selection frame: when checked, F5 loop-previews
    /// the selected rows/channels (unselected channels stay silent).
    pub sel_loop: bool,
    pub clip: Option<PatternClip>,
    /// Field filter used by block and whole-track copy/cut/paste.
    pub copy_scope: CopyScope,
    /// Active left-button drag selecting a rectangular pattern block.
    pub drag_active: bool,
    pub drag_moved: bool,
    /// True while the drag started on the row-number gutter and selects whole
    /// lines across every channel.
    pub row_drag: bool,
}

impl Default for PatternState {
    fn default() -> Self {
        Self {
            cursor_row: 0,
            cursor_pos: 0,
            scroll_row: 0,
            scroll_offset_px: 0,
            centered_follow: false,
            view_top: 0,
            edit_mode: false,
            edit_step: 1,
            wrap_next: false,
            chord_mode: false,
            chord_type: 0,
            chord_type_menu_open: false,
            chord_type_menu_hover: None,
            edit: None,
            menu_open: false,
            menu_hover: None,
            menu_scroll: 0,
            menu_marks: Vec::new(),
            last_tool: 0,
            follow_playback: true,
            sel: None,
            sel_loop: false,
            clip: None,
            copy_scope: CopyScope::All,
            drag_active: false,
            drag_moved: false,
            row_drag: false,
        }
    }
}

impl App {
    pub(crate) fn handle_pattern_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::PatternMenu => self.toggle_pattern_menu(),
            Action::PatternSelect(idx) => {
                let open_pattern = if self.screen == Screen::Orders {
                    let now = Instant::now();
                    let double = self.last_pattern_list_click.take().is_some_and(|(p, t)| {
                        p == idx && now.duration_since(t) <= Duration::from_millis(400)
                    });
                    if !double {
                        self.last_pattern_list_click = Some((idx, now));
                    }
                    double
                } else {
                    self.last_pattern_list_click = None;
                    false
                };
                self.select_pattern_for_edit(idx);
                if open_pattern {
                    self.screen = Screen::Pattern;
                }
            }
            Action::PatternMenuNew => self.pattern_menu_new_pattern(),
            Action::PatternMenuDelete => self.pattern_menu_delete(),
            Action::ToggleSelectionLoop => self.toggle_pattern_selection_loop(),
            Action::SelectionTranspose(delta) => {
                if self.pattern.sel.is_none() {
                    self.set_status("Drag-select a pattern block first");
                } else {
                    self.pattern_transpose(delta);
                }
            }
            Action::TogglePatternWrap => self.toggle_pattern_wrap(),
            Action::CycleCopyScope => self.cycle_copy_scope(),
            Action::ToggleChordMode => self.toggle_chord_mode(),
            Action::ChordTypeMenu => self.chord_type_menu_toggle(),
            Action::ChordTypeSelect(idx) => self.chord_type_select(idx),
            other => return Err(other),
        }
        Ok(())
    }
}
