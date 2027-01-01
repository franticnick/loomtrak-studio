//! Action dispatch for `App`.
//!
//! Screen-owned actions are routed to the handlers in `screens`; modal and
//! feature workflows are handled by their feature modules (`routing_ops`,
//! `sound_lab_ops`, `fx_assist_ops`, `master_fx_ops`, `welcome`, `ai_assist_ops`,
//! `files`, `scale_editor`, `pattern_tools_ops`, ...). This module only keeps
//! the routing order plus the small generic action groups in `actions/`.

use super::*;

mod audio;
mod dialogs;
mod groups;
mod navigation;
mod scale;
mod transport;

impl App {
    pub fn execute_action(&mut self, action: Action) {
        if !matches!(&action, Action::InstrumentGroupSelect(_)) {
            self.last_instrument_group_click = None;
        }
        if !matches!(&action, Action::InstrumentSelect(_)) {
            self.last_instrument_click = None;
        }
        if !matches!(
            &action,
            Action::SampleSelect(_)
                | Action::SamplePrev
                | Action::SampleNext
                | Action::SampleNew
                | Action::NewLayerTypeChoose(_)
        ) {
            self.last_layer_click = None;
        }
        let action = match self.handle_navigation_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_transport_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_scale_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_help_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_pattern_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_pattern_tools_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_orders_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_grid_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_instrument_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_sound_lab_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_sample_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_jam_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_arranger_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_groups_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_mixer_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_master_fx_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_routing_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_analysis_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_fx_assist_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_audio_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_scale_editor_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_welcome_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_ai_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_files_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let action = match self.handle_dialogs_action(action) {
            Ok(()) => return,
            Err(action) => action,
        };
        let _ = action;
    }

    pub fn confirm_yes(&mut self) {
        let Some(Dialog::Confirm { action, .. }) = self.dialog.take() else {
            return;
        };
        match action {
            ConfirmAction::OpenPath(path, autoplay) => self.load_module_from_opts(&path, autoplay),
            ConfirmAction::NewModule => self.new_module(),
            ConfirmAction::DeleteSample => self.delete_selected_sample(),
            ConfirmAction::RemoveInstrument => self.remove_selected_instrument(),
            ConfirmAction::LoadStarterKit => self.load_starter_kit(),
            ConfirmAction::SaveOverwrite { path, mode } => self.perform_save(path, mode),
            ConfirmAction::RecoverAutosave => self.recover_autosave(),
        }
    }
}
