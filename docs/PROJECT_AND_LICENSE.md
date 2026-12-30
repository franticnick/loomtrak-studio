---
title: Project, License & Credits
description: LoomTrak Studio's MIT license, Terms of Use, third-party dependency notices, credits and contributing links.
---

# Project, License & Credits

## License

LoomTrak Studio is free and open-source software released under the **MIT License**.

```text
MIT License

Copyright (c) 2026 franticnick and LoomTrak Studio contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

Canonical files in the repository:

- [LICENSE](https://github.com/franticnick/loomtrak-studio/blob/main/LICENSE)
- [TERMS_OF_USE.md](https://github.com/franticnick/loomtrak-studio/blob/main/TERMS_OF_USE.md)
  — plain-language and legal terms: no warranty, limitation of liability,
  backup/listening/hearing safety, content rights, third-party components,
  trademarks (FastTracker II, ProTracker and others are compatibility wording
  only; LoomTrak Studio is independent and not endorsed by them).
- [THIRD_PARTY.md](https://github.com/franticnick/loomtrak-studio/blob/main/THIRD_PARTY.md)
  and [THIRD_PARTY_LICENSES.md](https://github.com/franticnick/loomtrak-studio/blob/main/THIRD_PARTY_LICENSES.md)
  — generated inventory and verbatim notices for every dependency.

!!! warning "Use at your own risk"
    Always back up songs, projects and samples, and keep listening volume at a
    safe level. LoomTrak Studio is provided “as is” without warranties; see the Terms
    of Use for the full terms.

---

## Dependencies

LoomTrak Studio is built with a small, permissive Rust dependency set. Direct crates
in `Cargo.toml`:

| Crate | Version | License (SPDX) | Role |
|---|---:|---|---|
| [`ab_glyph`](https://crates.io/crates/ab_glyph) | 0.2.33 | Apache-2.0 | Pure-Rust TrueType/OpenType glyph rasterization for HiDPI UI text |
| [`claxon`](https://crates.io/crates/claxon) | 0.4.3 | Apache-2.0 | Pure-Rust FLAC decoding for audio sample import |
| [`cpal`](https://crates.io/crates/cpal) | 0.18.2 | Apache-2.0 | Cross-platform audio output (ALSA on Linux, CoreAudio on macOS, Windows audio APIs) |
| [`eframe`](https://crates.io/crates/eframe) | 0.29.1 | MIT OR Apache-2.0 | Native GPU windowing host (`glow`/OpenGL backend via `winit`), drag-and-drop and close confirmation |
| [`egui`](https://crates.io/crates/egui) | 0.29.1 | MIT OR Apache-2.0 | Immediate-mode GPU texture presentation and input/event handling |
| [`libc`](https://crates.io/crates/libc) | 0.2.192 | MIT OR Apache-2.0 | Small libc call (restores default SIGPIPE in CLI) |
| [`midir`](https://crates.io/crates/midir) | 0.11.2 | MIT | Cross-platform MIDI input (ALSA sequencer, CoreMIDI, WinMM) |
| [`sidera`](https://crates.io/crates/sidera) | 1.1.1 | MIT | Clean-room, cycle-accurate MOS 6581/8580 SID emulator for ChipTune/SID voices |
| [`sori-mp3-dec`](https://crates.io/crates/sori-mp3-dec) | 0.1.2 | MIT OR Apache-2.0 | Pure-Rust MP3 (MPEG Layer III) decoding for audio sample import |

### Bundled third-party assets

- **`assets/fonts/ProFont-Bold.ttf`** (*ProFont Bold*, Powerline build,
  `Version 2.30`; license copied verbatim to `assets/fonts/ProFont-LICENSE`) —
  Copyright (c) 2014 **Carl Osterwald, Stephen C. Gilardi, Andrew Welch**,
  licensed under the **MIT License**
  ([tobiasjung.name/profont](https://tobiasjung.name/profont/),
  [powerline/fonts](https://github.com/powerline/fonts/tree/master/ProFont)).
  Used for crisp HiDPI (`2×`/`3×`) UI text compositing in the `eframe` GPU host.

All transitive Rust packages in `Cargo.lock` use permissive licenses (MIT,
Apache-2.0, BSD, ISC, Unlicense, Zlib, Unicode-3.0 or permissive combinations);
the bundled default UI fonts in `epaint_default_fonts` are additionally covered
by the SIL Open Font License 1.1 and Ubuntu Font License 1.0, whose texts are
reproduced in `THIRD_PARTY_LICENSES.md`. No package is licensed exclusively
under GPL, LGPL, AGPL or SSPL. The complete auto-generated inventory, license
expressions and counted lockfile/package statistics are in
[THIRD_PARTY.md](https://github.com/franticnick/loomtrak-studio/blob/main/THIRD_PARTY.md).

### Documentation tooling

Building this website uses Python tooling only (it is not compiled into the
LoomTrak Studio binary):

- [MkDocs](https://www.mkdocs.org/) — BSD-2-Clause
- [Material for MkDocs](https://squidfunk.github.io/mkdocs-material/) — MIT

The docs build pins versions in `docs/requirements.txt` and deploys via GitHub
Actions Pages.

---

## Credits and inspirations

- **FastTracker II** (XM) and **ProTracker** (MOD) define the file formats and
  classic tracker workflows LoomTrak Studio aims to stay compatible with. LoomTrak Studio is
  an independent project, not affiliated with or endorsed by their authors or
  rights holders.
- **Renoise** inspired workflow ergonomics such as edit step, pattern tools,
  copy scopes and the matrix itself, without copying its DSP/phrase engine.
- **Bitwig Studio** inspired the contextual visual help overlay (`F1` / `?`)
  that explains the current screen or dialog with an annotated map.
- **Visualizer (VIS tab), S3M/IT import, GRID default kits** — the channel
  scopes, 40-band FFT spectrum, stereo vectorscope and deck SCOPE toggle, the
  Scream Tracker 3 / Impulse Tracker loaders, and the five GRID default drum
  kits plus procedural drum synthesis (`src/drumsynth.rs`: BOOM, PUNCH, LO-FI,
  ELECTRO, CRUNCH) were adapted from
  [ShAIWhisperer's LoomTrak fork](https://github.com/ShAIWhisperer/loomtrak)
  (MIT), with thanks. The fork also explores a CRT display mode, a WebAssembly
  browser player and a Master FX rack; those features remain fork-only.
- **Colour themes** — the eight palette presets use neutral descriptive names
  and are original colour interpretations of classic display/tracker styles
  (phosphor monitors, saturated blues, slate/teal palettes). No logos,
  icons, fonts, artwork, ROM assets or UI layouts are copied. LoomTrak Studio is
  independent of and not affiliated with or endorsed by any classic hardware or
  tracker rights holders.
- **Novation Launchkey Mini MK3** integration follows publicly documented MIDI
  behavior; LoomTrak Studio is independent of Novation.
- The built-in demo, **Starter Kit** (28 instruments) and **Sound Lab** samples
  are synthesized procedurally in Rust — no external sample assets are bundled.

---

## Contributing and support

- **Source:** <https://github.com/franticnick/loomtrak-studio>
- **Issues / feature ideas:** <https://github.com/franticnick/loomtrak-studio/issues>
- **Releases:** <https://github.com/franticnick/loomtrak-studio/releases>
- **Docs:** <https://franticnick.github.io/loomtrak-studio/>

Before sending a change:

```bash
cargo fmt
cargo test
cargo clippy --all-targets --locked -- -D warnings
.venv-docs/bin/mkdocs build --strict   # if you changed documentation
```

All source, documentation and original assets are licensed under the MIT
License. By contributing you agree your contributions are provided under the
same license.

---

See also: [Building & CLI](BUILDING_AND_CLI.md) ·
[Back to docs home](index.md)
