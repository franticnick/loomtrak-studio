//! Arranger lanes, deck orders, channel groups and instrument groups.

use super::*;

#[test]
fn deck_order_panel_quick_controls_work_on_pattern_screen() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Pattern;
    let start_orders = app.lock().module.orders.len();
    let start_patterns = app.lock().module.patterns.len();
    assert_eq!(app.selected_order, 0);

    // + inserts a copy of the selected order right after it.
    assert!(click_spot(&mut app, Action::OrderAdd));
    assert_eq!(app.lock().module.orders.len(), start_orders + 1);
    assert_eq!(app.selected_order, 1);

    // P-/P+ reassign the selected order's pattern.
    let orig_pat = app.lock().module.orders[1];
    assert!(click_spot(&mut app, Action::OrderPatternInc));
    let inc_pat = app.lock().module.orders[1];
    assert_ne!(inc_pat, orig_pat);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains(&format!("Order 01 assigned pattern {:02X}", inc_pat)));
    assert!(click_spot(&mut app, Action::OrderPatternDec));
    assert_eq!(app.lock().module.orders[1], orig_pat);

    // N creates a new empty pattern and inserts an order pointing at it.
    assert!(click_spot(&mut app, Action::NewPattern));
    assert_eq!(app.lock().module.patterns.len(), start_patterns + 1);
    assert_eq!(app.lock().module.orders.len(), start_orders + 2);
    assert_eq!(app.selected_order, 2);
    assert_eq!(app.lock().module.orders[2] as usize, start_patterns);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Created pattern"));

    // - removes the selected order.
    assert!(click_spot(&mut app, Action::OrderRemove));
    assert_eq!(app.lock().module.orders.len(), start_orders + 1);
}

#[test]
fn orders_and_song_settings_actions() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Orders;
    let start_orders = app.lock().module.orders.len();
    app.execute_action(Action::OrderAdd);
    assert_eq!(app.lock().module.orders.len(), start_orders + 1);
    assert_eq!(app.selected_order, 1);
    let old_pat = app.lock().module.orders[1];
    app.execute_action(Action::OrderPatternInc);
    assert_ne!(app.lock().module.orders[1], old_pat);
    app.execute_action(Action::OrderPatternDec);
    assert_eq!(app.lock().module.orders[1], old_pat);
    app.execute_action(Action::OrderRemove);
    assert_eq!(app.lock().module.orders.len(), start_orders);
    // Move the selected order (index 1) up, then back down.
    let orders_before = app.lock().module.orders.clone();
    assert_eq!(app.selected_order, 1);
    app.execute_action(Action::OrderMoveUp);
    assert_eq!(app.selected_order, 0);
    assert_eq!(app.lock().module.orders[0], orders_before[1]);
    assert_eq!(app.lock().module.orders[1], orders_before[0]);
    app.execute_action(Action::OrderMoveDown);
    assert_eq!(app.selected_order, 1);
    assert_eq!(app.lock().module.orders, orders_before);

    let bpm = app.lock().module.bpm;
    app.execute_action(Action::BpmInc);
    assert_eq!(app.lock().module.bpm, bpm + 1);
    app.execute_action(Action::BpmDec);
    assert_eq!(app.lock().module.bpm, bpm);
    let speed = app.lock().module.speed;
    app.execute_action(Action::SpeedDec);
    assert_eq!(app.lock().module.speed, speed - 1);
    app.execute_action(Action::SpeedInc);

    // Add a new pattern; should append an order pointing to it.
    let pats = app.lock().module.patterns.len();
    let orders = app.lock().module.orders.len();
    app.execute_action(Action::NewPattern);
    assert_eq!(app.lock().module.patterns.len(), pats + 1);
    assert_eq!(app.lock().module.orders.len(), orders + 1);
    assert_eq!(app.lock().module.orders[app.selected_order] as usize, pats);

    // Rows stepper changes selected pattern's row count by 4.
    let before_rows = app.lock().module.patterns[pats].rows;
    app.execute_action(Action::RowsInc);
    assert_eq!(app.lock().module.patterns[pats].rows, before_rows + 4);
    app.execute_action(Action::RowsDec);
    assert_eq!(app.lock().module.patterns[pats].rows, before_rows);

    // Toggle frequency table.
    let lin = app.lock().module.linear();
    app.execute_action(Action::ToggleLinear);
    assert_eq!(app.lock().module.linear(), !lin);
    app.execute_action(Action::ToggleLinear);

    // Changing channels resizes all patterns.
    let channels_before = app.lock().module.channels;
    app.execute_action(Action::ChanInc);
    let eng = app.lock();
    assert_eq!(eng.module.channels, channels_before + 1);
    assert_eq!(
        eng.module.patterns[0].cells.len(),
        eng.module.patterns[0].rows * (channels_before + 1)
    );
}

#[test]
fn instrument_group_delete_works_from_sidebar_focus_and_minus_button() {
    let mut app = make_app(Module::new(8));
    app.text_callback_active = true;
    app.select_instrument(2);
    app.extend_instrument_selection(3);
    app.handle_keys(&[Key::G], false, true);
    assert_eq!(app.lock().module.instrument_groups.len(), 1);

    // Click the group header while on Pattern, then press Delete: the focused
    // instrument list removes the group instead of editing the pattern.
    app.screen = Screen::Pattern;
    app.pattern.edit_mode = false;
    assert!(click_spot(&mut app, Action::InstrumentGroupSelect(0)));
    app.instrument_list_focus = true;
    assert_eq!(app.selected_instrument_group, Some(0));
    app.handle_keys(&[Key::Delete], false, false);
    assert!(app.lock().module.instrument_groups.is_empty());
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Ungrouped 'GROUP 1'"));
    app.do_undo();
    assert_eq!(app.lock().module.instrument_groups.len(), 1);

    // Same on the GRID screen.
    app.screen = Screen::Grid;
    assert!(click_spot(&mut app, Action::InstrumentGroupSelect(0)));
    app.instrument_list_focus = true;
    app.handle_keys(&[Key::Delete], false, false);
    assert!(app.lock().module.instrument_groups.is_empty());
    app.do_undo();
    assert_eq!(app.lock().module.instrument_groups.len(), 1);

    // The sidebar '-' button removes the selected group too (no instrument
    // remove confirmation; instruments keep their slots).
    app.screen = Screen::Pattern;
    assert!(click_spot(&mut app, Action::InstrumentGroupSelect(0)));
    assert!(click_spot(&mut app, Action::RemoveInstrument));
    assert!(app.lock().module.instrument_groups.is_empty());
    assert!(app.dialog.is_none());
    assert_eq!(app.lock().module.instruments.len(), MAX_INSTRUMENTS);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Ungrouped 'GROUP 1'"));
    app.do_undo();
    assert_eq!(app.lock().module.instrument_groups.len(), 1);
}

#[test]
fn instrument_group_header_double_click_renames_from_any_screen() {
    let mut app = make_app(Module::new(8));
    app.screen = Screen::Instrument;
    app.select_instrument(2);
    app.extend_instrument_selection(3);
    app.handle_keys(&[Key::G], false, true);
    assert_eq!(app.lock().module.instrument_groups.len(), 1);
    assert_eq!(app.lock().module.instrument_groups[0].name, "GROUP 1");

    // Double-click works directly from the sidebar on the Pattern screen,
    // without switching to F3 or using the R shortcut.
    app.screen = Screen::Pattern;
    app.dialog = None;
    assert!(click_spot(&mut app, Action::InstrumentGroupSelect(0)));
    assert_eq!(app.selected_instrument_group, Some(0));
    assert!(app.dialog.is_none());
    assert!(app.status_message().unwrap_or("").contains("dbl-click"));

    assert!(click_spot(&mut app, Action::InstrumentGroupSelect(0)));
    if let Some(Dialog::Prompt { value, action, .. }) = app.dialog.as_mut() {
        match action {
            PromptAction::RenameInstrumentGroup(i) => assert_eq!(*i, 0),
            _ => panic!("expected rename instrument group prompt"),
        }
        *value = "DRUMS".into();
    } else {
        panic!("expected rename prompt from header double-click");
    }
    app.commit_prompt();
    assert_eq!(app.lock().module.instrument_groups[0].name, "DRUMS");
    app.do_undo();
    assert_eq!(app.lock().module.instrument_groups[0].name, "GROUP 1");
    app.do_redo();
    assert_eq!(app.lock().module.instrument_groups[0].name, "DRUMS");

    // Double-clicking the collapse arrow only toggles; it never renames.
    let before = app.lock().module.instrument_groups[0].collapsed;
    assert!(click_spot(&mut app, Action::InstrumentGroupToggle(0)));
    assert_eq!(app.lock().module.instrument_groups[0].collapsed, !before);
    assert!(click_spot(&mut app, Action::InstrumentGroupToggle(0)));
    assert_eq!(app.lock().module.instrument_groups[0].collapsed, before);
    assert!(app.dialog.is_none());

    // Clicking another sidebar row clears the pending double-click state.
    assert!(click_spot(&mut app, Action::InstrumentGroupSelect(0)));
    assert!(click_spot(&mut app, Action::InstrumentSelect(5)));
    assert!(click_spot(&mut app, Action::InstrumentGroupSelect(0)));
    assert!(app.dialog.is_none());
}

#[test]
fn instrument_wheel_scroll_returns_to_top_collapsed_group_headers() {
    let mut m = Module::new(8);
    m.instrument_groups = vec![
        InstrumentGroup {
            name: "LOOM3".into(),
            start: 0,
            count: 1,
            collapsed: true,
        },
        InstrumentGroup {
            name: "SYNTHS".into(),
            start: 1,
            count: 2,
            collapsed: true,
        },
        InstrumentGroup {
            name: "FX+PAD".into(),
            start: 3,
            count: 3,
            collapsed: true,
        },
        InstrumentGroup {
            name: "DRUMS".into(),
            start: 6,
            count: 10,
            collapsed: true,
        },
    ];
    let mut app = make_app(m);
    assert_eq!(
        app.lock().module.visible_instruments().first().copied(),
        Some(16),
        "collapsed groups should hide their member instruments"
    );
    app.select_instrument(17);
    let visible_rows = 10;
    for _ in 0..40 {
        app.wheel_instrument_list(1, visible_rows);
    }
    assert!(
        app.side_instr_scroll > 0,
        "wheel down should scroll the instrument list"
    );
    assert_ne!(app.selected_instrument, 17);

    for _ in 0..120 {
        app.wheel_instrument_list(-1, visible_rows);
    }
    assert_eq!(
        app.selected_instrument, 17,
        "wheel up should stop on the first visible instrument"
    );
    assert_eq!(
        app.side_instr_scroll, 0,
        "further wheel up should reveal collapsed group headers above it"
    );
}

#[test]
fn collapsed_all_channels_blocks_editing_and_groups_persist_in_projects() {
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Pattern;
    app.cursor_channel = 0;
    app.pattern.sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 0,
        row: 0,
        ch: 3,
    });
    app.handle_keys(&[Key::G], false, true);
    assert_eq!(app.lock().module.channel_groups.len(), 1);
    assert!(click_spot(&mut app, Action::GroupToggle(0)));
    assert!(app.lock().module.visible_pattern_channels().is_empty());
    app.handle_keys(&[Key::Escape], false, false);
    app.pattern.edit_mode = true;
    let before = app.lock().module.patterns[0].get(0, 0, 4).note;
    app.handle_keys(&[Key::Z], false, false);
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, before);
    assert!(app.status_message().unwrap_or("").contains("collapsed"));

    // .ltstudio keeps groups; XM save drops them.
    let dir = temp_dir("group_project");
    let mut m = Module::new(4);
    m.channel_groups = vec![ChannelGroup {
        name: "LEADS".into(),
        start: 1,
        count: 2,
        collapsed: true,
    }];
    let proj = dir.join("groups.ltstudio");
    loomtrak_studio::project::write_project(&proj, &m).unwrap();
    let (loaded, _) = loomtrak_studio::load_module_with_notes(&proj).unwrap();
    assert_eq!(loaded.channel_groups, m.channel_groups);
}

#[test]
fn custom_scale_editor_and_unified_popups_work_everywhere() {
    let mut app = make_app(build_demo_song());
    assert!(loomtrak_studio::model::JAM_SCALES.len() >= 16);

    // F12 SONG exposes SONG SCALE and opens the Custom Scale Editor.
    app.execute_action(Action::Tab(Screen::Orders));
    assert!(click_spot(&mut app, Action::OpenScaleEditor));
    assert!(matches!(app.dialog, Some(Dialog::ScaleEditor(_))));

    // Create a custom scale, clear it to root-only, then add semitone 6 (tritone).
    assert!(click_spot(&mut app, Action::ScaleEditorNew));
    assert_eq!(app.lock().module.custom_scales.len(), 1);
    let custom_idx = loomtrak_studio::model::JAM_SCALES.len();
    assert_eq!(app.lock().module.scale_idx(), custom_idx);
    assert!(click_spot(&mut app, Action::ScaleEditorClear));
    assert!(click_spot(&mut app, Action::ScaleEditorToggleSemi(6)));
    // Rename via keyboard typing while editing_name is active.
    assert!(click_spot(&mut app, Action::ScaleEditorRenameToggle)); // off
    assert!(click_spot(&mut app, Action::ScaleEditorRenameToggle)); // on
    for _ in 0..12 {
        app.handle_keys(&[Key::Backspace], false, false);
    }
    app.handle_keys(&[Key::T, Key::R, Key::I], true, false);
    app.handle_keys(&[Key::Enter], false, false);
    assert_eq!(app.lock().module.custom_scales[0].name, "TRI");
    assert_eq!(app.lock().module.custom_scales[0].intervals(), vec![0, 6]);
    assert!(click_spot(&mut app, Action::ScaleEditorClose));
    assert!(app.dialog.is_none());

    // Pattern toolbar opens the unified Chord-Type-style scale popup.
    app.execute_action(Action::Tab(Screen::Pattern));
    assert!(click_spot(
        &mut app,
        Action::ScaleMenuToggle(ScaleMenuAnchor::Pattern)
    ));
    assert!(app.jam_scale_menu_open);
    assert_eq!(app.scale_menu_anchor, Some(ScaleMenuAnchor::Pattern));
    // Verify Pattern snaps to the custom root+tritone scale: D-4 (51) snaps to C-4 (49).
    assert!(click_spot(
        &mut app,
        Action::ScaleMenuToggle(ScaleMenuAnchor::Pattern)
    ));
    app.lock().module.set_song_scale(0, custom_idx, true);
    app.cursor_channel = 0;
    app.pattern.cursor_row = 0;
    app.pattern.cursor_pos = 0;
    app.pattern.edit_mode = true;
    app.octave = 4;
    // Verify Pattern snaps to the custom root+tritone scale:
    // Key::W is upper-octave D-5 (63) -> snaps to C-5 (61).
    app.handle_keys(&[Key::W], false, false);
    let note = {
        let eng = app.lock();
        eng.module.patterns[0].get(0, 0, eng.module.channels).note
    };
    assert_eq!(note, 61);
    // Key::T is upper-octave F#-5 (67) -> stays 67 because semitone 6 is enabled.
    app.pattern.cursor_row = 1;
    app.handle_keys(&[Key::T], false, false);
    let note = {
        let eng = app.lock();
        eng.module.patterns[0].get(1, 0, eng.module.channels).note
    };
    assert_eq!(note, 67);
}

#[test]
fn clicking_channel_group_header_while_playing_exclusively_solos_group() {
    let mut app = make_app(build_demo_song());
    app.execute_action(Action::Tab(Screen::Grid));
    app.create_grid_from_kit(0);
    app.execute_action(Action::Tab(Screen::Pattern));

    let (start, end) = {
        let eng = app.lock();
        let g = &eng.module.channel_groups[0];
        (g.start, (g.start + g.count).min(eng.module.channels))
    };

    // Stopped: selecting group does not solo.
    app.execute_action(Action::GroupSelect(0));
    assert!(app.lock().solo.iter().all(|&s| !s));

    // Playing (even with a member muted): selecting group exclusively solos & unmutes group.
    {
        let mut eng = app.lock();
        eng.mute[start] = true;
        eng.play_pattern(0, 0);
    }
    app.execute_action(Action::GroupSelect(0));
    {
        let eng = app.lock();
        assert!(!eng.mute[start]);
        for ch in 0..eng.module.channels {
            let in_group = (start..end).contains(&ch);
            assert_eq!(eng.solo[ch], in_group, "solo mismatch on ch {ch}");
            assert_eq!(
                eng.is_muted_by_user(ch),
                !in_group,
                "mute state mismatch on ch {ch}"
            );
        }
    }

    // Clicking the same group again un-solos back to all channels playing.
    app.execute_action(Action::GroupSelect(0));
    {
        let eng = app.lock();
        assert!(eng.solo.iter().take(eng.module.channels).all(|&s| !s));
        assert!(!eng.is_muted_by_user(0));
        assert!(!eng.is_muted_by_user(start));
    }
    app.execute_action(Action::Stop);
}

#[test]
fn firebreather_demo_opens_with_acid_and_riff_stab_expanded() {
    let expected_channels = [
        ("DRUMS", true),
        ("ACID", false),
        ("RIFF+STAB", false),
        ("FX", true),
        ("PAD", true),
    ];
    let check_module = |m: &Module| {
        assert_eq!(m.name, "FIREBREATHER");
        let actual: Vec<(&str, bool)> = m
            .channel_groups
            .iter()
            .map(|g| (g.name.as_str(), g.collapsed))
            .collect();
        assert_eq!(actual, expected_channels);
        assert!(!m.instrument_groups.is_empty());
        assert!(
            m.instrument_groups.iter().all(|g| g.collapsed),
            "all Firebreather instrument groups should start collapsed"
        );
        assert_eq!(
            m.pattern_lanes(),
            vec![
                PatternLane::Group(0),
                PatternLane::Channel(10),
                PatternLane::Channel(11),
                PatternLane::Channel(12),
                PatternLane::Group(3),
                PatternLane::Group(4),
            ]
        );
        let group_count = m.instrument_groups.len();
        let lanes = m.instrument_lanes();
        assert!(lanes
            .iter()
            .take(group_count)
            .all(|lane| matches!(lane, InstrumentLane::Group(_))));
        assert!(!lanes
            .iter()
            .take(group_count)
            .any(|lane| matches!(lane, InstrumentLane::Instrument(_))));
    };

    let mut app = make_app(Module::new(4));
    app.dialog = Some(Dialog::Welcome);
    app.welcome_open_embedded_demo(2);
    check_module(&app.lock().module);

    // The shipped file and the embedded bytes agree, and clicking the Welcome
    // demo button keeps the same collapsed groups.
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("demos/firebreather.ltstudio");
    if path.is_file() {
        let m = loomtrak_studio::load_module(&path).unwrap();
        check_module(&m);
    }
    app.dialog = Some(Dialog::Welcome);
    assert!(click_spot(&mut app, Action::WelcomeOpenDemo(2)));
    check_module(&app.lock().module);
}

#[test]
fn welcome_demo_buttons_load_the_right_song_without_a_demos_folder() {
    let mut app = make_app(Module::new(4));
    for (idx, expected) in [
        (0u8, "Midnight Acid"),
        (1, "Neon Circuit"),
        (2, "FIREBREATHER"),
    ] {
        // The released packages have no demos/ folder, so the embedded
        // fallback must map each Welcome button to its own song.
        app.dialog = Some(Dialog::Welcome);
        app.welcome_open_embedded_demo(idx);
        assert_eq!(app.lock().module.name, expected, "embedded demo {idx}");
        assert!(app.dialog.is_none());
        assert_eq!(app.screen, Screen::Pattern);

        // The rendered Welcome dialog's demo hotspots carry the matching index.
        app.dialog = Some(Dialog::Welcome);
        assert!(
            click_spot(&mut app, Action::WelcomeOpenDemo(idx)),
            "demo button {idx} hotspot"
        );
        assert_eq!(app.lock().module.name, expected, "clicked demo {idx}");
    }
}
