//! Pattern editing, selection, clipboard, row tools and chord entry.

use super::*;

#[test]
fn pattern_note_entry_hex_editing_and_undo() {
    let mut app = make_app(Module::new(4));
    assert_eq!(app.octave, 4);
    assert!(!app.pattern.edit_mode, "JAZZ/audition is the safe default");
    app.handle_keys(&[Key::Space], false, true);
    assert!(app.pattern.edit_mode);
    // Z = C at the current octave -> C-4 (XM note byte 49).
    app.handle_keys(&[Key::Z], false, false);
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(0, 0, 4);
        assert_eq!(cell.note, 49);
        assert_eq!(cell.instrument, 1);
        assert!(eng.module.modified);
    }
    assert_eq!(app.pattern.cursor_row, 1);
    // Q = upper-octave C -> C-5 (raw 61).
    app.handle_keys(&[Key::Q], false, false);
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(1, 0, 4).note, 61);
    }
    assert_eq!(app.pattern.cursor_row, 2);
    // Undo twice, then redo once.
    app.handle_keys(&[Key::Z], false, true);
    app.handle_keys(&[Key::Z], false, true);
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(0, 0, 4).note, 0);
        assert_eq!(eng.module.patterns[0].get(1, 0, 4).note, 0);
    }
    app.handle_keys(&[Key::Y], false, true);
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(0, 0, 4).note, 49);
        assert_eq!(eng.module.patterns[0].get(1, 0, 4).note, 0);
    }

    // Move to row 0 and edit instrument / volume / effect columns.
    app.execute_action(Action::OrderSelect(0));
    app.pattern.cursor_row = 0;
    app.cursor_channel = 0;
    app.pattern.cursor_pos = 0;
    // Right -> instrument tens, type 0, then 5 -> instrument 5.
    app.handle_keys(&[Key::Right, Key::Key0, Key::Key5], false, false);
    // Move to volume first char and type 3 then 7 -> volume 0x47.
    app.pattern.cursor_pos = 3;
    // Type '3' -> volume 0x40, then '7' -> 0x47.
    app.handle_keys(&[Key::Key3, Key::Key7], false, false);
    app.pattern.cursor_pos = 5;
    // F 0 6 -> set speed 6.
    app.handle_keys(&[Key::F, Key::Key0, Key::Key6], false, false);
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(0, 0, 4);
        assert_eq!(cell.instrument, 5);
        assert_eq!(cell.volume, 0x47);
        assert_eq!(cell.volume_label(), ['3', '7']);
        assert_eq!(cell.effect, FX_SET_SPEED);
        assert_eq!(cell.param, 0x06);
        assert_eq!(cell.effect_label(), ['F', '0', '6']);
    }
    // Volume command: move to first volume char and press D, then 2 => 0x62.
    app.pattern.cursor_pos = 3;
    app.handle_keys(&[Key::D, Key::NumPad2], false, false);
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(0, 0, 4);
        assert_eq!(cell.volume, 0x62);
        assert_eq!(cell.volume_label(), ['D', '2']);
    }
    // Delete clears the cell.
    app.pattern.cursor_pos = 0;
    app.handle_keys(&[Key::Delete], false, false);
    {
        let eng = app.lock();
        assert!(eng.module.patterns[0].get(0, 0, 4).is_empty());
    }
}

#[test]
fn note_off_and_octave_and_edit_mode() {
    let mut app = make_app(Module::new(4));
    app.pattern.edit_mode = true;
    // Octave down to 3 then Z = C-3 (raw 37).
    app.handle_keys(&[Key::LeftBracket, Key::Z], false, false);
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(0, 0, 4).note, 37);
    }
    // Note off writes NOTE_OFF and clears instrument.
    app.handle_keys(&[Key::Key1], false, false);
    {
        let eng = app.lock();
        let c = eng.module.patterns[0].get(1, 0, 4);
        assert_eq!(c.note, NOTE_OFF);
        assert_eq!(c.instrument, 0);
    }
    // Toggle edit mode off with Ctrl+Space; note keys must not write.
    app.handle_keys(&[Key::Space], false, true);
    assert!(!app.pattern.edit_mode);
    let before = app.lock().module.patterns[0].get(2, 0, 4);
    app.handle_keys(&[Key::Z], false, false);
    let after = app.lock().module.patterns[0].get(2, 0, 4);
    assert_eq!(before, after);
    assert_eq!(app.pattern.cursor_row, 2);
}

#[test]
fn new_pattern_opens_in_pattern_editor() {
    let mut app = make_app(build_demo_song());
    app.selected_order = 0;

    // From Orders, New Pat switches to Pattern and shows the new pattern.
    app.screen = Screen::Orders;
    let new_idx = app.lock().module.patterns.len();
    app.execute_action(Action::NewPattern);
    assert_eq!(app.screen, Screen::Pattern);
    assert_eq!(app.selected_order, 1);
    assert_eq!(app.pattern.edit, None);
    assert_eq!(app.lock().module.orders[1] as usize, new_idx);
    {
        let eng = app.lock();
        assert_eq!(app.current_pattern_index(&eng.module), new_idx);
    }

    // From another editor screen too (e.g. Instrument with deck N).
    app.screen = Screen::Instrument;
    let new_idx = app.lock().module.patterns.len();
    app.execute_action(Action::NewPattern);
    assert_eq!(app.screen, Screen::Pattern);
    assert_eq!(app.pattern.edit, None);
    {
        let eng = app.lock();
        assert_eq!(app.current_pattern_index(&eng.module), new_idx);
    }

    // Creating one while a detached (unreferenced) pattern is open replaces
    // the detached target with the newly created pattern/order.
    app.pattern.edit = Some(0);
    let new_idx = app.lock().module.patterns.len();
    app.execute_action(Action::NewPattern);
    assert_eq!(app.pattern.edit, None);
    {
        let eng = app.lock();
        assert_eq!(app.current_pattern_index(&eng.module), new_idx);
    }

    // When the order list is full the pattern is detached but still opened.
    let mut m = Module::new(2);
    m.patterns.clear();
    m.patterns.push(Pattern::new(16, m.channels));
    m.orders = vec![0; MAX_ORDERS];
    let mut app = make_app(m);
    app.screen = Screen::Orders;
    app.selected_order = 0;
    app.execute_action(Action::NewPattern);
    assert_eq!(app.screen, Screen::Pattern);
    assert_eq!(app.lock().module.patterns.len(), 2);
    assert_eq!(app.lock().module.orders.len(), MAX_ORDERS);
    assert_eq!(app.pattern.edit, Some(1));
    {
        let eng = app.lock();
        assert_eq!(app.current_pattern_index(&eng.module), 1);
    }
}

#[test]
fn numeric_field_typing_and_prompt_rename() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Sample;
    // Sample numeric fields live in the PARAMS inspector tab.
    assert!(click_spot(&mut app, Action::SampleTab(2)));
    // Click the volume field hotspot via render lookup.
    assert!(click_spot(
        &mut app,
        Action::NumFieldSelect(NumField::SmpVolume)
    ));
    assert_eq!(app.instrument.selected_field, Some(NumField::SmpVolume));
    // Typing "48" sets volume 48.
    app.handle_keys(&[Key::Key4, Key::Key8], false, false);
    assert_eq!(app.lock().module.instruments[0].samples[0].volume, 48);
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.instrument.selected_field.is_none());
    // Rename via prompt.
    app.execute_action(Action::RenameSample);
    assert!(matches!(app.dialog, Some(Dialog::Prompt { .. })));
    app.handle_keys(
        &[
            Key::Backspace,
            Key::Backspace,
            Key::Backspace,
            Key::Backspace,
        ],
        false,
        false,
    );
    app.handle_keys(&[Key::B, Key::Key1, Key::Key2], false, false);
    app.handle_keys(&[Key::Enter], false, false);
    assert_eq!(app.lock().module.instruments[0].samples[0].name, "b12");
    // Prompt cancel leaves name unchanged.
    app.execute_action(Action::RenameInstrument);
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
    assert_eq!(app.lock().module.instruments[0].name, "Kick");
}

#[test]
fn pattern_view_follows_playing_order_and_row() {
    let mut m = Module::new(2);
    m.channels = 2;
    m.speed = 1;
    m.bpm = 250;
    m.patterns[0].resize_rows(64, 2);
    m.patterns.push(Pattern::new(64, 2));
    m.orders = vec![0, 1];
    // 50000 Hz at 250 BPM and speed 1 => exactly 500 frames per tick.
    let engine = Arc::new(Mutex::new(Engine::new(m, 50000)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.screen = Screen::Pattern;
    app.selected_order = 1;
    app.pattern.cursor_row = 10;
    app.pattern.scroll_row = 5;

    app.execute_action(Action::PlaySong);
    app.update_playback_follow();
    assert_eq!(
        app.selected_order, 0,
        "view should jump to the playing order"
    );
    assert_eq!(app.pattern.scroll_row, 0);
    assert_eq!(
        app.pattern.view_top, -17,
        "centered follow places row 0 at the center slot"
    );

    // Advance 25 ticks (row 25 of pattern 0) and follow.
    {
        let mut buf = vec![0.0f32; 2 * (25 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    app.update_playback_follow();
    assert_eq!(app.selected_order, 0);
    assert_eq!(app.pattern.scroll_row, 8); // 25 - center row 17
    assert_eq!(app.pattern.view_top, 8);
    let play_row = app.lock().row;
    assert!(
        play_row >= app.pattern.scroll_row && play_row < app.pattern.scroll_row + PAT_VISIBLE_ROWS
    );

    // Advance 9 more ticks: 39 to finish pattern 0 and 2 rows into order 1.
    {
        let mut buf = vec![0.0f32; 2 * (41 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    app.update_playback_follow();
    assert_eq!(app.lock().song_pos, 1);
    assert_eq!(
        app.selected_order, 1,
        "view should follow into the next order"
    );
    assert_eq!(app.lock().row, 2);
    assert_eq!(app.pattern.scroll_row, 0);
    assert_eq!(
        app.pattern.view_top, -15,
        "row 2 centered keeps the previous order rows above row 0"
    );

    // Ctrl+F toggles follow off; manual order selection then stays put.
    app.handle_keys(&[Key::F], false, true);
    assert!(!app.pattern.follow_playback);
    app.execute_action(Action::OrderSelect(0));
    assert_eq!(app.selected_order, 0);
    {
        let mut buf = vec![0.0f32; 2 * (3 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    app.update_playback_follow();
    assert_eq!(
        app.selected_order, 0,
        "follow is off, so the view stays on order 0"
    );
    app.handle_keys(&[Key::F], false, true);
    assert!(app.pattern.follow_playback);
    app.update_playback_follow();
    assert_eq!(
        app.selected_order, 1,
        "re-enabling follow snaps the view back to playback"
    );
}

#[test]
fn edit_step_shortcuts_and_note_entry_spacing() {
    let mut app = make_app(Module::new(4));
    app.pattern.edit_mode = true;
    app.screen = Screen::Pattern;
    app.pattern.cursor_row = 0;
    app.cursor_channel = 0;
    app.pattern.cursor_pos = 0;

    // Ctrl+4 sets an edit step of four rows.
    app.handle_keys(&[Key::Key4], false, true);
    assert_eq!(app.pattern.edit_step, 4);
    app.handle_keys(&[Key::Z], false, false);
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, 49);
    assert_eq!(app.pattern.cursor_row, 4);
    app.handle_keys(&[Key::X], false, false);
    assert_eq!(app.lock().module.patterns[0].get(4, 0, 4).note, 51);
    assert_eq!(app.pattern.cursor_row, 8);

    // Note-off uses the same edit step.
    app.handle_keys(&[Key::Key1], false, false);
    assert_eq!(app.lock().module.patterns[0].get(8, 0, 4).note, NOTE_OFF);
    assert_eq!(app.pattern.cursor_row, 12);

    // Ctrl+0 stays on the current row for repeated overdubs.
    app.handle_keys(&[Key::Key0], false, true);
    assert_eq!(app.pattern.edit_step, 0);
    app.pattern.cursor_row = 0;
    app.handle_keys(&[Key::Z], false, false);
    app.handle_keys(&[Key::X], false, false);
    assert_eq!(app.pattern.cursor_row, 0);
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, 51);

    // Ctrl+= / Ctrl+- step the edit step up and down, clamped to 0..=MAX.
    app.handle_keys(&[Key::Equal], false, true);
    assert_eq!(app.pattern.edit_step, 1);
    app.handle_keys(&[Key::Minus], false, true);
    app.handle_keys(&[Key::Minus], false, true);
    assert_eq!(app.pattern.edit_step, 0);
    app.handle_keys(&[Key::Equal], false, true);
    app.handle_keys(&[Key::Equal], false, true);
    assert_eq!(app.pattern.edit_step, 2);
    for _ in 0..200 {
        app.handle_keys(&[Key::Equal], false, true);
    }
    assert_eq!(app.pattern.edit_step, MAX_EDIT_STEP);

    // MIDI step entry advances by the same edit step from the cursor row.
    app.set_edit_step(4);
    app.pattern.cursor_row = 0;
    app.cursor_channel = 1;
    app.pattern.cursor_pos = 0;
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 64,
        velocity: 100,
    });
    assert_eq!(app.lock().module.patterns[0].get(0, 1, 4).note, 53); // E-4
    assert_eq!(app.pattern.cursor_row, 4);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 64,
    });
}

#[test]
fn insert_and_delete_pattern_row_shortcuts() {
    let mut app = make_app(Module::new(4));
    app.pattern.edit_mode = true;
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        for r in 0..4u8 {
            pat.set(
                r as usize,
                0,
                4,
                Cell {
                    note: 49 + r,
                    instrument: 1,
                    ..Cell::default()
                },
            );
        }
        pat.set(
            2,
            1,
            4,
            Cell {
                note: 60,
                instrument: 2,
                ..Cell::default()
            },
        );
    }
    app.pattern.cursor_row = 1;
    app.cursor_channel = 0;
    app.pattern.cursor_pos = 0;

    // Insert pushes rows down in the cursor channel only.
    app.handle_keys(&[Key::Insert], false, false);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(0, 0, 4).note, 49);
        assert_eq!(pat.get(1, 0, 4).note, 0);
        assert_eq!(pat.get(2, 0, 4).note, 50);
        assert_eq!(pat.get(3, 0, 4).note, 51);
        assert_eq!(pat.get(4, 0, 4).note, 52);
        assert_eq!(pat.get(2, 1, 4).note, 60);
    }
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(app.lock().module.patterns[0].get(1, 0, 4).note, 50);

    // Shift+Delete removes the row and pulls rows below up.
    app.pattern.cursor_row = 1;
    app.cursor_channel = 0;
    app.handle_keys(&[Key::Delete], true, false);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(0, 0, 4).note, 49);
        assert_eq!(pat.get(1, 0, 4).note, 51);
        assert_eq!(pat.get(2, 0, 4).note, 52);
        assert_eq!(pat.get(3, 0, 4).note, 0);
        assert_eq!(pat.get(2, 1, 4).note, 60);
    }

    // Both line operations require EDIT mode.
    app.pattern.edit_mode = false;
    let before = app.lock().module.patterns[0].clone();
    app.handle_keys(&[Key::Insert], false, false);
    app.handle_keys(&[Key::Delete], true, false);
    assert_eq!(app.lock().module.patterns[0], before);
}

#[test]
fn track_copy_paste_and_copy_scopes() {
    let mut app = make_app(Module::new(4));
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        pat.set(
            0,
            0,
            4,
            Cell {
                note: 49,
                instrument: 1,
                volume: 0x30,
                effect: FX_SET_SPEED,
                param: 6,
                ..Cell::default()
            },
        );
        pat.set(
            2,
            0,
            4,
            Cell {
                note: 55,
                instrument: 2,
                volume: 0x20,
                effect: FX_VIBRATO,
                param: 0x34,
                ..Cell::default()
            },
        );
        pat.set(
            63,
            0,
            4,
            Cell {
                note: 60,
                instrument: 3,
                ..Cell::default()
            },
        );
    }

    // Ctrl+Shift+C copies the whole current track, regardless of cursor row.
    app.cursor_channel = 0;
    app.pattern.cursor_row = 30;
    app.pattern.cursor_pos = 0;
    app.handle_keys(&[Key::C], true, true);
    {
        let clip = app.pattern.clip.as_ref().expect("track copied");
        assert_eq!(clip.rows, 64);
        assert_eq!(clip.cols, 1);
        assert_eq!(clip.scope, CopyScope::All);
    }

    // Whole-track paste anchors at row 0 of the destination channel.
    {
        let mut eng = app.lock();
        eng.module.patterns[0].set(
            10,
            1,
            4,
            Cell {
                note: 40,
                instrument: 4,
                volume: 0x40,
                effect: FX_TREMOLO,
                param: 0x12,
                ..Cell::default()
            },
        );
    }
    app.cursor_channel = 1;
    app.pattern.cursor_row = 20;
    app.handle_keys(&[Key::V], true, true);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        let c0 = pat.get(0, 1, 4);
        assert_eq!(c0.note, 49);
        assert_eq!(c0.instrument, 1);
        assert_eq!(c0.volume, 0x30);
        assert_eq!(c0.effect, FX_SET_SPEED);
        assert_eq!(c0.param, 6);
        assert_eq!(pat.get(2, 1, 4).note, 55);
        assert_eq!(pat.get(2, 1, 4).effect, FX_VIBRATO);
        assert_eq!(pat.get(63, 1, 4).note, 60);
        assert!(pat.get(10, 1, 4).is_empty());
    }
    assert_eq!(app.pattern.cursor_row, 0);
    assert_eq!(app.cursor_channel, 1);
    assert_eq!(app.pattern.sel.unwrap().bounds(), (0, 63, 1, 1));

    // Undo restores the destination track, including overwritten blank rows.
    app.handle_keys(&[Key::Z], false, true);
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(0, 1, 4).note, 0);
        assert_eq!(eng.module.patterns[0].get(10, 1, 4).note, 40);
    }

    // Copy scope cycle: ALL -> NOTE+INS -> NOTE -> ALL.
    app.handle_keys(&[Key::F], true, true);
    assert_eq!(app.pattern.copy_scope, CopyScope::NoteIns);
    app.cursor_channel = 0;
    app.handle_keys(&[Key::C], true, true);
    assert_eq!(app.pattern.clip.as_ref().unwrap().scope, CopyScope::NoteIns);
    // The scope captured with the copy is used by a later paste even if the
    // current scope setting is cycled in between.
    app.handle_keys(&[Key::F], true, true);
    assert_eq!(app.pattern.copy_scope, CopyScope::NoteOnly);
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        pat.set(
            0,
            2,
            4,
            Cell {
                note: 30,
                instrument: 9,
                volume: 0x25,
                effect: FX_VIBRATO,
                param: 0x33,
                ..Cell::default()
            },
        );
        pat.set(
            2,
            2,
            4,
            Cell {
                note: 31,
                instrument: 8,
                volume: 0x41,
                effect: 0,
                param: 0,
                ..Cell::default()
            },
        );
    }
    app.cursor_channel = 2;
    app.pattern.cursor_row = 0;
    app.handle_keys(&[Key::V], true, true);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        let c0 = pat.get(0, 2, 4);
        assert_eq!(c0.note, 49);
        assert_eq!(c0.instrument, 1);
        assert_eq!(c0.volume, 0x25, "target volume preserved");
        assert_eq!(c0.effect, FX_VIBRATO, "target effect preserved");
        assert_eq!(c0.param, 0x33);
        let c2 = pat.get(2, 2, 4);
        assert_eq!(c2.note, 55);
        assert_eq!(c2.instrument, 2);
        assert_eq!(c2.volume, 0x41);
    }

    // Block copy in NOTE-only scope leaves target instrument/volume/fx alone.
    {
        let mut eng = app.lock();
        eng.module.patterns[0].set(
            0,
            3,
            4,
            Cell {
                note: 10,
                instrument: 7,
                volume: 0x22,
                effect: FX_TONE_PORTA,
                param: 0x15,
                ..Cell::default()
            },
        );
    }
    app.cursor_channel = 0;
    app.pattern.cursor_row = 0;
    app.pattern.cursor_pos = 0;
    app.pattern.sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 0,
        row: 0,
        ch: 0,
    });
    app.handle_keys(&[Key::C], false, true);
    assert_eq!(
        app.pattern.clip.as_ref().unwrap().scope,
        CopyScope::NoteOnly
    );
    app.cursor_channel = 3;
    app.pattern.cursor_row = 0;
    app.pattern.sel = None;
    app.handle_keys(&[Key::V], false, true);
    {
        let eng = app.lock();
        let c = eng.module.patterns[0].get(0, 3, 4);
        assert_eq!(c.note, 49);
        assert_eq!(c.instrument, 7, "NOTE scope keeps target instrument");
        assert_eq!(c.volume, 0x22);
        assert_eq!(c.effect, FX_TONE_PORTA);
        assert_eq!(c.param, 0x15);
    }

    // Cut in NOTE-only scope clears only the note field.
    app.pattern.sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 3,
        row: 0,
        ch: 3,
    });
    app.handle_keys(&[Key::X], false, true);
    {
        let eng = app.lock();
        let c = eng.module.patterns[0].get(0, 3, 4);
        assert_eq!(c.note, 0);
        assert_eq!(c.instrument, 7);
        assert_eq!(c.volume, 0x22);
        assert_eq!(c.effect, FX_TONE_PORTA);
    }
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(app.lock().module.patterns[0].get(0, 3, 4).note, 49);

    // Cycle back to ALL and verify whole-track cut clears the entire channel.
    app.handle_keys(&[Key::F], true, true);
    assert_eq!(app.pattern.copy_scope, CopyScope::All);
    app.cursor_channel = 3;
    app.handle_keys(&[Key::X], true, true);
    assert_eq!(app.pattern.clip.as_ref().unwrap().scope, CopyScope::All);
    assert!(app.lock().module.patterns[0].get(0, 3, 4).is_empty());
    app.handle_keys(&[Key::Z], false, true);
    {
        let eng = app.lock();
        let c = eng.module.patterns[0].get(0, 3, 4);
        assert_eq!(c.note, 49);
        assert_eq!(c.instrument, 7);
        assert_eq!(c.volume, 0x22);
        assert_eq!(c.effect, FX_TONE_PORTA);
    }
}

#[test]
fn pattern_tools_fill_reverse_fade_echo_and_log_interp() {
    let mut m = Module::new(4);
    m.channels = 4;
    m.patterns[0].resize_rows(16, 4);
    let engine = Arc::new(Mutex::new(Engine::new(m, 44100)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.screen = Screen::Pattern;
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        pat.set(
            0,
            0,
            4,
            Cell {
                note: 49,
                instrument: 1,
                ..Cell::default()
            },
        );
    }

    // Fill Down tiles rows 0..=1 (note then rest) down to the pattern end.
    app.pattern.sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 0,
        row: 1,
        ch: 0,
    });
    app.open_pattern_tools();
    assert!(matches!(app.dialog, Some(Dialog::PatternTools(_))));
    app.pattern_tools_apply();
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(0, 0, 4).note, 49);
        assert_eq!(pat.get(1, 0, 4).note, 0);
        assert_eq!(pat.get(2, 0, 4).note, 49);
        assert_eq!(pat.get(4, 0, 4).note, 49);
        assert_eq!(pat.get(14, 0, 4).note, 49);
        assert_eq!(pat.get(15, 0, 4).note, 0);
    }
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(app.lock().module.patterns[0].get(2, 0, 4).note, 0);

    // Reverse selected rows in channel 0.
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        for r in 0..4u8 {
            pat.set(
                r as usize,
                0,
                4,
                Cell {
                    note: 49 + r,
                    instrument: 1,
                    ..Cell::default()
                },
            );
        }
    }
    app.pattern.sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 0,
        row: 3,
        ch: 0,
    });
    app.open_pattern_tools();
    app.pattern_tools_select(1); // REVERSE
    app.pattern_tools_apply();
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(0, 0, 4).note, 52);
        assert_eq!(pat.get(1, 0, 4).note, 51);
        assert_eq!(pat.get(2, 0, 4).note, 50);
        assert_eq!(pat.get(3, 0, 4).note, 49);
    }

    // Fade out channel 1, fade in channel 2 over rows 0..=3.
    app.pattern.sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 1,
        row: 3,
        ch: 1,
    });
    app.open_pattern_tools();
    app.pattern_tools_select(2); // FADE OUT
    app.pattern_tools_apply();
    app.pattern.sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 2,
        row: 3,
        ch: 2,
    });
    app.open_pattern_tools();
    app.pattern_tools_select(3); // FADE IN
    app.pattern_tools_apply();
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        let vols_out: Vec<u8> = (0..4).map(|r| pat.get(r, 1, 4).volume).collect();
        assert_eq!(vols_out, vec![0x50, 0x10 + 43, 0x10 + 21, 0x10]);
        let vols_in: Vec<u8> = (0..4).map(|r| pat.get(r, 2, 4).volume).collect();
        assert_eq!(vols_in, vec![0x10, 0x10 + 21, 0x10 + 43, 0x50]);
    }

    // Echo a one-row cell into channel 3: default offset 1, 3 copies, 50%.
    {
        let mut eng = app.lock();
        eng.module.patterns[0].set(
            0,
            3,
            4,
            Cell {
                note: 49,
                instrument: 1,
                volume: 0x50,
                effect: 0,
                param: 0,
                ..Cell::default()
            },
        );
    }
    app.pattern.sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 3,
        row: 0,
        ch: 3,
    });
    app.open_pattern_tools();
    app.pattern_tools_select(4); // ECHO
    app.pattern_tools_apply();
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        for (r, expected_vol) in [(1usize, 32u8), (2, 16), (3, 8)] {
            let c = pat.get(r, 3, 4);
            assert_eq!(c.note, 49);
            assert_eq!(c.volume, 0x10 + expected_vol);
        }
    }

    // Logarithmic interpolation: ch2 rows 0..=4 from 64 down to 16.
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        for r in 0..5 {
            let mut cell = pat.get(r, 2, 4);
            cell.volume = 0;
            pat.set(r, 2, 4, cell);
        }
        let mut top = pat.get(0, 2, 4);
        top.volume = 0x50;
        pat.set(0, 2, 4, top);
        let mut bot = pat.get(4, 2, 4);
        bot.volume = 0x20; // volume 16
        pat.set(4, 2, 4, bot);
    }
    app.pattern.sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 2,
        row: 4,
        ch: 2,
    });
    app.open_pattern_tools();
    app.pattern_tools_select(5); // LOG INTERP
    app.pattern_tools_apply();
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(2, 2, 4).volume, 0x10 + 32);
        assert_eq!(pat.get(1, 2, 4).volume, 0x10 + 45);
        assert_eq!(pat.get(3, 2, 4).volume, 0x10 + 23);
    }

    // Apply without a selection reports an inline error and keeps the dialog.
    app.pattern.sel = None;
    app.open_pattern_tools();
    app.pattern_tools_apply();
    match &app.dialog {
        Some(Dialog::PatternTools(st)) => assert!(!st.message.is_empty()),
        _ => panic!("Pattern Tools should stay open on validation error"),
    }
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
}

#[test]
fn pattern_wrap_step_entry_crosses_into_next_order() {
    let mut m = Module::new(2);
    m.channels = 2;
    m.patterns[0].resize_rows(4, 2);
    m.patterns.push(Pattern::new(4, 2));
    m.orders = vec![0, 1];
    let engine = Arc::new(Mutex::new(Engine::new(m, 44100)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.pattern.edit_mode = true;
    app.screen = Screen::Pattern;
    app.pattern.cursor_row = 3;
    app.cursor_channel = 0;
    app.pattern.cursor_pos = 0;

    // Default: wraps within the current pattern.
    app.handle_keys(&[Key::Z], false, false);
    assert_eq!(app.lock().module.patterns[0].get(3, 0, 2).note, 49);
    assert_eq!(app.selected_order, 0);
    assert_eq!(app.pattern.cursor_row, 0);

    // Ctrl+W enables next-order wrap.
    app.handle_keys(&[Key::W], false, true);
    assert!(app.pattern.wrap_next);
    app.selected_order = 0;
    app.pattern.cursor_row = 3;
    app.pattern.cursor_pos = 0;
    app.handle_keys(&[Key::X], false, false); // D-4 at row 3, then next order row 0
    assert_eq!(app.lock().module.patterns[0].get(3, 0, 2).note, 51);
    assert_eq!(app.selected_order, 1);
    assert_eq!(app.pattern.cursor_row, 0);

    // Overshooting with edit step 2 lands one row into the next pattern.
    app.set_edit_step(2);
    app.selected_order = 0;
    app.pattern.cursor_row = 3;
    app.pattern.cursor_pos = 0;
    app.handle_keys(&[Key::E], false, false); // E-4
    assert_eq!(app.selected_order, 1);
    assert_eq!(app.pattern.cursor_row, 1);

    // At the last order there is nowhere next, so it wraps in place.
    app.set_edit_step(1);
    app.selected_order = 1;
    app.pattern.cursor_row = 3;
    app.pattern.cursor_pos = 0;
    app.handle_keys(&[Key::Z], false, false);
    assert_eq!(app.selected_order, 1);
    assert_eq!(app.pattern.cursor_row, 0);
}

#[test]
fn chord_mode_spreads_notes_and_live_recording() {
    let mut app = make_app(Module::new(4));
    app.pattern.edit_mode = true;
    app.screen = Screen::Pattern;
    app.octave = 4;
    app.pattern.cursor_row = 0;
    app.cursor_channel = 0;
    app.pattern.cursor_pos = 0;

    // Ctrl+H enables chord mode (default MAJOR: root, +4, +7).
    app.handle_keys(&[Key::H], false, true);
    assert!(app.pattern.chord_mode);
    assert_eq!(app.chord_name(), "MAJOR");
    app.handle_keys(&[Key::Z], false, false); // C-4 -> C-4 E-4 G-4
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(0, 0, 4).note, 49);
        assert_eq!(pat.get(0, 1, 4).note, 53);
        assert_eq!(pat.get(0, 2, 4).note, 56);
        assert_eq!(pat.get(0, 3, 4).note, 0);
        assert_eq!(pat.get(0, 1, 4).instrument, 1);
    }
    // Note-off spreads across the same chord channels.
    app.handle_keys(&[Key::Key1], false, false);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(1, 0, 4).note, NOTE_OFF);
        assert_eq!(pat.get(1, 1, 4).note, NOTE_OFF);
        assert_eq!(pat.get(1, 2, 4).note, NOTE_OFF);
        assert_eq!(pat.get(1, 3, 4).note, 0);
    }

    // Ctrl+Shift+H cycles chord type; starting on channel 1 uses 1..=3.
    app.handle_keys(&[Key::H], true, true);
    assert_eq!(app.chord_name(), "MINOR");
    app.pattern.cursor_row = 2;
    app.cursor_channel = 1;
    app.pattern.cursor_pos = 0;
    app.handle_keys(&[Key::Z], false, false);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(2, 1, 4).note, 49);
        assert_eq!(pat.get(2, 2, 4).note, 52);
        assert_eq!(pat.get(2, 3, 4).note, 56);
    }

    // Live-recorded chord: written across channels and OFF'd on release.
    let mut m = Module::new(4);
    m.channels = 4;
    m.speed = 1;
    m.bpm = 250;
    let engine = Arc::new(Mutex::new(Engine::new(m, 50000)));
    let mut live = App::new(engine, false, "test".into(), None);
    live.screen = Screen::Pattern;
    live.cursor_channel = 1;
    live.pattern.cursor_pos = 0;
    live.pattern.chord_mode = true; // MAJOR
    live.execute_action(Action::ToggleRecord);
    live.execute_action(Action::PlayPattern);
    live.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    {
        let eng = live.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(0, 1, 4).note, 49);
        assert_eq!(pat.get(0, 2, 4).note, 53);
        assert_eq!(pat.get(0, 3, 4).note, 56);
    }
    {
        let mut buf = vec![0.0f32; 2 * (2 * 500 + 1)];
        live.lock().render(&mut buf);
    }
    live.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });
    {
        let eng = live.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(2, 1, 4).note, NOTE_OFF);
        assert_eq!(pat.get(2, 2, 4).note, NOTE_OFF);
        assert_eq!(pat.get(2, 3, 4).note, NOTE_OFF);
    }
    live.execute_action(Action::Stop);
}

#[test]
fn numeric_field_edit_is_one_undo_step() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Sample;
    assert!(click_spot(&mut app, Action::SampleTab(2)));
    let orig = app.lock().module.instruments[0].samples[0].volume;
    app.undo.clear();
    app.redo.clear();
    assert!(click_spot(
        &mut app,
        Action::NumFieldSelect(NumField::SmpVolume)
    ));
    app.handle_keys(&[Key::Key4, Key::Key8], false, false);
    assert_eq!(app.lock().module.instruments[0].samples[0].volume, 48);
    assert_eq!(app.undo.len(), 1, "one field session = one undo step");
    app.handle_keys(&[Key::Enter], false, false);
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(app.lock().module.instruments[0].samples[0].volume, orig);
    app.handle_keys(&[Key::Y], false, true);
    assert_eq!(app.lock().module.instruments[0].samples[0].volume, 48);
}

#[test]
fn pattern_row_preview_plays_all_channels_in_row() {
    let mut m = Module::new(2);
    m.orders = vec![0];
    m.patterns[0] = Pattern::new(4, 2);
    for i in 0..2 {
        m.instruments[i] = Instrument {
            name: format!("I{}", i + 1),
            sample_map: [0; 96],
            samples: vec![Sample {
                name: "Wave".into(),
                data: vec![0.5; 64].into(),
                volume: 64,
                panning: 128,
                loop_start: 0,
                loop_length: 64,
                loop_type: LoopType::Forward,
                bits: 16,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
    }
    m.patterns[0].set(
        0,
        0,
        2,
        Cell {
            note: 49,
            instrument: 1,
            ..Cell::default()
        },
    );
    m.patterns[0].set(
        0,
        1,
        2,
        Cell {
            note: 61,
            instrument: 2,
            ..Cell::default()
        },
    );
    let mut app = make_app(m);
    app.screen = Screen::Pattern;

    assert!(app.preview_pattern_row(0, 0));
    assert!(app.pattern_preview_active);
    {
        let eng = app.lock();
        assert!(eng.row_preview_active());
        assert_eq!(eng.row, 0);
        assert_eq!(eng.channel_note(0), 49);
        assert_eq!(eng.channel_note(1), 61);
        assert_eq!(eng.preview_channels, Some((0, 2)));
    }
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Preview row 00 (2 channels)"));

    // An empty row stops the current audition and does not start a new one.
    assert!(!app.preview_pattern_row(0, 2));
    assert!(!app.pattern_preview_active);
    assert!(!app.lock().row_preview_active());

    // Active playback is never interrupted by a row preview request.
    app.lock().play_pattern(0, 0);
    assert!(!app.preview_pattern_row(0, 0));
    {
        let eng = app.lock();
        assert!(eng.transport_playing());
        assert!(!eng.row_preview_active());
    }
    app.execute_action(Action::Stop);
}

#[test]
fn pattern_arrow_cursor_movement_previews_cells() {
    let mut m = Module::new(2);
    m.orders = vec![0];
    m.patterns[0] = Pattern::new(4, 2);
    let mut ins = Instrument::default();
    ins.name = "Sine".into();
    ins.samples.push(Sample {
        name: "Wave".into(),
        data: (0..64).map(|i| (i as f32 * 0.2).sin() * 0.5).collect(),
        loop_type: LoopType::Forward,
        loop_length: 64,
        ..Sample::default()
    });
    ins.sample_map = [0; 96];
    m.instruments[0] = ins;
    m.patterns[0].set(
        0,
        0,
        2,
        Cell {
            note: 49,
            instrument: 1,
            ..Cell::default()
        },
    );
    m.patterns[0].set(
        1,
        0,
        2,
        Cell {
            note: 61,
            instrument: 1,
            ..Cell::default()
        },
    );
    m.patterns[0].set(
        2,
        0,
        2,
        Cell {
            note: 73,
            instrument: 1,
            ..Cell::default()
        },
    );
    let mut app = make_app(m);
    app.screen = Screen::Pattern;
    app.pattern.cursor_row = 0;
    app.cursor_channel = 0;

    // Down/Up move the cursor and audition the destination cell.
    app.handle_keys(&[Key::Down], false, false);
    assert_eq!(app.pattern.cursor_row, 1);
    assert!(app.pattern_preview_active);
    {
        let eng = app.lock();
        assert!(eng.row_preview_active());
        assert_eq!(eng.row, 1);
        assert_eq!(eng.channel_note(0), 61);
    }
    assert!(app.status_message().unwrap_or("").contains("Preview C-5"));
    app.handle_keys(&[Key::Up], false, false);
    assert_eq!(app.pattern.cursor_row, 0);
    {
        let eng = app.lock();
        assert!(eng.row_preview_active());
        assert_eq!(eng.row, 0);
        assert_eq!(eng.channel_note(0), 49);
    }
    assert!(app.status_message().unwrap_or("").contains("Preview C-4"));

    // Moving onto an empty cell stops the previous preview.
    app.pattern.cursor_row = 3;
    app.handle_keys(&[Key::Up], false, false);
    assert_eq!(app.pattern.cursor_row, 2);
    assert!(app.pattern_preview_active);
    app.handle_keys(&[Key::Down], false, false);
    assert_eq!(app.pattern.cursor_row, 3);
    assert!(!app.pattern_preview_active);
    assert!(!app.lock().row_preview_active());

    // Shift+Down extends selection and must not trigger audition.
    app.pattern.cursor_row = 0;
    app.handle_keys(&[Key::Down], true, false);
    assert_eq!(app.pattern.cursor_row, 1);
    assert!(!app.lock().row_preview_active());

    // Active playback: cursor moves but preview never interrupts playback.
    app.pattern.cursor_row = 0;
    app.lock().play_pattern(0, 0);
    app.handle_keys(&[Key::Down], false, false);
    assert_eq!(app.pattern.cursor_row, 1);
    {
        let eng = app.lock();
        assert!(eng.transport_playing());
        assert!(!eng.row_preview_active());
    }
    app.execute_action(Action::Stop);
}

#[test]
fn pattern_instrument_entry_supports_slot_255() {
    let mut app = make_app(Module::new(4));
    app.pattern.edit_mode = true;
    app.execute_action(Action::OrderSelect(0));
    app.pattern.cursor_row = 0;
    app.cursor_channel = 0;
    app.pattern.cursor_pos = 0;
    // Right -> instrument tens, type F F -> slot 255 (hex FF).
    app.handle_keys(&[Key::Right, Key::F, Key::F], false, false);
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).instrument, 255);
    // 0 5 -> slot 5.
    app.pattern.cursor_pos = 1;
    app.handle_keys(&[Key::Key0, Key::Key5], false, false);
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).instrument, 5);
}
