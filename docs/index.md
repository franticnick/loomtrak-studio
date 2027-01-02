---
title: LoomTrak Studio Documentation
description: LoomTrak Studio is a modern music tracker studio with legacy tracker support, built from scratch in Rust.
---

<div class="lt-hero" markdown>
<div class="lt-hero-copy" markdown>

# LoomTrak Studio

**A modern music tracker studio with legacy tracker support — built from scratch in Rust.**

Compose and arrange native `.ltstudio` songs in a native GPU editor, with legacy XM, ProTracker MOD, S3M, IT and C64 SID/PSID import into editable native projects, Sound Lab (including the built-in Studio synth with dual LFOs), Live Jam, and WAV/MIDI export.

<div class="lt-buttons">
<a class="md-button md-button--primary" href="BUILDING_AND_CLI/#quick-start">Get started</a>
<a class="md-button" href="USER_GUIDE/">User Guide</a>
<a class="md-button" href="AI_AND_MCP/">AI &amp; MCP</a>
<a class="md-button" href="MIDI_AND_LAUNCHKEY/">MIDI &amp; Launchkey</a>
<a class="md-button" href="https://github.com/franticnick/loomtrak-studio">GitHub</a>
</div>

<div class="lt-pills">
<span class="lt-pill">MIT License</span>
<span class="lt-pill">Rust 1.95+</span>
<span class="lt-pill">XM + ProTracker MOD</span>
<span class="lt-pill">Linux · macOS · Windows</span>
<span class="lt-pill">v1.0.5</span>
</div>

</div>
<div class="lt-hero-art" markdown>
![LoomTrak Studio icon](assets/brand/loomtrak-256.png)
</div>
</div>

![LoomTrak Studio playing the built-in Neon Circuit demo](assets/screenshots/playing.png){ .lt-shot }

<p style="text-align:center;font-size:0.8rem;opacity:0.75;">The built-in Neon Circuit demo: patterns, samples and the Starter Kit are generated procedurally in Rust.</p>

## What is LoomTrak Studio?

LoomTrak Studio is a modern music tracker studio built from scratch in Rust with
a crisp, resizable native GPU interface (`eframe`/`egui`). It combines a native
`.ltstudio` workflow with legacy **FastTracker II (XM)**, **ProTracker (MOD)**,
**Scream Tracker 3 (S3M)**, **Impulse Tracker (IT)** and **Commodore 64
SID/PSID** support, while making everyday composition, arrangement, sound
design and game-ready export fast and discoverable.

<div class="grid cards" markdown>

-   :material-waveform:{ .lg .middle } __Dual engine: XM + ProTracker__

    ---

    Switch between FT2 linear periods (**XM-LIN**) and classic ProTracker
    Amiga periods (**PT-AMI**). XM/MOD load with the matching engine; change
    it from the top-bar badge or Orders screen.

    [:octicons-arrow-right-24: Effects & formats](REFERENCE.md#supported-effects)

-   :material-piano:{ .lg .middle } __Fast pattern editing__

    ---

    EDIT vs REC are clearly separated (amber vs red). Use edit step
    (`Ctrl+1`–`9`), insert/delete row, mouse-drag block selection (with edge
    auto-scroll and channel-header track selection), whole-track copy/paste with
    copy scopes, Pattern Tools, pattern wrap, chord mode, global undo/redo and
    **FX Assist** to edit without memorizing hex; select a block (it is framed
    with a bottom-right **Loop?** checkbox and **▼ / ▲** transpose buttons), tick
    **Loop?** and press **F5** to loop-preview just those rows/channels, or click
    **PLAY SEL** / right-click. The **▼ / ▲** buttons transpose the selected
    notes (one scale step while `LOCK` is on, else ±1 semitone; **Shift+click**
    transposes a full octave). Click or drag the hexadecimal row numbers to
    select whole lines across all channels for the same framed **Loop?** +
    **F5** preview; a plain click on a row number also auditions every note in
    that row across all channels. `Space` toggles play/pause and
    `Shift+Space` restarts the current pattern from row 0.
    Group contiguous channels into
    collapsible groups with `Ctrl+G` — expanded groups show a coloured banner
    spanning their member channels instead of an extra column — and organize
    instruments into collapsible sidebar groups (both saved in `.ltstudio`
    projects).

    [:octicons-arrow-right-24: Pattern editor](USER_GUIDE.md#4-pattern-editor-basics-f2)

-   :material-grid-large:{ .lg .middle } __GRID step sequencer (`F4` / `Ctrl+Shift+B`)__

    ---

    Build a tracker-style 16-step GRID instrument over ordinary channel lines
    and rows running top-to-bottom. The redesigned GRID SETUP screen can record
    audio directly (**R** opens Record Audio locked to new instrument + Slice
    After -> Slice builds Instrument Group + GRID), slice the selected sample
    (**S**), or start from a sidebar instrument group/recording slice, four
    built-in live **CHIPTUNE / SID kits** (plus the **CUSTOM SID KIT** preset
    picker), five built-in procedural drum kits, or the **LOOM3 ACID** 16-step horizontal
    sequencer (live rotary knobs, NOTE/OCT/GATE/ACC/SLD/CUT-RES lanes,
    `RAND`/`MUT`/rotate/`-1`/`+1`/`-O`/`+O` transpose, and **`PLAY L3`** /
    **`PLAY`** page-preview toggles). Single-channel GRIDs stay standalone in
    Pattern view, and every GRID displays clickable **`L3`/`GR`** header
    badges to jump straight into `F4 GRID`. Multi-column GRIDs remain
    collapsible Pattern groups. Right-click opens a floating **SOUND PALETTE**
    popup (or sets `GATE=OFF` / clears `CUT`/`RES` locks in ACID view). On
    Loom3 columns, `Shift+A`/`Shift+S` toggle accent/slide and cells show
    orange/cyan badges or edge bars; its four-page STEP overview shows `PAGE
    1`–`PAGE 4` side by side for cross-page editing and single-page header
    audition, and clicking the GRID/preset names opens their lists. Steps are
    ordinary pattern data and play/export to WAV normally.

    [:octicons-arrow-right-24: GRID guide](USER_GUIDE.md#6b-grid-step-sequencer-f4-ctrlshiftb)

-   :material-midi:{ .lg .middle } __MIDI & Launchkey Mini MK3__

    ---

    Any MIDI keyboard previews, step-records and live-records. The Novation
    Launchkey Mini MK3 gets automatic DAW setup, transport, Session/Drum pads,
    multicolor RGB LED feedback and 8 mapped knobs with Shift modifiers.

    [:octicons-arrow-right-24: MIDI & Launchkey guide](MIDI_AND_LAUNCHKEY.md)

-   :material-robot-outline:{ .lg .middle } __AI Assist &amp; MCP Server (`Ctrl+Shift+I`)__

    ---

    Drive LoomTrak Studio from external agents via **`loomtrak-studio mcp [--live | --file | --new]`**
    (90 music-semantic tools, loopback-authenticated live bridge, starter
    song templates, scale/roman harmony helpers, deterministic melody/bass/arp/
    chord/motif generators, atomic `write_track` with degrees/chords/lengths/
    auto-OFF, `analyze_composition`/`critique_melody` feedback, mixed-layer
    sound design and isolated `analyze_timbre`, SID/drum-kit `get_grid`/
    `generate_drums`, role-tagged presets, deterministic
    mix/spectrum/masking/clipping/stem/arrangement analysis with audio-aware
    feedback, groove/arrangement/batch transforms, routing/automation/macros
    and MIDI export) or chat
    inside the built-in retro VGA **AI Assist** panel with OpenAI-compatible
    APIs and one-click **Ollama / llama.cpp / LM Studio** discovery. Includes
    the startup **Welcome dialog** with 4 templates and a SHA-256-verified
    **update checker**.

    [:octicons-arrow-right-24: AI &amp; MCP guide](AI_AND_MCP.md)

-   :material-tune:{ .lg .middle } __Sound Lab & Starter Kit__

    ---

    Create new instruments from Synth, Drum, FX, live **ChipTune / SID** (MOS
    6581/8580), live **Loom3** diode-ladder acid bass, or the flagship stereo
    **Studio** synth (dual polyBLEP oscillators, unison, multimode filter and
    two assignable LFO modulators; 104 built-in presets across all engines)
    using retro pixel-art **rotary-knob faceplates** (drag vertically or scroll
    wheel on any knob; live Loom3 preview updates as you turn them). Save your
    own sounds as named custom presets with **SAVE PRESET [P]**; they persist
    in the per-user `presets` file and appear in the scrollable Sound Lab list
    and the GRID LOOM3 **preset selector** (arrow buttons cycle; click the name for the list). Reopen and edit
    existing generated samples, SID patches and Loom3 recipes in place (all
    persisted in `.ltstudio`). Preview raw/live or
    from MIDI, Create/Apply, Save as New or Add Layer. The framed 96-note
    sample map supports click-cycle, drag-paint and **MAP ALL**, with
    New/Duplicate/Move instrument buttons, Starter Kit layer picker, click-to-preview and double-click/EDIT [Enter] layer editors; sidebar Shift-range/Ctrl-pick multi-select and Del removes selected instruments.
    F3 instruments hold mixed audio, Synth/Drum/FX and live SID layers; New
    chooses the layer type and double-clicking a layer opens its editor (audio
    layers open the Sample child editor). Import WAV, MP3 or FLAC samples with Ctrl+I, multi-select files in
    the import browser (optionally grouping new instruments), or drop audio
    files onto the window (decoded and embedded in `.ltstudio`; stereo files
    stay true stereo with stacked L/R waveforms and mid/side sample tools).
    The Sample editor has a zoomable waveform workspace and tabbed
    EDIT/LOOP-FX/PARAMS/INFO inspector, records mic/line-in/wave audio into a
    new or current instrument (remembering the input device), renders the
    current pattern, one channel or the full song into a stereo sample,
    auto-trims silence and opens a full **Slice** planner (transient/beat-grid/
    equal/manual, float sensitivity, audition with live playhead, merged
    instrument, Instrument Group + GRID or Split into Layers with one undo).
    The
    28-instrument Starter Kit provides drums, basses, leads, pads and FX — all
    procedural.
    The sidebar **INSTRUMENTS** list shows all 255 slots with names and sample
    counts (click to preview, double-click to edit sound, right-click to rename), collapsible instrument
    groups and **+**/**-** Add/Remove Instrument buttons including the five
    drum-kit choosers.

    [:octicons-arrow-right-24: Instruments & samples](USER_GUIDE.md#6-instruments-layers-and-sample-editor-f3)

-   :material-tune-vertical:{ .lg .middle } __Mixer & master volume__

    ---

    Per-channel volume (0–200%), pan/balance (0–255) and stereo width
    (0–200%) strip modes, VU meters, mute/solo, and a **MSTR** master strip
    (default 100% = unity gain, boost to 200%). Stereo samples mix L/R with
    channel pan and width; mixer and limiter settings are stored per song in
    `.ltstudio` (`MIXS`), loaded when you switch songs, and apply to playback,
    previews and offline renders. The clickable **AUDIO** strip shows
    DSP load, pre-limiter peak and limiter/clip counters and opens the
    **Audio Monitor & Limiter** dialog with ceiling presets and limiter bypass.
    Click the **`FX`** button on the **MSTR** bar to open the rotary-knob
    **Master FX Rack** (**Drive/Crush**, tempo-synced **Ping-Pong Delay**, and
    **Stereo Reverb** with 6 presets and MIDI learn for all 12 knobs, persisted
    in `.ltstudio` `MFX1`/`MIXR` and applied identically to live playback and
    WAV export). Orders **ROUTE** adds per-channel sends to shared Delay/Reverb
    buses, sidechain ducking, a per-channel low-pass filter, song-row
    volume/pan/filter/PWM automation envelopes and 8 macros (`.ltstudio` `MIXR`).

    [:octicons-arrow-right-24: Mixer & engine](USER_GUIDE.md#9-mixer-engine-and-song-info)

-   :material-palette:{ .lg .middle } __Fourteen colour themes (`Ctrl+Shift+T`)__

    ---

    Click the top-bar **THEME** button for a dropdown, press **`Ctrl+Shift+T`**
    to cycle, or use `--theme NAME`. Defaults to **Studio Slate** and includes
    Classic VGA, Green/Amber Phosphor, Cobalt, Royal Blue, Graphite Orange,
    Steel Teal, Lagoon, **High Contrast**, Paper Light, Warm Concrete, Midnight
    Pulse and Nordic Mist. Interactive choices persist for the next launch.

    [:octicons-arrow-right-24: Colour themes](REFERENCE.md#colour-themes)

-   :material-chart-line:{ .lg .middle } __Visualizer Lab (`Ctrl+K`)__

    ---

    Watch the song play in **3D Terrain**, **Radial 3D**, **Cyber City**, or
    **Classic** scope/spectrum modes, with per-channel mute tiles, stereo
    correlation and a mini deck spectrum toggle.

    [:octicons-arrow-right-24: Visualizer](USER_GUIDE.md#8b-visualizer-ctrlk-vis)

-   :material-export:{ .lg .middle } __Export Studio & game-engine packs__

    ---

    One-click presets for **Master WAV**, **Seamless Loop**, **Channel / Group
    Stems**, **Sample Pack**, **MIDI**, and game engines
    (**Godot**, **Unity**, **Unreal**, **Bevy**, **Web**). Includes tail-wrap
    warmup, intro + loop splitting, live **What This Export Does** feedback,
    pre-flight file preview, seam QA scorecard, and seeded round-robin
    **Sound Variations** packs.

    [:octicons-arrow-right-24: Building & CLI](BUILDING_AND_CLI.md)

-   :material-grid:{ .lg .middle } __Arranger, Live Jam & projects__

    ---

    Reuse channel columns from other patterns in the Arranger, launch clips on
    the fly with optional scale lock, and keep lanes non-destructively in
    native `.ltstudio` projects (the only project save format; XM/MOD are
    import/playback formats).

    [:octicons-arrow-right-24: Orders & Arranger](USER_GUIDE.md#7-orders-song-settings-and-the-song-arranger-f12-arranger)

-   :material-help-circle:{ .lg .middle } __Contextual help & tutorial__

    ---

    Press **`F1`** (or **`?`** in any dialog) for an interactive visual
    guide that follows your active tab: annotated screen map, numbered legend
    and shortcuts. Click any map pin or guide row (or press `1`–`9`) for a
    deeper detail page with how-to steps, related areas and Arranger/To Pat
    guidance. Click **MANUAL** inside `F1` for the full cheat sheet without
    leaving your editor, and **LoomTrak Studio Academy** teaches in 10 lessons.

    [:octicons-arrow-right-24: Help & tutorial](HELP_AND_TUTORIAL.md)

-   :material-console:{ .lg .middle } __CLI & background export__

    ---

    Render WAVs, print module info, generate the demo project or export the
    Starter Kit from the command line. In the GUI, WAV export runs in the
    background with progress and safe cancel.

    [:octicons-arrow-right-24: Building & CLI](BUILDING_AND_CLI.md)

</div>

## Quick start

### Download a release

Grab the latest build from **[GitHub Releases](https://github.com/franticnick/loomtrak-studio/releases)**:

- **Linux x64:** `.deb`, `AppImage`, or portable `.tar.gz`
- **Linux ARM64 / Raspberry Pi:** `.deb` or portable `.tar.gz` (64-bit Raspberry Pi OS; Pi 4/5 recommended)
- **Arch Linux x64:** `.pkg.tar.zst`
- **macOS:** universal `.dmg` or app `.zip` (Intel + Apple Silicon)
- **Windows x64:** Inno Setup installer `.exe` or portable `.zip`

### Or build and run

```bash
git clone https://github.com/franticnick/loomtrak-studio.git
cd loomtrak-studio
cargo build --release
./target/release/loomtrak-studio
```

On Linux you also need `build-essential`, `pkg-config` and `libasound2-dev`;
see [Building & CLI](BUILDING_AND_CLI.md) for every platform and option.

### Your first 60 seconds

| Step | Action |
|---|---|
| 1 | Press **`F5`** to play the built-in *Neon Circuit* demo. |
| 2 | Press **`P`** to pause/resume in place; **`F8`** stops. |
| 3 | Press **`Ctrl+T`** for the 10-lesson **LoomTrak Studio Academy** tour. |
| 4 | Press **`F1`** (or top-bar **`? F1`**) for visual help on the current screen, or **`?`** in any dialog. |
| 5 | Press **`F2`**, **`Ctrl+Space`** for EDIT, then **`Enter`** on a cell for **FX Assist**. |
| 6 | Explore **`F12` Orders**, **ARRANGER** (`Ctrl+Shift+M`), **JAM** (`Ctrl+J`), and **EXPORT** — and try the top-bar **THEME** button or **`Ctrl+Shift+T`** for the 14 colour palettes (defaults to **Studio Slate**). |
| 7 | **`F10`** saves native `.ltstudio`, **`F11`** exports WAV, **`Ctrl+Shift+S`** saves the project to a new path — or open the **EXPORT** tab for loop packs, stems, game-engine presets and Sound Lab variations. |

---

## Explore the documentation

| Guide | What you will find |
|---|---|
| [User Guide](USER_GUIDE.md) | Step-by-step workflow from first launch to composing, arranging, jamming, mixing and exporting, with recipes and key tables. |
| [AI & MCP Server](AI_AND_MCP.md) | Built-in AI Assist panel, Ollama/llama.cpp/LM Studio discovery, and the 90-tool stdio MCP server. |
| [MIDI & Launchkey Mini MK3](MIDI_AND_LAUNCHKEY.md) | Every MIDI message, preview/step/live-record rule, sustain and chord behavior, Launchkey buttons, pads, LED colors, knobs (including Shift mappings), Sound Lab audition and troubleshooting. |
| [Reference](REFERENCE.md) | Complete keybindings, contextual help, 40 effects (38 XM + SID automation), MOD import/playback details, WAV/streaming behavior, CLI and testing coverage. |
| [Help & Tutorial](HELP_AND_TUTORIAL.md) | How `F1` / dialog `?` contextual help works, the in-overlay `MANUAL` reference view, and all 10 LoomTrak Studio Academy lessons. |
| [Building & CLI](BUILDING_AND_CLI.md) | Dependencies, build commands, GUI options, every CLI command, testing and publishing docs. |
| [Project & License](PROJECT_AND_LICENSE.md) | MIT license, Terms of Use, third-party notices, dependencies and contributing links. |

---

## A look inside

| | |
|---|---|
| ![Pattern editor](assets/screenshots/pattern.png) | ![Song Arranger](assets/screenshots/arranger.png) |
| **Pattern editor** — groups, clickable `L3`/`GR` badges, continuous follow, beat/bar bands, edit step, toolbar and VU meters | **Song Arranger** — per-channel pattern lane matrix with mini density strips and the same channel header as the Pattern editor |
| ![Export Studio](assets/screenshots/export-studio.png) | ![Visualizer Lab](assets/screenshots/visualizer.png) |
| **Export Studio** — DAW & game-engine presets, loop/stem options, live option description and pre-flight QA | **Visualizer Lab** — 3D Terrain, Radial 3D, Cyber City and Classic modes with XY vectorscope and channel mute tiles |
| ![Instrument editor](assets/screenshots/instrument.png) | ![Sample editor](assets/screenshots/sample.png) |
| **Instrument editor** — envelopes, 16-layer rack, adaptive inspector and waveform preview | **Sample editor** — zoomable waveform, loop/stereo tools, Record/Render and Trim/Slice |
| ![GRID editor](assets/screenshots/grid-editor.png) | ![Live Jam](assets/screenshots/jam.png) |
| **GRID editor** — tracker-style step sequencer with colored instrument paint, velocity, Euclidean fill and FX | **Live Jam** — clip launcher grid with scale lock and live pads |
| ![Master FX Rack](assets/screenshots/master-fx.png) | ![Routing & Automation](assets/screenshots/routing.png) |
| **Master FX Rack** — rotary-knob Drive/Crush, tempo-synced Ping-Pong Delay & Stereo Reverb with 6 presets | **Routing & Automation** — per-channel Delay/Reverb sends, LPF, sidechain ducking, automation and macros |
| ![Mix Analysis](assets/screenshots/mix-analysis.png) | ![Audio Monitor & Limiter](assets/screenshots/audio-monitor.png) |
| **Mix Analysis** — offline LUFS, true peak, clipping, spectral balance and actionable feedback | **Audio Monitor & Limiter** — live DSP/peak meters, ceiling presets and output buffer settings |
| ![FX Assist](assets/screenshots/fx-assist.png) | ![Sound Lab](assets/screenshots/soundlab.png) |
| **FX Assist** — effects by name with sliders and presets | **Sound Lab** — preview, inspect and create Synth, Drum, FX, SID, Loom3 and Studio sounds |
| ![Orders & song settings](assets/screenshots/orders.png) | ![Lane Source picker](assets/screenshots/lane-picker.png) |
| **Orders** — sequence, song settings, engine, scale and export actions | **Arranger lane picker** — reuse a channel column from another pattern |
| ![Contextual help](assets/screenshots/context-help.png) | ![Guided tutorial](assets/screenshots/tutorial.png) |
| **Contextual help** — F1 annotated map, clickable pins, detail pages and shortcuts | **LoomTrak Studio Academy** — 10 interactive lessons from welcome to export |
| ![Welcome dialog](assets/screenshots/welcome.png) | ![AI Assist](assets/screenshots/ai-assist.png) |
| **Welcome dialog** — recent projects, 4 starter templates, demos and update checker | **AI Assist** — built-in assistant panel with local LLM discovery and MCP integration |
| ![Songs in Folder](assets/screenshots/song-list.png) | ![Import Notes](assets/screenshots/import-notes.png) |
| **Song / Songs in Folder** — title click: open, import SID, new, save, save as, project, export + folder songs | **Import Notes** — S3M/IT/SID conversion notes opened from Song Info |

**Fourteen built-in colour themes** — Classic VGA, Green Phosphor, Amber
Phosphor, Cobalt, Royal Blue, Graphite Orange, Steel Teal, Lagoon, High
Contrast, Paper Light, Warm Concrete, **Studio Slate** (default), Midnight
Pulse and Nordic Mist:

![LoomTrak Studio colour theme presets](assets/screenshots/themes.png)

---

## Open source

LoomTrak Studio is released under the **MIT License**. The runtime uses a small,
permissive dependency set (`eframe`, `egui`, `ab_glyph`, `claxon`, `cpal`, `midir`, `sidera`, `sori-mp3-dec`, `libc`) and the MIT-licensed `ProFont Bold` font. See
[Project & License](PROJECT_AND_LICENSE.md) for terms, notices and credits.

**Found a bug or have an idea?** Open an issue on
[GitHub](https://github.com/franticnick/loomtrak-studio/issues) — and press `F1`
inside the app whenever something is not obvious.
