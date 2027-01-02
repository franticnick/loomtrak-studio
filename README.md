# LoomTrak Studio

<img src="assets/icons/loomtrak-128.png" alt="LoomTrak Studio icon: a cyan L, yellow waveform and magenta playhead on a dark rounded tile" width="128" align="right">

**A modern music tracker studio with legacy tracker support — built from scratch in Rust.**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Documentation](https://img.shields.io/badge/docs-franticnick.github.io%2Floomtrak--studio-blue.svg)](https://franticnick.github.io/loomtrak-studio/)
[![Rust 1.95+](https://img.shields.io/badge/rust-1.95%2B-orange.svg)](https://www.rust-lang.org/)
[![Version 1.0.5](https://img.shields.io/badge/version-1.0.5-informational.svg)](Cargo.toml)
[![Tests: 588 passing](https://img.shields.io/badge/tests-588%20passing-brightgreen.svg)](#testing)
[![Release](https://img.shields.io/github/v/release/franticnick/loomtrak-studio)](https://github.com/franticnick/loomtrak-studio/releases)
[![CI](https://github.com/franticnick/loomtrak-studio/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/franticnick/loomtrak-studio/actions/workflows/ci.yml)
[![Security](https://github.com/franticnick/loomtrak-studio/actions/workflows/security.yml/badge.svg?branch=main)](https://github.com/franticnick/loomtrak-studio/actions/workflows/security.yml)

Compose and arrange native `.ltstudio` songs in a native GPU editor, with legacy XM, ProTracker MOD, S3M, IT and C64 SID/PSID import into editable native projects, Sound Lab (including the built-in Studio synth with dual LFOs), Live Jam, and WAV/MIDI export.

LoomTrak Studio is a native binary with a small, permissive dependency set,
freely resizable GPU UI and a non-destructive per-channel **Song Arranger**.

New to trackers? You do not need a manual to get started: press **`Ctrl+T`** in
the app for the interactive **LoomTrak Studio Academy** tutorial, or follow the
[Quick start](#quick-start) below.

![LoomTrak Studio playing the built-in Neon Circuit demo](assets/screenshots/playing.png)

**Full documentation site:** **[franticnick.github.io/loomtrak-studio](https://franticnick.github.io/loomtrak-studio/)** —
including the complete [MIDI & Launchkey Mini MK3 guide](docs/MIDI_AND_LAUNCHKEY.md).

**Jump to:** [Quick start](#quick-start) · [Features](#whats-inside) ·
[Screenshots](#screenshots) · [Documentation](#documentation) ·
[Building](#building-from-source) · [CLI](#command-line) · [Testing](#testing) ·
[License & terms](#license-terms-and-third-party-software)

---

## Quick start

### Prebuilt packages

Download the latest release from
**[GitHub Releases](https://github.com/franticnick/loomtrak-studio/releases)**:

- **Linux x64:** `.deb` package, `AppImage`, or portable `.tar.gz`
- **Linux ARM64 / Raspberry Pi:** `.deb` package or portable `.tar.gz` (64-bit Raspberry Pi OS / Debian arm64; Pi 4/5 recommended)
- **Arch Linux x64:** `.pkg.tar.zst` package (`sudo pacman -U ...`)
- **macOS:** universal `.dmg` / `app` zip (Intel + Apple Silicon)
- **Windows x64:** Inno Setup installer `.exe` or portable `.zip`

Release packages from **v1.0.5+** also carry GitHub build-provenance attestations:
after downloading `SHA256SUMS.txt` you can verify integrity with
`sha256sum -c SHA256SUMS.txt` and origin with
`gh attestation verify --owner franticnick <package-file>`.

Or build from source below.

### 1. Install prerequisites

- **Rust 1.95 or newer** (edition 2021) — install with [rustup](https://rustup.rs/).
- **Linux build tools and ALSA headers** (for audio output and input), plus `pkg-config`:
  - Debian/Ubuntu: `sudo apt-get install -y build-essential pkg-config libasound2-dev`
  - Fedora: `sudo dnf install -y gcc pkgconf-pkg-config alsa-lib-devel`
  - Arch: `sudo pacman -S --needed base-devel pkgconf alsa-lib`
- A working **X11 or Wayland** desktop session for the window. `eframe`/`winit`
  loads X11/Wayland and OpenGL (`glow`) libraries dynamically at runtime.
- **macOS and Windows** are supported by the upstream `cpal`/`eframe` crates,
  but LoomTrak Studio has currently only been tested on Linux.

### 2. Clone, build and run

```bash
git clone https://github.com/franticnick/loomtrak-studio.git
cd loomtrak-studio
cargo build --release
./target/release/loomtrak-studio
```

On Windows the binary is `target\release\loomtrak-studio.exe`. You can also open a
module directly:

```bash
./target/release/loomtrak-studio song.xm
./target/release/loomtrak-studio song.mod
./target/release/loomtrak-studio song.s3m      # Scream Tracker 3, converted on load
./target/release/loomtrak-studio song.it       # Impulse Tracker, converted on load
./target/release/loomtrak-studio song.sid      # C64 SID (PSID), converted on load
./target/release/loomtrak-studio project.ltstudio
```

The app opens with the built-in procedurally synthesized demo song
**“Neon Circuit”**, stopped and ready to play. If no audio output device is
available, playback, VU meters and scopes still move in a silent clock-driven
mode.

### 3. Your first 60 seconds

| Step | What to do |
|---|---|
| 1 | Press **`Space`** (or **`F5`**) to play the demo song — the Pattern view follows the playing order, pattern and row (scrolling pauses follow; **`Ctrl+F`** resumes it). |
| 2 | Press **`P`** or the top-bar **`PAUSE`** button to freeze/resume playback in place. |
| 3 | Press **`Ctrl+T`** to open **LoomTrak Studio Academy**, 10 interactive lessons with **OPEN …** buttons that jump to the editor being discussed. |
| 4 | Press **`F1`** (or the top-bar **`? F1`** button) for visual contextual help on whatever is on screen; dialogs also have a **`?`** button. Click **`MANUAL`** inside `F1` for the full key reference, or open the written [User Guide](docs/USER_GUIDE.md). |
| 5 | Press **`F2`** for Pattern, **`Ctrl+Space`** for edit mode, and **`Enter`** on a cell to open **FX Assist** — pick effects and tweak values without memorizing hex. |
| 6 | Explore **`F12` Orders**, the **`ARRANGER`** Song Arranger (`Ctrl+Shift+M`), **`JAM`** (`Ctrl+J`), and **`EXPORT`** — and try the top-bar **THEME** dropdown or **`Ctrl+Shift+T`** for the 14 colour palettes (defaults to **Studio Slate**). |
| 7 | Press **`F10`** to save the song as a native `.ltstudio` project, **`F11`** to export WAV (with a progress dialog and Cancel), or **`Ctrl+Shift+S`** to save the project to a new path. |

### Format Comparison Matrix

| Format | Open | Save / Export | What is preserved |
|---|:---:|:---:|---|
| **`.ltstudio` v1** | Yes | Yes (`F10` / `Ctrl+Shift+S`) | Lossless self-contained native project: `HEAD`/`PATT`/`INST` plus Arranger lanes, channel/instrument groups (`GRPS`/`IGRP`), GRID layouts (`GRDS`), custom scales (`CSCL`/`SCAL`), Master FX (`MFX1`), routing/send buses/automation/macros/MIDI learn (`MIXR`), per-song mixer/limiter state (`MIXS`), optional curved-envelope tensions (`ENVC`), Sound Lab / Studio / SID recipes, exact `f32` mono/interleaved-stereo PCM, and atomic save |
| **`.xm`** | Yes | Import / playback only | FastTracker II 1.04 (up to 32 ch, 128 inst, envelopes, ping-pong loops); stereo-flag samples import as stereo. Save to `.ltstudio` (native format) |
| **`.mod`** | Yes | Import / playback only | 4-channel ProTracker 31-sample module; save to `.ltstudio` |
| **`.s3m` / `.it`** | Yes | Import → `.ltstudio` | Scream Tracker 3 / Impulse Tracker (incl. IT2.14/2.15 compression), converted to the internal engine on load with import notes; save as `.ltstudio` |
| **`.sid` (PSID/RSID)** | Yes | Import → `.ltstudio` | C64 SID voices captured via built-in 6502 player emulator into patterns + live SID patches; save as `.ltstudio` |
| **`.wav` / `.mp3` / `.flac`** | Import (`Ctrl+I` / drop) | WAV (`F11` / `PAT WAV`) | Imported as mono or true interleaved-stereo instrument samples (stereo L/R kept untouched, embedded losslessly inside `.ltstudio`); GUI export captures mixer/limiter mixdown; CLI `render` streams straight to disk |

### Quick Tips & Troubleshooting

- **Stuck note or runaway preview:** press **`Shift+F8`** (Panic / All Notes Off) to immediately silence every voice and preview.
- **HiDPI / crisp pixel scaling:** pass **`--integer-scale`** or press **`Ctrl+Shift+L`** anytime to toggle whole-integer framebuffer scaling with themed borders vs. aspect-fit stretching.
- **Reduced motion:** pass **`--reduced-motion`** to disable the scrolling title marquee and smooth decorative motion.
- **Non-US keyboards & Unicode text:** text inputs use OS layout-aware character events (`egui::Event::Text`), and glyph rendering falls back to the default `egui` fonts when a character is missing from the bundled `ProFont Bold` font.
- **New workflow shortcuts:** **`Ctrl+Shift+U`** clones/makes the current pattern unique, **`Ctrl+Enter`** jumps to the instrument under the cursor, and in GRID **`Ctrl+Delete`** removes the selected column while **`Ctrl+Shift+Left/Right`** reorders it.

---

## What's inside

### At a glance

| Area | Details |
|---|---|
| **Frequency engines** | Dual toggle: **`XM-LIN`** (FT2 linear periods) and **`PT-AMI`** (ProTracker/Amiga periods) |
| **Capacity** | Dynamic channel count up to 1,024 (no 32-channel limit; XM/MOD/S3M/IT import retains their format limits) · 255 instruments · 512 patterns · up to 512 rows/pattern · up to 16 mixed layers/instrument · 12-point vol/pan envelopes |
| **Sound Lab** | 6 engines · **104 built-in presets** + custom user presets (`SAVE PRESET [P]`) |
| **Effects** | 40 FX Assist entries (38 XM commands + SID/Loom3 `Yxx`/`Zxx`) + volume-column commands |
| **Native format** | Self-contained **`.ltstudio` v1** (`HEAD`/`PATT`/`INST` + optional metadata chunks, exact `f32` mono/stereo PCM) |
| **Import / Export** | Import XM, MOD, S3M, IT, C64 SID/PSID, WAV/MP3/FLAC · Export `.ltstudio`, WAV (16-bit stereo), stems, loops, MIDI (SMF type 1) |
| **Themes & Help** | 14 built-in palette presets · interactive `F1` contextual help · 10-lesson tutorial |
| **AI & MCP** | OpenAI-compatible AI Assist (up to 10 tool rounds) · **90-tool** MCP server (`--live` or headless; ~28-tool Core profile) |

### Audio engine & mixer

- **Dual-engine identity** — top-bar toggle switches between **`XM-LIN`** and
  **`PT-AMI`** (XM files open in XM mode, MOD files in ProTracker). Switching
  applies across song, pattern, preview, Jam, WAV and CLI renderers.
- **FT2-style replayer** — dynamically sized channel mixer (FT2/XM profiles keep their legacy behavior), tick timing (`2.5 / BPM`), linear and
  Amiga period tables, 8/16-bit imported samples (stored internally as exact
  `f32` PCM), forward and ping-pong loops, 12-point volume/panning envelopes
  with sustain/loop/fade-out, auto-vibrato, and the full XM effect set
  (`0`–`F`, `G`, `H`, `K`, `L`, `P`, `R`, `T`, `X`) plus volume-column commands.
- **Mixer & lookahead limiter** — 4-point cubic interpolation, constant-power
  panning, unity-gain default with 0–200% master and per-channel faders, and a
  transparent lookahead peak limiter (`2 ms` lookahead, `0.98` ceiling, `80 ms`
  release, linear below ceiling).
- **Audio Monitor & Limiter** — click the sidebar **AUDIO** strip (DSP load bar,
  held pre-limiter peak in dBFS, limiter-hit `L` / hard-clip `C` counters) for
  limiter ON/OFF, ceiling presets (`-0.2` / `-1` / `-3` / `-6 dBFS`), manual
  `MSTR -5%`, counter reset, output device picker (`D`), live buffer size
  (`B`: `AUTO` / `512` / `1024` / `2048` / `4096` frames), and MIDI record offset.

### Interface, themes & contextual help

- **Resizable native GPU UI (`eframe`/`egui`)** — scales cleanly to any window
  size and DPI, with click-to-jump / draggable / wheel scrollbars and a custom
  embedded app icon + `.desktop` launcher.
- **Persistent right sidebar** — always accessible across every screen:
  - **INSTRUMENTS** (255 slots): click/wheel to select, double-click an
    instrument or group header to rename, **Shift-click** range / **Ctrl-click**
    cherry-pick for multi-delete (`Del` or `-`). Header **`+`** opens Add
    Instrument (blank slot, audio import, Starter Kit, 5 drum kits, or new LOOM3
    instrument from any built-in/custom preset).
  - **10-channel Mixer**: **VOL / PAN / WID** strips (vol 0–200%, pan 0–255 with
    128 = centre, width 0–200% where 0 = mono / 100 = normal), **M**/**S**
    buttons, and **MSTR** fader (state persisted per song in `.ltstudio` `MIXS`).
  - **AUDIO** strip & **Inspector**: context info plus always-visible
    **UNDO/REDO** buttons with history counts.
- **Interactive contextual help (`F1` / `?`)** — annotated schematic with
  numbered pins, legend, and shortcuts. Click any pin/row (or press `1`–`9`) for
  detail pages, how-to steps, related links, and tips (`Esc`/`Backspace` steps
  back). Covers all 10 screen topics (plus Export via `FileExportWav`) and every
  dialog (`?` in each header, **TAB HELP** jumps to the underlying tab,
  **`MANUAL`** opens the static key reference, `Left`/`Right`/wheel browse).
- **14 colour themes** — **Studio Slate** (default), **Classic VGA**, **Green
  Phosphor**, **Amber Phosphor**, **Cobalt**, **Royal Blue**, **Graphite
  Orange**, **Steel Teal**, **Lagoon**, **High Contrast** (colourblind-safe),
  **Paper Light**, **Warm Concrete**, **Midnight Pulse**, and **Nordic Mist**.
  Switch from the top-bar **THEME** dropdown, cycle with `Ctrl+Shift+T` (saved),
  or launch once with `--theme NAME`.
- **Song dialog & folder browsing** — click the song title for **OPEN…**, **IMPORT
  SID…** (`D`), **NEW SONG**, **SAVE**, **SAVE AS**, **SAVE PROJECT**, **EXPORT
  WAV**, **PAT WAV**, and a folder song picker (`Ctrl+PgUp`/`PgDn`, `<`/`>`
  before **PLAY**, or Song Info `I` `< PREV`/`NEXT >`). Stepping/picking while
  playing starts the new song in the same mode.

### Composition, arrangement & visualization

- **Pattern editor (`F2`)** — 8 channels × 34 rows visible (horizontal scroll up
  to the song channel count), alternating lanes, 4-row beat / 16-row bar bands, per-channel
  VUs, and continuous centered playback follow (`Ctrl+F` toggles; scrolling or
  clicking an order pauses follow).
  - **Shared two-row channel headers** — reused in both Pattern and Arranger:
    `CHxx` + live scope + clickable `L3`/`GR` grid badges, then `M`/`S`, inline
    pan bar, `RT` + 6 FX dots (Quick Mix / Routing), and volume bar (gutter
    `MIX` toggle collapses the second row).
  - **Modes & playback** — starts in safe `JAZZ`/audition (`Ctrl+Space` toggles
    `EDIT`, `Space` play/pause, `Shift+Space` restart pattern from row 0, `F5`
    song, `Ctrl+R`/`REC` live record with red playhead band). Clicking a cell
    while stopped/paused auditions that channel for ~1.3 s (and updates the
    paused resume row).
  - **Selections & tools** — drag blocks, drag row numbers for full lines, click
    a channel header for its track (`Shift+click` mutes), or `Shift+Arrows`.
    Framed selections include **Loop?** + **▼ / ▲** transpose (scale-aware while
    `LOCK` is on; `Shift+click` = octave). Whole-track `Ctrl+Shift+C/X/V` with
    copy scope (`Ctrl+Shift+F`), edit step (`0–64`), `Insert`/`Shift+Delete`,
    linear interpolation (`Ctrl+E`), Pattern Tools (`Ctrl+P`: Fill Down,
    Reverse, Fade In/Out, Echo, log interpolation, seeded Humanize, Groove),
    pattern wrap, chord mode (`Ctrl+H`), and top-bar **PAT WAV** (`Ctrl+Shift+W`).
- **FX Assist (`Enter`)** — picker/editor for all **40** effect entries (38 XM
  commands plus SID/Loom3 `Yxx` pulse-width/resonance and `Zxx` cutoff) with
  categories, sliders, steppers, chips, presets, live hex preview, and undo.
- **Channel & instrument groups (`.ltstudio`)** — contiguous collapsible groups:
  - *Channel groups* (`GRPS`): `Ctrl+G` on Pattern; expanded groups show a
    spanning banner with group name, GRID badge, and 5-segment meter while
    keeping member channels side by side (`R` rename, `Del` ungroup,
    `Ctrl+Shift+G` toggle).
  - *Instrument groups* (`IGRP`): `Ctrl+G` on a sidebar range; double-click
    header to rename from any screen (*Neon Circuit* opens with `DRUMS`, `SYNTH`,
    and `ACCENTS` expanded).
- **GRID step sequencer (`F4` / `Ctrl+Shift+B`)** — non-destructive 16-step
  tracker-style view over ordinary channels (10 visible columns; horizontal
  scroll for wider units):
  - **GRID SETUP** — build from **RECORD AUDIO → SLICE → GRID** (`R`), **SLICE
    SAMPLE → GRID** (`S`), existing instrument groups, **4 Chiptune/SID kits** +
    **Custom SID Kit…** (`C`, 2–16 presets), **5 drum kits**, **LOOM3 ACID**
    sequencer (`A`), or **EXISTING GRIDS**. **TARGET CHANNELS** attaches
    non-destructively (adds a matching channel group when ungrouped, extends
    with `+ COL` / detaches with `- LAST`; channels grow dynamically up to 1,024).
  - **Dynamic headers & controls** — column headers reflect the actual lit note
    steps on the current page (`CHxx-II` default when empty, actual
    slot/name/color when single, `CHxx-MIX` + `<Dominant> +N` when mixed).
    Click a normal header to **solo/unsolo** (exclusive, clears mute on solo,
    honored in GRID preview playback); `Shift+click` mutes/unmutes. Multi-page
    `PG` headers select their page.
  - **Painting & Step Inspector** — right-click any step for the **Sound
    Palette** popup (color swatches + `OFF` key-off, hover to audition); click
    empty to paint, click lit to select, drag empty to stroke, drag lit
    horizontally to scrub velocity (`V1..V8`), `Delete`/`Backspace` to clear.
    **NOTE** picks root/scale/octave (persists per GRID); the bottom **Step
    Inspector** offers `NOTE`, `VEL 1..8`, 2-column **`FX` picker**, sliders and
    presets (`Shift+Enter` opens full FX Assist with draft audio preview).
  - **Rhythm tools & playback** — `Shift+drag`/`Arrows` block select,
    `Ctrl+C/X/V`, `Ctrl+E` Euclidean/random generator, `Ctrl+Up/Down` rotate,
    `F` flip, `O` invert, `Ctrl+Left/Right` mirror, `Ctrl+D` duplicate to next
    page. `PLAY`/`F5` loops the active GRID's page (honoring mute/solo),
    `F6`/`PLAY PAT` loops the full pattern, `F7` plays from cursor.
  - **LOOM3 ACID view** — standalone 1-channel sequencer with 6 live rotary
    knobs, `< preset (i/N) >` selector (`I` for list),
    `NOTE`/`OCT`/`GATE`/`ACC`/`SLD`/`CUT`-`RES` lanes, `RAND`/`MUT`/rotate/transpose,
    and a side-by-side 4-page **`STEP`** view.
- **Song Arranger (`ARRANGER` / `Ctrl+Shift+M`) & `F12 SONG`** — `F12` handles
  song settings, exports (**MIDI**, **ANALYZE**, Exp WAV, Pat WAV), and Pattern
  Usage (double-click opens in `F2`). **ARRANGER** uses a compact lane matrix
  (`Pxx` primary stamped on every cell, `*Pxx` override with star badge, `OFF`)
  sharing Pattern's two-row channel header. Click any cell (or press `Enter` /
  `Pick`) to open the compact **Lane Source dropdown** anchored right beside the
  cell (16-step silhouette, voice tag, note count, `CUR`/`MAIN` badges,
  hazard-striped `× OFF`; click outside or `Esc` closes). Includes `+New`/`Dup`/`Del`/`Up`/`Dn`/`Copy`/`Cut`/`Paste`/`Paste Below`,
  drag-to-reorder slots, double-click `SLOT` play/jump, right-click `SLOT`
  menu, and **To Pat** (`U`). The expanded deck `ORDER` panel mirrors this as a
  compact clickable lane grid.
- **Live Jam (`Ctrl+J`)** — 40 clips/page (`4×10`) with progress bars,
  `NEXT IN Xr` countdown, active-channel dots, `Q:PAT/16r/32r/NOW` quantization
  (`Shift+Q`), `LOOP`/`SEQ` auto-chain (`Shift+C`), Capture Performance
  (`CAP`/`APPLY`/`CLR`), **`STEMS`** matrix (`Tab`), dynamic `SCALE PADS N` /
  `FREE PADS 12`, and `Ctrl+1–0` / `Ctrl+Shift+1–0` hotkeys.
- **Visualizer (`Ctrl+K` / `VIS`)** — per-channel zero-crossing oscilloscopes
  (click to mute), 40-band LED spectrum analyzer (2048-point FFT, 30 Hz–18 kHz,
  falling peak caps), and mid/side stereo vectorscope with phase correlation.
  Click the deck **SCOPE** box on any screen for a mini spectrum.

### Instruments, Sound Lab & sampling

- **Instrument & layer editor (`F3`)** — up to **16 mixed layers** per
  instrument (audio samples + Synth/Drum/FX/SID/LOOM3/Studio). Full-width
  instrument bar, left **ENVELOPE** (12-point mouse-editable curves with shared automation curve-tension/freehand tools, sustain,
  loop, fade-out, auto-vibrato) and **MAP** (96-note grid) tabs (`PgUp`/`PgDn`),
  right 16-slot **LAYERS** list + adaptive inspector, and bottom **LAYER
  PREVIEW** with draggable live/paused playhead (`Space`) and a resizable seam
  above it (drag to resize, double-click to reset; saved in settings). The **Starter Kit**
  button opens a scrollable picker of 28 procedurally synthesized sounds (also
  exportable via `loomtrak-studio samplepack DIR`).
- **Sound Lab (`Ctrl+Shift+D`)** — context-aware rotary-knob designer across
  six engines (**104 built-in presets** + custom user presets via `SAVE PRESET
  [P]`):

  | Engine | Presets | Highlights |
  |---|---:|---|
  | **Synth** | 14 | Poly/lead/bass/pad procedural generator |
  | **Drum** | 14 | Kicks, snares, hats, claps, percussion |
  | **FX** | 12 | Risers, drops, sweeps, impacts |
  | **ChipTune / SID** | 24 | Clean-room MOS 6581/8580 via MIT `sidera` (ring mod/sync, PWM LFO, filter env, `Yxx`/`Zxx`) |
  | **LOOM3** | 10 | 17-parameter diode-ladder acid bass (sub osc, pre-drive, key track, glide, PW, accent/amp/filter envs) |
  | **Studio** | 30 | Dual polyBLEP oscillators, 1–5 voice unison, spread, sub/noise, multimode SVF, dual ADSRs, **2 assignable LFOs** (`RATE`/`DEPTH` knob clusters, `LNK` click-to-assign, 30 destinations, live modulation-span rings & orbiting comet) |

  Audition with piano keys (`Z-M`/`Q-U`, `Shift+Up/Down` octave); edits update
  generated layers in place (with `SAVE AS NEW` / `ADD LAYER`). All recipes
  persist non-destructively inside `.ltstudio` `INST` chunks.
- **Drag & drop + Sample Editor** — drop `.wav`/`.wave`, `.mp3` (pure-Rust
  `sori-mp3-dec`), or `.flac` (pure-Rust `claxon`) files or folders anywhere on
  the window (true interleaved stereo preserved losslessly with no frame cap;
  multi-file drops offer **SEPARATELY** or **GROUPED**). Dropping a song opens
  it (prompting for unsaved changes). The Sample child editor offers 1×–64×
  zoom, stacked stereo L/R lanes + mid/side tools (**Mono**, **Swap**, **To
  M/S**, **To L/R**, **Narrow**, **Widen**), tabbed **SAMPLE INSPECTOR**
  (`EDIT`/`LOOP-FX`/`PARAMS`/`INFO`), **Record** (CPAL mic/line-in with
  remembered device and `SLICE AFTER` default ON), **Render** (pattern, soloed
  channel, or song at 44.1 kHz stereo, 2:00 cap), and **Slice** (Transient /
  Beat Grid / Equal Parts / Manual, audition/remove slices, output as merged
  instrument, Instrument Group + optional GRID, or **Split into Layers** — one
  undo step).

### MIDI, Launchkey & Routing/Automation

- **MIDI keyboard input** — auto-detects all input ports at startup (**RESCAN**
  / `Ctrl+Shift+R` reconnects later; `--no-midi` disables). Supports audition,
  step-entry (`EDIT`), live recording (`REC`), arrival-time mapping with
  output-latency compensation + persisted **REC OFFSET**, and CC64 sustain pedal.
- **Novation Launchkey Mini** — auto-configured DAW mode with transport buttons,
  Shift+track nav, multicolor RGB LED mixer pads (mute/solo/stop/Jam/drum), and
  8 mapped knobs (Shift for Master volume & channel fader).
- **Routing & Automation (`Orders` → `ROUTE`)** — 4 tabs persisted in
  `.ltstudio` `MIXR` chunks: **CHANNELS** (Delay/Reverb sends, LP/HP filter, EQ,
  drive, sidechain **DUCK**, FX stage order), **BUSES** (shared wet-only Delay &
  Reverb), **AUTOMATION** (song-timeline Volume/Pan/Filter/PWM/HPF envelopes),
  and **MACROS** (8 macros). All 12 Master FX knobs and macros support **MIDI
  learn** (`L` arm, `U` clear), active even with the dialog closed.

### AI Assist & MCP server

- **AI Assist (`AI` button / `Ctrl+Shift+I`)** — streaming chat (up to 10 tool
  rounds) against any OpenAI-compatible endpoint (Ollama, llama.cpp, LM Studio,
  OpenAI, OpenRouter, etc.) with one-click **`SCAN LOCAL AI`**. Edits run on a
  background thread and land as one undo step; file writes always require
  explicit **`ALLOW`/`DENY`** confirmation. API keys stay owner-only in
  `ai_config` (`0600`) or `LOOMTRAK_STUDIO_AI_API_KEY` / `OPENAI_API_KEY`, and
  remote URLs require `https://`.
- **MCP server (`loomtrak-studio mcp`)** — `--live` attaches to the running GUI
  via a loopback token-authenticated bridge; `--new` / `--file PATH` run
  headless. Exposes **90 JSON-RPC tools** (or a ~28-tool Core profile including
  `analyze_masking` and `analyze_timbre`) covering inspection, `create_starter`,
  scale/roman-numeral harmony, seeded generators, atomic `write_track`,
  composition/melody critique, mixed-layer sound design, `analyze_timbre`,
  `get_agent_guide`, offline mix/spectrum/masking/clipping/stem/arrangement
  analysis, groove/humanize/batch transforms, GRID/LOOM3/SID design, sample
  editing/slicing/render-to-sample, mixer/Master FX/routing/automation/macros,
  transport, MIDI export, and WAV/stems export. See [AI & MCP
  guide](docs/AI_AND_MCP.md).

### Files, `.ltstudio` v1 format, CLI & learning

- **Import & export** — load XM, 31-sample MOD, S3M, IT (incl. 2.14/2.15
  compressed), C64 SID/PSID (with conversion **NOTES** in Song Info and `info`,
  and exact captured pitch/PWM/ADSR/waveform automation), and `.ltstudio`.
  Loading a legacy format converts it into an unsaved native project; all saves
  write **`.ltstudio` v1**
  (required chunks: `HEAD`, `PATT`, `INST` with exact UTF-8 names, exact `f32`
  mono/stereo PCM, SID patches, and Sound Lab recipes; optional chunks: `GRPS`,
  `IGRP`, `GRDS`, `CSCL`, `SCAL`, `MFX1`, `MIXR`, `MIXS`, `ENVC`). Exports: 16-bit
  stereo WAV (background thread, progress/cancel, atomic rename), stems/loops,
  and SMF type 1 MIDI (Song, Pattern, Block, Current Channel Only). **Mix
  Analysis** (`Ctrl+Shift+A` / `ANALYZE`) runs offline across 6 tabs. Built-in
  file browser supports `F9` switch-to-open, `Ctrl+L` path entry, bookmarks
  (`B`), overwrite confirmation, and editable Song Info (`I`).
- **CLI subcommands** (`loomtrak-studio <cmd>`):

  | Command | Purpose |
  |---|---|
  | `render <FILE> [-o OUT.wav]` | Render a module/project to 16-bit stereo WAV (`--rate`, `--duration`) |
  | `info <FILE>` | Print module/instrument info and S3M/IT/SID import notes |
  | `demo [OUT.ltstudio]` | Write the built-in 8-channel *Neon Circuit* demo |
  | `samplepack [DIR]` | Export the 28-sound Starter Kit WAVs + `starter.ltstudio` |
  | `loop-export <FILE> -o DIR` | Export tail-wrapped loop WAV, optional intro/stems + manifest JSON |
  | `variations <PRESET> -o DIR` | Export seeded Sound Lab WAV variations + manifest JSON |
  | `mcp [--live \| --file \| --new]` | Run stdio MCP server (`--profile core\|full`) |
  | `help` / `version` | Print usage or version |

  *(Documentation screenshots are captured by launching the GUI with `--screen` /
  `--dialog` / `--mute-audio` / `--no-midi` under `xvfb-run` + ImageMagick
  `import`; see [Building & CLI](docs/BUILDING_AND_CLI.md#refreshing-documentation-screenshots).)*
- **Built-in demo & docs** — 8-channel procedural *Neon Circuit* demo, 10-lesson
  in-app tutorial, [User Guide](docs/USER_GUIDE.md), this README, and
  [Reference](docs/REFERENCE.md).

---

## Screenshots

| | |
|---|---|
| ![Pattern editor](assets/screenshots/pattern.png) | ![Song Arranger](assets/screenshots/arranger.png) |
| Pattern editor with groups, clickable `L3`/`GR` badges, continuous follow, channel scrollbar and VU meters | Song Arranger: per-channel pattern lane matrix |
| ![Export Studio](assets/screenshots/export-studio.png) | ![Visualizer Lab](assets/screenshots/visualizer.png) |
| **Export Studio** — DAW & game-engine presets, loop/stem options, live option summary and pre-flight QA | **Visualizer Lab** — 3D Terrain, Radial 3D, Cyber City & Classic modes with XY vectorscope |
| ![FX Assist](assets/screenshots/fx-assist.png) | ![Live Jam](assets/screenshots/jam.png) |
| FX Assist: effect picker, sliders, chips and presets | Live Jam clip launcher with scale lock |
| ![Instrument editor](assets/screenshots/instrument.png) | ![Sample editor](assets/screenshots/sample.png) |
| Instrument editor: instrument bar, envelope/map tabs, 16-layer rack and adaptive inspector | Sample editor: zoomable waveform, loop/stereo tools, Record/Render, Trim/Slice |
| ![GRID editor](assets/screenshots/grid-editor.png) | ![Guided tutorial](assets/screenshots/tutorial.png) |
| GRID editor: steps, `PLAY` page toggle, velocity, Euclidean fill & FX | LoomTrak Studio Academy interactive tutorial |
| ![Sound Lab](assets/screenshots/soundlab.png) | ![Contextual help](assets/screenshots/context-help.png) |
| Sound Lab: inspect, preview and create Synth, Drum, FX, SID & Loom3 sounds | Contextual F1 help: clickable map/legend pins, detail pages and shortcuts |
| ![Manual / key reference](assets/screenshots/help.png) | ![Orders and song settings](assets/screenshots/orders.png) |
| In-overlay MANUAL: complete key reference (opened via `? F1` → `MANUAL`) | Orders, song settings, dual engine and export |
| ![Audio Monitor & Limiter](assets/screenshots/audio-monitor.png) | ![Song Info](assets/screenshots/song-info.png) |
| Audio Monitor & Limiter: DSP load, held peak, limiter ceiling and counters | Song Info: format, engine, counts and estimated length |
| ![Songs in Folder](assets/screenshots/song-list.png) | ![Import Notes](assets/screenshots/import-notes.png) |
| Song/folder dialog: open, import SID, new, save, save as, project, export + folder picker | Import Notes: S3M/IT/SID conversion notes opened from Song Info |
| ![Lane Source picker](assets/screenshots/lane-picker.png) | ![Welcome dialog](assets/screenshots/welcome.png) |
| Song Arranger lane source picker | Welcome dialog: recent projects, 4 starter templates, demos & update checker |
| ![Master FX Rack](assets/screenshots/master-fx.png) | ![AI Assist](assets/screenshots/ai-assist.png) |
| **Master FX Rack** — rotary-knob Drive/Crush, Ping-Pong Delay & Stereo Reverb (6 presets, `MFX1`) | **AI Assist** — built-in assistant panel with local LLM discovery |
| ![Routing & automation](assets/screenshots/routing.png) | ![Mix Analysis report](assets/screenshots/mix-analysis.png) |
| **Routing & Automation** — channel sends, low-pass filter, sidechain ducking, shared send buses, song-row envelopes and 8 macros (`MIXR`) | **Mix Analysis** — loudness, spectrum, masking, clipping, stems & arrangement feedback |

**14 built-in colour themes** — Classic VGA, Green Phosphor, Amber Phosphor,
Cobalt, Royal Blue, Graphite Orange, Steel Teal, Lagoon, High Contrast, Paper
Light, Warm Concrete, **Studio Slate** (default), Midnight Pulse and Nordic
Mist:

![LoomTrak Studio colour theme presets](assets/screenshots/themes.png)

More screens are in [`assets/screenshots/`](assets/screenshots) (file dialogs
and more).

---

## Community builds

LoomTrak Studio is MIT-licensed and welcomes forks and ports. One community fork by
[ShAIWhisperer](https://github.com/ShAIWhisperer/loomtrak) takes it in a
different direction while upstream LoomTrak Studio stays a deliberately simple
desktop tracker:

- **WebAssembly browser player** — try LoomTrak Studio in your browser at
  [shaiwhisperer.github.io/loomtrak/play/](https://shaiwhisperer.github.io/loomtrak/play/)
- **CRT display mode** — scanlines, curvature, glow and phosphor trails
- **Master FX rack and chip synth instruments** — experimental branches in the fork

The fork's **Visualizer**, **S3M/IT import loaders** and the five **GRID
default drum kits / procedural drum synthesis** were adapted into upstream
LoomTrak Studio with credit (see [Community credits](#license-terms-and-third-party-software)).

---

## Documentation

| Document | What it covers |
|---|---|
| [Documentation website](https://franticnick.github.io/loomtrak-studio/) | Searchable GitHub Pages site built with MkDocs Material: home, User Guide, MIDI & Launchkey, Reference, Help & Tutorial, Building & CLI, Project & License. |
| [Quick start](#quick-start) | Install prerequisites, build in two commands, first 60 seconds in the app. |
| [User Guide](docs/USER_GUIDE.md) | Friendly walkthrough from first launch to arranging, jamming and exporting, with workflow recipes and a key-reference table. |
| [MIDI & Launchkey Mini MK3](docs/MIDI_AND_LAUNCHKEY.md) | Exhaustive MIDI keyboard + Launchkey integration guide: every message, preview/step/live-record rule, sustain, pads, LED colors, knobs, Shift modifiers and troubleshooting. |
| [AI & MCP](docs/AI_AND_MCP.md) | In-app **AI Assist** (`AI` / `Ctrl+Shift+I`), the 90-tool **MCP server** (live GUI and headless), `create_starter` song templates, scale/roman harmony helpers (`get_scale`, `write_progression`), deterministic melody/bass/arp/chord/motif generators, atomic `write_track` with degrees/roman chords/lengths/auto-OFF, `analyze_composition`/`critique_melody` feedback, mixed-layer sound design (`add_layer`/`edit_layer`/`apply_motion_recipe`/`analyze_timbre`), role-tagged presets, drum/SID kit `create_sid_kit`/`create_grid_from_sid_presets` and `get_grid`/`generate_drums`, deterministic mix/masking/stem/arrangement analysis, groove/arrangement/batch transforms, MIDI export, routing/automation tools, the startup Welcome dialog and the update checker. |
| [Reference](docs/REFERENCE.md) | Complete controls, 40 effects (38 XM + SID automation), MOD support/export details, CLI options, test coverage and scope/known differences. |
| [Help & Tutorial](docs/HELP_AND_TUTORIAL.md) | How `F1` / dialog `?` contextual help works, the in-overlay `MANUAL` reference view, and all 10 LoomTrak Studio Academy lessons. |
| [Building & CLI](docs/BUILDING_AND_CLI.md) | Platform requirements, build/run, GUI options, every CLI command, testing, release packaging and docs-site publishing. |
| [Project & License](docs/PROJECT_AND_LICENSE.md) | MIT license, Terms of Use, dependency inventory, credits and contributing links. |
| **In-app help & tutorial** | Press **`F1`** (or click **`?`** in any dialog) for the visual contextual overlay — click pins or guide rows for deeper detail pages, or **`MANUAL`** for the full key reference; **`Ctrl+T`** for the 10-lesson **LoomTrak Studio Academy**. |
| [Terms of Use](TERMS_OF_USE.md) | No-warranty / limitation-of-liability terms and user responsibilities. |
| [Third-party notices](THIRD_PARTY.md) | Full dependency inventory (all 169 lockfile packages + the 46 in the Linux build), licenses, system libraries and references. |
| [License texts](THIRD_PARTY_LICENSES.md) | Verbatim license/notice files from the pinned third-party crates. |

> **Documentation website:** [franticnick.github.io/loomtrak-studio](https://franticnick.github.io/loomtrak-studio/)
> is built with MkDocs Material from the Markdown sources in `docs/` and deployed
> by `.github/workflows/docs.yml`. For first-time publishing, open
> **Settings → Pages → Build and deployment** and set **Source** to
> **GitHub Actions**, then push to `main` or run **Actions → Docs → Run workflow**.
> Local preview: `pip install -r docs/requirements.txt && mkdocs serve`.

---

## Building from source

### Requirements

- **Rust 1.95+** with Cargo (`edition = "2021"`), built with stable Rust
  during development.
- **Linux:** a C compiler, `pkg-config`, ALSA development files
  (`libasound2-dev` on Debian/Ubuntu, `alsa-lib-devel` on Fedora/Arch
  `alsa-lib`) and a working X11 or Wayland session. `cpal` uses ALSA for audio output and capture;
  `eframe`/`winit` loads X11/Wayland and OpenGL libraries dynamically at runtime.
- **Raspberry Pi / ARM64:** 64-bit Raspberry Pi OS (Pi 4/5 recommended) works
  with the same prerequisites; install Rust via `rustup` (the distro package may
  be older than MSRV 1.95). ARM64 defaults to `--scale 1`;
  pass `--scale 2` for FullHD or `--scale 3` for 4K. Release packages include `linux-aarch64` `.deb`
  and `.tar.gz`.
- **macOS / Windows:** CPAL and `eframe` support both platforms, but this project
  has only been built and tested on Linux so far. On Windows the icon is
  provided as [`assets/icons/loomtrak.ico`](assets/icons/loomtrak.ico) for
  packaging into an `.exe` resource.

### Build commands

```bash
cargo build --release          # optimized binary at target/release/loomtrak-studio
cargo run --release            # build and launch immediately
cargo test                     # 588 tests: 459 unit + 129 UI integration
```

Release builds use thin LTO, one codegen unit, symbol stripping and
unwind panic handling so isolated worker panics never abort the app (`Cargo.toml`).

### Application icon and desktop launcher

The icon is a 32×32 pixel-art tile (plus a hand-tuned 16×16 version) defined as
text grids in [`assets/icons/`](assets/icons): a cyan beveled **L**, a yellow
waveform, a magenta playhead and three pattern-note cells. The same grids are
decoded at runtime for the window icon and rendered into
`loomtrak-{16,32,48,64,128,256,512}.png`, `loomtrak.svg`, and a multi-resolution
Windows `loomtrak.ico`.

- **X11:** LoomTrak Studio sets `_NET_WM_ICON` automatically from both embedded sizes.
- **Wayland:** clients cannot set a runtime icon, so compositors use the
  installed `.desktop` entry and icon theme; LoomTrak Studio sets its Wayland app_id to
  `loomtrak-studio` to match.

To add LoomTrak Studio to your application menu, dock and file associations:

```bash
install -Dm755 target/release/loomtrak-studio ~/.local/bin/loomtrak-studio
install -Dm644 assets/loomtrak-studio.desktop ~/.local/share/applications/loomtrak-studio.desktop
for s in 16 32 48 64 128 256 512; do
  install -Dm644 "assets/icons/loomtrak-$s.png" \
    "$HOME/.local/share/icons/hicolor/${s}x${s}/apps/loomtrak-studio.png"
done
install -Dm644 assets/icons/loomtrak.svg ~/.local/share/icons/hicolor/scalable/apps/loomtrak-studio.svg
```

Packagers can copy the same files from `assets/` (`loomtrak.ico` for Windows);
PNG/ICO/SVG files are generated from the canonical `.txt` grids.

---

## Command line

```text
loomtrak-studio [OPTIONS] [FILE.xm|FILE.mod|FILE.s3m|FILE.it|FILE.sid|FILE.ltstudio]
                                             Open the tracker GUI (optionally with a module/project)
loomtrak-studio render <FILE> [-o OUT.wav] [--rate HZ] [--duration SECS]
                                             Render a module to 16-bit stereo WAV
loomtrak-studio info <FILE>                  Print module, pattern and instrument details
                                             (plus S3M/IT/SID import notes)
loomtrak-studio demo [OUT.ltstudio]          Write the built-in "Neon Circuit" as .ltstudio
loomtrak-studio samplepack [DIR]             Export Starter Kit WAV samples + starter.ltstudio
loomtrak-studio loop-export <FILE> -o DIR [OPTS]
                                             Export seamless loop WAV, intro/stems & JSON manifest
loomtrak-studio variations <PRESET> -o DIR [OPTS]
                                             Export seeded Sound Lab WAV variations & JSON manifest
loomtrak-studio mcp [--live | --file PATH | --new] [--profile core|full | --compact]
                                             Run stdio MCP server (live GUI or headless)
loomtrak-studio help | --help                Show help
loomtrak-studio version | --version          Show version
```

GUI options:

```text
--screen NAME            pattern | instrument | sample | orders | arranger | grid | jam | export | help | tutorial | vis
--dialog NAME            open | save | project | export | import | message | confirm | prompt | fxassist | tools | soundlab | lanepicker | info | songlist | audio | audiodevices | record | render | slice | sidkit | midi | analysis | masterfx | route | buses | automation | macros | notes | help | welcome | ai | aisettings
--theme NAME             studio-slate (default) | classic-vga | green-phosphor | amber-phosphor |
                         cobalt | royal-blue | graphite-orange | steel-teal | lagoon | high-contrast |
                         paper-light | warm-concrete | midnight-pulse | nordic-mist
--mute-audio             Do not open an audio device
--no-midi                Do not connect MIDI input ports
--scale 1|2|3            Initial window scale factor (default 2; default 1 on macOS and Linux ARM64; freely resizable)
```

Quick examples (run from the repository root):

```bash
# Write the built-in demo project and render it to WAV
./target/release/loomtrak-studio demo demo.ltstudio
./target/release/loomtrak-studio render demo.ltstudio -o demo.wav --rate 48000 --duration 60

# Inspect a module
./target/release/loomtrak-studio info assets/demo.xm

# Export a seamless loop pack with group stems and Godot helpers
./target/release/loomtrak-studio loop-export demos/midnight_acid.ltstudio -o exports --profile godot --by-group --split-intro --engine-helpers

# Export 5 seeded Sound Lab WAV variations
./target/release/loomtrak-studio variations kick -o exports --count 5 --seed 42

# Expose the running GUI (or a headless song) to an MCP client
./target/release/loomtrak-studio mcp --live
./target/release/loomtrak-studio mcp --file demos/midnight_acid.ltstudio

# Compatibility check with ffmpeg/libopenmpt (external tool, not bundled)
ffmpeg -i assets/demo.xm -f null -
```

WAV export stops when playback would leave the last song order; for modules
that loop forever via `Bxx` jumps it stops at `--duration` (default 600 s) with
a 5 ms fade. GUI WAV export (`F11`, *Orders → Exp WAV*, or the file browser
Export button) runs in the background with a progress dialog and safe Cancel,
streams to a temporary file and renames it into place on success. See the
[Reference](docs/REFERENCE.md#command-line) for full option details.

---

## Project layout

```text
src/
  model/         Module, Pattern, Cell, Instrument, Sample, Envelope, AcidPatch, mixer state, XM effect IDs
                 (mod.rs + cell.rs, scale.rs, sample.rs, patch.rs, instrument.rs, mixer.rs, module.rs, tests.rs)
  xm.rs          XM 1.04 parser (packed patterns, envelopes, 8/16-bit delta samples)
  modfile.rs     ProTracker-style 31-sample MOD loader
  s3m.rs         Scream Tracker 3 S3M loader + S3M/IT effect conversion shared with it.rs
  it.rs          Impulse Tracker IT loader (instruments, envelopes, IT2.14/2.15 decompression)
  project.rs     Native .ltstudio v1 container (HEAD/PATT/INST + metadata chunks, exact f32 stereo PCM, atomic writes)
  wav.rs         RIFF/WAVE reader (PCM 8/16/24/32, float32, mono/stereo kept interleaved), 16-bit writer and streaming writer
  audiofile.rs   Audio import loader: WAV + MP3 (`sori-mp3-dec`) + FLAC (`claxon`) to mono or interleaved stereo samples
  wavexport.rs   Background WAV song export thread with progress, cancellation and safe rename
  engine/        FT2-style tick replayer, wait-free triple-buffer telemetry, O(1) lookahead limiter,
                 cubic mixer, Jam mode (mod.rs, effects.rs, mixer.rs, tables.rs, limiter.rs, vis.rs, telemetry.rs)
  midi.rs        Channel-aware MIDI parsing, port classification, Launchkey DAW setup, CC64 sustain
  demo.rs        Procedural samples and the built-in "Neon Circuit" demo module
  drumsynth.rs   Procedural drum-voice synthesis and five default kits (adapted from ShAIWhisperer's fork, MIT)
  grid/          GRID domain model: setup, channels, steps/velocity/notes, rhythm transforms, generators
                 (mod.rs + kit.rs, steps.rs, area.rs, acid.rs, tests.rs)
  starter.rs     Procedural 28-instrument Starter Kit bank (drums, bass, leads, pads/keys, FX)
  synth/         Offline Sound Lab synthesizer & data-table presets (mod.rs, presets.rs)
  sid.rs         Live ChipTune/SID voice model, sidera wrapper, multisample/MOD baking
  sidfile.rs     PSID/RSID parser, compact 6502 player emulator and SID-to-pattern import
  audio.rs       CPAL real-time output stream (all CPAL sample formats, device picker, stream recovery)
  recorder.rs    CPAL audio input capture (device picker, live peaks, mono/stereo take buffer)
  resample.rs    Offline pattern/channel/song bounce into a stereo Sample
  sample_edit.rs Pure silence-trimming and transient-detection helpers
  mix_analysis/  Deterministic offline mix/spectrum/masking/clipping/stem/arrangement analysis + feedback
                 (mod.rs + dsp.rs, feedback.rs, report.rs, tests.rs)
  mix_state.rs   Per-song mixer/limiter state (`MIXS`) synced with the engine
  routing.rs     Per-channel sends/filter/sidechain, send buses, automation lanes, macros and MIDI learn (`MIXR`)
  midi_export.rs Deterministic Standard MIDI File (SMF type 1) writer
  agent_api/     AgentSession dispatch/undo/parsers and tests (mod.rs, tests.rs)
    tools/       Music-semantic tool handlers grouped by domain (write_track, harmonic/seed generators,
                 layers/timbre, mix analysis, kits, exports): arrangement, compose, compose_analysis,
                 ext, gen_common, generators, guide, inspect, instruments, layers, motif, music,
                 routing, sampling, song, theory
    schemas/     MCP/AI JSON schemas (90 tools: mod.rs + core.rs, ext.rs, inspect.rs, music.rs)
  music_theory.rs Scales, chords, roman numerals and harmony helpers; timbre.rs isolated timbre analysis
  preset_store.rs Per-user Sound Lab custom preset storage (`presets`)
  ai_assist.rs   OpenAI-compatible AI Assist client, tool loop and file-write safeguards
  mcp.rs / mcp_bridge.rs  Stdio MCP server and loopback-token live GUI bridge
  error.rs       Error type
  ui/
    fb.rs          Shared colour palette constants and 8x8 glyph helpers
  ui_gpu/          Native eframe/egui GPU UI screens, dialogs and Visualizer Lab
    tutorial.rs    LoomTrak Studio Academy guided-tour lessons and target links
    context_help.rs Contextual F1 / ? help topics, annotated maps and overlay renderer
    fx_assist.rs   Effect catalog, semantic parameter fields, presets and modal geometry
    pattern_tools.rs Pattern Tools definitions (fill/reverse/fade/echo/humanize/groove) and dialog state
    sound_lab.rs   Sound Lab preset/parameter dialog state
    theme.rs       Built-in colour theme presets and palette-remap LUT
    visualizer.rs  VIS screen: channel scopes, FFT spectrum and stereo vectorscope
    icon.rs        Embedded 16px/32px icon grids and X11 _NET_WM_ICON buffer
    layout.rs      Shared pixel geometry, envelope/waveform mapping, Jam grid constants
    app.rs         App state/impl (shared services + cross-screen state), module wiring, import-note wrapping;
                   types.rs owns Action/Dialog/state enums
    app/           Focused App operations: screens/ (pattern, grid, instrument, sample, arranger, jam, orders,
                   help — each owns that screen's state struct and action handler), actions/ (navigation,
                   transport, scale, groups, audio, dialogs — app-wide routing), editing.rs, files.rs,
                   samples.rs, playback.rs, arranger.rs, groups.rs, instrument_groups.rs, layers.rs,
                   sample_view.rs, slice.rs, grid_ops/ (mod.rs, setup.rs, palette.rs, editing.rs, area.rs,
                   acid.rs), fx_assist_ops.rs, master_fx_ops.rs, mixer_ops.rs, pattern_tools_ops.rs,
                   analysis_ops.rs, record_render.rs, routing_ops.rs, scale_editor.rs, sound_lab_ops.rs,
                   welcome.rs, ai_assist_ops.rs, undo.rs — modal/feature handlers live in their feature modules
    input/         Keyboard/mouse state machine, keyjazz, selection/drag, Jam keys, dialogs
                   (mod.rs, mouse.rs + mouse/{dialogs,mixer,scroll}.rs,
                    global_keys.rs + global_keys/{menus,shortcuts}.rs, dialog_keys.rs,
                    pattern_keys.rs, screen_keys.rs, instrument_mouse.rs, pattern_mouse.rs,
                    grid_mouse.rs, midi_preview.rs); modifiers.rs handles X11 physical key state
    context_help/  Contextual F1 help topics (mod + topics/{editors,screens,panels,audio,overlays}.rs)
    render/        Screen drawing and hotspots: mod.rs, top.rs, pattern/ (mod + header/rows/controls),
                   instrument/ (mod + top/left/layers/inspector), sidebar.rs + sidebar/, sample.rs,
                   orders.rs, arranger.rs, grid.rs, jam.rs, help.rs, dialogs/{mod,info,analysis,
                   record_render,routing,sound_lab,grid_acid_preset,grid_select,slice,fx_assist_modal,file_browser,basic,...}.rs
    mod.rs         Argument parsing, headless screenshots, lock-free render shadow, `eframe`/`egui` GPU launch
tests/
  ui_tests/      126 UI integration tests (91 workflow + 33 GPU/headless + 2 LFO) split by domain (pattern, grid, instrument, sound_lab, sample, audio_io, midi, playback, files, arranger_groups, mixer_routing, ui_shell, ai, undo) for editing, mouse block selection/header track select/edge auto-scroll, clipboard scopes, pattern tools (incl. Humanize/Groove), MIDI export scopes/file flow, Mix Analysis report tabs/feedback, Routing modal (channels/buses/automation/macros), per-song mixer/limiter project persistence and Master FX MIDI learn, chords and chord-type drop-up menu, Starter Kit, F3 mixed audio/Synth/Drum/FX/SID layers with New type/Record chooser and double-click layer editors, Sample child editor (stereo mid/side tools, auto-trim, transient slicing), Slice dialog audition, selected-slice removal and split-into-layers destination, scrubbable preview playhead with Space play/pause, in-app audio record and render-to-sample dialogs/bounces, Sound Lab context-aware edit flows, recipe `.ltstudio` persistence, read-only audio view, live playback/presets/project persistence, type-filtered scrollable preset browser with click-to-preview matching the right panel height, playback continuity across tab switches, sample-map paint/MAP ALL, Space play/Ctrl+Space EDIT keybindings, pattern-block selection frame/Loop? checkbox/F5 loop-preview with channel filtering, row-number whole-line selection previewing all channels, selection preview, pattern cell click audition with FX and stopped/paused gating, instrument/sample workflow actions, drag/drop WAV/MP3/FLAC audio import with embedded .ltstudio persistence, multi-file drop grouped/separately prompt, audio import-browser decoding and multi-select/grouped instrument import, envelope graph click/drag, curved segment bending/reset and freehand curve fitting, sample-list and sidebar instrument click preview, sidebar instrument +/- add/remove, Shift range + Ctrl cherry-pick multi-select and Del multi-delete, Launchkey mapping/LEDs, edit/record modes, live recording, global undo/redo history and labels, MIDI rescan/pattern WAV actions, transport, mixer volume/master controls, audio monitor/clipping counters/limiter settings, transparent lookahead limiter and smooth full-width play-row tint/follow scroll, alternating channel-lane shading and beat-row background bands, contextual F1/dialog help including clicked-tab targeting, clickable map/legend detail pages, keyboard drill-down/back and dialog TAB HELP origin switching, dialogs, file I/O, Arranger, GRID multi-instrument non-destructive setup/record+slice-to-GRID cards and intent/target-start attach/steps/pages/column extend-detach/instrument picker/default drum kits/CHIPTUNE SID kits/custom SID kit picker/SID palette preview stop/active-grid preview loop/beat Shift-drag selection/copy-cut-paste/click-to-paste/page clipping/velocity levels/note entry/root-note latch/generator dialog/rhythm transforms/duplicate page/sound palette popup hover-preview/OFF tile and drag-undo/note-scale picker with OFF, scale snapping and scale dropdowns/FX badges and FX Assist Apply Next/non-destructive FX preview AUTO-TEST-Space/double-click clear/column-edit state reset, Jam, visualizer scopes/spectrum/deck toggle, S3M/IT/SID import open/save flow, import notes dialog, folder prev/next navigation and song list picker, order double-click jumps, colour theme presets/cycle/top-bar button/remap, channel and instrument group create/select/collapse/rename/double-click-rename/remove/undo and project persistence, golden-pixel and deterministic-audio regression smoke checks, rendering
docs/
  index.md                GitHub Pages home page (MkDocs Material)
  USER_GUIDE.md           Friendly walkthrough, workflow recipes and key reference
  MIDI_AND_LAUNCHKEY.md   Complete MIDI keyboard + Novation Launchkey Mini MK3 guide
  REFERENCE.md            Complete controls, effects, MOD format/export, CLI, testing and scope
  HELP_AND_TUTORIAL.md    F1 / ? contextual help, in-overlay MANUAL and LoomTrak Studio Academy lessons
  BUILDING_AND_CLI.md     Install, build, GUI/CLI options, testing, docs build, release packaging
  PROJECT_AND_LICENSE.md  MIT license, terms, dependency notices, credits and contributing
  requirements.txt        Pinned MkDocs / Material versions for the docs site
  stylesheets/extra.css   Retro VGA documentation theme overrides
  assets/brand/           Logo/favicon copies used by MkDocs theme
mkdocs.yml        GitHub Pages documentation site configuration
assets/
  demo.xm        Legacy XM sample of the built-in demo (`loomtrak-studio demo` now writes `.ltstudio`)
  loomtrak-studio.desktop
  icons/         Pixel grids, PNG sizes, SVG, Windows ICO
  screenshots/   UI screenshots used in the docs
tools/
  mkdocs_hooks.py                  Copies repo assets/screenshots into the built docs site
  update-third-party-licenses.py   Regenerates THIRD_PARTY.md and THIRD_PARTY_LICENSES.md
packaging/
  arch/PKGBUILD          Arch Linux package recipe
  windows/loomtrak-studio.iss   Inno Setup installer script (Windows x64)
.github/workflows/
  ci.yml                 Push/PR test suite (`cargo test --locked`) on Linux, macOS and Windows
  release.yml            Tag-triggered Linux x64 + ARM64 (.deb/tar.gz), AppImage, Arch, macOS and Windows builds
  docs.yml               Builds and deploys the MkDocs Material docs site to GitHub Pages on main
```

---

## Testing

```bash
cargo test          # 588 tests: 459 library unit tests + 129 UI integration tests
cargo test --release
cargo build --release
```

The suite covers XM/MOD/S3M/IT/SID/WAV parsing and native project round-trips, WAV/MP3/FLAC audio decoding (generated fixtures, ID3-tagged FLAC, corrupt-file rejection), S3M/IT/SID import (synthetic S3M and IT fixtures plus PSID 6502 player capture, waveform/filter mapping, live engine rendering and native project persistence;
modules, IT2.14/2.15 decompression known-answer vectors and compressor round
trips, truncated/corrupt-file robustness), pattern loops/delays/
breaks/jumps, envelope and panning/volume behavior, ping-pong playback, pattern
editing and block operations, playback follow, dual-engine toggle, FX Assist
mapping and UI flow including GRID context and non-destructive draft preview,
GRID sound palette/painting, note/scale picker with OFF, scale persistence and
scale dropdowns, Pattern chord-type drop-up menu, double-click clear and column-edit safety, instrument/sample
editing, external audio drag/drop, multi-file drop grouped/separately prompt, import-browser multi-select and grouped instrument imports with `.ltstudio` embedding, Live Jam (including its scale dropdown),
Arranger lanes and `.ltstudio` projects, pause/resume, Song Info, guided tutorial, contextual help
topics/maps/dialog `?` navigation with clicked-tab targeting, clickable
pin/legend detail pages, keyboard drill-down/back and dialog TAB HELP origin
switching, visualizer FFT/scopes/spectrum, colour
theme presets/parsing/cycle/top-bar dropdown/palette remap, channel group
create/collapse/rename/ungroup/project persistence, folder prev/next
navigation, interactive
scrollbars, background WAV export progress/cancel, aspect-fit mouse mapping for
resized windows, every screen/dialog render, and application-icon decoding.

Detailed compatibility cross-checks performed during development (libopenmpt /
ffmpeg decode checks, ProTracker MOD comparisons against libxmp test modules,
and live X11 GUI verification) are recorded in
[`docs/REFERENCE.md`](docs/REFERENCE.md#testing-and-verification).

If you change dependencies, regenerate the third-party notices (requires Python
3 with the crate sources extracted by Cargo):

```bash
python3 tools/update-third-party-licenses.py
```

---

## Compatibility and scope

LoomTrak Studio is a from-scratch tracker, not a cycle-exact reproduction of the 1990s
binaries. It loads and saves XM, loads/exports classic 31-sample ProTracker
MODs, opens S3M and IT modules by converting them to the XM engine (Adlib/OPL
instruments, IT new-note actions, filters and pitch envelopes are not
supported), imports C64 PSID files by emulating their 6502 player and
translating captured SID voices into patterns (RSID files that need C64 ROMs
are not supported), and stores native `.ltstudio` projects with arranger-lane
data. It does
not implement 15-sample Soundtracker MODs, Startrekker FLT8 split patterns,
ADPCM/OXM compressed XM samples, or XI instruments. Stereo samples are kept
losslessly in `.ltstudio` v1 as exact `f32` PCM. Legacy XM/MOD export writers
were removed in 1.0.2; XM and MOD remain import/playback formats. See
[Scope and known differences](docs/REFERENCE.md#scope-and-known-differences-from-the-original-trackers)
for the full list of limits and design choices.

---

## Contributing

Issues, bug reports and pull requests are welcome on
[GitHub](https://github.com/franticnick/loomtrak-studio). Before submitting a change:

1. Keep the retro, dependency-light design; avoid new heavyweight or copyleft
   dependencies. All Rust dependencies must remain permissively licensed
   (MIT/Apache-2.0-compatible); run `python3 tools/update-third-party-licenses.py`
   if dependencies change.
2. Run `cargo fmt --check`, `cargo test` and `cargo build --release`.
3. Update docs/screenshots when behavior or controls change.
4. By contributing, you agree your contribution is licensed under the
   project's MIT License.

---

## License, terms and third-party software

- **License:** LoomTrak Studio is released under the **MIT License** — see
  [`LICENSE`](LICENSE). `Cargo.toml` declares `license = "MIT"`.
- **Terms of Use:** see [`TERMS_OF_USE.md`](TERMS_OF_USE.md). LoomTrak Studio is
  provided **“as is”, without warranties of any kind**; you use it at your own
  risk and are responsible for backing up your work, safe listening volume,
  and having the rights to any music/samples you load or distribute. To the
  fullest extent permitted by law, the authors, contributors and distributors
  are **not liable for any loss, damage or other liability** connected with
  the software.
- **Third-party software:** direct dependencies are `ab_glyph` (Apache-2.0),
  `claxon` (Apache-2.0), `cpal` (Apache-2.0), `eframe` (MIT OR Apache-2.0),
  `egui` (MIT OR Apache-2.0), `libc` (MIT OR Apache-2.0), `midir` (MIT),
  `sori-mp3-dec` (MIT OR Apache-2.0) and `sidera` (MIT, clean-room MOS
  6581/8580 SID core), plus the bundled **`ProFont Bold`** monospace font
  (`assets/fonts/ProFont-Bold.ttf`, Copyright (c) 2014 Carl Osterwald,
  Stephen C. Gilardi, Andrew Welch, MIT). All dependencies use permissive
  licenses; `eframe`'s `default_fonts` feature also embeds the
  `epaint_default_fonts` UI fonts (Hack, Ubuntu-Light, NotoEmoji,
  emoji-icon-font), covered by the MIT, SIL OFL 1.1 and Ubuntu Font License
  1.0 notices reproduced in the notices file. See [`THIRD_PARTY.md`](THIRD_PARTY.md)
  for the full inventory, system-library notes and behavioral references, and
  [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md) for verbatim license and
  notice texts. Re-run `python3 tools/update-third-party-licenses.py` after
  dependency changes. No GPL/LGPL/AGPL code is required or copied by this
  repository's build.
- **Community credits:** the **Visualizer** (VIS tab: channel scopes, 40-band
  FFT spectrum, stereo vectorscope and deck SCOPE toggle), the **S3M/IT import
  loaders**, and the **GRID default drum kits / procedural drum synthesis**
  (`src/drumsynth.rs`: BOOM, PUNCH, LO-FI, ELECTRO, CRUNCH) were adapted from
  [ShAIWhisperer's LoomTrak fork](https://github.com/ShAIWhisperer/loomtrak)
  (MIT) — thank you!
- **Name & independence:** LoomTrak Studio is an independent project and is not
  affiliated with or endorsed by the authors or rights holders of FastTracker
  II or ProTracker. “FastTracker”, “FastTracker II” and “ProTracker” are used
  only to describe file-format and workflow compatibility. The name “LoomTrak Studio”
  was chosen after checking web/trademark searches, package registries and
  domain/DNS availability.

<p align="center"><sub>Built with Rust · native .ltstudio · modern music tracker studio with legacy support</sub></p>
