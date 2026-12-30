//! AI Assist chat, settings and file-write confirmation UI.

use super::*;

#[test]
fn ai_assist_accepts_text_callback_input_in_chat_and_settings() {
    let mut app = make_app(build_demo_song());
    app.text_callback_active = true;
    app.open_ai_assist();

    let chars: Vec<char> = "Hi AI 126".chars().collect();
    app.handle_text_chars(&chars);
    assert_eq!(app.ai_state.prompt, "Hi AI 126");

    app.handle_keys(&[Key::Backspace], false, false);
    assert_eq!(app.ai_state.prompt, "Hi AI 12");

    // Settings tab fields (Base URL / Model / API Key) also receive text input.
    app.ai_set_tab(loomtrak_studio::ui::app::AiTab::Settings);
    app.ai_state.config.base_url.clear();
    let url_chars: Vec<char> = "http://localhost:11434/v1".chars().collect();
    app.handle_text_chars(&url_chars);
    assert_eq!(app.ai_state.config.base_url, "http://localhost:11434/v1");
}

#[test]
fn ai_assist_supports_arrow_keys_home_end_delete_and_history() {
    let mut app = make_app(build_demo_song());
    app.text_callback_active = true;
    app.open_ai_assist();

    app.handle_text_chars(&"helo world".chars().collect::<Vec<_>>());
    // Move left to insert missing 'l' inside "helo".
    app.handle_keys(
        &[Key::Home, Key::Right, Key::Right, Key::Right],
        false,
        false,
    );
    app.handle_text_chars(&['l']);
    assert_eq!(app.ai_state.prompt, "hello world");

    // End + Left + Delete removes 'd', Backspace removes 'l'.
    app.handle_keys(
        &[Key::End, Key::Left, Key::Delete, Key::Backspace],
        false,
        false,
    );
    assert_eq!(app.ai_state.prompt, "hello wor");

    // Up/Down prompt history recall.
    app.ai_state.history.push("first prompt".into());
    app.ai_state.history.push("second prompt".into());
    app.handle_keys(&[Key::Up], false, false);
    assert_eq!(app.ai_state.prompt, "second prompt");
    app.handle_keys(&[Key::Up], false, false);
    assert_eq!(app.ai_state.prompt, "first prompt");
    app.handle_keys(&[Key::Down], false, false);
    assert_eq!(app.ai_state.prompt, "second prompt");
    app.handle_keys(&[Key::Down], false, false);
    assert_eq!(app.ai_state.prompt, "");
}

#[test]
fn ai_prompt_deletes_continuously_while_key_held() {
    let mut app = make_app(build_demo_song());
    app.text_callback_active = true;
    app.open_ai_assist();
    app.ai_state.prompt = "hello world".into();
    app.ai_state.cursor = 11;
    let t0 = Instant::now();

    // First press still comes from the normal key event; polling arms repeat.
    assert!(app.poll_key_repeat(&[Key::Backspace], t0).is_empty());
    app.handle_keys(&[Key::Backspace], false, false);
    assert_eq!(app.ai_state.prompt, "hello worl");
    // No repeat before the initial hold delay.
    assert!(app
        .poll_key_repeat(&[Key::Backspace], t0 + Duration::from_millis(399))
        .is_empty());
    // At 400ms the held key repeats and deletes another character.
    let rep = app.poll_key_repeat(&[Key::Backspace], t0 + Duration::from_millis(400));
    assert_eq!(rep, vec![Key::Backspace]);
    app.handle_keys(&rep, false, false);
    assert_eq!(app.ai_state.prompt, "hello wor");
    // Next repeat after the 45ms interval.
    assert!(app
        .poll_key_repeat(&[Key::Backspace], t0 + Duration::from_millis(440))
        .is_empty());
    let rep = app.poll_key_repeat(&[Key::Backspace], t0 + Duration::from_millis(445));
    assert_eq!(rep, vec![Key::Backspace]);
    app.handle_keys(&rep, false, false);
    assert_eq!(app.ai_state.prompt, "hello wo");

    // Releasing stops repeats and re-arms the initial delay on the next hold.
    assert!(app
        .poll_key_repeat(&[], t0 + Duration::from_millis(500))
        .is_empty());
    assert!(app
        .poll_key_repeat(&[Key::Backspace], t0 + Duration::from_millis(510))
        .is_empty());
    assert!(app
        .poll_key_repeat(&[Key::Backspace], t0 + Duration::from_millis(900))
        .is_empty());
    assert_eq!(
        app.poll_key_repeat(&[Key::Backspace], t0 + Duration::from_millis(910)),
        vec![Key::Backspace]
    );

    // Delete and cursor movement repeat as well.
    app.ai_state.prompt = "abcdef".into();
    app.ai_state.cursor = 1;
    assert!(app.poll_key_repeat(&[], t0).is_empty());
    assert!(app.poll_key_repeat(&[Key::Delete], t0).is_empty());
    assert_eq!(
        app.poll_key_repeat(&[Key::Delete], t0 + Duration::from_millis(400)),
        vec![Key::Delete]
    );
    app.handle_keys(&[Key::Delete], false, false);
    assert_eq!(app.ai_state.prompt, "acdef");
    assert!(app.poll_key_repeat(&[], t0).is_empty());
    assert!(app.poll_key_repeat(&[Key::Right], t0).is_empty());
    assert_eq!(
        app.poll_key_repeat(&[Key::Right], t0 + Duration::from_millis(400)),
        vec![Key::Right]
    );
    app.handle_keys(&[Key::Right], false, false);
    assert_eq!(app.ai_state.cursor, 2);

    // Repeats stop once the AI dialog is closed.
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
    assert!(app
        .poll_key_repeat(&[Key::Backspace], t0 + Duration::from_millis(2000))
        .is_empty());
}

#[test]
fn ai_file_write_confirmation_requires_explicit_allow_or_deny() {
    let mut app = make_app(build_demo_song());
    app.open_ai_assist();
    let request = loomtrak_studio::ai_assist::AiFileWrite {
        tool: "export_wav".into(),
        action: "Export WAV".into(),
        path: "/tmp/ai-out.wav".into(),
    };
    let arm = |app: &mut App| {
        let (tx, rx) = std::sync::mpsc::channel();
        app.ai_state.pending_write = Some(AiPendingWrite {
            request: request.clone(),
            reply: tx,
        });
        rx
    };

    // Enter allows the pending write and resolves the worker channel.
    let rx = arm(&mut app);
    app.handle_keys(&[Key::Enter], false, false);
    assert!(rx.try_recv().unwrap());
    assert!(app.ai_state.pending_write.is_none());
    assert!(matches!(app.dialog, Some(Dialog::AiAssist)));

    // Esc denies the write instead of closing the dialog.
    let rx = arm(&mut app);
    app.handle_keys(&[Key::Escape], false, false);
    assert!(!rx.try_recv().unwrap());
    assert!(app.ai_state.pending_write.is_none());
    assert!(matches!(app.dialog, Some(Dialog::AiAssist)));

    // Other keys are ignored while the prompt is open.
    let rx = arm(&mut app);
    app.handle_keys(&[Key::Tab, Key::X], false, false);
    assert_eq!(app.ai_state.prompt, "");
    assert!(app.ai_state.pending_write.is_some());
    assert!(click_spot(&mut app, Action::AiWriteDeny));
    assert!(!rx.try_recv().unwrap());
    assert!(app.ai_state.pending_write.is_none());

    // The overlay ALLOW button approves the write (underlying controls are
    // disabled by egui's `add_enabled_ui(!has_pending_write)` in the GPU modal).
    let rx = arm(&mut app);
    assert!(app.ai_state.pending_write.is_some());
    assert!(matches!(app.dialog, Some(Dialog::AiAssist)));
    assert!(click_spot(&mut app, Action::AiWriteAllow));
    assert!(rx.try_recv().unwrap());
    assert!(app.ai_state.pending_write.is_none());

    // Without a pending write, Esc still closes the dialog normally.
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
}
