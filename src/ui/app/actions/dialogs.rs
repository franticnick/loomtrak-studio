//! Song list/info, MIDI/WAV export, confirm/close-save, prompt and drop-import
//! dialog actions.

use super::*;

impl App {
    pub(crate) fn handle_dialogs_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::OpenMidiExport => self.open_midi_export(),
            Action::MidiExportScope(idx) => self.midi_export_set_scope(idx),
            Action::MidiExportToggleChannel => self.midi_export_toggle_channel(),
            Action::MidiExportConfirm => self.midi_export_confirm(),
            Action::MidiExportCancel => self.midi_export_cancel(),
            Action::WavExportCancel => self.cancel_wav_export(),
            Action::SongInfo => self.open_song_info(),
            Action::SongInfoName => self.open_rename_module(),
            Action::SongInfoTracker => self.open_rename_tracker(),
            Action::SongInfoClose => {
                self.dialog = None;
                self.set_status("Song info closed");
            }
            Action::SongInfoNotes => self.open_import_notes(),
            Action::ImportNotesClose => {
                self.dialog = None;
                self.set_status("Import notes closed");
            }
            Action::SongPrev => self.song_step(-1),
            Action::SongNext => self.song_step(1),
            Action::SongList => self.open_song_list(),
            Action::SongListOpen(idx) => self.open_song_list_entry(idx),
            Action::SongListInfo => self.open_song_info(),
            Action::SongListClose => {
                self.dialog = None;
                self.set_status("Song list closed");
            }
            Action::SongListOpenFile => {
                self.dialog = None;
                self.open_file_browser(FileMode::OpenModule);
            }
            Action::SongListImportSid => {
                self.dialog = None;
                self.open_file_browser(FileMode::ImportSid);
            }
            Action::SongListNew => self.request_new_module(),
            Action::SongListSave => {
                self.dialog = None;
                self.quick_save();
            }
            Action::SongListSaveAs => {
                self.dialog = None;
                self.open_file_browser(FileMode::SaveModule);
            }
            Action::SongListSaveProject => {
                self.dialog = None;
                self.open_file_browser(FileMode::SaveProject);
            }
            Action::SongListExportWav => {
                self.dialog = None;
                self.open_file_browser(FileMode::ExportWav);
            }
            Action::SongListExportPatternWav => {
                self.dialog = None;
                self.open_file_browser(FileMode::ExportPatternWav);
            }
            Action::ConfirmYes => self.confirm_yes(),
            Action::ConfirmNo => {
                let discard_autosave = matches!(
                    self.dialog,
                    Some(Dialog::Confirm {
                        action: ConfirmAction::RecoverAutosave,
                        ..
                    })
                );
                self.dialog = None;
                self.pending_quit_after_save = false;
                if discard_autosave {
                    self.autosave_clear();
                    self.set_status("Autosave discarded");
                } else {
                    self.set_status("Cancelled");
                }
            }
            Action::CloseSave => self.close_save_and_quit(),
            Action::CloseDiscard => self.close_discard_and_quit(),
            Action::CloseCancel => self.close_cancel(),
            Action::DropImportGrouped => self.resolve_drop_import(true),
            Action::DropImportSeparate => self.resolve_drop_import(false),
            Action::DropImportCancel => {
                self.dialog = None;
                self.set_status("Drop import cancelled");
            }
            Action::PromptOk => self.commit_prompt(),
            Action::PromptCancel => {
                self.dialog = None;
                self.instrument.num_edit = None;
            }
            Action::DialogOk => {
                self.dialog = None;
            }
            other => return Err(other),
        }
        Ok(())
    }
}
