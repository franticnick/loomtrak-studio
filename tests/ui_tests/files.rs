//! Save/open/export, close prompts, file browser and song folders.

use super::*;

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

    // Existing legacy XM songs are NOT overwritten in place: closing offers
    // a lossless .ltstudio Save As dialog instead.
    let xm = dir.join("close_song.xm");
    let mut m = build_demo_song();
    m.path = Some(xm.clone());
    m.modified = true;
    let mut app = make_app(m);
    assert!(app.handle_window_close_request());
    assert!(click_spot(&mut app, Action::CloseSave));
    assert!(!xm.exists());
    assert!(!app.quit);
    assert!(app.pending_quit_after_save);
    assert!(app.module_modified());
    assert!(
        matches!(app.dialog, Some(Dialog::File(ref st)) if matches!(st.mode, FileMode::SaveProject | FileMode::SaveModule)),
        "close-save on legacy XM must offer a .ltstudio project save"
    );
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

    // Saving via SaveModule saves lossless .ltstudio and clears modified.
    let saved_proj = dir.join("saved.ltstudio");
    let mut m = build_demo_song();
    m.modified = true;
    let mut app = make_app(m);
    app.perform_save(saved_proj.clone(), FileMode::SaveModule);
    assert!(saved_proj.exists());
    assert!(!app.module_modified());
    assert!(app.dialog.is_none());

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
        st.filename = "quit_untitled.ltstudio".into();
        st.filename_cursor = st.filename.chars().count();
    } else {
        panic!("expected save file dialog");
    }
    assert!(click_spot(&mut app, Action::FileConfirm));
    assert!(dir.join("quit_untitled.ltstudio").exists());
    assert!(app.quit);
    assert!(!app.pending_quit_after_save);
    assert!(!app.module_modified());
    assert!(dir.join("quit_untitled.ltstudio").exists());
}

#[test]
fn new_module_and_folder_navigation_reset_popups_and_skip_unreadable_songs() {
    let dir = temp_dir("nav_reset");
    // Three songs in name order; the middle one is not a loadable module.
    loomtrak_studio::project::write_project(&dir.join("a_song.ltstudio"), &build_demo_song())
        .unwrap();
    std::fs::write(dir.join("b_broken.xm"), b"not a module at all").unwrap();
    loomtrak_studio::project::write_project(&dir.join("c_song.ltstudio"), &build_demo_song())
        .unwrap();

    // Ctrl+N on a song with an open GRID palette popup and pattern menu.
    let mut app = make_app(build_demo_song());
    app.grid.palette_popup = Some(GridPalettePopup {
        x: 10,
        y: 10,
        hover: None,
    });
    app.pattern.menu_open = true;
    app.pattern.menu_marks.push(0);
    app.instrument.num_edit = None;
    app.instrument.selected_field = Some(NumField::SmpVolume);
    app.push_module_undo("edit");
    assert!(app.can_undo());
    app.new_module();
    assert!(
        app.grid.palette_popup.is_none(),
        "Ctrl+N must close the GRID palette popup"
    );
    assert!(app.grid.note_picker.is_none());
    assert!(!app.pattern.menu_open, "Ctrl+N must close the pattern menu");
    assert!(app.pattern.menu_marks.is_empty());
    assert!(app.instrument.selected_field.is_none());
    assert!(!app.can_undo());
    assert!(app.dialog.is_none());

    // Folder navigation must step past a song that fails to load.
    let mut m = build_demo_song();
    m.path = Some(dir.join("a_song.ltstudio"));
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
        Some(dir.join("a_song.ltstudio").as_path())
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
        Some(dir.join("c_song.ltstudio").as_path())
    );
    assert!(
        app.folder_nav_anchor.is_none(),
        "a successful load clears the navigation anchor"
    );
    // Wraps around from the last song to the first.
    app.song_step(1);
    assert_eq!(
        app.lock().module.path.as_deref(),
        Some(dir.join("a_song.ltstudio").as_path())
    );
    // Backwards navigation skips it as well.
    app.song_step(-1);
    assert_eq!(
        app.lock().module.path.as_deref(),
        Some(dir.join("c_song.ltstudio").as_path())
    );
    app.song_step(-1);
    assert!(
        matches!(app.dialog, Some(Dialog::Message { ref title, .. }) if title == "Load failed")
    );
    app.dialog = None;
    app.song_step(-1);
    assert_eq!(
        app.lock().module.path.as_deref(),
        Some(dir.join("a_song.ltstudio").as_path())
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
        assert_eq!(
            eng.module.path, None,
            "imported songs are promoted to an unsaved native project"
        );
    }
    assert_eq!(app.imported_from.as_deref(), Some(path.as_path()));
    // Song Info shows the source format.
    {
        let eng = app.engine.lock().unwrap();
        assert!(
            render::source_format_label(&eng.module, app.imported_from.as_deref()).contains("S3M")
        );
    }

    // A corrupt IT shows an error dialog instead of loading.
    app.load_module_from(&dir.join("other.IT"));
    assert!(matches!(
        app.dialog,
        Some(Dialog::Message { error: true, .. })
    ));
    app.dialog = None;

    // Quick save must not overwrite the .s3m: it opens Save as .ltstudio
    // with <stem>.ltstudio in the source folder instead.
    let before = std::fs::read(&path).unwrap();
    app.quick_save();
    match &app.dialog {
        Some(Dialog::File(st)) => {
            assert_eq!(st.mode, FileMode::SaveModule);
            assert_eq!(st.filename, "tiny.ltstudio");
            assert_eq!(st.dir, dir);
        }
        other => panic!("expected save dialog, got {other:?}"),
    }
    assert_eq!(std::fs::read(&path).unwrap(), before);
    app.handle_keys(&[Key::Enter], false, false);
    let proj_path = dir.join("tiny.ltstudio");
    assert!(proj_path.exists());
    let back = loomtrak_studio::load_module(&proj_path).unwrap();
    assert_eq!(back.name, "Tiny");
    assert_eq!(back.patterns[0].get(0, 0, 2).note, 49);
    // Now the song lives in a .ltstudio file, so quick save writes in place.
    assert_eq!(
        app.engine.lock().unwrap().module.path.as_deref(),
        Some(proj_path.as_path())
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

fn wait_for_manual_save(app: &mut loomtrak_studio::ui::app::App) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.pending_manual_save.is_some() && std::time::Instant::now() < deadline {
        app.poll_background_io();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(
        app.pending_manual_save.is_none(),
        "background save timed out"
    );
}

#[test]
fn background_manual_save_writes_and_keeps_concurrent_edits_dirty() {
    let dir = std::env::temp_dir().join(format!("loomtrak_async_save_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // 1) Clean async save marks module clean once complete.
    let p1 = dir.join("clean.ltstudio");
    let mut app = make_app(loomtrak_studio::demo::build_demo_song());
    app.async_io = true;
    {
        let mut eng = app.lock();
        eng.module.name = "Async Clean Song".to_string();
        eng.module.modified = true;
    }
    app.perform_save(p1.clone(), loomtrak_studio::ui::app::FileMode::SaveProject);
    assert!(
        app.pending_manual_save.is_some(),
        "async path must spawn worker job"
    );
    wait_for_manual_save(&mut app);
    assert!(p1.exists());
    assert_eq!(app.lock().module.path.as_deref(), Some(p1.as_path()));
    assert!(!app.lock().module.modified);
    let loaded = loomtrak_studio::load_module(&p1).unwrap();
    assert_eq!(loaded.name, "Async Clean Song");

    // 2) Edit DURING save: file holds snapshot at spawn serial, live song stays dirty.
    let p2 = dir.join("concurrent.ltstudio");
    app.lock().module.name = "Before Concurrent Edit".to_string();
    app.lock().module.modified = true;
    app.perform_save(p2.clone(), loomtrak_studio::ui::app::FileMode::SaveProject);
    {
        let mut eng = app.lock();
        eng.module.name = "Edited During Save".to_string();
        eng.module.modified = true;
    }
    wait_for_manual_save(&mut app);
    assert!(p2.exists(), "background save still wrote file");
    assert_eq!(app.lock().module.path.as_deref(), Some(p2.as_path()));
    assert!(
        app.lock().module.modified,
        "edits made during async save must NOT be marked clean"
    );
    let saved2 = loomtrak_studio::load_module(&p2).unwrap();
    assert_eq!(saved2.name, "Before Concurrent Edit");

    // 3) close_save_and_quit with async save must not quit before file is on disk.
    let mut app2 = make_app(loomtrak_studio::demo::build_demo_song());
    app2.async_io = true;
    let p3 = dir.join("closequit.ltstudio");
    {
        let mut eng = app2.lock();
        eng.module.path = Some(p3.clone());
        eng.module.name = "Close After Save Song".to_string();
        eng.module.modified = true;
    }
    app2.close_save_and_quit();
    assert!(
        !app2.quit,
        "close_save_and_quit must wait for background save to finish"
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !app2.quit && std::time::Instant::now() < deadline {
        app2.poll_background_io();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(app2.quit, "app quits once background save completed");
    assert_eq!(
        loomtrak_studio::load_module(&p3).unwrap().name,
        "Close After Save Song"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn background_mix_analysis_computes_and_matches_selected_tab() {
    let mut app = make_app(loomtrak_studio::demo::build_demo_song());
    app.async_io = true;
    app.open_mix_analysis();
    assert!(
        app.mix_analysis_job.is_some(),
        "async mix analysis job started"
    );
    app.wait_for_mix_analysis();
    {
        let Some(loomtrak_studio::ui::app::Dialog::MixAnalysis(st)) = app.dialog.as_ref() else {
            panic!("expected MixAnalysis dialog still open");
        };
        assert!(st.title.starts_with("MIX"), "tab 0 title: {}", st.title);
        assert!(
            st.lines.len() > 3,
            "analysis produced report lines: {}",
            st.lines.len()
        );
        assert!(
            !st.lines[0].contains("background thread"),
            "report replaced placeholder"
        );
    }

    // Switch tab immediately: only current tab's job is polled and applied.
    app.mix_analysis_select_tab(1);
    assert!(app.mix_analysis_job.is_some());
    app.wait_for_mix_analysis();
    let Some(loomtrak_studio::ui::app::Dialog::MixAnalysis(st)) = app.dialog.as_ref() else {
        panic!("expected MixAnalysis dialog after tab switch");
    };
    assert_eq!(st.tab, 1);
    assert!(
        st.title.starts_with("SPECTRUM"),
        "tab 1 title: {}",
        st.title
    );
    assert!(st.lines.len() > 3);
}

#[test]
fn background_sample_slot_import_decodes_off_thread() {
    let dir =
        std::env::temp_dir().join(format!("loomtrak_async_slot_import_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let wav_path = dir.join("kickish.wav");
    let pcm: Vec<f32> = (0..4000).map(|i| ((i as f32 * 0.05).sin()) * 0.5).collect();
    loomtrak_studio::wav::write_wav(&wav_path, 22_050, &{
        let mut s = Vec::with_capacity(pcm.len() * 2);
        for v in &pcm {
            s.push(*v);
            s.push(*v);
        }
        s
    })
    .unwrap();

    let mut app = make_app(loomtrak_studio::demo::build_demo_song());
    app.async_io = true;
    app.select_instrument(1);
    app.import_sample_from(wav_path.clone());
    assert!(
        app.pending_sample_slot_import.is_some(),
        "async decode job started"
    );

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.pending_sample_slot_import.is_some() && std::time::Instant::now() < deadline {
        app.poll_background_io();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(
        app.pending_sample_slot_import.is_none(),
        "sample decode finished"
    );
    assert!(app.dialog.is_none(), "no error dialog: {:?}", app.dialog);
    let eng = app.lock();
    let ins = &eng.module.instruments[0];
    assert!(
        ins.samples.iter().any(|s| s.frames() > 0),
        "sample added into instrument slot"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
