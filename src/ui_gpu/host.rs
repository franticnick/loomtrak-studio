//! Native `eframe`/`egui` (`glow` GPU) window host for LoomTrak Studio.
//!
//! Handles native `eframe`/`winit` windowing, file drag-and-drop, vetoable
//! close confirmation, Unicode text input, MIDI polling, silent-clock fallback
//! playback, and shadow-engine telemetry sync.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::audio;
use crate::engine::{Engine, TelemetryConsumer};
use crate::midi::{self, MidiInputHandle, StampedMidiEvent};
use crate::ui::app::{App, Dialog, Screen};
use crate::ui::icon;
use crate::ui::key::Key;
use crate::ui::settings;

pub fn from_egui_key(key: egui::Key) -> Option<Key> {
    use egui::Key as E;
    Some(match key {
        E::Num0 => Key::Key0,
        E::Num1 => Key::Key1,
        E::Num2 => Key::Key2,
        E::Num3 => Key::Key3,
        E::Num4 => Key::Key4,
        E::Num5 => Key::Key5,
        E::Num6 => Key::Key6,
        E::Num7 => Key::Key7,
        E::Num8 => Key::Key8,
        E::Num9 => Key::Key9,
        E::A => Key::A,
        E::B => Key::B,
        E::C => Key::C,
        E::D => Key::D,
        E::E => Key::E,
        E::F => Key::F,
        E::G => Key::G,
        E::H => Key::H,
        E::I => Key::I,
        E::J => Key::J,
        E::K => Key::K,
        E::L => Key::L,
        E::M => Key::M,
        E::N => Key::N,
        E::O => Key::O,
        E::P => Key::P,
        E::Q => Key::Q,
        E::R => Key::R,
        E::S => Key::S,
        E::T => Key::T,
        E::U => Key::U,
        E::V => Key::V,
        E::W => Key::W,
        E::X => Key::X,
        E::Y => Key::Y,
        E::Z => Key::Z,
        E::F1 => Key::F1,
        E::F2 => Key::F2,
        E::F3 => Key::F3,
        E::F4 => Key::F4,
        E::F5 => Key::F5,
        E::F6 => Key::F6,
        E::F7 => Key::F7,
        E::F8 => Key::F8,
        E::F9 => Key::F9,
        E::F10 => Key::F10,
        E::F11 => Key::F11,
        E::F12 => Key::F12,
        E::Escape => Key::Escape,
        E::Tab => Key::Tab,
        E::Enter => Key::Enter,
        E::Space => Key::Space,
        E::Backspace => Key::Backspace,
        E::Delete => Key::Delete,
        E::Insert => Key::Insert,
        E::Home => Key::Home,
        E::End => Key::End,
        E::PageUp => Key::PageUp,
        E::PageDown => Key::PageDown,
        E::ArrowLeft => Key::Left,
        E::ArrowRight => Key::Right,
        E::ArrowUp => Key::Up,
        E::ArrowDown => Key::Down,
        E::OpenBracket => Key::LeftBracket,
        E::CloseBracket => Key::RightBracket,
        E::Semicolon => Key::Semicolon,
        E::Quote => Key::Apostrophe,
        E::Comma => Key::Comma,
        E::Period => Key::Period,
        E::Slash => Key::Slash,
        E::Backslash => Key::Backslash,
        E::Backtick => Key::Backquote,
        E::Minus => Key::Minus,
        E::Equals => Key::Equal,
        E::Plus => Key::NumPadPlus,
        _ => return None,
    })
}

fn load_window_icon() -> Option<egui::IconData> {
    let pixels = icon::pixels_32().ok()?;
    let mut rgba = Vec::with_capacity(pixels.len() * 4);
    for argb in pixels {
        rgba.push(((argb >> 16) & 0xFF) as u8);
        rgba.push(((argb >> 8) & 0xFF) as u8);
        rgba.push((argb & 0xFF) as u8);
        rgba.push(((argb >> 24) & 0xFF) as u8);
    }
    Some(egui::IconData {
        rgba,
        width: 32,
        height: 32,
    })
}

/// Whether the audio thread should publish the visualizer ring buffers this
/// frame: while a scope-bearing screen, the deck spectrum, or the floating VIS
/// dialog is visible.
fn vis_telemetry_needed(screen: Screen, deck_spectrum: bool, vis_dialog_open: bool) -> bool {
    vis_dialog_open
        || deck_spectrum
        || matches!(
            screen,
            Screen::Visualizer | Screen::Pattern | Screen::Arranger
        )
}

struct LoomTrakStudioShell {
    app: App,
    mute_midi: bool,
    midi_tx: std::sync::mpsc::Sender<StampedMidiEvent>,
    midi_rx: Receiver<StampedMidiEvent>,
    midi_handle: Option<MidiInputHandle>,
    last_clock: Instant,
    clock_carry: f64,
    silent_buf: Vec<f32>,
    render_eng: Engine,
    telemetry_rx: Option<TelemetryConsumer>,
    shadow_serial: u64,
    last_window_size: (usize, usize),
    panel_layout: settings::PanelLayout,
    allow_close: bool,
}

impl LoomTrakStudioShell {
    fn new(mut app: App, mute_midi: bool) -> Self {
        app.text_callback_active = true;

        let startup_status = app.status_message().map(str::to_string);
        let (midi_tx, midi_rx) = std::sync::mpsc::channel();
        let midi_handle = if mute_midi {
            None
        } else {
            match midi::start_midi_input(midi_tx.clone()) {
                Ok(handle) => {
                    if !handle.ports.is_empty() {
                        let names = handle.ports.join(", ");
                        eprintln!("loomtrak-studio: MIDI input: {names}");
                        let mut msg = match startup_status {
                            Some(base) => format!("{base} | MIDI: {names}"),
                            None => format!("MIDI input: {names}"),
                        };
                        if !handle.launchkey_ports.is_empty() {
                            app.launchkey_connected = true;
                            msg.push_str(" | Launchkey ready");
                            eprintln!("loomtrak-studio: Launchkey controls mapped");
                        }
                        app.set_status(msg);
                    }
                    Some(handle)
                }
                Err(e) => {
                    eprintln!("loomtrak-studio: MIDI input unavailable ({e})");
                    None
                }
            }
        };

        let (render_eng, telemetry_rx, shadow_serial) = {
            let eng = app.lock();
            let serial = eng.module.edit_serial();
            (
                eng.make_render_shadow(),
                eng.take_telemetry_consumer(),
                serial,
            )
        };

        Self {
            app,
            mute_midi,
            midi_tx,
            midi_rx,
            midi_handle,
            last_clock: Instant::now(),
            clock_carry: 0.0,
            silent_buf: Vec::with_capacity(8192),
            render_eng,
            telemetry_rx,
            shadow_serial,
            last_window_size: (0, 0),
            panel_layout: settings::Settings::load_default().panel_layout,
            allow_close: false,
        }
    }

    fn poll_runtime(&mut self) -> bool {
        let mut audio_changed = false;
        self.app.autosave_tick();
        if let Some(event) = self.app.audio.poll() {
            audio_changed = true;
            match event {
                audio::AudioEvent::Lost(reason) => {
                    eprintln!(
                        "loomtrak-studio: audio stream error ({reason}); rebuilding the stream"
                    );
                    self.app.set_status(format!(
                        "Audio output lost ({reason}) - retrying; playback continues silently"
                    ));
                }
                audio::AudioEvent::Recovered(label) => {
                    self.app.set_status(format!("Audio output: {label}"));
                }
            }
        }
        if audio_changed
            || self.app.audio_ok != self.app.audio.is_live()
            || matches!(
                self.app.dialog,
                Some(Dialog::AudioMonitor | Dialog::AudioDevices(_))
            )
        {
            self.app.sync_audio_state();
        }
        let was_exporting = self.app.wav_export.is_some();
        let had_midi = self.app.poll_midi(&self.midi_rx);
        self.app.update_fx_preview();
        self.app.update_pattern_preview();
        self.app.update_slice_preview();
        self.app.update_playback_follow();
        self.app.poll_wav_export();
        let studio_export_finished = self.app.poll_export_studio();
        let rec_changed = self.app.poll_recorder();
        let export_finished =
            (was_exporting && self.app.wav_export.is_none()) || studio_export_finished;
        let io_changed = self.app.poll_background_io();
        let upd_changed = self.app.poll_update_events();
        let mcp_changed = self.app.poll_mcp_bridge();
        let ai_changed = self.app.poll_ai_assist();
        self.app.jam_poll_capture();

        let mut midi_rescan_handled = false;
        if self.app.midi_rescan_requested {
            self.app.midi_rescan_requested = false;
            midi_rescan_handled = true;
            if self.mute_midi {
                self.app.set_status("MIDI is disabled (--no-midi)");
            } else {
                self.midi_handle = None;
                while self.midi_rx.try_recv().is_ok() {}
                self.app.reset_midi_after_rescan();
                match midi::start_midi_input(self.midi_tx.clone()) {
                    Ok(handle) => {
                        if handle.ports.is_empty() {
                            eprintln!("loomtrak-studio: MIDI rescan: no input devices found");
                            self.app.set_status("MIDI rescan: no input devices found");
                        } else {
                            let names = handle.ports.join(", ");
                            eprintln!("loomtrak-studio: MIDI input: {names}");
                            let mut msg = format!("MIDI rescan: {names}");
                            if !handle.launchkey_ports.is_empty() {
                                self.app.launchkey_connected = true;
                                msg.push_str(" | Launchkey ready");
                                eprintln!("loomtrak-studio: Launchkey controls mapped");
                            }
                            self.app.set_status(msg);
                        }
                        self.midi_handle = Some(handle);
                    }
                    Err(e) => {
                        eprintln!("loomtrak-studio: MIDI rescan failed ({e})");
                        self.app.set_status(format!("MIDI rescan failed: {e}"));
                    }
                }
            }
        }
        if let Some(handle) = self.midi_handle.as_mut() {
            if handle.has_launchkey_output() {
                for message in self.app.launchkey_led_updates() {
                    handle.send_launchkey(&message);
                }
            }
        }

        if !self.app.audio_ok {
            let now = Instant::now();
            let dt = (now - self.last_clock).as_secs_f64().min(0.1);
            self.last_clock = now;
            let (rate, playing) = {
                let eng = self.app.lock();
                (eng.mix_rate, eng.playing)
            };
            if playing {
                self.clock_carry += dt * rate as f64;
                let frames = self.clock_carry.floor() as usize;
                self.clock_carry -= frames as f64;
                if frames > 0 {
                    let need = frames * 2;
                    if self.silent_buf.len() < need {
                        self.silent_buf.resize(need, 0.0);
                    }
                    let mut eng = self.app.lock();
                    let started = Instant::now();
                    eng.render(&mut self.silent_buf[..need]);
                    eng.note_render_time(started.elapsed(), frames);
                }
            } else {
                self.clock_carry = 0.0;
                self.app.lock().idle_meter_tick();
            }
        }

        audio_changed
            || io_changed
            || upd_changed
            || mcp_changed
            || ai_changed
            || self.app.ai_state.busy
            || self.app.ai_state.scanning
            || had_midi
            || export_finished
            || rec_changed
            || midi_rescan_handled
    }

    fn sync_shadow(&mut self, ctx: &egui::Context, force: bool) {
        if force {
            let mut eng = self.app.lock();
            eng.publish_telemetry();
            let serial = eng.module.edit_serial();
            if serial != self.shadow_serial {
                self.render_eng.module = eng.module.clone().into();
                self.shadow_serial = serial;
            }
        }
        if let Some(rx) = self.telemetry_rx.as_mut() {
            // The Visualizer Lab is normally shown as a floating dialog over
            // the current screen, so the active screen alone is not enough to
            // know whether the scope/spectrum ring buffers are being watched.
            let vis_dialog_open = self.app.dialog.is_none()
                && self.app.help.overlay.is_none()
                && ctx
                    .data(|d| {
                        d.get_temp::<bool>(egui::Id::unique(super::dialogs::VIS_DIALOG_OPEN_ID))
                    })
                    .unwrap_or(false);
            let vis_needed =
                vis_telemetry_needed(self.app.screen, self.app.deck_spectrum, vis_dialog_open);
            rx.set_vis_wanted(vis_needed);
            rx.apply_to(&mut self.render_eng);
        }
    }

    fn save_exit_state(&mut self) {
        if let Some(mut bridge) = self.app.mcp_bridge.take() {
            bridge.shutdown();
        }
        self.app.autosave_finish();
        if let Some(path) = settings::Settings::default_path() {
            let (ww, wh) = self.last_window_size;
            settings::update(&path, |s| {
                if ww > 0 && wh > 0 {
                    s.window_size = Some((ww as u32, wh as u32));
                }
                s.last_folder = Some(self.app.last_dir.clone());
                s.integer_scale = Some(self.app.integer_scale);
                s.reduced_motion = Some(self.app.reduced_motion);
                s.show_welcome = Some(self.app.show_welcome);
                s.check_updates = Some(self.app.check_updates_enabled);
                s.last_update_check = self.app.last_update_check;
                s.last_update_tag = self.app.last_update_tag.clone();
                s.recent_projects = self.app.recent_projects.clone();
                s.panel_layout = self.panel_layout;
            });
        }
    }
}

impl eframe::App for LoomTrakStudioShell {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx_owned = ui.ctx().clone();
        let ctx: &egui::Context = &ctx_owned;
        let win_rect = ctx.viewport_rect();
        let lw = win_rect.width().round().max(0.0) as usize;
        let lh = win_rect.height().round().max(0.0) as usize;
        if lw > 0 && lh > 0 {
            // ViewportBuilder::with_inner_size expects logical points, not physical pixels.
            self.last_window_size = (lw, lh);
        }

        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            if self.app.handle_window_close_request() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            } else {
                self.allow_close = true;
            }
        }
        if self.app.quit && !self.allow_close {
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        let hovered_files_count = ctx.input(|i| i.raw.hovered_files.len());
        if hovered_files_count > 0 {
            self.app.set_status(format!(
                "Drop {} file{} to import",
                hovered_files_count,
                if hovered_files_count == 1 { "" } else { "s" }
            ));
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        let had_drop = !dropped.is_empty();
        if had_drop {
            self.app.handle_dropped_files(dropped);
        }

        let (shift, ctrl, alt, text_chars, paste_chars, mut keys, held, scrolled) =
            ctx.input(|i| {
                let shift = i.modifiers.shift;
                let ctrl = i.modifiers.ctrl || i.modifiers.command;
                let alt = i.modifiers.alt;
                let mut text_chars = Vec::new();
                let mut paste_chars = Vec::new();
                let mut keys = Vec::new();
                let mut scrolled = false;
                for ev in &i.events {
                    match ev {
                        egui::Event::Text(s) => text_chars.extend(s.chars()),
                        egui::Event::Paste(s) => paste_chars.extend(s.chars()),
                        egui::Event::Key {
                            key,
                            pressed: true,
                            repeat: false,
                            ..
                        } => {
                            if let Some(k) = from_egui_key(*key) {
                                keys.push(k);
                            }
                        }
                        egui::Event::MouseWheel { .. } => {
                            scrolled = true;
                        }
                        _ => {}
                    }
                }
                let held: Vec<Key> = i
                    .keys_down
                    .iter()
                    .copied()
                    .filter_map(from_egui_key)
                    .collect();
                (
                    shift,
                    ctrl,
                    alt,
                    text_chars,
                    paste_chars,
                    keys,
                    held,
                    scrolled,
                )
            });

        keys.extend(self.app.poll_key_repeat(&held, Instant::now()));
        let rt_changed = self.poll_runtime();
        let had_text = !text_chars.is_empty() || !paste_chars.is_empty();
        let text_edit_focused = ctx.egui_wants_keyboard_input();
        let fx_value_popover_open = matches!(self.app.screen, Screen::Pattern | Screen::Arranger)
            && self.app.dialog.is_none()
            && self.app.help.overlay.is_none()
            && ctx
                .data(|d| {
                    d.get_temp::<bool>(egui::Id::unique(
                        super::channel_header::FX_VALUE_POPOVER_OPEN_ID,
                    ))
                })
                .unwrap_or(false);
        let vis_dialog_open = self.app.dialog.is_none()
            && self.app.help.overlay.is_none()
            && ctx
                .data(|d| d.get_temp::<bool>(egui::Id::unique(super::dialogs::VIS_DIALOG_OPEN_ID)))
                .unwrap_or(false);
        let manual_dialog_open = self.app.dialog.is_none()
            && self.app.help.overlay.is_none()
            && ctx
                .data(|d| {
                    d.get_temp::<bool>(egui::Id::unique(super::dialogs::MANUAL_DIALOG_OPEN_ID))
                })
                .unwrap_or(false);
        // Ctrl+K toggles the floating Visualizer Lab dialog instead of switching tabs.
        let mut keys = keys;
        if ctrl
            && !shift
            && !alt
            && self.app.dialog.is_none()
            && self.app.help.overlay.is_none()
            && !text_edit_focused
            && keys.contains(&Key::K)
        {
            let vis_id = egui::Id::unique(super::dialogs::VIS_DIALOG_OPEN_ID);
            let manual_id = egui::Id::unique(super::dialogs::MANUAL_DIALOG_OPEN_ID);
            ctx.data_mut(|d| {
                d.insert_temp(vis_id, !vis_dialog_open);
                if !vis_dialog_open {
                    d.remove::<bool>(manual_id);
                }
            });
            keys.retain(|k| *k != Key::K);
        }
        // Allow AltGr characters (Ctrl+Alt on Windows/X11 layouts) through as text,
        // and never block explicit clipboard paste events because Ctrl is held.
        if !text_edit_focused && !fx_value_popover_open && !vis_dialog_open && !manual_dialog_open {
            if !text_chars.is_empty() && (!ctrl || alt) {
                self.app.handle_text_chars(&text_chars);
            }
            if !paste_chars.is_empty() {
                self.app.handle_text_chars(&paste_chars);
            }
        }

        self.app.mouse_ctrl = ctrl;
        self.app.update_preview_hold(&held);
        if fx_value_popover_open || manual_dialog_open {
            // Let the popover / MANUAL dialog own Escape/Enter without firing
            // editor shortcuts or stopping playback behind it.
        } else if vis_dialog_open {
            // Allow basic transport controls while watching the Visualizer dialog,
            // keeping Escape strictly for closing the dialog.
            let forward: Vec<Key> = keys
                .iter()
                .copied()
                .filter(|k| matches!(k, Key::Space | Key::F5 | Key::F6 | Key::F7 | Key::F8))
                .collect();
            if !forward.is_empty() {
                self.app.handle_keys(&forward, shift, ctrl);
            }
        } else if text_edit_focused {
            // While an egui TextEdit owns keyboard input, keep editing shortcuts
            // (Ctrl+A/C/X/V/Z/Y, arrows, Backspace/Delete, Home/End) inside the widget
            // and forward only Escape so edits never double-fire global tracker actions.
            let forward: Vec<Key> = keys.iter().copied().filter(|k| *k == Key::Escape).collect();
            if !forward.is_empty() {
                self.app.handle_keys(&forward, shift, ctrl);
            }
        } else {
            self.app.handle_keys(&keys, shift, ctrl);
        }
        self.sync_shadow(
            ctx,
            rt_changed || had_drop || had_text || !keys.is_empty() || scrolled,
        );
        self.app.update_visuals_from(&self.render_eng);
        self.app.hover_hint = None;
        self.app.hover_action = None;
        let ui_mutated = super::shell::draw_native_shell(ui, &mut self.app, &self.render_eng);
        if ui_mutated {
            self.sync_shadow(ctx, true);
        }
        if self.app.quit && !self.allow_close {
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        let playing = self.render_eng.playing && !self.render_eng.paused;
        self.panel_layout = super::shell::load_panel_layout(ctx);
        let animating = playing
            || self.app.wav_export.is_some()
            || self.app.export_studio_job.is_some()
            || self.app.mcp_busy()
            || self.app.preview_active
            || self.app.sample_preview_active
            || self.app.pattern_preview_active
            || self.app.slice_preview.is_some()
            || self.app.fx_assist_preview_active
            || self.app.fx_assist_preview_deadline.is_some()
            || self.render_eng.is_animating()
            || self
                .app
                .status
                .as_ref()
                .is_some_and(|(_, t)| t.elapsed() < Duration::from_secs(4))
            || (!self.app.reduced_motion
                && crate::ui::title_marquee_active(&self.render_eng.module))
            || (!self.app.reduced_motion
                && self.app.screen == Screen::Grid
                && self.app.grid_setup_visible(&self.render_eng.module)
                && matches!(
                    self.app.hover_action,
                    Some(
                        crate::ui::app::Action::GridRecordAudio
                            | crate::ui::app::Action::GridSliceSelected
                            | crate::ui::app::Action::GridCreateLoom3Acid
                            | crate::ui::app::Action::GridCreateLoom3Preset(_)
                            | crate::ui::app::Action::GridCreateSidKit(_)
                            | crate::ui::app::Action::GridCreateKit(_)
                    )
                ));
        if playing || animating || ui_mutated {
            // Sync repaints straight to display vsync for silky-smooth playhead scrolling & scopes.
            ctx.request_repaint();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_exit_state();
    }
}

pub fn run_eframe(app: App, mute_midi: bool, default_window: (f32, f32)) -> Result<(), String> {
    let mut vp = egui::ViewportBuilder::default()
        .with_title("LoomTrak Studio - Retro Tracker")
        .with_app_id("loomtrak-studio")
        .with_inner_size([default_window.0, default_window.1])
        .with_min_inner_size([640.0, 360.0]);
    if let Some(icon) = load_window_icon() {
        vp = vp.with_icon(Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport: vp,
        ..Default::default()
    };
    eframe::run_native(
        "LoomTrak Studio",
        options,
        Box::new(move |cc| {
            super::theme::install_fonts(&cc.egui_ctx);
            let saved_layout = settings::Settings::load_default().panel_layout;
            super::shell::store_panel_layout(&cc.egui_ctx, saved_layout);
            if let Some(bridge) = &app.mcp_bridge {
                let wake_ctx = cc.egui_ctx.clone();
                bridge.set_waker(move || wake_ctx.request_repaint());
            }
            Ok(Box::new(LoomTrakStudioShell::new(app, mute_midi)))
        }),
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vis_telemetry_stays_enabled_while_vis_dialog_is_open() {
        // Regression: the VIS dialog overlays whichever screen is active, so
        // screens without scopes (Instrument, Grid, …) must still publish the
        // visualizer ring buffers while the dialog is open.
        for screen in [
            Screen::Instrument,
            Screen::Sample,
            Screen::Orders,
            Screen::Grid,
            Screen::Jam,
            Screen::Export,
            Screen::Help,
            Screen::Tutorial,
        ] {
            assert!(!vis_telemetry_needed(screen, false, false));
            assert!(vis_telemetry_needed(screen, false, true));
        }
        assert!(vis_telemetry_needed(Screen::Pattern, false, false));
        assert!(vis_telemetry_needed(Screen::Arranger, false, false));
        assert!(vis_telemetry_needed(Screen::Visualizer, false, false));
        assert!(vis_telemetry_needed(Screen::Grid, true, false));
    }
}
