//! Headless layout & live-indicator tests for the Sound Lab Studio modulator
//! deck: LFO1/LFO2 as RATE + DEPTH knob clusters under the main knobs, and the
//! live markers that follow a sounding Studio voice.

use std::sync::{Arc, Mutex};

use egui::{epaint::Shape, pos2, vec2, Color32, Context, Pos2, RawInput, Rect};
use loomtrak_studio::demo::build_demo_song;
use loomtrak_studio::engine::Engine;
use loomtrak_studio::model::{StudioPatch, STUDIO_LFO_CUTOFF};
use loomtrak_studio::synth::{SoundModel, SoundParam, SoundParams};
use loomtrak_studio::ui::app::*;
use loomtrak_studio::ui_gpu::widgets::rotary_knob_box_size;
use loomtrak_studio::ui_gpu::{shell, theme};

fn make_app() -> (App, Arc<Mutex<Engine>>) {
    let engine = Arc::new(Mutex::new(Engine::new(build_demo_song(), 44100)));
    (App::new(engine.clone(), false, "test".into(), None), engine)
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

/// Text positions are reported at the galley's *center* so knob geometry can be
/// derived from label anchors.
fn collect_shape_texts(shape: &Shape, clip: Rect, out: &mut Vec<(String, Pos2, Rect)>) {
    match shape {
        Shape::Text(t) => out.push((
            t.galley.job.text.clone(),
            t.pos + t.galley.size() / 2.0,
            clip,
        )),
        Shape::Vec(vs) => {
            for s in vs {
                collect_shape_texts(s, clip, out);
            }
        }
        _ => {}
    }
}

/// Filled circles whose center lies within `band` of `center`.
fn circles_in_band(
    shapes: &[egui::epaint::ClippedShape],
    center: Pos2,
    band: (f32, f32),
) -> Vec<(Pos2, f32, Color32)> {
    let mut found = Vec::new();
    for cs in shapes {
        collect_shape_circles(&cs.shape, center, band, &mut found);
    }
    found
}

fn collect_shape_circles(
    shape: &Shape,
    center: Pos2,
    band: (f32, f32),
    out: &mut Vec<(Pos2, f32, Color32)>,
) {
    match shape {
        Shape::Circle(c) => {
            let d = c.center.distance(center);
            if d >= band.0 && d <= band.1 && c.fill != Color32::TRANSPARENT {
                out.push((c.center, c.radius, c.fill));
            }
        }
        Shape::Vec(vs) => {
            for s in vs {
                collect_shape_circles(s, center, band, out);
            }
        }
        _ => {}
    }
}

fn open_studio_sound_lab(app: &mut App, tune: fn(&mut StudioPatch)) {
    app.open_sound_lab_new_instrument();
    match app.dialog.as_mut() {
        Some(Dialog::SoundLab(st)) => {
            st.model_tab = SoundModel::Studio;
            st.params = SoundParams::defaults(SoundModel::Studio);
            tune(&mut st.params.studio);
        }
        other => panic!("expected Sound Lab dialog, got {other:?}"),
    }
}

/// Active sine LFO1 on the cutoff so the deck has a destination ring to animate.
fn active_cutoff_lfo1(patch: &mut StudioPatch) {
    patch.lfo1.waveform = 0;
    patch.lfo1.rate = 28;
    patch.lfo1.depth = 60;
    patch.lfo1.target = STUDIO_LFO_CUTOFF;
}

fn labelled<'a>(
    texts: &'a [(String, Pos2, Rect)],
    label: &'a str,
) -> impl Iterator<Item = &'a (String, Pos2, Rect)> + 'a {
    texts.iter().filter(move |(t, _, _)| t.trim() == label)
}

#[test]
fn sound_lab_lfo_clusters_share_the_spare_knob_deck_row() {
    for (tw, th) in [(1280.0_f32, 720.0_f32), (1920.0, 1080.0)] {
        let sc = (th / 720.0_f32).clamp(0.88, 1.38);
        let ctx = make_ctx();
        let (mut app, _engine) = make_app();
        open_studio_sound_lab(&mut app, |_| {});
        let render_eng = Engine::new(build_demo_song(), 44100);
        let _ = run_frame(&ctx, &mut app, &render_eng, tw, th);
        let out = run_frame(&ctx, &mut app, &render_eng, tw, th);
        let mut texts = Vec::new();
        collect_text_positions(&out.shapes, &mut texts);

        // The modulators live once, in the knob deck, not in the side panel.
        for name in ["LFO1", "LFO2"] {
            assert_eq!(
                labelled(&texts, name).count(),
                1,
                "{name} should appear exactly once at {tw}x{th}"
            );
        }
        assert_eq!(labelled(&texts, "LNK").count(), 2, "one LNK per LFO");
        for knob in ["RATE", "DEPTH"] {
            assert_eq!(
                labelled(&texts, knob).count(),
                2,
                "one {knob} knob per LFO at {tw}x{th}"
            );
        }

        // Both clusters sit in one row below the last main knob row, LFO1 left of LFO2.
        let last_main_y = labelled(&texts, "RELEASE").next().unwrap().1.y;
        let lfo1 = labelled(&texts, "LFO1").next().unwrap();
        let lfo2 = labelled(&texts, "LFO2").next().unwrap();
        assert!(lfo1.1.y > last_main_y, "clusters go under the main knobs");
        assert!(
            (lfo1.1.y - lfo2.1.y).abs() < 1.0,
            "LFO1 and LFO2 share a row: {:?} vs {:?}",
            lfo1.1,
            lfo2.1
        );
        assert!(lfo1.1.x < lfo2.1.x, "LFO1 sits left of LFO2");
        let side_panel_x = labelled(&texts, "F-REL").next().unwrap().1.x;

        // Each cluster's knob row fits the deck without scrolling: its bottom
        // edge, derived from the knob label the way the knob widget lays out,
        // ends at or above the deck's clip rect, and clear of the side panel.
        let deck_clip = lfo1.2;
        let widget_sc = sc * 0.80;
        let knob_r = (15.0 * sc).clamp(12.5, 19.0) * 0.9;
        let box_size = rotary_knob_box_size(knob_r, widget_sc);
        let label_h = (13.0 * widget_sc).round();
        let rates: Vec<_> = labelled(&texts, "RATE").collect();
        let depths: Vec<_> = labelled(&texts, "DEPTH").collect();
        for (rate, depth) in rates.iter().zip(&depths) {
            let row_top = rate.1.y - label_h * 0.5;
            assert!(
                row_top + box_size.y <= deck_clip.max.y + 0.5,
                "cluster row should fit the deck at {tw}x{th}: bottom {} vs deck {}",
                row_top + box_size.y,
                deck_clip.max.y
            );
            assert!(
                depth.1.x + box_size.x * 0.5 < side_panel_x,
                "cluster knobs should not run under the side panel"
            );
        }

        // Readouts render inside the deck (nothing clipped below the fold).
        let hz_readout = texts
            .iter()
            .find(|(t, _, _)| t.trim().ends_with("Hz"))
            .expect("RATE knobs show a Hz readout");
        assert!(hz_readout.1.y < deck_clip.max.y);
        assert!(hz_readout.2.max.y >= hz_readout.1.y);
    }
}

#[test]
fn sound_lab_live_lfo_markers_follow_a_sounding_preview() {
    let (tw, th) = (1280.0_f32, 720.0_f32);
    let sc = (th / 720.0_f32).clamp(0.88, 1.38);
    let ctx = make_ctx();
    let (mut app, engine) = make_app();
    open_studio_sound_lab(&mut app, active_cutoff_lfo1);
    let patch = match app.dialog.as_ref() {
        Some(Dialog::SoundLab(st)) => st.params.studio,
        other => panic!("expected Sound Lab dialog, got {other:?}"),
    };
    let cutoff_frac = match app.dialog.as_ref() {
        Some(Dialog::SoundLab(st)) => st.params.get_param(SoundParam::StudioCutoff) as f32 / 100.0,
        other => panic!("expected Sound Lab dialog, got {other:?}"),
    };
    let frames = |ctx: &Context, app: &mut App| {
        let eng = engine.lock().unwrap_or_else(|p| p.into_inner());
        let _ = run_frame(ctx, app, &eng, tw, th);
        run_frame(ctx, app, &eng, tw, th)
    };

    // Knob geometry mirrored from the knob widget: the destination (CUTOFF)
    // ring and the RATE knob's LED ring, so the live shapes can be located.
    let widget_sc = sc * 0.80;
    let label_h = (13.0 * widget_sc).round();
    let main_r = (15.0 * sc).clamp(12.5, 19.0);
    let lfo_r = main_r * 0.9;
    let knob_center = |label: &(String, Pos2, Rect), radius: f32| {
        pos2(
            label.1.x,
            label.1.y + label_h * 0.5 + radius + 6.0 * widget_sc,
        )
    };
    let ring_band = |r: f32| (r - 1.0, r + 1.0);

    // Silent: no comet on the RATE knob and no marker on the CUTOFF ring.
    let silent = frames(&ctx, &mut app);
    let mut texts = Vec::new();
    collect_text_positions(&silent.shapes, &mut texts);
    let cutoff_center = knob_center(labelled(&texts, "CUTOFF").next().unwrap(), main_r);
    let rate_center = knob_center(labelled(&texts, "RATE").next().unwrap(), lfo_r);
    let cutoff_ring = ring_band(main_r + 8.0 * sc);
    let rate_ring = ring_band(lfo_r + 6.0 * widget_sc);
    let silent_markers = circles_in_band(&silent.shapes, cutoff_center, cutoff_ring);
    let silent_comet = circles_in_band(&silent.shapes, rate_center, rate_ring);
    assert!(
        silent_markers.is_empty(),
        "no marker without a sounding voice: {silent_markers:?}"
    );

    // Audition the patch and advance the audio so the modulators have a phase.
    {
        let mut eng = engine.lock().unwrap_or_else(|p| p.into_inner());
        assert!(eng.studio_lfo_state(&patch).is_none());
        assert!(eng.preview_studio_patch(patch, 60, None));
        let mut buf = vec![0.0f32; 2 * 2048];
        for _ in 0..24 {
            eng.render(&mut buf);
        }
        let live = eng
            .studio_lfo_state(&patch)
            .expect("sounding preview reads back");
        assert!(
            live[0].0 > 0.02,
            "LFO1 phase should have advanced: {live:?}"
        );
        assert!(live[1].1 == 0.0, "idle LFO2 reads zero");
        let mut other = patch;
        other.lfo1.depth += 1;
        assert!(
            eng.studio_lfo_state(&other).is_none(),
            "a different patch is not represented"
        );
    }

    let live = frames(&ctx, &mut app);
    let states = engine
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .studio_lfo_state(&patch)
        .unwrap();

    // Destination ring: a marker at base + value * 0.5 riding the CUTOFF ring.
    let marker_frac = (cutoff_frac + states[0].1 * 0.5).clamp(0.0, 1.0);
    let a = std::f32::consts::PI * 0.75 + marker_frac * std::f32::consts::PI * 1.5;
    let marker_pos = cutoff_center + egui::vec2(a.cos(), a.sin()) * (main_r + 8.0 * sc);
    let live_markers = circles_in_band(&live.shapes, cutoff_center, cutoff_ring);
    assert!(
        live_markers
            .iter()
            .any(|(p, _, _)| p.distance(marker_pos) <= 1.0),
        "live marker should ride the CUTOFF ring at {marker_pos:?}, found {live_markers:?}"
    );

    // RATE knob: the comet head rides the LED ring at the live phase.
    let head_a = -std::f32::consts::FRAC_PI_2 + states[0].0 * std::f32::consts::TAU;
    let head_pos = rate_center + egui::vec2(head_a.cos(), head_a.sin()) * (lfo_r + 6.0 * widget_sc);
    let live_comet = circles_in_band(&live.shapes, rate_center, rate_ring);
    assert!(
        live_comet
            .iter()
            .any(|(p, _, _)| p.distance(head_pos) <= 1.0),
        "comet head should ride the RATE ring at {head_pos:?}"
    );
    assert!(live_comet.len() > silent_comet.len());

    // Reduced motion keeps the indicators still while the voice sounds.
    app.reduced_motion = true;
    let still = frames(&ctx, &mut app);
    assert!(circles_in_band(&still.shapes, cutoff_center, cutoff_ring).is_empty());
    assert_eq!(
        circles_in_band(&still.shapes, rate_center, rate_ring).len(),
        silent_comet.len()
    );

    // Releasing the voice returns the rings to their static look.
    app.reduced_motion = false;
    engine
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .stop_preview();
    let released = frames(&ctx, &mut app);
    assert!(
        circles_in_band(&released.shapes, cutoff_center, cutoff_ring).is_empty(),
        "marker should vanish once nothing sounds"
    );
    assert_eq!(
        circles_in_band(&released.shapes, rate_center, rate_ring).len(),
        silent_comet.len()
    );
}
