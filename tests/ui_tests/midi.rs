//! MIDI keyboard, controller and live recording workflows.

use super::*;

#[test]
fn midi_keyboard_preview_recording_and_sustain() {
    let mut app = make_app(build_demo_song());
    // F3 preview without touching the pattern.
    app.screen = Screen::Instrument;
    app.select_instrument(1);
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    assert!(app.preview_active);
    assert_eq!(app.preview_note, Some(49)); // middle C = C-4
    let mut buf = vec![0.0f32; 256];
    app.lock().render(&mut buf);
    assert!(buf.iter().any(|v| v.abs() > 0.0));
    app.update_preview_hold(&[]); // MIDI note still held: must not stop preview
    assert!(app.preview_active);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });
    assert!(!app.preview_active);

    // Out-of-range MIDI notes are ignored.
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 5,
        velocity: 90,
    });
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 120,
        velocity: 90,
    });
    assert!(!app.preview_active);

    // Sustain pedal holds released notes until pedal up.
    app.handle_midi_event(MidiEvent::ControlChange {
        channel: 0,
        controller: 64,
        value: 127,
    });
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });
    assert!(app.preview_active, "sustain pedal keeps the note sounding");
    app.handle_midi_event(MidiEvent::ControlChange {
        channel: 0,
        controller: 64,
        value: 0,
    });
    assert!(!app.preview_active);

    // Pattern EDIT + note column records incoming MIDI notes and advances.
    app.screen = Screen::Pattern;
    app.pattern.edit_mode = true;
    app.pattern.cursor_row = 0;
    app.cursor_channel = 0;
    app.pattern.cursor_pos = 0;
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 62,
        velocity: 100,
    });
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, 51); // D-4
    assert_eq!(app.pattern.cursor_row, 1);
    assert!(app.preview_active);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 62,
    });
    assert!(!app.preview_active);

    // Dialogs swallow MIDI events.
    app.dialog = Some(Dialog::Message {
        title: "test".into(),
        lines: vec!["busy".into()],
        error: false,
    });
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    assert!(!app.preview_active);
}

#[test]
fn live_record_button_midi_and_keyboard_while_playing() {
    // 50000 Hz, 250 BPM, speed 1 => exactly 500 frames per row.
    let mut m = Module::new(2);
    m.channels = 2;
    m.speed = 1;
    m.bpm = 250;
    m.patterns[0].resize_rows(64, 2);
    let engine = Arc::new(Mutex::new(Engine::new(m, 50000)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.screen = Screen::Pattern;
    app.cursor_channel = 1;
    app.pattern.cursor_row = 10;
    app.pattern.cursor_pos = 3; // live record works outside the note column

    // The top-bar REC button arms live recording.
    assert!(click_spot(&mut app, Action::ToggleRecord));
    assert!(app.live_record);

    app.execute_action(Action::PlayPattern);
    assert_eq!(app.lock().row, 0);
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(0, 1, 2);
        assert_eq!(cell.note, 49); // C-4
        assert_eq!(cell.instrument, 1);
    }
    assert_eq!(
        app.pattern.cursor_row, 10,
        "live record must not move the edit cursor"
    );
    assert!(app.preview_active);

    // Advance two rows and release: note-off lands at the release row.
    {
        let mut buf = vec![0.0f32; 2 * (2 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    assert_eq!(app.lock().row, 2);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(0, 1, 2).note, 49);
        assert_eq!(eng.module.patterns[0].get(2, 1, 2).note, NOTE_OFF);
        assert_eq!(eng.module.patterns[0].get(2, 1, 2).instrument, 0);
    }
    assert!(!app.preview_active);

    // Computer-keyboard piano keys live-record too (even with cursor in FX).
    app.cursor_channel = 0;
    app.handle_keys(&[Key::Z], false, false);
    assert_eq!(app.lock().module.patterns[0].get(2, 0, 2).note, 49);
    assert!(app.preview_active);
    assert_eq!(app.pattern.cursor_row, 10);
    {
        let mut buf = vec![0.0f32; 2 * (2 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    assert_eq!(app.lock().row, 4);
    app.update_preview_hold(&[]);
    assert_eq!(app.lock().module.patterns[0].get(4, 0, 2).note, NOTE_OFF);
    assert!(!app.preview_active);

    // Disarming REC turns live recording off again.
    app.execute_action(Action::ToggleRecord);
    assert!(!app.live_record);
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 64,
        velocity: 100,
    });
    assert_eq!(app.lock().module.patterns[0].get(4, 0, 2).note, NOTE_OFF);
    assert_eq!(app.lock().module.patterns[0].get(5, 0, 2).note, 0);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 64,
    });
    app.execute_action(Action::Stop);
}

#[test]
fn live_record_targets_playing_pattern_and_waits_for_sustain_release() {
    let mut m = Module::new(1);
    m.channels = 1;
    m.speed = 1;
    m.bpm = 250;
    m.patterns[0].resize_rows(64, 1);
    m.patterns.push(Pattern::new(64, 1));
    m.orders = vec![0, 1];
    let engine = Arc::new(Mutex::new(Engine::new(m, 50000)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.screen = Screen::Pattern;
    app.selected_order = 0; // view deliberately left on pattern 0
    app.cursor_channel = 0;
    app.pattern.cursor_row = 12;
    app.pattern.cursor_pos = 0;

    app.execute_action(Action::ToggleRecord);
    app.execute_action(Action::PlaySong);
    {
        let mut buf = vec![0.0f32; 2 * (65 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    let (song_pos, row) = {
        let eng = app.lock();
        (eng.song_pos, eng.row)
    };
    assert_eq!(song_pos, 1);
    assert_eq!(row, 1);

    app.handle_midi_event(MidiEvent::ControlChange {
        channel: 0,
        controller: 64,
        value: 127,
    });
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 67,
        velocity: 100,
    });
    // Written into the *playing* pattern (pattern 1), not the viewed one.
    assert_eq!(app.lock().module.patterns[1].get(1, 0, 1).note, 56); // G-4
    assert_eq!(app.lock().module.patterns[0].get(1, 0, 1).note, 0);

    // Releasing under sustain waits; pedal-up writes OFF at the release row.
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 67,
    });
    assert_eq!(app.lock().module.patterns[1].get(2, 0, 1).note, 0);
    {
        let mut buf = vec![0.0f32; 2 * (2 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    assert_eq!(app.lock().row, 3);
    app.handle_midi_event(MidiEvent::ControlChange {
        channel: 0,
        controller: 64,
        value: 0,
    });
    assert_eq!(app.lock().module.patterns[1].get(1, 0, 1).note, 56);
    assert_eq!(app.lock().module.patterns[1].get(3, 0, 1).note, NOTE_OFF);

    // Stopping clears held live-record state and releases the preview.
    app.execute_action(Action::Stop);
    assert!(app.live_recorded.is_empty());
    assert!(app.live_record, "REC stays armed until toggled off");
    app.execute_action(Action::ToggleRecord);
    assert!(!app.live_record);
}

#[test]
fn launchkey_transport_navigation_and_knobs() {
    let mut m = Module::new(4);
    m.channels = 4;
    m.orders = vec![0, 0];
    m.patterns[0].resize_rows(64, 4);
    let engine = Arc::new(Mutex::new(Engine::new(m, 44100)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.screen = Screen::Pattern;
    app.pattern.cursor_row = 0;
    app.cursor_channel = 0;

    // Play toggles transport (Play from cursor; second press stops).
    app.handle_midi_input_event(launchkey_cc(115, 127));
    assert!(app.lock().playing);
    assert_eq!(app.lock().mode, loomtrak_studio::engine::PlayMode::Song);
    app.handle_midi_input_event(launchkey_cc(115, 127));
    assert!(!app.lock().playing);

    // Shift+Play loops the current pattern.
    app.handle_midi_input_event(launchkey_cc(108, 127));
    assert!(app.launchkey_shift);
    app.handle_midi_input_event(launchkey_cc(115, 127));
    assert!(app.lock().playing);
    assert_eq!(app.lock().mode, loomtrak_studio::engine::PlayMode::Pattern);
    app.execute_action(Action::Stop);
    app.handle_midi_input_event(launchkey_cc(108, 0));
    assert!(!app.launchkey_shift);

    // Record arms live recording and starts a pattern loop when stopped.
    app.handle_midi_input_event(launchkey_cc(117, 127));
    assert!(app.live_record);
    assert!(app.lock().playing);
    assert_eq!(app.lock().mode, loomtrak_studio::engine::PlayMode::Pattern);
    app.handle_midi_input_event(launchkey_cc(117, 127));
    assert!(!app.live_record);
    assert!(app.lock().playing, "record disarm leaves playback running");
    app.execute_action(Action::Stop);

    // Scene Launch (>) starts pattern playback.
    app.handle_midi_input_event(launchkey_cc(104, 127));
    assert!(app.lock().playing);
    assert_eq!(app.lock().mode, loomtrak_studio::engine::PlayMode::Pattern);
    app.execute_action(Action::Stop);

    // Shift + Arp/Fixed Chord (CC103/102) steps channels; plain press ignores.
    app.cursor_channel = 0;
    app.handle_midi_input_event(launchkey_cc(103, 127));
    assert_eq!(app.cursor_channel, 0);
    app.handle_midi_input_event(launchkey_cc(108, 127));
    app.handle_midi_input_event(launchkey_cc(103, 127));
    assert_eq!(app.cursor_channel, 3);
    app.handle_midi_input_event(launchkey_cc(102, 127));
    assert_eq!(app.cursor_channel, 0);
    app.handle_midi_input_event(launchkey_cc(108, 0));

    // Knob 1: Tempo 40..240.
    app.handle_midi_input_event(launchkey_cc(21, 127));
    assert_eq!(app.lock().module.bpm, 240);
    assert_eq!(app.lock().bpm, 240);
    app.handle_midi_input_event(launchkey_cc(21, 0));
    assert_eq!(app.lock().module.bpm, 40);

    // Knob 2: Swing 20..80 (50 = straight).
    app.handle_midi_input_event(launchkey_cc(22, 127));
    assert_eq!(app.lock().swing, 80);
    app.handle_midi_input_event(launchkey_cc(22, 64));
    assert_eq!(app.lock().swing, 50);
    app.handle_midi_input_event(launchkey_cc(22, 0));
    assert_eq!(app.lock().swing, 20);

    // Knob 3: Speed 1..31.
    app.handle_midi_input_event(launchkey_cc(23, 127));
    assert_eq!(app.lock().module.speed, 31);
    assert_eq!(app.lock().speed, 31);
    app.handle_midi_input_event(launchkey_cc(23, 0));
    assert_eq!(app.lock().module.speed, 1);

    // Knob 4: Global volume 0..64.
    app.handle_midi_input_event(launchkey_cc(24, 0));
    assert_eq!(app.lock().global_volume, 0);
    app.handle_midi_input_event(launchkey_cc(24, 127));
    assert_eq!(app.lock().global_volume, 64);

    // Knob 5: Edit step 0..64.
    app.handle_midi_input_event(launchkey_cc(25, 127));
    assert_eq!(app.pattern.edit_step, MAX_EDIT_STEP);
    app.handle_midi_input_event(launchkey_cc(25, 0));
    assert_eq!(app.pattern.edit_step, 0);

    // Knob 6: Instrument 1..255.
    app.handle_midi_input_event(launchkey_cc(26, 127));
    assert_eq!(app.selected_instrument, MAX_INSTRUMENTS as u16);
    app.handle_midi_input_event(launchkey_cc(26, 0));
    assert_eq!(app.selected_instrument, 1);

    // Knob 7: selected channel.
    app.handle_midi_input_event(launchkey_cc(27, 127));
    assert_eq!(app.cursor_channel, 3);
    app.handle_midi_input_event(launchkey_cc(27, 0));
    assert_eq!(app.cursor_channel, 0);

    // Shift + knob 4 controls master volume; Shift + knob 7 controls the
    // selected channel's mixer fader without moving the cursor channel.
    app.handle_midi_input_event(launchkey_cc(108, 127));
    app.handle_midi_input_event(launchkey_cc(24, 64));
    assert_eq!(app.lock().master_volume, 101);
    assert_eq!(app.lock().global_volume, 64);
    app.cursor_channel = 2;
    app.handle_midi_input_event(launchkey_cc(27, 127));
    assert_eq!(app.lock().channel_volume[2], MAX_CHANNEL_VOLUME);
    assert_eq!(app.cursor_channel, 2);
    app.handle_midi_input_event(launchkey_cc(108, 0));
    assert!(!app.launchkey_shift);
    // Plain knob 4 still changes only XM global volume.
    app.handle_midi_input_event(launchkey_cc(24, 0));
    assert_eq!(app.lock().global_volume, 0);
    assert_eq!(app.lock().master_volume, 101);

    // Knob 8: selected order.
    app.handle_midi_input_event(launchkey_cc(28, 127));
    assert_eq!(app.selected_order, 1);
    app.handle_midi_input_event(launchkey_cc(28, 0));
    assert_eq!(app.selected_order, 0);

    // MIDI real-time Start/Stop from standalone Play button firmware.
    app.handle_midi_event(MidiEvent::RealTime { status: 0xFA });
    assert!(app.lock().playing);
    app.handle_midi_event(MidiEvent::RealTime { status: 0xFC });
    assert!(!app.lock().playing);
}

#[test]
fn launchkey_session_pads_ssm_modes_and_drum_pads() {
    let mut m = Module::new(4);
    m.channels = 4;
    m.orders = vec![0, 0];
    m.patterns[0].resize_rows(64, 4);
    let engine = Arc::new(Mutex::new(Engine::new(m, 44100)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.screen = Screen::Pattern;

    // Default Session layout: top row pads mute channels 1..8 and are not notes.
    assert_eq!(app.launchkey_pad_mode, 2);
    app.handle_midi_input_event(launchkey_note(0, 96, 100));
    assert!(app.lock().mute[0]);
    assert!(!app.preview_active);
    app.handle_midi_input_event(launchkey_note(0, 97, 100));
    assert!(app.lock().mute[1]);
    app.handle_midi_input_event(launchkey_note(0, 96, 0));
    assert!(app.lock().mute[0], "pad release must not toggle again");

    // Stop/Solo/Mute cycles pad modes: CLIPS -> STOP -> SOLO -> MUTE -> CLIPS.
    // Clips mode launches Jam clips from bottom row.
    app.execute_action(Action::Stop);
    app.handle_midi_input_event(launchkey_note(0, 112, 100));
    assert!(app.lock().playing);
    assert_eq!(app.lock().mode, loomtrak_studio::engine::PlayMode::Jam);
    app.execute_action(Action::Stop);

    // STOP mode: bottom pad silences the channel.
    app.handle_midi_input_event(launchkey_cc(105, 127));
    assert_eq!(app.launchkey_ssm_mode, 1);
    app.handle_midi_input_event(launchkey_note(0, 112, 100));
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Stopped channel 1"));

    // SOLO mode: bottom pad toggles solo on the channel.
    app.handle_midi_input_event(launchkey_cc(105, 127));
    assert_eq!(app.launchkey_ssm_mode, 2);
    app.handle_midi_input_event(launchkey_note(0, 112, 100));
    assert!(app.lock().solo[0]);

    // MUTE mode: bottom pad toggles mute on the channel.
    app.handle_midi_input_event(launchkey_cc(105, 127));
    assert_eq!(app.launchkey_ssm_mode, 3);
    app.lock().mute[0] = false;
    app.handle_midi_input_event(launchkey_note(0, 112, 100));
    assert!(app.lock().mute[0]);

    // Cycle back to Clips.
    app.handle_midi_input_event(launchkey_cc(105, 127));
    assert_eq!(app.launchkey_ssm_mode, 0);

    // Switching the Launchkey to Drum layout makes pads playable/recordable notes.
    app.handle_midi_input_event(launchkey_cc(3, 1));
    assert_eq!(app.launchkey_pad_mode, 1);
    app.handle_midi_input_event(MidiInputEvent {
        event: MidiEvent::NoteOn {
            channel: 9,
            note: 36,
            velocity: 110,
        },
        port: MidiPortKind::LaunchkeyDaw,
    });
    assert!(app.preview_active);
    assert_eq!(app.preview_note, Some(25)); // MIDI 36 -> XM C-2
    app.handle_midi_input_event(MidiInputEvent {
        event: MidiEvent::NoteOff {
            channel: 9,
            note: 36,
        },
        port: MidiPortKind::LaunchkeyDaw,
    });
    assert!(!app.preview_active);

    // Session layout report comes back from CC3.
    app.handle_midi_input_event(launchkey_cc(3, 2));
    assert_eq!(app.launchkey_pad_mode, 2);
}

#[test]
fn launchkey_pad_leds_reflect_mixer_clips_and_drum_state() {
    let mut m = Module::new(4);
    m.channels = 4;
    m.orders = vec![0, 0];
    m.patterns[0].resize_rows(64, 4);
    let engine = Arc::new(Mutex::new(Engine::new(m, 44100)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.launchkey_pad_mode = 2; // Session layout

    // First sync sends all 16 pads.
    let msgs = app.launchkey_led_updates();
    assert_eq!(msgs.len(), 16);
    // Top row: channels 1-4 blue (unmuted), 5-8 off.
    assert!(msgs.contains(&[0x90, 96, 45]));
    assert!(msgs.contains(&[0x90, 99, 45]));
    assert!(msgs.contains(&[0x90, 100, 0]));
    // Bottom row: selected order orange, existing order cyan, absent off.
    assert!(msgs.contains(&[0x90, 112, 9]));
    assert!(msgs.contains(&[0x90, 113, 37]));
    assert!(msgs.contains(&[0x90, 114, 0]));
    // No repeats when nothing changed.
    assert!(app.launchkey_led_updates().is_empty());

    // Muting channel 1 turns its pad yellow.
    app.execute_action(Action::ChannelMute(0));
    let msgs = app.launchkey_led_updates();
    assert_eq!(msgs, vec![[0x90, 96, 13]]);

    // STOP pad mode lights existing channels red.
    app.launchkey_ssm_mode = 1;
    let msgs = app.launchkey_led_updates();
    assert_eq!(msgs.len(), 4);
    for (i, msg) in msgs.iter().enumerate() {
        assert_eq!(*msg, [0x90, 112 + i as u8, 5]);
    }

    // SOLO mode: only soloed channels are blue.
    app.launchkey_ssm_mode = 2;
    let msgs = app.launchkey_led_updates();
    assert!(msgs.iter().all(|m| m[2] == 0));
    app.execute_action(Action::ChannelSolo(1));
    let msgs = app.launchkey_led_updates();
    assert_eq!(msgs, vec![[0x90, 113, 45]]);

    // Switching to Drum layout resets and colors all 16 drum pads blue.
    app.launchkey_pad_mode = 1;
    let msgs = app.launchkey_led_updates();
    assert_eq!(msgs.len(), 16);
    assert!(msgs.iter().all(|m| m[0] == 0x99 && m[2] == 45));
    assert!(msgs.contains(&[0x99, 40, 45])); // top-left drum pad
    assert!(msgs.contains(&[0x99, 36, 45])); // bottom-left drum pad

    // Holding a drum pad lights it green; release returns to blue.
    app.handle_midi_input_event(MidiInputEvent {
        event: MidiEvent::NoteOn {
            channel: 9,
            note: 36,
            velocity: 100,
        },
        port: MidiPortKind::LaunchkeyDaw,
    });
    assert_eq!(app.launchkey_led_updates(), vec![[0x99, 36, 19]]);
    app.handle_midi_input_event(MidiInputEvent {
        event: MidiEvent::NoteOff {
            channel: 9,
            note: 36,
        },
        port: MidiPortKind::LaunchkeyDaw,
    });
    assert_eq!(app.launchkey_led_updates(), vec![[0x99, 36, 45]]);

    // Custom layout leaves device LEDs alone.
    app.launchkey_pad_mode = 5;
    assert!(app.launchkey_led_updates().is_empty());
}

#[test]
fn midi_release_clears_preview_playhead_and_stale_key_state() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Instrument;
    app.select_instrument(1);

    // Normal MIDI note-on starts a long (low-pitched) one-shot preview; release
    // must stop both the sound and sample preview playhead.
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 12,
        velocity: 100,
    });
    let mut buf = vec![0.0f32; 2 * 1000];
    app.lock().render(&mut buf);
    assert!(app.lock().preview_sample_pos(1, 0).is_some());
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 12,
    });
    assert!(
        app.lock().preview_sample_pos(1, 0).is_none(),
        "MIDI release must clear the preview playhead"
    );
    assert!(!app.preview_active);
    assert!(!app.midi_preview_owned);

    // Even if the UI preview flag got out of sync, releasing the last MIDI key
    // still clears the engine preview voice via the MIDI-owned marker.
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 12,
        velocity: 100,
    });
    app.preview_active = false;
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 12,
    });
    assert!(app.lock().preview_sample_pos(1, 0).is_none());

    // A release whose note no longer matches the active note still stops the
    // preview once no keys remain held (stale active-note desync).
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 12,
        velocity: 100,
    });
    app.midi_active_note = Some(64);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 12,
    });
    assert!(app.lock().preview_sample_pos(1, 0).is_none());

    // Keys released while contextual help is open are not left as ghosts.
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    assert!(app.preview_active);
    app.open_context_help();
    assert!(!app.preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_none());
    app.close_context_help();
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });
    assert!(app.midi_keys_down.is_empty());
    // A subsequent note preview plays and releases normally.
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 62,
        velocity: 100,
    });
    assert!(app.preview_active);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 62,
    });
    assert!(!app.preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_none());
}

#[test]
fn midi_live_record_uses_the_arrival_time_and_the_record_offset() {
    // 125 BPM at speed 6: one row is 120 ms, one tick 1000 frames at 50 kHz.
    let mut m = Module::new(2);
    m.channels = 2;
    m.speed = 6;
    m.bpm = 125;
    let engine = Arc::new(Mutex::new(Engine::new(m, 50000)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.settings_path = Some(temp_dir("recoffset").join("settings"));
    app.screen = Screen::Pattern;
    app.cursor_channel = 0;
    app.pattern.cursor_pos = 0;
    app.execute_action(Action::ToggleRecord);
    app.execute_action(Action::PlayPattern);
    // Let the playhead reach row 12 (exactly on a row boundary; a tick
    // ends one frame after its last full frame).
    let render_rows = |app: &App, rows: usize| {
        let mut buf = vec![0.0f32; 2 * 6000];
        for _ in 0..rows {
            app.lock().render(&mut buf);
        }
        let mut one = vec![0.0f32; 2];
        app.lock().render(&mut one);
    };
    render_rows(&app, 12);
    assert_eq!(
        {
            let eng = app.lock();
            (eng.pattern_index, eng.row)
        },
        (0, 12)
    );
    let note = |event| MidiInputEvent {
        event,
        port: MidiPortKind::Generic,
    };
    let ago = |ms: u64| Some(Instant::now() - Duration::from_millis(ms));

    // A note that reached the UI 250 ms after it was pressed (a stalled
    // frame) is written two rows back, where it was played.
    app.handle_midi_input_event_at(
        note(MidiEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
        }),
        ago(250),
    );
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(9, 0, 2).note, 49, "0.25 s before row 12 is row 9");
        assert_eq!(pat.get(10, 0, 2).note, 0);
        assert_eq!(pat.get(12, 0, 2).note, 0);
    }
    // Without audio (tests, screenshots) no output latency is added.
    assert_eq!(app.midi_record_lead(), 0.0);
    assert_eq!(app.midi_record_offset_label(), "0 ms  (+0 ms auto)");

    // The record offset moves notes by whole rows and is remembered.
    app.execute_action(Action::AudioRecordOffset(240));
    assert_eq!(app.midi_record_offset_ms, 240);
    assert_eq!(app.midi_record_offset_label(), "+240 ms  (+0 ms auto)");
    app.handle_midi_input_event_at(
        note(MidiEvent::NoteOn {
            channel: 0,
            note: 62,
            velocity: 100,
        }),
        None,
    );
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(10, 0, 2).note, 51, "240 ms earlier = row 10");
    }
    let saved = loomtrak_studio::ui::settings::Settings::load(app.settings_path.as_ref().unwrap());
    assert_eq!(
        saved.as_ref().and_then(|s| s.midi_latency_ms),
        Some(240),
        "offset is written to the settings file"
    );

    // Releasing two rows later writes the note-off two rows after its note.
    render_rows(&app, 2);
    app.handle_midi_input_event_at(
        note(MidiEvent::NoteOff {
            channel: 0,
            note: 62,
        }),
        None,
    );
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(12, 0, 2).note, NOTE_OFF);
    }

    // Clamped, and reset clears the saved value.
    app.execute_action(Action::AudioRecordOffset(5000));
    assert_eq!(app.midi_record_offset_ms, App::MIDI_RECORD_OFFSET_LIMIT);
    app.execute_action(Action::AudioRecordOffsetReset);
    assert_eq!(app.midi_record_offset_ms, 0);
    let saved = loomtrak_studio::ui::settings::Settings::load(app.settings_path.as_ref().unwrap());
    assert_eq!(saved.and_then(|s| s.midi_latency_ms), Some(0));
    app.execute_action(Action::Stop);
}
