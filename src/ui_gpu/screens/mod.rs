//! Native real-resolution `egui` screen modules.

pub mod arranger;
pub mod export;
pub mod grid;
pub mod help;
pub mod instrument;
pub mod jam;
pub mod orders;
pub mod pattern;
pub mod sample;
pub mod visualizer;

use egui::{Rect, Ui};

use crate::engine::Engine;
use crate::ui::app::{App, Screen};

use super::theme::Palette;

/// Dispatch the active native screen into `content_rect`.
/// Returns `true` if any user interaction mutated app/engine state.
pub fn draw_screen(
    ui: &mut Ui,
    content_rect: Rect,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) -> bool {
    match app.screen {
        Screen::Pattern => pattern::draw_pattern_screen(ui, content_rect, app, eng, pal, sc),
        Screen::Instrument => {
            instrument::draw_instrument_screen(ui, content_rect, app, eng, pal, sc)
        }
        Screen::Sample => sample::draw_sample_screen(ui, content_rect, app, eng, pal, sc),
        Screen::Orders => orders::draw_orders_screen(ui, content_rect, app, eng, pal, sc),
        Screen::Arranger => arranger::draw_arranger_screen(ui, content_rect, app, eng, pal, sc),
        Screen::Grid => grid::draw_grid_screen(ui, content_rect, app, eng, pal, sc),
        Screen::Jam => jam::draw_jam_screen(ui, content_rect, app, eng, pal, sc),
        Screen::Export => export::draw_export_screen(ui, content_rect, app, eng, pal, sc),
        Screen::Help => {
            help::draw_help_screen(ui, content_rect, pal, sc);
            false
        }
        Screen::Tutorial => help::draw_tutorial_screen(ui, content_rect, app, pal, sc),
        Screen::Visualizer => {
            visualizer::draw_visualizer_screen(ui, content_rect, app, eng, pal, sc)
        }
    }
}
