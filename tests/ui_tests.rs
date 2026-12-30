//! Integration tests for the tracker UI logic, editing operations and dialogs.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use loomtrak_studio::demo::build_demo_song;
use loomtrak_studio::engine::{render_module, Engine, LIMITER_CEILING_PRESETS, MAX_CHANNEL_VOLUME};
use loomtrak_studio::midi::{MidiEvent, MidiInputEvent, MidiPortKind};
use loomtrak_studio::model::*;
use loomtrak_studio::ui::app::*;
use loomtrak_studio::ui::context_help::HelpTarget;
use loomtrak_studio::ui::key::Key;
use loomtrak_studio::ui::layout::{ScaleMenuAnchor, PAT_VISIBLE_CHANNELS, PAT_VISIBLE_ROWS};
use loomtrak_studio::ui::shared as render;
use loomtrak_studio::ui::theme::Theme;

fn make_app(module: Module) -> App {
    let engine = Arc::new(Mutex::new(Engine::new(module, 44100)));
    App::new(engine, false, "test".into(), None)
}

fn temp_dir(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "loomtrak_studio_test_{}_{}",
        std::process::id(),
        tag
    ));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn click_spot(app: &mut App, action: Action) -> bool {
    app.execute_action(action);
    true
}

fn ft4_load_mod(path: &std::path::Path) -> Module {
    loomtrak_studio::modfile::load_mod(path).unwrap()
}

fn launchkey_cc(controller: u8, value: u8) -> MidiInputEvent {
    MidiInputEvent {
        event: MidiEvent::ControlChange {
            channel: 15,
            controller,
            value,
        },
        port: MidiPortKind::LaunchkeyDaw,
    }
}

fn launchkey_note(channel: u8, note: u8, velocity: u8) -> MidiInputEvent {
    MidiInputEvent {
        event: MidiEvent::NoteOn {
            channel,
            note,
            velocity,
        },
        port: MidiPortKind::LaunchkeyDaw,
    }
}

/// A minimal hand-assembled S3M: one 32-frame unsigned sample, one pattern
/// with a C-4 on channel 1 (left), a dropped Z00 effect and orders [0, end].
fn tiny_s3m() -> Vec<u8> {
    let mut d = vec![0u8; 0x110];
    d[..4].copy_from_slice(b"Tiny");
    d[0x1C] = 0x1A;
    d[0x1D] = 16;
    d[0x20] = 2; // orders
    d[0x22] = 1; // instruments
    d[0x24] = 1; // patterns
    d[0x2A] = 2; // unsigned samples
    d[0x2C..0x30].copy_from_slice(b"SCRM");
    d[0x30] = 64;
    d[0x31] = 6;
    d[0x32] = 125;
    d[0x33] = 0xB0;
    d[0x40..0x60].fill(255);
    d[0x40] = 0;
    d[0x41] = 8;
    d[0x60] = 0;
    d[0x61] = 255;
    d[0x62] = 0x07; // instrument at 0x70
    d[0x64] = 0x0C; // pattern at 0xC0
    let h = 0x70;
    d[h] = 1;
    d[h + 0x0E] = 0x11; // sample data at 0x110
    d[h + 0x10] = 32;
    d[h + 0x1C] = 64;
    d[h + 0x20..h + 0x22].copy_from_slice(&8363u16.to_le_bytes());
    d[h + 0x30..h + 0x34].copy_from_slice(b"Saw!");
    d[h + 0x4C..h + 0x50].copy_from_slice(b"SCRS");
    // Channel 0, row 0: note 0x40 (C-4), instrument 1, Z00 (dropped -> note).
    let mut pat = vec![0xA0, 0x40, 0x01, 26, 0x00, 0x00];
    pat.extend(std::iter::repeat_n(0u8, 63));
    d[0xC0..0xC2].copy_from_slice(&((pat.len() + 2) as u16).to_le_bytes());
    d[0xC2..0xC2 + pat.len()].copy_from_slice(&pat);
    d.extend((0..32u8).map(|i| i * 8));
    d
}

fn write_test_xm(path: &std::path::Path, name: &str) {
    let mut m = build_demo_song();
    m.name = name.to_string();
    loomtrak_studio::save_module(path, &m).unwrap();
}

#[path = "ui_tests/ai.rs"]
mod ai;
#[path = "ui_tests/arranger_groups.rs"]
mod arranger_groups;
#[path = "ui_tests/audio_io.rs"]
mod audio_io;
#[path = "ui_tests/files.rs"]
mod files;
#[path = "ui_tests/grid.rs"]
mod grid;
#[path = "ui_tests/instrument.rs"]
mod instrument;
#[path = "ui_tests/midi.rs"]
mod midi;
#[path = "ui_tests/mixer_routing.rs"]
mod mixer_routing;
#[path = "ui_tests/pattern.rs"]
mod pattern;
#[path = "ui_tests/playback.rs"]
mod playback;
#[path = "ui_tests/sample.rs"]
mod sample;
#[path = "ui_tests/sound_lab.rs"]
mod sound_lab;
#[path = "ui_tests/ui_shell.rs"]
mod ui_shell;
#[path = "ui_tests/undo.rs"]
mod undo;
