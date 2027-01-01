//! GRID step editing, palettes, note picker, SID kits and page preview.

use super::*;

#[test]
fn space_on_grid_plays_and_pauses_page_preview_without_painting() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Grid;
    assert!(click_spot(&mut app, Action::GridCreateGroup(0)));
    app.grid.col = 0;
    app.grid.row = 0;
    let before = app.lock().module.patterns[0].cells.clone();

    // Space starts the GRID page preview (like F5) and never toggles the step.
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Pattern);
        assert!(eng.preview_grid_only);
        assert_eq!(eng.loop_rows, Some((0, 16)));
    }
    assert_eq!(app.lock().module.patterns[0].cells, before);
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(
            eng.playing && eng.paused,
            "second Space pauses the GRID preview"
        );
    }
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(
            eng.playing && !eng.paused && eng.preview_grid_only,
            "third Space resumes the GRID preview"
        );
    }
    app.execute_action(Action::Stop);
    assert_eq!(app.lock().module.patterns[0].cells, before);

    // Enter still paints/clears the cursor step.
    app.handle_keys(&[Key::Enter], false, false);
    {
        let eng = app.lock();
        let m = &eng.module;
        let ch = m.grids[0].channel_for_column(0);
        let cell = m.patterns[0].get(0, ch, m.channels);
        assert_eq!(cell.note, loomtrak_studio::grid::GRID_NOTE);
    }
    app.handle_keys(&[Key::Enter], false, false);
    assert_eq!(app.lock().module.patterns[0].cells, before);
}

#[test]
fn paging_grid_while_previewing_retargets_the_loop_to_the_new_page() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Grid;
    assert!(click_spot(&mut app, Action::GridCreateGroup(0)));

    // Space previews the visible page (page 1, rows 0..16).
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused && eng.preview_grid_only);
        assert_eq!(eng.loop_rows, Some((0, 16)));
        assert_eq!(eng.row, 0);
    }

    // Paging to page 2 while the preview runs moves the loop with the view.
    assert!(click_spot(&mut app, Action::GridPageNext));
    assert_eq!(app.grid.page, 1);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused && eng.preview_grid_only);
        assert_eq!(eng.loop_rows, Some((16, 32)));
        assert_eq!(eng.row, 16);
    }

    // Jump to page 4 (rows 48..64): Space now pauses/resumes page 4, not page 1.
    assert!(click_spot(&mut app, Action::GridPageNext));
    assert!(click_spot(&mut app, Action::GridPageNext));
    assert_eq!(app.grid.page, 3);
    {
        let eng = app.lock();
        assert_eq!(eng.loop_rows, Some((48, 64)));
        assert_eq!(eng.row, 48);
    }
    app.handle_keys(&[Key::Space], false, false);
    assert!(app.lock().paused);
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused && eng.preview_grid_only);
        assert_eq!(eng.loop_rows, Some((48, 64)));
    }

    // Paging while paused retargets and plays the newly shown page.
    app.handle_keys(&[Key::Space], false, false);
    assert!(app.lock().paused);
    assert!(click_spot(&mut app, Action::GridPagePrev));
    assert_eq!(app.grid.page, 2);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused && eng.preview_grid_only);
        assert_eq!(eng.loop_rows, Some((32, 48)));
        assert_eq!(eng.row, 32);
    }

    // With no preview active, paging only changes the visible page.
    app.execute_action(Action::Stop);
    assert!(click_spot(&mut app, Action::GridPagePrev));
    assert_eq!(app.grid.page, 1);
    {
        let eng = app.lock();
        assert!(!eng.playing);
        assert_eq!(eng.loop_rows, None);
    }
}

#[test]
fn paging_loom3_acid_grid_while_previewing_retargets_the_loop() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Grid;
    assert!(click_spot(&mut app, Action::GridCreateLoom3Acid));
    let acid_view = {
        let eng = app.lock();
        app.grid_acid_view_active(&eng.module)
    };
    assert!(acid_view, "Loom3 GRID opens in the horizontal ACID view");

    app.handle_keys(&[Key::Space], false, false);
    assert_eq!(app.lock().loop_rows, Some((0, 16)));

    // The acid view's < 3/4 > page buttons retarget the running preview.
    assert!(click_spot(&mut app, Action::GridPageNext));
    assert!(click_spot(&mut app, Action::GridPageNext));
    assert_eq!(app.grid.page, 2);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused && eng.preview_grid_only);
        assert_eq!(eng.loop_rows, Some((32, 48)));
        assert_eq!(eng.row, 32);
    }

    // Space pauses/resumes the page-3 loop rather than looping page 1.
    app.handle_keys(&[Key::Space], false, false);
    assert!(app.lock().paused);
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused && eng.preview_grid_only);
        assert_eq!(eng.loop_rows, Some((32, 48)));
    }
    app.execute_action(Action::Stop);
}

#[test]
fn space_on_grid_after_pausing_pattern_song_starts_grid_preview() {
    let mut app = make_app(build_demo_song());
    // Set up a GRID instrument first.
    app.screen = Screen::Grid;
    assert!(click_spot(&mut app, Action::GridCreateGroup(0)));
    // Switch to Pattern, play song, then pause it.
    app.execute_action(Action::Tab(Screen::Pattern));
    app.handle_keys(&[Key::Space], false, false);
    assert!(app.lock().playing && !app.lock().paused && !app.lock().preview_grid_only);
    app.handle_keys(&[Key::Space], false, false);
    assert!(app.lock().playing && app.lock().paused && !app.lock().preview_grid_only);

    // Switch back to GRID and press Space: must start GRID preview, not resume the song.
    app.execute_action(Action::Tab(Screen::Grid));
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert!(
            eng.preview_grid_only,
            "Space on GRID after pausing the song should start GRID preview"
        );
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Pattern);
        assert_eq!(eng.loop_rows, Some((0, 16)));
    }
}

#[test]
fn leaving_grid_preview_returns_pattern_f5_to_whole_song() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Grid;
    assert!(click_spot(&mut app, Action::GridCreateGroup(0)));
    app.handle_keys(&[Key::F5], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing && eng.preview_grid_only);
        assert_eq!(eng.loop_rows, Some((0, 16)));
    }

    // Suppress the page preview with Space (pause), then switch to Pattern:
    // switching away from GRID must end the grid-only page loop.
    app.handle_keys(&[Key::Space], false, false);
    assert!(app.lock().paused);
    app.handle_keys(&[Key::F2], false, false);
    assert_eq!(app.screen, Screen::Pattern);
    {
        let eng = app.lock();
        assert!(!eng.playing, "leaving GRID stops its page preview");
        assert!(!eng.paused);
        assert!(!eng.preview_grid_only);
        assert_eq!(eng.loop_rows, None);
        assert_eq!(eng.preview_grid_channels, None);
    }

    // Pattern Space/F5 now starts whole-song playback, not a page loop.
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Song);
        assert!(!eng.preview_grid_only);
        assert_eq!(eng.loop_rows, None);
        assert_eq!(eng.preview_channels, None);
    }
    app.handle_keys(&[Key::Space], false, false);
    assert!(app.lock().paused);
    app.handle_keys(&[Key::F8], false, false);
    app.handle_keys(&[Key::F5], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing);
        assert_eq!(eng.mode, loomtrak_studio::engine::PlayMode::Song);
        assert_eq!(eng.loop_rows, None);
        assert!(!eng.preview_grid_only);
    }
    app.execute_action(Action::Stop);

    // Clicking the Pattern tab (Action::Tab) also stops an active GRID
    // preview instead of carrying the page loop into Pattern.
    app.screen = Screen::Grid;
    app.handle_keys(&[Key::F5], false, false);
    assert!(app.lock().preview_grid_only);
    app.execute_action(Action::Tab(Screen::Pattern));
    {
        let eng = app.lock();
        assert!(!eng.playing);
        assert!(!eng.preview_grid_only);
        assert_eq!(eng.loop_rows, None);
    }
}

#[test]
fn space_after_creating_second_grid_previews_the_new_grid() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Grid;
    assert!(click_spot(&mut app, Action::GridCreateGroup(0)));
    assert_eq!(app.grid.index, 0);

    // Start then pause the first GRID's page preview with Space.
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing && eng.preview_grid_only);
        assert_eq!(eng.preview_grid_channels, Some((8, 12)));
    }
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing && eng.paused);
        assert_eq!(eng.preview_grid_channels, Some((8, 12)));
    }

    // Open setup and create a second GRID from SYNTH (appends CH13-15).
    assert!(click_spot(&mut app, Action::GridSetupOpen));
    assert!(click_spot(&mut app, Action::GridCreateGroup(1)));
    assert!(!app.grid.setup_mode);
    assert_eq!(app.grid.index, 1);
    {
        let eng = app.lock();
        assert_eq!(eng.module.grids.len(), 2);
        assert_eq!(eng.module.grids[1].name, "SYNTH");
        assert_eq!(eng.module.grids[1].base_channel, 12);
        assert!(
            !eng.playing && !eng.paused,
            "creating a new GRID stops the old GRID page preview"
        );
        assert!(!eng.preview_grid_only);
        assert_eq!(eng.preview_grid_channels, None);
        assert_eq!(eng.loop_rows, None);
    }

    // Space now previews the new GRID, not the previous one.
    app.handle_keys(&[Key::Space], false, false);
    {
        let eng = app.lock();
        assert!(eng.playing && !eng.paused);
        assert!(eng.preview_grid_only);
        assert_eq!(eng.preview_grid_channels, Some((12, 15)));
        assert_eq!(eng.loop_rows, Some((0, 16)));
    }

    // Switching active GRID also ends the old GRID's preview.
    app.handle_keys(&[Key::Tab], true, false);
    assert_eq!(app.grid.index, 0);
    {
        let eng = app.lock();
        assert!(!eng.playing);
        assert!(!eng.preview_grid_only);
        assert_eq!(eng.preview_grid_channels, None);
    }
}

#[test]
fn grid_default_kit_order_separate_channels_and_new_pattern() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Grid;
    assert!(click_spot(&mut app, Action::GridCreateKit(0)));
    {
        let eng = app.lock();
        let grid = eng.module.grids.first().expect("kit grid");
        assert_eq!(grid.name, "BOOM");
        assert_eq!(grid.columns.len(), 10);
        assert_eq!(eng.module.channels, 18);
        let kick_ins = grid.columns[0] as usize;
        let cymbal_ins = grid.columns[9] as usize;
        assert!(eng.module.instruments[kick_ins - 1].name.ends_with("Kick"));
        assert!(eng.module.instruments[cymbal_ins - 1]
            .name
            .ends_with("Cymbal"));
        let cg = eng
            .module
            .channel_groups
            .iter()
            .find(|g| g.name == "BOOM")
            .expect("BOOM channel group");
        assert_eq!((cg.start, cg.count), (8, 10));
        let ig = eng
            .module
            .instrument_groups
            .iter()
            .find(|g| g.name == "BOOM")
            .unwrap();
        assert_eq!(ig.count, 10);
        let mut lanes: Vec<usize> = (0..grid.columns.len())
            .map(|c| grid.channel_for_column(c))
            .collect();
        lanes.sort_unstable();
        lanes.dedup();
        assert_eq!(lanes.len(), 10, "each column owns its own channel");
    }
    // Toggling the BOOM channel group in Pattern view keeps its header and
    // newly expanded member lanes in the viewport, with the cursor visible.
    let gi = app
        .lock()
        .module
        .channel_groups
        .iter()
        .position(|g| g.name == "BOOM")
        .unwrap();
    app.screen = Screen::Pattern;
    app.set_pattern_channel_scroll(1);
    app.toggle_channel_group(gi);
    assert!(app.lock().module.channel_groups[gi].collapsed);
    {
        let eng = app.lock();
        let lanes = eng.module.pattern_lanes();
        let h = lanes
            .iter()
            .position(|l| *l == PatternLane::Group(gi))
            .unwrap();
        assert!(h >= app.scroll_channel && h < app.scroll_channel + PAT_VISIBLE_CHANNELS);
        let visible = eng
            .module
            .visible_channels_in_lane_window(app.scroll_channel, PAT_VISIBLE_CHANNELS);
        assert!(visible.contains(&app.cursor_channel));
    }
    app.toggle_channel_group(gi);
    assert!(!app.lock().module.channel_groups[gi].collapsed);
    {
        let eng = app.lock();
        let lanes = eng.module.pattern_lanes();
        // Expanded groups own no lane: keep the first member column visible.
        assert!(!lanes.contains(&PatternLane::Group(gi)));
        let h = lanes
            .iter()
            .position(|l| matches!(l, PatternLane::Channel(c) if *c == 8))
            .expect("first BOOM member lane");
        assert!(
            h >= app.scroll_channel && h < app.scroll_channel + PAT_VISIBLE_CHANNELS,
            "first member column should be visible (h={h}, scroll={}, lanes={})",
            app.scroll_channel,
            lanes.len()
        );
        let visible = eng
            .module
            .visible_channels_in_lane_window(app.scroll_channel, PAT_VISIBLE_CHANNELS);
        assert!(visible.contains(&app.cursor_channel));
    }
    // Same check when collapsing from a viewport deep inside the group.
    app.set_pattern_channel_scroll(8);
    app.toggle_channel_group(gi);
    assert!(app.lock().module.channel_groups[gi].collapsed);
    app.toggle_channel_group(gi);
    assert!(!app.lock().module.channel_groups[gi].collapsed);
    {
        let eng = app.lock();
        let lanes = eng.module.pattern_lanes();
        let h = lanes
            .iter()
            .position(|l| matches!(l, PatternLane::Channel(c) if *c == 8))
            .expect("first BOOM member lane");
        assert!(h >= app.scroll_channel && h < app.scroll_channel + PAT_VISIBLE_CHANNELS);
        let visible = eng
            .module
            .visible_channels_in_lane_window(app.scroll_channel, PAT_VISIBLE_CHANNELS);
        assert!(visible.contains(&app.cursor_channel));
    }
    app.screen = Screen::Grid;
    let before_patterns = app.lock().module.patterns.len();
    assert!(click_spot(&mut app, Action::NewPattern));
    assert_eq!(app.lock().module.patterns.len(), before_patterns + 1);
    assert_eq!(app.selected_order, 1);
    assert_eq!(app.screen, Screen::Grid);
}

#[test]
fn grid_delete_key_clears_step_or_selected_block_not_column() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Grid;
    assert!(click_spot(&mut app, Action::GridCreateGroup(0)));
    let cols_before = app.lock().module.grids[0].columns.len();
    let ch0 = app.lock().module.grids[0].channel_for_column(0);

    // Enter/click adds a note, Delete clears the cursor step and keeps columns.
    assert!(click_spot(&mut app, Action::GridStep(0, 0)));
    {
        let eng = app.lock();
        assert_eq!(
            eng.module.patterns[0].get(0, ch0, eng.module.channels).note,
            49
        );
    }
    app.grid.col = 0;
    app.grid.row = 0;
    app.grid.sel = None;
    app.handle_keys(&[Key::Delete], false, false);
    {
        let eng = app.lock();
        assert_eq!(
            eng.module.patterns[0].get(0, ch0, eng.module.channels).note,
            0
        );
        assert_eq!(eng.module.grids[0].columns.len(), cols_before);
    }
    assert!(app.status_message().unwrap_or("").contains("cleared"));
    // Undo brings the step back.
    app.do_undo();
    {
        let eng = app.lock();
        assert_eq!(
            eng.module.patterns[0].get(0, ch0, eng.module.channels).note,
            49
        );
    }

    // Backspace clears every lit step inside a selected block as one undo.
    assert!(click_spot(&mut app, Action::GridStep(0, 2)));
    assert!(click_spot(&mut app, Action::GridStep(1, 2)));
    app.grid.col = 0;
    app.grid.row = 2;
    app.grid.sel = Some(GridSelection {
        anchor_col: 0,
        anchor_row: 2,
        col: 1,
        row: 2,
    });
    app.handle_keys(&[Key::Backspace], false, false);
    {
        let eng = app.lock();
        // Row 0 is outside the selected block and stays lit.
        assert_eq!(
            eng.module.patterns[0].get(0, ch0, eng.module.channels).note,
            49
        );
        assert_eq!(
            eng.module.patterns[0].get(2, ch0, eng.module.channels).note,
            0
        );
        let ch1 = eng.module.grids[0].channel_for_column(1);
        assert_eq!(
            eng.module.patterns[0].get(2, ch1, eng.module.channels).note,
            0
        );
        assert_eq!(eng.module.grids[0].columns.len(), cols_before);
    }
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Cleared 2 GRID steps in selection"));
    app.do_undo();
    {
        let eng = app.lock();
        assert_eq!(
            eng.module.patterns[0].get(0, ch0, eng.module.channels).note,
            49
        );
        assert_eq!(
            eng.module.patterns[0].get(2, ch0, eng.module.channels).note,
            49
        );
    }
}

#[test]
fn grid_velocity_note_root_latch_and_clipboard_expression() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Grid;
    assert!(click_spot(&mut app, Action::GridCreateGroup(0)));
    let (ch0, ins0) = {
        let eng = app.lock();
        let grid = eng.module.grids.first().unwrap();
        (grid.channel_for_column(0), grid.columns[0])
    };
    // Velocity: toggle step on then lower its level with '-' (2 -> 6/8).
    assert!(click_spot(&mut app, Action::GridStep(0, 0)));
    app.handle_keys(&[Key::Minus, Key::Minus], false, false);
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(0, ch0, eng.module.channels);
        assert_eq!(
            loomtrak_studio::grid::read_step_velocity(&eng.module, 0, 0, 0, 0, 0),
            Some(6)
        );
        assert_eq!(cell.volume, loomtrak_studio::grid::velocity_byte(6));
        assert_eq!(cell.instrument, ins0);
        assert_eq!(cell.note, loomtrak_studio::grid::GRID_NOTE);
    }
    assert!(app.status_message().unwrap_or("").contains("velocity 6/8"));
    // A further press at no change / off cell gives helpful status.
    app.grid.col = 2;
    app.grid.row = 3;
    app.handle_keys(&[Key::Minus], false, false);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Turn a step on first"));

    // Piano note entry writes a real note into the cursor step while keeping
    // the step's velocity; Q at octave 4 is C-5 (note 61).
    app.grid.col = 0;
    app.grid.row = 0;
    app.handle_keys(&[Key::Q], false, false);
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(0, ch0, eng.module.channels);
        assert_eq!(cell.note, 61);
        assert_eq!(cell.volume, loomtrak_studio::grid::velocity_byte(6));
        assert_eq!(cell.instrument, ins0);
    }
    assert!(app.status_message().unwrap_or("").contains("C-5"));
    // '['/' ]' change the note-entry octave.
    app.handle_keys(&[Key::LeftBracket], false, false);
    assert_eq!(app.octave, 3);
    app.handle_keys(&[Key::RightBracket], false, false);
    assert_eq!(app.octave, 4);

    // ROOT latch: click ROOT, lower octave, press Z -> C-3 (note 37) becomes
    // column 1's root; existing hits keep their note and new clicks use it.
    assert!(click_spot(&mut app, Action::GridColumnRoot));
    assert!(app.grid.note_latch);
    app.handle_keys(&[Key::LeftBracket, Key::Z], false, false);
    assert!(!app.grid.note_latch);
    assert_eq!(app.octave, 3);
    {
        let eng = app.lock();
        assert_eq!(eng.module.grids.first().unwrap().root_note(0), 37);
        assert_eq!(
            eng.module.patterns[0].get(0, ch0, eng.module.channels).note,
            61
        );
    }
    app.handle_keys(&[Key::RightBracket], false, false);
    assert_eq!(app.octave, 4);
    assert!(click_spot(&mut app, Action::GridStep(0, 1)));
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(1, ch0, eng.module.channels);
        assert_eq!(cell.note, 37);
        assert_eq!(eng.module.grids.first().unwrap().root_note(0), 37);
    }

    // Copy the 1-col x 2-step block and paste it into column 2: source note,
    // instrument (paint color) and velocity travel with the beat.
    app.grid.sel = Some(GridSelection {
        anchor_col: 0,
        anchor_row: 0,
        col: 0,
        row: 1,
    });
    app.handle_keys(&[Key::C], false, true);
    app.grid.col = 1;
    app.grid.row = 0;
    app.handle_keys(&[Key::V], false, true);
    {
        let eng = app.lock();
        let m = &eng.module;
        let c0 = m.patterns[0].get(0, ch0 + 1, m.channels);
        assert_eq!(c0.note, 61);
        assert_eq!(c0.instrument, ins0);
        assert_eq!(c0.volume, loomtrak_studio::grid::velocity_byte(6));
        let c1 = m.patterns[0].get(1, ch0 + 1, m.channels);
        assert_eq!(c1.note, 37);
        assert_eq!(c1.instrument, ins0);
        assert_eq!(
            loomtrak_studio::grid::read_step_velocity(m, 0, 0, 1, 0, 1),
            Some(8)
        );
    }
    // Selection now spans the pasted block: '-' lowers both lit steps at once.
    app.handle_keys(&[Key::Minus], false, false);
    {
        let eng = app.lock();
        assert_eq!(
            loomtrak_studio::grid::read_step_velocity(&eng.module, 0, 0, 1, 0, 0),
            Some(5)
        );
        assert_eq!(
            loomtrak_studio::grid::read_step_velocity(&eng.module, 0, 0, 1, 0, 1),
            Some(7)
        );
    }
    // One undo restores both velocity bytes from the bulk adjustment.
    app.do_undo();
    {
        let eng = app.lock();
        assert_eq!(
            loomtrak_studio::grid::read_step_velocity(&eng.module, 0, 0, 1, 0, 0),
            Some(6)
        );
        assert_eq!(
            loomtrak_studio::grid::read_step_velocity(&eng.module, 0, 0, 1, 0, 1),
            Some(8)
        );
    }
}

#[test]
fn grid_rhythm_transform_shortcuts_duplicate_and_undo() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Grid;
    assert!(click_spot(&mut app, Action::GridCreateGroup(0)));
    assert!(click_spot(&mut app, Action::GridStep(0, 0)));
    assert!(click_spot(&mut app, Action::GridStep(1, 2)));
    app.grid.sel = Some(GridSelection {
        anchor_col: 0,
        anchor_row: 0,
        col: 1,
        row: 3,
    });
    let hits = |app: &App, page: usize| -> Vec<(usize, usize)> {
        let eng = app.lock();
        let mut out = Vec::new();
        for col in 0..2 {
            for step in 0..4 {
                if loomtrak_studio::grid::read_step(&eng.module, 0, 0, col, page, step) {
                    out.push((col, step));
                }
            }
        }
        out
    };
    assert_eq!(hits(&app, 0), vec![(0, 0), (1, 2)]);

    // Ctrl+Down rotates later (down) by one step; Ctrl+Up reverses it.
    app.handle_keys(&[Key::Down], false, true);
    assert_eq!(hits(&app, 0), vec![(0, 1), (1, 3)]);
    app.handle_keys(&[Key::Up], false, true);
    assert_eq!(hits(&app, 0), vec![(0, 0), (1, 2)]);

    // F flips the block vertically (time mirror).
    app.handle_keys(&[Key::F], false, false);
    assert_eq!(hits(&app, 0), vec![(0, 3), (1, 1)]);
    // O inverts the 2x4 block: the 6 off steps become on, 2 on become off.
    app.handle_keys(&[Key::O], false, false);
    assert_eq!(
        hits(&app, 0),
        vec![(0, 0), (0, 1), (0, 2), (1, 0), (1, 2), (1, 3)]
    );
    // Ctrl+Right mirrors columns inside the block.
    app.handle_keys(&[Key::Right], false, true);
    assert_eq!(
        hits(&app, 0),
        vec![(0, 0), (0, 2), (0, 3), (1, 0), (1, 1), (1, 2)]
    );
    // Ctrl+D duplicates the block to page 2, switches page, selects the copy.
    app.handle_keys(&[Key::D], false, true);
    assert_eq!(app.grid.page, 1);
    assert_eq!(app.grid.sel.unwrap().bounds(), (0, 1, 0, 3));
    assert_eq!(hits(&app, 1), hits(&app, 0));
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Duplicated GRID block to page 2"));
    // Undo removes the duplicated page block in one step.
    app.do_undo();
    assert!(hits(&app, 1).is_empty());
    assert!(!hits(&app, 0).is_empty());
}

#[test]
fn grid_kit_grows_channels_when_song_uses_all_32_xm_channels() {
    let m = Module::new(32);
    let mut app = make_app(m);
    app.screen = Screen::Grid;
    app.execute_action(Action::GridCreateKit(0));
    {
        let eng = app.lock();
        let grid = eng.module.grids.first().expect("BOOM grid");
        assert_eq!(grid.name, "BOOM");
        assert_eq!(grid.columns.len(), 10);
        assert_eq!(grid.base_channel, 32);
        assert_eq!(eng.module.channels, 42);
    }
    assert!(app.grid.setup_error.is_none());
    assert!(app.status_message().unwrap_or("").contains("BOOM"));
}

#[test]
fn grid_kit_setup_shows_inline_error_for_overlapping_target() {
    let mut m = Module::new(32);
    m.grids.push(GridDevice {
        name: "BIG".into(),
        base_channel: 0,
        columns: vec![1; 24],
        notes: vec![DEFAULT_GRID_NOTE; 24],
        scale_root: 0,
        scale: 0,
    });
    let mut app = make_app(m);
    app.screen = Screen::Grid;
    app.execute_action(Action::GridSetupOpen);
    app.grid.target_channel = Some(0);
    app.execute_action(Action::GridCreateKit(0));
    let err = app.grid.setup_error.clone().expect("inline setup error");
    assert!(err.contains("overlaps"), "{err}");
    assert_eq!(app.lock().module.grids.len(), 1);
    // Adjusting the target clears a stale error.
    app.execute_action(Action::GridTargetAuto);
    assert!(app.grid.setup_error.is_none());
}
