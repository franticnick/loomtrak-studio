//! Screen-owned UI state and action handlers.
//!
//! Each module owns the interaction state for one workspace screen and handles
//! the actions that screen emits. The global dispatcher in `super::actions`
//! only routes to these handlers plus app-wide chrome and modal dialogs, so a
//! screen can be understood without reading the whole action dispatcher.

use super::*;

mod arranger;
mod grid;
mod help;
mod instrument;
mod jam;
mod orders;
mod pattern;
mod sample;

pub use arranger::ArrangerState;
pub use grid::GridState;
pub use help::HelpState;
pub use instrument::InstrumentState;
pub use jam::JamState;
pub use pattern::PatternState;
pub use sample::SampleEditorState;
