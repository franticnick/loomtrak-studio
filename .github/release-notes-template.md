# LoomTrak Studio {{TAG}}

**LoomTrak Studio {{TAG}}** — a modern music tracker studio with legacy tracker
support, built from scratch in Rust.

Compose and arrange native `.ltstudio` songs in a native GPU editor, with legacy FastTracker II XM, ProTracker MOD, S3M, IT and C64 SID/PSID import into editable native projects, Sound Lab (including the built-in Studio synth with dual LFOs), Live Jam, and WAV/MIDI export.

## Downloads

- **Linux (.deb, Debian/Ubuntu x86_64):** install with
  `sudo apt install ./loomtrak-studio_*_amd64.deb` (requires `libasound2`).
- **Linux (AppImage, x86_64):** `chmod +x LoomTrakStudio-*.AppImage && ./LoomTrakStudio-*.AppImage`.
- **Linux (portable .tar.gz):** extract and run `./loomtrak-studio`.
- **Linux ARM64 / Raspberry Pi (64-bit Raspberry Pi OS / Debian arm64):** install with
  `sudo apt install ./loomtrak-studio_*_arm64.deb`, or extract the `linux-aarch64` tar.gz
  (Pi 4/5 recommended; the window defaults to 960×540 on ARM64 — pass `--scale 2` for FullHD).
- **Arch Linux (x86_64):** install with `sudo pacman -U ./loomtrak-studio-*-x86_64.pkg.tar.zst`.
- **macOS (universal Intel + Apple Silicon):** open the `.dmg` and drag
  LoomTrak Studio to Applications, or unzip the `.zip`. The app is ad-hoc signed
  but not notarized; on first launch use right-click → Open if Gatekeeper blocks it.
- **Windows (x64 installer):** run `LoomTrakStudio-*-windows-x64-setup.exe`.
- **Windows (portable .zip):** extract and run `loomtrak-studio.exe`.
- `SHA256SUMS.txt` contains checksums for every asset.

## What's new in {{TAG}}

{{CHANGELOG}}

## Highlights

- Native self-contained **`.ltstudio` v1** projects with dynamic, uncapped channels, 512-row/512-pattern support, 255 instruments, and XM, ProTracker MOD, S3M, IT and C64 SID/PSID import into editable native projects with dual XM-linear / ProTracker-Amiga engines
- Resizable FullHD VGA UI, F3 layered instruments, Sound Lab, stereo/long sample editing, GRID, Live Jam and Song Arranger
- Pattern editor with blocks, selection-loop preview, scale-aware transpose, FX Assist, chord mode and global undo/redo
- Arranger channel headers with send/filter/duck flags, **ROUTE** and **PAN** quick controls
- Routing & Automation: per-channel Delay/Reverb sends, low-pass filter, sidechain ducking, shared send buses, song-row automation, 8 macros and MIDI learn (`MIXR`)
- Per-song mixer/limiter state (`MIXS`), Master FX Rack, Routing & Automation, and Mix Analysis (LUFS, true peak, spectrum, masking, clipping, stems, arrangement feedback)
- In-app audio recording, render-to-sample, auto-trim and transient slicing; stereo PCM preserved losslessly in `.ltstudio`
- MIDI export (SMF type 1), 10 colour themes (including Paper Light), interactive tutorial and contextual F1 help
- AI Assist and the **90-tool MCP server** (live GUI bridge and headless): `write_track` with degrees/roman chords, `create_starter` templates, scale/roman harmony helpers, seeded melody/bass/arp/chord/motif generators, `analyze_composition`/`critique_song`/`critique_melody`, mixed-layer sound design + `analyze_timbre`, `create_sid_kit`/`generate_drums`/`create_loom3_acid`, deterministic mix/spectrum/masking/clipping/stems/arrangement analysis, groove/batch/arrangement transforms, routing/automation/macros and MIDI export
- **Studio synth & LOOM3 Sound Lab** — flagship Studio engine (dual polyBLEP oscillators, unison, multimode SVF, dual ADSRs, two assignable LFO modulators), extended 17-parameter LOOM3 acid voice, **104 presets**, custom user presets (`SAVE PRESET [P]`), piano-key auditioning and GRID preset selector/list
- **Sample Editor & Slice** — zoomable waveform workspace, tabbed EDIT/LOOP-FX/PARAMS/INFO inspector, Slice Sample planner (transient/beat-grid/equal/manual, audition, split into layers or Instrument Group + GRID), New Layer → RECORD and remembered input device
- **GRID & SID** — redesigned GRID SETUP with record/slice-to-GRID cards, four curated CHIPTUNE/SID kits + custom SID kit picker, four-page LOOM3 STEP overview, clickable preset/GRID selectors and OFF key-off palette tile
- **F3 Instrument hub** — full-width instrument bar, ENVELOPE/MAP tabs, 16-slot layer rack, adaptive inspector and scrubbable LAYER PREVIEW; sidebar double-click-to-edit / right-click-to-rename
- Native `.ltstudio` v1 projects (exact f32 PCM, groups, GRID, scales, Master FX, routing/automation, mixer/limiter state), background WAV export with progress/cancel, and complete third-party license notices (345 locked third-party packages, all permissive)

See `README.md`, `docs/USER_GUIDE.md`, and `docs/REFERENCE.md` for usage,
build instructions, third-party notices and Terms of Use. Linux packages
embed the desktop entry and hicolor icons; the Windows installer creates
Start Menu and optional desktop shortcuts.

**License:** MIT. **Terms:** provided "as is" without warranties; see
`TERMS_OF_USE.md` in the archive.
