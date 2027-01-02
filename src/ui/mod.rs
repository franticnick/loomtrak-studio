//! GUI entry point, argument parsing and backend launch (`eframe`/`egui` GPU).

pub mod app;
pub mod context_help;
pub mod fb;
pub mod fx_assist;
pub mod grid_icons;
pub mod icon;
pub mod input;
pub mod key;
pub mod layout;
pub mod pattern_tools;
pub mod settings;
pub mod shared;
pub mod sound_lab;
pub mod theme;
pub mod tutorial;
pub mod visualizer;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::audio;
use crate::engine::Engine;
use crate::model::Module;

use app::{App, ConfirmAction, Dialog, FileMode, Screen};
use fb::{SCREEN_H, SCREEN_W};

pub fn run_gui(args: Vec<String>) -> Result<(), String> {
    let mut screen_override: Option<Screen> = None;
    let mut mute_audio = false;
    let mut mute_midi = false;
    let mut audio_device: Option<String> = None;
    let mut module_path: Option<PathBuf> = None;
    let mut dialog_override: Option<String> = None;
    let mut theme_override: Option<theme::Theme> = None;
    let mut integer_scale = false;
    let mut reduced_motion = false;
    let mut initial_scale: u32 = if cfg!(any(
        target_os = "macos",
        all(target_os = "linux", target_arch = "aarch64")
    )) {
        1
    } else {
        2
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--screen" => {
                i += 1;
                if i >= args.len() {
                    return Err(
                        "--screen needs a value (pattern|instrument|sample|orders|arranger|grid|jam|help|tutorial|vis)".into(),
                    );
                }
                screen_override = Some(parse_screen(&args[i])?);
            }
            "--mute-audio" => mute_audio = true,
            "--device" => {
                i += 1;
                if i >= args.len() {
                    return Err("--device needs an audio output device name".into());
                }
                audio_device = Some(args[i].clone());
            }
            "--no-midi" => mute_midi = true,
            "--integer-scale" => integer_scale = true,
            "--reduced-motion" => reduced_motion = true,
            "--scale" => {
                i += 1;
                if i >= args.len() {
                    return Err("--scale needs a value (1, 2, or 3)".into());
                }
                initial_scale = match args[i].as_str() {
                    "1" | "x1" | "X1" => 1,
                    "2" | "x2" | "X2" => 2,
                    "3" | "x3" | "X3" => 3,
                    other => {
                        return Err(format!(
                            "unknown --scale value '{other}' (use 1, 2, or 3; the window is freely resizable)"
                        ))
                    }
                };
            }
            "--dialog" => {
                i += 1;
                if i >= args.len() {
                    return Err(
                        "--dialog needs a value (open|save|project|export|import|message|confirm|prompt|fxassist|tools|soundlab|lanepicker|info|songlist|audio|notes|audiodevices|record|render|slice|sidkit|midi|analysis|route|routing|help|welcome|ai|aisettings)"
                            .into(),
                    );
                }
                dialog_override = Some(args[i].clone());
            }
            "--theme" => {
                i += 1;
                if i >= args.len() {
                    let names: Vec<&str> = theme::Theme::all().iter().map(|t| t.slug()).collect();
                    return Err(format!("--theme needs a value ({})", names.join(", ")));
                }
                theme_override = Some(theme::Theme::parse(&args[i]).ok_or_else(|| {
                    let names: Vec<&str> = theme::Theme::all().iter().map(|t| t.slug()).collect();
                    format!(
                        "unknown --theme value '{}' (use: {})",
                        args[i],
                        names.join(", ")
                    )
                })?);
            }
            "--help" | "-h" => {
                println!("usage: loomtrak-studio [--screen NAME] [--dialog NAME] [--theme NAME] [--mute-audio] [--device NAME] [--no-midi] [--scale 1|2|3] [--integer-scale] [--reduced-motion] [FILE.xm|FILE.mod|FILE.s3m|FILE.it|FILE.sid|FILE.ltstudio]");
                return Ok(());
            }
            other if other.starts_with('-') => {
                return Err(format!(
                    "unknown option {other} (try: loomtrak-studio --help)"
                ));
            }
            other => {
                if module_path.is_some() {
                    return Err("multiple module files given".into());
                }
                module_path = Some(PathBuf::from(other));
            }
        }
        i += 1;
    }

    let mut startup_message: Option<String> = None;
    let mut startup_import_notes: Vec<String> = Vec::new();
    let module: Module = if let Some(path) = &module_path {
        match crate::load_module_with_notes(path) {
            Ok((m, notes)) => {
                startup_import_notes = notes;
                m
            }
            Err(e) => {
                let msg = format!(
                    "Could not load {}: {e}. Loaded built-in demo instead.",
                    path.display()
                );
                eprintln!("loomtrak-studio: {msg}");
                startup_message = Some(msg);
                app::startup_module()
            }
        }
    } else {
        app::startup_module()
    };

    let engine = Arc::new(Mutex::new(Engine::new(module, 44100)));

    let settings = settings::Settings::load_default();
    if !integer_scale {
        integer_scale = settings.integer_scale.unwrap_or(false);
    }
    if !reduced_motion {
        reduced_motion = settings.reduced_motion.unwrap_or(false);
    }
    if audio_device.is_none() {
        audio_device = settings.audio_device.clone();
    }
    let audio = if mute_audio {
        audio::Audio::muted(Arc::clone(&engine))
    } else {
        let audio = audio::Audio::start(Arc::clone(&engine), audio_device, settings.audio_buffer);
        if let Some(e) = audio.last_error() {
            eprintln!(
                "loomtrak-studio: audio output unavailable ({e}); running in silent clock mode"
            );
        }
        audio
    };

    let mut app = App::new(
        Arc::clone(&engine),
        audio.is_live(),
        audio.label(),
        module_path.as_deref(),
    );
    app.audio = audio;
    app.import_notes = startup_import_notes;
    app.async_io = true;
    app.integer_scale = integer_scale;
    app.reduced_motion = reduced_motion;
    app.midi_record_offset_ms = settings.midi_latency_ms.unwrap_or(0).clamp(
        -app::App::MIDI_RECORD_OFFSET_LIMIT,
        app::App::MIDI_RECORD_OFFSET_LIMIT,
    );
    app.settings_path = settings::Settings::default_path();
    app.input_audio_device = settings.input_audio_device.clone();
    app.show_welcome = settings.show_welcome.unwrap_or(true);
    app.check_updates_enabled = settings.check_updates.unwrap_or(true);
    app.last_update_check = settings.last_update_check;
    app.last_update_tag = settings.last_update_tag.clone();
    app.recent_projects = settings.recent_projects.clone();
    app.autosave_path = crate::project::autosave_path_for_pid(std::process::id());
    let has_recovery = app.prompt_autosave_recovery();
    if module_path.is_none() && (app.show_welcome || has_recovery) {
        app.dialog = Some(app::Dialog::Welcome);
    }
    if app.check_updates_enabled {
        app.maybe_auto_update_check();
    }
    if let Ok(bridge) = crate::mcp_bridge::start_bridge() {
        app.mcp_bridge = Some(bridge);
    }
    if module_path.is_none() {
        if let Some(folder) = settings.last_folder.clone().filter(|p| p.is_dir()) {
            app.last_dir = folder;
        }
    }
    if let Some(theme) = theme_override {
        app.theme = theme;
    }
    app.theme_config_path = theme::config_path();
    app.bookmarks = settings.bookmarks.clone();
    if theme_override.is_none() {
        if let Some(saved) = theme::load_saved() {
            app.theme = saved;
        }
    }
    if let Some(scr) = screen_override {
        app.screen = scr;
    }
    if let Some(msg) = startup_message {
        app.set_status(msg);
    } else if let Some(path) = &module_path {
        let name = app.lock().module.name.clone();
        let folder = match app.song_folder_nav {
            Some((idx, total)) if total > 1 => format!(" ({}/{} in folder)", idx + 1, total),
            _ => String::new(),
        };
        let notes = if app.import_notes.is_empty() {
            String::new()
        } else {
            format!(
                " ({} import note(s) - Song Info NOTES)",
                app.import_notes.len()
            )
        };
        app.set_status(format!(
            "Loaded {}{}{}",
            if name.is_empty() {
                path.display().to_string()
            } else {
                name
            },
            notes,
            folder
        ));
    } else {
        app.set_status("Welcome to LoomTrak Studio - press F1 for help, F5 to play");
    }

    if let Some(dlg) = dialog_override {
        match dlg.as_str() {
            "open" => app.open_file_browser(FileMode::OpenModule),
            "save" => app.open_file_browser(FileMode::SaveModule),
            "project" => app.open_file_browser(FileMode::SaveProject),
            "export" => app.open_file_browser(FileMode::ExportWav),
            "import" => {
                app.screen = Screen::Instrument;
                app.open_file_browser(FileMode::ImportSample);
            }
            "message" => {
                app.dialog = Some(Dialog::Message {
                    title: "Example message".into(),
                    lines: vec![
                        "This is a modal message dialog.".into(),
                        "Press Enter, Space or click OK to close it.".into(),
                    ],
                    error: false,
                });
            }
            "confirm" => {
                app.dialog = Some(Dialog::Confirm {
                    title: "Confirm action".into(),
                    message: "Discard unsaved changes and continue?".into(),
                    action: ConfirmAction::NewModule,
                });
            }
            "prompt" => app.open_rename_module(),
            "info" | "songinfo" => app.open_song_info(),
            "songlist" | "songs" => app.open_song_list(),
            "audio" | "audiomonitor" | "monitor" => app.open_audio_monitor(),
            "audiodevices" | "devices" => app.open_audio_devices(),
            "record" | "audiorecord" | "recording" => {
                app.screen = Screen::Sample;
                app.open_audio_record();
            }
            "render" | "bounce" | "resample" => {
                app.screen = Screen::Sample;
                app.open_sample_render();
            }
            "slice" | "sampleslice" | "slice-sample" => {
                app.screen = Screen::Sample;
                app.open_sample_slice();
            }
            "sidkit" | "sid-kit" | "grid-sid" | "gridsid" => {
                app.screen = Screen::Grid;
                app.grid.setup_mode = true;
                app.open_grid_sid_picker();
            }
            "midi" | "midiexport" | "midi-export" => {
                app.screen = Screen::Orders;
                app.open_midi_export();
            }
            "route" | "routing" | "buses" | "automation" | "macros" => {
                app.open_routing();
                let tab = match dlg.as_str() {
                    "buses" => 1,
                    "automation" => 2,
                    "macros" => 3,
                    _ => 0,
                };
                if tab != 0 {
                    app.routing_tab(tab);
                }
            }
            "analysis" | "analyze" | "mixanalysis" | "mix-analysis" => {
                app.screen = Screen::Orders;
                app.open_mix_analysis();
                app.wait_for_mix_analysis();
            }
            "masterfx" | "master-fx" | "mfx" => app.execute_action(app::Action::OpenMasterFx),
            "notes" | "importnotes" => app.open_import_notes(),
            "tools" | "patterntools" => {
                app.screen = Screen::Pattern;
                app.open_pattern_tools();
            }
            "soundlab" | "sound-lab" | "sound" => {
                app.screen = Screen::Instrument;
                app.open_sound_lab();
            }
            "fxassist" | "fx" => {
                app.screen = Screen::Pattern;
                app.open_fx_assist();
                if let Some(Dialog::FxAssist(st)) = app.dialog.as_mut() {
                    if let Some(idx) = fx_assist::def_index("0") {
                        st.select_def(idx);
                    }
                }
            }
            "lanepicker" | "lane" => {
                app.screen = Screen::Arranger;
                app.open_lane_picker();
            }
            "help" | "contexthelp" | "context-help" => app.open_context_help(),
            "welcome" => app.open_welcome(),
            "ai" | "aiassist" | "ai-assist" => {
                app.ai_set_tab(app::AiTab::Chat);
                app.open_ai_assist();
            }
            "aisettings" | "ai-settings" => {
                app.ai_set_tab(app::AiTab::Settings);
                app.open_ai_assist();
            }
            other => return Err(format!("unknown --dialog value '{other}'")),
        }
    }

    let default_window = (
        (SCREEN_W as u32 * initial_scale),
        (SCREEN_H as u32 * initial_scale),
    );
    let restored = settings.window_size_or((640, 360), default_window);
    crate::ui_gpu::host::run_eframe(app, mute_midi, (restored.0 as f32, restored.1 as f32))
}

/// Whether the top-bar song title is wide enough to scroll as a marquee.
pub(crate) fn title_marquee_active(module: &Module) -> bool {
    let name: String = if !module.name.is_empty() {
        module.name.clone()
    } else if let Some(path) = &module.path {
        path.file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "untitled".into())
    } else {
        "untitled".into()
    };
    let width = name.chars().count() as i32 * 8 + if module.modified { 8 } else { 0 };
    width > 200
}

fn parse_screen(s: &str) -> Result<Screen, String> {
    match s.to_ascii_lowercase().as_str() {
        "pattern" | "pat" | "f2" => Ok(Screen::Pattern),
        "instrument" | "instruments" | "inst" | "ins" | "f3" => Ok(Screen::Instrument),
        "sample" | "samples" | "smp" => Ok(Screen::Sample),
        "orders" | "order" | "song" | "f12" => Ok(Screen::Orders),
        "arranger" | "arr" | "arrangement" => Ok(Screen::Arranger),
        "grid" | "step" | "seq" | "f4" => Ok(Screen::Grid),
        "jam" | "live" | "clips" => Ok(Screen::Jam),
        "export" | "bounce" => Ok(Screen::Export),
        "help" | "f1" => Ok(Screen::Help),
        "tutorial" | "guide" | "learn" | "academy" => Ok(Screen::Tutorial),
        "vis" | "visualizer" | "visualiser" | "scope" | "spectrum" => Ok(Screen::Visualizer),
        other => Err(format!(
            "unknown screen '{other}' (pattern|instrument|sample|orders|arranger|grid|jam|help|tutorial|vis)"
        )),
    }
}
