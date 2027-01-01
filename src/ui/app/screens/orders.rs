//! Order-list and song-parameter action handling.
//!
//! Order selection and scroll state live on `App` because several screens
//! share them; the order/song controls themselves are owned here.

use super::*;

impl App {
    pub(crate) fn handle_orders_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::OrderSelect(order) => {
                let now = Instant::now();
                let double = self.last_order_click.take().is_some_and(|(o, t)| {
                    o == order && now.duration_since(t) <= Duration::from_millis(400)
                });
                let running = {
                    let eng = self.lock();
                    eng.transport_playing() && !eng.paused
                };
                if double && running {
                    self.jump_to_order(order);
                    return Ok(());
                }
                if running {
                    self.last_order_click = Some((order, now));
                }
                if self.lock().transport_playing() && self.pattern.follow_playback {
                    self.pattern.follow_playback = false;
                    self.set_status(FOLLOW_PAUSED_HINT);
                }
                self.select_order(order);
            }
            Action::OrderAdd => self.add_order(),
            Action::OrderRemove => self.remove_order(),
            Action::OrderMoveUp => self.move_order(-1),
            Action::OrderMoveDown => self.move_order(1),
            Action::OrderPatternDec => self.change_order_pattern(-1),
            Action::OrderPatternInc => self.change_order_pattern(1),
            Action::NewPattern => {
                let created = self.add_new_pattern();
                // New Pat / deck N opens the new pattern in the Pattern editor,
                // except GRID keeps its own NEW PAT working inside GRID.
                if created && self.screen != Screen::Grid && self.screen != Screen::Pattern {
                    self.execute_action(Action::Tab(Screen::Pattern));
                }
            }
            Action::ChanDec => self.adjust_song_param("channels", -1),
            Action::ChanInc => self.adjust_song_param("channels", 1),
            Action::SpeedDec => self.adjust_song_param("speed", -1),
            Action::SpeedInc => self.adjust_song_param("speed", 1),
            Action::BpmDec => self.adjust_song_param("bpm", -1),
            Action::BpmInc => self.adjust_song_param("bpm", 1),
            Action::RestartDec => self.adjust_song_param("restart", -1),
            Action::RestartInc => self.adjust_song_param("restart", 1),
            Action::RowsDec => self.adjust_song_param("rows", -4),
            Action::RowsInc => self.adjust_song_param("rows", 4),
            Action::ToggleLinear => self.toggle_linear(),
            other => return Err(other),
        }
        Ok(())
    }
}
