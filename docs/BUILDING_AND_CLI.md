---
title: Building, CLI & Publishing
description: Build LoomTrak Studio from source, use every GUI and CLI option, run tests, and build the documentation site.
---

# Building, CLI & Publishing

This page covers installing LoomTrak Studio, building from source, every command-line
option, headless screenshots, testing and building this documentation site.

---

## Quick start

### Requirements

- **Rust 1.85 or newer** (edition 2021, MSRV 1.85). Install via
  [rustup](https://rustup.rs/).
- **Linux build tools and ALSA headers** (for audio output and input), plus `pkg-config`:

    === "Debian / Ubuntu"
        ```bash
        sudo apt-get install -y build-essential pkg-config libasound2-dev
        ```

    === "Fedora"
        ```bash
        sudo dnf install -y gcc pkgconf-pkg-config alsa-lib-devel
        ```

    === "Arch Linux"
        ```bash
        sudo pacman -S --needed base-devel pkgconf alsa-lib
        ```

- A working **X11 or Wayland** desktop session for the window. `eframe`/`winit`
  loads X11/Wayland and OpenGL (`glow`) libraries dynamically at runtime.
- **macOS and Windows** are supported by the upstream `cpal`/`eframe` crates,
  but LoomTrak Studio is currently built and tested primarily on Linux.

### Prebuilt packages

Download the latest release from
**[GitHub Releases](https://github.com/franticnick/loomtrak-studio/releases)**:

| Platform | Packages |
|---|---|
| Linux x64 | `.deb`, `AppImage`, portable `.tar.gz` |
| Linux ARM64 / Raspberry Pi | `.deb`, portable `.tar.gz` (`linux-aarch64`; 64-bit Raspberry Pi OS, Pi 4/5 recommended) |
| Arch Linux x64 | `.pkg.tar.zst` (`sudo pacman -U ...`) |
| macOS | universal `.dmg` / app `.zip` (Intel + Apple Silicon) |
| Windows x64 | Inno Setup installer `.exe`, portable `.zip` |

### Build from source

```bash
git clone https://github.com/franticnick/loomtrak-studio.git
cd loomtrak-studio
cargo build --release
./target/release/loomtrak-studio
```

On Windows the binary is `target\release\loomtrak-studio.exe`. Open a module directly:

```bash
./target/release/loomtrak-studio song.xm
./target/release/loomtrak-studio song.mod
./target/release/loomtrak-studio project.ltstudio
```

Release builds use thin LTO, one codegen unit, symbol stripping and
unwind panic handling so isolated worker panics never abort the app (`Cargo.toml`).

The app opens with the built-in procedurally synthesized demo **“Neon
Circuit”**, stopped and ready to play. If no audio output device is available,
playback, VU meters and scopes continue in a silent clock-driven mode.

!!! tip "First launch"
    Press **`F5`** to play, **`Ctrl+T`** for the interactive tour, and **`F1`**
    (or **`?`** in any dialog) for contextual visual help. See the
    [User Guide](USER_GUIDE.md) for the full workflow.

---

## GUI options

```text
loomtrak-studio [OPTIONS] [FILE.xm|FILE.mod|FILE.s3m|FILE.it|FILE.sid|FILE.ltstudio]
```

| Option | Description |
|---|---|
| `--screen NAME` | Initial editor screen: `pattern`, `instrument`, `sample`, `orders`, `arranger`, `grid`, `jam`, `export`, `help`, `tutorial`, `vis` |
| `--dialog NAME` | Open a dialog immediately: `open`, `save`, `project`, `export`, `import`, `message`, `confirm`, `prompt`, `fxassist`, `tools`, `soundlab`, `lanepicker`, `info`, `songlist`, `audio` (alias `monitor`), `audiodevices`, `record`, `render`, `slice`, `sidkit` (alias `sid-kit`), `midi`, `analysis`, `masterfx`, `route` (aliases `buses`, `automation`, `macros`), `notes`, `help`, `welcome`, `ai`, `aisettings` |
| `--theme NAME` | Built-in palette preset for this launch (defaults to `studio-slate`): `classic-vga`, `green-phosphor`, `amber-phosphor`, `cobalt`, `royal-blue`, `graphite-orange`, `steel-teal`, `lagoon`, `high-contrast`, `paper-light`, `warm-concrete`, `studio-slate`, `midnight-pulse`, `nordic-mist`. Interactive theme changes are saved to a per-user config file and restored on the next GUI launch. |
| `--mute-audio` | Do not open an audio device (testing/headless) |
| `--no-midi` | Do not connect MIDI input ports |
| `--scale 1\|2\|3` | Initial window scale factor (default 2; default **1 on macOS and Linux ARM64**); the window is freely resizable |
| `--integer-scale` | Snap scaling to whole integers with themed borders (toggle anytime with `Ctrl+Shift+L`) |
| `--reduced-motion` | Disable title marquee and smooth decorative motion |
| `--help`, `-h` | Print CLI help (depending on argument position; see `loomtrak-studio --help`) |

Examples:

```bash
# Open directly on Export Studio with audio/MIDI muted
./target/release/loomtrak-studio --screen export --mute-audio --no-midi demos/midnight_acid.ltstudio

# Open the contextual help overlay on Pattern view
./target/release/loomtrak-studio --screen pattern --dialog help
```

LoomTrak Studio uses a crisp, resizable native GPU interface (`eframe`/`egui`).
Every scrollbar supports click-to-jump, thumb dragging and mouse wheel; the
right sidebar keeps the Instruments list, AUDIO strip, Mixer and Inspector
visible on every screen.

---

## CLI commands

```text
loomtrak-studio [OPTIONS] [FILE.xm|FILE.mod|FILE.s3m|FILE.it|FILE.sid|FILE.ltstudio]   Open GUI
loomtrak-studio render <FILE> [-o OUT.wav] [--rate HZ] [--duration SECS]
loomtrak-studio info <FILE>                                  Print module metadata (+ S3M/IT/SID import notes)
loomtrak-studio demo [OUT.ltstudio]                          Write built-in demo .ltstudio
loomtrak-studio samplepack [DIR]                             Export Starter Kit WAVs + starter.ltstudio
loomtrak-studio loop-export <FILE> -o DIR [OPTS]             Export tail-wrapped loop WAV, intro/stems & JSON manifest
loomtrak-studio variations <PRESET> -o DIR [OPTS]            Export seeded Sound Lab WAV variations & JSON manifest
loomtrak-studio mcp [--live | --file PATH | --new] [--profile core|full | --compact]  Run stdio MCP server
```

### `loop-export` & `variations` options

```text
loomtrak-studio loop-export <FILE> -o DIR
    [--prefix NAME] [--rate HZ] [--profile general|godot|unity|unreal|bevy|web]
    [--engine-helpers] [--no-warmup] [--split-intro] [--stems] [--by-group] [--no-manifest]

loomtrak-studio variations <PRESET> -o DIR
    [--prefix NAME] [--count N] [--seed S] [--rate HZ]
    [--pitch ST] [--tone F] [--decay F] [--no-trim] [--no-norm] [--no-manifest]
```

- `loop-export` renders a seamless 16-bit stereo WAV loop (with tail-wrap warmup enabled by default), optional `_intro.wav` split, phase-aligned channel/group stems, optional engine helper scripts, seam QA metrics, and `.manifest.json`.
- `variations` renders 1–32 deterministic round-robin WAVs from any Sound Lab preset (take `#01` unmodified; `#02+` jittered by seed), with silence trimming, peak normalization, and `.variations.json`.
loomtrak-studio help | --help                                Show help
loomtrak-studio version | --version                          Show version
```

### `loomtrak-studio render`

Render a module/project to a **16-bit stereo WAV** using the offline engine.

| Option | Default | Notes |
|---|---|---|
| `-o`, `--output OUT.wav` | input path with `.wav` extension | Output WAV path |
| `--rate HZ` | `44100` | 8000–192000 Hz |
| `--duration`, `--seconds SECS` | `600.0` | 0.1–7200 seconds; safety cap for looping songs |

- Plays from order 0 row 0 through the song; stops when playback would leave
  the last order, or at `--duration` for looping songs (`Bxx` jumps).
- The last 5 ms are faded to avoid end clicks.
- Streams 16-bit PCM directly to disk via `WavStreamWriter` (computing peak and
  RMS on the fly instead of buffering the whole song in RAM).
- Prints rendered duration, frame count, peak and RMS.
- CLI rendering uses the module data and the mixer/limiter state stored on the
  song (`.ltstudio` `MIXS`; default unity/unmuted/limiter-on for XM/MOD/older
  projects). GUI `F11` export captures your live master/channel/mute/solo and
  limiter mix instead.

```bash
./target/release/loomtrak-studio render assets/demo.xm -o demo.wav --rate 48000 --duration 60
```

### `loomtrak-studio info`

Prints name, tracker/author, channels, orders/restart, patterns (first 8 with
rows/event counts), speed/BPM, arranger overrides, frequency engine, estimated
duration, order list and up to 16 non-empty instruments with sample details and
envelope summaries.

```bash
./target/release/loomtrak-studio info assets/demo.xm
```

### `loomtrak-studio demo`

Write the built-in **Neon Circuit** demo as a native `.ltstudio` project
(default `demo.ltstudio`).

```bash
./target/release/loomtrak-studio demo demo.ltstudio
```

### `loomtrak-studio samplepack`

Write the 28-instrument **Starter Kit** to a directory (default
`starter-kit/`): 28 16-bit 8363 Hz WAV files (`01_kick_tight.wav`,
`02_kick_deep.wav`, …) plus `starter.ltstudio` with the kit loaded into instruments
01–28 and an empty pattern. WAV channel layout follows each sample's PCM:
mono samples are written as mono WAVs and interleaved stereo samples as stereo
WAVs (the current Starter Kit sounds are all mono).

```bash
./target/release/loomtrak-studio samplepack my-pack
```

### `loomtrak-studio help` / `version`

Print the built-in usage text or version string. Shell examples in these docs
assume the binary is on `PATH` or called as `./target/release/loomtrak-studio`.

---

## Audio, MIDI and platform notes

- **Audio backend:** CPAL opens an output stream; on Linux this uses ALSA
  (PipeWire systems normally provide the ALSA compatibility layer). LoomTrak Studio
  requests a 1024-frame fixed buffer (~23 ms at 44.1 kHz, or four 256-frame
  ALSA periods) with a 512-frame buffer and then the device default as
  fallbacks. This keeps keyboard preview responsive while giving the audio
  callback enough slack to avoid underrun clicks under CPU load. If no audio
  device is available it runs in silent clock mode.
- **Audio input (Record):** the Sample editor **Record** dialog opens a second
  CPAL stream on the chosen input device (ALSA on Linux, CoreAudio on macOS,
  WASAPI on Windows), taking the first two channels as stereo when the device
  exposes 2+ channels and otherwise mono. The stream runs only while the record
  dialog is open; no input device or a permission failure is reported inside
  the dialog instead of failing silently. Headless test sessions
  do not open hardware (the dialog reports that capture needs a live audio
  session). Render-to-sample is fully offline and needs no input device.
- **MIDI input:** all MIDI input ports are opened at startup unless
  `--no-midi` is passed; Launchkey ports are configured automatically.
  Top-bar **`RESCAN`** / `Ctrl+Shift+R` closes and reopens MIDI ports for
  devices plugged in after launch. See [MIDI & Launchkey](MIDI_AND_LAUNCHKEY.md).
- **Raspberry Pi / ARM64 Linux:** build and run on 64-bit Raspberry Pi OS (Pi
  4/5 recommended) with the same prerequisites; use `rustup` for Rust 1.85+.
  Release builds include `loomtrak-studio_*_arm64.deb` and
  `LoomTrakStudio-*-linux-aarch64.tar.gz`; the GUI defaults to `--scale 1`
  on ARM64, pass `--scale 2` for FullHD.
- **File formats:** XM 1.04, ProTracker MOD, S3M, IT and C64 PSID (SID)
  import/playback (XM/MOD/S3M/IT/SID convert to the internal engine with import
  notes; SID captures live voices via the built-in 6502 player), native
  `.ltstudio` projects (typed chunks, exact `f32` stereo PCM, atomic writes),
  WAV/MP3/FLAC audio import and streaming WAV render. Details and limits are in
  the [Reference](REFERENCE.md).

---

## Testing

```bash
cargo test --locked      # 588 tests: 459 library unit + 129 UI integration
cargo test --release
cargo build --release
```

CI runs `cargo test --locked` on Linux, macOS and Windows on every push and
pull request to `main` (`.github/workflows/ci.yml`).

The suite covers XM/MOD/WAV parsers, native `.ltstudio` v1 round-trips, WAV/MP3/FLAC audio decode and drop/import-browser flows (multi-select/grouped imports, multi-file drop grouped/separately prompt), S3M/IT/SID import (synthetic S3M/IT plus PSID player capture and native project persistence;
modules, IT2.14/2.15 decompression and corrupt-file robustness), pattern
machinery (loops/delays/breaks/jumps), envelopes and volume/panning behavior, ping-pong
playback, pattern editing/block operations, Pattern cell click audition with full FX/envelope processing and stopped/paused gating, and the Pattern chord-type drop-up menu, playback follow, dual-engine
toggle, FX Assist mapping and UI flow (including GRID context and
non-destructive draft preview), instrument/sample editing, Live Jam,
Arranger lanes and `.ltstudio` projects, pause/resume, Song Info, guided
tutorial, contextual help topics/maps/dialog `?`/navigation, clickable map/legend detail pages, keyboard drill-down/back, clicked-tab F1 targeting and dialog TAB HELP origin switching, visualizer FFT/
scopes/spectrum, folder prev/next navigation and song list picker, S3M/IT/SID
import notes dialog and SID import browser, colour theme presets/cycle/top-bar dropdown/palette remap,
channel and instrument groups (create/collapse/rename/remove/undo, project persistence),
GRID non-destructive multi-instrument setup/target-channel attach/step/page/column extend-detach/instrument-picker editing, active-grid preview, sound palette popup/hover preview/multi-instrument painting/drag-stroke undo, note/scale picker with scale snapping/OFF/scale persistence and scale dropdowns, FX badges/FX Assist Apply Next/FX transforms, non-destructive FX preview AUTO/TEST/Space, double-click clear, column-edit state reset, velocity levels/note entry/root-note latch, generator dialog, rhythm transforms, beat Shift-drag selection/copy-cut-paste/click-to-paste/page clipping, sidebar instrument +/- add/remove, instrument list Shift-range/Ctrl-cherry-pick multi-select and Del multi-delete, and default procedural drum kits,
golden-pixel and deterministic-audio regression smoke checks, interactive
scrollbars, mixer volume/master scaling and fader drag/reset, Launchkey
mapping/LED feedback, background WAV export progress/cancel, aspect-fit mouse
mapping, single-pattern WAV export, channel routing/send buses/ducking/automation/macros/MIDI learn (`MIXR` project round-trip), per-song mixer/limiter persistence (`MIXS` project round-trip and reset on module switch), sample-map paint/MAP ALL, sample auto-trim and transient slicing, offline render-to-sample bounces (pattern/channel/song, mixer/pan/width isolation, normalize), preview playhead LMB scrub and Space play/pause, input capture conversion/metering helpers and record/render dialog flows, instrument/sample
workflow actions, MIDI rescan request/state reset, transparent lookahead
limiter ceiling/waveform preservation, audio monitor DSP load/peak/counters and limiter settings, alternating channel-lane backgrounds and beat/bar row bands, all eight demo lanes populated, soft full-width pattern play-row tint,
centered continuous follow rotation/neighbouring-pattern context/row progress, every screen/dialog render, and embedded application icon decoding.

Compatibility cross-checks performed during development (libopenmpt/ffmpeg
decode checks, ProTracker MOD comparisons against libxmp test modules, live X11
GUI verification) are documented in
[Reference → Testing and verification](REFERENCE.md#testing-and-verification).

---

## Documentation site

This site is built with [MkDocs](https://www.mkdocs.org/) and
[Material for MkDocs](https://squidfunk.github.io/mkdocs-material/), and is
deployed to GitHub Pages by `.github/workflows/docs.yml` on pushes to `main`
and manual dispatches.

### Build or preview locally

```bash
python3 -m venv .venv-docs
.venv-docs/bin/pip install -r docs/requirements.txt
.venv-docs/bin/mkdocs serve        # live preview at http://127.0.0.1:8000
.venv-docs/bin/mkdocs build --strict
```

The site source lives in `docs/`; configuration is `mkdocs.yml`.
`tools/mkdocs_hooks.py` copies the repository `assets/` tree (screenshots,
icons) into the built site after MkDocs finishes, so Markdown image links like
`../assets/screenshots/pattern.png` work on both GitHub and the published site.

### Refreshing documentation screenshots

The images in `assets/screenshots/` are 1280×720 PNGs captured from the native
GPU UI in the default **Studio Slate** theme. On Linux without a physical
display, launch each screen or dialog under `xvfb-run` with clean temp XDG
directories and capture the window with ImageMagick's `import`. Redirect all
four XDG directories, not only `XDG_CONFIG_HOME`: every GUI start rewrites
`<XDG_STATE_HOME>/loomtrak-studio/live-mcp.json`, so a capture run against the
real state directory leaves `mcp --live` pointing at a dead port, and the real
autosave directory raises the crash-recovery dialog over the capture. Run a
virtual screen larger than the window (the idle pointer sits at the screen
center and would hover a cell) and crop afterwards:

```bash
BIN=./target/debug/loomtrak-studio
ROOT=$(mktemp -d) && mkdir -p "$ROOT"/{config/loomtrak-studio,state,data,cache}
printf 'show_welcome = false\ncheck_updates = false\nwindow = 1280x720\n' > "$ROOT/config/loomtrak-studio/settings"
xvfb-run -a -s "-screen 0 2560x1440x24" env XDG_CONFIG_HOME="$ROOT/config" XDG_STATE_HOME="$ROOT/state" \
  XDG_DATA_HOME="$ROOT/data" XDG_CACHE_HOME="$ROOT/cache" bash -c \
  "$BIN --mute-audio --no-midi --theme studio-slate --screen export demos/midnight_acid.ltstudio & PID=\$!; sleep 5; import -window root shot.png; kill \$PID"
convert shot.png -crop 1280x720+0+0 +repage export-studio.png
```

Supported screen flags include `pattern`, `instrument`, `sample`, `orders`,
`arranger`, `grid`, `jam`, `export`, `vis`, `help`, and `tutorial`. Dialog
flags include `welcome`, `fxassist`, `soundlab`, `masterfx`, `audio`,
`contexthelp`/`help`, `info`, `songlist`, `lanepicker`, `notes`, `midi`,
`analysis`, `routing`, `ai`, `aisettings`, `open`, and `save`. The `notes`
dialog opens only for a module converted from S3M/IT/SID (it lists the
conversion notes); with a native `.ltstudio` song the flag only sets a status
message, so capture `import-notes.png` from such a module instead.

`pattern.png` is published twice more as `pattern-grid-badges.png` and
`groups.png`, and `grid-editor.png` as `grid-setup.png`; copy those rather than
re-capturing. `playing.png`, the 960×540 crops (`add-instrument`,
`grid-step-multipage`, `loom3-acid`, `wav-export`) and
`assets/screenshots/themes.png` are manual captures outside this procedure.

`assets/screenshots/themes.png` is a labeled 3×5 montage of all 14 `--theme`
presets (with the final two centered). Re-render affected images whenever UI
layout, hints or dialogs change, and keep the PNGs in `assets/screenshots/` in
sync with the docs and README.

### Publishing to GitHub Pages

1. In the GitHub repository open **Settings → Pages**.
2. Under **Build and deployment** choose **Source: GitHub Actions**.
3. Push to `main` (changing `docs/`, `mkdocs.yml`, `assets/` or the workflow)
   or run **Actions → Docs → Run workflow**.
4. The workflow builds with `mkdocs build --strict`, uploads the `site/`
   artifact and deploys it.

The expected public URL is **<https://franticnick.github.io/loomtrak-studio/>**
(project Pages URL for `franticnick/loomtrak-studio`).

---

## Release packaging

Pushing a version tag (`v*`) runs `.github/workflows/release.yml`, which builds
and publishes:

- Linux x64 `.deb`, `AppImage` and portable `.tar.gz`
- Linux ARM64 / Raspberry Pi `.deb` and portable `.tar.gz` (built on an ARM64 runner)
- Arch Linux `.pkg.tar.zst`
- macOS universal `.dmg` and app `.zip`
- Windows Inno Setup installer and portable `.zip`

The same workflow runs `cargo test --locked` before packaging. Local packaging
sources live under `packaging/` (`arch/PKGBUILD`, `windows/loomtrak-studio.iss`,
`linux/` Debian assets).

---

See also: [Project & License](PROJECT_AND_LICENSE.md) ·
[Reference](REFERENCE.md) · [Back to docs home](index.md)
