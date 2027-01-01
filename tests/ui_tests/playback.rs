//! Transport, song/pattern playback, follow, jam and visualizer.

use super::*;

#[test]
fn space_plays_like_f5_and_ctrl_space_toggles_edit_mode() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Pattern;
    assert!(!app.pattern.edit_mode);

    // Plain Space starts playback without enabling EDIT; while playing it
    // pauses in place and the next press resumes from the same position.
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Song);
    }
    assert!(!app.pattern.edit_mode, "Space must not toggle edit mode");
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing && eng.paused, "second Space pauses playback");
    }
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(
            eng.playing && !eng.paused,
            "third Space resumes from the same position"
        );
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Song);
    }
    app.execute_action(Action::Stop);

    // Ctrl+Space toggles EDIT on and off.
    app.handle_keys(&[Key::Space], false, true);
    assert!(app.pattern.edit_mode);
    app.handle_keys(&[Key::Space], false, true);
    assert!(!app.pattern.edit_mode);

    // Space follows F5's selection-loop path when Loop? is armed.
    app.pattern.sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 0,
        row: 1,
        ch: 0,
    });
    app.pattern.sel_loop = true;
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Pattern);
        assert_eq!(eng.preview_channels, Some((0, 1)));
        assert_eq!(eng.loop_rows, Some((0, 2)));
    }
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing && eng.paused, "Space pauses the selection loop");
    }
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(
            eng.playing && !eng.paused,
            "next Space resumes the selection loop"
        );
    }
    app.execute_action(Action::Stop);

    // F5 remains an alias for the same transport action.
    app.execute_action(Action::PlaySong);
    {
        let eng = app.lock();
        assert!(eng.playing);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Pattern);
    }
    app.execute_action(Action::Stop);
}

#[test]
fn shift_space_restarts_pattern_selection_loop_and_grid_from_start() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Pattern;

    // Start the song, move away from the start and pause mid-song.
    app.handle_keys(&[Key::Space], false, false);
    {
        let mut eng = app.lock();
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Song);
        eng.row = 12;
        eng.paused = true;
    }
    // Shift+Space restarts the *current pattern* from row 0 (Pattern mode,
    // not paused, not EDIT).
    app.handle_keys(&[Key::Space], true, false);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Pattern);
        assert_eq!(eng.row, 0);
        assert_eq!(eng.pattern_index, app.current_pattern_index(&eng.module));
    }
    assert!(!app.pattern.edit_mode, "Shift+Space must not toggle EDIT");
    // Restarting while already playing mid-pattern also returns to row 0.
    app.lock().row = 7;
    app.handle_keys(&[Key::Space], true, false);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert_eq!(eng.row, 0);
    }
    app.execute_action(Action::Stop);

    // With Loop? armed, Shift+Space restarts the selection loop at its first row.
    app.pattern.sel = Some(PatternSelection {
        anchor_row: 4,
        anchor_ch: 1,
        row: 6,
        ch: 2,
    });
    app.pattern.sel_loop = true;
    app.handle_keys(&[Key::Space], true, false);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Pattern);
        assert_eq!(eng.row, 4);
        assert_eq!(eng.preview_channels, Some((1, 3)));
        assert_eq!(eng.loop_rows, Some((4, 7)));
    }
    app.lock().row = 6;
    app.handle_keys(&[Key::Space], true, false);
    assert_eq!(app.lock().row, 4);
    app.execute_action(Action::Stop);
    app.pattern.sel = None;
    app.pattern.sel_loop = false;

    // On GRID, Shift+Space restarts the current page preview from step 0.
    app.execute_action(Action::Tab(Screen::Grid));
    app.create_grid_from_kit(0);
    app.grid.page = 0;
    app.handle_keys(&[Key::Space], true, false);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert!(eng.preview_grid_only);
        assert_eq!(eng.row, 0);
    }
    {
        let mut eng = app.lock();
        eng.row = 5;
        eng.paused = true;
    }
    app.handle_keys(&[Key::Space], true, false);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert!(eng.preview_grid_only);
        assert_eq!(eng.row, 0);
    }
    app.execute_action(Action::Stop);
}

#[test]
fn jam_pages_navigation_with_many_orders() {
    let mut m = build_demo_song();
    m.orders = (0..70).map(|i| (i % m.patterns.len()) as u16).collect();
    let mut app = make_app(m);
    app.execute_action(Action::Tab(Screen::Jam));
    assert_eq!(app.jam.page, 0);
    assert_eq!(app.jam_page_count(70), 2);
    app.execute_action(Action::JamPageNext);
    assert_eq!(app.jam.page, 1);
    // The second page exposes clips 40..69.
    assert!(click_spot(&mut app, Action::JamClip(65)));
    assert_eq!(app.lock().song_pos, 65);
    app.execute_action(Action::JamPagePrev);
    assert_eq!(app.jam.page, 0);
    app.execute_action(Action::Stop);
}

#[test]
fn pause_button_and_keys_freeze_and_resume_transport() {
    let mut app = make_app(build_demo_song());
    app.execute_action(Action::PlaySong);
    assert!(app.lock().playing && !app.lock().paused);

    // Top-bar PAUSE button pauses and turns into RESUME.
    assert!(click_spot(&mut app, Action::PauseResume));
    assert!(app.lock().paused);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("press Space to resume"));
    assert!(click_spot(&mut app, Action::PauseResume));
    assert!(!app.lock().paused);

    // P and Pause keys toggle pause while preserving the playing transport.
    app.handle_keys(&[Key::P], false, false);
    assert!(app.lock().paused && app.lock().playing);
    app.handle_keys(&[Key::P], false, false);
    assert!(!app.lock().paused);
    app.handle_keys(&[Key::Pause], false, false);
    assert!(app.lock().paused);

    // Restarting playback clears pause; stopping also clears it.
    app.execute_action(Action::PlaySong);
    assert!(!app.lock().paused && app.lock().playing);
    app.handle_keys(&[Key::P], false, false);
    assert!(app.lock().paused);
    app.execute_action(Action::Stop);
    assert!(!app.lock().paused && !app.lock().playing);

    // Pausing while stopped is a no-op with a helpful status message.
    app.handle_keys(&[Key::P], false, false);
    assert!(!app.lock().paused);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Nothing is playing"));
}

#[test]
fn tab_switch_keeps_song_and_selection_loop_playing() {
    // Full song playback continues across a VIS tab click without restarting.
    let mut app = make_app(build_demo_song());
    app.execute_action(Action::PlaySong);
    let mut buf = vec![0.0f32; 2 * 1024];
    for _ in 0..30 {
        app.lock().render(&mut buf);
    }
    let before = {
        let eng = app.lock();
        (
            eng.playing,
            eng.mode,
            eng.song_pos,
            eng.row,
            eng.elapsed_seconds,
            eng.total_ticks,
        )
    };
    assert!(click_spot(&mut app, Action::Tab(Screen::Visualizer)));
    assert_eq!(app.screen, Screen::Visualizer);
    let after = {
        let eng = app.lock();
        (
            eng.playing,
            eng.mode,
            eng.song_pos,
            eng.row,
            eng.elapsed_seconds,
            eng.total_ticks,
        )
    };
    assert_eq!(after, before, "choosing VIS must not restart the song");
    for _ in 0..10 {
        app.lock().render(&mut buf);
    }
    let later = {
        let eng = app.lock();
        (eng.playing, eng.total_ticks, eng.elapsed_seconds)
    };
    assert!(later.0);
    assert!(later.1 > before.5);
    assert!(later.2 > before.4);
    app.execute_action(Action::Stop);

    // A selection-block preview loop also keeps playing across tab switches.
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Pattern;
    app.pattern.sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 0,
        row: 2,
        ch: 2,
    });
    app.pattern.sel_loop = true;
    app.handle_keys(&[Key::F5], false, false);
    let sel_before = app.pattern.sel;
    {
        let mut eng = app.lock();
        assert!(eng.playing);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Pattern);
        assert_eq!(eng.preview_channels, Some((0, 3)));
        assert_eq!(eng.loop_rows, Some((0, 3)));
        eng.render(&mut buf);
    }
    assert!(click_spot(&mut app, Action::Tab(Screen::Visualizer)));
    {
        let mut eng = app.lock();
        assert!(eng.playing, "VIS tab must not stop the selection loop");
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Pattern);
        assert_eq!(eng.preview_channels, Some((0, 3)));
        assert_eq!(eng.loop_rows, Some((0, 3)));
        eng.render(&mut buf);
    }
    assert_eq!(app.pattern.sel, sel_before);
    assert!(app.pattern.sel_loop);
    app.execute_action(Action::Stop);
}

#[test]
fn order_double_click_jumps_playback_while_playing() {
    let mut app = make_app(build_demo_song());
    let orders = app.lock().module.orders.len();
    assert!(orders >= 3);

    // Stopped: double-click only selects (no playback starts).
    app.execute_action(Action::OrderSelect(2));
    app.execute_action(Action::OrderSelect(2));
    assert_eq!(app.selected_order, 2);
    assert!(!app.lock().playing);

    // Song mode: single click selects + pauses follow; second click jumps.
    // Use real hotspot clicks here to exercise the mouse path.
    app.execute_action(Action::PlaySong);
    assert!(app.lock().playing);
    assert!(click_spot(&mut app, Action::OrderSelect(2)));
    assert_eq!(app.selected_order, 2);
    assert!(!app.pattern.follow_playback);
    assert!(app.status_message().unwrap_or("").contains("dbl-click"));
    assert_eq!(app.lock().song_pos, 0);
    assert!(click_spot(&mut app, Action::OrderSelect(2)));
    assert!(app.pattern.follow_playback);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Song);
        assert_eq!(eng.song_pos, 2);
        assert_eq!(eng.row, 0);
    }
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Jumped to order 02"));

    // Pattern loop mode: double-click switches the looped pattern.
    app.execute_action(Action::PlayPattern);
    assert_eq!(app.lock().mode, loomtrak_studio::engine::PlayMode::Pattern);
    let want_pat = app.lock().module.pattern_for_order(1);
    app.execute_action(Action::OrderSelect(1));
    app.execute_action(Action::OrderSelect(1));
    {
        let eng = app.lock();
        assert!(eng.playing);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Pattern);
        assert_eq!(eng.pattern_index, want_pat);
        assert_eq!(eng.row, 0);
    }
    assert_eq!(app.selected_order, 1);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Looping pattern"));

    // Jam mode: double-click launches that slot.
    {
        let arc = std::sync::Arc::clone(&app.engine);
        let mut eng = arc.lock().unwrap();
        eng.play_jam(0);
    }
    app.execute_action(Action::OrderSelect(2));
    app.execute_action(Action::OrderSelect(2));
    {
        let eng = app.lock();
        assert!(eng.playing);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Jam);
        assert_eq!(eng.song_pos, 2);
    }

    // Paused playback: double-click selects but does not jump.
    app.execute_action(Action::PlaySong);
    app.execute_action(Action::PauseResume);
    assert!(app.lock().paused);
    app.execute_action(Action::OrderSelect(1));
    app.execute_action(Action::OrderSelect(1));
    assert!(app.lock().paused);
    assert_eq!(app.lock().song_pos, 0);
    assert_eq!(app.selected_order, 1);
}

#[test]
fn selection_loop_toggle_activates_immediately_and_play_pattern_honors_it() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Pattern;
    app.pattern.sel = Some(PatternSelection {
        anchor_row: 4,
        anchor_ch: 0,
        row: 11,
        ch: 1,
    });

    // Toggling Loop? while stopped arms it; PlayPattern then loops the selection.
    app.execute_action(Action::ToggleSelectionLoop);
    assert!(app.pattern.sel_loop);
    assert!(!app.lock().playing);
    app.execute_action(Action::PlayPattern);
    {
        let eng = app.lock();
        assert!(eng.playing);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Pattern);
        assert_eq!(eng.loop_rows, Some((4, 12)));
        assert_eq!(eng.preview_channels, Some((0, 2)));
        assert_eq!(eng.row, 4);
    }

    // Disarming Loop? while looping stops the selection preview.
    app.execute_action(Action::ToggleSelectionLoop);
    assert!(!app.pattern.sel_loop);
    assert!(!app.lock().playing);

    // Toggling Loop? while full song playback is already running switches
    // immediately into the selection loop so the playhead cannot pass through.
    app.execute_action(Action::PlaySong);
    assert_eq!(app.lock().loop_rows, None);
    app.execute_action(Action::ToggleSelectionLoop);
    {
        let eng = app.lock();
        assert!(eng.playing);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Pattern);
        assert_eq!(eng.loop_rows, Some((4, 12)));
        assert_eq!(eng.preview_channels, Some((0, 2)));
        assert_eq!(eng.row, 4);
    }
    app.execute_action(Action::Stop);

    // Pausing full song, selecting + arming Loop?, then resuming with Space/PauseResume
    // must enter the selection loop instead of resuming past the selected rows.
    app.pattern.sel = None;
    app.pattern.sel_loop = false;
    app.execute_action(Action::PlaySong);
    app.execute_action(Action::PauseResume);
    assert!(app.lock().paused);
    app.pattern.sel = Some(PatternSelection {
        anchor_row: 4,
        anchor_ch: 0,
        row: 11,
        ch: 1,
    });
    app.execute_action(Action::ToggleSelectionLoop);
    assert!(app.pattern.sel_loop);
    assert!(app.lock().paused);
    app.execute_action(Action::PauseResume);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Pattern);
        assert_eq!(eng.loop_rows, Some((4, 12)));
        assert_eq!(eng.preview_channels, Some((0, 2)));
        assert_eq!(eng.row, 4);
    }

    // Pause/resume while already inside that exact selection loop keeps looping.
    app.execute_action(Action::PauseResume);
    assert!(app.lock().paused);
    app.execute_action(Action::PauseResume);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert_eq!(eng.loop_rows, Some((4, 12)));
        assert_eq!(eng.preview_channels, Some((0, 2)));
    }
    app.execute_action(Action::Stop);
}
