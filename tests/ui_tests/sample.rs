//! Sample editor, import, trim and slice dialog workflows.

use super::*;

#[test]
fn import_wav_and_sample_operations() {
    let dir = temp_dir("wav");
    let wav_path = dir.join("tone.wav");
    let samples: Vec<f32> = (0..2000)
        .flat_map(|i| {
            let v = ((i as f32) * 0.1).sin() * 0.25;
            [v, v]
        })
        .collect();
    loomtrak_studio::wav::write_wav(&wav_path, 44100, &samples).unwrap();

    let mut app = make_app(Module::new(4));
    app.last_dir = dir.clone();
    app.select_instrument(2);
    app.execute_action(Action::SampleImport);
    assert_eq!(app.screen, Screen::Instrument);
    let idx = match &app.dialog {
        Some(Dialog::File(st)) => st
            .entries
            .iter()
            .position(|e| e.name == "tone.wav")
            .expect("wav listed"),
        _ => panic!("expected file dialog"),
    };
    app.file_click_entry(idx);
    assert!(matches!(app.dialog, Some(Dialog::File(_))));
    app.file_confirm();
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let ins = &eng.module.instruments[1];
        assert_eq!(ins.samples.len(), 1);
        assert_eq!(ins.samples[0].data.frames(), 2000);
        assert_eq!(ins.samples[0].name, "tone");
        assert_eq!(ins.name, "tone");
        assert_eq!(app.selected_sample, 0);
    }

    // Selection operations: normalize, crop, reverse, loop set/off.
    app.sample.wave_sel = Some((0, 1000));
    app.execute_action(Action::SampleNormalize);
    {
        let eng = app.lock();
        let peak = eng.module.instruments[1].samples[0]
            .data
            .raw()
            .iter()
            .fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(
            (peak - 0.95).abs() < 1e-3,
            "peak after normalize was {peak}"
        );
    }
    app.execute_action(Action::SampleCrop);
    assert_eq!(
        app.lock().module.instruments[1].samples[0].data.frames(),
        1000
    );
    assert!(app.sample.wave_sel.is_none());
    app.execute_action(Action::SampleReverse);
    app.sample.wave_sel = Some((100, 500));
    app.execute_action(Action::SampleLoopSel);
    {
        let s = &app.lock().module.instruments[1].samples[0];
        assert_eq!(s.loop_type, LoopType::Forward);
        assert_eq!(s.loop_start, 100);
        assert_eq!(s.loop_length, 400);
    }
    app.execute_action(Action::SampleLoopOff);
    {
        let s = &app.lock().module.instruments[1].samples[0];
        assert_eq!(s.loop_type, LoopType::None);
        assert_eq!(s.loop_length, 0);
    }
    // Loop type cycling: None -> Forward -> PingPong -> None.
    app.execute_action(Action::SampleLoopCycle);
    assert_eq!(
        app.lock().module.instruments[1].samples[0].loop_type,
        LoopType::Forward
    );
    app.execute_action(Action::SampleLoopCycle);
    assert_eq!(
        app.lock().module.instruments[1].samples[0].loop_type,
        LoopType::PingPong
    );
    app.execute_action(Action::SampleLoopCycle);
    assert_eq!(
        app.lock().module.instruments[1].samples[0].loop_type,
        LoopType::None
    );
}

#[test]
fn sample_trim_auto_silence_and_slice_by_transient_keep_stereo() {
    let frames = 6000usize;
    let bursts = [500usize, 2000, 3500];
    let mut interleaved = vec![0.0f32; frames * 2];
    for &start in &bursts {
        for i in start..start + 220 {
            interleaved[i * 2] = 0.6;
            interleaved[i * 2 + 1] = -0.3;
        }
    }
    let pcm = Pcm::from_interleaved_stereo(interleaved);
    let mut m = Module::new(4);
    m.instruments[0] = Instrument {
        name: "Drums".into(),
        sample_map: [0; 96],
        samples: vec![Sample {
            name: "Loop".into(),
            data: pcm,
            volume: 64,
            bits: 16,
            ..Sample::default()
        }],
        ..Instrument::default()
    };
    let mut app = make_app(m);
    app.screen = Screen::Sample;
    app.selected_instrument = 1;
    app.selected_sample = 0;

    // Trim strips 500 leading and 2280 trailing silent frames, keeping L/R.
    assert!(click_spot(&mut app, Action::SampleTrim));
    {
        let eng = app.lock();
        let s = &eng.module.instruments[0].samples[0];
        assert_eq!(s.frames(), 3220);
        assert!(s.data.is_stereo());
        assert_eq!(s.data.raw()[0], 0.6);
        assert_eq!(s.data.raw()[1], -0.3);
        let n = s.data.raw().len();
        assert_eq!(s.data.raw()[n - 2], 0.6);
        assert_eq!(s.data.raw()[n - 1], -0.3);
    }
    // A second trim finds nothing left and does not push another edit.
    let undo_before = app.undo.len();
    assert!(click_spot(&mut app, Action::SampleTrim));
    assert_eq!(app.undo.len(), undo_before);
    assert!(app
        .status
        .as_ref()
        .is_some_and(|(msg, _)| msg.contains("no silence to trim")));
    // Undo restores the original full sample.
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(app.lock().module.instruments[0].samples[0].frames(), frames);

    // Slice opens a planner dialog. Switching to the merged instrument
    // destination and disabling snap/fade makes the old deterministic check.
    assert!(click_spot(&mut app, Action::OpenSampleSlice));
    match app.dialog.as_ref() {
        Some(Dialog::SampleSlice(st)) => {
            assert_eq!(st.mode, SliceModeUi::Transient);
            assert_eq!(st.destination, SliceDestinationUi::InstrumentGroup);
            assert!(st.create_grid);
            assert!(st.valid, "{}", st.message);
        }
        other => panic!("expected Slice dialog, got {other:?}"),
    }
    app.execute_action(Action::SliceDestination(0));
    app.handle_keys(&[Key::Z], false, false); // zero-snap off
    app.handle_keys(&[Key::F], false, false); // edge fade off
    match app.dialog.as_ref() {
        Some(Dialog::SampleSlice(st)) => {
            assert_eq!(
                st.bounds,
                vec![500, 2000, 3500, 6000],
                "transient boundaries"
            );
        }
        other => panic!("expected Slice dialog, got {other:?}"),
    }
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.dialog.is_none());
    assert_eq!(app.selected_instrument, 2);
    assert_eq!(app.selected_sample, 0);
    {
        let eng = app.lock();
        let ins = &eng.module.instruments[1];
        assert_eq!(ins.name, "Loop SLC");
        assert_eq!(ins.samples.len(), 3);
        let lens: Vec<usize> = ins.samples.iter().map(|s| s.frames()).collect();
        assert_eq!(lens, vec![1500, 1500, 2500]);
        for (i, slice) in ins.samples.iter().enumerate() {
            assert!(slice.data.is_stereo(), "slice {i} lost stereo");
            assert_eq!(slice.data.raw()[0], 0.6);
            assert_eq!(slice.data.raw()[1], -0.3);
            assert_eq!(slice.name, format!("Loop {:02}", i + 1));
            assert_eq!(slice.rel_note, -(i as i8));
            assert_eq!(slice.loop_type, LoopType::None);
            assert_eq!(ins.sample_map[48 + i], i as u8);
        }
    }
    // One undo removes the whole slice instrument and keeps the source intact.
    // Selection returns to the source recording instead of staying on the now
    // empty slice slot (which made the recording look like it had vanished).
    app.handle_keys(&[Key::Z], false, true);
    {
        let eng = app.lock();
        assert!(eng.module.instruments[1].samples.is_empty());
        assert_eq!(eng.module.instruments[0].samples[0].frames(), frames);
    }
    assert_eq!(app.selected_instrument, 1);
    assert_eq!(app.selected_sample, 0);
    // Redo brings back the slice instrument and selects it.
    app.handle_keys(&[Key::Y], false, true);
    assert_eq!(app.selected_instrument, 2);
    assert_eq!(app.selected_sample, 0);
    assert_eq!(app.lock().module.instruments[1].samples.len(), 3);
    // Undo again before the next region-slice case so slots 1.. are free.
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(app.selected_instrument, 1);
    assert!(app.lock().module.instruments[1].samples.is_empty());

    // A selection limits slicing to that region.
    app.selected_instrument = 1;
    app.selected_sample = 0;
    app.sample.wave_sel = Some((1800, 3800));
    assert!(click_spot(&mut app, Action::OpenSampleSlice));
    match app.dialog.as_ref() {
        Some(Dialog::SampleSlice(st)) => {
            assert_eq!(st.selection, Some((1800, 3800)));
            assert!(st.use_selection);
            assert_eq!((st.region_start, st.region_end), (1800, 3800));
        }
        other => panic!("expected Slice dialog, got {other:?}"),
    }
    app.execute_action(Action::SliceDestination(0));
    app.handle_keys(&[Key::Z], false, false);
    app.handle_keys(&[Key::F], false, false);
    app.handle_keys(&[Key::Enter], false, false);
    {
        let eng = app.lock();
        let ins = &eng.module.instruments[1];
        assert_eq!(ins.samples.len(), 2);
        assert_eq!(ins.samples[0].frames(), 1500);
        assert_eq!(ins.samples[1].frames(), 300);
    }
    app.handle_keys(&[Key::Z], false, true);

    // A continuous tone has no attacks: the dialog explains why and Apply
    // cannot run, leaving the module and undo history untouched.
    let mut flat = Module::new(4);
    flat.instruments[0].name = "Flat".into();
    flat.instruments[0].sample_map = [0; 96];
    flat.instruments[0].samples.push(Sample {
        name: "Steady".into(),
        data: vec![0.4; 4000].into(),
        ..Sample::default()
    });
    let mut flat_app = make_app(flat);
    flat_app.screen = Screen::Sample;
    flat_app.selected_instrument = 1;
    flat_app.selected_sample = 0;
    assert!(click_spot(&mut flat_app, Action::OpenSampleSlice));
    match flat_app.dialog.as_ref() {
        Some(Dialog::SampleSlice(st)) => {
            assert!(!st.valid);
            assert!(st.message.contains("No transients"), "{}", st.message);
        }
        other => panic!("expected Slice dialog, got {other:?}"),
    }
    flat_app.handle_keys(&[Key::Enter], false, false);
    assert!(matches!(flat_app.dialog, Some(Dialog::SampleSlice(_))));
    assert!(flat_app.lock().module.instruments[1].samples.is_empty());
    assert_eq!(flat_app.undo.len(), 0);
}
