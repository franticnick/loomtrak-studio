//! Native real-resolution Help cheat-sheet and LoomTrak Studio Academy Tutorial screens.

use egui::{Align2, Pos2, Rect, Stroke, Ui, Vec2};

use crate::ui::app::{Action, App};
use crate::ui::tutorial;

use crate::ui_gpu::theme::{font_mono, font_ui, font_ui_bold, mix, Palette};
use crate::ui_gpu::widgets::{bevel_button, panel_frame};

pub fn draw_help_screen(ui: &mut Ui, rect: Rect, pal: &Palette, sc: f32) {
    let header_h = (18.0 * sc).round();
    let inner = panel_frame(
        ui,
        rect,
        "MANUAL — KEYBOARD & MOUSE REFERENCE",
        pal.yellow,
        pal,
        header_h,
    );
    draw_help_body(ui, inner, pal, sc);
}

pub fn draw_help_body(ui: &mut Ui, inner: Rect, pal: &Palette, sc: f32) {
    let fs = (11.5 * sc).clamp(10.0, 14.5);
    let head_fs = (12.0 * sc).clamp(10.5, 15.0);

    let left_sections: [(&str, &[(&str, &str)]); 5] = [
        (
            "GLOBAL KEYS",
            &[
                ("F1", "Visual context help (manual inside F1)"),
                ("F2 / F3 / F4", "Pattern / Instrument / Grid editors"),
                ("Space", "Play / Pause (Shift+Space restarts)"),
                ("F5 / F6 / F7", "Play Song / Pattern / From Cursor"),
                ("F8 / Shift+F8", "Stop / Panic (all notes off)"),
                ("F9 / F10 / F11", "Open / Save / Export WAV"),
                ("F12", "Song settings & pattern usage"),
                ("Ctrl+T", "LoomTrak Studio Academy guided tour"),
                ("Ctrl+Shift+T / L", "Cycle Theme / Song Scale"),
                ("Ctrl+O / S / N", "Open / Save / New module"),
                ("Ctrl+Shift+D / Ctrl+I", "Sound Lab / Audio"),
                ("Ctrl+Z / Y", "Undo / Redo"),
                ("Ctrl+F", "Toggle playback follow"),
                ("Ctrl+PgUp / Dn", "Previous / Next song in folder"),
                ("Ctrl+J", "Live Jam clip launcher"),
                ("I / P / Esc", "Song Info / Pause / Stop"),
            ],
        ),
        (
            "MOUSE",
            &[
                ("Title click", "Song actions & folder picker"),
                ("Drag block", "Select rows/channels; Loop? + F5, ^/v transp"),
                ("Ch hdr", "Select, Shift=mute, SOLO/MUTE tag"),
                ("Deck ORDER", "Lane matrix; L+P / R-P; wheel scroll"),
                ("Orders list", "Click select, dbl-click open in F2"),
                ("Jam clips", "Click queue, Shift+click launch"),
            ],
        ),
        (
            "ENGINE & EXPORT",
            &[
                (
                    "XM-LIN / PT-AMI",
                    "Badge or Orders>Engine: switch period mode",
                ),
                ("Periods", "XM linear / ProTracker Amiga periods"),
                ("Ctrl+M", "Exports 4-ch 31-sample MOD"),
            ],
        ),
        (
            "WINDOW & SIDEBAR",
            &[
                ("Resize", "Drag any edge/corner to resize; 16:9"),
                ("Default size", "Opens 1920x1080 (960x540 x2)"),
                ("Instruments", "Click/wheel; +/- add or remove"),
                ("Mixer", "Drag bars, M/S, wheel page, VOL/PAN/WID"),
                ("MSTR / FX", "Master volume / Master FX (L=learn)"),
                ("ROUTE", "Sends, ducking, automation & macros"),
            ],
        ),
        (
            "PATTERN BLOCK TIPS",
            &[
                ("Ctrl+Shift+U", "Clone current pattern"),
                ("Ctrl+Enter", "Jump to note's instrument"),
                ("GRID", "L3/GR badges jump; Sh+A/S=AC/SL"),
                ("LOOM3", "3xx/Fxx slide  C38/48-50 accent"),
                ("Sound Lab", "Drag/wheel rotary knobs"),
                ("Enter", "FX Assist; Y/Z=SID/L3 PW/res/ct"),
            ],
        ),
    ];

    let right_sections: [(&str, &[(&str, &str)]); 6] = [
        (
            "PATTERN EDITOR",
            &[
                ("Ctrl+Space", "Toggle EDIT / JAZZ mode"),
                ("Arrows / Shift", "Move cursor / Select block"),
                ("Tab / PgUp / Dn", "Next channel / Jump 16 rows"),
                ("Home / End", "First / Last row"),
                ("[ / ]  (or - /=)", "Octave down / up"),
                ("Ctrl+1-9 / 0", "Set edit step (Ctrl+- / = adjusts)"),
                ("Ctrl+R", "Toggle live recording"),
                ("Ins / Shift+Del", "Insert / Delete row"),
                ("Delete", "Clear cell or selection"),
                ("Ctrl+C / X / V", "Block copy / cut / paste"),
                ("Ctrl+Shift+C/X/V", "Track copy / cut / paste"),
                ("Ctrl+Shift+F", "Copy scope: All / Note+Ins / Note"),
                ("Ctrl+P / W", "Pattern Tools + groove / Wrap next"),
                ("Ctrl+H", "Chord mode  +Shift = type"),
                ("Ctrl+A / E", "Select whole pattern / Interpolate vol/FX"),
                ("Ctrl+Sh+Up/Dn", "Transpose +-1 (LOCK=scale step)"),
                ("Ctrl+Sh+PgUp/Dn", "Transpose +-12 octave"),
                ("Piano low", "Z S X D C V G B H N J M"),
                ("Piano high", "Q 2 W 3 E R 5 T 6 Y 7 U"),
                ("1 or `", "Note off (in edit mode)"),
                ("Hex digits", "Edit inst / vol / effect"),
            ],
        ),
        (
            "VOLUME COLUMN COMMANDS",
            &[
                ("V / D / U", "Set volume / Slide down / up"),
                ("F / G / S / W", "Fine slide / Vibrato speed / depth"),
                ("P / L / R / T", "Pan / Pan slide / Tone portamento"),
            ],
        ),
        (
            "EFFECT LETTERS",
            &[
                (
                    "0-9 A-D F H K",
                    "Standard XM / PT effects (e.g. 047, 448, F06)",
                ),
                ("L P R T X Y Z", "Y/Z control SID / LOOM3 PW/res/cutoff"),
            ],
        ),
        (
            "LIVE JAM",
            &[
                ("Clips", "Orders; each loops"),
                ("Click / Shift", "Queue at boundary / Launch now"),
                ("Enter / Space", "Launch selected / Play or stop"),
                ("Scale Lock", "Piano keys snap to active scale (LOCK)"),
            ],
        ),
        (
            "SAMPLE EDITOR OPS",
            &[
                ("Drag wave / lane", "Select range / Set loop points"),
                ("Operations", "Norm Reverse Crop Silence Fade Amp"),
                ("Preview / Loop", "Space=preview; LoopSel=sel LoopOff=off"),
            ],
        ),
        (
            "FILES & CLI",
            &[
                ("Browser", "Enter confirm; Backspace parent; Tab"),
                ("CLI", "render / info / export-mod / demo"),
                ("Arranger", "Ctrl+Shift+M (+S saves .ltstudio)"),
            ],
        ),
    ];

    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner.shrink(8.0)));
    egui::ScrollArea::vertical()
        .id_salt("lt_help_scroll")
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.columns(2, |cols| {
                draw_sections(&mut cols[0], &left_sections, pal, fs, head_fs, sc);
                draw_sections(&mut cols[1], &right_sections, pal, fs, head_fs, sc);
            });
        });
}

fn draw_sections(
    ui: &mut Ui,
    sections: &[(&str, &[(&str, &str)])],
    pal: &Palette,
    fs: f32,
    head_fs: f32,
    sc: f32,
) {
    let key_w = (128.0 * sc).round();
    for (title, items) in sections {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(*title)
                .font(font_ui_bold(head_fs))
                .color(pal.yellow),
        );
        let sep_r = ui.available_rect_before_wrap();
        ui.painter().line_segment(
            [
                Pos2::new(sep_r.min.x, sep_r.min.y),
                Pos2::new(sep_r.max.x - 8.0, sep_r.min.y),
            ],
            Stroke::new(1.0_f32, pal.panel_line_dim),
        );
        ui.add_space(4.0);
        for (key, desc) in *items {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [key_w, fs + 4.0],
                    egui::Label::new(
                        egui::RichText::new(*key)
                            .font(font_mono((fs - 0.5).max(9.0)))
                            .color(pal.lcyan),
                    ),
                );
                ui.label(
                    egui::RichText::new(*desc)
                        .font(font_ui(fs))
                        .color(pal.lgray),
                );
            });
        }
        ui.add_space(6.0);
    }
}

pub fn draw_tutorial_screen(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    pal: &Palette,
    sc: f32,
) -> bool {
    let mut dirty = false;
    let mut act = None;
    let total = tutorial::step_count().max(1);
    let step_idx = app.tutorial_step.min(total - 1);
    let step = &tutorial::STEPS[step_idx];
    let header_h = (22.0 * sc).round();
    let footer_h = (32.0 * sc).round();
    let fs = (12.5 * sc).clamp(11.0, 16.0);

    // Header bar with progress segments
    let hdr_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), header_h));
    let p = ui.painter();
    p.rect_filled(hdr_rect, 0.0, pal.top_bar_bg);
    p.rect_stroke(hdr_rect, 0.0, Stroke::new(1.0_f32, pal.panel_line));
    p.text(
        Pos2::new(hdr_rect.min.x + 10.0, hdr_rect.center().y),
        Align2::LEFT_CENTER,
        "LOOMTRAK STUDIO ACADEMY",
        font_ui_bold((12.0 * sc).clamp(10.0, 15.0)),
        pal.yellow,
    );
    let prog = format!("LESSON {:02}/{:02}", step_idx + 1, total);
    p.text(
        Pos2::new(hdr_rect.max.x - 10.0, hdr_rect.center().y),
        Align2::RIGHT_CENTER,
        prog,
        font_mono((11.0 * sc).clamp(9.5, 14.0)),
        pal.lcyan,
    );
    let seg_x0 = hdr_rect.min.x + 280.0 * sc;
    let seg_x1 = hdr_rect.max.x - 120.0 * sc;
    if seg_x1 > seg_x0 + total as f32 * 8.0 {
        let gap = 4.0;
        let seg_w = ((seg_x1 - seg_x0) / total as f32 - gap).max(6.0);
        for i in 0..total {
            let sx = seg_x0 + i as f32 * (seg_w + gap);
            let col = if i == step_idx {
                pal.yellow
            } else if i < step_idx {
                pal.lgreen
            } else {
                mix(pal.scope_bg, pal.lblue, 0.35)
            };
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(sx, hdr_rect.center().y - 3.5),
                    Vec2::new(seg_w, 7.0),
                ),
                0.0,
                col,
            );
        }
    }

    // Main lesson card
    let card_rect = Rect::from_min_max(
        Pos2::new(rect.min.x, hdr_rect.max.y + 4.0),
        Pos2::new(rect.max.x, rect.max.y - footer_h - 4.0),
    );
    let card_hdr_h = (24.0 * sc).round();
    let inner = panel_frame(ui, card_rect, step.title, pal.yellow, pal, card_hdr_h);
    let step_lbl = format!("STEP {:02}", step_idx + 1);
    ui.painter().text(
        Pos2::new(card_rect.max.x - 10.0, card_rect.min.y + card_hdr_h * 0.5),
        Align2::RIGHT_CENTER,
        step_lbl,
        font_mono((11.0 * sc).clamp(9.5, 13.5)),
        pal.lblue,
    );
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner.shrink(14.0)));
    egui::ScrollArea::vertical()
        .id_salt("lt_tutorial_scroll")
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            for para in step.body {
                ui.label(
                    egui::RichText::new(*para)
                        .font(font_ui(fs))
                        .color(pal.lgray),
                );
                ui.add_space(8.0);
            }

            ui.add_space(8.0);
            egui::Frame::none()
                .fill(pal.scope_bg)
                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                .inner_margin(egui::Margin::same(10.0))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("TRY THIS")
                            .font(font_ui_bold(fs))
                            .color(pal.yellow),
                    );
                    ui.add_space(4.0);
                    for item in step.try_it {
                        ui.label(
                            egui::RichText::new(format!("• {item}"))
                                .font(font_ui(fs))
                                .color(pal.lcyan),
                        );
                        ui.add_space(2.0);
                    }
                });

            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("KEYS")
                        .font(font_ui_bold(fs - 1.0))
                        .color(pal.dgray),
                );
                for key in step.keys {
                    egui::Frame::none()
                        .fill(pal.btn_bg)
                        .stroke(Stroke::new(1.0_f32, pal.lblue))
                        .inner_margin(egui::Margin::symmetric(8.0, 3.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(*key)
                                    .font(font_mono(fs - 1.0))
                                    .color(pal.white),
                            );
                        });
                }
            });

            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("Use buttons or Left/Right. Ctrl+T returns to this lesson.")
                    .font(font_ui(fs - 1.5))
                    .color(pal.dgray),
            );
        });

    // Footer buttons
    let ftr_rect = Rect::from_min_size(
        Pos2::new(rect.min.x, rect.max.y - footer_h),
        Vec2::new(rect.width(), footer_h),
    );
    let mut ftr = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(ftr_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    ftr.spacing_mut().item_spacing.x = 6.0;
    let bh = (footer_h - 6.0).max(20.0);
    let bfs = (11.5 * sc).clamp(10.0, 14.0);
    if bevel_button(
        &mut ftr,
        "< PREV",
        pal,
        false,
        Some(pal.white),
        None,
        Vec2::new(78.0 * sc, bh),
        bfs,
    )
    .clicked()
    {
        act = Some(Action::TutorialPrev);
    }
    let next_label = if step_idx + 1 >= total {
        "FINISH"
    } else {
        "NEXT >"
    };
    if bevel_button(
        &mut ftr,
        next_label,
        pal,
        true,
        Some(pal.yellow),
        None,
        Vec2::new(88.0 * sc, bh),
        bfs,
    )
    .clicked()
    {
        act = Some(Action::TutorialNext);
    }
    if step.target.is_some() {
        let lbl = format!("OPEN {} >", step.target_label);
        if bevel_button(
            &mut ftr,
            &lbl,
            pal,
            false,
            Some(pal.lcyan),
            None,
            Vec2::new(110.0 * sc, bh),
            bfs,
        )
        .clicked()
        {
            act = Some(Action::TutorialOpenTarget);
        }
    }
    ftr.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if bevel_button(
            ui,
            "EXIT TOUR",
            pal,
            false,
            Some(pal.white),
            None,
            Vec2::new(90.0 * sc, bh),
            bfs,
        )
        .clicked()
        {
            act = Some(Action::TutorialExit);
        }
    });

    if let Some(a) = act {
        app.execute_action(a);
        dirty = true;
    }
    dirty
}
