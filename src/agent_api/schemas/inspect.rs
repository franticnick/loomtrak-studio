//! MCP/AI tool schemas for read-only inspection, audio analysis and the
//! agent composition guide.

use crate::agent_api::schemas::{
    prop, prop_array, prop_enum, prop_int_range, prop_num_range, tool_def,
};
use crate::json::Json;

pub(crate) fn tool_defs() -> Vec<Json> {
    vec![
        tool_def(
            "get_song_summary",
            "Inspect song BPM, speed, channels, scale, patterns, orders, and grids.",
            vec![],
            vec![],
        ),

        tool_def(
            "list_scales",
            "List all 16 built-in scales and custom scales in this song. Use get_scale for detailed notes, degrees, diatonic chords and progressions.",
            vec![],
            vec![],
        ),

        tool_def(
            "list_instruments",
            "List instruments (1-based decimal slot, UI hex slot_hex like \"0D\", name, layer count, stereo flag, frames, SID/acid flags). UI Pattern/GRID instrument labels are 2-digit hex: 0D = decimal slot 13 (01..FF = 1..255).",
            vec![(
                "only_used",
                prop("boolean", "Skip empty slots (default true)."),
            )],
            vec![],
        ),

        tool_def(
            "list_presets",
            "Search built-in Sound Lab/SID/LOOM3/Studio presets with role, tags, looped/needs_off flags, register hint and plain description (e.g. role=bass, lead, pad, keys, pluck, kick, snare, clap, hat, tom, perc, cymbal, fx).",
            vec![
                ("query", prop("string", "Optional case-insensitive filter over name/model/role/tags/description.")),
                ("role", prop_enum("Optional role filter.", &["bass", "lead", "pad", "keys", "pluck", "kick", "snare", "clap", "hat", "tom", "perc", "cymbal", "fx", "drum", "arp"])),
                ("model", prop_enum("Optional model filter.", &["Synth", "Drum", "Fx", "Sid", "Acid", "Studio"])),
                ("looped", prop("boolean", "Only looped (true) or non-looped (false) presets.")),
                ("needs_off", prop("boolean", "Only presets that sustain until OFF (true) or one-shots (false).")),
            ],
            vec![],
        ),

        tool_def(
            "list_audio_files",
            "Browse local sample/audio files (.wav, .wave, .mp3, .flac) in a directory so you can pick paths for import_sample or add_layer. Read-only; does not decode audio or modify the song.",
            vec![
                ("dir", prop("string", "Directory path to scan.")),
                ("query", prop("string", "Optional case-insensitive substring filter over filename or relative path.")),
                ("extension", prop_enum("Optional audio extension filter.", &["wav", "wave", "mp3", "flac"])),
                ("recursive", prop("boolean", "Scan subdirectories up to depth 8 (default true; skips hidden dirs and symlinks).")),
                ("limit", prop_int_range("Max files returned (default 100).", 1, 500)),
                ("offset", prop("integer", "Pagination offset (default 0).")),
            ],
            vec!["dir"],
        ),

        tool_def(
            "get_pattern",
            "Read non-empty cells of a pattern with readable note names and instrument slots as both decimal ins and UI hex ins_hex (e.g. ins 13 = \"0D\").",
            vec![
                ("pattern", prop("integer", "Pattern index (0-based).")),
                (
                    "channels",
                    prop_array("Optional 0-based channel filter.", prop("integer", "0-based channel.")),
                ),
                ("row_start", prop("integer", "Optional start row.")),
                ("row_end", prop("integer", "Optional exclusive end row.")),
            ],
            vec![],
        ),

        tool_def(
            "get_grid",
            "Inspect a GRID instrument: channel/instrument/voice mapping per column (decimal instrument + UI hex instrument_hex), per-page 16-step hit strings, and lit step details (note, velocity level, instrument, instrument_hex, FX) or LOOM3 acid gate/accent/slide/lock steps. Read-only.",
            vec![
                ("grid_index", prop("integer", "GRID index (default 0).")),
                ("pattern", prop("integer", "Pattern index (default first order pattern).")),
                ("page", prop("integer", "0-based 16-step page (default 0).")),
            ],
            vec![],
        ),

        tool_def(
            "get_matrix_orders",
            "Read song order slots and per-channel lane overrides.",
            vec![],
            vec![],
        ),

        tool_def(
            "get_master_fx",
            "Read all Master FX bus parameters.",
            vec![],
            vec![],
        ),

        tool_def(
            "get_agent_guide",
            "Read the deterministic iterative-composition workflow: stages, tool sets, rules, mix targets, composition_playbook (scale/chord tables, register separation, motif development, call-and-response, common progressions, genre sound-design pairings), current song state and suggested next steps.",
            vec![],
            vec![],
        ),

        tool_def(
            "get_mixer_state",
            "Read master volume, limiter enabled/ceiling and per-channel volume/pan/width/mute/solo (live mixer in --live mode, defaults headless).",
            vec![],
            vec![],
        ),

        tool_def(
            "analyze_audio",
            "Render offline audio and return peak/RMS/crest dB, DC offset, clips, stereo width/correlation, 6-band FFT energy (sub/bass/low_mid/mid/high_mid/air), spectral centroid, and per-channel levels.",
            vec![
                ("seconds", prop_num_range("Max seconds to render (default 8).", 0.5, 30.0)),
                ("rate", prop_int_range("Sample rate Hz (default 44100).", 8000, 96000)),
                ("start_order", prop_int_range("Optional 0-based order slot to start rendering from.", 0, 255)),
            ],
            vec![],
        ),

        tool_def(
            "analyze_mix",
            "Master mix analysis: peak/true-peak/RMS/crest dB, K-weighted LUFS (integrated/momentary/short-term), DC, stereo correlation/width/balance, 10-band spectrum + centroid/rolloff/flatness, clipping/limiter report, active channels, optional per-channel summary and deterministic audio-aware feedback codes with suggestions.",
            vec![
                ("seconds", prop_num_range("Max seconds to render (default 15).", 0.25, 30.0)),
                ("rate", prop_int_range("Sample rate Hz (default 44100).", 8000, 96000)),
                ("start_order", prop_int_range("Optional 0-based order slot to start from.", 0, 255)),
                ("include_channels", prop("boolean", "Include per-channel peak/RMS/energy_share_pct/dominant_band/below_250_pct summary sorted by loudness (default false).")),
            ],
            vec![],
        ),

        tool_def(
            "export_preview",
            "Render a short WAV preview (full mix, solo_channels, or single instrument note audition) and return its path, peak/RMS/LUFS, spectral bands, and per-bar RMS envelope.",
            vec![
                ("path", prop("string", "Optional output WAV path (.wav extension required; defaults to temp dir). AI Assist asks to confirm file writes.")),
                ("start_order", prop_int_range("Optional 0-based order slot to start from.", 0, 255)),
                ("seconds", prop_num_range("Max seconds to render (default 8.0, or 2.0 for instrument preview).", 0.25, 30.0)),
                ("rate", prop_int_range("Sample rate Hz (default 44100).", 8000, 96000)),
                ("solo_channels", prop("array", "Optional array of 0-based channel indices to solo together.")),
                ("instrument", prop("string", "Optional 1-based instrument slot (or hex like \"0B\") to audition one note.")),
                ("note", prop("string", "Optional audition note for instrument preview (default \"C-4\").")),
            ],
            vec![],
        ),

        tool_def(
            "analyze_spectrum",
            "Detailed spectral analysis: 10 mix bands, 30 third-octave bands (Hz, dB, %), top 5 peaks, centroid, 85% rolloff, spectral flatness and basic level metrics.",
            vec![
                ("seconds", prop_num_range("Max seconds to render (default 15).", 0.25, 30.0)),
                ("rate", prop_int_range("Sample rate Hz (default 44100).", 8000, 96000)),
                ("start_order", prop_int_range("Optional 0-based order slot to start from.", 0, 255)),
            ],
            vec![],
        ),

        tool_def(
            "analyze_masking",
            "Render each audible channel isolated (pre-master) and report per-channel spectral profiles plus pairwise overlap/conflict/level-gap masking pairs and feedback warnings.",
            vec![
                ("seconds", prop_num_range("Seconds per channel render (default 6).", 0.25, 15.0)),
                ("rate", prop_int_range("Sample rate Hz (default 44100).", 8000, 96000)),
                ("start_order", prop_int_range("Optional 0-based order slot to start from.", 0, 255)),
            ],
            vec![],
        ),

        tool_def(
            "analyze_clipping",
            "Clipping/limiter safety report: heard output clip samples/events, limiter hits/ceiling, plus a limiter-bypass pass with hard-clip frames and clip events (start/duration/peak/channels) and feedback.",
            vec![
                ("seconds", prop_num_range("Max seconds to render (default 15).", 0.25, 30.0)),
                ("rate", prop_int_range("Sample rate Hz (default 44100).", 8000, 96000)),
                ("start_order", prop_int_range("Optional 0-based order slot to start from.", 0, 255)),
            ],
            vec![],
        ),

        tool_def(
            "compare_stems",
            "Compare the master mix against the sum of per-channel pre-master stems and a direct pre-master render: loudness/peak/band deltas, stem energies, linearity check and Master FX/limiter explanation.",
            vec![
                ("seconds", prop_num_range("Max seconds to render (default 15).", 0.25, 30.0)),
                ("rate", prop_int_range("Sample rate Hz (default 44100).", 8000, 96000)),
                ("start_order", prop_int_range("Optional 0-based order slot to start from.", 0, 255)),
            ],
            vec![],
        ),

        tool_def(
            "analyze_arrangement",
            "Arrangement overview: per-order pattern/rows/nominal timing/measured energy/LUFS/active channels/note counts, channel coverage, unused patterns, dynamic arc and structural feedback.",
            vec![
                ("seconds", prop_num_range("Max seconds to render (default 60).", 0.25, 120.0)),
                ("rate", prop_int_range("Sample rate Hz (default 44100).", 8000, 96000)),
            ],
            vec![],
        ),

        tool_def(
            "analyze_composition",
            "Symbolic song critique: key/scale fit, looped-note bleed without OFF, missing instruments, register overlap, dense parts, semitone clashes, melodic repetition/leaps, arrangement contrast, and velocity dynamics. Returns a 0..100 scorecard, per-channel/pattern/slot metrics, melody (per pitched pattern/channel: contour, interval stats, scale fit, repetition, phrase lengths, rhythmic density, tension/resolution, suggested edits), and prioritized issues with locations, suggestions and suggested_tool. Read-only (no audio render).",
            vec![],
            vec![],
        ),

    ]
}
