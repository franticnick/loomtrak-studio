//! Sound Lab presets, SID patches and mixed-layer editing.

use super::*;

#[test]
fn starter_kit_bank_load_keeps_full_28_instrument_confirmation() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Pattern;
    let before_pattern = app.lock().module.patterns[0].clone();
    app.request_load_starter_kit();
    match &app.dialog {
        Some(Dialog::Confirm { action, .. }) => {
            assert!(matches!(action, ConfirmAction::LoadStarterKit));
        }
        other => panic!("expected Starter Kit confirmation, got {other:?}"),
    }
    app.confirm_yes();
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        assert_eq!(eng.module.instruments[0].name, "Kick Tight");
        assert_eq!(eng.module.instruments[27].name, "Impact");
        assert_eq!(eng.module.patterns[0], before_pattern);
        assert_eq!(eng.module.name, "Neon Circuit");
        assert!(eng.module.instrument_groups.is_empty());
    }
}

#[test]
fn starter_kit_clears_overlapping_instrument_groups() {
    let mut m = Module::new(4);
    m.instruments[0].name = "Old".into();
    m.instrument_groups = vec![
        InstrumentGroup {
            name: "INSIDE".into(),
            start: 0,
            count: 4,
            collapsed: false,
        },
        InstrumentGroup {
            name: "SPAN".into(),
            start: 10,
            count: 25,
            collapsed: true,
        },
        InstrumentGroup {
            name: "KEEP".into(),
            start: 40,
            count: 2,
            collapsed: false,
        },
    ];
    let mut app = make_app(m);
    app.load_starter_kit();
    let groups = app.lock().module.instrument_groups.clone();
    assert_eq!(groups.len(), 2);
    assert_eq!(
        (
            groups[0].name.as_str(),
            groups[0].start,
            groups[0].count,
            groups[0].collapsed
        ),
        ("SPAN", 28, 7, true)
    );
    assert_eq!(
        (groups[1].name.as_str(), groups[1].start, groups[1].count),
        ("KEEP", 40, 2)
    );
}

#[test]
fn starter_kit_cli_samplepack_exports_wavs_and_module() {
    let dir = temp_dir("samplepack");
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_loomtrak-studio"))
        .arg("samplepack")
        .arg(&dir)
        .status()
        .expect("run loomtrak-studio samplepack");
    assert!(status.success());
    let mut wavs: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    wavs.sort();
    let wav_count = wavs
        .iter()
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("wav"))
        .count();
    assert_eq!(wav_count, 28);
    let wav = loomtrak_studio::wav::load_wav_file(&wavs[0]).unwrap();
    assert_eq!(wav.sample_rate, 8363);
    assert_eq!(wav.channels, 1);
    assert_eq!(wav.bits_per_sample, 16);
    assert!(!wav.samples.is_empty());
    let xm_path = dir.join("starter.xm");
    assert!(xm_path.exists());
    let module = loomtrak_studio::load_module(&xm_path).unwrap();
    assert_eq!(module.name, "Starter Kit");
    assert_eq!(module.instruments[0].name, "Kick Tight");
    assert!(module.instruments[0].has_samples());
    assert_eq!(module.instruments.len(), 128);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sound_lab_edits_existing_sid_patch_and_saves_as_new() {
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Instrument;
    app.execute_action(Action::OpenSoundLab);
    app.execute_action(Action::SoundLabSelectPreset(15)); // SID Bass
    app.handle_keys(&[Key::Enter], false, false); // creates I01 SID
    let initial = {
        let eng = app.lock();
        let ins = &eng.module.instruments[0];
        assert!(ins.sid.is_some());
        assert_eq!(ins.name, "SID Bass");
        ins.sid.unwrap()
    };

    // Reopening a SID instrument loads its patch instead of the last preset.
    app.execute_action(Action::OpenSoundLab);
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => {
            assert_eq!(
                st.target,
                loomtrak_studio::ui::sound_lab::SoundLabTarget::EditSid { instrument: 0 }
            );
            assert_eq!(st.model(), loomtrak_studio::synth::SoundModel::Sid);
            assert_eq!(st.preset_name(), "SID Bass");
            assert_eq!(st.params.sid, initial);
            assert_eq!(st.controls().len(), 17);
        }
        other => panic!("expected SID edit mode, got {other:?}"),
    }
    // Model switch is refused while editing an existing SID instrument.
    app.execute_action(Action::SoundLabSelectModel(
        loomtrak_studio::synth::SoundModel::Synth.as_u8() as usize,
    ));
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => {
            assert_eq!(st.model(), loomtrak_studio::synth::SoundModel::Sid);
            assert!(st.message.contains("NEW INSTRUMENT"));
        }
        _ => panic!("Sound Lab closed unexpectedly"),
    }
    // Change pulse width, enable ring/sync and nudge Mod Pitch; Apply updates
    // the patch in place and preserves the name.
    app.execute_action(Action::SoundLabStep(
        loomtrak_studio::synth::SoundParam::SidPulseWidth.index(),
        2,
    ));
    app.execute_action(Action::SoundLabStep(
        loomtrak_studio::synth::SoundParam::SidRingMod.index(),
        1,
    ));
    app.execute_action(Action::SoundLabStep(
        loomtrak_studio::synth::SoundParam::SidSync.index(),
        1,
    ));
    app.execute_action(Action::SoundLabStep(
        loomtrak_studio::synth::SoundParam::SidModPitch.index(),
        1,
    ));
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let ins = &eng.module.instruments[0];
        assert_eq!(ins.name, "SID Bass");
        let updated = ins.sid.unwrap();
        assert_ne!(updated, initial);
        assert_eq!(updated.pulse_width, initial.pulse_width.saturating_add(10));
        assert!(updated.ring_mod && updated.sync);
        assert_eq!(updated.mod_pitch, initial.mod_pitch + 1);
    }
    // Save as new from the edited SID creates I02 and leaves I01 intact.
    app.execute_action(Action::OpenSoundLab);
    assert!(click_spot(&mut app, Action::SoundLabSaveAsNew));
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        assert!(eng.module.instruments[0].sid.is_some());
        assert!(eng.module.instruments[1].sid.is_some());
        assert_eq!(app.selected_instrument, 2);
    }
}

#[test]
fn chiptune_sid_sound_lab_live_playback_project_and_exports() {
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Instrument;

    // Open Sound Lab (Ctrl+Shift+D/action; header button removed), pick a
    // ChipTune/SID preset and verify the model.
    app.execute_action(Action::OpenSoundLab);
    app.execute_action(Action::SoundLabSelectPreset(15)); // SID Bass
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => {
            assert_eq!(st.model(), loomtrak_studio::synth::SoundModel::Sid);
            assert_eq!(st.preset_name(), "SID Bass");
            assert_eq!(st.controls().len(), 17);
            assert!(!st.preview_sample().data.is_empty());
        }
        other => panic!("expected Sound Lab, got {other:?}"),
    }

    // Space auditions the live SID voice (not just a baked raw sample).
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(eng.sid_preview_active());
    }
    {
        let mut buf = vec![0.0f32; 2 * 2048];
        app.lock().render(&mut buf);
        let peak = buf.iter().fold(0.0f32, |a, &v| a.max(v.abs()));
        assert!(
            peak > 0.005,
            "SID Sound Lab preview should be audible: {peak}"
        );
    }
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
    assert!(!app.lock().sid_preview_active());

    // Install the SID patch into instrument 01: live patch + 16 baked samples.
    app.execute_action(Action::OpenSoundLab);
    app.execute_action(Action::SoundLabSelectPreset(15));
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.dialog.is_none());
    let expected_patch = loomtrak_studio::synth::preset_params(15).sid;
    let mut module = {
        let eng = app.lock();
        let ins = &eng.module.instruments[0];
        assert_eq!(ins.sid, Some(expected_patch));
        assert_eq!(ins.samples.len(), 16);
        assert_eq!(ins.sample_map[0], 0);
        assert_eq!(ins.sample_map[95], 15);
        assert!(ins.samples.iter().all(|s| !s.data.is_empty()));
        assert!(ins.samples.iter().all(|s| s.loop_type == LoopType::None));
        eng.module.clone()
    };
    module.patterns[0].set(
        0,
        0,
        module.channels,
        Cell {
            note: 49,
            instrument: 1,
            ..Cell::default()
        },
    );
    assert!(app.status_message().unwrap_or("").contains("CHIPTUNE/SID"));

    // Live keyjazz preview on the SID instrument uses the SID engine.
    {
        let mut eng = app.lock();
        eng.preview_note_on(1, 49);
        let mut buf = vec![0.0f32; 2 * 2048];
        eng.render(&mut buf);
        let peak = buf.iter().fold(0.0f32, |a, &v| a.max(v.abs()));
        assert!(
            peak > 0.005,
            "SID instrument key preview should sound: {peak}"
        );
        eng.stop_preview();
        assert!(!eng.sid_preview_active());
    }

    // Saving to .ltstudio keeps the live patch + baked samples.
    let dir = temp_dir("sid_project");
    let proj_path = dir.join("sid.ltstudio");
    loomtrak_studio::project::write_project(&proj_path, &module).unwrap();
    let loaded = loomtrak_studio::load_module(&proj_path).unwrap();
    assert_eq!(loaded.instruments[0].sid, Some(expected_patch));
    assert_eq!(loaded.instruments[0].samples.len(), 16);
    assert!(loaded.instruments[0]
        .samples
        .iter()
        .all(|s| !s.data.is_empty()));

    // XM export carries the baked 16-zone multisamples (no SID chunk needed).
    let xm_path = dir.join("sid.xm");
    loomtrak_studio::save_module(&xm_path, &module).unwrap();
    let xm_loaded = loomtrak_studio::load_module(&xm_path).unwrap();
    assert!(xm_loaded.instruments[0].sid.is_none());
    assert_eq!(xm_loaded.instruments[0].samples.len(), 16);
    assert!(xm_loaded.instruments[0]
        .samples
        .iter()
        .all(|s| !s.data.is_empty()));

    // MOD export bakes a single C-4 sample and reports the approximation.
    let (mod_bytes, report) = loomtrak_studio::modfile::write_mod(&module).unwrap();
    assert!(report
        .warnings
        .iter()
        .any(|w| w.contains("SID instruments were baked")));
    let mod_loaded = loomtrak_studio::modfile::parse_mod(&mod_bytes).unwrap();
    assert_eq!(mod_loaded.instruments[0].samples.len(), 1);
    assert!(!mod_loaded.instruments[0].samples[0].data.is_empty());

    // Live playback through a pattern applies the patch and SID automation
    // effects (Yxx pulse width / Zxx cutoff) and produces audio.
    let mut play_mod = loaded;
    play_mod.patterns[0].set(
        0,
        0,
        play_mod.channels,
        Cell {
            note: 49,
            instrument: 1,
            effect: FX_SID_PW,
            param: 25,
            ..Cell::default()
        },
    );
    play_mod.patterns[0].set(
        2,
        0,
        play_mod.channels,
        Cell {
            effect: FX_SID_CUTOFF,
            param: 200,
            ..Cell::default()
        },
    );
    play_mod.patterns[0].set(
        4,
        0,
        play_mod.channels,
        Cell {
            note: NOTE_OFF,
            ..Cell::default()
        },
    );
    let mut eng = Engine::new(play_mod, 44100);
    eng.play_pattern(0, 0);
    let mut buf = vec![0.0f32; 2 * 4096];
    eng.render(&mut buf);
    let peak = buf.iter().fold(0.0f32, |a, &v| a.max(v.abs()));
    assert!(
        peak > 0.005,
        "SID pattern playback should be audible: {peak}"
    );
    // Render past the release tail; the channel should finish and go silent.
    let mut tail = vec![0.0f32; 2 * 44100 * 2];
    eng.render(&mut tail);
    assert!(
        !eng.channel_is_active(0),
        "SID voice should release and stop"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sound_lab_previews_from_midi_keyboard_and_launchkey() {
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Instrument;
    app.execute_action(Action::OpenSoundLab);
    assert!(matches!(app.dialog, Some(Dialog::SoundLab(_))));

    // Generic MIDI keyboard note-on previews the generated sample; note-off stops it.
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    {
        let mut buf = vec![0.0f32; 2 * 1024];
        app.lock().render(&mut buf);
        assert!(
            buf.iter().any(|v| v.abs() > 1e-4),
            "MIDI note-on should preview the Sound Lab sound"
        );
    }
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });
    {
        let mut buf = vec![0.0f32; 2 * 512];
        app.lock().render(&mut buf);
        assert!(
            buf.iter().all(|v| v.abs() < 1e-5),
            "MIDI note-off should stop the Sound Lab preview"
        );
    }

    // Held-note fallback: releasing the newer key returns to the still-held one.
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 64,
        velocity: 100,
    });
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 64,
    });
    {
        let mut buf = vec![0.0f32; 2 * 512];
        app.lock().render(&mut buf);
        assert!(
            buf.iter().any(|v| v.abs() > 1e-4),
            "earlier held MIDI note should keep sounding"
        );
    }
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });

    // Launchkey performing port notes preview the Sound Lab sound too.
    app.handle_midi_input_event(MidiInputEvent {
        event: MidiEvent::NoteOn {
            channel: 0,
            note: 62,
            velocity: 110,
        },
        port: MidiPortKind::LaunchkeyMain,
    });
    {
        let mut buf = vec![0.0f32; 2 * 512];
        app.lock().render(&mut buf);
        assert!(buf.iter().any(|v| v.abs() > 1e-4));
    }
    app.handle_midi_input_event(MidiInputEvent {
        event: MidiEvent::NoteOff {
            channel: 0,
            note: 62,
        },
        port: MidiPortKind::LaunchkeyMain,
    });
    {
        let mut buf = vec![0.0f32; 2 * 512];
        app.lock().render(&mut buf);
        assert!(buf.iter().all(|v| v.abs() < 1e-5));
    }

    // MIDI works even while a dry pattern cell is empty and the dialog stays open.
    assert!(matches!(app.dialog, Some(Dialog::SoundLab(_))));
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, 0);
}

#[test]
fn loom3_sound_lab_exposes_extended_knobs_and_edits_patch() {
    use loomtrak_studio::synth::{SoundModel, SoundParam};
    let mut app = make_app(Module::new(4));
    app.create_grid_loom3_acid();
    app.select_instrument(1);
    app.screen = Screen::Instrument;
    app.execute_action(Action::OpenSoundLab);
    let before_pcm = app.lock().module.instruments[0].samples[0].data.clone();
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => {
            assert_eq!(st.model(), SoundModel::Acid);
            assert_eq!(st.controls().len(), 17);
            assert_eq!(st.preset_name(), "Loom3 Classic");
        }
        other => panic!("expected LOOM3 Sound Lab, got {other:?}"),
    }
    // The 15-knob deck fits the dialog panel and includes every new control.
    let layout = loomtrak_studio::ui::sound_lab::sound_lab_knob_layout(SoundModel::Acid, false);
    assert_eq!(layout.len(), 15);
    for param in [
        SoundParam::AcidPreDrive,
        SoundParam::AcidFilterAttack,
        SoundParam::AcidAmpDecay,
        SoundParam::AcidAmpRelease,
        SoundParam::AcidSlideTime,
        SoundParam::AcidKeyTrack,
        SoundParam::AcidPulseWidth,
        SoundParam::AcidSubLevel,
        SoundParam::AcidAccentDecay,
    ] {
        assert!(
            layout.iter().any(|slot| {
                app.dialog.as_ref().is_some_and(|d| match d {
                    Dialog::SoundLab(st) => st.controls()[slot.ctrl_idx].param == param,
                    _ => false,
                })
            }),
            "LOOM3 knob layout missing {param:?}"
        );
    }
    app.execute_action(Action::SoundLabStep(SoundParam::AcidSubLevel.index(), 25));
    app.execute_action(Action::SoundLabStep(SoundParam::AcidKeyTrack.index(), 20));
    app.execute_action(Action::SoundLabStep(SoundParam::AcidPreDrive.index(), 18));
    app.execute_action(Action::SoundLabStep(
        SoundParam::AcidFilterAttack.index(),
        15,
    ));
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => {
            assert_eq!(st.params.get_param(SoundParam::AcidSubLevel), 50);
            assert_eq!(st.params.get_param(SoundParam::AcidKeyTrack), 40);
            assert_eq!(st.params.get_param(SoundParam::AcidPreDrive), 36);
            assert_eq!(st.params.get_param(SoundParam::AcidFilterAttack), 55);
        }
        _ => panic!("Sound Lab closed unexpectedly"),
    }
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.dialog.is_none());
    let eng = app.lock();
    let smp = &eng.module.instruments[0].samples[0];
    let acid = smp.generator.as_deref().unwrap().acid;
    assert_eq!(acid.sub_level, 50);
    assert_eq!(acid.key_track, 40);
    assert_eq!(acid.pre_drive, 36);
    assert_eq!(acid.filter_attack, 55);
    assert_ne!(smp.data, before_pcm);
}

#[test]
fn sound_lab_piano_keys_audition_and_release_stops() {
    use loomtrak_studio::synth::{presets_for_model, SoundModel};
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Instrument;
    app.octave = 4;
    app.execute_action(Action::OpenSoundLab);
    let seed_before = match &app.dialog {
        Some(Dialog::SoundLab(st)) => st.params.seed,
        other => panic!("expected Sound Lab, got {other:?}"),
    };

    // Z = C-4 in the current octave; the Synth draft previews as a raw sample.
    app.handle_keys(&[Key::Z], false, false);
    assert!(app.preview_active);
    assert_eq!(app.preview_note, Some(49));
    assert!(app.lock().raw_preview_active());
    {
        let mut buf = vec![0.0f32; 2 * 1024];
        app.lock().render(&mut buf);
        assert!(
            buf.iter().any(|v| v.abs() > 1e-4),
            "piano key should preview the Sound Lab draft"
        );
    }

    // R is a piano key (upper row, +17 semitones) and does not reseed.
    app.handle_keys(&[Key::R], false, false);
    assert_eq!(app.preview_note, Some(66));
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => assert_eq!(st.params.seed, seed_before),
        _ => panic!("Sound Lab closed unexpectedly"),
    }

    // Releasing all piano keys stops the preview voice.
    app.update_preview_hold(&[]);
    assert!(!app.preview_active);
    assert_eq!(app.preview_note, None);
    assert!(!app.lock().raw_preview_active());
    {
        // The engine fades a cut preview for 6 ms; after that tail it is silent.
        let mut fade = vec![0.0f32; 2 * 512];
        app.lock().render(&mut fade);
        let mut buf = vec![0.0f32; 2 * 512];
        app.lock().render(&mut buf);
        assert!(
            buf.iter().all(|v| v.abs() < 1e-5),
            "releasing piano keys should silence the preview"
        );
    }

    // Shift+R still reseeds Synth/Drum/FX noise seeds without playing a note.
    app.handle_keys(&[Key::R], true, false);
    assert!(app.preview_note.is_none());
    assert!(!app.preview_active);
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => assert_eq!(st.params.seed, (seed_before + 37) % 256),
        _ => panic!("Sound Lab closed unexpectedly"),
    }

    // Shift+Up/Down changes the preview octave; later keys use the new octave.
    app.handle_keys(&[Key::Down], true, false);
    assert_eq!(app.octave, 5);
    assert!(!app.preview_active);
    app.handle_keys(&[Key::Z], false, false);
    assert_eq!(app.preview_note, Some(61));
    assert!(app.lock().raw_preview_active());
    app.update_preview_hold(&[]);
    app.handle_keys(&[Key::Up], true, false);
    assert_eq!(app.octave, 4);

    // Live SID drafts use the SID preview voice.
    app.execute_action(Action::SoundLabSelectPreset(15)); // SID Bass
    app.handle_keys(&[Key::Q], false, false);
    assert!(app.preview_active);
    assert_eq!(app.preview_note, Some(61)); // upper row Q = C-5
    assert!(app.lock().sid_preview_active());
    app.update_preview_hold(&[]);
    assert!(!app.preview_active);
    assert!(!app.lock().sid_preview_active());

    // LOOM3 drafts use the live acid preview voice.
    let acid_idx = presets_for_model(SoundModel::Acid)[0];
    app.execute_action(Action::SoundLabSelectPreset(acid_idx));
    app.handle_keys(&[Key::S], false, false);
    assert_eq!(app.preview_note, Some(50)); // C#4
    assert!(app.lock().acid_preview_active());
    app.update_preview_hold(&[]);
    assert!(!app.preview_active);
    assert!(!app.lock().acid_preview_active());
}
