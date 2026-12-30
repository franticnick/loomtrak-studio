//! Instrument editor, envelopes, layers, previews and sample maps.

use super::*;

#[test]
fn instrument_and_sample_screens_keyboard_preview() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Instrument;
    app.select_instrument(1);
    let before_flags = app.lock().module.instruments[0].vol_env.flags;
    // Plain piano keys must audition the instrument, not edit patterns or toggle flags.
    app.handle_keys(&[Key::S], false, false);
    assert!(app.preview_active);
    assert_eq!(app.preview_note, Some(50)); // D# in octave 4
    assert_eq!(
        app.lock().module.instruments[0].vol_env.flags,
        before_flags,
        "plain S is a piano key in F3, not a sustain toggle"
    );
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, 0);
    let mut buf = vec![0.0f32; 256];
    app.lock().render(&mut buf);
    assert!(
        buf.iter().any(|v| v.abs() > 0.0),
        "instrument preview should produce audio"
    );
    app.update_preview_hold(&[]);
    assert!(!app.preview_active);

    // Shift+letter still toggles envelope flags.
    app.handle_keys(&[Key::S], true, false);
    assert_ne!(app.lock().module.instruments[0].vol_env.flags, before_flags);
    assert!(!app.preview_active);

    // F4 previews the selected sample directly with the same piano keys.
    app.screen = Screen::Sample;
    app.handle_keys(&[Key::Z], false, false);
    assert!(app.preview_active);
    assert_eq!(app.preview_note, Some(49)); // C in octave 4
    let mut buf = vec![0.0f32; 256];
    app.lock().render(&mut buf);
    assert!(
        buf.iter().any(|v| v.abs() > 0.0),
        "sample preview should produce audio"
    );
    app.update_preview_hold(&[]);
    assert!(!app.preview_active);
}

#[test]
fn instrument_sample_preview_toggle_playhead_and_space() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Instrument;
    // The F3 preview panel exposes the PLAY/STOP button + clickable waveform.
    assert!(click_spot(&mut app, Action::ToggleSamplePreview));
    assert!(app.sample_preview_active);
    let p0 = app
        .lock()
        .preview_sample_pos(1, 0)
        .expect("sample preview active");
    let mut buf = vec![0.0f32; 2 * 1000];
    app.lock().render(&mut buf);
    let p1 = app
        .lock()
        .preview_sample_pos(1, 0)
        .expect("sample preview still active");
    assert!(p1 > p0, "playhead should advance: {p0} -> {p1}");

    // Space stops and restarts the selected sample preview.
    app.handle_keys(&[Key::Space], false, false);
    assert!(!app.sample_preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_none());
    app.handle_keys(&[Key::Space], false, false);
    assert!(app.sample_preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_some());

    // Switching screens stops the looping sample audition.
    app.execute_action(Action::Tab(Screen::Sample));
    assert!(!app.sample_preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_none());

    // Space works on the Sample screen too.
    app.handle_keys(&[Key::Space], false, false);
    assert!(app.sample_preview_active);
    app.handle_keys(&[Key::Space], false, false);
    assert!(!app.sample_preview_active);

    // The F4 header PLAY [Space] button starts/stops preview, and an active
    // preview restarts after a destructive sample edit.
    assert!(click_spot(&mut app, Action::ToggleSamplePreview));
    assert!(app.sample_preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_some());
    let before = app.lock().module.instruments[0].samples[0].data.clone();
    app.execute_action(Action::SampleReverse);
    {
        let eng = app.lock();
        let after = &eng.module.instruments[0].samples[0].data;
        assert_eq!(after.frames(), before.frames());
        assert_eq!(after.raw()[0], before.raw()[before.frames() - 1]);
        assert!(
            eng.preview_sample_pos(1, 0).is_some(),
            "active preview should restart after an edit"
        );
    }
    assert!(app.sample_preview_active);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Reversed sample"));
    assert!(click_spot(&mut app, Action::ToggleSamplePreview));
    assert!(!app.sample_preview_active);
}

#[test]
fn instrument_sample_list_click_previews_sample() {
    let mut m = Module::new(4);
    m.instruments[0].samples.push(Sample {
        name: "One".into(),
        data: vec![0.15; 128].into(),
        ..Sample::default()
    });
    m.instruments[0].samples.push(Sample {
        name: "Two".into(),
        data: vec![0.25; 128].into(),
        ..Sample::default()
    });
    let mut app = make_app(m);
    app.screen = Screen::Instrument;
    app.select_instrument(1);

    // A single click selects the sample cell and starts previewing it.
    assert!(click_spot(&mut app, Action::SampleSelect(0)));
    assert!(app.sample_preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_some());
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Sample preview playing"));

    // Clicking another sample cell switches the preview to it.
    assert!(click_spot(&mut app, Action::SampleSelect(1)));
    assert!(app.sample_preview_active);
    assert!(app.lock().preview_sample_pos(1, 1).is_some());
    assert!(app.lock().preview_sample_pos(1, 0).is_none());

    // A second quick click on the same layer opens its editor (audio sample →
    // sample editor child). Returning to F3 continues layer browsing.
    assert!(click_spot(&mut app, Action::SampleSelect(1)));
    assert_eq!(app.screen, Screen::Sample);
    assert_eq!(app.selected_sample, 1);
    assert!(app.dialog.is_none());
    assert!(click_spot(&mut app, Action::Tab(Screen::Instrument)));
    assert_eq!(app.screen, Screen::Instrument);
    // A single selection action after returning restarts preview cleanly.
    app.execute_action(Action::SampleSelect(0));
    assert!(app.sample_preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_some());
    app.execute_action(Action::SampleSelect(1));
    assert!(app.sample_preview_active);
    assert!(app.lock().preview_sample_pos(1, 1).is_some());

    // Prev/Next arrows keep auditioning the newly selected sample.
    app.execute_action(Action::SamplePrev);
    assert_eq!(app.selected_sample, 0);
    assert!(app.sample_preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_some());
    assert!(app.lock().preview_sample_pos(1, 1).is_none());
    app.execute_action(Action::SampleNext);
    assert_eq!(app.selected_sample, 1);
    assert!(app.sample_preview_active);
    assert!(app.lock().preview_sample_pos(1, 1).is_some());

    // Deleting the previewed sample index stops a lingering preview voice even
    // when the selection clamps to the same index (old sample 0 -> new sample 0).
    app.select_sample(0);
    app.start_sample_preview();
    assert!(app.lock().preview_sample_pos(1, 0).is_some());
    app.delete_selected_sample();
    assert_eq!(app.lock().module.instruments[0].samples.len(), 1);
    assert!(!app.sample_preview_active);
    assert!(!app.preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_none());
}

#[test]
fn sidebar_instrument_click_previews_instrument_sample() {
    let mut m = Module::new(4);
    m.instruments[0].samples.push(Sample {
        name: "A".into(),
        data: vec![0.1; 128].into(),
        ..Sample::default()
    });
    m.instruments[0].samples.push(Sample {
        name: "B".into(),
        data: vec![0.2; 128].into(),
        ..Sample::default()
    });
    // Map C-4 (note 49) to the second sample; selection should audition it.
    m.instruments[0].sample_map[48] = 1;
    m.instruments[1].samples.push(Sample {
        name: "C".into(),
        data: vec![0.3; 128].into(),
        ..Sample::default()
    });
    let mut app = make_app(m);
    app.screen = Screen::Pattern;

    // Single click selects the instrument row and previews the C-4 sample.
    assert!(click_spot(&mut app, Action::InstrumentSelect(0)));
    assert_eq!(app.selected_instrument, 1);
    assert!(app.sample_preview_active);
    assert_eq!(app.selected_sample, 1);
    assert!(app.lock().preview_sample_pos(1, 1).is_some());

    // Clicking another sidebar instrument switches selection + preview.
    assert!(click_spot(&mut app, Action::InstrumentSelect(1)));
    assert_eq!(app.selected_instrument, 2);
    assert!(app.sample_preview_active);
    assert!(app.lock().preview_sample_pos(2, 0).is_some());
    assert!(app.lock().preview_sample_pos(1, 1).is_none());
}

#[test]
fn instrument_and_sample_workflow_actions_with_undo_labels() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Instrument;
    app.select_instrument(1);
    app.undo.clear();
    app.redo.clear();

    let first_free = |app: &App, skip: Option<usize>| -> usize {
        let eng = app.lock();
        (0..MAX_INSTRUMENTS)
            .find(|&i| {
                Some(i) != skip
                    && eng.module.instruments[i].samples.is_empty()
                    && eng.module.instruments[i].name.is_empty()
            })
            .expect("free instrument slot")
    };

    // New Instrument selects the first unused slot.
    let free = first_free(&app, Some(0));
    app.execute_action(Action::NewInstrument);
    assert_eq!(app.selected_instrument as usize - 1, free);
    assert!(app.status_message().unwrap_or("").contains("ready"));

    // Duplicate Instrument copies samples, map and envelopes with " Copy" name.
    app.select_instrument(1);
    let target = first_free(&app, Some(0));
    app.execute_action(Action::DuplicateInstrument);
    assert_eq!(app.selected_instrument as usize - 1, target);
    {
        let eng = app.lock();
        assert_eq!(eng.module.instruments[target].name, "Kick Copy");
        assert_eq!(
            eng.module.instruments[target].samples.len(),
            eng.module.instruments[0].samples.len()
        );
        assert_eq!(
            eng.module.instruments[target].sample_map,
            eng.module.instruments[0].sample_map
        );
    }
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Duplicated instrument"));
    app.do_undo();
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Undo: duplicate instrument"));
    assert!(app.lock().module.instruments[target].samples.is_empty());
    app.do_redo();
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Redo: duplicate instrument"));
    assert_eq!(app.lock().module.instruments[target].name, "Kick Copy");

    // Duplicate Sample appends a copy and keeps it selected.
    app.select_instrument(1);
    app.execute_action(Action::SampleDuplicate);
    assert_eq!(app.lock().module.instruments[0].samples.len(), 2);
    app.undo.clear();
    app.redo.clear();
    app.execute_action(Action::SampleDuplicate);
    assert_eq!(app.lock().module.instruments[0].samples.len(), 3);
    assert_eq!(app.selected_sample, 2);
    assert!(app.lock().module.instruments[0].samples[2]
        .name
        .ends_with("Copy"));
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Duplicated sample"));
    app.do_undo();
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Undo: duplicate sample"));
    assert_eq!(app.lock().module.instruments[0].samples.len(), 2);

    // Move the second sample to a new instrument, mapped to all notes.
    app.selected_sample = 1;
    let move_target = first_free(&app, Some(0));
    app.execute_action(Action::MoveSampleNewInstrument);
    assert_eq!(app.selected_instrument as usize - 1, move_target);
    assert_eq!(app.selected_sample, 0);
    {
        let eng = app.lock();
        assert_eq!(eng.module.instruments[0].samples.len(), 1);
        assert_eq!(eng.module.instruments[move_target].samples.len(), 1);
        assert_eq!(eng.module.instruments[move_target].name, "Kick Copy");
        assert!(eng.module.instruments[move_target]
            .sample_map
            .iter()
            .all(|&v| v == 0));
    }
    assert!(app.status_message().unwrap_or("").contains("Moved sample"));
    app.do_undo();
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Undo: move sample to instrument"));
    {
        let eng = app.lock();
        assert_eq!(eng.module.instruments[0].samples.len(), 2);
        assert!(eng.module.instruments[move_target].samples.is_empty());
    }
}

#[test]
fn add_instrument_loom3_creates_from_preset_and_is_undoable() {
    use loomtrak_studio::synth::{preset_params, presets_for_model, SoundModel};
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Pattern;

    // A opens the LOOM3 preset picker from the Add Instrument chooser.
    assert!(click_spot(&mut app, Action::OpenAddInstrument));
    app.handle_keys(&[Key::A], false, false);
    let acid_entries = presets_for_model(SoundModel::Acid);
    match &app.dialog {
        Some(Dialog::GridAcidPreset(st)) => {
            assert_eq!(
                st.target,
                loomtrak_studio::ui::app::AcidPresetTarget::NewInstrument {
                    instrument: Some(0)
                }
            );
            assert_eq!(st.entries.len(), acid_entries.len());
            assert_eq!(st.selected, 0);
        }
        other => panic!("expected LOOM3 new-instrument picker, got {other:?}"),
    }

    // Choosing a preset creates a regular standalone Loom3 instrument (no
    // channels/GRID changes) and closes the list.
    let scream_idx = acid_entries
        .iter()
        .copied()
        .find(|&i| loomtrak_studio::synth::preset_info(i).name == "Loom3 Scream")
        .unwrap();
    assert!(click_spot(
        &mut app,
        Action::GridAcidPresetApply(scream_idx)
    ));
    assert!(app.dialog.is_none());
    assert_eq!(app.selected_instrument, 1);
    {
        let eng = app.lock();
        assert_eq!(eng.module.channels, 4);
        assert!(eng.module.grids.is_empty());
        let ins = &eng.module.instruments[0];
        assert_eq!(ins.name, "Loom3 Scream");
        assert_eq!(ins.samples.len(), 1);
        assert_eq!(ins.samples[0].name, "Loom3 Scream");
        assert_eq!(
            ins.samples[0].generator.as_ref().unwrap().acid,
            preset_params(scream_idx).acid
        );
        assert!(ins.sample_map.iter().all(|&v| v == 0));
        assert!(eng.module.modified);
    }
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Created LOOM3 'Loom3 Scream' in I01"));

    // The new instrument is one undoable step.
    app.do_undo();
    {
        let eng = app.lock();
        assert!(eng.module.instruments[0].samples.is_empty());
    }

    // Clicking the add-dialog row works too and Esc cancels its picker.
    assert!(click_spot(&mut app, Action::OpenAddInstrument));
    assert!(click_spot(&mut app, Action::InstrumentAddLoom3));
    assert!(matches!(
        &app.dialog,
        Some(Dialog::GridAcidPreset(st))
            if matches!(st.target, loomtrak_studio::ui::app::AcidPresetTarget::NewInstrument { .. })
    ));
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
}
