//! Master FX Rack modal action handling.

use super::*;

impl App {
    pub(crate) fn handle_master_fx_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::MasterFxSelectKnob(idx) => self.master_fx_select_knob(idx),
            Action::MasterFxLearnMidi => self.master_fx_arm_learn(),
            Action::MasterFxClearMidi => self.master_fx_clear_midi(),
            Action::OpenMasterFx => {
                self.master_fx_knob_drag = None;
                self.midi_learn = None;
                self.dialog = Some(Dialog::MasterFx);
                self.set_status("Master FX Rack - drag knobs or scroll wheel, Space play/pause");
            }
            Action::MasterFxClose => {
                self.master_fx_knob_drag = None;
                self.midi_learn = None;
                self.dialog = None;
            }
            Action::MasterFxToggle => {
                let (before, enabled) = {
                    let mut eng = self.lock();
                    let before = eng.module.clone();
                    eng.module.master_fx.enabled = !eng.module.master_fx.enabled;
                    eng.module.modified = true;
                    (before, eng.module.master_fx.enabled)
                };
                self.record_module_undo_labeled(before, "toggle Master FX");
                self.set_status(if enabled {
                    "Master FX ON"
                } else {
                    "Master FX bypassed"
                });
            }
            Action::MasterFxStageToggle(stage) => {
                let (before, label, on) = {
                    let mut eng = self.lock();
                    let before = eng.module.clone();
                    let (label, on) = match stage {
                        0 => {
                            eng.module.master_fx.drive_on = !eng.module.master_fx.drive_on;
                            ("Drive/Crush", eng.module.master_fx.drive_on)
                        }
                        1 => {
                            eng.module.master_fx.delay_on = !eng.module.master_fx.delay_on;
                            ("Delay", eng.module.master_fx.delay_on)
                        }
                        _ => {
                            eng.module.master_fx.reverb_on = !eng.module.master_fx.reverb_on;
                            ("Reverb", eng.module.master_fx.reverb_on)
                        }
                    };
                    eng.module.modified = true;
                    (before, label, on)
                };
                self.record_module_undo_labeled(before, "toggle Master FX stage");
                self.set_status(format!("{label} {}", if on { "ON" } else { "OFF" }));
            }
            Action::MasterFxDelaySyncToggle => {
                let (before, synced) = {
                    let mut eng = self.lock();
                    let before = eng.module.clone();
                    eng.module.master_fx.delay_sync = !eng.module.master_fx.delay_sync;
                    eng.module.modified = true;
                    (before, eng.module.master_fx.delay_sync)
                };
                self.record_module_undo_labeled(before, "toggle delay sync");
                self.set_status(if synced {
                    "Delay time: tempo-synced"
                } else {
                    "Delay time: free ms"
                });
            }
            Action::MasterFxPreset(idx) => {
                let presets = crate::master_fx::master_fx_presets();
                if let Some((name, preset)) = presets.get(idx) {
                    let before = {
                        let mut eng = self.lock();
                        let before = eng.module.clone();
                        eng.module.master_fx = preset.clone();
                        eng.module.modified = true;
                        before
                    };
                    self.record_module_undo_labeled(before, "Master FX preset");
                    self.set_status(format!("Master FX preset: {name}"));
                }
            }
            other => return Err(other),
        }
        Ok(())
    }
}
