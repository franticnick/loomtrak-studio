//! Context help and guided tutorial state and action handling.

use super::*;

/// Overlay and tutorial state owned by the help subsystem.
#[derive(Default)]
pub struct HelpState {
    /// Contextual help overlay (F1 / dialog `?`); sits above dialog and screen.
    pub overlay: Option<ContextHelpState>,
    /// Last guided-tutorial lesson index (persists across Ctrl+T toggles).
    pub tutorial_step: usize,
}

impl App {
    pub(crate) fn handle_help_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::OpenContextHelp => self.open_context_help(),
            Action::ContextHelpPrev => self.cycle_context_help(-1),
            Action::ContextHelpNext => self.cycle_context_help(1),
            Action::ContextHelpClose => self.close_context_help(),
            Action::ContextHelpFull => {
                if let Some(state) = self.help.overlay.as_mut() {
                    state.detail_item = None;
                    state.full_manual = true;
                } else {
                    self.open_context_help();
                    if let Some(state) = self.help.overlay.as_mut() {
                        state.full_manual = true;
                    }
                }
            }
            Action::ContextHelpTour => {
                self.help.overlay = None;
                self.dialog = None;
                self.execute_action(Action::OpenTutorial);
            }
            Action::ContextHelpItem(idx) => self.open_context_help_item(idx),
            Action::ContextHelpBack => self.context_help_back(),
            Action::ContextHelpOrigin => self.context_help_jump_to_origin(),
            Action::OpenTutorial => {
                let total = tutorial::step_count();
                if total > 0 {
                    self.help.tutorial_step = self.help.tutorial_step.min(total - 1);
                }
                self.screen = Screen::Tutorial;
                self.set_status("Guided tutorial - Left/Right lessons, Enter next, Esc exit");
            }
            Action::TutorialPrev => {
                self.help.tutorial_step = self.help.tutorial_step.saturating_sub(1);
            }
            Action::TutorialNext => {
                let total = tutorial::step_count();
                if total == 0 {
                    return Ok(());
                }
                if self.help.tutorial_step + 1 < total {
                    self.help.tutorial_step += 1;
                } else {
                    self.screen = Screen::Pattern;
                    self.set_status("Tutorial complete - happy tracking! Press Ctrl+T to reopen.");
                }
            }
            Action::TutorialOpenTarget => {
                let total = tutorial::step_count();
                if total == 0 {
                    return Ok(());
                }
                let step = self.help.tutorial_step.min(total - 1);
                if let Some(target) = tutorial::STEPS[step].target {
                    self.screen = target;
                    self.set_status("Opened from tutorial - press Ctrl+T to return to the tour");
                }
            }
            Action::TutorialExit => {
                self.screen = Screen::Pattern;
                self.set_status("Tutorial closed - press Ctrl+T to reopen");
            }
            other => return Err(other),
        }
        Ok(())
    }
}
