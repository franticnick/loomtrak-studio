//! Audio monitor, device, recorder and MIDI-input action handling.

use super::*;

impl App {
    pub(super) fn handle_audio_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::OpenAudioMonitor => self.open_audio_monitor(),
            Action::AudioToggleLimiter => self.toggle_audio_limiter(),
            Action::AudioSetCeiling(idx) => self.set_audio_limiter_ceiling(idx),
            Action::AudioResetCounters => self.reset_audio_counters(),
            Action::OpenAudioDevices => self.open_audio_devices(),
            Action::OpenAudioRecord => self.open_audio_record(),
            Action::RecorderDeviceSelect(row) => self.recorder_select_device(row),
            Action::RecorderRescan => self.recorder_rescan(),
            Action::RecorderSetTarget(new) => self.recorder_set_target(new),
            Action::RecorderToggleSliceAfter => self.recorder_toggle_slice_after(),
            Action::RecorderToggle => self.recorder_toggle(),
            Action::AudioRecordClose => self.close_audio_record(),
            Action::AudioDeviceSelect(row) => self.audio_devices_use(row),
            Action::AudioDeviceRescan => self.audio_devices_rescan(),
            Action::AudioDevicesClose => self.close_audio_devices(),
            Action::AudioRecordOffset(delta) => self.adjust_midi_record_offset(delta),
            Action::AudioRecordOffsetReset => self.reset_midi_record_offset(),
            Action::AudioSetBuffer(frames) => self.audio_set_buffer((frames > 0).then_some(frames)),
            Action::AudioLowerMaster => self.lower_master_five(),
            Action::AudioClose => {
                self.dialog = None;
                self.set_status("Audio monitor closed");
            }
            Action::RescanMidi => {
                self.midi_rescan_requested = true;
                self.set_status("Rescanning MIDI inputs...");
            }
            other => return Err(other),
        }
        Ok(())
    }
}
