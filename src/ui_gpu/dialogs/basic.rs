//! Core, file, welcome, and song-info native `egui` dialogs.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use egui::{
    Align2, Color32, ColorImage, Pos2, Rect, Sense, Stroke, TextureHandle, TextureOptions, Vec2,
};

use crate::engine::Engine;
use crate::ui::app::{
    import_notes_lines, Action, App, Dialog, FileEntry, FileMode, FileState, ImportNotesState,
    SongListState, UpdateStatus, MAX_RECENT_PROJECTS, PROJECT_TEMPLATES,
};
use crate::ui::shared::source_format_label;
use crate::ui_gpu::theme::{font_mono, font_ui, font_ui_bold, mix, Palette, Tokens};
use crate::ui_gpu::widgets::{
    bevel_button, draw_icon, draw_mini_scope, icon_button, styled_button, BtnKind, VectorIcon,
};

use super::{
    show_modal_frame, sibling_pair_heights, store_sibling_pair_heights, PROMPT_FOCUS_INIT_ID,
};

const FILE_SEARCH_ID: &str = "lt_file_search";
const FILE_SEARCH_DIR_ID: &str = "lt_file_search_dir";
const FILE_SHOW_HIDDEN_ID: &str = "lt_file_show_hidden";
const FILE_META_CACHE_ID: &str = "lt_file_meta_cache";
const FILE_HIDDEN_CACHE_ID: &str = "lt_file_hidden_cache";
const SONGLIST_SEARCH_ID: &str = "lt_songlist_search";
const SONGLIST_SEARCH_DIR_ID: &str = "lt_songlist_search_dir";
const MAX_AUDITION_FILE_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone, Default)]
struct FileMetaCache {
    dir: PathBuf,
    entry_count: usize,
    show_hidden: bool,
    entries: HashMap<PathBuf, (String, String)>,
}

#[derive(Clone, Default)]
struct HiddenEntriesCache {
    dir: PathBuf,
    mode_tag: u8,
    entries: Vec<FileEntry>,
}

fn file_mode_tag(mode: FileMode) -> u8 {
    match mode {
        FileMode::OpenModule => 0,
        FileMode::ImportSid => 1,
        FileMode::SaveModule => 2,
        FileMode::SaveProject => 3,
        FileMode::ExportWav => 4,
        FileMode::ExportPatternWav => 5,
        FileMode::ExportMidi => 6,
        FileMode::ImportSample => 7,
        FileMode::SelectExportDir => 9,
    }
}

fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes}B")
    } else if b < MB {
        let v = b / KB;
        if v < 10.0 {
            format!("{v:.1}K")
        } else {
            format!("{v:.0}K")
        }
    } else if b < GB {
        let v = b / MB;
        if v < 10.0 {
            format!("{v:.1}M")
        } else {
            format!("{v:.0}M")
        }
    } else {
        format!("{:.1}G", b / GB)
    }
}

/// Convert a `SystemTime` to `YYYY-MM-DD` (UTC) using Howard Hinnant's civil-from-days formula.
fn format_system_date(time: SystemTime) -> String {
    let Ok(dur) = time.duration_since(UNIX_EPOCH) else {
        return "--".to_string();
    };
    let z = (dur.as_secs() / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}")
}

fn breadcrumb_segments(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut segs = Vec::new();
    let mut acc = PathBuf::new();
    for comp in dir.components() {
        match comp {
            Component::Prefix(p) => {
                acc.push(p.as_os_str());
                segs.push((p.as_os_str().to_string_lossy().into_owned(), acc.clone()));
            }
            Component::RootDir => {
                acc.push(comp.as_os_str());
                if segs.is_empty() {
                    segs.push(("/".to_string(), acc.clone()));
                } else if let Some(last) = segs.last_mut() {
                    last.1 = acc.clone();
                }
            }
            Component::Normal(n) => {
                acc.push(n);
                segs.push((n.to_string_lossy().into_owned(), acc.clone()));
            }
            _ => {}
        }
    }
    if segs.is_empty() {
        segs.push((dir.display().to_string(), dir.to_path_buf()));
    }
    segs
}

fn detect_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
}

fn detect_demos_dir() -> Option<PathBuf> {
    if let Ok(cwd) = std::env::current_dir() {
        let p = cwd.join("demos");
        if p.is_dir() {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let p = parent.join("demos");
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    None
}

fn audition_sample_file(app: &mut App, path: &Path, name: &str) {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return,
    };
    if meta.len() == 0 || meta.len() > MAX_AUDITION_FILE_BYTES {
        app.set_status("Preview skipped (file too large or empty)");
        return;
    }
    match crate::audiofile::load_audio_file(path) {
        Ok(audio) => {
            let sample = crate::audiofile::audio_to_sample(&audio, name);
            app.lock().preview_raw_sample(sample, 48);
        }
        Err(err) => {
            app.set_status(format!("Preview unavailable: {err}"));
        }
    }
}

fn read_hidden_entries(dir: &Path, mode: FileMode) -> Vec<FileEntry> {
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.starts_with('.') || name == "." || name == ".." {
                continue;
            }
            let path = e.path();
            if path.is_dir() {
                dirs.push(FileEntry {
                    name,
                    path,
                    is_dir: true,
                });
            } else if App::file_matches_mode(mode, &name) {
                files.push(FileEntry {
                    name,
                    path,
                    is_dir: false,
                });
            }
        }
    }
    dirs.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    files.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    dirs.extend(files);
    dirs
}

fn draw_search_box(
    ui: &mut egui::Ui,
    id_salt: &str,
    query: &mut String,
    hint: &str,
    width: f32,
    height: f32,
    mono_fs: f32,
    pal: &Palette,
) -> bool {
    let mut changed = false;
    egui::Frame::NONE
        .fill(pal.scope_bg)
        .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
        .inner_margin(egui::Margin::symmetric(4, 0))
        .show(ui, |ui| {
            ui.set_width((width - 8.0).max(60.0));
            ui.set_height(height);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let (ir, _) =
                    ui.allocate_exact_size(Vec2::new(height - 4.0, height), Sense::hover());
                draw_icon(
                    ui.painter(),
                    ir.center(),
                    (height * 0.56).clamp(8.0, 12.0),
                    VectorIcon::Search,
                    if query.is_empty() {
                        pal.text_muted()
                    } else {
                        pal.lcyan
                    },
                );
                let clear_w = if query.is_empty() { 0.0 } else { height - 2.0 };
                let edit_w = (ui.available_width() - clear_w - 4.0).max(36.0);
                let resp = ui.add_sized(
                    Vec2::new(edit_w, height - 2.0),
                    egui::TextEdit::singleline(query)
                        .id(egui::Id::unique(id_salt))
                        .font(font_mono(mono_fs - 0.5))
                        .hint_text(hint)
                        .frame(egui::Frame::NONE),
                );
                if resp.changed() {
                    changed = true;
                }
                if !query.is_empty() {
                    let (cr, cresp) =
                        ui.allocate_exact_size(Vec2::new(height - 4.0, height), Sense::click());
                    draw_icon(
                        ui.painter(),
                        cr.center(),
                        (height * 0.48).clamp(7.0, 10.0),
                        VectorIcon::Close,
                        if cresp.hovered() {
                            pal.yellow
                        } else {
                            pal.text_muted()
                        },
                    );
                    if cresp.clicked() {
                        query.clear();
                        changed = true;
                    }
                }
            });
        });
    changed
}

fn file_mode_title(mode: FileMode) -> &'static str {
    match mode {
        FileMode::OpenModule => "OPEN MODULE / PROJECT",
        FileMode::ImportSid => "IMPORT C64 SID FILE",
        FileMode::SaveModule => "SAVE SONG",
        FileMode::SaveProject => "SAVE LOOMTRAK STUDIO PROJECT",
        FileMode::ExportWav => "EXPORT SONG TO WAV",
        FileMode::ExportPatternWav => "EXPORT CURRENT PATTERN TO WAV",
        FileMode::ExportMidi => "EXPORT MIDI FILE",
        FileMode::ImportSample => "IMPORT AUDIO SAMPLE",
        FileMode::SelectExportDir => "SELECT EXPORT FOLDER",
    }
}

fn logo_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let key = egui::Id::unique("lt_welcome_logo_tex");
    if let Some(tex) = ctx.data(|d| d.get_temp::<TextureHandle>(key)) {
        return Some(tex);
    }
    let pixels = crate::ui::icon::pixels_32().ok()?;
    let mut rgba = Vec::with_capacity(32 * 32 * 4);
    for argb in pixels {
        let a = ((argb >> 24) & 0xFF) as u8;
        let r = ((argb >> 16) & 0xFF) as u8;
        let g = ((argb >> 8) & 0xFF) as u8;
        let b = (argb & 0xFF) as u8;
        rgba.extend_from_slice(&[r, g, b, a]);
    }
    let img = ColorImage::from_rgba_unmultiplied([32, 32], &rgba);
    let tex = ctx.load_texture("lt_welcome_logo", img, TextureOptions::NEAREST);
    ctx.data_mut(|d| d.insert_temp(key, tex.clone()));
    Some(tex)
}

pub(super) fn draw_message(
    ctx: &egui::Context,
    title: &str,
    lines: &[String],
    error: bool,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (11.0 * sc).clamp(9.5, 13.5);
    let bh = (22.0 * sc).round();
    let vis_lines = lines
        .iter()
        .map(|l| (l.chars().count() / 58) + 1)
        .sum::<usize>()
        .clamp(1, 8);
    let scroll_h = (vis_lines as f32 * (fs + 5.0)).clamp(24.0 * sc, 130.0 * sc);
    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_msg",
        title,
        Vec2::new(480.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            egui::ScrollArea::vertical()
                .id_salt("lt_msg_scroll")
                .max_height(scroll_h)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    for line in lines {
                        ui.label(egui::RichText::new(line).font(font_ui(fs)).color(if error {
                            pal.lred
                        } else {
                            pal.white
                        }));
                    }
                });
            ui.add_space(10.0);
            ui.vertical_centered(|ui| {
                if styled_button(
                    ui,
                    "OK",
                    BtnKind::Primary,
                    pal,
                    Vec2::new(84.0 * sc, bh),
                    fs,
                )
                .clicked()
                {
                    *act = Some(Action::DialogOk);
                }
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::DialogOk);
    }
    false
}

pub(super) fn draw_confirm(
    ctx: &egui::Context,
    title: &str,
    message: &str,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (11.0 * sc).clamp(9.5, 13.5);
    let bh = (22.0 * sc).round();
    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_confirm",
        title,
        Vec2::new(440.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add(
                egui::Label::new(
                    egui::RichText::new(message)
                        .font(font_ui(fs))
                        .color(pal.white),
                )
                .wrap(),
            );
            ui.add_space(10.0);
            let gap = (10.0 * sc).round();
            let avail_w = ui.available_width();
            let bw = ((avail_w - gap) * 0.5).floor().max(90.0);
            let last_bw = (avail_w - bw - gap).max(bw);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if styled_button(ui, "Yes", BtnKind::Primary, pal, Vec2::new(bw, bh), fs).clicked()
                {
                    *act = Some(Action::ConfirmYes);
                }
                ui.add_space(gap);
                if styled_button(
                    ui,
                    "No",
                    BtnKind::Secondary,
                    pal,
                    Vec2::new(last_bw, bh),
                    fs,
                )
                .clicked()
                {
                    *act = Some(Action::ConfirmNo);
                }
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::ConfirmNo);
    }
    false
}

pub(super) fn draw_close_confirm(
    ctx: &egui::Context,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (11.0 * sc).clamp(9.5, 13.5);
    let bh = (24.0 * sc).round();
    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_close",
        "Unsaved changes",
        Vec2::new(460.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.label(
                egui::RichText::new("The current song has unsaved changes.")
                    .font(font_ui(fs))
                    .color(pal.white),
            );
            ui.label(
                egui::RichText::new("Save your changes before closing LoomTrak Studio?")
                    .font(font_ui(fs))
                    .color(pal.lgray),
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("S = Save & Close    D = Don't Save    Esc = Cancel")
                    .font(font_mono(fs - 0.8))
                    .color(pal.text_muted()),
            );
            ui.add_space(10.0);
            let gap = (8.0 * sc).round();
            let avail_w = ui.available_width();
            let bw = ((avail_w - gap * 2.0) / 3.0).floor().max(80.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                if styled_button(
                    ui,
                    "SAVE & CLOSE",
                    BtnKind::Primary,
                    pal,
                    Vec2::new(bw, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::CloseSave);
                }
                if styled_button(
                    ui,
                    "DON'T SAVE",
                    BtnKind::Secondary,
                    pal,
                    Vec2::new(bw, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::CloseDiscard);
                }
                let last_bw = (avail_w - bw * 2.0 - gap * 2.0).max(bw);
                if styled_button(
                    ui,
                    "CANCEL",
                    BtnKind::Secondary,
                    pal,
                    Vec2::new(last_bw, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::CloseCancel);
                }
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::CloseCancel);
    }
    false
}

pub(super) fn draw_drop_import(
    ctx: &egui::Context,
    paths: &[PathBuf],
    errors: &[String],
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (11.0 * sc).clamp(9.5, 13.5);
    let bh = (22.0 * sc).round();
    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_drop",
        "IMPORT DROPPED AUDIO",
        Vec2::new(490.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.label(
                egui::RichText::new(format!("{} audio files were dropped.", paths.len()))
                    .font(font_ui(fs))
                    .color(pal.white),
            );
            ui.label(
                egui::RichText::new("Import each file as a separate instrument, or group them into a new sidebar instrument group?")
                    .font(font_ui(fs - 0.5))
                    .color(pal.lgray),
            );
            if !errors.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!("{} error(s) skipped:", errors.len()))
                        .font(font_ui_bold(fs - 0.5))
                        .color(pal.lred),
                );
                egui::ScrollArea::vertical()
                    .id_salt("lt_drop_errs")
                    .max_height(64.0 * sc)
                    .show(ui, |ui| {
                        for err in errors {
                            ui.label(
                                egui::RichText::new(err)
                                    .font(font_mono((fs - 1.2).max(8.5)))
                                    .color(pal.lred),
                            );
                        }
                    });
            }
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("S / Enter = separately   G = grouped   Esc = cancel")
                    .font(font_mono(fs - 1.0))
                    .color(mix(pal.lblue, pal.lgray, 0.35)),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if bevel_button(
                    ui,
                    "SEPARATELY (S)",
                    pal,
                    true,
                    Some(pal.white),
                    None,
                    Vec2::new(144.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::DropImportSeparate);
                }
                if bevel_button(
                    ui,
                    "GROUPED (G)",
                    pal,
                    false,
                    Some(pal.yellow),
                    None,
                    Vec2::new(124.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::DropImportGrouped);
                }
                if bevel_button(
                    ui,
                    "CANCEL",
                    pal,
                    false,
                    None,
                    None,
                    Vec2::new(82.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::DropImportCancel);
                }
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::DropImportCancel);
    }
    false
}

pub(super) fn draw_prompt(
    ctx: &egui::Context,
    app: &mut App,
    title: &str,
    value: &str,
    help_text: &str,
    max_len: usize,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (11.0 * sc).clamp(9.5, 13.5);
    let bh = (22.0 * sc).round();
    let mut text = value.to_string();
    let mut dirty = false;
    let focus_init_id = egui::Id::unique(PROMPT_FOCUS_INIT_ID);

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_prompt",
        title,
        Vec2::new(460.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            let resp = ui.add_sized(
                Vec2::new(ui.available_width(), 24.0 * sc),
                egui::TextEdit::singleline(&mut text)
                    .font(font_mono(fs))
                    .char_limit(max_len),
            );
            if ctx.data(|d| d.get_temp::<bool>(focus_init_id)).is_none() {
                resp.request_focus();
                ctx.data_mut(|d| d.insert_temp(focus_init_id, true));
            }
            if resp.changed() {
                if let Some(Dialog::Prompt { value: v, .. }) = app.dialog.as_mut() {
                    *v = text.clone();
                    dirty = true;
                }
            }
            let enter = (resp.has_focus() || resp.lost_focus())
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if enter {
                *act = Some(Action::PromptOk);
                ctx.data_mut(|d| d.remove_temp::<bool>(focus_init_id));
            }
            ui.add_space(4.0);
            let meta = if help_text.is_empty() {
                format!("{}/{max_len} chars", text.chars().count())
            } else {
                format!("{}/{max_len} chars  -  {help_text}", text.chars().count())
            };
            ui.label(
                egui::RichText::new(meta)
                    .font(font_mono((fs - 1.2).max(8.5)))
                    .color(pal.dgray),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if bevel_button(
                        ui,
                        "Cancel",
                        pal,
                        false,
                        None,
                        None,
                        Vec2::new(84.0 * sc, bh),
                        fs,
                    )
                    .clicked()
                    {
                        *act = Some(Action::PromptCancel);
                        ctx.data_mut(|d| d.remove_temp::<bool>(focus_init_id));
                    }
                    if bevel_button(
                        ui,
                        "OK",
                        pal,
                        true,
                        Some(pal.yellow),
                        None,
                        Vec2::new(80.0 * sc, bh),
                        fs,
                    )
                    .clicked()
                    {
                        *act = Some(Action::PromptOk);
                        ctx.data_mut(|d| d.remove_temp::<bool>(focus_init_id));
                    }
                });
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        ctx.data_mut(|d| d.remove_temp::<bool>(focus_init_id));
        *act = Some(Action::PromptCancel);
    }
    dirty
}

pub(super) fn draw_file_browser(
    ctx: &egui::Context,
    app: &mut App,
    state: &FileState,
    project_dir: Option<&Path>,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let tok = Tokens::from_scale(sc);
    let fs = (10.5 * sc).clamp(9.0, 13.0);
    let mono_fs = (10.0 * sc).clamp(8.5, 12.0);
    let bh = (20.0 * sc).round();
    let row_h = tok.row_h;
    let mut dirty = false;
    let mut filename = state.filename.clone();
    let mut location = state.location.clone();
    let mut submit_loc = false;
    let mut cancel_loc = false;
    let mut nav_dir: Option<PathBuf> = None;
    let mut audition_req: Option<(PathBuf, String)> = None;
    let mut open_hidden: Option<PathBuf> = None;
    let mut set_filename_req: Option<String> = None;

    // Auto-clear search query whenever the active directory changes.
    let search_id = egui::Id::unique(FILE_SEARCH_ID);
    let search_dir_id = egui::Id::unique(FILE_SEARCH_DIR_ID);
    let prev_dir = ctx.data(|d| d.get_temp::<PathBuf>(search_dir_id));
    if prev_dir.as_deref() != Some(state.dir.as_path()) {
        ctx.data_mut(|d| {
            d.insert_temp(search_id, String::new());
            d.insert_temp(search_dir_id, state.dir.clone());
        });
    }
    let mut search_query = ctx
        .data(|d| d.get_temp::<String>(search_id))
        .unwrap_or_default();

    let hidden_id = egui::Id::unique(FILE_SHOW_HIDDEN_ID);
    let mut show_hidden = ctx.data(|d| d.get_temp::<bool>(hidden_id)).unwrap_or(false);

    let import_mode = state.mode == FileMode::ImportSample;
    let filename_mode = matches!(
        state.mode,
        FileMode::SaveModule
            | FileMode::SaveProject
            | FileMode::ExportWav
            | FileMode::ExportPatternWav
            | FileMode::ExportMidi
    );
    let title = if state.mode == FileMode::ImportSample && state.import_as_new {
        "IMPORT AUDIO AS NEW INSTRUMENTS"
    } else {
        file_mode_title(state.mode)
    };
    let confirm_label = match state.mode {
        FileMode::OpenModule => "Open",
        FileMode::ImportSid => "Import SID",
        FileMode::ImportSample => "Import",
        FileMode::SaveModule | FileMode::SaveProject => "Save",
        FileMode::ExportWav | FileMode::ExportPatternWav | FileMode::ExportMidi => "Export",
        FileMode::SelectExportDir => "Use Folder",
    };

    // Resolve hidden entries cache when `.*` is enabled.
    let mode_tag = file_mode_tag(state.mode);
    let hidden_cache_id = egui::Id::unique(FILE_HIDDEN_CACHE_ID);
    let hidden_entries: Vec<FileEntry> = if show_hidden {
        let cached = ctx.data(|d| d.get_temp::<HiddenEntriesCache>(hidden_cache_id));
        if let Some(c) = cached.filter(|c| c.dir == state.dir && c.mode_tag == mode_tag) {
            c.entries
        } else {
            let list = read_hidden_entries(&state.dir, state.mode);
            ctx.data_mut(|d| {
                d.insert_temp(
                    hidden_cache_id,
                    HiddenEntriesCache {
                        dir: state.dir.clone(),
                        mode_tag,
                        entries: list.clone(),
                    },
                );
            });
            list
        }
    } else {
        Vec::new()
    };

    // Resolve per-(dir, entry_count, show_hidden) file size & modified date cache.
    let meta_cache_id = egui::Id::unique(FILE_META_CACHE_ID);
    let meta_map: HashMap<PathBuf, (String, String)> = {
        let cached = ctx.data(|d| d.get_temp::<FileMetaCache>(meta_cache_id));
        if let Some(c) = cached.filter(|c| {
            c.dir == state.dir
                && c.entry_count == state.entries.len()
                && c.show_hidden == show_hidden
        }) {
            c.entries
        } else {
            let mut map = HashMap::with_capacity(state.entries.len() + hidden_entries.len());
            for entry in state.entries.iter().chain(hidden_entries.iter()) {
                if entry.name == ".." {
                    continue;
                }
                let val = if let Ok(md) = std::fs::metadata(&entry.path) {
                    let size_s = if entry.is_dir {
                        "--".to_string()
                    } else {
                        format_file_size(md.len())
                    };
                    let date_s = md
                        .modified()
                        .map(format_system_date)
                        .unwrap_or_else(|_| "--".to_string());
                    (size_s, date_s)
                } else {
                    ("--".to_string(), "--".to_string())
                };
                map.insert(entry.path.clone(), val);
            }
            ctx.data_mut(|d| {
                d.insert_temp(
                    meta_cache_id,
                    FileMetaCache {
                        dir: state.dir.clone(),
                        entry_count: state.entries.len(),
                        show_hidden,
                        entries: map.clone(),
                    },
                );
            });
            map
        }
    };

    // Quick-jump targets.
    let home_target = detect_home_dir();
    let demos_target = detect_demos_dir();
    let project_target = project_dir
        .filter(|p| p.is_dir())
        .map(Path::to_path_buf)
        .or_else(|| {
            app.recent_projects
                .first()
                .and_then(|p| p.parent())
                .filter(|p| p.is_dir())
                .map(Path::to_path_buf)
        });
    let last_target =
        (app.last_dir.is_dir() && app.last_dir != state.dir).then(|| app.last_dir.clone());

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_file",
        title,
        Vec2::new(760.0 * sc, 456.0 * sc),
        pal,
        sc,
        true,
        true,
        |ui| {
            // Ctrl+L focuses editable path bar.
            if !state.location_focus
                && ui.input(|i| {
                    (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::L)
                })
            {
                *act = Some(Action::FileFocusLocation);
            }

            // Directory / clickable breadcrumb path bar + EditPencil button.
            ui.horizontal(|ui| {
                if state.location_focus {
                    ui.label(
                        egui::RichText::new("PATH")
                            .font(font_ui_bold(fs - 0.5))
                            .color(pal.yellow),
                    );
                    let resp = ui.add_sized(
                        Vec2::new(ui.available_width() - 4.0, bh),
                        egui::TextEdit::singleline(&mut location).font(font_mono(mono_fs)),
                    );
                    let loc_focus_id = egui::Id::unique("lt_file_loc_init");
                    if ctx.data(|d| d.get_temp::<bool>(loc_focus_id)).is_none() {
                        resp.request_focus();
                        ctx.data_mut(|d| d.insert_temp(loc_focus_id, true));
                    }
                    if resp.changed() {
                        if let Some(Dialog::File(fs_st)) = app.dialog.as_mut() {
                            fs_st.location = location.clone();
                            fs_st.location_cursor = fs_st.location.chars().count();
                            dirty = true;
                        }
                    }
                    if (resp.has_focus() || resp.lost_focus())
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        ctx.data_mut(|d| d.remove_temp::<bool>(loc_focus_id));
                        submit_loc = true;
                    } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        ctx.data_mut(|d| d.remove_temp::<bool>(loc_focus_id));
                        cancel_loc = true;
                    }
                } else {
                    ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique("lt_file_loc_init")));
                    let edit_w = (bh + 2.0).round();
                    let crumb_w = (ui.available_width() - edit_w - 6.0).max(80.0);
                    egui::Frame::NONE
                        .fill(pal.surface_inset())
                        .stroke(Stroke::new(1.0_f32, pal.border_subtle()))
                        .inner_margin(egui::Margin::symmetric(6, 0))
                        .show(ui, |ui| {
                            ui.set_width((crumb_w - 12.0).max(60.0));
                            ui.set_height(bh);
                            egui::ScrollArea::horizontal()
                                .id_salt("lt_file_breadcrumb")
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        let segs = breadcrumb_segments(&state.dir);
                                        let last_idx = segs.len().saturating_sub(1);
                                        for (si, (label, seg_path)) in segs.iter().enumerate() {
                                            if si > 0 && !(si == 1 && segs[0].0 == "/") {
                                                ui.label(
                                                    egui::RichText::new("/")
                                                        .font(font_mono(mono_fs - 0.5))
                                                        .color(pal.text_muted()),
                                                );
                                            }
                                            let is_last = si == last_idx;
                                            let col = if is_last { pal.lcyan } else { pal.lgray };
                                            let resp = ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(label)
                                                        .font(font_mono(mono_fs - 0.2))
                                                        .color(col),
                                                )
                                                .sense(Sense::click()),
                                            );
                                            if resp.hovered() {
                                                ui.painter().line_segment(
                                                    [
                                                        Pos2::new(
                                                            resp.rect.min.x,
                                                            resp.rect.max.y - 1.0,
                                                        ),
                                                        Pos2::new(
                                                            resp.rect.max.x,
                                                            resp.rect.max.y - 1.0,
                                                        ),
                                                    ],
                                                    Stroke::new(1.0_f32, pal.yellow),
                                                );
                                            }
                                            if resp.clicked() && !is_last {
                                                nav_dir = Some(seg_path.clone());
                                            }
                                        }
                                    });
                                });
                        });
                    if icon_button(
                        ui,
                        VectorIcon::EditPencil,
                        pal,
                        false,
                        Some(pal.lcyan),
                        None,
                        Vec2::new(edit_w, bh),
                    )
                    .on_hover_text("Edit path (Ctrl+L)")
                    .clicked()
                    {
                        *act = Some(Action::FileFocusLocation);
                    }
                }
            });

            ui.add_space(4.0);

            // Quick-jump chips (left) + inline Search/Filter box (right).
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let chip_h = (bh - 1.0).max(17.0);
                for (label, target) in [
                    ("Home", home_target.as_ref()),
                    ("Demos", demos_target.as_ref()),
                    ("Project", project_target.as_ref()),
                    ("Last", last_target.as_ref()),
                ] {
                    if let Some(dir) = target {
                        let is_here = dir == &state.dir;
                        let resp = bevel_button(
                            ui,
                            label,
                            pal,
                            is_here,
                            Some(if is_here { pal.yellow } else { pal.lcyan }),
                            None,
                            Vec2::new(0.0, chip_h),
                            fs - 1.2,
                        );
                        if resp.on_hover_text(dir.display().to_string()).clicked() && !is_here {
                            nav_dir = Some(dir.clone());
                        }
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let sw = (196.0 * sc).round();
                    if draw_search_box(
                        ui,
                        "lt_file_search_edit",
                        &mut search_query,
                        "Filter...",
                        sw,
                        chip_h,
                        mono_fs,
                        pal,
                    ) {
                        ctx.data_mut(|d| d.insert_temp(search_id, search_query.clone()));
                    }
                });
            });

            ui.add_space(4.0);

            // Build filtered visual list WITHOUT mutating `state.entries` indices.
            enum RowItem {
                Normal(usize),
                Hidden(FileEntry),
            }
            let q = search_query.trim().to_ascii_lowercase();
            let mut rows: Vec<RowItem> =
                Vec::with_capacity(state.entries.len() + hidden_entries.len());
            let mut total_items = 0usize;
            for (i, entry) in state.entries.iter().enumerate() {
                if entry.name == ".." {
                    if q.is_empty() {
                        rows.push(RowItem::Normal(i));
                    }
                    continue;
                }
                total_items += 1;
                if q.is_empty() || entry.name.to_ascii_lowercase().contains(&q) {
                    rows.push(RowItem::Normal(i));
                }
            }
            if show_hidden {
                for entry in &hidden_entries {
                    total_items += 1;
                    if q.is_empty() || entry.name.to_ascii_lowercase().contains(&q) {
                        rows.push(RowItem::Hidden(entry.clone()));
                    }
                }
            }
            let filtered_count = rows
                .iter()
                .filter(|r| !matches!(r, RowItem::Normal(i) if state.entries[*i].name == ".."))
                .count();

            // File list (left) + Bookmarks panel (right).
            let hdr_strip_h = (17.0 * sc).round();
            let list_h = if filename_mode || (import_mode && state.import_as_new) {
                252.0 * sc
            } else {
                280.0 * sc
            };
            let bm_w = (198.0 * sc).round();
            let list_w = (ui.available_width() - bm_w - 10.0).max(220.0);
            let col_date_w = (76.0 * sc).round();
            let col_size_w = (54.0 * sc).round();

            ui.horizontal_top(|ui| {
                // File list box (vertical layout so entries stack top-down, not left-to-right).
                ui.vertical(|ui| {
                    ui.set_width(list_w);
                    egui::Frame::NONE
                        .fill(pal.scope_bg)
                        .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                        .inner_margin(egui::Margin::same(2))
                        .show(ui, |ui| {
                            ui.set_width(list_w - 4.0);
                            ui.set_min_height(list_h + hdr_strip_h);
                            ui.set_max_height(list_h + hdr_strip_h);

                            // Column header strip: Name | Size | Modified.
                            let (hr, _) = ui.allocate_exact_size(
                                Vec2::new((ui.available_width() - 2.0).max(40.0), hdr_strip_h),
                                Sense::hover(),
                            );
                            let hp = ui.painter();
                            hp.rect_filled(hr, 0.0, mix(pal.panel_head, pal.scope_bg, 0.35));
                            hp.line_segment(
                                [
                                    Pos2::new(hr.min.x, hr.max.y - 0.5),
                                    Pos2::new(hr.max.x, hr.max.y - 0.5),
                                ],
                                Stroke::new(1.0_f32, pal.border_subtle()),
                            );
                            let name_hx =
                                hr.min.x + if import_mode { 28.0 * sc + 6.0 } else { 6.0 };
                            let mod_hx = hr.max.x - col_date_w - 6.0;
                            let size_hx = mod_hx - col_size_w - 4.0;
                            hp.text(
                                Pos2::new(name_hx, hr.center().y),
                                Align2::LEFT_CENTER,
                                "Name",
                                font_ui_bold(fs - 1.5),
                                pal.text_muted(),
                            );
                            hp.text(
                                Pos2::new(size_hx + col_size_w, hr.center().y),
                                Align2::RIGHT_CENTER,
                                "Size",
                                font_ui_bold(fs - 1.5),
                                pal.text_muted(),
                            );
                            hp.text(
                                Pos2::new(hr.max.x - 8.0, hr.center().y),
                                Align2::RIGHT_CENTER,
                                "Modified",
                                font_ui_bold(fs - 1.5),
                                pal.text_muted(),
                            );

                            egui::ScrollArea::vertical()
                                .id_salt("lt_file_entries")
                                .max_height(list_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    if rows.is_empty() {
                                        ui.add_space(8.0);
                                        let empty_msg = if !q.is_empty() {
                                            "  (no matching entries)"
                                        } else {
                                            "  (empty directory)"
                                        };
                                        ui.label(
                                            egui::RichText::new(empty_msg)
                                                .font(font_mono(mono_fs))
                                                .color(pal.text_muted()),
                                        );
                                    }
                                    for (vis_idx, row) in rows.iter().enumerate() {
                                        let (entry, normal_idx, sel, marked, is_hidden) = match row
                                        {
                                            RowItem::Normal(i) => {
                                                let e = &state.entries[*i];
                                                let s = *i == state.selected;
                                                let m = import_mode
                                                    && state
                                                        .marked
                                                        .get(*i)
                                                        .copied()
                                                        .unwrap_or(false);
                                                (e, Some(*i), s, m, false)
                                            }
                                            RowItem::Hidden(e) => (e, None, false, false, true),
                                        };
                                        let (rr, resp) = ui.allocate_exact_size(
                                            Vec2::new(
                                                (ui.available_width() - 4.0).max(40.0),
                                                row_h,
                                            ),
                                            Sense::click(),
                                        );
                                        let bg = if sel {
                                            pal.select_bg
                                        } else if marked {
                                            mix(pal.scope_bg, pal.blue, 0.42)
                                        } else if resp.hovered() {
                                            pal.btn_bg_hover
                                        } else if vis_idx % 2 == 0 {
                                            mix(pal.scope_bg, pal.panel_bg, 0.25)
                                        } else {
                                            pal.scope_bg
                                        };
                                        let p = ui.painter();
                                        p.rect_filled(rr, 0.0, bg);
                                        let mut tx = rr.min.x + 5.0;
                                        if import_mode {
                                            let m_lbl = if normal_idx.is_some() {
                                                if marked {
                                                    "[x]"
                                                } else {
                                                    "[ ]"
                                                }
                                            } else {
                                                "   "
                                            };
                                            let m_col = if marked {
                                                pal.lcyan
                                            } else if sel {
                                                pal.lgray
                                            } else {
                                                pal.text_muted()
                                            };
                                            p.text(
                                                Pos2::new(tx, rr.center().y),
                                                Align2::LEFT_CENTER,
                                                m_lbl,
                                                font_mono(mono_fs - 0.5),
                                                m_col,
                                            );
                                            tx += 28.0 * sc;
                                        }
                                        if entry.is_dir {
                                            let ic_sz = (row_h * 0.56).clamp(8.0, 12.0);
                                            let ic_col = if sel {
                                                pal.yellow
                                            } else if is_hidden {
                                                mix(pal.lcyan, pal.dgray, 0.4)
                                            } else {
                                                pal.lcyan
                                            };
                                            draw_icon(
                                                p,
                                                Pos2::new(tx + ic_sz * 0.5, rr.center().y),
                                                ic_sz,
                                                VectorIcon::Folder,
                                                ic_col,
                                            );
                                            tx += ic_sz + 5.0;
                                        }
                                        let fg = if sel {
                                            pal.yellow
                                        } else if marked && !entry.is_dir {
                                            pal.white
                                        } else if entry.is_dir {
                                            if is_hidden {
                                                mix(pal.lcyan, pal.dgray, 0.35)
                                            } else {
                                                pal.lcyan
                                            }
                                        } else if is_hidden {
                                            pal.text_muted()
                                        } else {
                                            pal.lgray
                                        };
                                        let mod_rx = rr.max.x - 6.0;
                                        let size_rx = mod_rx - col_date_w - 6.0;
                                        let name_max_x =
                                            (size_rx - col_size_w - 4.0).max(tx + 24.0);
                                        p.with_clip_rect(Rect::from_min_max(
                                            Pos2::new(tx, rr.min.y),
                                            Pos2::new(name_max_x, rr.max.y),
                                        ))
                                        .text(
                                            Pos2::new(tx, rr.center().y),
                                            Align2::LEFT_CENTER,
                                            &entry.name,
                                            font_mono(mono_fs),
                                            fg,
                                        );
                                        if let Some((sz, dt)) = meta_map.get(&entry.path) {
                                            let meta_col =
                                                if sel { pal.lgray } else { pal.text_muted() };
                                            p.text(
                                                Pos2::new(size_rx, rr.center().y),
                                                Align2::RIGHT_CENTER,
                                                sz,
                                                font_mono((mono_fs - 0.8).max(8.0)),
                                                meta_col,
                                            );
                                            p.text(
                                                Pos2::new(mod_rx, rr.center().y),
                                                Align2::RIGHT_CENTER,
                                                dt,
                                                font_mono((mono_fs - 0.8).max(8.0)),
                                                meta_col,
                                            );
                                        }

                                        if resp.double_clicked() {
                                            if let Some(i) = normal_idx {
                                                *act = Some(Action::FileEntry(i));
                                            } else if entry.is_dir {
                                                nav_dir = Some(entry.path.clone());
                                            } else if matches!(
                                                state.mode,
                                                FileMode::OpenModule | FileMode::ImportSid
                                            ) {
                                                open_hidden = Some(entry.path.clone());
                                            } else if filename_mode {
                                                set_filename_req = Some(entry.name.clone());
                                            }
                                        } else if resp.clicked() {
                                            if let Some(i) = normal_idx {
                                                let (shift, ctrl) = ui.input(|inp| {
                                                    (
                                                        inp.modifiers.shift,
                                                        inp.modifiers.ctrl || inp.modifiers.mac_cmd,
                                                    )
                                                });
                                                app.file_click_entry_modified(i, shift, ctrl);
                                                dirty = true;
                                                if import_mode && !entry.is_dir {
                                                    audition_req = Some((
                                                        entry.path.clone(),
                                                        entry.name.clone(),
                                                    ));
                                                }
                                            } else if entry.is_dir {
                                                nav_dir = Some(entry.path.clone());
                                            } else if import_mode {
                                                audition_req =
                                                    Some((entry.path.clone(), entry.name.clone()));
                                            } else if filename_mode {
                                                set_filename_req = Some(entry.name.clone());
                                            } else if matches!(
                                                state.mode,
                                                FileMode::OpenModule | FileMode::ImportSid
                                            ) {
                                                open_hidden = Some(entry.path.clone());
                                            }
                                        }
                                    }
                                });
                        });
                });

                // Bookmarks panel.
                ui.vertical(|ui| {
                    ui.set_width(bm_w);
                    egui::Frame::NONE
                        .fill(pal.scope_bg)
                        .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                        .inner_margin(egui::Margin::same(3))
                        .show(ui, |ui| {
                            ui.set_width(bm_w - 6.0);
                            ui.set_min_height(list_h + hdr_strip_h - 2.0);
                            ui.set_max_height(list_h + hdr_strip_h - 2.0);
                            let here_bm = app.bookmarks.iter().any(|p| p == &state.dir);
                            let bm_lbl = if here_bm {
                                "  BOOKMARKED [B]"
                            } else {
                                "  BOOKMARK DIR [B]"
                            };
                            let bm_resp = bevel_button(
                                ui,
                                bm_lbl,
                                pal,
                                here_bm,
                                Some(if here_bm { pal.yellow } else { pal.lgray }),
                                None,
                                Vec2::new(ui.available_width(), bh - 1.0),
                                fs - 1.3,
                            );
                            draw_icon(
                                ui.painter(),
                                Pos2::new(bm_resp.rect.min.x + 11.0 * sc, bm_resp.rect.center().y),
                                (bh * 0.56).clamp(8.0, 12.0),
                                if here_bm {
                                    VectorIcon::BookmarkStarFilled
                                } else {
                                    VectorIcon::BookmarkStar
                                },
                                if here_bm { pal.yellow } else { pal.lcyan },
                            );
                            if bm_resp.clicked() {
                                *act = Some(Action::FileBookmarkToggle);
                            }
                            ui.add_space(3.0);
                            egui::ScrollArea::vertical()
                                .id_salt("lt_file_bookmarks")
                                .max_height(list_h + hdr_strip_h - bh - 10.0)
                                .show(ui, |ui| {
                                    if app.bookmarks.is_empty() {
                                        ui.label(
                                            egui::RichText::new("No bookmarks")
                                                .font(font_ui(fs - 1.0))
                                                .color(pal.text_muted()),
                                        );
                                    }
                                    for (i, bm) in app.bookmarks.iter().enumerate() {
                                        let is_cur = bm == &state.dir;
                                        let name = bm
                                            .file_name()
                                            .map(|n| n.to_string_lossy().into_owned())
                                            .filter(|n| !n.is_empty())
                                            .unwrap_or_else(|| bm.display().to_string());
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 3.0;
                                            let go_w = (ui.available_width() - 22.0 * sc).max(60.0);
                                            if bevel_button(
                                                ui,
                                                &format!(
                                                    "{} {name}",
                                                    if is_cur { "*" } else { " " }
                                                ),
                                                pal,
                                                is_cur,
                                                Some(if is_cur { pal.yellow } else { pal.lgray }),
                                                None,
                                                Vec2::new(go_w, bh - 2.0),
                                                fs - 1.3,
                                            )
                                            .on_hover_text(bm.display().to_string())
                                            .clicked()
                                            {
                                                *act = Some(Action::FileBookmarkGo(i));
                                            }
                                            if icon_button(
                                                ui,
                                                VectorIcon::Close,
                                                pal,
                                                false,
                                                Some(pal.lred),
                                                None,
                                                Vec2::new(18.0 * sc, bh - 2.0),
                                            )
                                            .clicked()
                                            {
                                                *act = Some(Action::FileBookmarkRemove(i));
                                            }
                                        });
                                    }
                                });
                        });
                });
            });

            // Filename TextEdit (only in save/export filename mode).
            if filename_mode {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("File")
                            .font(font_ui_bold(fs - 0.5))
                            .color(pal.lblue),
                    );
                    let resp = ui.add_sized(
                        Vec2::new((ui.available_width() - 120.0 * sc).max(180.0), bh),
                        egui::TextEdit::singleline(&mut filename).font(font_mono(mono_fs)),
                    );
                    if resp.changed() {
                        if let Some(Dialog::File(fs_st)) = app.dialog.as_mut() {
                            fs_st.filename = filename.clone();
                            fs_st.filename_cursor = fs_st.filename.chars().count();
                            dirty = true;
                        }
                    }
                    if (resp.has_focus() || resp.lost_focus())
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        *act = Some(Action::FileConfirm);
                    }
                    ui.label(
                        egui::RichText::new("Tab: list/name")
                            .font(font_ui(fs - 1.2))
                            .color(pal.text_muted()),
                    );
                });
            }

            // GROUP IMPORTED toggle in new-instrument ImportSample mode.
            if import_mode && state.import_as_new {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let gl = if state.group_import {
                        "[x] GROUP IMPORTED"
                    } else {
                        "[ ] GROUP IMPORTED"
                    };
                    if bevel_button(
                        ui,
                        gl,
                        pal,
                        state.group_import,
                        Some(if state.group_import {
                            pal.yellow
                        } else {
                            pal.lgray
                        }),
                        None,
                        Vec2::new(168.0 * sc, bh),
                        fs - 0.8,
                    )
                    .clicked()
                    {
                        *act = Some(Action::FileToggleGroup);
                    }
                    ui.label(
                        egui::RichText::new("G toggles: group imported instruments in the sidebar")
                            .font(font_ui(fs - 1.2))
                            .color(pal.text_muted()),
                    );
                });
            }

            let marked_count = if import_mode {
                state
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(i, e)| !e.is_dir && state.marked.get(*i).copied().unwrap_or(false))
                    .count()
            } else {
                0
            };

            ui.add_space(3.0);
            if let Some(err) = &state.error {
                ui.label(
                    egui::RichText::new(err)
                        .font(font_mono(mono_fs - 0.5))
                        .color(pal.lred),
                );
            } else if state.location_focus {
                ui.label(
                    egui::RichText::new("Enter: go to path   Esc: cancel   Tab: next field")
                        .font(font_ui(fs - 1.2))
                        .color(pal.text_muted()),
                );
            } else {
                let hint = match state.mode {
                    FileMode::OpenModule => {
                        "Enter/click: open  Backspace: parent  Ctrl+L: path  B: bookmark  Esc: cancel".to_string()
                    }
                    FileMode::ImportSid => {
                        "Enter/click: import SID  Backspace: parent  Ctrl+L: path  B: bookmark  Esc: cancel".to_string()
                    }
                    FileMode::SelectExportDir => {
                        "Click folder: enter  Backspace: parent  Ctrl+L: path  Use Folder/Enter: select  Esc: cancel".to_string()
                    }
                    FileMode::ImportSample => {
                        if marked_count > 1 {
                            if state.import_as_new {
                                format!("{marked_count} files selected - Enter/Import adds each as a new instrument")
                            } else {
                                format!("{marked_count} files selected - Enter/Import adds them as samples")
                            }
                        } else if state.import_as_new {
                            "Click: audition/select  Dbl-click: import  Ctrl/Shift: multi  G: group  B: bookmark".to_string()
                        } else {
                            "Click: audition/select  Dbl-click: import  Ctrl/Shift: multi  B: bookmark".to_string()
                        }
                    }
                    _ => "Enter: save   click file: use name   Tab: focus   F9: load   Ctrl+L: path   B: bookmark".to_string(),
                };
                ui.label(
                    egui::RichText::new(hint)
                        .font(font_ui(fs - 1.2))
                        .color(pal.text_muted()),
                );
            }

            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if styled_button(
                    ui,
                    "Up",
                    BtnKind::Secondary,
                    pal,
                    Vec2::new(48.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::FileUp);
                }
                let hidden_btn = styled_button(
                    ui,
                    ".*",
                    if show_hidden {
                        BtnKind::ToggleOn
                    } else {
                        BtnKind::Secondary
                    },
                    pal,
                    Vec2::new(34.0 * sc, bh),
                    fs - 0.5,
                );
                if hidden_btn.on_hover_text("Show/hide dotfiles").clicked() {
                    show_hidden = !show_hidden;
                    ctx.data_mut(|d| {
                        d.insert_temp(hidden_id, show_hidden);
                        d.remove_temp::<FileMetaCache>(meta_cache_id);
                    });
                }
                if filename_mode
                    && styled_button(
                        ui,
                        "Load Song",
                        BtnKind::Secondary,
                        pal,
                        Vec2::new(84.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                {
                    *act = Some(Action::FileSwitchLoad);
                }
                let count_label = if !q.is_empty() {
                    format!("{filtered_count} / {total_items} items")
                } else {
                    format!("{total_items} items")
                };
                ui.label(
                    egui::RichText::new(count_label)
                        .font(font_mono((mono_fs - 0.6).max(8.0)))
                        .color(pal.text_muted()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if styled_button(
                        ui,
                        "Cancel",
                        BtnKind::Secondary,
                        pal,
                        Vec2::new(80.0 * sc, bh),
                        fs,
                    )
                    .clicked()
                    {
                        *act = Some(Action::FileCancel);
                    }
                    if styled_button(
                        ui,
                        confirm_label,
                        BtnKind::Primary,
                        pal,
                        Vec2::new(92.0 * sc, bh),
                        fs,
                    )
                    .clicked()
                    {
                        *act = Some(Action::FileConfirm);
                    }
                });
            });
        },
    );

    if let Some(dir) = nav_dir {
        if let Some(Dialog::File(fs_st)) = app.dialog.as_mut() {
            fs_st.dir = dir;
            fs_st.selected = 0;
            fs_st.scroll = 0;
            fs_st.anchor = 0;
            fs_st.location_focus = false;
            App::refresh_file_entries(fs_st);
        }
        ctx.data_mut(|d| {
            d.insert_temp(search_id, String::new());
            d.remove_temp::<FileMetaCache>(meta_cache_id);
            d.remove_temp::<HiddenEntriesCache>(hidden_cache_id);
        });
        return true;
    }
    if let Some((path, name)) = audition_req {
        audition_sample_file(app, &path, &name);
    }
    if let Some(path) = open_hidden {
        app.dialog = None;
        app.confirm_or_open_module(path);
        return true;
    }
    if let Some(name) = set_filename_req {
        if let Some(Dialog::File(fs_st)) = app.dialog.as_mut() {
            fs_st.set_filename(name);
            fs_st.error = None;
        }
        return true;
    }
    if submit_loc {
        app.file_submit_location();
        ctx.data_mut(|d| {
            d.insert_temp(search_id, String::new());
            d.remove_temp::<FileMetaCache>(meta_cache_id);
            d.remove_temp::<HiddenEntriesCache>(hidden_cache_id);
        });
        return true;
    }
    if cancel_loc {
        app.file_location_cancel();
        return true;
    }
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::FileCancel);
    }
    dirty
}

pub(super) fn draw_wav_export(
    ctx: &egui::Context,
    app: &App,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let bh = (22.0 * sc).round();
    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_wav",
        "EXPORTING WAV",
        Vec2::new(580.0 * sc, 0.0),
        pal,
        sc,
        false,
        true,
        |ui| {
            if let Some(exp) = &app.wav_export {
                let snap = exp.snapshot();
                let fname = snap
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| snap.path.display().to_string());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("File")
                            .font(font_ui_bold(fs - 0.5))
                            .color(pal.dgray),
                    );
                    ui.label(
                        egui::RichText::new(fname)
                            .font(font_mono(fs))
                            .color(pal.lcyan),
                    );
                });
                let status = if snap.cancelling {
                    "Cancelling..."
                } else if snap.extended {
                    "Rendering extended/looped song..."
                } else {
                    "Rendering offline mixdown at 44.1 kHz..."
                };
                ui.label(egui::RichText::new(status).font(font_ui(fs - 0.2)).color(
                    if snap.cancelling {
                        pal.yellow
                    } else {
                        pal.lgray
                    },
                ));
                ui.add_space(4.0);

                // Segmented 36-bar retro progress indicator.
                let (br, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 19.0 * sc),
                    Sense::hover(),
                );
                let p = ui.painter();
                p.rect_filled(br, 0.0, pal.scope_bg);
                p.rect_stroke(
                    br,
                    0.0,
                    Stroke::new(1.0_f32, pal.lblue),
                    egui::StrokeKind::Inside,
                );
                let segments = 36usize;
                let inner_w = (br.width() - 4.0).max(1.0);
                let frac = snap.progress.clamp(0.0, 1.0);
                let filled = (frac * segments as f32).round() as usize;
                for i in 0..segments {
                    let sx0 = br.min.x + 2.0 + (i as f32 * inner_w) / segments as f32;
                    let sx1 = br.min.x + 2.0 + ((i + 1) as f32 * inner_w) / segments as f32;
                    let sw = (sx1 - sx0 - 1.5).max(1.0);
                    let col = if i < filled {
                        if snap.cancelling {
                            pal.yellow
                        } else if i * 5 >= segments * 4 {
                            pal.lgreen
                        } else {
                            pal.lcyan
                        }
                    } else {
                        mix(pal.scope_bg, pal.blue, 0.16)
                    };
                    p.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(sx0, br.min.y + 2.0),
                            Vec2::new(sw, br.height() - 4.0),
                        ),
                        0.0,
                        col,
                    );
                }

                let pct = (frac * 100.0).round() as i32;
                let detail = if snap.extended {
                    format!(
                        "{pct:3}%   {:.1} s rendered - extended render (cap {:.0} s)",
                        snap.done_seconds,
                        crate::wavexport::EXPORT_MAX_SECONDS
                    )
                } else {
                    format!(
                        "{pct:3}%   {:.1} s / ~{:.1} s estimated",
                        snap.done_seconds,
                        snap.est_seconds.max(0.05)
                    )
                };
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(detail)
                        .font(font_mono(fs - 0.2))
                        .color(pal.lcyan),
                );
                ui.label(
                    egui::RichText::new(
                        "Background render: the interface stays responsive while rendering.",
                    )
                    .font(font_ui(fs - 1.0))
                    .color(mix(pal.lblue, pal.lgray, 0.35)),
                );
                ui.label(
                    egui::RichText::new(
                        "Cancel is safe: an existing output file is left untouched.",
                    )
                    .font(font_ui(fs - 1.0))
                    .color(mix(pal.lblue, pal.lgray, 0.35)),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let lbl = if snap.cancelling {
                            "CANCELLING..."
                        } else {
                            "CANCEL EXPORT"
                        };
                        if bevel_button(
                            ui,
                            lbl,
                            pal,
                            snap.cancelling,
                            Some(if snap.cancelling {
                                pal.yellow
                            } else {
                                pal.white
                            }),
                            None,
                            Vec2::new(128.0 * sc, bh),
                            fs - 0.5,
                        )
                        .clicked()
                        {
                            *act = Some(Action::WavExportCancel);
                        }
                    });
                });
            } else {
                ui.label(
                    egui::RichText::new("Finishing export...")
                        .font(font_ui(fs))
                        .color(pal.lgray),
                );
            }
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::WavExportCancel);
    }
    false
}

pub(super) fn draw_welcome(
    ctx: &egui::Context,
    app: &App,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let bh = (21.0 * sc).round();
    let logo_tex = logo_texture(ctx);

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_welcome",
        "WELCOME TO LOOMTRAK STUDIO",
        Vec2::new(668.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            // Header banner with 2× pixel-art logo & version pill.
            egui::Frame::NONE
                .fill(mix(pal.scope_bg, pal.panel_bg, 0.25))
                .stroke(Stroke::new(1.0_f32, pal.panel_line))
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let logo_sz = Vec2::splat(64.0 * sc);
                        if let Some(tex) = &logo_tex {
                            ui.image((tex.id(), logo_sz));
                        } else {
                            let (r, _) = ui.allocate_exact_size(logo_sz, Sense::hover());
                            ui.painter().rect_filled(r, 0.0, pal.panel_bg2);
                        }
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("LOOM")
                                        .font(font_ui_bold(fs + 11.0))
                                        .color(pal.lcyan),
                                );
                                ui.label(
                                    egui::RichText::new("TRAK")
                                        .font(font_ui_bold(fs + 11.0))
                                        .color(pal.yellow),
                                );
                                ui.label(
                                    egui::RichText::new("STUDIO")
                                        .font(font_ui_bold(fs + 11.0))
                                        .color(pal.white),
                                );
                                ui.add_space(8.0);
                                let ver = format!("v{}", crate::updater::CURRENT_VERSION);
                                egui::Frame::NONE
                                    .fill(mix(pal.scope_bg, pal.cyan, 0.22))
                                    .stroke(Stroke::new(1.0_f32, pal.lcyan))
                                    .inner_margin(egui::Margin::symmetric(6, 2))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(ver)
                                                .font(font_mono(fs - 0.5))
                                                .color(pal.white),
                                        );
                                    });
                            });
                            ui.label(
                                egui::RichText::new(
                                    "Modern music tracker studio (XM + MOD + SID + LOOM3)",
                                )
                                .font(font_ui(fs - 0.2))
                                .color(pal.lgray),
                            );
                            ui.label(
                                egui::RichText::new(
                                    "Continue a song, pick a template, or launch a demo.",
                                )
                                .font(font_ui(fs - 0.8))
                                .color(pal.text_muted()),
                            );
                        });
                        // Subtle live animated synth scope on the right side of the Welcome banner.
                        let avail_w = ui.available_width();
                        if avail_w >= 86.0 * sc {
                            let scope_sz = Vec2::new(avail_w.min(148.0 * sc), 46.0 * sc);
                            let (sr, _) = ui.allocate_exact_size(scope_sz, Sense::hover());
                            let mut wave = [0.0_f32; 48];
                            let t = if app.reduced_motion {
                                0.0_f32
                            } else {
                                ctx.input(|i| i.time as f32)
                            };
                            for (i, w) in wave.iter_mut().enumerate() {
                                let x = i as f32 / 47.0;
                                *w = (0.55 * (x * 12.56 + t * 3.4).sin()
                                    + 0.25 * (x * 25.12 - t * 2.1).sin())
                                    * (0.35 + 0.65 * (x * std::f32::consts::PI).sin());
                            }
                            draw_mini_scope(ui.painter(), sr, &wave, pal.lcyan, pal);
                            if !app.reduced_motion {
                                ctx.request_repaint_after(std::time::Duration::from_millis(33));
                            }
                        }
                    });
                });
            ui.add_space(5.0);

            // Update checker banner (all 7 UpdateStatus states).
            let (bg, border, fg, msg, btns): (
                Color32,
                Color32,
                Color32,
                String,
                Vec<(&str, Action, bool)>,
            ) = match &app.update_status {
                UpdateStatus::Available(info) => (
                    mix(pal.scope_bg, pal.green, 0.22),
                    pal.lgreen,
                    pal.lgreen,
                    format!(
                        "Update available: {} (current v{})",
                        info.tag,
                        crate::updater::CURRENT_VERSION
                    ),
                    vec![
                        ("UPDATE & INST", Action::UpdateInstall, true),
                        ("NOTES", Action::UpdateOpenReleasePage, false),
                    ],
                ),
                UpdateStatus::Checking => (
                    mix(pal.scope_bg, pal.panel_bg, 0.4),
                    pal.panel_line_dim,
                    pal.lcyan,
                    "Checking GitHub for updates...".to_string(),
                    vec![],
                ),
                UpdateStatus::Downloading(tag) => (
                    mix(pal.scope_bg, pal.blue, 0.25),
                    pal.yellow,
                    pal.yellow,
                    format!("Downloading LoomTrak Studio {tag} and verifying SHA-256..."),
                    vec![],
                ),
                UpdateStatus::UpToDate => (
                    mix(pal.scope_bg, pal.panel_bg, 0.4),
                    pal.panel_line_dim,
                    pal.lgreen,
                    format!("You are up to date (v{}).", crate::updater::CURRENT_VERSION),
                    vec![("CHECK", Action::UpdateCheck, false)],
                ),
                UpdateStatus::Installed(label) => (
                    mix(pal.scope_bg, pal.green, 0.22),
                    pal.lgreen,
                    pal.lgreen,
                    format!("Update: {label}"),
                    vec![("RELEASES", Action::UpdateOpenReleasePage, false)],
                ),
                UpdateStatus::Error(err) => (
                    mix(pal.scope_bg, pal.red, 0.16),
                    pal.panel_line_dim,
                    pal.dgray,
                    format!("Update check: {err}"),
                    vec![("RETRY", Action::UpdateCheck, false)],
                ),
                UpdateStatus::Idle => (
                    mix(pal.scope_bg, pal.panel_bg, 0.4),
                    pal.panel_line_dim,
                    pal.dgray,
                    "Updates: ready to check GitHub releases".to_string(),
                    vec![("CHECK UPDATES", Action::UpdateCheck, false)],
                ),
            };
            egui::Frame::NONE
                .fill(bg)
                .stroke(Stroke::new(1.0_f32, border))
                .inner_margin(egui::Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(msg).font(font_ui(fs - 0.8)).color(fg));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            for (lbl, action, active) in btns.into_iter().rev() {
                                if bevel_button(
                                    ui,
                                    lbl,
                                    pal,
                                    active,
                                    Some(if active { pal.white } else { pal.lgray }),
                                    if active {
                                        Some(mix(pal.scope_bg, pal.green, 0.38))
                                    } else {
                                        None
                                    },
                                    Vec2::new(0.0, (17.0 * sc).round()),
                                    fs - 1.2,
                                )
                                .clicked()
                                {
                                    *act = Some(action);
                                }
                            }
                        });
                    });
                });

            // Optional crash-recovery banner with `.path` sidecar hint.
            if app
                .autosave_recovery_path
                .as_ref()
                .is_some_and(|p| p.is_file())
            {
                ui.add_space(5.0);
                let name_hint = app
                    .autosave_recovery_path
                    .as_ref()
                    .and_then(|p| std::fs::read_to_string(p.with_extension("path")).ok())
                    .and_then(|s| {
                        Path::new(s.trim())
                            .file_name()
                            .map(|f| f.to_string_lossy().to_string())
                    })
                    .unwrap_or_else(|| "previous unsaved session".to_string());
                egui::Frame::NONE
                    .fill(mix(pal.scope_bg, pal.yellow, 0.16))
                    .stroke(Stroke::new(1.0_f32, pal.yellow))
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Recover unsaved changes: {name_hint}"
                                ))
                                .font(font_ui(fs - 0.8))
                                .color(pal.yellow),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    if bevel_button(
                                        ui,
                                        "DISCARD",
                                        pal,
                                        false,
                                        Some(pal.lgray),
                                        Some(mix(pal.scope_bg, pal.red, 0.25)),
                                        Vec2::new(70.0 * sc, (17.0 * sc).round()),
                                        fs - 1.2,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::WelcomeDiscardAutosave);
                                    }
                                    if bevel_button(
                                        ui,
                                        "RECOVER",
                                        pal,
                                        true,
                                        Some(pal.white),
                                        Some(mix(pal.scope_bg, pal.yellow, 0.35)),
                                        Vec2::new(74.0 * sc, (17.0 * sc).round()),
                                        fs - 1.2,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::WelcomeRecoverAutosave);
                                    }
                                },
                            );
                        });
                    });
            }

            ui.add_space(6.0);
            let wel_prev_h = sibling_pair_heights(ctx, "lt_welcome_pair_h");
            let mut wel_l_h = 0.0_f32;
            let mut wel_r_h = 0.0_f32;
            ui.columns(2, |cols| {
                // Left column: Recent projects (capped to MAX_RECENT_PROJECTS = 5) + Open + Demos.
                egui::Frame::NONE
                    .fill(pal.scope_bg)
                    .stroke(Stroke::new(1.0_f32, pal.panel_line))
                    .inner_margin(egui::Margin::same(6))
                    .show(&mut cols[0], |ui| {
                        ui.set_min_height(wel_prev_h.1);
                        wel_l_h = ui
                            .vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.label(
                                    egui::RichText::new("CONTINUE / RECENT PROJECTS")
                                        .font(font_ui_bold(fs - 0.5))
                                        .color(pal.lblue),
                                );
                                ui.add_space(3.0);
                                if app.recent_projects.is_empty() {
                                    ui.label(
                                        egui::RichText::new("No recent projects yet.")
                                            .font(font_ui(fs - 0.5))
                                            .color(pal.text_muted()),
                                    );
                                    ui.label(
                                        egui::RichText::new("Saved/opened songs appear here.")
                                            .font(font_ui(fs - 1.0))
                                            .color(pal.text_muted()),
                                    );
                                } else {
                                    for (idx, path) in app
                                        .recent_projects
                                        .iter()
                                        .take(MAX_RECENT_PROJECTS)
                                        .enumerate()
                                    {
                                        let fname = path
                                            .file_name()
                                            .map(|n| n.to_string_lossy().to_string())
                                            .unwrap_or_else(|| path.to_string_lossy().to_string());
                                        let parent = path
                                            .parent()
                                            .and_then(|p| p.file_name())
                                            .map(|n| n.to_string_lossy().to_string())
                                            .unwrap_or_default();
                                        let (rr, resp) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width(), (27.0 * sc).round()),
                                            Sense::click(),
                                        );
                                        let bg = if resp.hovered() {
                                            pal.btn_bg_hover
                                        } else if idx % 2 == 0 {
                                            mix(pal.scope_bg, pal.panel_bg, 0.45)
                                        } else {
                                            pal.scope_bg
                                        };
                                        let p = ui.painter();
                                        p.rect_filled(rr, 0.0, bg);
                                        p.rect_stroke(
                                            rr,
                                            0.0,
                                            Stroke::new(
                                                1.0_f32,
                                                if resp.hovered() {
                                                    pal.yellow
                                                } else {
                                                    pal.panel_line_dim
                                                },
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        p.text(
                                            Pos2::new(rr.min.x + 6.0, rr.min.y + 8.0 * sc),
                                            Align2::LEFT_CENTER,
                                            fname,
                                            font_ui_bold(fs - 0.8),
                                            if resp.hovered() {
                                                pal.yellow
                                            } else {
                                                pal.white
                                            },
                                        );
                                        if !parent.is_empty() {
                                            p.text(
                                                Pos2::new(rr.min.x + 6.0, rr.max.y - 7.0 * sc),
                                                Align2::LEFT_CENTER,
                                                parent,
                                                font_mono((fs - 1.8).max(8.0)),
                                                mix(pal.lblue, pal.lgray, 0.35),
                                            );
                                        }
                                        if resp.clicked() {
                                            *act = Some(Action::WelcomeOpenRecent(idx));
                                        }
                                        ui.add_space(2.0);
                                    }
                                }
                                ui.add_space(4.0);
                                let w0 = ui.available_width();
                                if bevel_button(
                                    ui,
                                    "OPEN FILE... (Ctrl+O)",
                                    pal,
                                    false,
                                    Some(pal.lcyan),
                                    None,
                                    Vec2::new(w0, bh),
                                    fs - 0.5,
                                )
                                .clicked()
                                {
                                    *act = Some(Action::WelcomeOpenFile);
                                }
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new("DEMOS")
                                        .font(font_ui_bold(fs - 0.8))
                                        .color(pal.lblue),
                                );
                                ui.horizontal(|ui| {
                                    let gap = ui.spacing().item_spacing.x;
                                    let half = ((w0 - gap) * 0.5).max(0.0);
                                    if bevel_button(
                                        ui,
                                        "Midnight Acid",
                                        pal,
                                        false,
                                        Some(pal.yellow),
                                        None,
                                        Vec2::new(half, bh),
                                        fs - 0.8,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::WelcomeOpenDemo(0));
                                    }
                                    if bevel_button(
                                        ui,
                                        "Neon Circuit",
                                        pal,
                                        false,
                                        Some(pal.lcyan),
                                        None,
                                        Vec2::new(half, bh),
                                        fs - 0.8,
                                    )
                                    .clicked()
                                    {
                                        *act = Some(Action::WelcomeOpenDemo(1));
                                    }
                                });
                                if bevel_button(
                                    ui,
                                    "Firebreather",
                                    pal,
                                    false,
                                    Some(pal.lred),
                                    None,
                                    Vec2::new(w0, bh),
                                    fs - 0.8,
                                )
                                .clicked()
                                {
                                    *act = Some(Action::WelcomeOpenDemo(2));
                                }
                            })
                            .response
                            .rect
                            .height();
                    });

                // Right column: Project templates with descriptions.
                egui::Frame::NONE
                    .fill(pal.scope_bg)
                    .stroke(Stroke::new(1.0_f32, pal.panel_line))
                    .inner_margin(egui::Margin::same(6))
                    .show(&mut cols[1], |ui| {
                        ui.set_min_height(wel_prev_h.0);
                        wel_r_h = ui
                            .vertical(|ui| {
                                ui.label(
                                    egui::RichText::new("START NEW FROM TEMPLATE")
                                        .font(font_ui_bold(fs - 0.5))
                                        .color(pal.lblue),
                                );
                                ui.add_space(4.0);
                                let card_h = (42.0 * sc).round();
                                for (idx, (t_title, t_desc)) in PROJECT_TEMPLATES.iter().enumerate()
                                {
                                    let (rr, resp) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), card_h),
                                        Sense::click(),
                                    );
                                    let is_acid = idx == 1;
                                    let bg = if resp.hovered() {
                                        pal.btn_bg_hover
                                    } else if is_acid {
                                        mix(pal.scope_bg, pal.yellow, 0.12)
                                    } else {
                                        mix(pal.scope_bg, pal.panel_bg, 0.45)
                                    };
                                    let border = if resp.hovered() {
                                        pal.yellow
                                    } else if is_acid {
                                        mix(pal.yellow, pal.panel_line_dim, 0.4)
                                    } else {
                                        pal.panel_line_dim
                                    };
                                    let p = ui.painter();
                                    p.rect_filled(rr, 0.0, bg);
                                    p.rect_stroke(
                                        rr,
                                        0.0,
                                        Stroke::new(1.0_f32, border),
                                        egui::StrokeKind::Inside,
                                    );
                                    p.text(
                                        Pos2::new(rr.min.x + 8.0, rr.min.y + card_h * 0.34),
                                        Align2::LEFT_CENTER,
                                        *t_title,
                                        font_ui_bold(fs),
                                        if is_acid || resp.hovered() {
                                            pal.yellow
                                        } else {
                                            pal.white
                                        },
                                    );
                                    p.text(
                                        Pos2::new(rr.min.x + 8.0, rr.min.y + card_h * 0.70),
                                        Align2::LEFT_CENTER,
                                        *t_desc,
                                        font_ui(fs - 0.8),
                                        mix(pal.lcyan, pal.lgray, 0.45),
                                    );
                                    if resp.clicked() {
                                        *act = Some(Action::WelcomeNewTemplate(idx as u8));
                                    }
                                    ui.add_space(5.0);
                                }
                            })
                            .response
                            .rect
                            .height();
                    });
            });
            store_sibling_pair_heights(ctx, "lt_welcome_pair_h", wel_prev_h, wel_l_h, wel_r_h);

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if bevel_button(
                    ui,
                    if app.show_welcome {
                        "[x] Show on startup"
                    } else {
                        "[ ] Show on startup"
                    },
                    pal,
                    app.show_welcome,
                    None,
                    None,
                    Vec2::new(0.0, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::WelcomeToggleShow);
                }
                if bevel_button(
                    ui,
                    if app.check_updates_enabled {
                        "[x] Check updates"
                    } else {
                        "[ ] Check updates"
                    },
                    pal,
                    app.check_updates_enabled,
                    None,
                    None,
                    Vec2::new(0.0, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::WelcomeToggleUpdates);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CLOSE",
                        pal,
                        true,
                        Some(pal.yellow),
                        None,
                        Vec2::new(80.0 * sc, bh),
                        fs,
                    )
                    .clicked()
                    {
                        *act = Some(Action::WelcomeClose);
                    }
                });
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::WelcomeClose);
    }
    false
}

pub(super) fn draw_song_info(
    ctx: &egui::Context,
    app: &App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let mono_fs = (10.0 * sc).clamp(8.5, 12.0);
    let bh = (21.0 * sc).round();
    let m = &eng.module;

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_info",
        "SONG INFO",
        Vec2::new(600.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let row = |ui: &mut egui::Ui, label: &str, value: &str, col: Color32| {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [114.0 * sc, 15.0 * sc],
                        egui::Label::new(
                            egui::RichText::new(label)
                                .font(font_ui_bold(fs - 0.5))
                                .color(pal.text_muted()),
                        ),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(value)
                                .font(font_mono(mono_fs))
                                .color(col),
                        )
                        .truncate(),
                    );
                });
            };
            let name = if m.name.is_empty() {
                "(untitled)"
            } else {
                m.name.as_str()
            };
            let tracker = if m.tracker.is_empty() {
                "(unspecified)"
            } else {
                m.tracker.as_str()
            };
            row(ui, "Name", name, pal.lcyan);
            row(ui, "Author/Tracker", tracker, pal.white);
            row(
                ui,
                "Format",
                source_format_label(m, app.imported_from.as_deref()),
                pal.lgray,
            );
            if let Some(path) = &m.path {
                row(ui, "Source", &path.display().to_string(), pal.lcyan);
                let size = std::fs::metadata(path)
                    .map(|md| format!("{} bytes", md.len()))
                    .unwrap_or_else(|_| "(unavailable)".into());
                let st = if m.modified {
                    "modified (unsaved changes)"
                } else {
                    "saved"
                };
                row(ui, "File", &format!("{size}   -   {st}"), pal.lgray);
            } else if let Some(source) = app.imported_from.as_deref() {
                row(ui, "Source", &source.display().to_string(), pal.lcyan);
                row(
                    ui,
                    "File",
                    "converted import - F10 saves as .ltstudio",
                    pal.lgray,
                );
            } else {
                row(ui, "Source", "(not saved yet)", pal.dgray);
                row(
                    ui,
                    "File",
                    if m.modified {
                        "unsaved changes"
                    } else {
                        "new module"
                    },
                    pal.lgray,
                );
            }
            let has_source_folder = m.path.is_some() || app.imported_from.is_some();
            let folder_text = match (has_source_folder, app.song_folder_nav) {
                (true, Some((idx, total))) if total > 1 => {
                    format!("song {} of {}  (Ctrl+PgUp / Ctrl+PgDn)", idx + 1, total)
                }
                (true, Some(_)) => "only song in this folder".to_string(),
                (true, None) => "folder unavailable".to_string(),
                (false, _) => "(not saved yet)".to_string(),
            };
            row(ui, "Folder", &folder_text, pal.lgray);
            ui.add_space(2.0);
            ui.separator();
            ui.add_space(2.0);

            row(
                ui,
                "Engine",
                if m.linear() {
                    "Linear periods"
                } else {
                    "Amiga periods"
                },
                if m.linear() { pal.lcyan } else { pal.lgreen },
            );
            row(
                ui,
                "Timing",
                &format!(
                    "{} channels  -  {} ticks/row  -  {} BPM",
                    m.channels, m.speed, m.bpm
                ),
                pal.lgray,
            );
            let mut used_pats: Vec<usize> = Vec::new();
            for &o in &m.orders {
                let p = o as usize;
                if p < m.patterns.len() && !used_pats.contains(&p) {
                    used_pats.push(p);
                }
            }
            row(
                ui,
                "Structure",
                &format!(
                    "{} patterns ({} used)  -  {} orders  -  restart {:02X}",
                    m.patterns.len(),
                    used_pats.len(),
                    m.orders.len(),
                    m.restart_pos
                ),
                pal.lgray,
            );
            let used_inst = m.highest_instrument_index().map(|i| i + 1).unwrap_or(0);
            let total_samples: usize = m.instruments.iter().map(|i| i.samples.len()).sum();
            row(
                ui,
                "Content",
                &format!(
                    "{used_inst} instruments used  -  {total_samples} samples  -  {} arranger overrides",
                    m.arranger_override_count()
                ),
                pal.lgray,
            );
            let secs = m.rough_duration_secs();
            let tenths = (secs * 10.0).round() as u32;
            let duration = format!("{}:{:04.1}", tenths / 600, (tenths % 600) as f32 / 10.0);
            row(
                ui,
                "Length",
                &format!("~{duration} (estimated at initial tempo)"),
                pal.lgray,
            );
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "XM/MOD store a 20-char name + tracker/author field. Projects keep both.",
                )
                .font(font_ui(fs - 1.0))
                .color(pal.text_muted()),
            );
            ui.add_space(8.0);
            let can_nav = matches!(app.song_folder_nav, Some((_, total)) if total > 1);
            let nav_fg = if can_nav { pal.white } else { pal.dgray };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if bevel_button(
                    ui,
                    "< PREV",
                    pal,
                    false,
                    Some(nav_fg),
                    None,
                    Vec2::new(58.0 * sc, bh),
                    fs - 0.8,
                )
                .clicked()
                    && can_nav
                {
                    *act = Some(Action::SongPrev);
                }
                if bevel_button(
                    ui,
                    "NEXT >",
                    pal,
                    false,
                    Some(nav_fg),
                    None,
                    Vec2::new(58.0 * sc, bh),
                    fs - 0.8,
                )
                .clicked()
                    && can_nav
                {
                    *act = Some(Action::SongNext);
                }
                if bevel_button(
                    ui,
                    "Rename Name",
                    pal,
                    false,
                    Some(pal.white),
                    None,
                    Vec2::new(98.0 * sc, bh),
                    fs - 0.8,
                )
                .clicked()
                {
                    *act = Some(Action::SongInfoName);
                }
                if bevel_button(
                    ui,
                    "Edit Author",
                    pal,
                    false,
                    Some(pal.white),
                    None,
                    Vec2::new(96.0 * sc, bh),
                    fs - 0.8,
                )
                .clicked()
                {
                    *act = Some(Action::SongInfoTracker);
                }
                if !app.import_notes.is_empty()
                    && bevel_button(
                        ui,
                        &format!("NOTES ({})", app.import_notes.len()),
                        pal,
                        false,
                        Some(pal.lcyan),
                        None,
                        Vec2::new(82.0 * sc, bh),
                        fs - 0.8,
                    )
                    .clicked()
                {
                    *act = Some(Action::SongInfoNotes);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "Close",
                        pal,
                        true,
                        Some(pal.yellow),
                        None,
                        Vec2::new(68.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::SongInfoClose);
                    }
                });
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::SongInfoClose);
    }
    false
}

pub(super) fn draw_import_notes(
    ctx: &egui::Context,
    state: &ImportNotesState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let bh = (21.0 * sc).round();
    let lines = import_notes_lines(&state.notes, 76);
    let total = lines.len();
    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_impnotes",
        "IMPORT NOTES",
        Vec2::new(640.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let first = if total == 0 { 0 } else { 1 };
            ui.label(
                egui::RichText::new(format!(
                    "{} conversion note(s)  -  lines {first}-{total} of {total}",
                    state.notes.len()
                ))
                .font(font_ui(fs - 0.5))
                .color(pal.text_muted()),
            );
            ui.add_space(4.0);
            egui::Frame::NONE
                .fill(pal.scope_bg)
                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("lt_impnotes_scroll")
                        .max_height(252.0 * sc)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            for line in &lines {
                                let col = if line.starts_with("- ") {
                                    pal.lcyan
                                } else {
                                    pal.lgray
                                };
                                ui.label(
                                    egui::RichText::new(line)
                                        .font(font_mono(fs - 0.5))
                                        .color(col),
                                );
                            }
                        });
                });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Up/Down scroll  PgUp/PgDn page  Esc close")
                        .font(font_ui(fs - 1.0))
                        .color(pal.text_muted()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if styled_button(
                        ui,
                        "CLOSE",
                        BtnKind::Primary,
                        pal,
                        Vec2::new(80.0 * sc, bh),
                        fs,
                    )
                    .clicked()
                    {
                        *act = Some(Action::ImportNotesClose);
                    }
                });
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::ImportNotesClose);
    }
    false
}

pub(super) fn draw_song_list(
    ctx: &egui::Context,
    _app: &App,
    state: &SongListState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let mono_fs = (10.0 * sc).clamp(8.5, 12.0);
    let row_h = (20.0 * sc).round();
    let bh = (20.0 * sc).round();
    let total = state.names.len();
    let search_id = egui::Id::unique(SONGLIST_SEARCH_ID);
    let search_dir_id = egui::Id::unique(SONGLIST_SEARCH_DIR_ID);
    let prev_dir = ctx.data(|d| d.get_temp::<PathBuf>(search_dir_id));
    if prev_dir.as_deref() != Some(state.dir.as_path()) {
        ctx.data_mut(|d| {
            d.insert_temp(search_id, String::new());
            d.insert_temp(search_dir_id, state.dir.clone());
        });
    }
    let mut query = ctx
        .data(|d| d.get_temp::<String>(search_id))
        .unwrap_or_default();

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_songlist",
        "SONG / SONGS IN FOLDER",
        Vec2::new(620.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            let header = if total == 0 {
                format!(
                    "{}   -   no songs in folder   (use OPEN... [O])",
                    state.dir.display()
                )
            } else {
                format!(
                    "{}   -   {total} song(s)   (click a song or Enter)",
                    state.dir.display()
                )
            };
            ui.add(
                egui::Label::new(
                    egui::RichText::new(header)
                        .font(font_mono(mono_fs - 0.3))
                        .color(pal.text_muted()),
                )
                .truncate(),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for (lbl, action, fg) in [
                    ("OPEN... [O]", Action::SongListOpenFile, pal.lcyan),
                    ("NEW SONG [N]", Action::SongListNew, pal.lgreen),
                    ("SAVE [S]", Action::SongListSave, pal.yellow),
                    ("SAVE AS [A]", Action::SongListSaveAs, pal.white),
                ] {
                    if bevel_button(
                        ui,
                        lbl,
                        pal,
                        false,
                        Some(fg),
                        None,
                        Vec2::new(0.0, bh),
                        fs - 1.0,
                    )
                    .clicked()
                    {
                        *act = Some(action);
                    }
                }
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for (lbl, action, fg) in [
                    ("SAVE PROJECT [P]", Action::SongListSaveProject, pal.yellow),
                    ("EXPORT WAV [W]", Action::SongListExportWav, pal.white),
                    ("PAT WAV [T]", Action::SongListExportPatternWav, pal.white),
                ] {
                    if bevel_button(
                        ui,
                        lbl,
                        pal,
                        false,
                        Some(fg),
                        None,
                        Vec2::new(0.0, bh),
                        fs - 1.0,
                    )
                    .clicked()
                    {
                        *act = Some(action);
                    }
                }
            });
            ui.add_space(4.0);
            if draw_search_box(
                ui,
                "lt_songlist_search_edit",
                &mut query,
                "Filter songs...",
                ui.available_width(),
                (bh - 1.0).max(17.0),
                mono_fs,
                pal,
            ) {
                ctx.data_mut(|d| d.insert_temp(search_id, query.clone()));
            }
            let q = query.trim().to_ascii_lowercase();
            let filtered: Vec<(usize, &String)> = state
                .names
                .iter()
                .enumerate()
                .filter(|(_, n)| q.is_empty() || n.to_ascii_lowercase().contains(&q))
                .collect();
            ui.add_space(4.0);
            egui::Frame::NONE
                .fill(pal.scope_bg)
                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                .inner_margin(egui::Margin::same(2))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("lt_songlist_scroll")
                        .max_height(256.0 * sc)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            if total == 0 {
                                ui.add_space(16.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        egui::RichText::new(
                                            "No songs in this folder - use OPEN... [O].",
                                        )
                                        .font(font_ui(fs))
                                        .color(pal.text_muted()),
                                    );
                                });
                            } else if filtered.is_empty() {
                                ui.add_space(16.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        egui::RichText::new("No matching songs.")
                                            .font(font_ui(fs))
                                            .color(pal.text_muted()),
                                    );
                                });
                            }
                            for (i, name) in &filtered {
                                let i = *i;
                                let is_cur = state.current == Some(i);
                                let sel = i == state.selected;
                                let (rr, resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width() - 4.0, row_h),
                                    Sense::click(),
                                );
                                let bg = if sel {
                                    pal.select_bg
                                } else if resp.hovered() {
                                    pal.btn_bg_hover
                                } else {
                                    pal.scope_bg
                                };
                                let p = ui.painter();
                                p.rect_filled(rr, 0.0, bg);
                                if is_cur {
                                    p.text(
                                        Pos2::new(rr.min.x + 5.0, rr.center().y),
                                        Align2::LEFT_CENTER,
                                        "*",
                                        font_mono(mono_fs),
                                        if sel { pal.yellow } else { pal.lcyan },
                                    );
                                }
                                let fg = if sel {
                                    pal.yellow
                                } else if is_cur {
                                    pal.lcyan
                                } else {
                                    pal.lgray
                                };
                                p.text(
                                    Pos2::new(rr.min.x + 17.0, rr.center().y),
                                    Align2::LEFT_CENTER,
                                    *name,
                                    font_mono(mono_fs),
                                    fg,
                                );
                                if resp.clicked() {
                                    *act = Some(Action::SongListOpen(i));
                                }
                            }
                        });
                });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let foot_hint = if !q.is_empty() {
                    format!("{} / {total} matching   Enter open  Esc", filtered.len())
                } else {
                    "Enter open  Up/Down  Esc".to_string()
                };
                ui.label(
                    egui::RichText::new(foot_hint)
                        .font(font_ui(fs - 1.0))
                        .color(pal.text_muted()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if styled_button(
                        ui,
                        "CLOSE",
                        BtnKind::Primary,
                        pal,
                        Vec2::new(76.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::SongListClose);
                    }
                    if styled_button(
                        ui,
                        "INFO",
                        BtnKind::Secondary,
                        pal,
                        Vec2::new(60.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::SongListInfo);
                    }
                    if styled_button(
                        ui,
                        "IMPORT SID [D]",
                        BtnKind::Secondary,
                        pal,
                        Vec2::new(112.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::SongListImportSid);
                    }
                });
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::SongListClose);
    }
    false
}
