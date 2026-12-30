//! Mixer, Master FX, routing, FX Assist and mix analysis UI.

use super::*;

#[test]
fn mixer_and_limiter_state_persist_per_song_in_loomtrak() {
    let dir = temp_dir("mixer_song_state");
    let mut app = make_app(Module::new(4));
    app.edit_mode = true;
    app.cursor_row = 0;
    app.cursor_pos = 0;
    app.handle_keys(&[Key::Z], false, false); // one note + undo snapshot
    app.set_master_volume(73);
    app.set_channel_mix_volume(1, 140);
    app.set_channel_mix_pan(1, 20);
    app.set_channel_mix_width(1, 150);
    {
        let mut eng = app.lock();
        eng.set_channel_mute(2, true);
        eng.set_channel_solo(3, true);
        eng.set_limiter_enabled(false);
        eng.set_limiter_ceiling(LIMITER_CEILING_PRESETS[2]);
    }
    assert!(app.lock().module.modified);

    // Mixer/limiter changes are not undo steps, and undoing a musical edit
    // must not revert the live mix.
    app.do_undo();
    {
        let eng = app.lock();
        assert_eq!(eng.master_volume, 73);
        assert_eq!(eng.module.mixer.master_volume, 73);
        assert_eq!(eng.module.mixer.channel_volume[1], 140);
        assert!(eng.module.mixer.mute[2]);
        assert!(!eng.limiter_enabled());
    }

    let p1 = dir.join("mix_a.ltstudio");
    app.perform_save(p1.clone(), FileMode::SaveProject);
    assert!(!app.lock().module.modified);

    // New songs start from neutral mixer/limiter defaults.
    app.new_module();
    {
        let eng = app.lock();
        assert_eq!(eng.master_volume, 100);
        assert!(eng.channel_volume.iter().all(|&v| v == 100));
        assert!(eng.channel_pan.iter().all(|&v| v == 128));
        assert!(eng.channel_width.iter().all(|&v| v == 100));
        assert!(!eng.mute.iter().any(|&m| m));
        assert!(!eng.solo.iter().any(|&s| s));
        assert!(eng.limiter_enabled());
        assert_eq!(eng.limiter_ceiling_preset(), 0);
        assert_eq!(eng.module.mixer, MixerState::default());
    }

    // Loading project A restores its stored mixer and limiter.
    app.load_module_from(&p1);
    {
        let eng = app.lock();
        assert_eq!(eng.master_volume, 73);
        assert_eq!(eng.channel_volume[1], 140);
        assert_eq!(eng.channel_pan[1], 20);
        assert_eq!(eng.channel_width[1], 150);
        assert!(eng.mute[2]);
        assert!(eng.solo[3]);
        assert!(!eng.limiter_enabled());
        assert_eq!(eng.limiter_ceiling_preset(), 2);
        assert_eq!(eng.module.mixer.master_volume, 73);
    }

    // Project B has a different mixer; switching projects swaps the settings.
    app.set_master_volume(55);
    app.set_channel_mix_volume(1, 80);
    {
        let mut eng = app.lock();
        eng.set_channel_mute(2, false);
        eng.set_channel_solo(3, false);
        eng.set_limiter_enabled(true);
        eng.set_limiter_ceiling(LIMITER_CEILING_PRESETS[0]);
    }
    let p2 = dir.join("mix_b.ltstudio");
    app.perform_save(p2.clone(), FileMode::SaveProject);
    app.load_module_from(&p2);
    {
        let eng = app.lock();
        assert_eq!(eng.master_volume, 55);
        assert_eq!(eng.channel_volume[1], 80);
        assert_eq!(eng.channel_pan[1], 20);
        assert!(!eng.mute[2]);
        assert!(!eng.solo[3]);
        assert!(eng.limiter_enabled());
        assert_eq!(eng.limiter_ceiling_preset(), 0);
    }
    app.load_module_from(&p1);
    assert_eq!(app.lock().master_volume, 73);
    assert_eq!(app.lock().channel_volume[1], 140);
    assert!(!app.lock().limiter_enabled());

    // Switching to the Firebreather demo (which has no stored MIXS) resets the
    // previous song's mixer/limiter instead of carrying it over.
    app.load_module_from(std::path::Path::new("demos/firebreather.ltstudio"));
    {
        let eng = app.lock();
        assert_eq!(eng.module.name, "FIREBREATHER");
        assert_eq!(eng.master_volume, 100);
        assert!(eng.channel_volume.iter().all(|&v| v == 100));
        assert!(eng.channel_pan.iter().all(|&v| v == 128));
        assert!(eng.channel_width.iter().all(|&v| v == 100));
        assert!(!eng.mute.iter().any(|&m| m));
        assert!(!eng.solo.iter().any(|&s| s));
        assert!(eng.limiter_enabled());
        assert_eq!(eng.limiter_ceiling_preset(), 0);
        assert_eq!(eng.module.mixer, MixerState::default());
    }
    // The embedded Firebreather path behaves the same way.
    app.set_master_volume(33);
    app.welcome_open_embedded_demo(2);
    assert_eq!(app.lock().master_volume, 100);
    assert!(app.lock().limiter_enabled());
    assert_eq!(app.lock().module.mixer, MixerState::default());

    // A project with top-level mixer state is reported as project-only data
    // when saving XM (so the lossless .ltstudio save prompt is offered).
    app.load_module_from(&p1);
    let xm = dir.join("mix_a.xm");
    app.perform_save(xm.clone(), FileMode::SaveModule);
    assert!(app.module_modified());
    assert!(app.status_message().unwrap_or("").contains("mixer/limiter"));
    app.dialog = None;
}

#[test]
fn routing_macro_row_buttons_step_the_clicked_row() {
    let mut app = make_app(Module::new(2));
    app.screen = Screen::Orders;
    app.execute_action(Action::OpenRouting);
    app.routing_tab(3);
    app.handle_keys(&[Key::Key4], false, false);
    assert!(click_spot(&mut app, Action::RoutingStepMacro(3, 0, 1)));
    {
        let eng = app.lock();
        assert_eq!(eng.module.macros[3].value, 5);
        assert_eq!(eng.module.macros[0].value, 0);
    }
    assert!(matches!(
        &app.dialog,
        Some(Dialog::Routing(st)) if st.macro_idx == 3
    ));
}
