//! Sidebar mixer and channel mute/solo action handling.

use super::*;

impl App {
    pub(crate) fn handle_mixer_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::MixerMasterStep(delta) => {
                let cur = self.lock().master_volume as i32;
                let next = (cur + delta).clamp(0, MAX_MASTER_VOLUME as i32) as u8;
                self.set_master_volume(next);
            }
            Action::MixerMasterReset => self.set_master_volume(DEFAULT_MASTER_VOLUME),
            Action::MixerVolumeReset(ch) => match self.mixer_mode {
                MixerMode::Volume => self.set_channel_mix_volume(ch, DEFAULT_CHANNEL_VOLUME),
                MixerMode::Pan => self.set_channel_mix_pan(ch, DEFAULT_CHANNEL_PAN),
                MixerMode::Width => self.set_channel_mix_width(ch, DEFAULT_CHANNEL_WIDTH),
            },
            Action::MixerMode(mode) => {
                self.mixer_mode = mode;
                self.set_status(match mode {
                    MixerMode::Volume => "Mixer strips: VOLUME",
                    MixerMode::Pan => "Mixer strips: PAN / balance (128 = center)",
                    MixerMode::Width => "Mixer strips: STEREO WIDTH (0 = mono, 100 = normal)",
                });
            }
            Action::ChannelMute(ch) | Action::MixerMute(ch) => {
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                if ch < eng.module.channels {
                    let muted = !eng.channel_muted(ch);
                    eng.set_channel_mute(ch, muted);
                    drop(eng);
                    self.set_status(if muted {
                        format!("Channel {} muted", ch + 1)
                    } else {
                        format!("Channel {} unmuted", ch + 1)
                    });
                }
            }
            Action::ChannelSolo(ch) | Action::MixerSolo(ch) => {
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                if ch < eng.module.channels {
                    let solo = !eng.channel_soloed(ch);
                    eng.set_channel_solo(ch, solo);
                    drop(eng);
                    self.set_status(if solo {
                        format!("Channel {} soloed", ch + 1)
                    } else {
                        format!("Channel {} un-soloed", ch + 1)
                    });
                }
            }
            other => return Err(other),
        }
        Ok(())
    }
}
