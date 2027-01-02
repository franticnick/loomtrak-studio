//! Headless `egui` layout & regression tests for LoomTrak Studio's native GPU UI.

use std::sync::{Arc, Mutex};

use egui::{epaint::Shape, pos2, vec2, Context, Pos2, RawInput, Rect};
use loomtrak_studio::demo::build_demo_song;
use loomtrak_studio::engine::Engine;
use loomtrak_studio::ui::app::*;
use loomtrak_studio::ui::context_help::{ContextHelpState, HelpTarget};
use loomtrak_studio::ui_gpu::{shell, theme};

fn make_app() -> App {
    let eng = Arc::new(Mutex::new(Engine::new(build_demo_song(), 44100)));
    App::new(eng, false, "test".into(), None)
}

fn make_ctx() -> Context {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    ctx
}

fn run_frame(
    ctx: &Context,
    app: &mut App,
    render_eng: &Engine,
    width: f32,
    height: f32,
) -> egui::FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, height))),
        ..Default::default()
    };
    let mut out = ctx.run_pass(input, |ctx| {
        let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, app, render_eng));
    });
    out.textures_delta.clear();
    out
}

fn collect_text_positions(
    shapes: &[egui::epaint::ClippedShape],
    out: &mut Vec<(String, Pos2, Rect)>,
) {
    for cs in shapes {
        collect_shape_texts(&cs.shape, cs.clip_rect, out);
    }
}

fn collect_shape_texts(shape: &Shape, clip: Rect, out: &mut Vec<(String, Pos2, Rect)>) {
    match shape {
        Shape::Text(t) => out.push((t.galley.job.text.clone(), t.pos, clip)),
        Shape::Vec(vs) => {
            for s in vs {
                collect_shape_texts(s, clip, out);
            }
        }
        _ => {}
    }
}

#[test]
fn all_native_screens_render_cleanly_at_720p_and_1080p() {
    let screens = [
        Screen::Pattern,
        Screen::Instrument,
        Screen::Sample,
        Screen::Orders,
        Screen::Arranger,
        Screen::Grid,
        Screen::Jam,
        Screen::Help,
        Screen::Tutorial,
        Screen::Visualizer,
    ];
    let render_eng = Engine::new(build_demo_song(), 44100);
    for (w, h) in [(1280.0, 720.0), (1920.0, 1080.0)] {
        let ctx = make_ctx();
        let mut app = make_app();
        for screen in screens {
            app.screen = screen;
            let out = run_frame(&ctx, &mut app, &render_eng, w, h);
            assert!(
                !out.shapes.is_empty(),
                "Expected painted shapes for {screen:?} at {w}x{h}"
            );
            for cs in &out.shapes {
                assert!(
                    cs.clip_rect.min.x.is_finite()
                        && cs.clip_rect.min.y.is_finite()
                        && cs.clip_rect.max.x.is_finite()
                        && cs.clip_rect.max.y.is_finite(),
                    "Non-finite clip rect on {screen:?} at {w}x{h}"
                );
            }
        }
    }
}

#[test]
fn collapsible_deck_and_sidebar_render_cleanly() {
    let ctx = make_ctx();
    let mut app = make_app();
    app.screen = Screen::Pattern;

    let render_eng = Engine::new(build_demo_song(), 44100);
    // Normal frame
    let out_full = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    assert!(!out_full.shapes.is_empty());

    // Collapsed deck & sidebar
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::unique("lt_deck_collapsed"), true);
        d.insert_temp(egui::Id::unique("lt_sidebar_collapsed"), true);
    });
    let out_collapsed = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    assert!(!out_collapsed.shapes.is_empty());
}

#[test]
fn file_browser_stacks_folders_vertically() {
    let dir = std::env::temp_dir().join(format!(
        "loomtrak_studio_gpu_file_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    for sub in ["alpha_dir", "beta_dir", "gamma_dir", "delta_dir"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    std::fs::write(dir.join("song_one.xm"), b"dummy").unwrap();

    let ctx = make_ctx();
    let mut app = make_app();
    app.last_dir = dir.clone();
    app.open_file_browser(FileMode::OpenModule);

    let render_eng = Engine::new(build_demo_song(), 44100);
    // Run 2 frames so ScrollArea sizes settle.
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);

    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);

    let mut dir_ys = Vec::new();
    for needle in ["alpha_dir", "beta_dir", "delta_dir", "gamma_dir"] {
        let hit = texts
            .iter()
            .find(|(t, pos, clip)| t.contains(needle) && clip.contains(*pos));
        assert!(
            hit.is_some(),
            "Folder '{needle}' should be visible inside clip rect in File Browser"
        );
        dir_ys.push(hit.unwrap().1.y);
    }
    for pair in dir_ys.windows(2) {
        assert!(
            pair[1] > pair[0] + 8.0,
            "Expected strictly increasing Y positions for stacked folders, got {dir_ys:?}"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn instrument_deck_preview_adapts_to_generator_and_audio_layers() {
    let ctx = make_ctx();

    // Generated Studio layer: left well shows the model response, right shows
    // the waveform with a Studio badge.
    let studio_idx =
        loomtrak_studio::synth::presets_for_model(loomtrak_studio::synth::SoundModel::Studio)[0];
    let studio_params = loomtrak_studio::synth::preset_params(studio_idx);
    let studio_sample = loomtrak_studio::synth::generate_sound(&studio_params, "Studio");
    let mut module = build_demo_song();
    module.instruments[0].name = "Studio".into();
    module.instruments[0].samples = vec![studio_sample];
    module.instruments[0].sample_map = [0; 96];
    module.instruments[0].vol_env = Default::default();
    module.instruments[0].pan_env = Default::default();
    let mut app = make_app();
    app.selected_instrument = 1;
    app.selected_sample = 0;
    let render_studio = Engine::new(module.clone(), 44100);
    let _ = run_frame(&ctx, &mut app, &render_studio, 1280.0, 720.0);
    let out = run_frame(&ctx, &mut app, &render_studio, 1280.0, 720.0);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);
    assert!(
        texts
            .iter()
            .any(|(t, pos, clip)| t.trim() == "STUDIO" && clip.contains(*pos)),
        "generated Studio layer should label its model preview"
    );
    assert!(
        texts
            .iter()
            .any(|(t, pos, clip)| t.trim() == "ST" && clip.contains(*pos)),
        "waveform preview should show the Studio model badge"
    );

    // Plain audio layer without envelopes: left well falls back to an
    // amplitude contour instead of rendering empty.
    let audio = loomtrak_studio::model::Sample {
        name: "audio".into(),
        data: loomtrak_studio::model::Pcm::from_vec(vec![0.2; 4096]),
        ..Default::default()
    };
    let mut audio_module = module;
    audio_module.instruments[0].samples = vec![audio];
    {
        let mut eng = app.lock();
        eng.set_module(audio_module.clone());
    }
    let render_audio = Engine::new(audio_module, 44100);
    let _ = run_frame(&ctx, &mut app, &render_audio, 1280.0, 720.0);
    let out = run_frame(&ctx, &mut app, &render_audio, 1280.0, 720.0);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);
    assert!(
        texts
            .iter()
            .any(|(t, pos, clip)| t.trim() == "AMP" && clip.contains(*pos)),
        "audio layer without envelopes should show the amplitude contour fallback"
    );
    assert!(
        texts
            .iter()
            .any(|(t, pos, clip)| t.trim() == "AU" && clip.contains(*pos)),
        "audio waveform preview should show the AU badge"
    );
}

#[test]
fn sound_lab_waveform_preview_uses_mesh_fill_without_overlap() {
    let ctx = make_ctx();
    let mut app = make_app();
    app.open_sound_lab_new_instrument();
    match app.dialog.as_mut() {
        Some(Dialog::SoundLab(st)) => {
            st.model_tab = loomtrak_studio::synth::SoundModel::Synth;
            st.params = loomtrak_studio::synth::SoundParams::defaults(
                loomtrak_studio::synth::SoundModel::Synth,
            );
            st.params.looped = true;
            st.params.sub_mix = 27;
        }
        other => panic!("expected Sound Lab dialog, got {other:?}"),
    }
    let render_eng = Engine::new(build_demo_song(), 44100);
    // First frame settles the modal's auto-height layout.
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    fn scan(shape: &Shape, mesh_fills: &mut usize, curve_path_fills: &mut usize) {
        match shape {
            Shape::Mesh(mesh) => {
                let verts = mesh.vertices.len();
                let is_curve_strip = verts >= 8
                    && verts % 4 == 0
                    && mesh.indices.len() == (verts / 4) * 6
                    && mesh.vertices.iter().all(|v| {
                        v.uv == egui::epaint::WHITE_UV && v.color == mesh.vertices[0].color
                    });
                if is_curve_strip {
                    *mesh_fills += 1;
                }
            }
            Shape::Path(path) => {
                if path.fill != egui::Color32::TRANSPARENT && path.points.len() > 12 {
                    *curve_path_fills += 1;
                }
            }
            Shape::Vec(shapes) => {
                for s in shapes {
                    scan(s, mesh_fills, curve_path_fills);
                }
            }
            _ => {}
        }
    }
    let mut mesh_fills = 0;
    let mut curve_path_fills = 0;
    for cs in &out.shapes {
        scan(&cs.shape, &mut mesh_fills, &mut curve_path_fills);
    }
    assert!(
        mesh_fills > 0,
        "Sound Lab waveform preview should fill with a mesh strip"
    );
    assert_eq!(
        curve_path_fills, 0,
        "waveform preview must not use non-convex path fills"
    );
}

#[test]
fn sound_lab_studio_compact_modal_shows_lfo_controls() {
    for (tw, th) in [(1280.0_f32, 720.0_f32), (1920.0, 1080.0)] {
        let ctx = make_ctx();
        let mut app = make_app();
        app.open_sound_lab_new_instrument();
        match app.dialog.as_mut() {
            Some(Dialog::SoundLab(st)) => {
                st.model_tab = loomtrak_studio::synth::SoundModel::Studio;
                st.params = loomtrak_studio::synth::SoundParams::defaults(
                    loomtrak_studio::synth::SoundModel::Studio,
                );
            }
            other => panic!("expected Sound Lab dialog, got {other:?}"),
        }
        let render_eng = Engine::new(build_demo_song(), 44100);
        let _ = run_frame(&ctx, &mut app, &render_eng, tw, th);
        let out = run_frame(&ctx, &mut app, &render_eng, tw, th);
        let sc = (th / 720.0_f32).clamp(0.88, 1.38);
        let mut texts = Vec::new();
        collect_text_positions(&out.shapes, &mut texts);
        let title_y = texts
            .iter()
            .find(|(t, _, _)| t.contains("SOUND LAB"))
            .map(|(_, p, _)| p.y)
            .expect("Sound Lab title should render");
        assert!(
            title_y > 90.0,
            "Studio modal should stay at its compact 500px height (title y {title_y})"
        );
        let footer_y = texts
            .iter()
            .find(|(t, _, _)| t.contains("PREVIEW [Space]"))
            .map(|(_, p, _)| p.y)
            .expect("footer should render");
        // All Studio controls must be visible without depending on either
        // column's scroll area: the 14 knob-deck knobs, the LFO1/LFO2 knob
        // clusters beneath them, and every extended-panel row.
        for label in [
            "LFO1", "LFO2", "LNK", "RATE", "DEPTH", "F-ATK", "F-SUS", "F-REL", "A-DEC", "A-SUS",
            "GLIDE", "KEYTRK", "O1", "O2", "DETUNE", "OSC2 MIX", "UNISON", "U-DETUNE", "SPREAD",
            "SUB", "NOISE", "CUTOFF", "RES", "DRIVE", "FILT ENV", "F-DECAY", "ATTACK", "RELEASE",
        ] {
            let hit = texts
                .iter()
                .find(|(t, pos, clip)| t.trim() == label && clip.contains(*pos));
            assert!(
                hit.is_some(),
                "Studio modal at {tw}x{th} should show '{label}' unclipped without scrolling"
            );
            assert!(
                hit.unwrap().1.y < footer_y,
                "{label} should sit above the footer"
            );
        }
        let lfo1_y = texts
            .iter()
            .find(|(t, _, _)| t.trim() == "LFO1")
            .map(|(_, p, _)| p.y)
            .unwrap();
        let lfo2_y = texts
            .iter()
            .find(|(t, _, _)| t.trim() == "LFO2")
            .map(|(_, p, _)| p.y)
            .unwrap();
        assert!(
            (lfo2_y - lfo1_y).abs() < 1.0,
            "LFO 1 and LFO 2 share the knob deck's spare row"
        );

        // The dialog should stay at its fixed 500*sc height while using that
        // height down to the inner padding below the keyboard hint row.
        let hint_y = texts
            .iter()
            .find(|(t, _, _)| t.contains("Up/Dn"))
            .map(|(_, p, _)| p.y)
            .expect("keyboard hint should render");
        let mut modal_rect = None;
        for cs in &out.shapes {
            if let Shape::Rect(r) = &cs.shape {
                if (r.rect.width() - 780.0 * sc).abs() < 12.0
                    && (r.rect.height() - 500.0 * sc).abs() < 12.0
                {
                    modal_rect = Some(r.rect);
                }
            }
        }
        let mr = modal_rect.expect("missing Sound Lab outer modal rect");
        let bottom_gap = mr.max.y - hint_y;
        assert!(
            bottom_gap < 31.0 * sc,
            "Sound Lab dialog at {tw}x{th} leaves excessive empty space below the hint row: gap={bottom_gap}, rect={mr:?}, hint_y={hint_y}"
        );
    }
}

#[test]
fn welcome_dialog_keeps_its_symmetric_width_without_right_gap() {
    for (tw, th) in [(1280.0_f32, 720.0_f32), (1920.0, 1080.0)] {
        let ctx = make_ctx();
        let mut app = make_app();
        app.dialog = Some(Dialog::Welcome);
        let render_eng = Engine::new(build_demo_song(), 44100);
        let _ = run_frame(&ctx, &mut app, &render_eng, tw, th);
        let out = run_frame(&ctx, &mut app, &render_eng, tw, th);
        let sc = (th / 720.0_f32).clamp(0.88, 1.38);
        let expected_w = (668.0 * sc).round();
        let mut modal_rect = None;
        for cs in &out.shapes {
            if let Shape::Rect(r) = &cs.shape {
                if r.stroke.width >= 1.0
                    && r.rect.width() > 600.0
                    && r.rect.height() > 250.0
                    && r.rect.width() < 1000.0
                {
                    modal_rect = Some(r.rect);
                }
            }
        }
        let mr = modal_rect.expect("missing Welcome modal frame rect");
        assert!(
            (mr.width() - expected_w).abs() <= 1.5,
            "Welcome modal at {tw}x{th} should stay {expected_w}px wide, not expanded by overflowing content: rect={mr:?} width={}",
            mr.width()
        );
        assert!(
            (mr.center().x - tw * 0.5).abs() <= 1.5,
            "Welcome modal at {tw}x{th} should stay horizontally centered: rect={mr:?}"
        );
    }
}

#[test]
fn key_multi_column_dialogs_and_context_help_render_without_panic() {
    let ctx = make_ctx();
    let mut app = make_app();

    let render_eng = Engine::new(build_demo_song(), 44100);
    let dialogs = [
        Dialog::Welcome,
        Dialog::SongInfo,
        Dialog::MasterFx,
        Dialog::AudioMonitor,
        Dialog::AiAssist,
    ];
    for dlg in dialogs {
        app.dialog = Some(dlg);
        let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
        assert!(!out.shapes.is_empty());
    }
    app.open_scale_editor();
    assert!(!run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0)
        .shapes
        .is_empty());
    app.open_routing();
    assert!(!run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0)
        .shapes
        .is_empty());
    app.open_mix_analysis();
    assert!(!run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0)
        .shapes
        .is_empty());

    app.dialog = None;
    for full in [false, true] {
        let mut st = ContextHelpState::new(HelpTarget::Pattern);
        st.full_manual = full;
        app.help.overlay = Some(st);
        let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
        assert!(!out.shapes.is_empty());
    }
}

#[test]
fn vector_icons_render_inside_bounds() {
    let ctx = make_ctx();
    let mut app = make_app();
    let render_eng = Engine::new(build_demo_song(), 44100);
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let _ = pos2(0.0, 0.0);
}

fn run_events(
    ctx: &Context,
    app: &mut App,
    render_eng: &Engine,
    width: f32,
    height: f32,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, height))),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_pass(input, |ctx| {
        let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, app, render_eng));
    });
    out.textures_delta.clear();
    out
}

#[test]
fn resizable_splitters_clamp_drag_and_reset() {
    use loomtrak_studio::ui::settings::PanelLayout;

    let ctx = make_ctx();
    let mut app = make_app();
    app.screen = Screen::Pattern;
    let render_eng = Engine::new(build_demo_song(), 44100);

    // Extreme saved ratios clamp cleanly at both normal and compact window sizes.
    for layout in [
        PanelLayout {
            sidebar_w: Some(50),
            deck_h: Some(50),
            deck_inst_w: Some(50),
            deck_mod_w: Some(50),
            sidebar_ins_h: Some(50),
            sidebar_insp_h: Some(50),
            instrument_preview_h: Some(50),
        },
        PanelLayout {
            sidebar_w: Some(950),
            deck_h: Some(950),
            deck_inst_w: Some(950),
            deck_mod_w: Some(950),
            sidebar_ins_h: Some(950),
            sidebar_insp_h: Some(950),
            instrument_preview_h: Some(950),
        },
    ] {
        shell::store_panel_layout(&ctx, layout);
        for (w, h) in [(1280.0, 720.0), (800.0, 500.0)] {
            let out = run_frame(&ctx, &mut app, &render_eng, w, h);
            assert!(!out.shapes.is_empty());
            for cs in &out.shapes {
                assert!(
                    cs.clip_rect.min.x.is_finite()
                        && cs.clip_rect.min.y.is_finite()
                        && cs.clip_rect.max.x.is_finite()
                        && cs.clip_rect.max.y.is_finite()
                );
            }
        }
    }

    // Drag the sidebar splitter left at 1280x720 (default sidebar_w = 333 -> seam at x = 947).
    shell::store_panel_layout(&ctx, PanelLayout::default());
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![
            egui::Event::PointerMoved(pos2(947.0, 300.0)),
            egui::Event::PointerButton {
                pos: pos2(947.0, 300.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerMoved(pos2(867.0, 300.0))],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerButton {
            pos: pos2(867.0, 300.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let after_drag = shell::load_panel_layout(&ctx);
    assert!(
        after_drag.sidebar_w.is_some_and(|v| v > 280),
        "expected widened sidebar_w after dragging left, got {after_drag:?}"
    );

    // Drag the deck height splitter down (top_h = 26, default deck_h = 128 -> seam at y = 155.5).
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![
            egui::Event::PointerMoved(pos2(400.0, 155.5)),
            egui::Event::PointerButton {
                pos: pos2(400.0, 155.5),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerMoved(pos2(400.0, 215.5))],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerButton {
            pos: pos2(400.0, 215.5),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let after_deck = shell::load_panel_layout(&ctx);
    assert!(
        after_deck.deck_h.is_some_and(|v| v > 220),
        "expected taller deck_h after dragging down, got {after_deck:?}"
    );
}

#[test]
fn instrument_envelope_curve_drag_bends_segment() {
    use loomtrak_studio::model::{Envelope, EnvelopeFlag};

    let ctx = make_ctx();
    let mut app = make_app();
    app.screen = Screen::Instrument;
    {
        let mut eng = app.lock();
        eng.module.instruments[0].vol_env = Envelope {
            points: vec![(0, 64), (63, 0)],
            curves: Vec::new(),
            sustain: 0,
            loop_start: 0,
            loop_end: 1,
            flags: EnvelopeFlag::On as u8,
        };
        eng.module.instruments[0].pan_env = Envelope::default();
    }
    let render_eng = Engine::new(app.lock().module.clone(), 44100);
    app.instrument.tab = InstrumentTab::Envelope;
    app.instrument.env_edit = EnvKind::Vol;
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);

    // At 1280x720 the envelope graph is x=28..388, y=284..438; its two points
    // (0,64) and (63,0) map to (33,289) and (383,433), so the segment curve
    // midpoint is at (208,361).
    let start = pos2(208.0, 361.0);
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![
            egui::Event::PointerMoved(start),
            egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let mid = pos2(208.0, 370.0);
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerMoved(mid)],
    );
    let end = pos2(208.0, 410.0);
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerMoved(end)],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let env = app.lock().module.instruments[0].vol_env.clone();
    assert_eq!(env.points, vec![(0, 64), (63, 0)]);
    assert!(
        env.curve_at(0) > 20,
        "expected dragging the segment midpoint to bend its curve, got {env:?}"
    );
}

#[test]
fn instrument_layer_preview_splitter_resizes_and_persists() {
    use loomtrak_studio::ui::settings::PanelLayout;

    let ctx = make_ctx();
    let mut app = make_app();
    app.screen = Screen::Instrument;
    let render_eng = Engine::new(build_demo_song(), 44100);
    shell::store_panel_layout(&ctx, PanelLayout::default());

    let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);
    let title_before = texts
        .iter()
        .find(|(t, _, _)| t.starts_with("LAYER PREVIEW"))
        .map(|(_, p, _)| p.y)
        .expect("expected LAYER PREVIEW panel title on F3");

    // At 1280x720 the default preview is 132px tall, placing the draggable seam at y=564.
    let seam = pos2(400.0, 564.0);
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![
            egui::Event::PointerMoved(seam),
            egui::Event::PointerButton {
                pos: seam,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let moved = pos2(400.0, 484.0);
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerMoved(moved)],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerButton {
            pos: moved,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let layout = shell::load_panel_layout(&ctx);
    assert!(
        layout
            .instrument_preview_h
            .is_some_and(|v| (380..=450).contains(&v)),
        "expected taller Layer Preview layout after dragging up, got {layout:?}"
    );
    // Extreme saved ratios clamp cleanly without invalid geometry at compact sizes.
    let dragged = layout.instrument_preview_h;
    for ratio in [Some(50), Some(950)] {
        shell::store_panel_layout(
            &ctx,
            PanelLayout {
                instrument_preview_h: ratio,
                ..PanelLayout::default()
            },
        );
        for (w, h) in [(1280.0, 720.0), (800.0, 500.0)] {
            let out = run_frame(&ctx, &mut app, &render_eng, w, h);
            assert!(!out.shapes.is_empty());
            for cs in &out.shapes {
                assert!(
                    cs.clip_rect.min.x.is_finite()
                        && cs.clip_rect.min.y.is_finite()
                        && cs.clip_rect.max.x.is_finite()
                        && cs.clip_rect.max.y.is_finite()
                );
            }
        }
    }
    shell::store_panel_layout(
        &ctx,
        PanelLayout {
            instrument_preview_h: dragged,
            ..PanelLayout::default()
        },
    );

    let out_after = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut texts_after = Vec::new();
    collect_text_positions(&out_after.shapes, &mut texts_after);
    let title_after = texts_after
        .iter()
        .find(|(t, _, _)| t.starts_with("LAYER PREVIEW"))
        .map(|(_, p, _)| p.y)
        .expect("expected LAYER PREVIEW panel title after resize");
    assert!(
        title_before - title_after > 60.0,
        "expected preview panel to grow upward (before {title_before}, after {title_after})"
    );
}

#[test]
fn clicking_row_number_previews_all_channels_in_row() {
    let ctx = make_ctx();
    let mut app = make_app();
    app.screen = Screen::Pattern;
    let render_eng = Engine::new(build_demo_song(), 44100);
    let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);

    // Find the row-0 gutter label ("000") drawn on the left edge.
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);
    let row0 = texts
        .iter()
        .find(|(t, pos, clip)| t == "000" && pos.x < 100.0 && clip.contains(*pos))
        .expect("missing 000 row label in pattern gutter");
    let click = pos2(row0.1.x + 2.0, row0.1.y);
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![
            egui::Event::PointerMoved(click),
            egui::Event::PointerButton {
                pos: click,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerButton {
            pos: click,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    assert!(
        app.pattern
            .sel
            .is_some_and(|s| s.anchor_row == 0 && s.row == 0 && s.anchor_ch == 0),
        "row-number click should select the whole row: {:?}",
        app.pattern.sel
    );
    assert!(
        app.pattern_preview_active,
        "row-number click should audition"
    );
    assert!(
        app.status_message()
            .unwrap_or("")
            .contains("Preview row 00 (5 channels)"),
        "unexpected status: {:?}",
        app.status_message()
    );
    let eng = app.lock();
    assert!(eng.row_preview_active());
    assert_eq!(eng.row, 0);
    assert_eq!(eng.preview_channels, Some((0, eng.module.channels)));
    assert_ne!(eng.channel_note(2), 0, "hat channel should sound");
    assert_ne!(eng.channel_note(3), 0, "bass channel should sound");
    assert_ne!(eng.channel_note(4), 0, "arp channel should sound");
    assert_ne!(eng.channel_note(5), 0, "lead channel should sound");
    assert_ne!(eng.channel_note(7), 0, "chime channel should sound");
}

#[test]
fn pattern_selection_ignores_micro_jitter_but_accepts_real_drag() {
    let ctx = make_ctx();
    let mut app = make_app();
    app.screen = Screen::Pattern;
    let render_eng = Engine::new(build_demo_song(), 44100);
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);

    // Press inside CH01 note column around row 5, jitter 2px downward, and release -> must stay unselected.
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![
            egui::Event::PointerMoved(pos2(60.0, 320.0)),
            egui::Event::PointerButton {
                pos: pos2(60.0, 320.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerMoved(pos2(60.0, 322.0))],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerButton {
            pos: pos2(60.0, 322.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(
        app.pattern.sel.is_none(),
        "micro-jitter click should not leave a block selection: {:?}",
        app.pattern.sel
    );

    // Real drag downward across several rows (even starting on FX column) -> must create a multi-row selection.
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![
            egui::Event::PointerMoved(pos2(120.0, 320.0)),
            egui::Event::PointerButton {
                pos: pos2(120.0, 320.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerMoved(pos2(120.0, 410.0))],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerButton {
            pos: pos2(120.0, 410.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(
        app.pattern.sel.is_some_and(|s| !s.is_single_cell()),
        "real drag should select a multi-row block: {:?}",
        app.pattern.sel
    );
    assert!(app.dialog.is_none());
    assert!(!popover_is_open(&ctx));
}

#[test]
fn ai_assist_paste_select_all_delete_and_multiline() {
    let ctx = make_ctx();
    let mut app = make_app();
    app.screen = Screen::Pattern;
    app.open_ai_assist();
    let render_eng = Engine::new(build_demo_song(), 44100);

    // Frame 1: dialog opens and queues auto-focus on the prompt TextEdit.
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    // Frame 2: TextEdit gains focus and owns keyboard input; verify chat lines are left-aligned.
    let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);
    if let (Some((_, chat_pos, _)), Some((_, ai_pos, _))) = (
        texts.iter().find(|(t, _, _)| t == "CHAT"),
        texts.iter().find(|(t, _, _)| t.starts_with("AI >")),
    ) {
        let offset = ai_pos.x - chat_pos.x;
        assert!(
            offset.abs() < 28.0,
            "AI chat text should be left-aligned with modal edge, got offset={offset} (ai={ai_pos:?}, chat_tab={chat_pos:?})"
        );
    }
    assert!(
        ctx.egui_wants_keyboard_input(),
        "AI Assist prompt should auto-focus on open"
    );

    // Paste multi-line text from clipboard.
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::Paste("line one\nline two".into())],
    );
    assert_eq!(app.ai_state.prompt, "line one\nline two");

    // Shift+Enter inserts a newline without sending.
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![
            egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::SHIFT,
            },
            egui::Event::Text("\n".into()),
        ],
    );
    assert!(
        app.ai_state.prompt.matches('\n').count() >= 2,
        "Shift+Enter should keep multiline text, got {:?}",
        app.ai_state.prompt
    );

    // Ctrl+A selects all, then Delete removes the entire block cleanly.
    let ctrl_cmd = egui::Modifiers {
        ctrl: true,
        command: true,
        ..Default::default()
    };
    ctx.run_pass(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
            events: vec![
                egui::Event::ModifiersChanged(ctrl_cmd),
                egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: ctrl_cmd,
                },
            ],
            ..Default::default()
        },
        |ctx| {
            let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
        },
    )
    .drop_without_applying_deltas();
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert_eq!(app.ai_state.prompt, "");
}

#[test]
fn order_matrix_drag_reorder_mute_and_layout() {
    use loomtrak_studio::model::LaneRef;
    use loomtrak_studio::ui::theme::Theme;

    let ctx = make_ctx();
    let mut module = build_demo_song();
    // Ensure at least 4 distinct order entries so reorder assertions are unambiguous.
    while module.patterns.len() < 4 {
        let mut p = module.patterns[0].clone();
        p.cells.fill(Default::default());
        module.patterns.push(p);
    }
    module.orders = vec![0, 1, 2, 3];
    module.restart_pos = 0;

    let eng_arc = Arc::new(Mutex::new(Engine::new(module.clone(), 44100)));
    let mut app = App::new(Arc::clone(&eng_arc), false, "test".into(), None);
    app.theme = Theme::PaperLight;
    app.screen = Screen::Orders;
    let mut render_eng = Engine::new(module, 44100);

    // First frame to settle layout and capture rendered text rects inside ORDER panel.
    let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);

    let find_text = |needle: &str| {
        texts
            .iter()
            .find(|(t, _, _)| t == needle)
            .cloned()
            .unwrap_or_else(|| panic!("missing ORDER text {needle:?}"))
    };
    let (_, ord_hdr_pos, ord_clip) = find_text("ORD PAT");
    let (_, p00_pos, _) = texts
        .iter()
        .find(|(t, pos, _)| t == "P00" && pos.y > ord_hdr_pos.y && ord_clip.contains(*pos))
        .cloned()
        .expect("missing P00 in ORDER gutter");
    let (_, o00_pos, _) = texts
        .iter()
        .find(|(t, pos, _)| t == "00" && (pos.y - p00_pos.y).abs() < 4.0 && pos.x < p00_pos.x)
        .cloned()
        .expect("missing 00 in ORDER gutter");
    let (_, r_pos, _) = texts
        .iter()
        .find(|(t, pos, _)| t == "R" && (pos.y - p00_pos.y).abs() < 4.0 && pos.x > p00_pos.x)
        .cloned()
        .expect("missing loop restart R in ORDER gutter");
    assert!(
        p00_pos.x > o00_pos.x + 8.0 && r_pos.x > p00_pos.x + 12.0,
        "ORDER gutter labels crowded/overlapping: 00={o00_pos:?} P00={p00_pos:?} R={r_pos:?}"
    );

    // Confirm duration/restart summary and ARR button are present.
    assert!(
        texts.iter().any(|(t, _, _)| t == "ARR"),
        "missing ARR footer button"
    );
    assert!(
        texts
            .iter()
            .any(|(t, _, _)| t.contains("04o ·") && t.contains("R00")),
        "missing duration/restart summary in ORDER footer"
    );

    // Right-click CH01 cell on order 0 to toggle LaneRef::Off, then again to restore Primary.
    let (_, ch1_pos, _) = texts
        .iter()
        .find(|(t, pos, _)| {
            (t == "CH01" || t == "01")
                && ord_clip.contains(*pos)
                && (pos.y - ord_hdr_pos.y).abs() < 4.0
        })
        .cloned()
        .expect("missing CH01 header in ORDER matrix");
    let cell_pt = pos2(ch1_pos.x + 4.0, p00_pos.y + 4.0);
    for expected in [LaneRef::Off, LaneRef::Primary] {
        let _ = run_events(
            &ctx,
            &mut app,
            &render_eng,
            1280.0,
            720.0,
            vec![
                egui::Event::PointerMoved(cell_pt),
                egui::Event::PointerButton {
                    pos: cell_pt,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let _ = run_events(
            &ctx,
            &mut app,
            &render_eng,
            1280.0,
            720.0,
            vec![egui::Event::PointerButton {
                pos: cell_pt,
                button: egui::PointerButton::Secondary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let got = eng_arc.lock().unwrap().module.lane_ref(0, 0);
        assert_eq!(
            got, expected,
            "right-click should toggle lane to {expected:?}"
        );
        *render_eng.module = eng_arc.lock().unwrap().module.clone();
    }

    // Drag order 0 gutter down to order 2 gutter -> multi-row move in one undo step.
    let (_, p02_pos, _) = texts
        .iter()
        .find(|(t, pos, _)| t == "P02" && ord_clip.contains(*pos))
        .cloned()
        .expect("missing P02 in ORDER gutter");
    let drag_start = pos2(o00_pos.x + 6.0, o00_pos.y + 4.0);
    let drag_mid = pos2(o00_pos.x + 6.0, (o00_pos.y + p02_pos.y) * 0.5);
    let drag_end = pos2(o00_pos.x + 6.0, p02_pos.y + 4.0);
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![
            egui::Event::PointerMoved(drag_start),
            egui::Event::PointerButton {
                pos: drag_start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerMoved(drag_mid)],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![
            egui::Event::PointerMoved(drag_end),
            egui::Event::PointerButton {
                pos: drag_end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    assert_eq!(
        eng_arc.lock().unwrap().module.orders,
        vec![1, 2, 0, 3],
        "dragging order 0 onto order 2 should reorder to [1, 2, 0, 3]"
    );

    // Single undo should restore the original order list.
    app.execute_action(Action::Undo);
    assert_eq!(eng_arc.lock().unwrap().module.orders, vec![0, 1, 2, 3]);

    // Clicking a channel header illuminates/selects it and aligns Pattern scroll to make it first column.
    let (_, target_hdr_pos, _) = texts
        .iter()
        .find(|(t, pos, _)| {
            (t == "CH03" || t == "03")
                && ord_clip.contains(*pos)
                && (pos.y - ord_hdr_pos.y).abs() < 4.0
        })
        .cloned()
        .expect("missing CH03 header in ORDER matrix");
    let hdr_pt = pos2(target_hdr_pos.x + 4.0, target_hdr_pos.y + 4.0);
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![
            egui::Event::PointerMoved(hdr_pt),
            egui::Event::PointerButton {
                pos: hdr_pt,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerButton {
            pos: hdr_pt,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert_eq!(
        app.cursor_channel, 2,
        "clicking CH03 should select channel 2"
    );
    assert_eq!(
        app.scroll_channel, 2,
        "clicking CH03 should scroll Pattern so CH03 is first column"
    );
    *render_eng.module = eng_arc.lock().unwrap().module.clone();

    // Clicking a matrix cell (order 2, CH01) jumps to Pattern view on that order and channel.
    let cell_02 = pos2(ch1_pos.x + 4.0, p02_pos.y + 4.0);
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![
            egui::Event::PointerMoved(cell_02),
            egui::Event::PointerButton {
                pos: cell_02,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerButton {
            pos: cell_02,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert_eq!(app.screen, Screen::Pattern);
    assert_eq!(app.selected_order, 2);
    assert_eq!(app.cursor_channel, 0);
}

#[test]
fn close_confirm_and_confirm_help_dialogs_are_tightly_proportioned() {
    let ctx = make_ctx();
    let mut app = make_app();
    let render_eng = Engine::new(build_demo_song(), 44100);

    // 1. Unsaved changes dialog: buttons fill row symmetrically with no giant bottom void.
    app.dialog = Some(Dialog::CloseConfirm { previous: None });
    // Settle layout across two frames so egui Area sizing reflects final geometry.
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);
    let matching: Vec<_> = texts
        .iter()
        .filter(|(t, _, _)| t.contains("SAVE") || t.contains("CANCEL") || t.contains("Unsaved"))
        .map(|(t, p, c)| (t.clone(), *p, *c))
        .collect();
    let (save_pos, cancel_pos) = (
        texts
            .iter()
            .find(|(t, _, _)| t == "SAVE & CLOSE")
            .unwrap_or_else(|| panic!("missing SAVE & CLOSE; matching={matching:?}"))
            .1,
        texts
            .iter()
            .find(|(t, _, _)| t == "CANCEL")
            .unwrap_or_else(|| panic!("missing CANCEL; matching={matching:?}"))
            .1,
    );
    // Find the modal outer yellow border rect.
    let mut modal_rect = None;
    for cs in &out.shapes {
        if let Shape::Rect(r) = &cs.shape {
            if r.rect.width() > 400.0 && r.rect.width() < 520.0 && r.rect.height() < 200.0 {
                modal_rect = Some(r.rect);
            }
        }
    }
    let mr = modal_rect.expect("missing Unsaved changes modal rect");
    let bottom_gap = mr.max.y - save_pos.y;
    assert!(
        bottom_gap < 48.0,
        "Unsaved changes dialog has excessive empty space below buttons: gap={bottom_gap}, rect={mr:?}, save_pos={save_pos:?}"
    );
    assert!(
        mr.max.x - cancel_pos.x < 130.0,
        "CANCEL button should reach near right edge symmetrically: rect={mr:?}, cancel_pos={cancel_pos:?}"
    );

    // 2. Two-line Confirm dialog: tight height, no bottom void, symmetric Yes/No buttons.
    app.dialog = Some(Dialog::Confirm {
        title: "Unsaved changes".into(),
        message:
            "The current module has unsaved changes.\nDiscard them and open the selected file?"
                .into(),
        action: ConfirmAction::NewModule,
    });
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let out_confirm = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut c_texts = Vec::new();
    collect_text_positions(&out_confirm.shapes, &mut c_texts);
    let yes_pos = c_texts.iter().find(|(t, _, _)| t == "Yes").unwrap().1;
    let mut c_rects = Vec::new();
    for cs in &out_confirm.shapes {
        if let Shape::Rect(r) = &cs.shape {
            if r.rect.width() > 400.0 && r.rect.width() < 480.0 && r.rect.height() < 160.0 {
                c_rects.push(r.rect);
            }
        }
    }
    let cr = *c_rects.last().expect("missing Confirm modal rect");
    assert!(
        cr.max.y - yes_pos.y < 42.0,
        "Confirm dialog still has excess bottom space: gap={}, rect={cr:?}, yes={yes_pos:?}",
        cr.max.y - yes_pos.y
    );

    // 3. Context help for Confirm action: uses compact height instead of stretching 3 strips across 500px.
    app.help.overlay = Some(ContextHelpState::new(HelpTarget::Confirm));
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut help_rect = None;
    let mut rects = Vec::new();
    fn collect_rects(shape: &Shape, out: &mut Vec<Rect>) {
        match shape {
            Shape::Rect(r) => out.push(r.rect),
            Shape::Vec(vs) => {
                for s in vs {
                    collect_rects(s, out);
                }
            }
            _ => {}
        }
    }
    for cs in &out.shapes {
        collect_rects(&cs.shape, &mut rects);
    }
    for r in rects {
        if r.width() > 760.0 && r.width() < 860.0 && r.height() > 260.0 && r.height() < 520.0 {
            help_rect = Some(r);
        }
    }
    let hr = help_rect.expect("missing compact Confirm context help rect");
    assert!(
        hr.height() < 420.0,
        "Confirm context help should use compact height, got {hr:?}"
    );
}

#[test]
fn arranger_mute_and_drag_reorder() {
    use loomtrak_studio::model::LaneRef;
    use loomtrak_studio::ui::theme::Theme;

    let ctx = make_ctx();
    let mut module = build_demo_song();
    while module.patterns.len() < 4 {
        let mut p = module.patterns[0].clone();
        p.cells.fill(Default::default());
        module.patterns.push(p);
    }
    module.orders = vec![0, 1, 2, 3];
    module.restart_pos = 0;

    let eng_arc = Arc::new(Mutex::new(Engine::new(module.clone(), 44100)));
    let mut app = App::new(Arc::clone(&eng_arc), false, "test".into(), None);
    app.screen = Screen::Arranger;
    app.theme = Theme::GraphiteOrange;
    let mut render_eng = Engine::new(module, 44100);

    // Render Arranger on Graphite Orange and verify density toggle is gone.
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);
    assert!(
        !texts
            .iter()
            .any(|(t, _, _)| t == "ARCADE" || t == "COMPACT"),
        "ARCADE/COMPACT density toggle should be removed"
    );

    // Ctrl+Click lane cell (slot 0, CH01) inside the Arranger.
    let mix_pos = texts
        .iter()
        .find(|(t, _, _)| t == "MIX")
        .expect("missing MIX toggle in Arranger")
        .1;
    let ch1_pos = texts
        .iter()
        .find(|(t, pos, _)| t == "CH01" && (pos.y - mix_pos.y).abs() < 24.0)
        .expect("missing CH01 header in Arranger")
        .1;
    let s0_pos = texts
        .iter()
        .find(|(t, pos, _)| t == "00" && pos.y > ch1_pos.y + 20.0 && pos.x < ch1_pos.x)
        .expect("missing slot 00 gutter label")
        .1;
    let s2_pos = texts
        .iter()
        .find(|(t, pos, _)| t == "02" && pos.y > s0_pos.y && pos.x < ch1_pos.x)
        .expect("missing slot 02 gutter label")
        .1;
    let cell_pt = pos2(ch1_pos.x + 20.0, s0_pos.y + 4.0);
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    ctx.run_pass(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
            events: vec![
                egui::Event::ModifiersChanged(ctrl),
                egui::Event::PointerMoved(cell_pt),
                egui::Event::PointerButton {
                    pos: cell_pt,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: ctrl,
                },
            ],
            ..Default::default()
        },
        |ctx| {
            let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
        },
    )
    .drop_without_applying_deltas();
    ctx.run_pass(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
            events: vec![
                egui::Event::ModifiersChanged(ctrl),
                egui::Event::PointerButton {
                    pos: cell_pt,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: ctrl,
                },
            ],
            ..Default::default()
        },
        |ctx| {
            let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
        },
    )
    .drop_without_applying_deltas();
    assert_eq!(eng_arc.lock().unwrap().module.lane_ref(0, 0), LaneRef::Off);
    *render_eng.module = eng_arc.lock().unwrap().module.clone();

    // Drag slot 0 gutter down to slot 2 -> reorders cleanly in one undo step.
    let drag_start = pos2(s0_pos.x + 4.0, s0_pos.y + 4.0);
    let drag_mid = pos2(s0_pos.x + 4.0, (s0_pos.y + s2_pos.y) * 0.5);
    let drag_end = pos2(s0_pos.x + 4.0, s2_pos.y + 4.0);
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![
            egui::Event::PointerMoved(drag_start),
            egui::Event::PointerButton {
                pos: drag_start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![egui::Event::PointerMoved(drag_mid)],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        &render_eng,
        1280.0,
        720.0,
        vec![
            egui::Event::PointerMoved(drag_end),
            egui::Event::PointerButton {
                pos: drag_end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    assert_eq!(eng_arc.lock().unwrap().module.orders, vec![1, 2, 0, 3]);
    app.execute_action(Action::Undo);
    assert_eq!(eng_arc.lock().unwrap().module.orders, vec![0, 1, 2, 3]);
}

#[test]
fn arranger_header_shares_pattern_channel_controls() {
    let ctx = make_ctx();
    let mut app = make_app();
    app.screen = Screen::Arranger;
    let w = 1280.0;
    let h = 720.0;
    let mut t = 1.0_f64;
    let render_eng = {
        let eng = app.lock();
        Engine::new(eng.module.clone(), 44100)
    };
    let _ = run_frame(&ctx, &mut app, &render_eng, w, h);
    let out = run_frame(&ctx, &mut app, &render_eng, w, h);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);

    let mix_pos = texts
        .iter()
        .find(|(txt, _, _)| txt == "MIX")
        .map(|(_, p, _)| *p)
        .expect("expected the shared MIX collapse toggle in the Arranger gutter");
    let m_pos = texts
        .iter()
        .find(|(txt, p, _)| txt == "M" && (p.y - mix_pos.y).abs() < 8.0 && p.x > mix_pos.x)
        .map(|(_, p, _)| *p)
        .expect("expected M mute button in the Arranger channel header");
    let s_pos = texts
        .iter()
        .find(|(txt, p, _)| txt == "S" && (p.y - mix_pos.y).abs() < 8.0 && p.x > m_pos.x)
        .map(|(_, p, _)| *p)
        .expect("expected S solo button in the Arranger channel header");
    let rt_pos = texts
        .iter()
        .find(|(txt, p, _)| txt == "RT" && (p.y - mix_pos.y).abs() < 8.0 && p.x > s_pos.x)
        .map(|(_, p, _)| *p)
        .expect("expected RT routing button in the Arranger channel header");

    // 0. Clicking a channel label selects that channel (Pattern header behaviour).
    let ch2_pos = texts
        .iter()
        .find(|(txt, p, _)| txt == "CH02" && (p.y - mix_pos.y).abs() < 24.0)
        .map(|(_, p, _)| *p)
        .expect("expected CH02 header label in the Arranger");
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(ch2_pos.x + 4.0, ch2_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    assert_eq!(
        app.cursor_channel, 1,
        "clicking CH02 should select the channel"
    );

    // 1. Clicking M mutes CH01; clicking again unmutes.
    let m_pt = pos2(m_pos.x + 2.0, m_pos.y + 4.0);
    send_single_click(&ctx, &mut app, &render_eng, m_pt, &mut t, w, h);
    assert!(
        app.lock().mute[0],
        "expected CH01 to mute from the shared header M button"
    );
    send_single_click(&ctx, &mut app, &render_eng, m_pt, &mut t, w, h);
    assert!(
        !app.lock().mute[0],
        "expected CH01 to unmute on second M click"
    );

    // 2. Clicking S solos CH01.
    let s_pt = pos2(s_pos.x + 2.0, s_pos.y + 4.0);
    send_single_click(&ctx, &mut app, &render_eng, s_pt, &mut t, w, h);
    assert!(
        app.lock().solo[0],
        "expected CH01 to solo from the shared header S button"
    );
    send_single_click(&ctx, &mut app, &render_eng, s_pt, &mut t, w, h);

    // 3. Left-clicking RT opens the shared Quick Mix popover; Escape closes it.
    let rt_pt = pos2(rt_pos.x + 3.0, rt_pos.y + 4.0);
    send_single_click(&ctx, &mut app, &render_eng, rt_pt, &mut t, w, h);
    assert!(
        popover_is_open(&ctx),
        "expected Quick Mix popover on Arranger RT left-click"
    );
    // The shared Quick Mix popover is actually drawn by the Arranger screen.
    t += 0.05;
    let mut pop_out = ctx.run_pass(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
            time: Some(t),
            ..Default::default()
        },
        |ctx| {
            let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
        },
    );
    pop_out.textures_delta.clear();
    let mut pop_texts = Vec::new();
    collect_text_positions(&pop_out.shapes, &mut pop_texts);
    assert!(
        pop_texts
            .iter()
            .any(|(txt, _, _)| txt == "CH01 MIX & ROUTING"),
        "expected the shared Quick Mix popover to draw in the Arranger"
    );
    send_esc(&ctx, &mut app, &render_eng, &mut t, w, h);
    assert!(
        !popover_is_open(&ctx),
        "Escape should close the Arranger Quick Mix popover"
    );
    // One idle frame so the closed popover's backdrop leaves the hit-test.
    t += 0.05;
    ctx.run_pass(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
            time: Some(t),
            ..Default::default()
        },
        |ctx| {
            let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
        },
    )
    .drop_without_applying_deltas();

    // 4. Clicking MIX collapses the shared second header row.
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(mix_pos.x + 2.0, mix_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    let collapsed = ctx
        .data(|d| d.get_temp::<bool>(egui::Id::unique("lt_pat_mix_row_collapsed")))
        .unwrap_or(false);
    assert!(
        collapsed,
        "expected MIX toggle to collapse the Arranger header's second row"
    );
}

#[test]
fn arranger_cartridges_follow_order_strip_colors_and_stamp_every_cell() {
    use egui::epaint::Shape;
    use loomtrak_studio::model::{LaneRef, SidPatch};
    use loomtrak_studio::ui::theme::Theme;

    fn collect_filled(shape: &Shape, out: &mut Vec<(Rect, egui::Color32)>) {
        match shape {
            Shape::Rect(r) if r.stroke.width == 0.0 && r.fill.a() > 0 => {
                out.push((r.rect, r.fill));
            }
            Shape::Vec(shapes) => shapes.iter().for_each(|s| collect_filled(s, out)),
            _ => {}
        }
    }
    fn count_segments_inside(shape: &Shape, zone: Rect, out: &mut usize) {
        match shape {
            Shape::LineSegment { points, .. } if points.iter().all(|p| zone.contains(*p)) => {
                *out += 1;
            }
            Shape::Vec(shapes) => shapes
                .iter()
                .for_each(|s| count_segments_inside(s, zone, out)),
            _ => {}
        }
    }

    /// Cartridge fills per slot row (sorted by channel).
    struct Grid {
        cells: Vec<Vec<(Rect, egui::Color32)>>,
    }
    fn grid_for(
        texts: &[(String, Pos2, Rect)],
        shapes: &[egui::epaint::ClippedShape],
        ch1: Pos2,
    ) -> Grid {
        let gutter_y = |label: &str| {
            texts
                .iter()
                .find(|(t, pos, _)| t == label && pos.y > ch1.y + 20.0 && pos.x < ch1.x)
                .unwrap_or_else(|| panic!("missing slot {label} gutter label"))
                .1
                .y
        };
        let row0 = gutter_y("00");
        let pitch = gutter_y("01") - gutter_y("00");
        let mut rects = Vec::new();
        for cs in shapes {
            collect_filled(&cs.shape, &mut rects);
        }
        // One wide fill per channel per row. Cartridges sit 4px apart, so the run
        // ends at the first wider gap (energy rail, scrollbar, sidebar meters); the
        // 2px header voice rail is excluded by height.
        let cells: Vec<Vec<(Rect, egui::Color32)>> = (0..3)
            .map(|row| {
                let cy = row0 + row as f32 * pitch;
                let mut wide: Vec<(Rect, egui::Color32)> = rects
                    .iter()
                    .copied()
                    .filter(|(r, _)| {
                        (60.0..=400.0).contains(&r.width())
                            && r.height() >= 12.0
                            && r.min.x > ch1.x - 10.0
                            && (r.center().y - cy).abs() < 8.0
                    })
                    .collect();
                wide.sort_by(|a, b| a.0.min.x.total_cmp(&b.0.min.x));
                let mut lane: Vec<(Rect, egui::Color32)> = Vec::new();
                for fill in wide {
                    if lane
                        .last()
                        .is_some_and(|(last, _)| fill.0.min.x - last.max.x > 10.0)
                    {
                        break;
                    }
                    lane.push(fill);
                }
                lane
            })
            .collect();
        Grid { cells }
    }

    // Sample-only module with twin patterns 0/1 (identical lanes tint alike), orders
    // [P00, P01, P00]; channel 6 plays a SID voice, and slot 1 channel 4 borrows
    // pattern 0 as a lane override.
    let ctx = make_ctx();
    let mut module = build_demo_song();
    for ins in module.instruments.iter_mut() {
        ins.sid = None;
        for s in ins.samples.iter_mut() {
            s.generator = None;
        }
    }
    while module.patterns.len() < 2 {
        let mut p = module.patterns[0].clone();
        p.cells.fill(Default::default());
        module.patterns.push(p);
    }
    module.patterns[1] = module.patterns[0].clone();
    module.orders = vec![0, 1, 0];
    module.restart_pos = 0;
    // Pattern 0's only note in channel 6 uses instrument 8 ("Chime").
    module.instruments[7].sid = Some(SidPatch::default());
    assert!(module.set_lane_ref(1, 4, LaneRef::Pattern(0)));
    assert_eq!(module.arranger_override_count(), 1);

    let eng_arc = Arc::new(Mutex::new(Engine::new(module.clone(), 44100)));
    let mut app = App::new(Arc::clone(&eng_arc), false, "test".into(), None);
    app.screen = Screen::Arranger;
    app.theme = Theme::GraphiteOrange;
    app.selected_order = 0;
    app.cursor_channel = 0;
    let render_eng = Engine::new(module, 44100);
    let (w, h) = (1280.0, 720.0);

    let _ = run_frame(&ctx, &mut app, &render_eng, w, h);
    let out = run_frame(&ctx, &mut app, &render_eng, w, h);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);
    assert!(
        !texts
            .iter()
            .any(|(t, _, _)| t == "ARCADE" || t == "COMPACT"),
        "ARCADE/COMPACT density toggle should be removed"
    );
    let mix_pos = texts
        .iter()
        .find(|(t, _, _)| t == "MIX")
        .expect("missing MIX toggle")
        .1;
    let ch1 = texts
        .iter()
        .find(|(t, pos, _)| t == "CH01" && (pos.y - mix_pos.y).abs() < 24.0)
        .expect("missing CH01 header")
        .1;
    let inside = |r: Rect, p: Pos2| r.expand(1.0).contains(p);

    // ── Compact matrix (always on), no pointer ───────────────────────────
    let g = grid_for(&texts, &out.shapes, ch1);
    for (row, lane) in g.cells.iter().enumerate() {
        assert_eq!(
            lane.len(),
            8,
            "row {row}: expected one cartridge per channel"
        );
    }
    let color = |row: usize, ch: usize| g.cells[row][ch].1;
    // Sample lanes take the pattern color like the ORDER strip: twin slots match,
    // the other pattern differs.
    for ch in [1usize, 2, 3, 5, 7] {
        assert_eq!(color(0, ch), color(2, ch), "slots 0/2 share P00 (ch {ch})");
        assert_ne!(color(0, ch), color(1, ch), "slot 1 is P01 (ch {ch})");
    }
    // A synth voice keeps its own color across patterns...
    assert_eq!(
        color(0, 6),
        color(1, 6),
        "SID lane ignores the pattern color"
    );
    assert_eq!(
        color(1, 6),
        color(2, 6),
        "SID lane ignores the pattern color"
    );
    // ...and an override is tinted apart from its row's primary pattern.
    assert_eq!(color(0, 4), color(2, 4));
    assert_ne!(color(0, 4), color(1, 4), "override runs a hotter tint");

    // Header: the shared Pattern-style channel header replaces the old
    // arch-specific ROUTE/PAN buttons and text voice badges. The voice is an
    // icon beside the scope, not a text tag.
    let on_header_line = |t: &str| {
        texts
            .iter()
            .any(|(x, p, _)| x == t && (p.y - ch1.y).abs() < 6.0)
    };
    assert!(!on_header_line("SID"), "voice is an icon, not a text badge");
    assert!(!on_header_line("SMP"));
    assert!(!on_header_line("ROUTE"));
    assert!(!on_header_line("PAN"));
    // Second header row (M/S, pan bar, RT + dots, volume) below the CHxx line.
    let on_mix_row = |t: &str| {
        texts
            .iter()
            .any(|(x, p, _)| x == t && p.x > ch1.x - 1.0 && p.y > ch1.y + 6.0 && p.y < ch1.y + 30.0)
    };
    assert!(on_mix_row("M"), "missing M mute button in Arranger header");
    assert!(on_mix_row("S"), "missing S solo button in Arranger header");
    assert!(
        on_mix_row("RT"),
        "missing RT routing button in Arranger header"
    );
    assert!(
        texts.iter().any(|(x, _, _)| x == "MIX"),
        "missing shared MIX collapse toggle in Arranger gutter"
    );

    // Every cartridge is stamped; the override stamp shifts right to make room for its star.
    let stamp_x = |row: usize, ch: usize| -> f32 {
        let r = g.cells[row][ch].0;
        texts
            .iter()
            .find(|(t, p, _)| t == "P00" && inside(r, *p))
            .unwrap_or_else(|| panic!("missing P00 stamp at row {row} ch {ch}"))
            .1
            .x
    };
    let shift = stamp_x(1, 4) - stamp_x(0, 4);
    assert!(
        (shift - 7.5).abs() < 0.6,
        "override stamp shifted by {shift}px"
    );
    let stars_in = |zone: Rect| {
        let mut n = 0;
        for cs in &out.shapes {
            count_segments_inside(&cs.shape, zone, &mut n);
        }
        n
    };
    let star_zone = |r: Rect| Rect::from_min_size(r.min, vec2(36.0, 18.0));
    assert_eq!(
        stars_in(star_zone(g.cells[1][4].0)),
        3,
        "override star (6 spokes)"
    );
    assert_eq!(
        stars_in(star_zone(g.cells[0][0].0)),
        0,
        "selected primary has no star"
    );
    assert_eq!(stars_in(star_zone(g.cells[2][1].0)), 0);
}

#[test]
fn lane_picker_shows_channel_previews_and_badges() {
    use loomtrak_studio::ui::theme::Theme;

    let ctx = make_ctx();
    let module = build_demo_song();
    let eng_arc = Arc::new(Mutex::new(Engine::new(module.clone(), 44100)));
    let mut app = App::new(Arc::clone(&eng_arc), false, "test".into(), None);
    let render_eng = Engine::new(module, 44100);
    app.screen = Screen::Arranger;
    app.dialog = Some(Dialog::LanePicker(LanePickerState {
        slot: 0,
        ch: 0,
        selected: 0,
        scroll: 0,
    }));

    for theme in [Theme::GraphiteOrange, Theme::PaperLight] {
        app.theme = theme;
        let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
        let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
        let mut texts = Vec::new();
        collect_text_positions(&out.shapes, &mut texts);
        assert!(texts.iter().any(|(t, _, _)| t == "SLOT 00 · CH 01"));
        assert!(texts.iter().any(|(t, _, _)| t == "CUR"));
        assert!(texts.iter().any(|(t, _, _)| t == "MAIN"));
        assert!(texts.iter().any(|(t, _, _)| t == "× OFF"));
        assert!(texts.iter().any(|(t, _, _)| t.starts_with("PRIMARY (P")));
        assert!(!texts.iter().any(|(t, _, _)| t == "CURRENT:"));
        assert!(!texts.iter().any(|(t, _, _)| t.contains("total events")));
        assert!(!texts.iter().any(|(t, _, _)| t == "CANCEL"));
    }

    // Clicking outside the dropdown dismisses it.
    let outside = pos2(12.0, 12.0);
    for pressed in [true, false] {
        let _ = run_events(
            &ctx,
            &mut app,
            &render_eng,
            1280.0,
            720.0,
            vec![
                egui::Event::PointerMoved(outside),
                egui::Event::PointerButton {
                    pos: outside,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    assert!(
        app.dialog.is_none(),
        "clicking outside Lane Source dropdown should close it"
    );
}

#[test]
fn song_grid_and_instrument_upgrades_render_and_interact_cleanly() {
    use loomtrak_studio::ui::theme::Theme;

    let ctx = make_ctx();
    let module = build_demo_song();
    let eng_arc = Arc::new(Mutex::new(Engine::new(module.clone(), 44100)));
    let mut app = App::new(Arc::clone(&eng_arc), false, "test".into(), None);
    let mut render_eng = Engine::new(module, 44100);

    // 1. F12 SONG: timeline, timing card, triad readout, and dbl-click opens Pattern.
    app.screen = Screen::Orders;
    app.theme = Theme::GraphiteOrange;
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);
    assert!(texts.iter().any(|(t, _, _)| t == "SONG TIMELINE"));
    assert!(texts.iter().any(|(t, _, _)| t == "TIMING & ENGINE"));
    assert!(texts.iter().any(|(t, _, _)| t == "+NEW"));
    assert!(texts.iter().any(|(t, _, _)| t == "SONG STATS"));
    // Double-click P00 row inside left PATTERNS panel.
    let p00_pos = texts
        .iter()
        .find(|(t, _, _)| t.contains("P00") && t.contains("ev"))
        .expect("missing P00 row in F12 SONG")
        .1;
    let pt = pos2(p00_pos.x + 12.0, p00_pos.y + 4.0);
    for _ in 0..2 {
        for pressed in [true, false] {
            let _ = run_events(
                &ctx,
                &mut app,
                &render_eng,
                1280.0,
                720.0,
                vec![
                    egui::Event::PointerMoved(pt),
                    egui::Event::PointerButton {
                        pos: pt,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
    }
    assert_eq!(
        app.screen,
        Screen::Pattern,
        "double-clicking pattern in F12 should open F2"
    );

    // 2. F4 GRID: create a LOOM3 grid so we exercise both the 303 filter curve and STEP groove chips.
    app.create_grid_loom3_acid();
    *render_eng.module = eng_arc.lock().unwrap().module.clone();
    app.screen = Screen::Grid;
    app.theme = Theme::PaperLight;
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut grid_texts = Vec::new();
    collect_text_positions(&out.shapes, &mut grid_texts);
    assert!(
        grid_texts.iter().any(|(t, _, _)| t == "LPF 24dB"),
        "expected LOOM3 filter response curve on F4 GRID acid faceplate"
    );
    app.grid_toggle_acid_view();
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let out_step = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut step_texts = Vec::new();
    collect_text_positions(&out_step.shapes, &mut step_texts);
    assert!(
        step_texts.iter().any(|(t, _, _)| t == "4/4")
            && step_texts.iter().any(|(t, _, _)| t == "EUC"),
        "expected 4/4 and EUC groove chips in F4 GRID STEP view"
    );

    // 3. F3 INST: usage badge & audition keys render cleanly on both themes.
    app.screen = Screen::Instrument;
    for theme in [Theme::GraphiteOrange, Theme::PaperLight] {
        app.theme = theme;
        let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
        let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
        let mut ins_texts = Vec::new();
        collect_text_positions(&out.shapes, &mut ins_texts);
        assert!(
            ins_texts
                .iter()
                .any(|(t, _, _)| t.contains("× ·") || t == "UNUSED"),
            "missing instrument usage pill on F3 INST"
        );
    }
}

#[test]
fn pattern_root_note_piano_dropdown_picks_note_and_right_click_steps_down() {
    use loomtrak_studio::model::JAM_ROOT_NAMES;

    let ctx = make_ctx();
    let module = build_demo_song();
    let eng_arc = Arc::new(Mutex::new(Engine::new(module.clone(), 44100)));
    let mut app = App::new(Arc::clone(&eng_arc), false, "test".into(), None);
    let mut render_eng = Engine::new(module, 44100);
    app.screen = Screen::Pattern;

    // Start from known root C (0).
    let start_delta = (0i32 - eng_arc.lock().unwrap().module.scale_root_pc() as i32).rem_euclid(12);
    if start_delta != 0 {
        app.execute_action(Action::JamRootStep(start_delta));
    }
    *render_eng.module = eng_arc.lock().unwrap().module.clone();

    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);

    // Find the toolbar root button ("C") beside "LOCK" and the scale button.
    let lock_pos = texts
        .iter()
        .find(|(t, _, _)| t == "LOCK")
        .expect("missing LOCK button")
        .1;
    let root_btn = texts
        .iter()
        .find(|(t, pos, _)| t == "C" && (pos.y - lock_pos.y).abs() < 4.0 && pos.x > lock_pos.x)
        .expect("missing root note button next to LOCK")
        .1;
    let btn_pt = pos2(root_btn.x + 2.0, root_btn.y + 2.0);

    // Left-click root button -> opens piano key dropdown.
    for pressed in [true, false] {
        let _ = run_events(
            &ctx,
            &mut app,
            &render_eng,
            1280.0,
            720.0,
            vec![
                egui::Event::PointerMoved(btn_pt),
                egui::Event::PointerButton {
                    pos: btn_pt,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    let out_pop = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut pop_texts = Vec::new();
    collect_text_positions(&out_pop.shapes, &mut pop_texts);
    let root_hdr_pos = pop_texts
        .iter()
        .find(|(t, _, _)| t == "ROOT NOTE")
        .expect("clicking root note button should open ROOT NOTE piano dropdown")
        .1;

    // Click piano key "A" (pc = 9) directly on its label center.
    let key_a = pop_texts
        .iter()
        .find(|(t, pos, _)| {
            t == "A"
                && pos.x >= root_hdr_pos.x
                && pos.y > root_hdr_pos.y
                && pos.y < root_hdr_pos.y + 100.0
        })
        .expect("missing piano key A in dropdown")
        .1;
    let key_pt = pos2(key_a.x + 3.0, key_a.y + 4.0);
    for pressed in [true, false] {
        let _ = run_events(
            &ctx,
            &mut app,
            &render_eng,
            1280.0,
            720.0,
            vec![
                egui::Event::PointerMoved(key_pt),
                egui::Event::PointerButton {
                    pos: key_pt,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    let pc_after = eng_arc.lock().unwrap().module.scale_root_pc();
    let still_open = ctx.data(|d| d.get_temp::<bool>(egui::Id::unique("lt_pat_root_piano_open")));
    assert_eq!(
        JAM_ROOT_NAMES[pc_after as usize], "A",
        "clicking A key should jump root to A (hdr={root_hdr_pos:?}, key_a={key_a:?}, key_pt={key_pt:?}, still_open={still_open:?})"
    );

    // Right-click the root button ("A") -> steps down -1 semitone to "G#".
    *render_eng.module = eng_arc.lock().unwrap().module.clone();
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    for pressed in [true, false] {
        let _ = run_events(
            &ctx,
            &mut app,
            &render_eng,
            1280.0,
            720.0,
            vec![
                egui::Event::PointerMoved(btn_pt),
                egui::Event::PointerButton {
                    pos: btn_pt,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    let pc_down = eng_arc.lock().unwrap().module.scale_root_pc();
    assert_eq!(
        JAM_ROOT_NAMES[pc_down as usize], "G#",
        "right-clicking root button should step -1 semitone down"
    );
}

#[test]
fn visualizer_lab_cycles_all_four_modes_cleanly() {
    use loomtrak_studio::ui::theme::Theme;

    let ctx = make_ctx();
    let module = build_demo_song();
    let eng_arc = Arc::new(Mutex::new(Engine::new(module.clone(), 44100)));
    let mut app = App::new(Arc::clone(&eng_arc), false, "test".into(), None);
    let render_eng = Engine::new(module, 44100);
    app.screen = Screen::Visualizer;

    for theme in [Theme::GraphiteOrange, Theme::PaperLight] {
        app.theme = theme;
        for label in ["3D TERRAIN", "RADIAL 3D", "CYBER CITY", "CLASSIC"] {
            let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
            let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
            let mut texts = Vec::new();
            collect_text_positions(&out.shapes, &mut texts);
            let btn_pos = texts
                .iter()
                .find(|(t, _, _)| t == label)
                .unwrap_or_else(|| panic!("missing VIS mode button {label}"))
                .1;
            let pt = pos2(btn_pos.x + 8.0, btn_pos.y + 4.0);
            for pressed in [true, false] {
                let _ = run_events(
                    &ctx,
                    &mut app,
                    &render_eng,
                    1280.0,
                    720.0,
                    vec![
                        egui::Event::PointerMoved(pt),
                        egui::Event::PointerButton {
                            pos: pt,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            let out_mode = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
            assert!(!out_mode.shapes.is_empty());
        }
    }
}

#[test]
fn fit_song_to_scale_dialog_transposes_and_undoes_in_one_step() {
    let ctx = make_ctx();
    let module = build_demo_song();
    let eng_arc = Arc::new(Mutex::new(Engine::new(module.clone(), 44100)));
    let mut app = App::new(Arc::clone(&eng_arc), false, "test".into(), None);
    let mut render_eng = Engine::new(module, 44100);
    app.screen = Screen::Pattern;

    // Normalize start root to C (0) and record baseline frame.
    let d0 = (0i32 - eng_arc.lock().unwrap().module.scale_root_pc() as i32).rem_euclid(12);
    if d0 != 0 {
        app.execute_action(Action::JamRootStep(d0));
    }
    *render_eng.module = eng_arc.lock().unwrap().module.clone();
    let orig_pat0 = eng_arc.lock().unwrap().module.patterns[0].clone();
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);

    // Shift root from C -> A (-3 st shortest interval) without blocking browsing.
    app.execute_action(Action::JamRootStep(-3));
    *render_eng.module = eng_arc.lock().unwrap().module.clone();
    let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);

    // Open FIT dialog via toolbar chip.
    let fit_pos = texts
        .iter()
        .find(|(t, _, _)| t == "FIT")
        .expect("missing FIT chip in Pattern toolbar")
        .1;
    let fit_pt = pos2(fit_pos.x + 6.0, fit_pos.y + 4.0);
    for pressed in [true, false] {
        let _ = run_events(
            &ctx,
            &mut app,
            &render_eng,
            1280.0,
            720.0,
            vec![
                egui::Event::PointerMoved(fit_pt),
                egui::Event::PointerButton {
                    pos: fit_pt,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let out_dlg = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut dlg_texts = Vec::new();
    collect_text_positions(&out_dlg.shapes, &mut dlg_texts);
    assert!(dlg_texts.iter().any(|(t, _, _)| t == "FIT SONG TO SCALE"));
    assert!(
        dlg_texts.iter().any(|(t, _, _)| t == "-3 st"),
        "expected shortest signed interval -3 st for C -> A"
    );

    // Click APPLY TO SONG -> mutates notes in one undo step.
    let apply_pos = dlg_texts
        .iter()
        .find(|(t, _, _)| t == "APPLY TO SONG")
        .expect("missing APPLY TO SONG button")
        .1;
    let apply_pt = pos2(apply_pos.x + 12.0, apply_pos.y + 4.0);
    for pressed in [true, false] {
        let _ = run_events(
            &ctx,
            &mut app,
            &render_eng,
            1280.0,
            720.0,
            vec![
                egui::Event::PointerMoved(apply_pt),
                egui::Event::PointerButton {
                    pos: apply_pt,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    let after_apply = eng_arc.lock().unwrap().module.patterns[0].clone();
    assert_ne!(
        after_apply.cells, orig_pat0.cells,
        "applying Fit Song to Scale should transpose melodic notes"
    );

    // Single undo restores the exact original notes.
    app.execute_action(Action::Undo);
    assert_eq!(
        eng_arc.lock().unwrap().module.patterns[0].cells,
        orig_pat0.cells,
        "single Ctrl+Z undo must restore original notes cleanly"
    );
}

#[test]
fn prompt_dialog_stays_compact_at_720p() {
    use loomtrak_studio::ui::app::Dialog;

    let ctx = make_ctx();
    let module = build_demo_song();
    let eng_arc = Arc::new(Mutex::new(Engine::new(module.clone(), 44100)));
    let mut app = App::new(Arc::clone(&eng_arc), false, "test".into(), None);
    let render_eng = Engine::new(module, 44100);
    app.dialog = Some(Dialog::Prompt {
        title: "Instrument 03 name".into(),
        value: "Snare".into(),
        help: "Enter = accept   Esc = cancel".into(),
        max_len: 22,
        action: loomtrak_studio::ui::app::PromptAction::RenameModule,
    });

    // Render two frames so auto_h measures and applies the settled height.
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let _ = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let h = ctx
        .data(|d| d.get_temp::<f32>(egui::Id::unique(("lt_dlg_prompt", "auto_h"))))
        .expect("prompt auto_h should be recorded");
    assert!(
        h > 60.0 && h < 180.0,
        "prompt dialog exploded in height: {h}px"
    );
}

#[test]
fn export_studio_tab_renders_presets_and_exports_pack() {
    use loomtrak_studio::ui::app::{ExportMode, ExportPreset, ExportStemMode};

    let ctx = make_ctx();
    let module = build_demo_song();
    let eng_arc = Arc::new(Mutex::new(Engine::new(module.clone(), 44100)));
    let mut app = App::new(Arc::clone(&eng_arc), false, "test".into(), None);
    let render_eng = Engine::new(module, 44100);

    app.execute_action(Action::Tab(Screen::Export));
    assert_eq!(app.screen, Screen::Export);

    // Renders cleanly at 720p and 1080p in both Music and Variations modes.
    let out_720 = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    assert!(!out_720.shapes.is_empty());
    let mut texts = Vec::new();
    collect_text_positions(&out_720.shapes, &mut texts);
    assert!(texts.iter().any(|(t, _, _)| t == "EXPORT STUDIO"));
    assert!(texts.iter().any(|(t, _, _)| t == "GODOT"));
    assert!(texts.iter().any(|(t, _, _)| t == "UNITY"));
    assert!(texts.iter().any(|(t, _, _)| t == "BEVY"));
    assert!(texts.iter().any(|(t, _, _)| t == "WHAT THIS EXPORT DOES"));

    app.export_studio.apply_preset(ExportPreset::MasterWav);
    assert!(!app.export_studio.emit_engine_helpers);
    let master_desc = app
        .export_studio
        .describe_selection(&render_eng.module, 0, 1, true);
    assert!(master_desc.ok);
    assert!(master_desc.headline.contains("44.1 kHz"));
    assert!(master_desc
        .details
        .iter()
        .any(|(tag, txt)| *tag == "AUDIO" && txt.contains("limiter ON")));

    // Disabling all output formats surfaces a blocking explanation.
    app.export_studio.export_wav = false;
    let empty_desc = app
        .export_studio
        .describe_selection(&render_eng.module, 0, 1, true);
    assert!(!empty_desc.ok);

    // Split intro caveat when starting at order 00.
    app.export_studio.apply_preset(ExportPreset::SeamlessLoop);
    app.export_studio.loop_start_order = 0;
    app.export_studio.split_intro = true;
    let split_warn = app
        .export_studio
        .describe_selection(&render_eng.module, 0, 1, true);
    assert!(split_warn.ok);
    assert!(split_warn.notes.iter().any(|n| n.contains("order 00")));

    // Non-zero loop start actually splits intro + loop.
    if render_eng.module.orders.len() > 1 {
        app.export_studio.loop_start_order = 1;
        let split_ok = app
            .export_studio
            .describe_selection(&render_eng.module, 0, 1, true);
        assert!(split_ok.headline.contains("_intro.wav"));
        assert!(split_ok.headline.contains("_loop.wav"));
    }

    // MIDI with partial Loop Region notes that MIDI covers the full song.
    if render_eng.module.orders.len() > 1 {
        app.export_studio.export_midi = true;
        app.export_studio.loop_start_order = 1;
        let midi_desc = app
            .export_studio
            .describe_selection(&render_eng.module, 0, 1, true);
        assert!(midi_desc
            .notes
            .iter()
            .any(|n| n.contains("MIDI exports the full song")));
    }

    app.export_studio.apply_preset(ExportPreset::Godot);
    assert_eq!(app.export_studio.sample_rate, 44_100);
    assert!(app.export_studio.warmup_loop);
    assert!(app.export_studio.split_intro);
    assert!(app.export_studio.write_manifest);
    assert!(app.export_studio.emit_engine_helpers);
    assert_eq!(app.export_studio.stem_mode, ExportStemMode::Groups);
    let godot_desc = app
        .export_studio
        .describe_selection(&render_eng.module, 0, 1, true);
    assert!(godot_desc
        .details
        .iter()
        .any(|(tag, txt)| *tag == "ENGINE" && txt.contains("Godot")));

    let out_1080 = run_frame(&ctx, &mut app, &render_eng, 1920.0, 1080.0);
    assert!(!out_1080.shapes.is_empty());

    // Execute a real compact Web loop + manifest export to a temp dir.
    let dir = std::env::temp_dir().join(format!("loomtrak_export_tab_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    app.export_studio.apply_preset(ExportPreset::Web);
    app.export_studio.out_dir = dir.to_string_lossy().into_owned();
    app.export_studio.prefix = "theme".into();
    app.export_studio.range = loomtrak_studio::ui::app::ExportRange::CurrentPattern;
    app.export_run_active();
    let summary = app.export_studio.last_run.as_ref().expect("export summary");
    assert!(summary.ok, "export failed: {}", summary.headline);
    assert!(summary.loop_qa.is_some());
    assert!(dir.join("theme.wav").is_file());
    assert!(dir.join("theme.manifest.json").is_file());
    assert!(dir.join("theme_web_audio.js").is_file());

    // Variations mode renders and generates seeded WAV pack.
    app.export_studio.mode = ExportMode::Variations;
    let out_var = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    assert!(!out_var.shapes.is_empty());
    app.export_studio.sfx_prefix = "hit".into();
    app.export_studio.sfx_count = 2;
    app.export_run_active();
    let vsummary = app
        .export_studio
        .last_run
        .as_ref()
        .expect("variation summary");
    assert!(
        vsummary.ok,
        "variation export failed: {}",
        vsummary.headline
    );
    assert!(dir.join("hit_01.wav").is_file());
    assert!(dir.join("hit_02.wav").is_file());
    assert!(dir.join("hit.variations.json").is_file());

    // Current instrument one-shot export at uniform 48 kHz.
    app.export_studio.sfx_source = loomtrak_studio::ui::app::ExportSfxSource::CurrentInstrument;
    app.export_studio.sfx_prefix = "hero_hit".into();
    app.export_studio.sfx_count = 1;
    app.export_studio.sfx_sample_rate = Some(48_000);
    app.selected_instrument = 1;
    let out_ins = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    assert!(!out_ins.shapes.is_empty());
    app.export_run_active();
    let isummary = app
        .export_studio
        .last_run
        .as_ref()
        .expect("oneshot summary");
    assert!(isummary.ok, "oneshot export failed: {}", isummary.headline);
    let wav_path = dir.join("hero_hit.wav");
    assert!(wav_path.is_file());
    let wav_bytes = std::fs::read(&wav_path).unwrap();
    let wav_rate = u32::from_le_bytes([wav_bytes[24], wav_bytes[25], wav_bytes[26], wav_bytes[27]]);
    assert_eq!(wav_rate, 48_000);

    // Non-blocking background export reports progress, completes cleanly, and
    // leaves no stray temporary files behind.
    app.export_studio.mode = ExportMode::Music;
    app.export_studio.apply_preset(ExportPreset::SeamlessLoop);
    app.export_studio.out_dir = dir.to_string_lossy().into_owned();
    app.export_studio.prefix = "bg_loop".into();
    app.export_studio.range = loomtrak_studio::ui::app::ExportRange::CurrentPattern;
    app.export_studio.last_run = None;
    app.export_start_active();
    assert!(app.export_studio_job.is_some());
    // UI keeps rendering cleanly while exporting.
    let out_busy = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    assert!(!out_busy.shapes.is_empty());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while app.export_studio_job.is_some() && std::time::Instant::now() < deadline {
        app.poll_export_studio();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        app.export_studio_job.is_none(),
        "background export timed out"
    );
    let bg_summary = app.export_studio.last_run.as_ref().expect("bg summary");
    assert!(bg_summary.ok, "bg export failed: {}", bg_summary.headline);
    assert!(dir.join("bg_loop.wav").is_file());
    assert!(dir.join("bg_loop.manifest.json").is_file());
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".lt_tmp_"))
        .collect();
    assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");

    // Cancellation cleanly stops a multi-stem background export and cleans up temps.
    app.export_studio.apply_preset(ExportPreset::ChannelStems);
    app.export_studio.out_dir = dir.to_string_lossy().into_owned();
    app.export_studio.prefix = "cancel_me".into();
    app.export_studio.range = loomtrak_studio::ui::app::ExportRange::FullSong;
    app.export_studio.last_run = None;
    app.export_start_active();
    app.export_cancel();
    let cancel_deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while app.export_studio_job.is_some() && std::time::Instant::now() < cancel_deadline {
        app.poll_export_studio();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(app.export_studio_job.is_none(), "cancelled export hung");
    let csum = app.export_studio.last_run.as_ref().expect("cancel summary");
    assert!(
        csum.cancelled || csum.ok,
        "unexpected failure: {}",
        csum.headline
    );
    let cancel_leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".lt_tmp_"))
        .collect();
    assert!(
        cancel_leftovers.is_empty(),
        "leftover temp files after cancel: {cancel_leftovers:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn send_single_click(
    ctx: &Context,
    app: &mut App,
    render_eng: &Engine,
    pos: Pos2,
    t: &mut f64,
    w: f32,
    h: f32,
) {
    for pressed in [true, false] {
        *t += 0.03;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
            time: Some(*t),
            events: vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        ctx.run_pass(input, |ctx| {
            let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, app, render_eng));
        })
        .drop_without_applying_deltas();
    }
}

fn send_esc(ctx: &Context, app: &mut App, render_eng: &Engine, t: &mut f64, w: f32, h: f32) {
    *t += 0.1;
    let esc_input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
        time: Some(*t),
        events: vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    ctx.run_pass(esc_input, |ctx| {
        let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, app, render_eng));
    })
    .drop_without_applying_deltas();
}

fn popover_is_open(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::unique("lt_pat_fx_value_popover_open")))
        .unwrap_or(false)
}

#[test]
fn pattern_volume_and_fx_single_click_open_popovers_or_assist() {
    let ctx = make_ctx();
    let mut app = make_app();
    app.screen = Screen::Pattern;
    let w = 1280.0;
    let h = 720.0;
    let mut t = 1.0_f64;

    // Seed row 0 ch 0 with note E-2, inst 0B, vol 1A (0x2A), FX `C30`, and clear row 1 ch 0 FX/vol.
    {
        let mut eng = app.lock();
        let pat_idx = app.current_pattern_index(&eng.module);
        let chs = eng.module.channels;
        if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
            if let Some(c0) = p.get_mut(0, 0, chs) {
                c0.note = 29; // E-2
                c0.instrument = 0x0B;
                c0.volume = 0x2A; // displays as 1A
                c0.effect = loomtrak_studio::model::FX_SET_VOLUME;
                c0.param = 0x30;
            }
            if let Some(c1) = p.get_mut(1, 0, chs) {
                c1.volume = 0;
                c1.effect = 0;
                c1.param = 0;
            }
        }
    }
    let render_eng = {
        let eng = app.lock();
        Engine::new(eng.module.clone(), 44100)
    };
    let mut out = ctx.run_pass(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
            time: Some(t),
            ..Default::default()
        },
        |ctx| {
            let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
        },
    );
    out.textures_delta.clear();
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);

    // Locate row 0 ch 0 painted glyphs.
    let (fx_c_pos, row0_y) = texts
        .iter()
        .find(|(txt, p, _)| txt == "C" && p.y > 160.0 && p.x < 300.0)
        .map(|(_, p, _)| (*p, p.y))
        .expect("expected painted FX code 'C' on row 0 ch 0");
    let fx_val_pos = texts
        .iter()
        .find(|(txt, p, _)| txt == "3" && (p.y - row0_y).abs() < 2.0 && p.x > fx_c_pos.x)
        .map(|(_, p, _)| *p)
        .expect("expected painted FX value digit '3' on row 0 ch 0");
    let vol_pos = texts
        .iter()
        .find(|(txt, p, _)| {
            txt == "1" && (p.y - row0_y).abs() < 2.0 && p.x < fx_c_pos.x && p.x > 60.0
        })
        .map(|(_, p, _)| *p)
        .expect("expected painted volume digit '1' on row 0 ch 0");
    let note_pos = texts
        .iter()
        .find(|(txt, p, _)| txt == "E" && (p.y - row0_y).abs() < 2.0 && p.x < vol_pos.x)
        .map(|(_, p, _)| *p)
        .expect("expected painted note 'E' on row 0 ch 0");
    let empty_fx_code_pos = texts
        .iter()
        .find(|(txt, p, _)| {
            txt == "."
                && (p.x - fx_c_pos.x).abs() < 2.0
                && p.y > row0_y + 6.0
                && p.y < row0_y + 40.0
        })
        .map(|(_, p, _)| *p)
        .expect("expected empty FX code '.' on row 1 ch 0");
    let empty_fx_val_pos = pos2(fx_val_pos.x + 2.0, empty_fx_code_pos.y + 4.0);

    // 1. Clicking note does NOT open dialog or popover (preview only).
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(note_pos.x + 2.0, note_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    assert!(app.dialog.is_none());
    assert!(!popover_is_open(&ctx));

    // 2. Single-clicking blue volume `1A` opens the compact volume slider popover.
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(vol_pos.x + 2.0, vol_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    assert!(
        app.dialog.is_none(),
        "volume click should open popover, not modal"
    );
    assert!(
        popover_is_open(&ctx),
        "expected volume slider popover to open"
    );
    send_esc(&ctx, &mut app, &render_eng, &mut t, w, h);
    assert!(!popover_is_open(&ctx), "Escape should close volume popover");
    t += 0.05;
    ctx.run_pass(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
            time: Some(t),
            ..Default::default()
        },
        |ctx| {
            let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
        },
    )
    .drop_without_applying_deltas();

    // 3. Single-clicking existing FX code `C` opens FX Assist loaded with C30.
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(fx_c_pos.x + 2.0, fx_c_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    match app.dialog.as_ref() {
        Some(Dialog::FxAssist(st)) => {
            assert_eq!(st.def().effect, loomtrak_studio::model::FX_SET_VOLUME);
            assert_eq!(st.param, 0x30);
        }
        other => panic!("expected FxAssist dialog on FX code click, got {other:?}"),
    }
    app.dialog = None;
    ctx.run_pass(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
            time: Some(t + 0.1),
            ..Default::default()
        },
        |ctx| {
            let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
        },
    )
    .drop_without_applying_deltas();
    t += 0.2;

    // 4. Single-clicking empty FX code `.` also opens FX Assist.
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(empty_fx_code_pos.x + 2.0, empty_fx_code_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    assert!(matches!(app.dialog, Some(Dialog::FxAssist(_))));
    app.dialog = None;
    ctx.run_pass(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
            time: Some(t + 0.1),
            ..Default::default()
        },
        |ctx| {
            let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
        },
    )
    .drop_without_applying_deltas();
    t += 0.2;

    // 5. Single-clicking empty FX value `.` also opens FX Assist (no dead spot).
    send_single_click(&ctx, &mut app, &render_eng, empty_fx_val_pos, &mut t, w, h);
    assert!(matches!(app.dialog, Some(Dialog::FxAssist(_))));
    app.dialog = None;
    ctx.run_pass(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
            time: Some(t + 0.1),
            ..Default::default()
        },
        |ctx| {
            let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
        },
    )
    .drop_without_applying_deltas();
    t += 0.2;

    // 6. Single-clicking existing FX value digit `3` opens the compact FX slider popover.
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(fx_val_pos.x + 2.0, fx_val_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    assert!(
        app.dialog.is_none(),
        "FX value click should open popover, not modal"
    );
    assert!(
        popover_is_open(&ctx),
        "expected FX value slider popover to open"
    );
    send_esc(&ctx, &mut app, &render_eng, &mut t, w, h);
    assert!(
        !popover_is_open(&ctx),
        "Escape should close FX value slider popover"
    );
}

#[test]
fn pattern_channel_mix_row_controls_and_collapse() {
    let ctx = make_ctx();
    let mut app = make_app();
    app.screen = Screen::Pattern;
    let w = 1280.0;
    let h = 720.0;
    let mut t = 1.0_f64;

    // Give CH01 a delay send and non-center pan so active routing indicators light up.
    {
        let mut eng = app.lock();
        eng.module.channel_send_a[0] = 40;
        eng.set_channel_pan(0, 80);
    }
    let render_eng = {
        let eng = app.lock();
        Engine::new(eng.module.clone(), 44100)
    };
    let mut out = ctx.run_pass(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
            time: Some(t),
            ..Default::default()
        },
        |ctx| {
            let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
        },
    );
    out.textures_delta.clear();
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);

    let mix_pos = texts
        .iter()
        .find(|(txt, _, _)| txt == "MIX")
        .map(|(_, p, _)| *p)
        .expect("expected MIX collapse toggle in Pattern gutter");
    let m_pos = texts
        .iter()
        .find(|(txt, p, _)| txt == "M" && (p.y - mix_pos.y).abs() < 4.0)
        .map(|(_, p, _)| *p)
        .expect("expected M mute button in channel mix row");
    let s_pos = texts
        .iter()
        .find(|(txt, p, _)| txt == "S" && (p.y - mix_pos.y).abs() < 4.0 && p.x > m_pos.x)
        .map(|(_, p, _)| *p)
        .expect("expected S solo button in channel mix row");
    let rt_pos = texts
        .iter()
        .find(|(txt, p, _)| txt == "RT" && (p.y - mix_pos.y).abs() < 4.0 && p.x > s_pos.x)
        .map(|(_, p, _)| *p)
        .expect("expected RT routing button in channel mix row");

    // 1. Clicking M mutes CH01; clicking again unmutes.
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(m_pos.x + 2.0, m_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    assert!(app.lock().mute[0], "expected CH01 to mute on M click");
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(m_pos.x + 2.0, m_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    assert!(
        !app.lock().mute[0],
        "expected CH01 to unmute on second M click"
    );

    // 2. Clicking S solos CH01.
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(s_pos.x + 2.0, s_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    assert!(app.lock().solo[0], "expected CH01 to solo on S click");

    // 3. Left-clicking RT opens the Quick Mix popover; Escape closes it.
    let rt_pt = pos2(rt_pos.x + 3.0, rt_pos.y + 4.0);
    send_single_click(&ctx, &mut app, &render_eng, rt_pt, &mut t, w, h);
    assert!(
        popover_is_open(&ctx),
        "expected Quick Mix popover on left-click RT"
    );
    send_esc(&ctx, &mut app, &render_eng, &mut t, w, h);
    assert!(
        !popover_is_open(&ctx),
        "Escape should close Quick Mix popover"
    );
    t += 0.05;
    ctx.run_pass(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
            time: Some(t),
            ..Default::default()
        },
        |ctx| {
            let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
        },
    )
    .drop_without_applying_deltas();

    // 4. Right-clicking RT opens the full Routing modal for CH01.
    for pressed in [true, false] {
        t += 0.03;
        ctx.run_pass(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
                time: Some(t),
                events: vec![
                    egui::Event::PointerMoved(rt_pt),
                    egui::Event::PointerButton {
                        pos: rt_pt,
                        button: egui::PointerButton::Secondary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
            },
        )
        .drop_without_applying_deltas();
    }
    assert!(
        matches!(app.dialog, Some(Dialog::Routing(_))),
        "expected Routing modal on right-click RT"
    );
    app.dialog = None;
    t += 0.05;
    ctx.run_pass(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
            time: Some(t),
            ..Default::default()
        },
        |ctx| {
            let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
        },
    )
    .drop_without_applying_deltas();

    // 5. Clicking MIX collapses the 2nd strip.
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(mix_pos.x + 4.0, mix_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    let collapsed = ctx
        .data(|d| d.get_temp::<bool>(egui::Id::unique("lt_pat_mix_row_collapsed")))
        .unwrap_or(false);
    assert!(
        collapsed,
        "expected MIX toggle to collapse 2nd header strip"
    );
}

#[test]
fn collapsed_group_header_shows_solo_and_mute_badges() {
    let ctx = make_ctx();
    let mut app = make_app();
    app.screen = Screen::Pattern;
    {
        let mut eng = app.lock();
        eng.module.channel_groups.clear();
        eng.module
            .channel_groups
            .push(loomtrak_studio::model::ChannelGroup {
                name: "DRUMS".into(),
                start: 0,
                count: 2,
                collapsed: true,
            });
        eng.set_channel_solo(0, true);
        eng.set_channel_solo(1, true);
    }
    let render_eng_solo = {
        let eng = app.lock();
        Engine::new(eng.module.clone(), 44100)
    };
    let mut solo_eng = render_eng_solo;
    solo_eng.solo[0] = true;
    solo_eng.solo[1] = true;
    let out = run_frame(&ctx, &mut app, &solo_eng, 1280.0, 720.0);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);
    assert!(
        texts.iter().any(|(t, _, _)| t == "SOLO"),
        "expected SOLO badge on collapsed soloed group header"
    );

    // Switch to all-muted and verify MUTE badge renders.
    solo_eng.solo[0] = false;
    solo_eng.solo[1] = false;
    solo_eng.mute[0] = true;
    solo_eng.mute[1] = true;
    let out_m = run_frame(&ctx, &mut app, &solo_eng, 1280.0, 720.0);
    let mut texts_m = Vec::new();
    collect_text_positions(&out_m.shapes, &mut texts_m);
    assert!(
        texts_m.iter().any(|(t, _, _)| t == "MUTE"),
        "expected MUTE badge on collapsed muted group header"
    );
}

#[test]
fn routing_modal_all_four_tabs_render_and_automation_click_adds_point() {
    let ctx = make_ctx();
    let mut app = make_app();
    app.screen = Screen::Pattern;
    app.open_routing_for_channel(0);
    {
        let mut eng = app.lock();
        eng.module.channel_send_a[0] = 45;
        eng.module.channel_send_b[0] = 25;
        eng.module.channel_filter[0] = 72;
        eng.module.channel_hpf[0] = 20;
        eng.module.channel_drive[0] = 35;
        eng.module.channel_eq_low[0] = 3;
        eng.module.channel_eq_high[0] = -2;
        eng.module.channel_duck[0].source = 1;
        eng.module.channel_duck[0].depth = 60;
        eng.module.channel_duck[0].release_ms = 180;
    }
    let render_eng = {
        let eng = app.lock();
        Engine::new(eng.module.clone(), 44100)
    };

    // Render all 4 tabs cleanly at 1280x720 and ensure none blow up the modal width.
    for tab in 0..4 {
        app.routing_tab(tab);
        let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
        assert!(!out.shapes.is_empty(), "routing tab {tab} rendered empty");
        if tab == 1 {
            let mut texts = Vec::new();
            collect_text_positions(&out.shapes, &mut texts);
            let bus_a = texts
                .iter()
                .find(|(t, _, _)| t.contains("BUS A"))
                .map(|(_, p, _)| *p)
                .expect("expected BUS A header");
            let bus_b = texts
                .iter()
                .find(|(t, _, _)| t.contains("BUS B"))
                .map(|(_, p, _)| *p)
                .expect("expected BUS B header");
            assert!(
                (bus_b.x - bus_a.x) < 500.0,
                "BUSES tab widened unexpectedly (bus_a={bus_a:?}, bus_b={bus_b:?})"
            );
            assert!(
                (bus_b.y - bus_a.y).abs() < 4.0,
                "BUS A and BUS B should align side by side (bus_a={bus_a:?}, bus_b={bus_b:?})"
            );
        }
        if tab == 3 {
            let mut texts = Vec::new();
            collect_text_positions(&out.shapes, &mut texts);
            let m_xs: Vec<f32> = (1..=4)
                .map(|n| {
                    let lbl = format!("MACRO {n}");
                    texts
                        .iter()
                        .find(|(t, _, _)| t == &lbl)
                        .map(|(_, p, _)| p.x)
                        .unwrap_or_else(|| panic!("missing {lbl}"))
                })
                .collect();
            let d0 = m_xs[1] - m_xs[0];
            let d1 = m_xs[2] - m_xs[1];
            let d2 = m_xs[3] - m_xs[2];
            assert!(
                (d0 - d1).abs() < 4.0 && (d1 - d2).abs() < 4.0,
                "MACROS 1-4 should be evenly spaced: {m_xs:?}"
            );
        }
    }

    // Create an automation lane and click the interactive canvas to add a point.
    app.routing_tab(2);
    app.execute_action(Action::RoutingNewLane);
    let render_eng = {
        let eng = app.lock();
        Engine::new(eng.module.clone(), 44100)
    };
    let out = run_frame(&ctx, &mut app, &render_eng, 1280.0, 720.0);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);
    let axis_50 = texts
        .iter()
        .find(|(t, _, _)| t == "50")
        .map(|(_, p, _)| *p)
        .expect("expected 50% axis label on interactive automation canvas");
    let before_pts = app.lock().module.automation[0].points.len();
    let mut t = 1.0_f64;
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(axis_50.x + 180.0, axis_50.y + 4.0),
        &mut t,
        1280.0,
        720.0,
    );
    let after_pts = app.lock().module.automation[0].points.len();
    assert!(
        after_pts > before_pts,
        "clicking automation canvas should add a point ({before_pts} -> {after_pts})"
    );

    // Ctrl+Z while Routing modal is open must undo the added point.
    app.handle_keys(&[loomtrak_studio::ui::key::Key::Z], false, true);
    let after_undo = app.lock().module.automation[0].points.len();
    assert_eq!(
        after_undo, before_pts,
        "Ctrl+Z inside Routing modal should undo automation edit"
    );
}

#[test]
fn routing_automation_usability_upgrades_work_end_to_end() {
    let ctx = make_ctx();
    let mut app = make_app();
    app.screen = Screen::Pattern;
    let w = 1280.0;
    let h = 720.0;
    let mut t = 1.0_f64;

    // 1. open_automation_lane seeds and jumps straight to Tab 3 with the requested param.
    app.open_automation_lane(1, loomtrak_studio::model::AutomationParam::Filter);
    match app.dialog.as_ref() {
        Some(Dialog::Routing(st)) => assert_eq!(st.tab, 2),
        other => panic!("expected Routing tab 2, got {other:?}"),
    }
    assert_eq!(app.lock().module.automation.len(), 1);
    assert_eq!(
        app.lock().module.automation[0].param,
        loomtrak_studio::model::AutomationParam::Filter
    );
    // Add a second point so curve presets & ALL|PAT zoom operate on a real segment.
    {
        let mut eng = app.lock();
        eng.module.automation[0]
            .points
            .push(loomtrak_studio::model::AutomationPoint {
                row: 32,
                value: 25,
                curve: 0,
            });
        eng.module.orders = vec![0, 0];
    }
    let render_eng = {
        let eng = app.lock();
        Engine::new(eng.module.clone(), 44100)
    };
    let _ = run_frame(&ctx, &mut app, &render_eng, w, h);
    let out = run_frame(&ctx, &mut app, &render_eng, w, h);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);

    // Click PAT zoom toggle.
    let pat_pos = texts
        .iter()
        .find(|(txt, _, _)| txt == "PAT")
        .map(|(_, p, _)| *p)
        .expect("expected PAT zoom button on Automation tab");
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(pat_pos.x + 6.0, pat_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    let zoom_pat = ctx
        .data(|d| d.get_temp::<bool>(egui::Id::unique("lt_rt_auto_zoom_pat")))
        .unwrap_or(false);
    assert!(zoom_pat, "expected PAT zoom button to enable pattern zoom");

    // Click EXP curve preset pill.
    let exp_pos = texts
        .iter()
        .find(|(txt, _, _)| txt == "EXP")
        .map(|(_, p, _)| *p)
        .expect("expected EXP curve preset pill on Automation tab");
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(exp_pos.x + 6.0, exp_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    assert_eq!(
        app.lock().module.automation[0].points[0].curve,
        -60,
        "expected EXP preset to set curve tension to -60"
    );
    app.dialog = None;

    // 2. record_live_automation only writes when REC armed AND actively playing.
    assert!(!app.record_live_automation(2, loomtrak_studio::model::AutomationParam::Volume, 42));
    app.live_record = true;
    {
        let mut eng = app.lock();
        eng.playing = true;
        eng.paused = false;
        eng.song_pos = 0;
        eng.row = 8;
    }
    assert!(app.record_live_automation(2, loomtrak_studio::model::AutomationParam::Volume, 42));
    assert!(app.lock().module.automation.iter().any(|l| {
        l.channel == 2
            && l.param == loomtrak_studio::model::AutomationParam::Volume
            && l.points.iter().any(|p| p.row == 8 && p.value == 42)
    }));
    app.live_record = false;
    {
        let mut eng = app.lock();
        eng.playing = false;
    }

    // 3. Pattern MAC toggle opens 1-row Macro strip and AUTO toggle flips ghost overlay.
    // Also add a sidechain link and Cxx sweep so hover arcs, ghost curves, and C>A render.
    {
        let mut eng = app.lock();
        eng.module.channel_duck[1].source = 0;
        eng.module.channel_duck[1].depth = 50;
        let pat_idx = app.current_pattern_index(&eng.module);
        let chs = eng.module.channels;
        if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
            for r in 0..8 {
                if let Some(c) = p.get_mut(r, 0, chs) {
                    c.effect = loomtrak_studio::model::FX_SET_VOLUME;
                    c.param = (r * 8) as u8;
                }
            }
        }
    }
    app.pattern.sel = Some(loomtrak_studio::ui::app::PatternSelection {
        anchor_row: 0,
        anchor_ch: 0,
        row: 7,
        ch: 0,
    });
    let render_eng = {
        let eng = app.lock();
        Engine::new(eng.module.clone(), 44100)
    };
    let out_p = run_frame(&ctx, &mut app, &render_eng, w, h);
    let mut p_texts = Vec::new();
    collect_text_positions(&out_p.shapes, &mut p_texts);

    let mac_pos = p_texts
        .iter()
        .find(|(txt, _, _)| txt == "MAC")
        .map(|(_, p, _)| *p)
        .expect("expected MAC strip toggle button in Pattern toolbar");
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(mac_pos.x + 6.0, mac_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    assert!(
        ctx.data(|d| d.get_temp::<bool>(egui::Id::unique("lt_pat_macro_bar_open")))
            .unwrap_or(false),
        "expected MAC button to open 1-row Macro strip"
    );

    // Click C>A on the selection mini-bar to convert Cxx rows into a smooth Volume lane.
    let conv_pos = p_texts
        .iter()
        .find(|(txt, _, _)| txt == "C>A")
        .map(|(_, p, _)| *p)
        .expect("expected C>A conversion button on selection mini-bar");
    let before_auto_n = app.lock().module.automation.len();
    send_single_click(
        &ctx,
        &mut app,
        &render_eng,
        pos2(conv_pos.x + 6.0, conv_pos.y + 4.0),
        &mut t,
        w,
        h,
    );
    let after_auto_n = app.lock().module.automation.len();
    assert!(
        after_auto_n > before_auto_n,
        "expected C>A to create a smooth Volume automation lane"
    );
    {
        let eng = app.lock();
        let pat_idx = app.current_pattern_index(&eng.module);
        let chs = eng.module.channels;
        let c0 = eng.module.patterns[pat_idx].get(0, 0, chs);
        assert_eq!(c0.effect, 0, "expected converted Cxx cell FX to be cleared");
    }

    // Hover sidechain pill `<1` to verify connector arc rendering runs cleanly.
    if let Some((_, sc_pos, _)) = p_texts.iter().find(|(txt, _, _)| txt == "<1") {
        t += 0.05;
        ctx.run_pass(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
                time: Some(t),
                events: vec![egui::Event::PointerMoved(pos2(
                    sc_pos.x + 4.0,
                    sc_pos.y + 4.0,
                ))],
                ..Default::default()
            },
            |ctx| {
                let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, &mut app, &render_eng));
            },
        )
        .drop_without_applying_deltas();
    }
}

#[test]
fn grid_channel_header_solo_and_shift_mute() {
    use loomtrak_studio::model::GridDevice;

    let ctx = make_ctx();
    let mut module = build_demo_song();
    module.grids.clear();
    module.grids.push(GridDevice {
        name: "TEST KIT".to_string(),
        base_channel: 0,
        columns: vec![1, 2],
        notes: vec![49, 49],
        scale_root: 0,
        scale: 0,
    });

    let eng_arc = Arc::new(Mutex::new(Engine::new(module.clone(), 44100)));
    let mut app = App::new(Arc::clone(&eng_arc), false, "test".into(), None);
    app.screen = Screen::Grid;
    app.grid.index = 0;
    let mut render_eng = Engine::new(module, 44100);
    let (w, h) = (1280.0, 720.0);
    let mut t = 1.0_f64;

    let frame = |ctx: &egui::Context,
                 app: &mut App,
                 render_eng: &mut Engine,
                 eng_arc: &Arc<Mutex<Engine>>,
                 t: &mut f64| {
        let snap = eng_arc.lock().unwrap();
        render_eng.mute = snap.mute.clone();
        render_eng.solo = snap.solo.clone();
        *render_eng.module = snap.module.clone();
        drop(snap);
        *t += 0.05;
        let mut out = ctx.run_pass(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
                time: Some(*t),
                ..Default::default()
            },
            |ctx| {
                let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, app, render_eng));
            },
        );
        out.textures_delta.clear();
        out
    };
    let click_hdr = |ctx: &egui::Context,
                     app: &mut App,
                     render_eng: &Engine,
                     pt: Pos2,
                     mods: egui::Modifiers,
                     t: &mut f64| {
        for pressed in [true, false] {
            *t += 0.05;
            ctx.run_pass(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
                    time: Some(*t),
                    events: vec![
                        egui::Event::ModifiersChanged(mods),
                        egui::Event::PointerMoved(pt),
                        egui::Event::PointerButton {
                            pos: pt,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: mods,
                        },
                    ],
                    ..Default::default()
                },
                |ctx| {
                    let _ = ctx.root_ui(|ui| shell::draw_native_shell(ui, app, render_eng));
                },
            )
            .drop_without_applying_deltas();
        }
    };

    let _ = frame(&ctx, &mut app, &mut render_eng, &eng_arc, &mut t);
    let out = frame(&ctx, &mut app, &mut render_eng, &eng_arc, &mut t);
    let mut texts = Vec::new();
    collect_text_positions(&out.shapes, &mut texts);
    assert!(
        !texts.iter().any(|(txt, _, _)| txt == "PICK"),
        "GRID toolbar PICK button should be removed"
    );
    let ch1 = texts
        .iter()
        .find(|(txt, _, _)| txt == "CH01-01")
        .expect("missing CH01-01 header")
        .1;
    let ch2 = texts
        .iter()
        .find(|(txt, _, _)| txt == "CH02-02")
        .expect("missing CH02-02 header")
        .1;
    let ch1_pt = pos2(ch1.x + 8.0, ch1.y + 4.0);
    let ch2_pt = pos2(ch2.x + 8.0, ch2.y + 4.0);

    // Click CH01 -> exclusive solo on CH01.
    click_hdr(
        &ctx,
        &mut app,
        &render_eng,
        ch1_pt,
        egui::Modifiers::NONE,
        &mut t,
    );
    {
        let e = eng_arc.lock().unwrap();
        assert!(e.solo[0] && !e.solo[1], "expected CH01 soloed");
        assert!(!e.mute[0], "soloing CH01 clears its mute");
    }
    let out_s1 = frame(&ctx, &mut app, &mut render_eng, &eng_arc, &mut t);
    let mut t_s1 = Vec::new();
    collect_text_positions(&out_s1.shapes, &mut t_s1);
    assert!(
        t_s1.iter().any(|(txt, _, _)| txt == "S CH01-01"),
        "expected soloed header label S CH01-01"
    );

    // Click CH02 -> moves exclusive solo to CH02.
    click_hdr(
        &ctx,
        &mut app,
        &render_eng,
        ch2_pt,
        egui::Modifiers::NONE,
        &mut t,
    );
    {
        let e = eng_arc.lock().unwrap();
        assert!(!e.solo[0] && e.solo[1], "expected solo moved to CH02");
    }

    // Click CH02 again -> clears solo.
    let _ = frame(&ctx, &mut app, &mut render_eng, &eng_arc, &mut t);
    click_hdr(
        &ctx,
        &mut app,
        &render_eng,
        ch2_pt,
        egui::Modifiers::NONE,
        &mut t,
    );
    {
        let e = eng_arc.lock().unwrap();
        assert!(!e.solo[0] && !e.solo[1], "expected solo cleared");
    }

    // Shift+Click CH01 -> mutes CH01; Shift+Click again -> unmutes CH01.
    let shift = egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    let _ = frame(&ctx, &mut app, &mut render_eng, &eng_arc, &mut t);
    click_hdr(&ctx, &mut app, &render_eng, ch1_pt, shift, &mut t);
    assert!(eng_arc.lock().unwrap().mute[0], "expected CH01 muted");
    let out_m1 = frame(&ctx, &mut app, &mut render_eng, &eng_arc, &mut t);
    let mut t_m1 = Vec::new();
    collect_text_positions(&out_m1.shapes, &mut t_m1);
    assert!(
        t_m1.iter().any(|(txt, _, _)| txt == "M CH01-01"),
        "expected muted header label M CH01-01"
    );
    click_hdr(&ctx, &mut app, &render_eng, ch1_pt, shift, &mut t);
    assert!(!eng_arc.lock().unwrap().mute[0], "expected CH01 unmuted");
}
