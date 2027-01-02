//! MCP/AI tool schemas for extended editing, arrangement/routing, mixer,
//! sample/group operations, stem/MIDI export and transport.

use crate::agent_api::schemas::{
    prop, prop_array, prop_enum, prop_int_range, prop_num_range, prop_object, tool_def,
};
use crate::json::Json;

pub(crate) fn tool_defs() -> Vec<Json> {
    vec![
        tool_def(
            "export_midi",
            "Export song, one pattern, or a pattern row/channel selection as a Standard MIDI File (SMF type 1, 96 PPQ, one track per active channel, order markers, EDx note delays, volume/pan CCs). AI Assist asks the user to confirm file writes.",
            vec![
                ("path", prop("string", "Output .mid path.")),
                ("scope", prop_enum("Export scope (default song).", &["song", "pattern", "selection"])),
                ("pattern", prop("integer", "0-based pattern index for pattern/selection scope (default 0).")),
                ("row_start", prop("integer", "selection: start row (default 0).")),
                ("row_end", prop("integer", "selection: exclusive end row (default pattern rows).")),
                ("channels", prop_array("Optional 0-based tracker channels to include.", prop("integer", "0-based channel."))),
                ("bpm", prop_int_range("Optional tempo override (default module BPM).", 32, 255)),
            ],
            vec!["path"],
        ),

        tool_def(
            "set_instrument_envelope",
            "Configure volume/panning envelope breakpoints, sustain/loop flags, and instrument vibrato.",
            vec![
                ("slot", prop("integer", "1-based instrument slot.")),
                (
                    "vol_env",
                    prop_object(
                        "Volume envelope settings.",
                        vec![
                            ("enabled", prop("boolean", "Enable envelope.")),
                            ("points", prop_array("Breakpoints as [tick, val] or [tick, val, curve] (curve -100..=100, 0 = linear).", prop_array("[tick, value, curve?]", prop("integer", "Tick, value (0..=64) or curve tension.")))),
                            ("curves", prop_array("Optional per-point segment curve tensions (-100..=100, 0 = linear) parallel to points.", prop("integer", "Curve tension -100..=100."))),
                            ("sustain", prop("integer", "Sustain point index.")),
                            ("sustain_enabled", prop("boolean", "Enable sustain.")),
                            ("loop_start", prop("integer", "Loop start point index.")),
                            ("loop_end", prop("integer", "Loop end point index.")),
                            ("loop_enabled", prop("boolean", "Enable loop.")),
                        ],
                        vec![],
                    ),
                ),
                (
                    "pan_env",
                    prop_object(
                        "Panning envelope settings.",
                        vec![
                            ("enabled", prop("boolean", "Enable envelope.")),
                            ("points", prop_array("Breakpoints as [tick, val] or [tick, val, curve] (curve -100..=100, 0 = linear).", prop_array("[tick, value, curve?]", prop("integer", "Tick, value (0..=64) or curve tension.")))),
                            ("curves", prop_array("Optional per-point segment curve tensions (-100..=100, 0 = linear) parallel to points.", prop("integer", "Curve tension -100..=100."))),
                            ("sustain", prop("integer", "Sustain point index.")),
                            ("sustain_enabled", prop("boolean", "Enable sustain.")),
                            ("loop_start", prop("integer", "Loop start point index.")),
                            ("loop_end", prop("integer", "Loop end point index.")),
                            ("loop_enabled", prop("boolean", "Enable loop.")),
                        ],
                        vec![],
                    ),
                ),
                (
                    "vibrato",
                    prop_object(
                        "Instrument auto-vibrato settings.",
                        vec![
                            ("kind", prop_int_range("Waveform kind.", 0, 3)),
                            ("sweep", prop_int_range("Sweep.", 0, 255)),
                            ("depth", prop_int_range("Depth.", 0, 15)),
                            ("rate", prop_int_range("Rate.", 0, 63)),
                        ],
                        vec![],
                    ),
                ),
            ],
            vec!["slot"],
        ),

        tool_def(
            "clone_pattern",
            "Duplicate an existing pattern into a new slot (optionally inserting into orders).",
            vec![
                ("source", prop("integer", "Source pattern index (default order 0).")),
                ("add_to_order", prop("boolean", "Append cloned pattern to orders (default true).")),
                ("insert_at", prop("integer", "Optional 0-based order position to insert at.")),
            ],
            vec![],
        ),

        tool_def(
            "batch_transform",
            "Apply one transform op (transpose, transpose_diatonic, invert, retrograde, arpeggiate, legato, off_cleanup, quantize_to_scale, scale_velocity, humanize, groove, rotate, clear, euclidean, resize) across multiple patterns (or all) in ONE undo step. Accepts 'patterns' array or omits to target every pattern; same op parameters as transform_pattern plus optional pattern.",
            vec![
                ("patterns", prop_array("0-based pattern indices to transform (omit for all patterns).", prop_int_range("0-based pattern index.", 0, 255))),
                ("pattern", prop("integer", "Single pattern fallback when 'patterns' is omitted.")),
                ("op", prop_enum("Transform operation.", &["transpose", "transpose_diatonic", "invert", "retrograde", "arpeggiate", "legato", "off_cleanup", "quantize_to_scale", "scale_velocity", "humanize", "groove", "rotate", "clear", "euclidean", "resize"])),
                ("ch", prop("integer", "Optional 0-based channel.")),
                ("channels", prop_array("Optional 0-based channel indices.", prop("integer", "0-based channel."))),
                ("row_start", prop("integer", "Optional start row (per pattern).")),
                ("row_end", prop("integer", "Optional exclusive end row (per pattern).")),
                ("semitones", prop("integer", "Transpose semitones.")),
                ("snap_to_scale", prop("boolean", "Transpose scale-awareness override (aliases: quantize_to_scale/snap_notes_to_scale).")),
                ("key", prop("string", "Optional scale root override for diatonic/invert/arpeggiate/quantize.")),
                ("scale", prop("string", "Optional scale override.")),
                ("degrees", prop("integer", "Diatonic transpose steps (alias steps/scale_steps for transpose_diatonic).")),
                ("axis", prop("string", "Inversion pivot note/degree for invert.")),
                ("chord", prop_enum("Arpeggio chord for arpeggiate.", &["major", "minor", "sus2", "sus4", "dim", "aug", "maj7", "min7", "dom7"])),
                ("intervals", prop_array("Custom arpeggio semitone intervals [0,x,y,...].", prop_int_range("Semitone offset.", 0, 15))),
                ("force", prop("boolean", "Arpeggiate overwrites existing FX (default true).")),
                ("low", prop("string", "Optional pitch floor for diatonic/invert (note or byte).")),
                ("high", prop("string", "Optional pitch ceiling for diatonic/invert (note or byte).")),
                ("factor", prop("number", "Velocity scale multiplier.")),
                ("offset", prop("integer", "Velocity additive offset.")),
                ("amount", prop("integer", "Humanize velocity jitter 1..32.")),
                ("timing", prop("integer", "Humanize note-delay jitter 0..15 ticks.")),
                ("pan_jitter", prop("integer", "Humanize panning jitter 0..64 around center.")),
                ("swing_ticks", prop("integer", "Groove: delay odd rows 0..15 ticks.")),
                ("accent_every", prop("integer", "Groove: accent every N rows (0=off, default 4).")),
                ("accent_offset", prop("integer", "Groove: row offset inside accent cycle.")),
                ("accent", prop("integer", "Groove: velocity delta -32..32.")),
                ("ghost_every", prop("integer", "Groove: ghost-note cycle length (0=off).")),
                ("ghost_offset", prop("integer", "Groove: row offset inside ghost cycle.")),
                ("ghost_vel", prop("integer", "Groove: max ghost velocity 0..64.")),
                ("seed", prop("integer", "Random seed for humanize.")),
                ("rows", prop("integer", "Row count for resize or shift for rotate.")),
                ("steps", prop("integer", "Euclidean total steps.")),
                ("hits", prop("integer", "Euclidean hit count.")),
                ("stride", prop("integer", "Euclidean row stride.")),
                ("note", prop("string", "Note for euclidean hits.")),
                ("ins", prop("integer", "1-based instrument for euclidean hits.")),
                ("vol", prop("integer", "Velocity for euclidean hits.")),
            ],
            vec!["op"],
        ),

        tool_def(
            "arrange_song",
            "Build the order list from sections [{pattern, repeats?}] (repeats 1..64, max 256 slots), optionally keeping existing lane overrides; one undo step.",
            vec![
                ("sections", prop_array("Sections to play in order.", prop_object("Order section.", vec![("pattern", prop_int_range("0-based pattern index.", 0, 255)), ("repeats", prop_int_range("Repeat count (default 1).", 1, 64))], vec!["pattern"]))),
                ("clear_overrides", prop("boolean", "Clear Arranger lane overrides (default true).")),
            ],
            vec!["sections"],
        ),

        tool_def(
            "edit_arrangement",
            "Edit order slots and their Arranger lanes: op repeat|copy (start,end,times?,insert_at?), move (start,end,to), remove (start,end), reverse (start,end).",
            vec![
                ("op", prop_enum("Arrangement operation.", &["repeat", "copy", "move", "remove", "reverse"])),
                ("start", prop("integer", "0-based start slot.")),
                ("end", prop("integer", "Exclusive end slot (default start+1).")),
                ("times", prop_int_range("repeat/copy: copies to insert (default 1).", 1, 16)),
                ("insert_at", prop("integer", "repeat/copy: insertion slot (default end).")),
                ("to", prop("integer", "move: destination start in the resulting order list.")),
            ],
            vec!["op", "start"],
        ),

        tool_def(
            "transform_pattern",
            "Bulk musical transform on a pattern/channel/row range (transpose/transpose_diatonic/invert/retrograde/arpeggiate/legato/off_cleanup/quantize_to_scale; humanize adds deterministic velocity/timing/pan jitter; groove adds swing/accent/ghost patterns).",
            vec![
                ("pattern", prop("integer", "Pattern index (default order 0).")),
                ("op", prop_enum("Transform operation: transpose, transpose_diatonic, invert, retrograde, arpeggiate, legato, off_cleanup, quantize_to_scale, scale_velocity, humanize, groove, rotate, clear, euclidean, resize.", &["transpose", "transpose_diatonic", "invert", "retrograde", "arpeggiate", "legato", "off_cleanup", "quantize_to_scale", "scale_velocity", "humanize", "groove", "rotate", "clear", "euclidean", "resize"])),
                ("ch", prop("integer", "Optional 0-based channel (omit for all).")),
                ("channels", prop_array("Optional 0-based channel indices (alternative to ch).", prop("integer", "0-based channel."))),
                ("row_start", prop("integer", "Optional start row (default 0).")),
                ("row_end", prop("integer", "Optional exclusive end row.")),
                ("semitones", prop("integer", "Transpose semitones; non-octave values step through the scale when scale LOCK or snap_to_scale is active.")),
                ("snap_to_scale", prop("boolean", "Explicit override: true = scale-aware transpose (scale steps; nearest-note snap for 0 or octave shifts), false = chromatic. Omit to follow the song scale LOCK; aliases: quantize_to_scale/snap_notes_to_scale.")),
                ("key", prop("string", "Optional scale root override for diatonic/invert/arpeggiate/quantize.")),
                ("scale", prop("string", "Optional scale override.")),
                ("degrees", prop("integer", "Diatonic transpose steps (alias steps/scale_steps for transpose_diatonic).")),
                ("axis", prop("string", "Inversion pivot note/degree for invert (default first note in range).")),
                ("chord", prop_enum("Arpeggio chord for arpeggiate.", &["major", "minor", "sus2", "sus4", "dim", "aug", "maj7", "min7", "dom7"])),
                ("intervals", prop_array("Custom arpeggio semitone intervals [0,x,y,...].", prop_int_range("Semitone offset.", 0, 15))),
                ("force", prop("boolean", "Arpeggiate overwrites existing FX (default true).")),
                ("low", prop("string", "Optional pitch floor for diatonic/invert (note or byte).")),
                ("high", prop("string", "Optional pitch ceiling for diatonic/invert (note or byte).")),
                ("drop_leading", prop("boolean", "off_cleanup: also remove OFFs before any note in range (default false).")),
                ("factor", prop("number", "Velocity scale multiplier.")),
                ("offset", prop("integer", "Velocity additive offset.")),
                ("amount", prop("integer", "Humanize velocity jitter 1..32.")),
                ("timing", prop("integer", "Humanize note-delay jitter 0..15 ticks (EDx).")),
                ("pan_jitter", prop("integer", "Humanize pan jitter 0..64 around center (8xx when effect free).")),
                ("seed", prop("integer", "Random seed for humanize.")),
                ("swing_ticks", prop("integer", "Groove: delay odd rows 0..15 ticks (EDx).")),
                ("accent_every", prop("integer", "Groove: accent every N rows (0=off, default 4).")),
                ("accent_offset", prop("integer", "Groove: row offset in accent cycle.")),
                ("accent", prop("integer", "Groove: velocity delta -32..32.")),
                ("ghost_every", prop("integer", "Groove: ghost-note cycle length (0=off).")),
                ("ghost_offset", prop("integer", "Groove: row offset in ghost cycle.")),
                ("ghost_vel", prop("integer", "Groove: max ghost velocity 0..64.")),
                ("rows", prop("integer", "Row count for resize or shift for rotate.")),
                ("steps", prop("integer", "Euclidean total steps (default 16).")),
                ("hits", prop("integer", "Euclidean hit count.")),
                ("stride", prop("integer", "Row stride for euclidean (default 1).")),
                ("note", prop("string", "Note for euclidean hits (default C-4).")),
                ("ins", prop("integer", "1-based instrument for euclidean hits.")),
                ("vol", prop("integer", "Velocity 0..64 for euclidean hits.")),
            ],
            vec!["op"],
        ),

        tool_def(
            "edit_sample",
            "Edit a sample layer in-place: DC remove, auto-trim silence (trim_silence), crop, reverse, stereo tools (swap_channels, ms_encode, ms_decode, stereo_width, stereo_to_mono), fades, normalize, loop points, sample_map. Order: dc -> trim_silence -> trim_start/end -> reverse -> stereo ops -> fades -> normalize -> loop.",
            vec![
                ("slot", prop("integer", "1-based instrument slot.")),
                ("layer", prop("integer", "0-based sample layer (default 0).")),
                ("dc_remove", prop("boolean", "Remove DC offset.")),
                ("trim_silence", prop("boolean", "Auto-trim leading/trailing silence.")),
                ("trim_threshold", prop("number", "Auto-trim threshold ratio 0.0001..0.25 (default 0.002).")),
                ("trim_start", prop("integer", "Trim start frame (after auto-trim).")),
                ("trim_end", prop("integer", "Trim exclusive end frame (after auto-trim).")),
                ("reverse", prop("boolean", "Reverse sample PCM.")),
                ("swap_channels", prop("boolean", "Swap L/R stereo channels.")),
                ("ms_encode", prop("boolean", "Encode stereo L/R to Mid/Side (L=M, R=S).")),
                ("ms_decode", prop("boolean", "Decode Mid/Side back to L/R.")),
                ("stereo_width", prop("number", "Scale side signal 0.0..4.0 (0.75 narrow, 1.25 wide, stereo only).")),
                ("stereo_to_mono", prop("boolean", "Downmix stereo layer to mono.")),
                ("fade_in_frames", prop("integer", "Fade-in length in frames.")),
                ("fade_out_frames", prop("integer", "Fade-out length in frames.")),
                ("normalize", prop("boolean", "Normalize peak level.")),
                ("target_peak", prop("number", "Normalize target 0.05..1.0 (default 0.95).")),
                ("loop_mode", prop_enum("Sample loop mode.", &["none", "forward", "pingpong"])),
                ("loop_start", prop("integer", "Loop start frame.")),
                ("loop_length", prop("integer", "Loop length frames.")),
                ("sample_map", prop_array("Optional note-to-layer map overrides.", prop_object("Map entry.", vec![("note", prop_int_range("MIDI-like tracker note index.", 0, 95)), ("layer", prop("integer", "0-based sample layer."))], vec!["note", "layer"]))),
            ],
            vec!["slot"],
        ),

        tool_def(
            "slice_sample",
            "Slice a sample/region (mode: transient, grid, equal or manual) into 2..16 stereo-preserving pieces. Destination 'instrument' (default) creates one pitch-compensated sample-map instrument from C-4; destination 'group' creates one instrument per slice in a new sidebar InstrumentGroup and with create_grid:true also builds a GRID over new channels from that group; destination 'layers' replaces the source layer with one layer per slice inside the same instrument mapped from C-4 (parity with the Sample Editor Slice dialog). Undoable.",
            vec![
                ("slot", prop("integer", "1-based source instrument slot.")),
                ("layer", prop("integer", "0-based source layer (default 0).")),
                ("start_frame", prop("integer", "Optional region start frame.")),
                ("end_frame", prop("integer", "Optional exclusive region end frame.")),
                ("mode", prop_enum("Slicing mode (default transient).", &["transient", "grid", "equal", "manual"])),
                ("max_slices", prop_int_range("Transient max slices (default 16).", 2, 16)),
                ("sensitivity", prop_num_range("Transient sensitivity (default 5.0; 9.0 catches quiet hits).", 1.0, 9.0)),
                ("grid_div", prop_int_range("Beat-grid division: 1/16, 1/8, 1/4, 1/2, 1 BAR (default 4).", 0, 4)),
                ("grid_step", prop_enum("Beat-grid step by name (overrides grid_div).", &["1/16", "1/8", "1/4", "1/2", "1bar"])),
                ("equal_parts", prop_int_range("Equal mode piece count (default 4).", 2, 16)),
                ("markers", prop_array("Manual mode absolute frame markers.", prop("integer", "Source frame index."))),
                ("normalize", prop("boolean", "Normalize every slice peak to 0.95 (default false).")),
                ("zero_snap", prop("boolean", "Snap interior slice boundaries to quiet zero crossings within 2 ms (default false).")),
                ("edge_fade", prop("boolean", "Apply 1.5 ms fade-in/out edges to each slice (default false).")),
                ("destination", prop_enum("Slice output destination (default instrument).", &["instrument", "group", "layers"])),
                ("create_grid", prop("boolean", "With destination 'group': create a GRID from the new group and grow channels (default false).")),
                ("dest_slot", prop("integer", "Optional empty 1-based destination instrument slot for destination 'instrument'.")),
            ],
            vec!["slot"],
        ),

        tool_def(
            "render_to_sample",
            "Bounce a pattern, one isolated channel of a pattern, or the full song offline through the mixer into a new stereo sample (44.1 kHz default, 120 s cap). Destination new/empty slot or existing slot; optionally layer; undoable.",
            vec![
                ("scope", prop_enum("Bounce scope (default pattern).", &["pattern", "channel", "song"])),
                ("pattern", prop("integer", "0-based pattern for pattern/channel scope (default 0).")),
                ("ch", prop("integer", "0-based channel for 'channel' scope.")),
                ("rate", prop_int_range("Sample rate Hz (default 44100).", 8000, 96000)),
                ("max_seconds", prop_num_range("Bounce length cap in seconds (default 30).", 1.0, 120.0)),
                ("normalize", prop("boolean", "Normalize peak to 0.95 (default false).")),
                ("dest_slot", prop("integer", "Optional 1-based destination instrument slot (empty to create new).")),
                ("as_layer", prop("boolean", "Append as a new layer instead of replacing (default false).")),
                ("name", prop("string", "Optional sample/instrument name (max 22 chars).")),
            ],
            vec![],
        ),

        tool_def(
            "remove_instruments",
            "Clear multiple instrument slots (samples, maps, envelopes, patches) in ONE undo step; pattern notes stay.",
            vec![("slots", prop_array("1-based instrument slots to remove.", prop_int_range("1-based instrument slot.", 1, 255)))],
            vec!["slots"],
        ),

        tool_def(
            "set_groups",
            "Create or replace sidebar channel_groups and instrument_groups.",
            vec![
                ("channel_groups", prop_array("Channel groups.", prop_object("Group definition.", vec![("name", prop("string", "Group name.")), ("start", prop("integer", "0-based start channel.")), ("count", prop("integer", "Channel count.")), ("collapsed", prop("boolean", "Collapsed state."))], vec!["name", "start", "count"]))),
                ("instrument_groups", prop_array("Instrument groups.", prop_object("Group definition.", vec![("name", prop("string", "Group name.")), ("start", prop("integer", "1-based start slot.")), ("count", prop("integer", "Instrument count.")), ("collapsed", prop("boolean", "Collapsed state."))], vec!["name", "start", "count"]))),
            ],
            vec![],
        ),

        tool_def(
            "apply_master_fx_preset",
            "List or apply a built-in Master FX preset (omit 'preset' to list names).",
            vec![("preset", prop("string", "Preset name (case-insensitive substring)."))],
            vec![],
        ),

        tool_def(
            "export_stems",
            "Bounce individual active channel WAV stems into a directory. AI Assist asks the user to confirm file writes.",
            vec![
                ("dir", prop("string", "Output directory path.")),
                ("prefix", prop("string", "Filename prefix (default 'stem').")),
                ("rate", prop("integer", "Sample rate Hz (default 44100).")),
                ("duration", prop("number", "Max seconds (default 30).")),
            ],
            vec!["dir"],
        ),

        tool_def(
            "export_loop",
            "Export a seamless tail-wrapped WAV loop (with optional intro split, phase-aligned channel/group stems, loop-seam QA metrics, section/beat markers, and JSON manifest). Useful for loops, sample packs, live sets, video edits, and game engines. AI Assist asks the user to confirm file writes.",
            vec![
                ("dir", prop("string", "Output folder path.")),
                ("prefix", prop("string", "Filename prefix (default 'loop').")),
                ("rate", prop_int_range("Sample rate Hz (default 44100).", 8000, 96000)),
                ("warmup", prop("boolean", "Tail-wrap warm-up pass for seamless reverb/delay loops (default true).")),
                ("split_intro", prop("boolean", "Split orders before loop_start_order into <prefix>_intro.wav (default false).")),
                ("loop_start_order", prop("integer", "First order of the loop region (default restart_pos).")),
                ("loop_end_order", prop("integer", "Exclusive end order of the loop region (default orders.len()).")),
                ("stems", prop("boolean", "Also bounce matched-length seamless loop stems (default false).")),
                ("by_group", prop("boolean", "Bounce one stem per channel group (+ ungrouped channels) when stems=true (default false).")),
                ("manifest", prop("boolean", "Write <prefix>.manifest.json with loop/beat/section/QA metadata (default true).")),
                ("profile", prop_enum("Target profile stamped into manifest and used for optional helper files (default general).", &["general", "godot", "unity", "unreal", "bevy", "web"])),
                ("engine_helpers", prop("boolean", "Emit lightweight MIT-licensed helper/config files for the selected engine profile (defaults to true for non-general profiles, false for general).")),
            ],
            vec!["dir"],
        ),

        tool_def(
            "generate_sfx_pack",
            "Generate seeded round-robin WAV variations from a Sound Lab preset (with controlled pitch, tone, and decay jitter, silence trim, 2 ms fades, normalization, and JSON manifest). Great for drum kits, FX libraries, and procedural game SFX. AI Assist asks the user to confirm file writes.",
            vec![
                ("dir", prop("string", "Output folder path.")),
                ("preset", prop("string", "Sound Lab preset name (exact or substring match).")),
                ("prefix", prop("string", "Filename prefix (defaults to preset name).")),
                ("count", prop_int_range("Number of variations to render (default 4).", 1, 32)),
                ("seed", prop("integer", "Base deterministic seed (default 1).")),
                ("pitch_jitter", prop("number", "Pitch jitter in semitones 0..12 (default 1.5).")),
                ("tone_jitter", prop("number", "Filter/tone jitter fraction 0..0.5 (default 0.15).")),
                ("decay_jitter", prop("number", "Decay/length jitter fraction 0..0.5 (default 0.12).")),
                ("trim", prop("boolean", "Trim leading/trailing silence (default true).")),
                ("normalize_db", prop("number", "Peak normalize target dBFS (-24..0; default -1.0).")),
                ("rate", prop_int_range("Optional uniform output WAV sample rate Hz (omit for native rate).", 8000, 96000)),
                ("manifest", prop("boolean", "Write <prefix>.variations.json manifest (default true).")),
            ],
            vec!["dir", "preset"],
        ),

        tool_def(
            "set_mixer",
            "Adjust the song's master_volume (0..200), limiter (enabled/ceiling_db), restart_pos and per-channel volume (0..200)/pan (0..255)/width (0..200)/mute/solo. Stored in .ltstudio (MIXS) in headless and live mode; global_volume and swing are live-GUI performance controls.",
            vec![
                ("global_volume", prop("integer", "Global volume 0..64 (--live only).")),
                ("master_volume", prop("integer", "Master volume 0..200 (default 100).")),
                ("swing", prop("integer", "Row-pair swing percent 20..80 (50=straight; --live only).")),
                ("restart_pos", prop("integer", "Song loop restart order.")),
                ("limiter_enabled", prop("boolean", "Master lookahead limiter on/off.")),
                ("limiter_ceiling_db", prop("number", "Limiter ceiling dB (e.g. -0.2, -1.0, -3.0, -6.0).")),
                (
                    "channels",
                    prop(
                        "array",
                        "[{ ch, volume?:0..200 (100=unity), pan?:0..255 (128=center), width?:0..200 (100=normal), mute?:bool, solo?:bool }]",
                    ),
                ),
            ],
            vec![],
        ),

        tool_def(
            "get_routing",
            "Inspect per-channel sends (Delay A / Reverb B), low-pass/high-pass filters, gentle soft-clip drive, 3-band EQ (eq_low/eq_mid/eq_high), sidechain ducking, FX chain order (fx_order), send bus settings, automation lanes (with curve tension), macros and MIDI mappings.",
            vec![],
            vec![],
        ),

        tool_def(
            "set_routing",
            "Set per-channel send_a/send_b/filter/hpf/drive/eq_low/eq_mid/eq_high/ducking/fx_order, shared Delay/Reverb bus parameters and macro values/targets in one undo step.",
            vec![
                (
                    "channels",
                    prop(
                        "array",
                        "[{ ch, send_a?:0..100, send_b?:0..100, filter?:0..100 (100=open), hpf?:0..100 (0=off, 20Hz..2kHz), drive?:0..100 (0=off gentle exponential saturation), eq_low?:-12..12 dB (150Hz shelf), eq_mid?:-12..12 dB (900Hz peak), eq_high?:-12..12 dB (4.5kHz air shelf), duck_source?:0..N-1 | -1 | 'off', duck_depth?:0..100, duck_release?:10..2000 ms, fx_order?:['duck','lpf','hpf','eq','drive'] | 'default' }]",
                    ),
                ),
                (
                    "buses",
                    prop(
                        "object",
                        "{ delay: { enabled, sync, div:0..5, ms:40..1500, feedback:0..92, tone:0..100, return_level:0..100 }, reverb: { enabled, size:0..100, damp:0..100, predelay:0..80, return_level:0..100 } }",
                    ),
                ),
                (
                    "macros",
                    prop(
                        "array",
                        "[{ index:0..7, value?:0..100, target?: 'none'|'mfx:0..11'|'send_a:ch'|'send_b:ch'|'filter:ch'|'return:0|1'|'duck:ch' }]",
                    ),
                ),
            ],
            vec![],
        ),

        tool_def(
            "set_automation",
            "Create or replace song-timeline automation envelopes (volume/pan/filter/PWM/hpf) as breakpoints over absolute rows or order-relative {order, row?, value, curve?} points; curve (-100..100, 0=linear, +=ease-out, -=ease-in) shapes the segment leaving that point; one undo step.",
            vec![
                (
                    "lanes",
                    prop(
                        "array",
                        "[{ ch, param:'volume'|'pan'|'filter'|'pwm'|'hpf', points:[[row,value,curve?],...] | [{row,value,curve?},...] | [{order,row?,value,curve?},...] }]",
                    ),
                ),
                ("replace", prop("boolean", "Clear all existing lanes before adding (default false).")),
                ("clear", prop("boolean", "Remove all automation lanes.")),
            ],
            vec![],
        ),

        tool_def(
            "apply_song_patch",
            "Execute an ordered batch of tool operations atomically against the song, rolling back on failure (when stop_on_error is true) and committing in a single undo step. File-writing tools and transport/undo tools are not allowed inside ops; call them directly.",
            vec![
                (
                    "ops",
                    prop(
                        "array",
                        "[{ tool: string, arguments?: object }]",
                    ),
                ),
                ("dry_run", prop("boolean", "Validate and run all ops without committing or pushing undo (default false).")),
                ("stop_on_error", prop("boolean", "Abort and roll back all ops on first error (default true).")),
                ("label", prop("string", "Optional undo label for the combined patch.")),
            ],
            vec!["ops"],
        ),

        tool_def(
            "transport",
            "Live GUI playback & screen control (requires --live): play_song | play_pattern | stop | pause | jump_order | switch_screen | mute | solo | unsolo_all.",
            vec![
                ("action", prop("string", "play_song | play_pattern | stop | pause | jump_order | switch_screen | mute | solo | unsolo_all")),
                ("order", prop("integer", "Order slot for jump_order / play_song.")),
                ("pattern", prop("integer", "Pattern index for play_pattern.")),
                ("ch", prop("integer", "0-based channel for mute/solo.")),
                ("enabled", prop("boolean", "Optional explicit mute/solo state.")),
                ("screen", prop("string", "pattern | instrument | sample | song | matrix | grid | jam | vis")),
            ],
            vec!["action"],
        ),

    ]
}
