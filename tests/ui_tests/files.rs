//! Save/open/export, close prompts, file browser and song folders.

use super::*;

#[test]
fn gui_mod_export_dialog_and_roundtrip() {
    let dir = temp_dir("modexport");
    // A simple 4-channel module converts without warnings.
    let mut m = Module::new(4);
    m.name = "Simple Mod".into();
    m.orders = vec![0, 0];
    let mut ins = Instrument::default();
    ins.name = "Wave".into();
    ins.samples.push(Sample {
        name: "Wave".into(),
        data: (0..200).map(|i| ((i as f32) * 0.1).sin() * 0.5).collect(),
        volume: 60,
        finetune: 0,
        panning: 128,
        rel_note: 0,
        loop_start: 0,
        loop_length: 0,
        loop_type: LoopType::None,
        bits: 16,
        generator: None,
    });
    ins.sample_map = [0; 96];
    m.instruments[0] = ins;
    m.patterns[0].set(
        0,
        0,
        4,
        Cell {
            note: 49,
            instrument: 1,
            volume: 0x30,
            effect: 0,
            param: 0,
            ..Cell::default()
        },
    );
    m.patterns[0].set(
        4,
        1,
        4,
        Cell {
            note: 55,
            instrument: 1,
            volume: 0,
            effect: FX_VOLUME_SLIDE,
            param: 0x02,
            ..Cell::default()
        },
    );
    let mut app = make_app(m);
    app.last_dir = dir.clone();
    app.execute_action(Action::ExportMod);
    match &app.dialog {
        Some(Dialog::File(st)) => {
            assert_eq!(st.mode, FileMode::ExportMod);
            assert_eq!(st.filename, "Simple_Mod.mod");
        }
        _ => panic!("expected export dialog"),
    }
    app.handle_keys(&[Key::Enter], false, false);
    assert!(
        app.dialog.is_none(),
        "clean export should not show warnings: {:?}",
        app.dialog
    );
    let path = dir.join("Simple_Mod.mod");
    assert!(path.exists());
    let loaded = ft4_load_mod(&path);
    assert_eq!(loaded.name, "Simple Mod");
    assert_eq!(loaded.orders, vec![0, 0]);
    assert_eq!(loaded.channels, 4);
    let c0 = loaded.patterns[0].get(0, 0, 4);
    assert_eq!(c0.note, 49);
    assert_eq!(c0.instrument, 1);
    assert_eq!(c0.effect, FX_SET_VOLUME);
    assert_eq!(c0.param, 0x20);
    let c1 = loaded.patterns[0].get(4, 1, 4);
    assert_eq!(c1.note, 55);
    assert_eq!(c1.effect, FX_VOLUME_SLIDE);
    let smp = &loaded.instruments[0].samples[0];
    assert_eq!(smp.data.frames(), 200);
    assert_eq!(smp.volume, 60);
    assert_eq!(smp.bits, 8);

    // Exporting the 8-channel demo produces warnings in a message dialog.
    let mut app = make_app(build_demo_song());
    app.last_dir = dir.clone();
    app.execute_action(Action::ExportMod);
    app.handle_keys(&[Key::Enter], false, false);
    assert!(
        matches!(app.dialog, Some(Dialog::Message { .. })),
        "expected warning dialog"
    );
    let demo_mod = dir.join("Neon_Circuit.mod");
    assert!(demo_mod.exists());
    let loaded_demo = ft4_load_mod(&demo_mod);
    assert_eq!(loaded_demo.channels, 4);
    assert_eq!(loaded_demo.orders.len(), 6);
    // Enter closes the warning dialog.
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.dialog.is_none());
}

#[test]
fn close_save_saves_native_songs_and_waits_for_untitled_save_dialog() {
    let dir = temp_dir("close_save");
    let project = dir.join("close_project.ltstudio");
    let mut m = build_demo_song();
    m.path = Some(project.clone());
    m.modified = true;
    let mut app = make_app(m);
    assert!(app.handle_window_close_request());
    assert!(click_spot(&mut app, Action::CloseSave));
    assert!(app.quit);
    assert!(!app.module_modified());
    assert!(project.exists());
    assert!(app.dialog.is_none());

    // Existing XM songs save in place too. The demo song carries Sound Lab
    // recipes, which only .ltstudio projects keep: the XM is written, the
    // song stays "unsaved" for that project-only data, and closing continues
    // with the lossless project save instead of exiting silently.
    let xm = dir.join("close_song.xm");
    let mut m = build_demo_song();
    m.path = Some(xm.clone());
    m.modified = true;
    let mut app = make_app(m);
    assert!(app.handle_window_close_request());
    assert!(click_spot(&mut app, Action::CloseSave));
    assert!(xm.exists());
    assert!(!app.quit);
    assert!(app.pending_quit_after_save);
    assert!(app.module_modified());
    assert!(
        matches!(app.dialog, Some(Dialog::File(ref st)) if st.mode == FileMode::SaveProject),
        "lossy close-save must offer a .ltstudio project save"
    );
    assert!(app
        .status_message()
        .is_some_and(|s| s.contains("Ctrl+Shift+S") || s.contains(".ltstudio projects")));
    // Esc keeps LoomTrak Studio open with the XM saved and nothing marked pending.
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
    assert!(!app.pending_quit_after_save);
    assert!(!app.quit);
    assert!(app.module_modified());
    // Completing the project save exits with everything stored.
    assert!(app.handle_window_close_request());
    assert!(click_spot(&mut app, Action::CloseSave));
    if let Some(Dialog::File(st)) = app.dialog.as_mut() {
        st.dir = dir.clone();
        st.filename = "close_song.ltstudio".into();
        st.filename_cursor = st.filename.chars().count();
    } else {
        panic!("expected save project file dialog");
    }
    assert!(click_spot(&mut app, Action::FileConfirm));
    assert!(app.quit);
    assert!(!app.pending_quit_after_save);
    assert!(!app.module_modified());
    let saved_proj = dir.join("close_song.ltstudio");
    assert!(saved_proj.exists());
    assert!(
        app.recent_projects.contains(&saved_proj),
        "SaveProject must record the saved .ltstudio path in recent_projects"
    );

    // A plain XM song without project-only data still closes on one save.
    let plain_xm = dir.join("close_plain.xm");
    let mut m = Module::new(4);
    m.instruments[0].name = "PLAIN".into();
    m.instruments[0].add_sample(Sample {
        name: "tone".into(),
        data: vec![0.5; 64].into(),
        ..Sample::default()
    });
    m.path = Some(plain_xm.clone());
    m.modified = true;
    let mut app = make_app(m);
    assert!(app.handle_window_close_request());
    assert!(click_spot(&mut app, Action::CloseSave));
    assert!(app.quit);
    assert!(!app.module_modified());
    assert!(plain_xm.exists());
    assert!(app.dialog.is_none());

    // Saving such a song as XM by hand clears the unsaved flag...
    let lossy_xm = dir.join("lossy.xm");
    let mut m = build_demo_song();
    m.modified = true;
    let mut app = make_app(m);
    app.perform_save(lossy_xm.clone(), FileMode::SaveModule);
    assert!(lossy_xm.exists());
    assert!(
        app.module_modified(),
        "project-only data must stay unsaved after a lossy XM save"
    );
    assert!(app.dialog.is_none());
    // ...and the window-close prompt still protects it.
    assert!(app.handle_window_close_request());
    assert!(matches!(app.dialog, Some(Dialog::CloseConfirm { .. })));

    // Untitled songs open the Save dialog and wait; cancelling clears the
    // pending exit so a later normal save cannot quit unexpectedly.
    let mut app = make_app(build_demo_song());
    app.lock().module.modified = true;
    assert!(app.handle_window_close_request());
    assert!(click_spot(&mut app, Action::CloseSave));
    assert!(!app.quit);
    assert!(app.pending_quit_after_save);
    assert!(matches!(app.dialog, Some(Dialog::File(ref st)) if st.mode == FileMode::SaveModule));
    // Closing again while the save dialog is open keeps it alive.
    assert!(app.handle_window_close_request());
    assert!(app.pending_quit_after_save);
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
    assert!(!app.pending_quit_after_save);
    assert!(!app.quit);
    assert!(app.module_modified());

    // Save through the file dialog commits and then exits. The untitled demo
    // song is lossy as XM, so the project save follows; cancelling it keeps
    // the app open, completing it exits.
    assert!(app.handle_window_close_request());
    assert!(click_spot(&mut app, Action::CloseSave));
    if let Some(Dialog::File(st)) = app.dialog.as_mut() {
        st.dir = dir.clone();
        st.filename = "quit_untitled.xm".into();
        st.filename_cursor = st.filename.chars().count();
    } else {
        panic!("expected save file dialog");
    }
    assert!(click_spot(&mut app, Action::FileConfirm));
    assert!(dir.join("quit_untitled.xm").exists());
    assert!(!app.quit);
    assert!(app.pending_quit_after_save);
    if let Some(Dialog::File(st)) = app.dialog.as_mut() {
        assert_eq!(st.mode, FileMode::SaveProject);
        st.dir = dir.clone();
        st.filename = "quit_untitled.ltstudio".into();
        st.filename_cursor = st.filename.chars().count();
    } else {
        panic!("expected save project file dialog after the lossy XM save");
    }
    assert!(click_spot(&mut app, Action::FileConfirm));
    assert!(app.quit);
    assert!(!app.pending_quit_after_save);
    assert!(!app.module_modified());
    assert!(dir.join("quit_untitled.ltstudio").exists());
}

#[test]
fn new_module_and_folder_navigation_reset_popups_and_skip_unreadable_songs() {
    let dir = temp_dir("nav_reset");
    // Three songs in name order; the middle one is not a loadable module.
    loomtrak_studio::save_module(&dir.join("a_song.xm"), &build_demo_song()).unwrap();
    std::fs::write(dir.join("b_broken.xm"), b"not a module at all").unwrap();
    loomtrak_studio::save_module(&dir.join("c_song.xm"), &build_demo_song()).unwrap();

    // Ctrl+N on a song with an open GRID palette popup and pattern menu.
    let mut app = make_app(build_demo_song());
    app.grid_palette_popup = Some(GridPalettePopup {
        x: 10,
        y: 10,
        hover: None,
    });
    app.pattern_menu_open = true;
    app.pattern_menu_marks.push(0);
    app.num_edit = None;
    app.selected_field = Some(NumField::SmpVolume);
    app.push_module_undo("edit");
    assert!(app.can_undo());
    app.new_module();
    assert!(
        app.grid_palette_popup.is_none(),
        "Ctrl+N must close the GRID palette popup"
    );
    assert!(app.grid_note_picker.is_none());
    assert!(!app.pattern_menu_open, "Ctrl+N must close the pattern menu");
    assert!(app.pattern_menu_marks.is_empty());
    assert!(app.selected_field.is_none());
    assert!(!app.can_undo());
    assert!(app.dialog.is_none());

    // Folder navigation must step past a song that fails to load.
    let mut m = build_demo_song();
    m.path = Some(dir.join("a_song.xm"));
    let mut app = make_app(m);
    app.refresh_song_folder_nav();
    assert_eq!(app.song_folder_nav, Some((0, 3)));
    app.song_step(1);
    // a_song is unmodified, so b_broken is opened directly and fails.
    assert!(
        matches!(app.dialog, Some(Dialog::Message { ref title, .. }) if title == "Load failed")
    );
    assert_eq!(
        app.lock().module.path.as_deref(),
        Some(dir.join("a_song.xm").as_path())
    );
    app.dialog = None;
    // Without the fix this would retry b_broken forever.
    app.song_step(1);
    assert!(
        app.dialog.is_none(),
        "third song must load after skipping the broken one"
    );
    assert_eq!(
        app.lock().module.path.as_deref(),
        Some(dir.join("c_song.xm").as_path())
    );
    assert!(
        app.folder_nav_anchor.is_none(),
        "a successful load clears the navigation anchor"
    );
    // Wraps around from the last song to the first.
    app.song_step(1);
    assert_eq!(
        app.lock().module.path.as_deref(),
        Some(dir.join("a_song.xm").as_path())
    );
    // Backwards navigation skips it as well.
    app.song_step(-1);
    assert_eq!(
        app.lock().module.path.as_deref(),
        Some(dir.join("c_song.xm").as_path())
    );
    app.song_step(-1);
    assert!(
        matches!(app.dialog, Some(Dialog::Message { ref title, .. }) if title == "Load failed")
    );
    app.dialog = None;
    app.song_step(-1);
    assert_eq!(
        app.lock().module.path.as_deref(),
        Some(dir.join("a_song.xm").as_path())
    );
}

#[test]
fn open_dialog_lists_and_loads_s3m_and_it() {
    let dir = temp_dir("s3m_it_open");
    std::fs::write(dir.join("tiny.s3m"), tiny_s3m()).unwrap();
    std::fs::write(dir.join("other.IT"), b"IMPM").unwrap();
    std::fs::write(dir.join("notes.txt"), b"x").unwrap();
    let mut app = make_app(build_demo_song());
    app.last_dir = dir.clone();
    app.open_file_browser(FileMode::OpenModule);
    let names: Vec<String> = match &app.dialog {
        Some(Dialog::File(st)) => st.entries.iter().map(|e| e.name.clone()).collect(),
        _ => panic!("expected open dialog"),
    };
    assert!(names.contains(&"tiny.s3m".to_string()), "{names:?}");
    assert!(names.contains(&"other.IT".to_string()), "{names:?}");
    assert!(!names.contains(&"notes.txt".to_string()), "{names:?}");
    app.dialog = None;

    let path = dir.join("tiny.s3m");
    app.load_module_from(&path);
    assert!(app.dialog.is_none(), "load failed: {:?}", app.dialog);
    {
        let eng = app.engine.lock().unwrap();
        assert_eq!(eng.module.name, "Tiny");
        assert_eq!(eng.module.tracker, "S3M import");
        assert_eq!(eng.module.channels, 2);
        assert_eq!(eng.module.patterns[0].get(0, 0, 2).note, 49);
        assert_eq!(eng.module.instruments[0].samples[0].data.frames(), 32);
        assert_eq!(eng.module.path.as_deref(), Some(path.as_path()));
    }
    // Song Info shows the source format.
    assert!(render::source_format_label(&app.engine.lock().unwrap().module).contains("S3M"));

    // A corrupt IT shows an error dialog instead of loading.
    app.load_module_from(&dir.join("other.IT"));
    assert!(matches!(
        app.dialog,
        Some(Dialog::Message { error: true, .. })
    ));
    app.dialog = None;

    // Quick save must not overwrite the .s3m with XM data: it opens Save XM
    // with <stem>.xm in the source folder instead.
    let before = std::fs::read(&path).unwrap();
    app.quick_save();
    match &app.dialog {
        Some(Dialog::File(st)) => {
            assert_eq!(st.mode, FileMode::SaveModule);
            assert_eq!(st.filename, "tiny.xm");
            assert_eq!(st.dir, dir);
        }
        other => panic!("expected save dialog, got {other:?}"),
    }
    assert_eq!(std::fs::read(&path).unwrap(), before);
    app.handle_keys(&[Key::Enter], false, false);
    let xm_path = dir.join("tiny.xm");
    assert!(xm_path.exists());
    let back = loomtrak_studio::xm::load_xm(&xm_path).unwrap();
    assert_eq!(back.name, "Tiny");
    assert_eq!(back.patterns[0].get(0, 0, 2).note, 49);
    // Now the song lives in an XM file, so quick save writes in place.
    assert_eq!(
        app.engine.lock().unwrap().module.path.as_deref(),
        Some(xm_path.as_path())
    );
    app.quick_save();
    assert!(app.dialog.is_none());
}

#[test]
fn song_folder_navigation_autoplays_while_playing() {
    let dir = temp_dir("folder_nav_play");
    write_test_xm(&dir.join("a.xm"), "Player A");
    write_test_xm(&dir.join("b.xm"), "Player B");
    let mut app = make_app(build_demo_song());
    app.load_module_from(&dir.join("a.xm"));

    // Stopped -> next loads stopped.
    app.execute_action(Action::SongNext);
    assert_eq!(app.lock().module.name, "Player B");
    assert!(!app.lock().playing);

    // Playing a song -> next loads and plays the new song from order 0.
    app.execute_action(Action::PlaySong);
    assert!(app.lock().playing);
    app.execute_action(Action::SongNext); // wraps to A
    assert_eq!(app.lock().module.name, "Player A");
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Song);
        assert_eq!(eng.song_pos, 0);
        assert_eq!(eng.row, 0);
    }

    // Pattern-loop mode is preserved, and the unsaved prompt still works.
    app.execute_action(Action::PlayPattern);
    assert_eq!(app.lock().mode, loomtrak_studio::engine::PlayMode::Pattern);
    {
        let mut eng = app.lock();
        eng.module.modified = true;
    }
    app.execute_action(Action::SongNext); // confirm first
    assert!(matches!(app.dialog, Some(Dialog::Confirm { .. })));
    app.handle_keys(&[Key::Enter], false, false);
    assert_eq!(app.lock().module.name, "Player B");
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Pattern);
    }

    // Paused playback does not auto-play the next song.
    app.execute_action(Action::PauseResume);
    assert!(app.lock().paused);
    app.execute_action(Action::SongNext); // wraps to A
    assert_eq!(app.lock().module.name, "Player A");
    assert!(!app.lock().playing);
}

#[test]
fn file_browser_parent_navigation_from_relative_dir() {
    let mut app = make_app(Module::new(8));
    // Launching with a relative song path (or an old relative last_dir) must
    // not make ".." resolve to an empty path and blank the list.
    app.last_dir = std::path::PathBuf::from(".");
    app.open_file_browser(FileMode::OpenModule);
    let (dir, up_idx) = match &app.dialog {
        Some(Dialog::File(st)) => {
            assert!(
                st.dir.is_absolute(),
                "file browser must resolve relative dirs, got {:?}",
                st.dir
            );
            let idx = st
                .entries
                .iter()
                .position(|e| e.name == "..")
                .expect("parent entry");
            assert!(st.entries[idx].path.is_absolute());
            (st.dir.clone(), idx)
        }
        other => panic!("expected file dialog, got {other:?}"),
    };
    let parent = dir.parent().expect("cwd parent").to_path_buf();
    app.file_click_entry(up_idx);
    match &app.dialog {
        Some(Dialog::File(st)) => {
            assert_eq!(st.dir, parent);
            assert!(st.entries.iter().any(|e| e.name == ".."));
            assert!(!st.entries.is_empty());
        }
        other => panic!("expected file dialog, got {other:?}"),
    }
    // The Up button uses the same absolute parent resolution.
    if let Some(grandparent) = parent.parent() {
        app.execute_action(Action::FileUp);
        match &app.dialog {
            Some(Dialog::File(st)) => {
                assert_eq!(st.dir, grandparent);
                assert!(!st.entries.is_empty());
            }
            other => panic!("expected file dialog, got {other:?}"),
        }
    }
    app.execute_action(Action::FileCancel);
}
