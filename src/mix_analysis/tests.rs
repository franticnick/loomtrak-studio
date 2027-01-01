use super::dsp::*;
use super::*;
use crate::engine::MixSnapshot;
use crate::json::Json;
use crate::model::{Cell, Instrument, LoopType, Module, Pattern, Sample};

fn tone_module() -> Module {
    let mut m = Module::new(2);
    m.channels = 2;
    m.speed = 1;
    m.bpm = 255;
    m.orders = vec![0];
    m.patterns[0] = Pattern::new(16, 2);
    for (ch, note, amp) in [(0usize, 37u8, 0.25f32), (1usize, 61u8, 0.18f32)] {
        m.instruments[ch] = Instrument {
            name: format!("Tone{}", ch + 1),
            sample_map: [0; 96],
            samples: vec![Sample {
                name: format!("tone{}", ch + 1),
                data: vec![amp; 1800].into(),
                volume: 64,
                loop_start: 0,
                loop_length: 1800,
                loop_type: LoopType::Forward,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
        m.patterns[0].set(
            0,
            ch,
            2,
            Cell {
                note,
                instrument: (ch + 1) as u16,
                ..Cell::default()
            },
        );
    }
    m
}

fn get_f(j: &Json, key: &str) -> f64 {
    j.get(key).and_then(Json::as_f64).unwrap()
}

#[test]
fn loudness_tracks_gain_and_silence() {
    let rate = 44_100;
    let frames = rate as usize;
    let mut pcm = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let s = (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / rate as f32).sin() * 0.1;
        pcm.push(s);
        pcm.push(s);
    }
    let quiet = loudness(&pcm, rate);
    let peaks = true_peak(&pcm, rate);
    assert!((peaks - 0.1).abs() < 0.005, "true peak {peaks}");
    assert!(
        quiet.integrated > -30.0 && quiet.integrated < -15.0,
        "{quiet:?}"
    );
    let doubled: Vec<f32> = pcm.iter().map(|v| v * 2.0).collect();
    let loud = loudness(&doubled, rate);
    assert!(
        (loud.integrated - quiet.integrated - 6.02).abs() < 0.2,
        "{} vs {}",
        quiet.integrated,
        loud.integrated
    );
    let silent = vec![0.0f32; frames * 2];
    assert_eq!(loudness(&silent, rate).integrated, -70.0);
}

#[test]
fn mix_analysis_reports_metrics_spectrum_clipping_and_feedback() {
    let m = tone_module();
    let mix = MixSnapshot::default();
    let report = analyze_mix(
        &m,
        &mix,
        AnalysisOpts {
            seconds: 0.5,
            ..AnalysisOpts::default()
        },
    )
    .unwrap();
    assert!(get_f(&report, "peak_db") > -30.0);
    assert!(get_f(&report, "lufs_integrated") > -40.0);
    assert!(report.get("bands_pct").and_then(|b| b.get("mid")).is_some());
    assert!(report
        .get("clipping")
        .and_then(|c| c.get("limiter_hits"))
        .is_some());
    let fb = report.get("feedback").and_then(Json::as_array).unwrap();
    assert!(!fb.is_empty());
    let codes: Vec<&str> = fb
        .iter()
        .filter_map(|f| f.get("code").and_then(Json::as_str))
        .collect();
    assert!(
        codes.contains(&"narrow_stereo") || codes.contains(&"healthy_mix"),
        "codes {codes:?}"
    );

    // Hot master triggers clipping feedback in the bypass pass.
    let mut hot = mix;
    hot.master_volume = 200;
    hot.channel_volume = vec![200, 200];
    let hot_report = analyze_mix(
        &m,
        &hot,
        AnalysisOpts {
            seconds: 0.5,
            ..AnalysisOpts::default()
        },
    )
    .unwrap();
    let hot_codes: Vec<&str> = hot_report
        .get("feedback")
        .and_then(Json::as_array)
        .unwrap()
        .iter()
        .filter_map(|f| f.get("code").and_then(Json::as_str))
        .collect();
    assert!(
        hot_codes.contains(&"hard_clipping") || hot_codes.contains(&"output_clipping"),
        "codes {hot_codes:?}"
    );
}

#[test]
fn spectrum_separates_low_and_high_tones() {
    let mut m = tone_module();
    // Only channel 0 at C-2 -> low fundamental.
    m.patterns[0] = Pattern::new(16, 2);
    m.patterns[0].set(
        0,
        0,
        2,
        Cell {
            note: 37,
            instrument: 1,
            ..Cell::default()
        },
    );
    let low = analyze_spectrum(
        &m,
        &MixSnapshot::default(),
        AnalysisOpts {
            seconds: 0.5,
            ..AnalysisOpts::default()
        },
    )
    .unwrap();
    let low_centroid = get_f(&low, "centroid_hz");
    let third = low.get("third_octave").and_then(Json::as_array).unwrap();
    assert_eq!(third.len(), 30);
    assert!(low.get("top_peaks").and_then(Json::as_array).unwrap().len() <= 5);

    m.patterns[0].set(
        0,
        0,
        2,
        Cell {
            note: 85,
            instrument: 1,
            ..Cell::default()
        },
    );
    let high = analyze_spectrum(
        &m,
        &MixSnapshot::default(),
        AnalysisOpts {
            seconds: 0.5,
            ..AnalysisOpts::default()
        },
    )
    .unwrap();
    assert!(
        get_f(&high, "centroid_hz") > low_centroid,
        "high {} <= low {}",
        get_f(&high, "centroid_hz"),
        low_centroid
    );
}

#[test]
fn single_pass_channel_summary_and_raw_capture_match_isolated_renders() {
    let mut m = tone_module();
    m.channel_send_a[0] = 45;
    m.channel_send_b[1] = 60;
    let mix = MixSnapshot {
        master_volume: 120,
        channel_volume: vec![100, 130],
        channel_pan: vec![40, 128],
        channel_width: vec![100, 100],
        mute: vec![false, false],
        solo: vec![false, false],
    };
    let opts = AnalysisOpts {
        rate: 22_050,
        seconds: 0.75,
        ..AnalysisOpts::default()
    };
    let summary = channel_mix_summary(&m, &mix, opts);
    let combined = analyze_mix_with_channels(&m, &mix, opts).unwrap();
    assert_eq!(
        summary.to_json_string(),
        combined.get("channels").unwrap().to_json_string(),
        "combined analyze_mix_with_channels must match channel_mix_summary"
    );

    // Reference: old isolated pre-master solo render per channel.
    let s = opts.sanitized(30.0);
    let premaster_opts = RenderOpts {
        rate: s.rate,
        max_seconds: s.seconds,
        start_order: s.start_order,
        limiter_enabled: false,
        limiter_ceiling_db: s.limiter_ceiling_db,
        master_fx_enabled: false,
    };
    let mut refs = Vec::new();
    for ch in 0..m.channels {
        let r = render_with(&m, &mix, &premaster_opts, Some(ch));
        let peak = r.pcm.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        if peak < 1e-4 {
            continue;
        }
        let energy: f64 = r.pcm.iter().map(|&v| (v as f64) * (v as f64)).sum();
        let base = basic_metrics(&r.pcm, s.rate);
        let spec = spectrum(&r.pcm, s.rate);
        let inv = if spec.total_energy > 1e-18 {
            100.0 / spec.total_energy
        } else {
            0.0
        };
        let below = (spec.band_energy[0] + spec.band_energy[1] + spec.band_energy[2]) * inv;
        let above =
            (spec.band_energy[6] + spec.band_energy[7] + spec.band_energy[8] + spec.band_energy[9])
                * inv;
        refs.push((
            ch,
            energy,
            base.get("peak_db").and_then(Json::as_f64).unwrap(),
            base.get("rms_db").and_then(Json::as_f64).unwrap(),
            spec.dominant_band(),
            below,
            above,
        ));
    }
    let total: f64 = refs.iter().map(|r| r.1).sum();
    let rows = summary.as_array().unwrap();
    assert_eq!(rows.len(), refs.len());
    for (ch, energy, peak_db, rms_db, band, below, above) in refs {
        let row = rows
            .iter()
            .find(|r| r.get("ch").and_then(Json::as_i64) == Some(ch as i64))
            .unwrap_or_else(|| panic!("missing channel {ch} in {summary:?}"));
        assert!((get_f(row, "energy_share_pct") - energy / total * 100.0).abs() < 0.11);
        assert!((get_f(row, "peak_db") - peak_db).abs() < 0.011);
        assert!((get_f(row, "rms_db") - rms_db).abs() < 0.011);
        assert_eq!(row.get("dominant_band").and_then(Json::as_str), Some(band));
        assert!((get_f(row, "below_250_pct") - below).abs() < 0.11);
        assert!((get_f(row, "above_2k_pct") - above).abs() < 0.11);
    }

    // Raw pre-limiter capture matches a limiter-bypassed render's clipping facts.
    let hot = MixSnapshot {
        master_volume: 200,
        channel_volume: vec![200, 200],
        ..mix
    };
    let raw_opts = RenderOpts {
        limiter_enabled: false,
        master_fx_enabled: true,
        ..premaster_opts
    };
    let raw_ref = render_with(&m, &hot, &raw_opts, None);
    let report = analyze_mix(&m, &hot, opts).unwrap();
    let clip = report.get("clipping").unwrap();
    assert_eq!(
        clip.get("raw_over_frames").and_then(Json::as_u64),
        Some(raw_ref.hard_clip_frames),
        "raw_over_frames must match the bypass render"
    );
    assert_eq!(
        clip.get("raw_clip_samples").and_then(Json::as_i64),
        Some(raw_ref.pcm.iter().filter(|v| v.abs() >= 0.9999).count() as i64),
        "raw_clip_samples must match the bypass render"
    );
}

#[test]
fn masking_and_stems_and_arrangement_reports_are_deterministic() {
    let mut m = tone_module();
    // Add a second pattern and arrangement intro/outro.
    m.patterns.push(Pattern::new(16, 2));
    m.patterns[1].set(
        0,
        0,
        2,
        Cell {
            note: 37,
            instrument: 1,
            ..Cell::default()
        },
    );
    m.orders = vec![0, 1, 0];
    let mix = MixSnapshot::default();
    let opts = AnalysisOpts {
        seconds: 1.0,
        ..AnalysisOpts::default()
    };
    let masking = analyze_masking(&m, &mix, opts).unwrap();
    let chs = masking.get("channels").and_then(Json::as_array).unwrap();
    assert_eq!(chs.len(), 2);
    let pairs = masking.get("pairs").and_then(Json::as_array).unwrap();
    assert_eq!(pairs.len(), 1);
    assert!(get_f(&pairs[0], "overlap_pct") > 0.0);

    let stems = compare_stems(&m, &mix, opts).unwrap();
    assert_eq!(
        stems
            .get("sum_vs_premaster")
            .and_then(|s| s.get("matches"))
            .and_then(Json::as_bool),
        Some(true),
        "{stems:?}"
    );
    let stems_a = analyze_masking(&m, &mix, opts).unwrap().to_json_string();
    let stems_b = analyze_masking(&m, &mix, opts).unwrap().to_json_string();
    assert_eq!(stems_a, stems_b);

    let arr = analyze_arrangement(&m, &mix, opts).unwrap();
    assert_eq!(arr.get("orders").and_then(Json::as_i64), Some(3));
    let detail = arr.get("order_detail").and_then(Json::as_array).unwrap();
    assert_eq!(detail.len(), 3);
    assert_eq!(detail[1].get("notes").and_then(Json::as_i64), Some(1));
    assert_eq!(
        arr.get("unused_patterns")
            .and_then(Json::as_array)
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn clipping_tool_reports_clean_and_overloaded_cases() {
    let m = tone_module();
    let clean = analyze_clipping(
        &m,
        &MixSnapshot::default(),
        AnalysisOpts {
            seconds: 0.25,
            ..AnalysisOpts::default()
        },
    )
    .unwrap();
    let clean_codes: Vec<&str> = clean
        .get("feedback")
        .and_then(Json::as_array)
        .unwrap()
        .iter()
        .filter_map(|f| f.get("code").and_then(Json::as_str))
        .collect();
    assert!(clean_codes.contains(&"clean_headroom"), "{clean_codes:?}");
    assert_eq!(
        clean
            .get("raw_limiter_bypassed")
            .and_then(|r| r.get("hard_clip_frames"))
            .and_then(Json::as_i64),
        Some(0)
    );

    let mut hot = MixSnapshot::default();
    hot.master_volume = 200;
    hot.channel_volume = vec![200, 200];
    let overload = analyze_clipping(
        &m,
        &hot,
        AnalysisOpts {
            seconds: 0.25,
            ..AnalysisOpts::default()
        },
    )
    .unwrap();
    assert!(
        overload
            .get("raw_limiter_bypassed")
            .and_then(|r| r.get("hard_clip_frames"))
            .and_then(Json::as_i64)
            .unwrap()
            > 0
    );
    let events = overload
        .get("clipping")
        .and_then(|c| c.get("raw_clip_events"))
        .and_then(Json::as_array)
        .unwrap();
    assert!(!events.is_empty());
    assert!(
        overload
            .get("clipping")
            .and_then(|c| c.get("limiter_hits"))
            .and_then(Json::as_i64)
            .unwrap()
            > 0
    );
}
