//! Shared scale-menu actions (scale picker/root/lock).

use super::*;

impl App {
    pub(crate) fn handle_scale_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::JamScaleMenu => {
                self.execute_action(Action::ScaleMenuToggle(ScaleMenuAnchor::Jam));
            }
            Action::ScaleMenuToggle(anchor) => {
                if self.scale_menu_anchor == Some(anchor) && self.jam_scale_menu_open {
                    self.scale_menu_anchor = None;
                    self.jam_scale_menu_open = false;
                    self.jam_scale_menu_hover = None;
                } else {
                    let (cur_scale, total) = {
                        let eng = self.lock();
                        (eng.module.scale_idx(), eng.module.scale_count())
                    };
                    self.pattern.chord_type_menu_open = false;
                    self.pattern.chord_type_menu_hover = None;
                    self.theme_menu_open = false;
                    self.theme_menu_hover = None;
                    self.arranger.slot_menu = None;
                    self.arranger.slot_menu_hover = None;
                    self.scale_menu_anchor = Some(anchor);
                    self.jam_scale_menu_open = true;
                    self.jam_scale_menu_hover = Some(cur_scale);
                    self.scale_menu_scroll = cur_scale
                        .saturating_sub(SCALE_MENU_VISIBLE / 2)
                        .min(total.saturating_sub(SCALE_MENU_VISIBLE));
                }
            }
            Action::JamScaleSelect(idx) => {
                let (valid, root, name, lock) = {
                    let mut eng = self.lock();
                    if idx < eng.module.scale_count() {
                        let root = eng.module.scale_root_pc();
                        let lock = if idx != 0 {
                            true
                        } else {
                            eng.module.scale_lock
                        };
                        eng.module.set_song_scale(root, idx, lock);
                        let name = eng.module.scale_name_at(idx);
                        (true, root, name, lock)
                    } else {
                        (false, 0, String::new(), false)
                    }
                };
                if valid {
                    self.scale_menu_anchor = None;
                    self.jam_scale_menu_open = false;
                    self.jam_scale_menu_hover = None;
                    if let Some(p) = self.grid.note_picker.as_mut() {
                        p.scale_menu_open = false;
                        p.scale_hover = None;
                        p.hover = None;
                    }
                    self.grid_resnap_paint_note();
                    self.set_status(format!(
                        "Scale: {} {}{}",
                        JAM_ROOT_NAMES[root as usize],
                        name,
                        if lock && idx != 0 { " (locked)" } else { "" }
                    ));
                }
            }
            Action::JamRootCycle => self.execute_action(Action::JamRootStep(1)),
            Action::JamRootStep(delta) => {
                let (root, name) = {
                    let mut eng = self.lock();
                    let next = ((eng.module.scale_root_pc() as i32 + delta).rem_euclid(12)) as u8;
                    let scale_idx = eng.module.scale_idx();
                    let lock = eng.module.scale_lock;
                    eng.module.set_song_scale(next, scale_idx, lock);
                    (next, eng.module.scale_name())
                };
                self.set_status(format!(
                    "Scale root: {} {}",
                    JAM_ROOT_NAMES[root as usize], name
                ));
            }
            Action::JamScaleLockToggle => {
                let (lock, root, scale_idx, name) = {
                    let mut eng = self.lock();
                    let lock = !eng.module.scale_lock;
                    eng.module.scale_lock = lock;
                    eng.module.modified = true;
                    (
                        lock,
                        eng.module.scale_root_pc(),
                        eng.module.scale_idx(),
                        eng.module.scale_name(),
                    )
                };
                if lock && scale_idx == 0 {
                    self.set_status("Scale lock ON (pick a non-chromatic scale to snap notes)");
                } else if lock {
                    self.set_status(format!(
                        "Scale lock ON ({} {})",
                        JAM_ROOT_NAMES[root as usize], name
                    ));
                } else {
                    self.set_status("Scale lock OFF (free chromatic notes)");
                }
            }
            other => return Err(other),
        }
        Ok(())
    }
}
