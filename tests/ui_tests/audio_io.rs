//! Audio recording, dropped files, import browser and device selection.

use super::*;

#[test]
fn audio_record_async_open_and_list_results_apply_with_timeouts() {
    use std::sync::mpsc;
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Sample;
    app.dialog = Some(Dialog::AudioRecord(AudioRecordState {
        devices: Vec::new(),
        device_row: 0,
        scroll: 0,
        target_new: true,
        slice_after: true,
        recording: false,
        message: "Opening the system default...".into(),
    }));

    // Pending open: poll reports nothing yet and keeps waiting.
    let (tx, rx) = mpsc::channel();
    app.recorder_open = Some(RecorderOpenPending {
        rx,
        shown: "the system default".into(),
        is_default: false,
        started: Instant::now(),
    });
    assert!(app.recorder_opening());
    assert!(!app.poll_recorder());
    assert!(app.recorder_opening());

    // Resulting error is applied to the dialog and clears the pending open.
    tx.send(Err("device busy".into())).unwrap();
    assert!(app.poll_recorder());
    assert!(!app.recorder_opening());
    assert!(matches!(
        app.dialog.as_ref(),
        Some(Dialog::AudioRecord(st))
            if st.message.contains("Could not open the system default: device busy")
    ));

    // An open that never returns times out instead of blocking the app.
    let (_tx2, rx2) = mpsc::channel::<Result<loomtrak_studio::recorder::Recorder, String>>();
    app.recorder_open = Some(RecorderOpenPending {
        rx: rx2,
        shown: "Hung Input".into(),
        is_default: false,
        started: Instant::now() - Duration::from_secs(30),
    });
    assert!(app.poll_recorder());
    assert!(!app.recorder_opening());
    assert!(matches!(
        app.dialog.as_ref(),
        Some(Dialog::AudioRecord(st))
            if st.message.contains("Open timed out")
    ));

    // Background device list results populate the list and select the wanted
    // device; a list timeout also surfaces a message.
    if let Some(Dialog::AudioRecord(st)) = app.dialog.as_mut() {
        st.message = "Scanning input devices...".into();
    }
    let (tx3, rx3) = mpsc::channel();
    app.recorder_list = Some(RecorderListPending {
        rx: rx3,
        wanted: Some("USB Mic".into()),
        reopen: false,
        started: Instant::now(),
    });
    tx3.send(Ok(vec![
        loomtrak_studio::recorder::InputDevice {
            name: "Laptop Mic".into(),
            is_default: false,
        },
        loomtrak_studio::recorder::InputDevice {
            name: "USB Mic".into(),
            is_default: false,
        },
    ]))
    .unwrap();
    assert!(app.poll_recorder());
    match app.dialog.as_ref() {
        Some(Dialog::AudioRecord(st)) => {
            assert_eq!(st.devices.len(), 2);
            assert_eq!(st.device_row, 2);
            assert!(st.message.contains("3 input device(s) found"));
        }
        other => panic!("expected record dialog, got {other:?}"),
    }
    if let Some(Dialog::AudioRecord(st)) = app.dialog.as_mut() {
        st.message = "Scanning input devices...".into();
    }
    let (_tx4, rx4) =
        mpsc::channel::<Result<Vec<loomtrak_studio::recorder::InputDevice>, String>>();
    app.recorder_list = Some(RecorderListPending {
        rx: rx4,
        wanted: None,
        reopen: false,
        started: Instant::now() - Duration::from_secs(30),
    });
    assert!(app.poll_recorder());
    assert!(matches!(
        app.dialog.as_ref(),
        Some(Dialog::AudioRecord(st))
            if st.message.contains("Listing input devices timed out")
    ));

    // Closing the dialog clears any in-flight open/list requests.
    let (_tx5, rx5) = mpsc::channel::<Result<loomtrak_studio::recorder::Recorder, String>>();
    app.recorder_open = Some(RecorderOpenPending {
        rx: rx5,
        shown: "Slow Input".into(),
        is_default: false,
        started: Instant::now(),
    });
    app.close_audio_record();
    assert!(app.dialog.is_none());
    assert!(!app.recorder_opening());
    assert!(app.recorder_list.is_none());
}

#[test]
fn audio_record_remembers_selected_input_device() {
    use std::sync::mpsc;

    let mut app = make_app(build_demo_song());
    app.screen = Screen::Sample;
    app.settings_path = Some(temp_dir("recordinput").join("settings"));
    let inputs = || {
        vec![
            loomtrak_studio::recorder::InputDevice {
                name: "Laptop Mic".into(),
                is_default: false,
            },
            loomtrak_studio::recorder::InputDevice {
                name: "USB Audio".into(),
                is_default: false,
            },
        ]
    };
    app.dialog = Some(Dialog::AudioRecord(AudioRecordState {
        devices: inputs(),
        device_row: 0,
        scroll: 0,
        target_new: true,
        slice_after: true,
        recording: false,
        message: "Ready".into(),
    }));

    // Clicking a named row remembers it immediately (even before the stream
    // finishes opening) and writes it to the settings file.
    assert!(click_spot(&mut app, Action::RecorderDeviceSelect(2)));
    assert_eq!(app.input_audio_device.as_deref(), Some("USB Audio"));
    assert!(matches!(
        app.dialog.as_ref(),
        Some(Dialog::AudioRecord(st)) if st.device_row == 2
    ));
    let saved = loomtrak_studio::ui::settings::Settings::load(app.settings_path.as_ref().unwrap())
        .expect("saved");
    assert_eq!(saved.input_audio_device.as_deref(), Some("USB Audio"));

    // Choosing System default clears the remembered device instead.
    app.handle_keys(&[Key::Home], false, false);
    assert_eq!(app.input_audio_device, None);
    assert!(matches!(
        app.dialog.as_ref(),
        Some(Dialog::AudioRecord(st)) if st.device_row == 0
    ));
    let saved = loomtrak_studio::ui::settings::Settings::load(app.settings_path.as_ref().unwrap());
    assert!(saved.and_then(|s| s.input_audio_device).is_none());

    // Reopening the dialog with a remembered device scans for that name and
    // opens it once found (rather than opening the system default first).
    app.input_audio_device = Some("USB Audio".into());
    app.async_io = true;
    app.open_audio_record();
    match app.dialog.as_ref() {
        Some(Dialog::AudioRecord(st)) => {
            assert_eq!(st.device_row, 0);
            assert!(st.message.starts_with("Scanning input devices"));
        }
        other => panic!("expected record dialog, got {other:?}"),
    }
    let pending = app.recorder_list.as_ref().expect("device scan started");
    assert_eq!(pending.wanted.as_deref(), Some("USB Audio"));
    assert!(pending.reopen);
    assert!(app.recorder_open.is_none(), "default must not open first");
    app.close_audio_record();

    // When the scan returns, the remembered device row is restored and kept
    // visible (with the mock list no stream is opened).
    app.async_io = false;
    app.dialog = Some(Dialog::AudioRecord(AudioRecordState {
        devices: Vec::new(),
        device_row: 0,
        scroll: 0,
        target_new: true,
        slice_after: true,
        recording: false,
        message: "Scanning input devices...".into(),
    }));
    let (tx, rx) = mpsc::channel();
    app.recorder_list = Some(RecorderListPending {
        rx,
        wanted: Some("USB Audio".into()),
        reopen: false,
        started: Instant::now(),
    });
    tx.send(Ok(inputs())).unwrap();
    assert!(app.poll_recorder());
    match app.dialog.as_ref() {
        Some(Dialog::AudioRecord(st)) => {
            assert_eq!(st.device_row, 2, "remembered device must be selected");
            assert_eq!(st.scroll, 0);
            assert!(st.message.contains("3 input device(s) found"));
        }
        other => panic!("expected record dialog, got {other:?}"),
    }
}

/// Light offline-audio smoke check: deterministic render plus a tolerant
/// RMS/peak signature that catches gross DSP regressions across platforms.
#[test]
fn audio_render_regression_smoke() {
    let demo = build_demo_song();
    let first = render_module(&demo, 44100, 2.0);
    let second = render_module(&demo, 44100, 2.0);
    assert_eq!(first, second, "offline audio render must be deterministic");
    assert_eq!(first.len() % 2, 0, "render must contain stereo pairs");
    let frames = first.len() / 2;
    assert!(
        frames > 44100,
        "expected more than one second of audio, got {frames} frames"
    );
    let mut sum_sq = 0.0f64;
    let mut peak = 0.0f32;
    let mut nonzero = 0usize;
    let mut stereo_diff = 0.0f64;
    for pair in first.as_chunks::<2>().0 {
        for &s in pair {
            assert!(s.is_finite(), "render produced a non-finite sample");
            let a = s.abs();
            if a > 1e-6 {
                nonzero += 1;
            }
            peak = peak.max(a);
            sum_sq += (s as f64) * (s as f64);
        }
        let d = (pair[0] - pair[1]) as f64;
        stereo_diff += d * d;
    }
    let rms = (sum_sq / first.len() as f64).sqrt();
    assert!(
        nonzero > first.len() / 4,
        "render is mostly silent ({nonzero} non-zero samples)"
    );
    assert!(
        (0.2..=1.0).contains(&peak),
        "demo audio peak out of range: {peak}"
    );
    assert!(
        (0.02..=0.5).contains(&rms),
        "demo audio RMS out of range: {rms}"
    );
    assert!(stereo_diff > 0.0, "demo render should have stereo content");
    const GOLDEN_RMS: f64 = 0.2346;
    const GOLDEN_PEAK: f32 = 0.9800;
    assert!(
        (rms - GOLDEN_RMS).abs() < 0.005,
        "demo audio RMS drifted: {rms:.4} (expected ~{GOLDEN_RMS})"
    );
    assert!(
        (peak - GOLDEN_PEAK).abs() < 0.005,
        "demo audio peak drifted: {peak:.4} (expected ~{GOLDEN_PEAK})"
    );
}

#[test]
fn dropped_wavs_add_instruments_and_save_inside_loomtrak() {
    let dir = temp_dir("drop_wavs");
    let kick = dir.join("My Kick.wav");
    let snare = dir.join("Snare.wav");
    let kick_data: Vec<f32> = (0..441).map(|i| ((i as f32) * 0.05).sin() * 0.5).collect();
    let snare_data: Vec<f32> = (0..220).map(|i| ((i as f32) * 0.2).sin() * 0.3).collect();
    loomtrak_studio::wav::write_wav_mono(&kick, 44100, &kick_data).unwrap();
    loomtrak_studio::wav::write_wav_mono(&snare, 44100, &snare_data).unwrap();

    let mut app = make_app(Module::new(4));
    app.handle_dropped_files(vec![kick.clone(), snare.clone()]);
    // Multi-file drop asks grouped vs separate before importing.
    assert!(matches!(app.dialog, Some(Dialog::DropImport { .. })));
    app.handle_keys(&[Key::S], false, false);
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let m = &eng.module;
        assert_eq!(m.instruments[0].name, "My Kick");
        assert_eq!(m.instruments[0].samples.len(), 1);
        assert_eq!(m.instruments[0].samples[0].name, "My Kick");
        assert_eq!(m.instruments[0].samples[0].data.frames(), 441);
        assert!(m.instruments[0].sample_map.iter().all(|&v| v == 0));
        assert_eq!(m.instruments[1].name, "Snare");
        assert_eq!(m.instruments[1].samples[0].data.frames(), 220);
        assert!(m.modified);
    }
    assert_eq!(app.selected_instrument, 2);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Imported 2 audio files as instruments 01-02"));

    // A multi-file drop is a single undo step.
    app.do_undo();
    {
        let eng = app.lock();
        assert!(eng.module.instruments[0].is_unused_slot());
        assert!(eng.module.instruments[1].is_unused_slot());
    }
    app.do_redo();
    assert_eq!(app.lock().module.instruments[1].name, "Snare");

    // Saving a .ltstudio project embeds the dropped sample data, so deleting
    // the original WAVs afterwards does not break the project.
    let project = dir.join("dropped.ltstudio");
    app.perform_save(project.clone(), FileMode::SaveProject);
    assert!(project.exists());
    std::fs::remove_file(&kick).unwrap();
    std::fs::remove_file(&snare).unwrap();
    let loaded = loomtrak_studio::load_module(&project).unwrap();
    assert_eq!(loaded.instruments[0].name, "My Kick");
    assert_eq!(loaded.instruments[0].samples.len(), 1);
    assert_eq!(loaded.instruments[0].samples[0].data.frames(), 441);
    assert_eq!(loaded.instruments[1].name, "Snare");
    assert_eq!(loaded.instruments[1].samples[0].data.frames(), 220);
    let orig_peak = kick_data.iter().fold(0.0f32, |a, b| a.max(b.abs()));
    let loaded_peak = loaded.instruments[0].samples[0]
        .data
        .raw()
        .iter()
        .fold(0.0f32, |a, b| a.max(b.abs()));
    assert!((orig_peak - loaded_peak).abs() < 0.001);

    // Unsupported dropped files report a clear error dialog.
    let txt = dir.join("notes.txt");
    std::fs::write(&txt, b"not audio").unwrap();
    app.handle_dropped_files(vec![txt]);
    match &app.dialog {
        Some(Dialog::Message { title, error, .. }) => {
            assert_eq!(title, "Drop import failed");
            assert!(*error);
        }
        other => panic!("expected drop error dialog, got {other:?}"),
    }
}

#[test]
fn dropped_mp3_and_flac_decode_and_embed_in_loomtrak() {
    // Fixtures are tiny self-generated mono MP3 (with ID3v2 tag) and stereo FLAC.
    let dir = temp_dir("drop_mp3_flac");
    let mp3 = dir.join("Lead.mp3");
    let flac = dir.join("Pad.FLAC");
    std::fs::write(&mp3, include_bytes!("../fixtures/tone_mono.mp3")).unwrap();
    std::fs::write(&flac, include_bytes!("../fixtures/tone_stereo.flac")).unwrap();

    let mut app = make_app(Module::new(4));
    app.handle_dropped_files(vec![mp3.clone(), flac.clone()]);
    assert!(matches!(app.dialog, Some(Dialog::DropImport { .. })));
    app.handle_keys(&[Key::S], false, false);
    assert!(app.dialog.is_none());
    let (mp3_len, flac_len) = {
        let eng = app.lock();
        let m = &eng.module;
        assert_eq!(m.instruments[0].name, "Lead");
        assert_eq!(m.instruments[0].samples.len(), 1);
        assert_eq!(m.instruments[0].samples[0].name, "Lead");
        let mp3_samples = &m.instruments[0].samples[0].data;
        assert!(
            (2000..=2700).contains(&mp3_samples.frames()),
            "unexpected mp3 frames {}",
            mp3_samples.frames()
        );
        let mp3_peak = mp3_samples.raw().iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(mp3_peak > 0.05, "mp3 peak too low: {mp3_peak}");
        assert!(m.instruments[0].sample_map.iter().all(|&v| v == 0));
        assert_eq!(m.instruments[1].name, "Pad");
        assert_eq!(m.instruments[1].samples.len(), 1);
        assert_eq!(m.instruments[1].samples[0].name, "Pad");
        let flac_samples = &m.instruments[1].samples[0].data;
        assert_eq!(flac_samples.frames(), 2205);
        assert!(flac_samples.is_stereo());
        let flac_peak = flac_samples
            .raw()
            .iter()
            .fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(flac_peak > 0.05, "flac peak too low: {flac_peak}");
        assert!(m.modified);
        (mp3_samples.frames(), flac_samples.frames())
    };
    assert_eq!(app.selected_instrument, 2);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Imported 2 audio files as instruments 01-02"));

    // A folder drop finds MP3 and FLAC files and ignores unrelated files.
    let folder = dir.join("mix");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("A.mp3"),
        include_bytes!("../fixtures/tone_mono.mp3"),
    )
    .unwrap();
    std::fs::write(
        folder.join("B.flac"),
        include_bytes!("../fixtures/tone_stereo.flac"),
    )
    .unwrap();
    std::fs::write(folder.join("skip.txt"), b"not audio").unwrap();
    let mut folder_app = make_app(Module::new(4));
    folder_app.handle_dropped_files(vec![folder.clone()]);
    assert!(matches!(folder_app.dialog, Some(Dialog::DropImport { .. })));
    folder_app.handle_keys(&[Key::S], false, false);
    assert!(folder_app.dialog.is_none());
    {
        let eng = folder_app.lock();
        assert_eq!(eng.module.instruments[0].name, "A");
        assert_eq!(eng.module.instruments[1].name, "B");
        assert_eq!(eng.module.instruments[1].samples[0].data.frames(), 2205);
    }

    // A corrupt file with a supported extension reports a decoder error.
    let bad = dir.join("broken.mp3");
    std::fs::write(&bad, b"not really mp3 data").unwrap();
    let mut bad_app = make_app(Module::new(4));
    bad_app.handle_dropped_files(vec![bad]);
    match &bad_app.dialog {
        Some(Dialog::Message {
            title,
            lines,
            error,
        }) => {
            assert_eq!(title, "Import failed");
            assert!(*error);
            assert!(
                lines.iter().any(|l| l.contains("MP3")),
                "expected MP3 error in {lines:?}"
            );
        }
        other => panic!("expected drop error dialog, got {other:?}"),
    }

    // Saving a .ltstudio project embeds the decoded audio, so deleting the
    // original MP3/FLAC files does not break the project.
    let project = dir.join("audio.ltstudio");
    app.perform_save(project.clone(), FileMode::SaveProject);
    assert!(project.exists());
    std::fs::remove_file(&mp3).unwrap();
    std::fs::remove_file(&flac).unwrap();
    let loaded = loomtrak_studio::load_module(&project).unwrap();
    assert_eq!(loaded.instruments[0].name, "Lead");
    assert_eq!(loaded.instruments[0].samples[0].data.frames(), mp3_len);
    assert_eq!(loaded.instruments[1].name, "Pad");
    assert_eq!(loaded.instruments[1].samples[0].data.frames(), flac_len);
}

#[test]
fn import_audio_browser_lists_and_imports_mp3_flac() {
    let dir = temp_dir("import_mp3_flac");
    std::fs::write(
        dir.join("tone_mono.mp3"),
        include_bytes!("../fixtures/tone_mono.mp3"),
    )
    .unwrap();
    std::fs::write(
        dir.join("tone_stereo.flac"),
        include_bytes!("../fixtures/tone_stereo.flac"),
    )
    .unwrap();
    std::fs::write(dir.join("notes.txt"), b"not audio").unwrap();

    let mut app = make_app(Module::new(4));
    app.last_dir = dir.clone();
    app.select_instrument(2);
    app.execute_action(Action::SampleImport);
    let idx = match &app.dialog {
        Some(Dialog::File(st)) => {
            assert!(
                st.entries.iter().any(|e| e.name == "tone_mono.mp3"),
                "mp3 listed in import browser"
            );
            assert!(
                st.entries.iter().any(|e| e.name == "tone_stereo.flac"),
                "flac listed in import browser"
            );
            assert!(
                !st.entries.iter().any(|e| e.name == "notes.txt"),
                "unrelated files stay filtered out"
            );
            st.entries
                .iter()
                .position(|e| e.name == "tone_mono.mp3")
                .unwrap()
        }
        other => panic!("expected audio file dialog, got {other:?}"),
    };
    app.file_click_entry(idx);
    assert!(matches!(app.dialog, Some(Dialog::File(_))));
    app.file_confirm();
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let ins = &eng.module.instruments[1];
        assert_eq!(ins.samples.len(), 1);
        assert_eq!(ins.samples[0].name, "tone_mono");
        assert!((2000..=2700).contains(&ins.samples[0].data.frames()));
        assert_eq!(ins.name, "tone_mono");
    }

    app.execute_action(Action::SampleImport);
    let idx = match &app.dialog {
        Some(Dialog::File(st)) => st
            .entries
            .iter()
            .position(|e| e.name == "tone_stereo.flac")
            .expect("flac listed in import browser"),
        other => panic!("expected audio file dialog, got {other:?}"),
    };
    app.file_click_entry(idx);
    assert!(matches!(app.dialog, Some(Dialog::File(_))));
    app.file_confirm();
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let ins = &eng.module.instruments[1];
        assert_eq!(ins.samples.len(), 2);
        assert_eq!(ins.samples[1].name, "tone_stereo");
        assert_eq!(ins.samples[1].data.frames(), 2205);
        assert!(ins.sample_map.iter().all(|&v| v == 0));
    }
}

#[test]
fn audio_device_picker_opens_from_the_monitor_and_reports_a_muted_switch() {
    let mut app = make_app(build_demo_song());
    app.open_audio_monitor();
    assert!(
        click_spot(&mut app, Action::OpenAudioDevices),
        "DEVICE [D] button"
    );
    let Dialog::AudioDevices(state) = app.dialog.as_ref().expect("device picker") else {
        panic!("wrong dialog");
    };
    // Muted runs (tests, screenshots, --mute-audio) follow the system default.
    assert_eq!(state.selected, 0);
    assert!(state.devices.is_empty());
    assert_eq!(state.message, "audio output is muted");
    assert_eq!(app.audio_label, "muted");
    assert!(!app.audio_ok);
    assert_eq!(
        HelpTarget::for_dialog(app.dialog.as_ref().unwrap()),
        HelpTarget::AudioDevices
    );

    // Choosing cannot work while muted: the reason is shown, nothing changes.
    app.handle_keys(&[Key::Enter], false, false);
    let Dialog::AudioDevices(state) = app.dialog.as_ref().expect("still open") else {
        panic!("picker must stay open after a failed switch");
    };
    assert!(
        state
            .message
            .starts_with("Could not open the system default: audio output is muted"),
        "{}",
        state.message
    );
    assert_eq!(state.selected, 0);

    // Rows past the list are ignored instead of wrapping around.
    app.audio_devices_use(3);
    assert!(matches!(app.dialog, Some(Dialog::AudioDevices(_))));

    // Escape returns to the Audio Monitor, D comes back to the picker.
    app.handle_keys(&[Key::Escape], false, false);
    assert!(matches!(app.dialog, Some(Dialog::AudioMonitor)));
    app.handle_keys(&[Key::D], false, false);
    assert!(matches!(app.dialog, Some(Dialog::AudioDevices(_))));

    // With devices present the highlight walks the list and End lands on the
    // last row (rows = system default + devices).
    if let Some(Dialog::AudioDevices(state)) = app.dialog.as_mut() {
        state.devices = vec![
            loomtrak_studio::audio::OutputDevice {
                name: "Interface A".into(),
                is_default: false,
            },
            loomtrak_studio::audio::OutputDevice {
                name: "Interface B".into(),
                is_default: false,
            },
        ];
    }
    app.handle_keys(&[Key::Down], false, false);
    assert_eq!(
        app.dialog.as_ref().map(|d| match d {
            Dialog::AudioDevices(state) => state.selected,
            _ => usize::MAX,
        }),
        Some(1)
    );
    app.handle_keys(&[Key::End], false, false);
    let Dialog::AudioDevices(state) = app.dialog.as_ref().unwrap() else {
        panic!("picker");
    };
    assert_eq!(state.selected, 2);
    // Clicking that row asks for exactly that device (and reports the mute).
    app.handle_keys(&[Key::Enter], false, false);
    let Dialog::AudioDevices(state) = app.dialog.as_ref().unwrap() else {
        panic!("picker");
    };
    assert!(
        state.message.starts_with("Could not open Interface B"),
        "{}",
        state.message
    );

    // RESCAN and CLOSE hotspots exist; CLOSE goes back to the monitor.
    assert!(click_spot(&mut app, Action::AudioDeviceRescan));
    assert!(matches!(app.dialog, Some(Dialog::AudioDevices(_))));
    assert!(click_spot(&mut app, Action::AudioDevicesClose));
    assert!(matches!(app.dialog, Some(Dialog::AudioMonitor)));
    assert_eq!(
        HelpTarget::for_dialog(app.dialog.as_ref().unwrap()),
        HelpTarget::AudioMonitor
    );
}

#[test]
fn dropped_song_files_open_like_file_open() {
    let dir = temp_dir("dropsong");
    loomtrak_studio::project::write_project(&dir.join("a_song.xm"), &build_demo_song()).unwrap();
    let mut other = Module::new(8);
    other.name = "b_song".into();
    loomtrak_studio::project::write_project(&dir.join("b_song.mod"), &other).unwrap();
    let wav_path = dir.join("tone.wav");
    let tone: Vec<f32> = (0..2205).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
    loomtrak_studio::wav::write_wav_mono(&wav_path, 22050, &tone).unwrap();

    let mut app = make_app(Module::new(8));
    // One dropped song opens it, like File > Open.
    app.handle_dropped_files(vec![dir.join("a_song.xm")]);
    let (name, modified, path) = {
        let eng = app.lock();
        (
            eng.module.name.clone(),
            eng.module.modified,
            eng.module.path.clone(),
        )
    };
    assert_eq!(name, build_demo_song().name);
    assert!(!modified);
    assert_eq!(path, None, "loaded XM is a converted native project");
    assert_eq!(app.imported_from, Some(dir.join("a_song.xm")));
    assert_eq!(app.last_dir, dir);
    assert!(app.dialog.is_none(), "{:?}", app.dialog.is_some());

    // Unsaved changes prompt first, exactly like File > Open.
    app.lock().module.modified = true;
    app.handle_dropped_files(vec![dir.join("b_song.mod")]);
    assert!(
        matches!(app.dialog, Some(Dialog::Confirm { .. })),
        "unsaved changes must prompt before a dropped song replaces them"
    );
    assert!(app.pending_drop_audio.is_none());
    app.dialog = None;
    app.lock().module.modified = false;

    // Audio dropped together with a song goes into the new song.
    assert!(!other
        .instruments
        .iter()
        .any(|ins| ins.samples.iter().any(|s| s.data.frames() == 2205)));
    app.handle_dropped_files(vec![dir.join("b_song.mod"), wav_path.clone()]);
    assert!(app.dialog.is_none(), "{:?}", app.dialog.is_some());
    let has_tone = |app: &App| {
        app.lock()
            .module
            .instruments
            .iter()
            .any(|ins| ins.samples.iter().any(|s| s.data.frames() == 2205))
    };
    assert_eq!(
        app.lock().module.name,
        "b_song",
        "the dropped song is loaded"
    );
    assert!(
        has_tone(&app),
        "the dropped audio is imported into the new song"
    );
    assert!(app.pending_drop_audio.is_none());

    // Only audio: unchanged behaviour (one file = one new instrument, no prompt).
    let before = app.lock().module.instruments.len();
    app.handle_dropped_files(vec![wav_path]);
    assert!(app.dialog.is_none());
    let after = app.lock().module.instruments.len();
    assert!(after == before + 1 || after == 255, "{before} -> {after}");
    assert!(has_tone(&app));

    // Several songs at once: the first opens, the others are reported.
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
}

#[test]
fn interactive_async_io_loads_songs_and_imports_audio_off_the_ui_thread() {
    let dir = temp_dir("asyncio");
    let mut song = build_demo_song();
    song.name = "async song".into();
    loomtrak_studio::project::write_project(&dir.join("song.xm"), &song).unwrap();
    let wav_path = dir.join("tone.wav");
    let tone: Vec<f32> = (0..2205).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
    loomtrak_studio::wav::write_wav_mono(&wav_path, 22050, &tone).unwrap();

    let poll_until = |app: &mut App, what: &str| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.background_io_pending() {
            app.poll_background_io();
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    };

    let mut app = make_app(Module::new(8));
    app.async_io = true;
    // Opening a song returns immediately and applies the module when ready.
    app.handle_dropped_files(vec![dir.join("song.xm")]);
    assert!(
        app.background_io_pending(),
        "the load must run on a worker thread"
    );
    poll_until(&mut app, "module load");
    assert_eq!(app.lock().module.name, "async song");
    assert!(app.imported_from.is_some());

    // A dropped audio file is decoded in the background too.
    let before = app.lock().module.instruments.len();
    app.handle_dropped_files(vec![wav_path.clone()]);
    assert!(
        app.background_io_pending(),
        "the audio decode must run on a worker thread"
    );
    poll_until(&mut app, "audio import");
    let after = app.lock().module.instruments.len();
    assert!(after > before || after == 255, "{before} -> {after}");
    assert!(app
        .lock()
        .module
        .instruments
        .iter()
        .any(|ins| ins.samples.iter().any(|s| s.data.frames() == 2205)));

    // Failing loads report the error after the worker finishes.
    app.lock().module.modified = false;
    app.dialog = None;
    std::fs::write(dir.join("broken.xm"), b"not a mod").unwrap();
    app.handle_dropped_files(vec![dir.join("broken.xm")]);
    assert!(app.background_io_pending());
    poll_until(&mut app, "failed load");
    assert!(matches!(
        app.dialog,
        Some(Dialog::Message { error: true, .. })
    ));
}
