//! Audio diagnostics, recording, sample render/slice, MIDI export, and mix analysis dialogs.

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};

use crate::engine::Engine;
use crate::ui::app::{
    Action, App, AudioDevicesState, AudioRecordState, MidiExportScopeUi, MidiExportState,
    MixAnalysisState, SampleRenderScope, SampleRenderState, SampleSliceState, SliceDestinationUi,
    SliceModeUi, MIX_ANALYSIS_TABS, SLICE_GRID_DIVS,
};
use crate::ui_gpu::theme::{font_mono, font_ui, font_ui_bold, mix, Palette};
use crate::ui_gpu::widgets::{
    bevel_button, draw_vu_bar_ex, draw_waveform_pcm, peak_hold_step, rotary_knob,
};

use super::show_modal_frame;

fn audio_peak_color(eng: &Engine, db: f32, pal: &Palette) -> Color32 {
    if db <= -99.0 {
        pal.dgray
    } else if eng.hard_clip_frames_display() > 0 {
        pal.lred
    } else if !eng.limiter_enabled() {
        pal.yellow
    } else {
        pal.lgreen
    }
}

fn draw_db_tick_labels(
    p: &egui::Painter,
    bar_min_x: f32,
    bar_width: f32,
    y: f32,
    pal: &Palette,
    fs: f32,
) {
    let inner_min_x = bar_min_x + 1.0;
    let inner_w = (bar_width - 2.0).max(0.0);
    for (frac, lbl, align) in [
        (0.063f32, "-24", Align2::LEFT_TOP),
        (0.251, "-12", Align2::CENTER_TOP),
        (0.501, "-6", Align2::CENTER_TOP),
        (0.86, "0", Align2::CENTER_TOP),
    ] {
        let tx = (inner_min_x + inner_w * frac).round();
        let lx = if frac < 0.1 { inner_min_x } else { tx };
        p.text(
            Pos2::new(lx, y),
            align,
            lbl,
            font_mono(fs),
            pal.text_muted(),
        );
    }
}

fn draw_audio_bar(p: &egui::Painter, rect: Rect, frac: f32, pal: &Palette) {
    p.rect_filled(rect, 0.0, pal.scope_bg);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, pal.panel_line_dim),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(1.0);
    let f = frac.clamp(0.0, 1.0);
    if f <= 0.002 || inner.width() <= 2.0 {
        return;
    }
    let fill_w = inner.width() * f;
    let green_end = inner.width() * 0.65;
    let yellow_end = inner.width() * 0.85;
    let g_w = fill_w.min(green_end);
    if g_w > 0.0 {
        p.rect_filled(
            Rect::from_min_size(inner.min, Vec2::new(g_w, inner.height())),
            0.0,
            pal.lgreen,
        );
    }
    if fill_w > green_end {
        let y_w = (fill_w - green_end).min(yellow_end - green_end);
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(inner.min.x + green_end, inner.min.y),
                Vec2::new(y_w, inner.height()),
            ),
            0.0,
            pal.yellow,
        );
    }
    if fill_w > yellow_end {
        let r_w = fill_w - yellow_end;
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(inner.min.x + yellow_end, inner.min.y),
                Vec2::new(r_w, inner.height()),
            ),
            0.0,
            pal.lred,
        );
    }
}

pub(super) fn draw_audio_monitor(
    ctx: &egui::Context,
    app: &App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let mono_fs = (10.0 * sc).clamp(8.5, 12.0);
    let bh = (20.0 * sc).round();

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_audio",
        "AUDIO MONITOR & LIMITER",
        Vec2::new(600.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(
                egui::RichText::new("MONITOR")
                    .font(font_ui_bold(fs - 0.5))
                    .color(pal.lblue),
            );
            let dsp = eng.dsp_load;
            let dsp_pct = (dsp * 100.0).min(999.0).round() as u32;
            let dsp_col = if dsp >= 0.85 {
                pal.lred
            } else if dsp >= 0.60 {
                pal.yellow
            } else {
                pal.lgreen
            };
            ui.horizontal(|ui| {
                ui.add_sized(
                    [88.0 * sc, 13.0 * sc],
                    egui::Label::new(
                        egui::RichText::new("DSP LOAD")
                            .font(font_ui_bold(fs - 0.8))
                            .color(pal.dgray),
                    ),
                );
                let (br, _) =
                    ui.allocate_exact_size(Vec2::new(220.0 * sc, 12.0 * sc), Sense::hover());
                draw_audio_bar(ui.painter(), br, dsp.min(1.0), pal);
                ui.label(
                    egui::RichText::new(format!("{dsp_pct:>5}%"))
                        .font(font_mono(mono_fs))
                        .color(dsp_col),
                );
                ui.label(
                    egui::RichText::new("engine / buffer")
                        .font(font_ui(fs - 1.2))
                        .color(mix(pal.lblue, pal.dgray, 0.4)),
                );
            });

            let peak_db = eng.meter_peak_db();
            let peak_lin = if peak_db <= -99.0 {
                0.0
            } else {
                10.0_f32.powf(peak_db / 20.0).clamp(0.0, 1.0)
            };
            let peak_txt = if peak_db <= -99.0 {
                "  -inf".to_string()
            } else {
                format!("{peak_db:>6.1}")
            };
            let tick_h = (9.5 * sc).clamp(8.0, 11.0).round();
            let peak_bar_rect = ui
                .horizontal(|ui| {
                    ui.add_sized(
                        [88.0 * sc, 13.0 * sc],
                        egui::Label::new(
                            egui::RichText::new("PEAK dBFS")
                                .font(font_ui_bold(fs - 0.8))
                                .color(pal.dgray),
                        ),
                    );
                    let (br, _) =
                        ui.allocate_exact_size(Vec2::new(220.0 * sc, 12.0 * sc), Sense::hover());
                    let peak_hold = peak_hold_step(ui, "lt_audio_mon_peak", peak_lin);
                    draw_vu_bar_ex(ui.painter(), br, peak_lin, Some(peak_hold), true, pal);
                    ui.label(
                        egui::RichText::new(format!("{peak_txt} dBFS"))
                            .font(font_mono(mono_fs))
                            .color(audio_peak_color(eng, peak_db, pal)),
                    );
                    ui.label(
                        egui::RichText::new("pre-limiter, held")
                            .font(font_ui(fs - 1.2))
                            .color(mix(pal.lblue, pal.dgray, 0.4)),
                    );
                    br
                })
                .inner;
            let (tr, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), tick_h), Sense::hover());
            draw_db_tick_labels(
                ui.painter(),
                peak_bar_rect.min.x,
                peak_bar_rect.width(),
                tr.min.y - 1.0,
                pal,
                (mono_fs - 2.2).max(7.0),
            );

            ui.separator();
            ui.label(
                egui::RichText::new("PROTECTION & COUNTERS")
                    .font(font_ui_bold(fs - 0.5))
                    .color(pal.lblue),
            );
            let lim_on = eng.limiter_enabled();
            let reduction = eng.limiter_reduction_db();
            let lim_hits = eng.limiter_hits_display();
            let hard_clips = eng.hard_clip_frames_display();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("LIMITER")
                        .font(font_ui_bold(fs - 0.8))
                        .color(pal.dgray),
                );
                ui.label(
                    egui::RichText::new(if lim_on { "ON " } else { "OFF" })
                        .font(font_mono(mono_fs))
                        .color(if lim_on { pal.lgreen } else { pal.lred }),
                );
                ui.add_space(16.0);
                ui.label(
                    egui::RichText::new("CEILING")
                        .font(font_ui_bold(fs - 0.8))
                        .color(pal.dgray),
                );
                ui.label(
                    egui::RichText::new(format!("{:.1} dBFS", eng.limiter_ceiling_db()))
                        .font(font_mono(mono_fs))
                        .color(pal.lgray),
                );
                ui.add_space(16.0);
                ui.label(
                    egui::RichText::new("REDUCTION")
                        .font(font_ui_bold(fs - 0.8))
                        .color(pal.dgray),
                );
                ui.label(
                    egui::RichText::new(format!("{reduction:.1} dB"))
                        .font(font_mono(mono_fs))
                        .color(if reduction >= 0.05 {
                            pal.yellow
                        } else {
                            pal.dgray
                        }),
                );
            });
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("LIMITER HITS")
                        .font(font_ui_bold(fs - 0.8))
                        .color(pal.dgray),
                );
                ui.label(
                    egui::RichText::new(format!("{lim_hits} frames"))
                        .font(font_mono(mono_fs))
                        .color(if lim_hits > 0 { pal.yellow } else { pal.lgray }),
                );
                ui.add_space(24.0);
                ui.label(
                    egui::RichText::new("HARD CLIPS")
                        .font(font_ui_bold(fs - 0.8))
                        .color(pal.dgray),
                );
                ui.label(
                    egui::RichText::new(format!("{hard_clips} frames"))
                        .font(font_mono(mono_fs))
                        .color(if hard_clips > 0 { pal.lred } else { pal.lgray }),
                );
            });

            ui.separator();
            ui.label(
                egui::RichText::new("SETTINGS")
                    .font(font_ui_bold(fs - 0.5))
                    .color(pal.lblue),
            );
            ui.horizontal(|ui| {
                ui.add_sized(
                    [82.0 * sc, bh],
                    egui::Label::new(
                        egui::RichText::new("LIMITER")
                            .font(font_ui_bold(fs - 0.8))
                            .color(pal.dgray),
                    ),
                );
                if bevel_button(
                    ui,
                    if lim_on { "ON" } else { "OFF" },
                    pal,
                    lim_on,
                    Some(if lim_on { pal.lgreen } else { pal.lred }),
                    None,
                    Vec2::new(54.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::AudioToggleLimiter);
                }
                ui.label(
                    egui::RichText::new("Transparent lookahead peak limiter")
                        .font(font_ui(fs - 1.0))
                        .color(mix(pal.lblue, pal.dgray, 0.4)),
                );
            });
            ui.horizontal(|ui| {
                ui.add_sized(
                    [82.0 * sc, bh],
                    egui::Label::new(
                        egui::RichText::new("CEILING")
                            .font(font_ui_bold(fs - 0.8))
                            .color(pal.dgray),
                    ),
                );
                let active_preset = eng.limiter_ceiling_preset();
                for (i, label) in ["-0.2 dB", "-1 dB", "-3 dB", "-6 dB"].iter().enumerate() {
                    if bevel_button(
                        ui,
                        label,
                        pal,
                        i == active_preset,
                        Some(pal.white),
                        None,
                        Vec2::new(72.0 * sc, bh),
                        fs - 0.8,
                    )
                    .clicked()
                    {
                        *act = Some(Action::AudioSetCeiling(i));
                    }
                }
                ui.label(
                    egui::RichText::new("more headroom ->")
                        .font(font_ui(fs - 1.2))
                        .color(mix(pal.lblue, pal.dgray, 0.4)),
                );
            });
            ui.horizontal(|ui| {
                ui.add_sized(
                    [82.0 * sc, bh],
                    egui::Label::new(
                        egui::RichText::new(format!("MSTR {}%", eng.master_volume))
                            .font(font_mono(mono_fs - 0.2))
                            .color(if eng.master_volume > 100 {
                                pal.yellow
                            } else {
                                pal.lgray
                            }),
                    ),
                );
                if bevel_button(
                    ui,
                    "MSTR -5%",
                    pal,
                    false,
                    Some(pal.white),
                    None,
                    Vec2::new(78.0 * sc, bh),
                    fs - 0.8,
                )
                .clicked()
                {
                    *act = Some(Action::AudioLowerMaster);
                }
                if bevel_button(
                    ui,
                    "RESET COUNTERS",
                    pal,
                    false,
                    Some(pal.white),
                    None,
                    Vec2::new(118.0 * sc, bh),
                    fs - 0.8,
                )
                .clicked()
                {
                    *act = Some(Action::AudioResetCounters);
                }
                ui.label(
                    egui::RichText::new("explicit - no auto-gain")
                        .font(font_ui(fs - 1.2))
                        .color(mix(pal.lblue, pal.dgray, 0.4)),
                );
            });

            ui.separator();
            ui.label(
                egui::RichText::new("OUTPUT")
                    .font(font_ui_bold(fs - 0.5))
                    .color(pal.lblue),
            );
            ui.horizontal(|ui| {
                ui.add_sized(
                    [72.0 * sc, bh],
                    egui::Label::new(
                        egui::RichText::new("DEVICE")
                            .font(font_ui_bold(fs - 0.8))
                            .color(pal.dgray),
                    ),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&app.audio_label)
                            .font(font_mono(mono_fs - 0.2))
                            .color(if app.audio.is_live() {
                                pal.lgreen
                            } else {
                                pal.lred
                            }),
                    )
                    .truncate(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "DEVICE [D]",
                        pal,
                        false,
                        Some(pal.white),
                        None,
                        Vec2::new(98.0 * sc, bh),
                        fs - 0.8,
                    )
                    .clicked()
                    {
                        *act = Some(Action::OpenAudioDevices);
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.add_sized(
                    [72.0 * sc, bh],
                    egui::Label::new(
                        egui::RichText::new("BUFFER")
                            .font(font_ui_bold(fs - 0.8))
                            .color(pal.dgray),
                    ),
                );
                let pref = app.audio.buffer_preference();
                for opt in crate::audio::BUFFER_OPTIONS {
                    let lbl = match opt {
                        Some(frames) => format!("{frames}"),
                        None => "AUTO".to_string(),
                    };
                    if bevel_button(
                        ui,
                        &lbl,
                        pal,
                        pref == opt,
                        Some(pal.white),
                        None,
                        Vec2::new(46.0 * sc, bh),
                        fs - 0.8,
                    )
                    .clicked()
                    {
                        *act = Some(Action::AudioSetBuffer(opt.unwrap_or(0)));
                    }
                }
                let running = match app.audio.effective_buffer() {
                    Some(frames) => format!("now {frames} frames"),
                    None if app.audio.is_live() => "now device default".to_string(),
                    None => "no stream".to_string(),
                };
                ui.label(
                    egui::RichText::new(running)
                        .font(font_mono(mono_fs - 0.5))
                        .color(pal.dgray),
                );
            });
            ui.horizontal(|ui| {
                ui.add_sized(
                    [72.0 * sc, bh],
                    egui::Label::new(
                        egui::RichText::new("REC OFFSET")
                            .font(font_ui_bold(fs - 0.8))
                            .color(pal.dgray),
                    ),
                );
                if bevel_button(
                    ui,
                    "-5",
                    pal,
                    false,
                    Some(pal.white),
                    None,
                    Vec2::new(38.0 * sc, bh),
                    fs - 0.8,
                )
                .clicked()
                {
                    *act = Some(Action::AudioRecordOffset(-5));
                }
                if bevel_button(
                    ui,
                    "+5",
                    pal,
                    false,
                    Some(pal.white),
                    None,
                    Vec2::new(38.0 * sc, bh),
                    fs - 0.8,
                )
                .clicked()
                {
                    *act = Some(Action::AudioRecordOffset(5));
                }
                if bevel_button(
                    ui,
                    "0",
                    pal,
                    false,
                    Some(pal.white),
                    None,
                    Vec2::new(38.0 * sc, bh),
                    fs - 0.8,
                )
                .clicked()
                {
                    *act = Some(Action::AudioRecordOffsetReset);
                }
                ui.label(
                    egui::RichText::new(app.midi_record_offset_label())
                        .font(font_mono(mono_fs - 0.3))
                        .color(if app.midi_record_offset_ms == 0 {
                            pal.dgray
                        } else {
                            pal.lgray
                        }),
                );
            });

            let (warning, warn_col) = if hard_clips > 0 {
                (
                    "HARD CLIPPING DETECTED - turn limiter ON or lower MSTR.",
                    pal.lred,
                )
            } else if dsp >= 0.85 {
                (
                    "HIGH DSP LOAD - audio may crackle; close apps or try --scale 1.",
                    pal.yellow,
                )
            } else if !lim_on {
                (
                    "Limiter bypassed - output is hard-clamped at 0 dBFS.",
                    pal.yellow,
                )
            } else if eng.limiter_hits > 0 {
                (
                    "Limiter is catching peaks - lower MSTR for more dynamics.",
                    pal.yellow,
                )
            } else {
                ("Headroom looks healthy - no clipping detected.", pal.lgreen)
            };
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(warning)
                    .font(font_ui_bold(fs - 0.5))
                    .color(warn_col),
            );
            ui.label(
                egui::RichText::new(
                    "DSP: engine render / buffer. PEAK: held pre-limiter, 8x/s refresh.",
                )
                .font(font_ui(fs - 1.3))
                .color(mix(pal.lblue, pal.dgray, 0.4)),
            );
            ui.label(
                egui::RichText::new(
                    "L: limiter-limited frames. C: hard-clipped frames when limiter is OFF.",
                )
                .font(font_ui(fs - 1.3))
                .color(mix(pal.lblue, pal.dgray, 0.4)),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(
                        "L lim  <> ceil  M mstr  R reset  D dev  B buf  -/+ offset",
                    )
                    .font(font_ui(fs - 1.2))
                    .color(mix(pal.lblue, pal.dgray, 0.45)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CLOSE",
                        pal,
                        true,
                        Some(pal.yellow),
                        None,
                        Vec2::new(76.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::AudioClose);
                    }
                });
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::AudioClose);
    }
    false
}

pub(super) fn draw_audio_devices(
    ctx: &egui::Context,
    app: &App,
    state: &AudioDevicesState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let row_h = (20.0 * sc).round();
    let bh = (20.0 * sc).round();
    let status = match app.audio.info() {
        Some(info) => {
            let buffer = info
                .buffer_frames
                .map_or_else(String::new, |frames| format!("  {frames} frames"));
            format!(
                "{} @ {} Hz  {} ch  {:?}{buffer}",
                info.device_name, info.sample_rate, info.channels, info.format
            )
        }
        None => app.audio_label.clone(),
    };
    let current = app.audio.device();

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_adevs",
        "AUDIO OUTPUT DEVICE",
        Vec2::new(540.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&status)
                        .font(font_mono(fs - 0.5))
                        .color(if app.audio.is_live() {
                            pal.lgreen
                        } else {
                            pal.yellow
                        }),
                )
                .truncate(),
            );
            ui.add_space(4.0);
            egui::Frame::NONE
                .fill(pal.scope_bg)
                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                .inner_margin(egui::Margin::same(2))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("lt_adevs_scroll")
                        .max_height(225.0 * sc)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let total = 1 + state.devices.len();
                            for i in 0..total {
                                let name = if i == 0 {
                                    "System default"
                                } else {
                                    state.devices[i - 1].name.as_str()
                                };
                                let active = match current {
                                    None => i == 0,
                                    Some(cur_name) => {
                                        i > 0 && state.devices[i - 1].name == cur_name
                                    }
                                };
                                let sel = i == state.selected;
                                let (rr, resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width() - 4.0, row_h),
                                    Sense::click(),
                                );
                                let p = ui.painter();
                                p.rect_filled(
                                    rr,
                                    0.0,
                                    if sel {
                                        pal.select_bg
                                    } else if resp.hovered() {
                                        pal.btn_bg_hover
                                    } else {
                                        pal.scope_bg
                                    },
                                );
                                if active {
                                    p.text(
                                        Pos2::new(rr.min.x + 5.0, rr.center().y),
                                        Align2::LEFT_CENTER,
                                        "*",
                                        font_mono(fs - 0.5),
                                        pal.yellow,
                                    );
                                }
                                let fg = if sel {
                                    pal.yellow
                                } else if active {
                                    pal.lcyan
                                } else {
                                    pal.lgray
                                };
                                p.text(
                                    Pos2::new(rr.min.x + 17.0, rr.center().y),
                                    Align2::LEFT_CENTER,
                                    name,
                                    font_mono(fs - 0.5),
                                    fg,
                                );
                                if resp.clicked() {
                                    *act = Some(Action::AudioDeviceSelect(i));
                                }
                            }
                        });
                });
            let failed = state.message.starts_with("Could not");
            if !state.message.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(&state.message)
                        .font(font_ui(fs - 0.5))
                        .color(if failed { pal.lred } else { pal.lgray }),
                );
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Enter use  Up/Down  R rescan  Esc back")
                        .font(font_ui(fs - 1.0))
                        .color(mix(pal.lblue, pal.lgray, 0.35)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if bevel_button(
                        ui,
                        "CLOSE",
                        pal,
                        true,
                        Some(pal.yellow),
                        None,
                        Vec2::new(80.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::AudioDevicesClose);
                    }
                    if bevel_button(
                        ui,
                        "RESCAN",
                        pal,
                        false,
                        Some(pal.white),
                        None,
                        Vec2::new(84.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::AudioDeviceRescan);
                    }
                });
            });
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::AudioDevicesClose);
    }
    false
}

fn db_text(peak: f32) -> String {
    if peak <= 1e-5 {
        "-inf".to_string()
    } else {
        format!("{:>6.1}", 20.0 * peak.max(1e-6).log10())
    }
}

fn fmt_time(seconds: f64) -> String {
    let total = seconds.max(0.0);
    let mins = (total / 60.0).floor() as u32;
    let secs = total - mins as f64 * 60.0;
    format!("{mins:02}:{secs:05.2}")
}

fn draw_input_meter(
    ui: &mut egui::Ui,
    label: &str,
    peak: f32,
    label_col: Color32,
    show_ticks: bool,
    pal: &Palette,
    sc: f32,
    mono_fs: f32,
) {
    let frac = peak.clamp(0.0, 1.0);
    let col = if frac >= 0.86 {
        pal.lred
    } else if frac >= 0.66 {
        pal.yellow
    } else {
        pal.lgreen
    };
    let bar_rect = ui
        .horizontal(|ui| {
            ui.label(
                egui::RichText::new(label)
                    .font(font_mono(mono_fs))
                    .color(label_col),
            );
            let mw = (200.0 * sc).round();
            let (br, _) = ui.allocate_exact_size(Vec2::new(mw, 11.0 * sc), Sense::hover());
            let peak_hold = peak_hold_step(ui, ("lt_arec_in", label), frac);
            draw_vu_bar_ex(ui.painter(), br, frac, Some(peak_hold), true, pal);
            ui.label(
                egui::RichText::new(format!("{} dBFS", db_text(peak)))
                    .font(font_mono(mono_fs - 0.5))
                    .color(if peak <= 1e-5 { pal.dgray } else { col }),
            );
            br
        })
        .inner;
    if show_ticks {
        let tick_h = (9.5 * sc).clamp(8.0, 11.0).round();
        let (tr, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), tick_h), Sense::hover());
        draw_db_tick_labels(
            ui.painter(),
            bar_rect.min.x,
            bar_rect.width(),
            tr.min.y,
            pal,
            (mono_fs - 2.2).max(7.0),
        );
    }
}

pub(super) fn draw_audio_record(
    ctx: &egui::Context,
    app: &App,
    state: &AudioRecordState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let mono_fs = (10.0 * sc).clamp(8.5, 12.0);
    let bh = (21.0 * sc).round();
    let grid_mode = app.grid.record_intent;
    let recorder = app.recorder.as_ref();
    let ready = recorder.is_some();
    let opening = app.recorder_opening();

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_arec",
        if grid_mode {
            "RECORD AUDIO - NEW GRID"
        } else {
            "RECORD AUDIO"
        },
        Vec2::new(620.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            // Stream info line.
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("INPUT")
                        .font(font_ui_bold(fs - 0.5))
                        .color(pal.lblue),
                );
                let (txt, col) = if let Some(rec) = recorder {
                    (rec.info().label(), pal.lgreen)
                } else {
                    ("no input stream open".to_string(), pal.yellow)
                };
                ui.label(egui::RichText::new(txt).font(font_mono(mono_fs)).color(col));
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("INPUT DEVICE")
                        .font(font_ui_bold(fs - 0.5))
                        .color(pal.lblue),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "RESCAN",
                        pal,
                        false,
                        Some(pal.white),
                        None,
                        Vec2::new(74.0 * sc, bh - 2.0),
                        fs - 0.8,
                    )
                    .clicked()
                    {
                        *act = Some(Action::RecorderRescan);
                    }
                });
            });
            egui::Frame::NONE
                .fill(pal.scope_bg)
                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                .inner_margin(egui::Margin::same(2))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("lt_arec_devs")
                        .max_height(120.0 * sc)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            for i in 0..(1 + state.devices.len()) {
                                let name = if i == 0 {
                                    "System default"
                                } else {
                                    state.devices[i - 1].name.as_str()
                                };
                                let sel = i == state.device_row;
                                let fg = if sel {
                                    pal.yellow
                                } else if i == 0 {
                                    pal.lcyan
                                } else {
                                    pal.lgray
                                };
                                if bevel_button(
                                    ui,
                                    &format!("{} {name}", if sel { ">" } else { " " }),
                                    pal,
                                    sel,
                                    Some(fg),
                                    None,
                                    Vec2::new(ui.available_width() - 4.0, bh - 2.0),
                                    fs - 0.8,
                                )
                                .clicked()
                                {
                                    *act = Some(Action::RecorderDeviceSelect(i));
                                }
                            }
                        });
                });

            let msg = if state.message.is_empty() {
                "Select an input device, then start recording."
            } else {
                state.message.as_str()
            };
            let msg_col = if ready {
                if state.recording {
                    pal.lred
                } else {
                    pal.lgray
                }
            } else {
                pal.lred
            };
            ui.add_space(3.0);
            ui.label(
                egui::RichText::new(msg)
                    .font(font_ui(fs - 0.6))
                    .color(msg_col),
            );
            ui.add_space(4.0);

            // Live input level meters + recording timer cards.
            let (peak_l, peak_r) = recorder.map_or((0.0, 0.0), |rec| rec.peaks());
            let seconds = recorder.map_or(0.0, |rec| rec.seconds());
            let frames = recorder.map_or(0, |rec| rec.frames());
            ui.columns(2, |cols| {
                egui::Frame::NONE
                    .fill(pal.scope_bg)
                    .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                    .inner_margin(egui::Margin::same(6))
                    .show(&mut cols[0], |ui| {
                        ui.label(
                            egui::RichText::new("INPUT LEVELS")
                                .font(font_ui_bold(fs - 0.8))
                                .color(pal.lblue),
                        );
                        draw_input_meter(ui, "L", peak_l, pal.lcyan, false, pal, sc, mono_fs);
                        draw_input_meter(ui, "R", peak_r, pal.lgreen, true, pal, sc, mono_fs);
                    });
                egui::Frame::NONE
                    .fill(pal.scope_bg)
                    .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                    .inner_margin(egui::Margin::same(6))
                    .show(&mut cols[1], |ui| {
                        ui.label(
                            egui::RichText::new("TIME")
                                .font(font_ui_bold(fs - 0.8))
                                .color(pal.lblue),
                        );
                        let time_col = if state.recording {
                            pal.lred
                        } else if ready {
                            pal.yellow
                        } else {
                            pal.dgray
                        };
                        ui.horizontal(|ui| {
                            egui::Frame::NONE
                                .fill(pal.black)
                                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                                .inner_margin(egui::Margin::symmetric(8, 3))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(fmt_time(seconds))
                                            .font(font_mono(fs + 1.5))
                                            .color(time_col),
                                    );
                                });
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new("FRAMES")
                                        .font(font_ui_bold(fs - 1.5))
                                        .color(pal.dgray),
                                );
                                ui.label(
                                    egui::RichText::new(format!("{frames}"))
                                        .font(font_mono(mono_fs))
                                        .color(if ready { pal.lgray } else { pal.dgray }),
                                );
                            });
                        });
                    });
            });

            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("DESTINATION")
                    .font(font_ui_bold(fs - 0.5))
                    .color(pal.lblue),
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if bevel_button(
                    ui,
                    "NEW INSTRUMENT",
                    pal,
                    state.target_new || grid_mode,
                    Some(if state.target_new || grid_mode {
                        pal.yellow
                    } else {
                        pal.lgray
                    }),
                    None,
                    Vec2::new(150.0 * sc, bh + 1.0),
                    fs - 0.6,
                )
                .clicked()
                {
                    *act = Some(Action::RecorderSetTarget(true));
                }
                if bevel_button(
                    ui,
                    "CURRENT INSTRUMENT",
                    pal,
                    !state.target_new && !grid_mode,
                    Some(if grid_mode {
                        pal.dgray
                    } else if !state.target_new {
                        pal.yellow
                    } else {
                        pal.lgray
                    }),
                    None,
                    Vec2::new(170.0 * sc, bh + 1.0),
                    fs - 0.6,
                )
                .clicked()
                    && !grid_mode
                {
                    *act = Some(Action::RecorderSetTarget(false));
                }
                let slice_on = state.slice_after || grid_mode;
                if bevel_button(
                    ui,
                    if slice_on {
                        "SLICE AFTER: ON"
                    } else {
                        "SLICE AFTER: OFF"
                    },
                    pal,
                    slice_on,
                    Some(if slice_on { pal.yellow } else { pal.lgray }),
                    None,
                    Vec2::new(150.0 * sc, bh + 1.0),
                    fs - 0.6,
                )
                .clicked()
                {
                    *act = Some(Action::RecorderToggleSliceAfter);
                }
            });
            let target_note = if grid_mode {
                "GRID mode: new instrument -> Slice -> Instrument Group + GRID."
            } else {
                match (state.target_new, state.slice_after) {
                    (true, true) => "New instrument; Slice planner opens after stopping.",
                    (true, false) => "New instrument with this take (undoable).",
                    (false, true) => "Current instrument; Slice planner opens after stopping.",
                    (false, false) => "Adds the take as a sample on the current instrument.",
                }
            };
            ui.label(
                egui::RichText::new(target_note)
                    .font(font_ui(fs - 0.8))
                    .color(pal.lgray),
            );
            ui.add_space(6.0);

            let (btn_label, btn_col) = if state.recording {
                if grid_mode {
                    ("STOP & SLICE TO GRID [Enter]", pal.lred)
                } else if state.slice_after {
                    ("STOP & SLICE [Enter]", pal.lred)
                } else {
                    ("STOP & ADD [Enter]", pal.lred)
                }
            } else if ready {
                if grid_mode {
                    ("START GRID RECORDING [Enter]", pal.lgreen)
                } else {
                    ("START RECORDING [Enter]", pal.lgreen)
                }
            } else if opening {
                ("OPENING INPUT...", pal.yellow)
            } else {
                ("NO INPUT DEVICE [Enter]", pal.dgray)
            };
            ui.horizontal(|ui| {
                if bevel_button(
                    ui,
                    btn_label,
                    pal,
                    state.recording,
                    Some(btn_col),
                    Some(mix(
                        pal.scope_bg,
                        if state.recording { pal.red } else { pal.blue },
                        0.28,
                    )),
                    Vec2::new(260.0 * sc, bh + 4.0),
                    fs,
                )
                .clicked()
                {
                    *act = Some(Action::RecorderToggle);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CLOSE [Esc]",
                        pal,
                        false,
                        Some(pal.lgray),
                        None,
                        Vec2::new(100.0 * sc, bh + 2.0),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::AudioRecordClose);
                    }
                });
            });
            ui.label(
                egui::RichText::new(
                    "Enter rec  Up/Dn device  R rescan  T target  S slice-after  Esc close",
                )
                .font(font_ui(fs - 1.2))
                .color(mix(pal.lblue, pal.lgray, 0.35)),
            );
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::AudioRecordClose);
    }
    false
}

pub(super) fn draw_sample_render(
    ctx: &egui::Context,
    eng: &Engine,
    state: &SampleRenderState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let bh = (21.0 * sc).round();
    let channels = eng.module.channels.max(1);
    let ch = (state.channel + 1).min(channels);
    let ch_active = state.scope == SampleRenderScope::Channel;

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_srender",
        "RENDER TO SAMPLE",
        Vec2::new(560.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.label(
                egui::RichText::new(
                    "Bounce audio offline at 44.1 kHz stereo into a normal sample.",
                )
                .font(font_ui(fs - 0.3))
                .color(pal.lgray),
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("SCOPE")
                    .font(font_ui_bold(fs - 0.5))
                    .color(pal.lblue),
            );
            ui.horizontal(|ui| {
                for scope in [
                    SampleRenderScope::Pattern,
                    SampleRenderScope::Channel,
                    SampleRenderScope::Song,
                ] {
                    let active = state.scope == scope;
                    if bevel_button(
                        ui,
                        scope.label(),
                        pal,
                        active,
                        Some(if active { pal.yellow } else { pal.lgray }),
                        None,
                        Vec2::new(104.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::SampleRenderScope(scope.index()));
                    }
                }
            });
            let row_desc = match state.scope {
                SampleRenderScope::Pattern => {
                    "Current pattern through the live mixer and mute/solo."
                }
                SampleRenderScope::Channel => {
                    "Only this channel is audible; fader, pan and width are kept."
                }
                SampleRenderScope::Song => {
                    "Whole order list once with mixer and arranger lanes (max 2:00)."
                }
            };
            ui.label(
                egui::RichText::new(row_desc)
                    .font(font_ui(fs - 0.5))
                    .color(pal.lgray),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_sized(
                    [82.0 * sc, bh],
                    egui::Label::new(
                        egui::RichText::new("CHANNEL")
                            .font(font_ui_bold(fs - 0.5))
                            .color(if ch_active { pal.lblue } else { pal.dgray }),
                    ),
                );
                if bevel_button(
                    ui,
                    "<",
                    pal,
                    false,
                    Some(if ch_active { pal.white } else { pal.dgray }),
                    None,
                    Vec2::new(24.0 * sc, bh),
                    fs,
                )
                .clicked()
                {
                    *act = Some(Action::SampleRenderChannel(-1));
                }
                let (vr, _) = ui.allocate_exact_size(Vec2::new(82.0 * sc, bh), Sense::hover());
                let vp = ui.painter();
                vp.rect_filled(vr, 0.0, pal.scope_bg);
                vp.rect_stroke(
                    vr,
                    0.0,
                    Stroke::new(
                        1.0_f32,
                        if ch_active {
                            pal.yellow
                        } else {
                            pal.panel_line_dim
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                vp.text(
                    vr.center(),
                    Align2::CENTER_CENTER,
                    format!("CH {ch:02X}/{channels:02X}"),
                    font_mono(fs - 0.3),
                    if ch_active { pal.yellow } else { pal.dgray },
                );
                if bevel_button(
                    ui,
                    ">",
                    pal,
                    false,
                    Some(if ch_active { pal.white } else { pal.dgray }),
                    None,
                    Vec2::new(24.0 * sc, bh),
                    fs,
                )
                .clicked()
                {
                    *act = Some(Action::SampleRenderChannel(1));
                }
                ui.label(
                    egui::RichText::new(if ch_active {
                        "Up/Down changes channel."
                    } else {
                        "Pick CHANNEL scope to isolate one."
                    })
                    .font(font_ui(fs - 1.0))
                    .color(mix(pal.lblue, pal.dgray, 0.4)),
                );
            });
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("DESTINATION")
                    .font(font_ui_bold(fs - 0.5))
                    .color(pal.lblue),
            );
            ui.horizontal(|ui| {
                if bevel_button(
                    ui,
                    "NEW INSTRUMENT",
                    pal,
                    state.target_new,
                    Some(if state.target_new {
                        pal.yellow
                    } else {
                        pal.lgray
                    }),
                    None,
                    Vec2::new(150.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::SampleRenderSetTarget(true));
                }
                if bevel_button(
                    ui,
                    "CURRENT INSTRUMENT",
                    pal,
                    !state.target_new,
                    Some(if !state.target_new {
                        pal.yellow
                    } else {
                        pal.lgray
                    }),
                    None,
                    Vec2::new(172.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::SampleRenderSetTarget(false));
                }
            });
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("OUTPUT")
                    .font(font_ui_bold(fs - 0.5))
                    .color(pal.lblue),
            );
            ui.horizontal(|ui| {
                if bevel_button(
                    ui,
                    &format!("NORMALIZE: {}", if state.normalize { "ON" } else { "OFF" }),
                    pal,
                    state.normalize,
                    Some(if state.normalize {
                        pal.yellow
                    } else {
                        pal.lgray
                    }),
                    None,
                    Vec2::new(140.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::SampleRenderToggleNormalize);
                }
                ui.label(
                    egui::RichText::new(if state.normalize {
                        "Peak scaled to 0.95 after end fade."
                    } else {
                        "Keeps mix level (normalize later)."
                    })
                    .font(font_ui(fs - 0.8))
                    .color(mix(pal.lblue, pal.lgray, 0.35)),
                );
            });
            let dest_note = if state.target_new {
                "Result becomes a new instrument (undoable)."
            } else {
                "Result is added as a new sample in the current instrument."
            };
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(dest_note)
                    .font(font_ui(fs - 0.5))
                    .color(pal.lgray),
            );
            if !state.message.is_empty() {
                ui.label(
                    egui::RichText::new(&state.message)
                        .font(font_ui(fs - 0.5))
                        .color(if state.message.starts_with("Rendering") {
                            pal.yellow
                        } else {
                            pal.lred
                        }),
                );
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if bevel_button(
                    ui,
                    "RENDER [Enter]",
                    pal,
                    true,
                    Some(pal.white),
                    None,
                    Vec2::new(142.0 * sc, bh + 1.0),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::SampleRenderConfirm);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CANCEL [Esc]",
                        pal,
                        false,
                        None,
                        None,
                        Vec2::new(112.0 * sc, bh + 1.0),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::SampleRenderCancel);
                    }
                });
            });
            ui.label(
                egui::RichText::new("Left/Right scope  Up/Down ch  T target  N norm  Enter render")
                    .font(font_ui(fs - 1.2))
                    .color(mix(pal.lblue, pal.lgray, 0.35)),
            );
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::SampleRenderCancel);
    }
    false
}

pub(super) fn draw_sample_slice(
    ctx: &egui::Context,
    app: &mut App,
    eng: &Engine,
    state: &SampleSliceState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.0);
    let bh = (21.0 * sc).round();
    let smp = eng
        .module
        .instruments
        .get(state.slot)
        .and_then(|i| i.samples.get(state.sample));
    let preview_pos = eng.preview_sample_pos((state.slot + 1) as u16, state.sample);
    let playing_slice = if preview_pos.is_some() {
        app.slice_preview.map(|p| p.slice)
    } else {
        None
    };

    let mut sens_edit: Option<f32> = None;
    let mut pick_slice: Option<usize> = None;
    let mut manual_marker_click: Option<usize> = None;

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_slice",
        "SLICE SAMPLE",
        Vec2::new(760.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let frames = smp.map(|s| s.frames()).unwrap_or(0);
            let region_frames = state.region_end.saturating_sub(state.region_start);
            let native_rate = smp
                .map(|s| crate::sample_edit::sample_native_rate(s.rel_note, s.finetune))
                .unwrap_or(8363.0)
                .max(1.0);
            let secs = region_frames as f32 / native_rate;
            let src_info = match smp {
                Some(s) => {
                    let nm: String = s.name.chars().take(20).collect();
                    format!(
                        "SRC I{:02X}  '{nm}'  {frames} fr  |  REGION {}..{} ({secs:.2}s)",
                        state.slot + 1,
                        state.region_start,
                        state.region_end
                    )
                }
                None => "SOURCE SAMPLE UNAVAILABLE".to_string(),
            };
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(src_info)
                        .font(font_mono(fs - 0.5))
                        .color(pal.lgray),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(si) = state.selected_slice {
                        if let Some(&(sa, sb)) = state.slices.get(si) {
                            let s_ms = ((sb.saturating_sub(sa)) as f32 / native_rate * 1000.0)
                                .round() as u32;
                            ui.label(
                                egui::RichText::new(format!(
                                    "SLICE {}/{} · {s_ms} ms",
                                    si + 1,
                                    state.slices.len()
                                ))
                                .font(font_mono(fs - 0.6))
                                .color(pal.yellow),
                            );
                        }
                    } else if state.slices.len() >= 2 {
                        ui.label(
                            egui::RichText::new("Click slice strip to select & audition")
                                .font(font_ui(fs - 1.1))
                                .color(mix(pal.lblue, pal.lgray, 0.35)),
                        );
                    }
                });
            });

            // Waveform area with top clickable slice audition strip + stereo-aware body.
            let total_w = ui.available_width();
            let strip_h = (18.0 * sc).round();
            let body_h = (136.0 * sc).round();
            let (full_r, _) =
                ui.allocate_exact_size(Vec2::new(total_w, strip_h + body_h), Sense::hover());
            let strip_r = Rect::from_min_size(full_r.min, Vec2::new(total_w, strip_h));
            let body_r = Rect::from_min_size(
                Pos2::new(full_r.min.x, strip_r.max.y),
                Vec2::new(total_w, body_h),
            );

            let s_resp = ui.interact(strip_r, ui.scope_id().with("slice_strip"), Sense::click());
            let w_resp = ui.interact(body_r, ui.scope_id().with("slice_wave"), Sense::click());

            let p = ui.painter();
            p.rect_filled(full_r, 0.0, pal.scope_bg);
            p.rect_stroke(
                full_r,
                0.0,
                Stroke::new(1.0_f32, pal.panel_line),
                egui::StrokeKind::Inside,
            );

            if let Some(s) = smp {
                let len = s.frames();
                if len > 0 {
                    let region = (state.region_start.min(len), state.region_end.min(len));
                    let play_frame = preview_pos.map(|pos| pos.max(0.0).round() as usize);
                    draw_waveform_pcm(
                        p,
                        body_r.shrink(1.0),
                        &s.data,
                        0,
                        len,
                        pal.lcyan,
                        pal.lcyan,
                        Some(region),
                        play_frame,
                        pal,
                    );
                    let range_x = |frame: usize| -> f32 {
                        body_r.min.x
                            + 1.0
                            + (frame.min(len) as f32 / len as f32) * (body_r.width() - 2.0)
                    };

                    // Compute removed gaps when slices_customized.
                    let mut gaps: Vec<(usize, usize)> = Vec::new();
                    if state.slices_customized && state.slices.len() >= 2 {
                        let mut cursor = region.0;
                        for &(a, b) in &state.slices {
                            let a = a.clamp(region.0, region.1);
                            let b = b.clamp(region.0, region.1);
                            if a > cursor {
                                gaps.push((cursor, a));
                            }
                            cursor = cursor.max(b);
                        }
                        if cursor < region.1 {
                            gaps.push((cursor, region.1));
                        }
                    }

                    // Shaded REMOVED gap regions in waveform body.
                    for &(a, b) in &gaps {
                        let x0 = range_x(a);
                        let x1 = range_x(b);
                        if x1 <= x0 {
                            continue;
                        }
                        let gr = Rect::from_min_max(
                            Pos2::new(x0, body_r.min.y + 1.0),
                            Pos2::new(x1, body_r.max.y - 1.0),
                        );
                        p.rect_filled(gr, 0.0, Color32::from_rgba_unmultiplied(8, 10, 16, 200));
                        p.rect_stroke(
                            gr,
                            0.0,
                            Stroke::new(1.0_f32, pal.panel_line_dim),
                            egui::StrokeKind::Inside,
                        );
                        if gr.width() >= 58.0 {
                            p.text(
                                gr.center(),
                                Align2::CENTER_CENTER,
                                "REMOVED",
                                font_mono(fs - 2.0),
                                mix(pal.lblue, pal.lgray, 0.35),
                            );
                        }
                    }

                    // Green region edges.
                    for edge in [region.0, region.1] {
                        let ex = range_x(edge);
                        p.line_segment(
                            [
                                Pos2::new(ex, body_r.min.y + 1.0),
                                Pos2::new(ex, body_r.max.y - 1.0),
                            ],
                            Stroke::new(1.5_f32, pal.lgreen),
                        );
                    }

                    // Active slice boundaries (+ yellow square manual marker dots).
                    let interior = state.bounds.len().saturating_sub(2);
                    for &(a, b) in &state.slices {
                        for edge in [a, b] {
                            if edge <= region.0 || edge >= region.1 {
                                continue;
                            }
                            let mx = range_x(edge);
                            let col = if state.mode == SliceModeUi::Manual {
                                pal.white
                            } else {
                                pal.lcyan
                            };
                            p.line_segment(
                                [
                                    Pos2::new(mx, body_r.min.y + 1.0),
                                    Pos2::new(mx, body_r.max.y - 1.0),
                                ],
                                Stroke::new(1.1_f32, col),
                            );
                            if state.mode == SliceModeUi::Manual {
                                p.rect_filled(
                                    Rect::from_min_size(
                                        Pos2::new(mx - 2.5, body_r.min.y + 1.0),
                                        Vec2::splat(5.0),
                                    ),
                                    0.0,
                                    pal.yellow,
                                );
                            }
                        }
                    }

                    // Selected slice yellow highlight + edges.
                    if let Some(&(sa, sb)) = state.selected_slice.and_then(|i| state.slices.get(i))
                    {
                        let x0 = range_x(sa);
                        let x1 = range_x(sb);
                        p.rect_filled(
                            Rect::from_min_max(
                                Pos2::new(x0, body_r.min.y + 1.0),
                                Pos2::new(x1, body_r.max.y - 1.0),
                            ),
                            0.0,
                            Color32::from_rgba_unmultiplied(255, 220, 80, 32),
                        );
                        for ex in [x0, x1] {
                            p.line_segment(
                                [
                                    Pos2::new(ex, body_r.min.y + 1.0),
                                    Pos2::new(ex, body_r.max.y - 1.0),
                                ],
                                Stroke::new(1.5_f32, pal.yellow),
                            );
                        }
                    }

                    // Top clickable audition strip.
                    let count = state.slices.len();
                    if count >= 2 {
                        for &(a, b) in &gaps {
                            let x0 = range_x(a);
                            let x1 = range_x(b);
                            if x1 <= x0 {
                                continue;
                            }
                            let gr = Rect::from_min_max(
                                Pos2::new(x0, strip_r.min.y + 1.0),
                                Pos2::new(x1 - 1.0, strip_r.max.y - 1.0),
                            );
                            p.rect_filled(gr, 0.0, pal.black);
                            p.rect_stroke(
                                gr,
                                0.0,
                                Stroke::new(1.0_f32, pal.panel_line_dim),
                                egui::StrokeKind::Inside,
                            );
                            if gr.width() >= 20.0 {
                                p.text(
                                    gr.center(),
                                    Align2::CENTER_CENTER,
                                    "X",
                                    font_mono(fs - 2.0),
                                    pal.dgray,
                                );
                            }
                        }
                        for (i, &(a, b)) in state.slices.iter().enumerate() {
                            let x0 = range_x(a);
                            let x1 = range_x(b);
                            if x1 <= x0 {
                                continue;
                            }
                            let sr = Rect::from_min_max(
                                Pos2::new(x0, strip_r.min.y + 1.0),
                                Pos2::new(x1 - 1.0, strip_r.max.y - 1.0),
                            );
                            let active = playing_slice == Some(i);
                            let selected = state.selected_slice == Some(i);
                            let hovered = s_resp.hovered()
                                && s_resp.hover_pos().is_some_and(|pos| sr.contains(pos));
                            let (bg, border, fg) = if active {
                                (
                                    pal.select_bg,
                                    if selected { pal.white } else { pal.yellow },
                                    if selected { pal.white } else { pal.yellow },
                                )
                            } else if selected {
                                (mix(pal.select_bg, pal.white, 0.14), pal.white, pal.white)
                            } else if hovered {
                                (pal.btn_bg_hover, pal.yellow, pal.yellow)
                            } else if i % 2 == 0 {
                                (mix(pal.scope_bg, pal.blue, 0.25), pal.panel_line, pal.lblue)
                            } else {
                                (
                                    mix(pal.scope_bg, pal.blue, 0.14),
                                    pal.panel_line_dim,
                                    pal.lblue,
                                )
                            };
                            p.rect_filled(sr, 0.0, bg);
                            p.rect_stroke(
                                sr,
                                0.0,
                                Stroke::new(1.0_f32, border),
                                egui::StrokeKind::Inside,
                            );
                            if sr.width() >= 14.0 {
                                p.text(
                                    sr.center(),
                                    Align2::CENTER_CENTER,
                                    format!("{}", i + 1),
                                    font_mono(fs - 1.8),
                                    fg,
                                );
                            }
                        }
                    }

                    if state.mode == SliceModeUi::Manual && interior == 0 {
                        p.text(
                            Pos2::new(body_r.min.x + 8.0, body_r.max.y - 10.0),
                            Align2::LEFT_CENTER,
                            "CLICK WAVEFORM TO ADD A MARKER",
                            font_mono(fs - 1.2),
                            pal.yellow,
                        );
                    }

                    // Audition strip clicks (always select + audition slice).
                    if s_resp.clicked() {
                        if let Some(pos) = s_resp.interact_pointer_pos() {
                            let frac = ((pos.x - strip_r.min.x - 1.0)
                                / (strip_r.width() - 2.0).max(1.0))
                            .clamp(0.0, 1.0);
                            let frame = (frac * len as f32).round() as usize;
                            if let Some(si) =
                                state.slices.iter().enumerate().position(|(i, &(a, b))| {
                                    frame >= a && (frame < b || (i + 1 == count && frame == b))
                                })
                            {
                                pick_slice = Some(si);
                            }
                        }
                    }

                    // Waveform body clicks: in Manual mode add/remove marker; otherwise select + audition slice.
                    if w_resp.clicked() {
                        if let Some(pos) = w_resp.interact_pointer_pos() {
                            let frac = ((pos.x - body_r.min.x - 1.0)
                                / (body_r.width() - 2.0).max(1.0))
                            .clamp(0.0, 1.0);
                            let frame = (frac * len as f32).round() as usize;
                            if state.mode == SliceModeUi::Manual {
                                let hit = state
                                    .manual_markers
                                    .iter()
                                    .enumerate()
                                    .map(|(i, &m)| (i, (range_x(m) - pos.x).abs()))
                                    .min_by(|a, b| a.1.total_cmp(&b.1))
                                    .filter(|&(_, dist)| dist <= 6.0 * sc)
                                    .map(|(i, _)| i);
                                manual_marker_click =
                                    Some(hit.map(|_| usize::MAX).unwrap_or(frame));
                                if let Some(mi) = hit {
                                    // Encode removal cleanly via negative-free sentinel handled below.
                                    let mut next_markers = state.manual_markers.clone();
                                    next_markers.remove(mi);
                                    if let Some(crate::ui::app::Dialog::SampleSlice(st)) =
                                        app.dialog.as_mut()
                                    {
                                        st.manual_markers = next_markers;
                                        st.slices_customized = false;
                                        st.selected_slice = None;
                                    }
                                    manual_marker_click = Some(usize::MAX);
                                }
                            } else if let Some(si) =
                                state.slices.iter().enumerate().position(|(i, &(a, b))| {
                                    frame >= a && (frame < b || (i + 1 == count && frame == b))
                                })
                            {
                                pick_slice = Some(si);
                            }
                        }
                    }
                } else {
                    p.text(
                        body_r.center(),
                        Align2::CENTER_CENTER,
                        "SAMPLE IS EMPTY",
                        font_mono(fs),
                        pal.dgray,
                    );
                }
            } else {
                p.text(
                    body_r.center(),
                    Align2::CENTER_CENTER,
                    "SAMPLE UNAVAILABLE",
                    font_mono(fs),
                    pal.dgray,
                );
            }

            // Mode selector row.
            ui.horizontal(|ui| {
                let gap = 6.0;
                let bw = ((ui.available_width() - gap * 3.0) / 4.0).floor();
                ui.spacing_mut().item_spacing.x = gap;
                for mode in SliceModeUi::ALL {
                    let active = state.mode == mode;
                    if bevel_button(
                        ui,
                        mode.label(),
                        pal,
                        active,
                        Some(if active { pal.yellow } else { pal.lgray }),
                        None,
                        Vec2::new(bw, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::SliceMode(mode.index()));
                    }
                }
            });

            // Mode-specific parameters + Play Slices button.
            let can_preview = state.slices.len() >= 2;
            let previewing = app.slice_preview.is_some();
            ui.horizontal(|ui| {
                match state.mode {
                    SliceModeUi::Transient => {
                        let min = crate::sample_edit::TRANSIENT_SENSITIVITY_MIN;
                        let max = crate::sample_edit::TRANSIENT_SENSITIVITY_MAX;
                        let sens = state.sensitivity.clamp(min, max);
                        if let Some(next) = rotary_knob(
                            ui,
                            "slice_sens",
                            "SENSITIVITY",
                            &format!("{sens:.1}"),
                            (sens * 10.0).round() as i32,
                            (min * 10.0).round() as i32,
                            (max * 10.0).round() as i32,
                            pal.yellow,
                            (16.0 * sc).clamp(13.0, 21.0),
                            pal,
                            sc * 0.85,
                            Some(50),
                        ) {
                            sens_edit = Some(next as f32 / 10.0);
                        }
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("MAX SLICES").font(font_ui_bold(fs - 0.5)).color(pal.lblue));
                                if bevel_button(ui, "-", pal, false, None, None, Vec2::new(24.0 * sc, bh), fs).clicked() {
                                    *act = Some(Action::SliceMaxSlices(-1));
                                }
                                ui.label(egui::RichText::new(format!("{:>2}", state.max_slices)).font(font_mono(fs)).color(pal.yellow));
                                if bevel_button(ui, "+", pal, false, None, None, Vec2::new(24.0 * sc, bh), fs).clicked() {
                                    *act = Some(Action::SliceMaxSlices(1));
                                }
                                ui.label(egui::RichText::new("2-16 slices").font(font_ui(fs - 0.8)).color(pal.lgray));
                            });
                            ui.label(
                                egui::RichText::new("Drag/wheel SENSITIVITY (1.0 strongest .. 9.0 quiet hits). MAX SLICES caps split (2-16).")
                                    .font(font_ui(fs - 1.2))
                                    .color(mix(pal.lblue, pal.lgray, 0.35)),
                            );
                        });
                    }
                    SliceModeUi::Grid => {
                        let idx = state.grid_div.min(SLICE_GRID_DIVS.len() - 1);
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("GRID STEP").font(font_ui_bold(fs - 0.5)).color(pal.lblue));
                                if bevel_button(ui, "-", pal, false, None, None, Vec2::new(24.0 * sc, bh), fs).clicked() {
                                    *act = Some(Action::SliceGridDiv(-1));
                                }
                                ui.label(egui::RichText::new(SLICE_GRID_DIVS[idx].0).font(font_mono(fs)).color(pal.yellow));
                                if bevel_button(ui, "+", pal, false, None, None, Vec2::new(24.0 * sc, bh), fs).clicked() {
                                    *act = Some(Action::SliceGridDiv(1));
                                }
                                ui.label(egui::RichText::new(format!("at song BPM {}", eng.module.bpm.max(1))).font(font_ui(fs - 0.8)).color(pal.lgray));
                            });
                            ui.label(
                                egui::RichText::new("Slices on the song's beat grid (1/16 .. 1 BAR); step uses the sample's native rate.")
                                    .font(font_ui(fs - 1.2))
                                    .color(mix(pal.lblue, pal.lgray, 0.35)),
                            );
                        });
                    }
                    SliceModeUi::Equal => {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("PARTS").font(font_ui_bold(fs - 0.5)).color(pal.lblue));
                                if bevel_button(ui, "-", pal, false, None, None, Vec2::new(24.0 * sc, bh), fs).clicked() {
                                    *act = Some(Action::SliceEqualParts(-1));
                                }
                                ui.label(egui::RichText::new(format!("{:>2}", state.equal_parts)).font(font_mono(fs)).color(pal.yellow));
                                if bevel_button(ui, "+", pal, false, None, None, Vec2::new(24.0 * sc, bh), fs).clicked() {
                                    *act = Some(Action::SliceEqualParts(1));
                                }
                                ui.label(egui::RichText::new("equal-length slices").font(font_ui(fs - 0.8)).color(pal.lgray));
                            });
                            ui.label(
                                egui::RichText::new("Splits the region into equal-length slices (2-16).")
                                    .font(font_ui(fs - 1.2))
                                    .color(mix(pal.lblue, pal.lgray, 0.35)),
                            );
                        });
                    }
                    SliceModeUi::Manual => {
                        let markers = state.bounds.len().saturating_sub(2);
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(format!("MARKERS  {markers}")).font(font_ui_bold(fs - 0.5)).color(pal.lblue));
                                ui.add_space(14.0);
                                ui.label(egui::RichText::new(format!("slices {}  (max 16)", state.slices.len())).font(font_mono(fs - 0.3)).color(pal.lgray));
                            });
                            ui.label(
                                egui::RichText::new("Click waveform to add marker; click near a marker to remove it. Del removes selected slice.")
                                    .font(font_ui(fs - 1.2))
                                    .color(mix(pal.lblue, pal.lgray, 0.35)),
                            );
                        });
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let lbl = if previewing { "STOP PREVIEW [Space]" } else { "PLAY SLICES [Space]" };
                    if bevel_button(
                        ui,
                        lbl,
                        pal,
                        previewing,
                        Some(if previewing { pal.yellow } else if can_preview { pal.white } else { pal.dgray }),
                        None,
                        Vec2::new(170.0 * sc, bh),
                        fs - 0.8,
                    )
                    .clicked()
                    {
                        *act = Some(Action::SlicePreviewToggle);
                    }
                });
            });

            // Options row.
            let has_sel = state.selection.is_some();
            let region_on = has_sel && state.use_selection;
            let region_lbl = if region_on {
                "REGION: SELECTION"
            } else {
                "REGION: WHOLE SAMPLE"
            };
            let can_remove = state.selected_slice.is_some_and(|i| i < state.slices.len())
                && state.slices.len() > 2;
            ui.horizontal_wrapped(|ui| {
                if bevel_button(
                    ui,
                    region_lbl,
                    pal,
                    region_on,
                    Some(if !has_sel {
                        pal.dgray
                    } else if region_on {
                        pal.yellow
                    } else {
                        pal.lgray
                    }),
                    None,
                    Vec2::new(172.0 * sc, bh),
                    fs - 0.8,
                )
                .clicked()
                    && has_sel
                {
                    *act = Some(Action::SliceToggleRegion);
                }
                for (lbl, on, action) in [
                    ("NORMALIZE", state.normalize, Action::SliceToggleNormalize),
                    ("ZERO-SNAP", state.zero_snap, Action::SliceToggleZeroSnap),
                    ("EDGE FADE", state.edge_fade, Action::SliceToggleEdgeFade),
                ] {
                    if bevel_button(
                        ui,
                        lbl,
                        pal,
                        on,
                        Some(if on { pal.yellow } else { pal.lgray }),
                        None,
                        Vec2::new(104.0 * sc, bh),
                        fs - 0.8,
                    )
                    .clicked()
                    {
                        *act = Some(action);
                    }
                }
                if bevel_button(
                    ui,
                    "REMOVE SLICE [Del]",
                    pal,
                    false,
                    Some(if can_remove { pal.lred } else { pal.dgray }),
                    None,
                    Vec2::new(146.0 * sc, bh),
                    fs - 0.8,
                )
                .clicked()
                    && can_remove
                {
                    *act = Some(Action::SliceRemove);
                }
            });

            // Destination row.
            let group = state.destination == SliceDestinationUi::InstrumentGroup;
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("DESTINATION")
                        .font(font_ui_bold(fs - 0.8))
                        .color(pal.lblue),
                );
                for dest in [
                    SliceDestinationUi::MergedInstrument,
                    SliceDestinationUi::InstrumentGroup,
                    SliceDestinationUi::LayersInInstrument,
                ] {
                    let sel = state.destination == dest;
                    if bevel_button(
                        ui,
                        dest.label(),
                        pal,
                        sel,
                        Some(if sel { pal.yellow } else { pal.lgray }),
                        None,
                        Vec2::new(0.0, bh),
                        fs - 0.8,
                    )
                    .clicked()
                    {
                        *act = Some(Action::SliceDestination(dest.index()));
                    }
                }
                let grid_on = group && state.create_grid;
                if bevel_button(
                    ui,
                    "CREATE GRID",
                    pal,
                    grid_on,
                    Some(if !group {
                        pal.dgray
                    } else if grid_on {
                        pal.yellow
                    } else {
                        pal.lgray
                    }),
                    None,
                    Vec2::new(120.0 * sc, bh),
                    fs - 0.8,
                )
                .clicked()
                    && group
                {
                    *act = Some(Action::SliceToggleCreateGrid);
                }
            });

            if !state.message.is_empty() {
                ui.label(
                    egui::RichText::new(&state.message)
                        .font(font_ui(fs - 0.6))
                        .color(if state.valid { pal.lgreen } else { pal.lred }),
                );
            }
            ui.label(
                egui::RichText::new("1-4/Tab mode  L/R ±0.1  Up/Dn max  R region  N norm  Z zero-snap  F fade  D dest  G grid  Del remove")
                    .font(font_ui(fs - 1.3))
                    .color(mix(pal.lblue, pal.lgray, 0.35)),
            );

            let apply_label = match (state.destination, state.create_grid) {
                (SliceDestinationUi::MergedInstrument, _) => "SLICE TO INSTRUMENT [Enter]",
                (SliceDestinationUi::InstrumentGroup, true) => "SLICE -> GROUP + GRID [Enter]",
                (SliceDestinationUi::InstrumentGroup, false) => "SLICE -> GROUP [Enter]",
                (SliceDestinationUi::LayersInInstrument, _) => "SLICE INTO LAYERS [Enter]",
            };
            ui.horizontal(|ui| {
                if bevel_button(
                    ui,
                    apply_label,
                    pal,
                    state.valid,
                    Some(if state.valid { pal.black } else { pal.dgray }),
                    state.valid.then_some(pal.lgreen),
                    Vec2::new(260.0 * sc, bh + 2.0),
                    fs - 0.5,
                )
                .clicked()
                    && state.valid
                {
                    *act = Some(Action::SliceConfirm);
                }
                if let Some(si) = state.selected_slice {
                    if bevel_button(
                        ui,
                        &format!("PLAY SLICE {}", si + 1),
                        pal,
                        false,
                        Some(pal.lcyan),
                        None,
                        Vec2::new(112.0 * sc, bh + 2.0),
                        fs - 0.6,
                    )
                    .clicked()
                    {
                        pick_slice = Some(si);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CANCEL [Esc]",
                        pal,
                        false,
                        None,
                        None,
                        Vec2::new(104.0 * sc, bh + 2.0),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::SliceCancel);
                    }
                });
            });
        },
    );

    if let Some(marker_val) = manual_marker_click {
        if marker_val != usize::MAX {
            let region = (state.region_start, state.region_end);
            if marker_val >= region.0 + crate::sample_edit::MIN_SLICE_FRAMES
                && marker_val + crate::sample_edit::MIN_SLICE_FRAMES <= region.1
                && state
                    .manual_markers
                    .iter()
                    .all(|m| m.abs_diff(marker_val) >= crate::sample_edit::MIN_SLICE_FRAMES)
            {
                if let Some(crate::ui::app::Dialog::SampleSlice(st)) = app.dialog.as_mut() {
                    st.manual_markers.push(marker_val);
                    st.manual_markers.sort_unstable();
                    st.slices_customized = false;
                    st.selected_slice = None;
                }
            }
        }
        // Recompute slice bounds via public slice_set_mode hook.
        app.slice_set_mode(SliceModeUi::Manual.index());
        return true;
    }
    if let Some(si) = pick_slice {
        app.slice_select(si);
        app.slice_preview_slice(si);
        return true;
    }
    if let Some(s) = sens_edit {
        app.slice_set_sensitivity(s.clamp(1.0, 9.0));
        return true;
    }
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::SliceCancel);
    }
    false
}

pub(super) fn draw_midi_export(
    ctx: &egui::Context,
    app: &App,
    eng: &Engine,
    state: &MidiExportState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let bh = (21.0 * sc).round();
    let pat_idx = app.current_pattern_index(&eng.module);
    let pat_rows = eng.module.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(0);
    let ch_count = eng.module.channels;
    let selection = state.scope == MidiExportScopeUi::Selection;

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_midi",
        "EXPORT MIDI",
        Vec2::new(620.0 * sc, 0.0),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.label(
                egui::RichText::new(
                    "Standard MIDI File type 1  -  96 PPQ  -  deterministic channel tracks",
                )
                .font(font_ui(fs - 0.5))
                .color(pal.lgray),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("SCOPE")
                        .font(font_ui_bold(fs - 0.5))
                        .color(pal.lblue),
                );
                for scope in [
                    MidiExportScopeUi::Song,
                    MidiExportScopeUi::Pattern,
                    MidiExportScopeUi::Selection,
                ] {
                    let active = state.scope == scope;
                    if bevel_button(
                        ui,
                        scope.label(),
                        pal,
                        active,
                        Some(if active { pal.yellow } else { pal.white }),
                        None,
                        Vec2::new(112.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::MidiExportScope(scope.index()));
                    }
                }
                ui.label(
                    egui::RichText::new("S/P/L")
                        .font(font_mono(fs - 1.0))
                        .color(mix(pal.lblue, pal.dgray, 0.4)),
                );
            });
            ui.add_space(6.0);

            // Scope details box with validity check.
            let (line1, line2, line3, col3) = match state.scope {
                MidiExportScopeUi::Song => (
                    format!(
                        "Song order list: {} order slot(s), {} pattern(s)",
                        eng.module.orders.len(),
                        eng.module.patterns.len()
                    ),
                    "Arranger lane overrides are flattened; one track per active channel."
                        .to_string(),
                    "Markers label every order (ORD nn PAT nn).".to_string(),
                    pal.lcyan,
                ),
                MidiExportScopeUi::Pattern => (
                    format!("Current pattern P{pat_idx:02X}: {pat_rows} rows, {ch_count} channels"),
                    "Exports the whole current pattern from row 0.".to_string(),
                    "Use SELECTION scope to export only a selected block.".to_string(),
                    pal.lcyan,
                ),
                MidiExportScopeUi::Selection => {
                    match app.pattern.sel {
                        Some(sel) => {
                            let (r0, r1, c0, c1) = sel.bounds();
                            let valid = r1 < pat_rows && c1 < ch_count;
                            (
                            format!("Block: rows {r0:02X}-{r1:02X} ({}), channels {:02X}-{:02X} ({})", r1 - r0 + 1, c0 + 1, c1 + 1, c1 - c0 + 1),
                            "Compacted to start at row 0; only selected channels become tracks.".to_string(),
                            if valid {
                                "Selection bounds are inside the current pattern.".to_string()
                            } else {
                                "Selection is outside the current pattern.".to_string()
                            },
                            if valid { pal.lgreen } else { pal.lred },
                        )
                        }
                        None => (
                            "No Pattern block selection".to_string(),
                            "Close this dialog, select rows/channels with Shift+Arrows in Pattern,"
                                .to_string(),
                            "then reopen Export MIDI.".to_string(),
                            pal.lred,
                        ),
                    }
                }
            };
            egui::Frame::NONE
                .fill(pal.scope_bg)
                .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width() - 4.0);
                    ui.label(
                        egui::RichText::new(line1)
                            .font(font_ui_bold(fs - 0.5))
                            .color(pal.white),
                    );
                    ui.label(
                        egui::RichText::new(line2)
                            .font(font_ui(fs - 0.5))
                            .color(pal.lgray),
                    );
                    ui.label(
                        egui::RichText::new(line3)
                            .font(font_ui(fs - 0.5))
                            .color(col3),
                    );
                    ui.label(
                        egui::RichText::new(
                            "MIDI track 1 is the tempo/marker track; channels follow in order.",
                        )
                        .font(font_ui(fs - 1.0))
                        .color(mix(pal.lblue, pal.dgray, 0.4)),
                    );
                });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let lbl = format!(
                    "CURRENT CHANNEL ONLY: {}",
                    if selection {
                        "N/A"
                    } else if state.current_channel_only {
                        "ON"
                    } else {
                        "OFF"
                    }
                );
                let fg = if selection {
                    pal.dgray
                } else if state.current_channel_only {
                    pal.yellow
                } else {
                    pal.white
                };
                if bevel_button(
                    ui,
                    &lbl,
                    pal,
                    state.current_channel_only && !selection,
                    Some(fg),
                    None,
                    Vec2::new(242.0 * sc, bh),
                    fs - 0.6,
                )
                .clicked()
                    && !selection
                {
                    *act = Some(Action::MidiExportToggleChannel);
                }
                let ch_note = if selection {
                    if let Some(sel) = app.pattern.sel {
                        let (_, _, c0, c1) = sel.bounds();
                        format!("Selection channels CH{:02X}-CH{:02X}", c0 + 1, c1 + 1)
                    } else {
                        "Selection uses its selected channels".to_string()
                    }
                } else {
                    let cur_ch = app.cursor_channel.min(ch_count.saturating_sub(1));
                    format!("Cursor CH{:02X}; C toggles all/current", cur_ch + 1)
                };
                ui.label(
                    egui::RichText::new(ch_note)
                        .font(font_ui(fs - 0.8))
                        .color(pal.lgray),
                );
            });

            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(format!(
                    "Tempo from song: {} BPM  -  note delay EDx  -  volume CC7  -  pan 8xx -> CC10",
                    eng.module.bpm
                ))
                .font(font_ui(fs - 0.6))
                .color(pal.lgray),
            );
            ui.label(
                egui::RichText::new(
                    "Program change = instrument - 1; tempo/jump/volume-slide FX are not baked.",
                )
                .font(font_ui(fs - 1.0))
                .color(mix(pal.lblue, pal.lgray, 0.35)),
            );
            if !state.message.is_empty() {
                ui.label(
                    egui::RichText::new(&state.message)
                        .font(font_ui(fs - 0.6))
                        .color(pal.lred),
                );
            } else {
                ui.label(
                    egui::RichText::new("Enter opens the destination file browser (.mid).")
                        .font(font_ui(fs - 1.0))
                        .color(mix(pal.lblue, pal.lgray, 0.35)),
                );
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if bevel_button(
                    ui,
                    "EXPORT... [Enter]",
                    pal,
                    true,
                    Some(pal.white),
                    None,
                    Vec2::new(150.0 * sc, bh + 1.0),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::MidiExportConfirm);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CANCEL [Esc]",
                        pal,
                        false,
                        None,
                        None,
                        Vec2::new(104.0 * sc, bh + 1.0),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::MidiExportCancel);
                    }
                });
            });
            ui.label(
                egui::RichText::new(
                    "S/P/L scope  Left/Right cycle  C channel  Enter export  Esc cancel",
                )
                .font(font_ui(fs - 1.2))
                .color(mix(pal.lblue, pal.lgray, 0.35)),
            );
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::MidiExportCancel);
    }
    false
}

fn analysis_line_color(line: &str, pal: &Palette) -> Color32 {
    if line.starts_with("!!") || line.starts_with("Error") {
        pal.lred
    } else if line.starts_with(" !") {
        pal.yellow
    } else if line.starts_with(" >") || line.starts_with("     ->") {
        pal.lcyan
    } else if line.starts_with("FEEDBACK")
        || line.starts_with("ACTIVE ")
        || line.starts_with("PAIRWISE")
        || line.starts_with("10 MIX")
        || line.starts_with("THIRD-OCTAVE")
        || line.starts_with("TOP PEAKS")
        || line.starts_with("MASTER /")
        || line.starts_with("STEMS")
        || line.starts_with("ORDER ENERGY")
    {
        pal.yellow
    } else if line.contains("MATCH") || line.contains("healthy_mix") {
        pal.lgreen
    } else if line.starts_with("  ") {
        mix(pal.lgray, pal.dgray, 0.42)
    } else {
        pal.text_secondary()
    }
}

pub(super) fn draw_mix_analysis(
    ctx: &egui::Context,
    app: &App,
    state: &MixAnalysisState,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let mono_fs = (9.5 * sc).clamp(8.5, 11.5);
    let bh = (20.0 * sc).round();
    let title = if state.title.is_empty() {
        "MIX ANALYSIS".to_string()
    } else {
        format!("MIX ANALYSIS   {}", state.title)
    };
    let total = state.lines.len();
    let show_dash = state.tab == 0 && total > 0;

    let (closed, help) = show_modal_frame(
        ctx,
        "lt_dlg_analysis",
        &title,
        Vec2::new(760.0 * sc, 468.0 * sc),
        pal,
        sc,
        true,
        true,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (i, lbl) in MIX_ANALYSIS_TABS.iter().enumerate() {
                    let active = state.tab == i;
                    if bevel_button(
                        ui,
                        lbl,
                        pal,
                        active,
                        Some(if active { pal.yellow } else { pal.lgray }),
                        None,
                        Vec2::new(108.0 * sc, bh),
                        fs - 0.6,
                    )
                    .clicked()
                    {
                        *act = Some(Action::MixAnalysisTab(i));
                    }
                }
            });
            ui.add_space(4.0);

            let text_max_h = if show_dash { 228.0 * sc } else { 346.0 * sc };
            egui::Frame::NONE
                .fill(pal.scope_bg)
                .stroke(Stroke::new(1.0_f32, pal.panel_line))
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("lt_mix_scroll")
                        .max_height(text_max_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.5;
                            if total == 0 {
                                ui.label(
                                    egui::RichText::new("Computing analysis...")
                                        .font(font_mono(mono_fs))
                                        .color(pal.text_muted()),
                                );
                            }
                            for line in &state.lines {
                                let col = analysis_line_color(line, pal);
                                let is_header = col == pal.yellow
                                    && !line.starts_with(' ')
                                    && !line.starts_with("!!")
                                    && !line.starts_with("Error");
                                let row_h = if is_header {
                                    (16.0 * sc).round()
                                } else {
                                    (14.5 * sc).round()
                                };
                                let (rr, _) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width() - 4.0, row_h),
                                    Sense::hover(),
                                );
                                let p = ui.painter();
                                if line.starts_with("!!") || line.starts_with("Error") {
                                    p.rect_filled(rr, 0.0, mix(pal.scope_bg, pal.red, 0.22));
                                    p.rect_filled(
                                        Rect::from_min_size(rr.min, Vec2::new(2.5, rr.height())),
                                        0.0,
                                        pal.lred,
                                    );
                                } else if line.starts_with(" !") {
                                    p.rect_filled(rr, 0.0, mix(pal.scope_bg, pal.yellow, 0.14));
                                    p.rect_filled(
                                        Rect::from_min_size(rr.min, Vec2::new(2.5, rr.height())),
                                        0.0,
                                        pal.yellow,
                                    );
                                } else if line.starts_with(" >") {
                                    p.rect_filled(rr, 0.0, mix(pal.scope_bg, pal.lcyan, 0.14));
                                    p.rect_filled(
                                        Rect::from_min_size(rr.min, Vec2::new(2.5, rr.height())),
                                        0.0,
                                        pal.lcyan,
                                    );
                                } else if line.contains("healthy_mix") || line.contains("MATCH") {
                                    p.rect_filled(rr, 0.0, mix(pal.scope_bg, pal.green, 0.15));
                                    p.rect_filled(
                                        Rect::from_min_size(rr.min, Vec2::new(2.5, rr.height())),
                                        0.0,
                                        pal.lgreen,
                                    );
                                } else if is_header {
                                    p.rect_filled(rr, 0.0, mix(pal.scope_bg, pal.panel_head, 0.45));
                                    p.line_segment(
                                        [
                                            Pos2::new(rr.min.x + 2.0, rr.max.y - 0.5),
                                            Pos2::new(rr.max.x - 4.0, rr.max.y - 0.5),
                                        ],
                                        Stroke::new(1.0_f32, pal.border_subtle()),
                                    );
                                }
                                let text_font = if is_header {
                                    font_ui_bold(mono_fs)
                                } else {
                                    font_mono(mono_fs - 0.3)
                                };
                                p.text(
                                    Pos2::new(rr.min.x + 6.0, rr.center().y),
                                    Align2::LEFT_CENTER,
                                    line,
                                    text_font,
                                    col,
                                );
                            }
                        });
                });

            // Mix-tab visual LEVELS & 10-band SPECTRAL BALANCE dashboard.
            if show_dash {
                let mut lufs: Option<f32> = None;
                let mut peak_db: Option<f32> = None;
                let mut bands: Vec<(&str, f32)> = Vec::new();
                let mut in_bands = false;
                for line in &state.lines {
                    if line.starts_with("Loudness:") {
                        lufs = line
                            .split_whitespace()
                            .nth(1)
                            .and_then(|s| s.parse::<f32>().ok());
                    } else if line.starts_with("Peak ") {
                        peak_db = line
                            .split_whitespace()
                            .nth(1)
                            .and_then(|s| s.parse::<f32>().ok());
                    }
                    if line.starts_with("Bands %") {
                        in_bands = true;
                    } else if in_bands && !line.starts_with(' ') {
                        in_bands = false;
                    }
                    if in_bands {
                        let toks: Vec<&str> = line.split_whitespace().collect();
                        for pair in toks.windows(2) {
                            if let Some(pct) = pair[1]
                                .strip_suffix('%')
                                .and_then(|s| s.parse::<f32>().ok())
                            {
                                let short = match pair[0] {
                                    "sub" => "SUB",
                                    "bass" => "BAS",
                                    "low_bass" => "L-B",
                                    "low_mid" => "L-M",
                                    "mid" => "MID",
                                    "high_mid" => "H-M",
                                    "presence" => "PRS",
                                    "brilliance" => "BRL",
                                    "air" => "AIR",
                                    "ultra" => "ULT",
                                    _ => continue,
                                };
                                bands.push((short, pct));
                            }
                        }
                    }
                }
                ui.add_space(4.0);
                egui::Frame::NONE
                    .fill(mix(pal.scope_bg, pal.panel_bg, 0.25))
                    .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(330.0 * sc);
                                ui.label(
                                    egui::RichText::new("LEVELS")
                                        .font(font_ui_bold(fs - 0.8))
                                        .color(pal.lblue),
                                );
                                let draw_meter =
                                    |ui: &mut egui::Ui, lbl: &str, db: f32, warn: f32, hot: f32| {
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [42.0 * sc, 13.0 * sc],
                                                egui::Label::new(
                                                    egui::RichText::new(lbl)
                                                        .font(font_mono(mono_fs - 0.3))
                                                        .color(pal.lgray),
                                                ),
                                            );
                                            let mw = (200.0 * sc).round();
                                            let (mr, _) = ui.allocate_exact_size(
                                                Vec2::new(mw, 12.0 * sc),
                                                Sense::hover(),
                                            );
                                            let p = ui.painter();
                                            p.rect_filled(mr, 0.0, pal.black);
                                            p.rect_stroke(
                                                mr,
                                                0.0,
                                                Stroke::new(1.0_f32, pal.panel_line_dim),
                                                egui::StrokeKind::Inside,
                                            );
                                            let frac = ((db + 36.0) / 36.0).clamp(0.0, 1.0);
                                            let col = if db >= hot {
                                                pal.lred
                                            } else if db >= warn {
                                                pal.yellow
                                            } else {
                                                pal.lgreen
                                            };
                                            let fw = (frac * (mr.width() - 2.0)).round();
                                            if fw > 0.0 {
                                                p.rect_filled(
                                                    Rect::from_min_size(
                                                        Pos2::new(mr.min.x + 1.0, mr.min.y + 1.0),
                                                        Vec2::new(fw, mr.height() - 2.0),
                                                    ),
                                                    0.0,
                                                    col,
                                                );
                                            }
                                            // -14 dB target tick
                                            let tx = mr.min.x
                                                + 1.0
                                                + ((-14.0f32 + 36.0) / 36.0) * (mr.width() - 2.0);
                                            p.line_segment(
                                                [
                                                    Pos2::new(tx, mr.min.y - 1.0),
                                                    Pos2::new(tx, mr.max.y + 1.0),
                                                ],
                                                Stroke::new(1.5_f32, pal.white),
                                            );
                                            ui.label(
                                                egui::RichText::new(format!("{db:>5.1} dB"))
                                                    .font(font_mono(mono_fs - 0.4))
                                                    .color(col),
                                            );
                                        });
                                    };
                                if let Some(v) = lufs {
                                    draw_meter(ui, "LUFS", v, -12.0, -8.5);
                                }
                                if let Some(v) = peak_db {
                                    draw_meter(ui, "PEAK", v, -3.0, -0.5);
                                }
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new("TARGET: -14 LUFS  |  PEAK < -1 dBTP")
                                        .font(font_mono(mono_fs - 0.8))
                                        .color(mix(pal.lblue, pal.dgray, 0.4)),
                                );
                            });

                            if !bands.is_empty() {
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new("SPECTRAL BALANCE (% ENERGY)")
                                            .font(font_ui_bold(fs - 0.8))
                                            .color(pal.lblue),
                                    );
                                    let ew = (ui.available_width() - 4.0).max(160.0);
                                    let eh = (72.0 * sc).round();
                                    let (cr, _) = ui.allocate_exact_size(
                                        Vec2::new(ew, eh + 14.0 * sc),
                                        Sense::hover(),
                                    );
                                    let box_r = Rect::from_min_size(cr.min, Vec2::new(ew, eh));
                                    let p = ui.painter();
                                    p.rect_filled(box_r, 0.0, pal.black);
                                    p.rect_stroke(
                                        box_r,
                                        0.0,
                                        Stroke::new(1.0_f32, pal.panel_line_dim),
                                        egui::StrokeKind::Inside,
                                    );
                                    let colors = [
                                        pal.lred,
                                        Color32::from_rgb(0xFF, 0x88, 0x33),
                                        pal.yellow,
                                        Color32::from_rgb(0xB8, 0xE0, 0x40),
                                        pal.lgreen,
                                        pal.lcyan,
                                        pal.lblue,
                                        Color32::from_rgb(0x99, 0x88, 0xFF),
                                        pal.lmagenta,
                                        pal.white,
                                    ];
                                    let slot_w = (box_r.width() - 6.0) / bands.len() as f32;
                                    for (bi, (lbl, pct)) in bands.iter().enumerate() {
                                        let bx = box_r.min.x + 3.0 + bi as f32 * slot_w;
                                        let max_h = box_r.height() - 16.0;
                                        let bar_h = ((*pct / 65.0).clamp(0.0, 1.0) * max_h).round();
                                        let bcol = colors[bi % colors.len()];
                                        let bw = (slot_w - 6.0).max(4.0);
                                        if bar_h > 0.5 {
                                            p.rect_filled(
                                                Rect::from_min_size(
                                                    Pos2::new(bx + 3.0, box_r.max.y - 3.0 - bar_h),
                                                    Vec2::new(bw, bar_h),
                                                ),
                                                0.0,
                                                bcol,
                                            );
                                        }
                                        if *pct >= 1.0 {
                                            p.text(
                                                Pos2::new(
                                                    bx + slot_w * 0.5,
                                                    (box_r.max.y - 10.0 - bar_h)
                                                        .max(box_r.min.y + 6.0),
                                                ),
                                                Align2::CENTER_CENTER,
                                                format!("{pct:.0}"),
                                                font_mono((mono_fs - 1.2).max(7.5)),
                                                pal.white,
                                            );
                                        }
                                        p.text(
                                            Pos2::new(bx + slot_w * 0.5, box_r.max.y + 7.0 * sc),
                                            Align2::CENTER_CENTER,
                                            *lbl,
                                            font_mono((mono_fs - 1.5).max(7.5)),
                                            pal.dgray,
                                        );
                                    }
                                });
                            }
                        });
                    });
            }

            ui.add_space(6.0);
            let _ = app;
            ui.horizontal(|ui| {
                if bevel_button(
                    ui,
                    "REFRESH [R]",
                    pal,
                    false,
                    Some(pal.white),
                    None,
                    Vec2::new(108.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                {
                    *act = Some(Action::MixAnalysisRefresh);
                }
                let first = if total == 0 { 0 } else { 1 };
                ui.label(
                    egui::RichText::new(format!(
                        "Lines {first}-{total}/{total}   1-6 / Left-Right tab   Up-Down scroll"
                    ))
                    .font(font_ui(fs - 1.0))
                    .color(mix(pal.lblue, pal.lgray, 0.35)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bevel_button(
                        ui,
                        "CLOSE [Esc]",
                        pal,
                        true,
                        Some(pal.yellow),
                        None,
                        Vec2::new(96.0 * sc, bh),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::MixAnalysisClose);
                    }
                });
            });
            ui.label(
                egui::RichText::new(
                    "Offline render with current mixer/limiter - read-only, deterministic",
                )
                .font(font_ui(fs - 1.3))
                .color(mix(pal.lblue, pal.dgray, 0.4)),
            );
        },
    );
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        *act = Some(Action::MixAnalysisClose);
    }
    false
}
