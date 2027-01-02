//! Native real-resolution `EXPORT` Studio screen: one-click presets (general
//! DAW + game engines), seamless tail-wrapped loop export, intro split,
//! channel/group stems, tracker/MIDI bundle export, seeded Sound Lab variation
//! packs, live pre-flight file preview, and objective loop-seam QA scorecard.

use egui::{Color32, Pos2, Rect, Stroke, Ui, Vec2};

use crate::engine::Engine;
use crate::model::JAM_ROOT_NAMES;
use crate::synth::{self, SoundModel};
use crate::ui::app::{App, ExportMode, ExportPreset, ExportRange, ExportSfxSource, ExportStemMode};
use crate::ui_gpu::theme::{font_mono, font_ui, font_ui_bold, mix, Palette};
use crate::ui_gpu::widgets::{bevel_button, panel_frame};

const RATES: [u32; 4] = [22_050, 44_100, 48_000, 96_000];

fn model_tag(model: SoundModel) -> (&'static str, u32) {
    match model {
        SoundModel::Synth => ("SYN", 0x55E6FF),
        SoundModel::Drum => ("DRM", 0xFFAA44),
        SoundModel::Fx => ("FX ", 0xFF6EE6),
        SoundModel::Sid => ("SID", 0x55FF7A),
        SoundModel::Acid => ("303", 0xFF6464),
        SoundModel::Studio => ("STU", 0x55E6FF),
    }
}

fn card(
    ui: &mut Ui,
    pal: &Palette,
    title: &str,
    sc: f32,
    fs: f32,
    add_contents: impl FnOnce(&mut Ui),
) {
    let pad = 8.0 * sc;
    egui::Frame::NONE
        .fill(mix(pal.panel_bg, pal.panel_bg2, 0.35))
        .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
        .inner_margin(egui::Margin::symmetric(
            (pad).round().clamp(-128.0, 127.0) as i8,
            (7.0 * sc).round().clamp(-128.0, 127.0) as i8,
        ))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(title)
                    .font(font_ui_bold((fs - 0.6).max(8.5)))
                    .color(pal.lblue),
            );
            ui.add_space(4.0 * sc);
            add_contents(ui);
        });
}

fn toggle_pill(
    ui: &mut Ui,
    label: &str,
    active: bool,
    pal: &Palette,
    w: f32,
    h: f32,
    fs: f32,
) -> bool {
    bevel_button(
        ui,
        label,
        pal,
        active,
        Some(if active { pal.yellow } else { pal.lgray }),
        if active {
            Some(mix(pal.scope_bg, pal.yellow, 0.16))
        } else {
            None
        },
        Vec2::new(w, h),
        fs,
    )
    .clicked()
}

pub fn draw_export_screen(
    ui: &mut Ui,
    rect: Rect,
    app: &mut App,
    eng: &Engine,
    pal: &Palette,
    sc: f32,
) -> bool {
    let mut dirty = false;
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let mono_fs = (10.5 * sc).clamp(9.0, 12.5);
    let header_h = (18.0 * sc).round();
    let bh = (20.0 * sc).round();
    let gap = 6.0 * sc;

    let module = &eng.module;
    let total_orders = module.orders.len().max(1);

    // Split workspace: top preset strip, then Left Options | Right Pre-flight & QA.
    let top_h = if rect.width() < 900.0 * sc {
        (78.0 * sc).round()
    } else {
        (56.0 * sc).round()
    };
    let top_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), top_h));
    let body_rect = Rect::from_min_max(Pos2::new(rect.min.x, top_rect.max.y + gap), rect.max);
    let right_w = (body_rect.width() * 0.36).clamp(250.0 * sc, 390.0 * sc);
    let left_rect = Rect::from_min_max(
        body_rect.min,
        Pos2::new(
            (body_rect.max.x - right_w - gap).max(body_rect.min.x + 220.0),
            body_rect.max.y,
        ),
    );
    let right_rect = Rect::from_min_max(
        Pos2::new(left_rect.max.x + gap, body_rect.min.y),
        body_rect.max,
    );

    // ── Top Mode & Preset Strip ─────────────────────────────────────────
    let top_inner = panel_frame(ui, top_rect, "EXPORT STUDIO", pal.yellow, pal, header_h);
    let mut tchild = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(top_inner.shrink(3.0))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    let is_exporting = app.export_studio_job.is_some();
    tchild.spacing_mut().item_spacing = Vec2::new(4.0 * sc, 3.0 * sc);
    tchild.add_enabled_ui(!is_exporting, |tchild| {
    tchild.horizontal_wrapped(|ui| {
        if toggle_pill(
            ui,
            "MUSIC / LOOPS",
            app.export_studio.mode == ExportMode::Music,
            pal,
            106.0 * sc,
            bh,
            fs - 0.6,
        ) {
            app.export_studio.mode = ExportMode::Music;
            dirty = true;
        }
        if toggle_pill(
            ui,
            "SOUND VARIATIONS",
            app.export_studio.mode == ExportMode::Variations,
            pal,
            122.0 * sc,
            bh,
            fs - 0.6,
        ) {
            app.export_studio.mode = ExportMode::Variations;
            dirty = true;
        }
        ui.add_space(6.0 * sc);
        if app.export_studio.mode == ExportMode::Music {
            ui.label(
                egui::RichText::new("PRESET:")
                    .font(font_mono((mono_fs - 1.2).max(8.0)))
                    .color(pal.dgray),
            );
            for &p in ExportPreset::GENERAL {
                let active = app.export_studio.preset == p;
                let w = ((p.label().len() as f32 * 6.4 + 14.0) * sc).max(46.0 * sc);
                if toggle_pill(ui, p.label(), active, pal, w, bh, (fs - 1.2).max(8.0)) {
                    app.export_studio.apply_preset(p);
                    dirty = true;
                }
            }
            ui.label(
                egui::RichText::new("ENGINE:")
                    .font(font_mono((mono_fs - 1.2).max(8.0)))
                    .color(pal.lcyan),
            );
            for &p in ExportPreset::ENGINES {
                let active = app.export_studio.preset == p;
                let w = ((p.label().len() as f32 * 6.8 + 14.0) * sc).max(48.0 * sc);
                if bevel_button(
                    ui,
                    p.label(),
                    pal,
                    active,
                    Some(if active { pal.yellow } else { pal.lcyan }),
                    if active {
                        Some(mix(pal.scope_bg, pal.cyan, 0.25))
                    } else {
                        None
                    },
                    Vec2::new(w, bh),
                    (fs - 1.2).max(8.0),
                )
                .clicked()
                {
                    app.export_studio.apply_preset(p);
                    dirty = true;
                }
            }
        } else {
            ui.label(
                egui::RichText::new(
                    "Deterministic round-robin WAV packs from any Sound Lab preset (drum kits, FX, game SFX).",
                )
                .font(font_ui((fs - 0.8).max(8.5)))
                .color(pal.lgray),
            );
        }
    });
    });

    // ── Left Options Column ─────────────────────────────────────────────
    let left_title = match app.export_studio.mode {
        ExportMode::Music => "EXPORT OPTIONS",
        ExportMode::Variations => "VARIATION PACK OPTIONS",
    };
    let left_inner = panel_frame(ui, left_rect, left_title, pal.yellow, pal, header_h);
    let mut lchild = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(left_inner.shrink(5.0))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );

    let mut run_export = false;
    let mut cancel_export = false;
    let mut browse_dir = false;
    let mut open_folder: Option<std::path::PathBuf> = None;
    let mut preview_sfx = false;
    let mut stop_preview_sfx = false;
    let sfx_preview_running = eng.raw_preview_active()
        || eng.sid_preview_active()
        || eng.acid_preview_active()
        || eng.studio_preview_active();

    egui::ScrollArea::vertical()
        .id_salt("lt_export_left")
        .auto_shrink([false, false])
        .show(&mut lchild, |ui| {
            ui.add_enabled_ui(!is_exporting, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0 * sc;

            // Destination card (shared).
            card(ui, pal, "DESTINATION", sc, fs, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("FOLDER")
                            .font(font_mono((mono_fs - 1.0).max(8.0)))
                            .color(pal.dgray),
                    );
                    let te = egui::TextEdit::singleline(&mut app.export_studio.out_dir)
                        .font(font_mono(mono_fs - 0.5))
                        .desired_width((ui.available_width() - 160.0 * sc).max(100.0));
                    if ui.add(te).changed() {
                        dirty = true;
                    }
                    if bevel_button(
                        ui,
                        "BROWSE...",
                        pal,
                        false,
                        Some(pal.lcyan),
                        None,
                        Vec2::new(72.0 * sc, bh),
                        (fs - 1.2).max(8.0),
                    )
                    .clicked()
                    {
                        browse_dir = true;
                    }
                    if bevel_button(
                        ui,
                        "SONG DIR",
                        pal,
                        false,
                        Some(pal.lgray),
                        None,
                        Vec2::new(72.0 * sc, bh),
                        (fs - 1.2).max(8.0),
                    )
                    .clicked()
                    {
                        app.export_studio.out_dir = app
                            .last_dir
                            .join("exports")
                            .to_string_lossy()
                            .into_owned();
                        dirty = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("PREFIX")
                            .font(font_mono((mono_fs - 1.0).max(8.0)))
                            .color(pal.dgray),
                    );
                    let pfx_ref = match app.export_studio.mode {
                        ExportMode::Music => &mut app.export_studio.prefix,
                        ExportMode::Variations => &mut app.export_studio.sfx_prefix,
                    };
                    let hint = match app.export_studio.mode {
                        ExportMode::Music => "(auto: song name)",
                        ExportMode::Variations => "(auto: preset name)",
                    };
                    let te = egui::TextEdit::singleline(pfx_ref)
                        .hint_text(hint)
                        .font(font_mono(mono_fs - 0.5))
                        .desired_width((ui.available_width() - 62.0 * sc).max(100.0));
                    if ui.add(te).changed() {
                        dirty = true;
                    }
                    if bevel_button(
                        ui,
                        "AUTO",
                        pal,
                        false,
                        Some(pal.lgray),
                        None,
                        Vec2::new(50.0 * sc, bh),
                        (fs - 1.2).max(8.0),
                    )
                    .clicked()
                    {
                        match app.export_studio.mode {
                            ExportMode::Music => app.export_studio.prefix.clear(),
                            ExportMode::Variations => app.export_studio.sfx_prefix.clear(),
                        }
                        dirty = true;
                    }
                });
            });

            if app.export_studio.mode == ExportMode::Music {
                let preset_desc = app.export_studio.preset.description();
                ui.label(
                    egui::RichText::new(preset_desc)
                        .font(font_ui((fs - 0.7).max(8.5)))
                        .color(pal.lcyan),
                );

                // Formats & Quality card.
                card(ui, pal, "FORMATS & QUALITY", sc, fs, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0 * sc;
                        let st = &mut app.export_studio;
                        if toggle_pill(ui, "WAV", st.export_wav, pal, 52.0 * sc, bh, fs - 0.6) {
                            st.export_wav = !st.export_wav;
                            st.preset = ExportPreset::Custom;
                            dirty = true;
                        }
                        if toggle_pill(ui, "MIDI", st.export_midi, pal, 54.0 * sc, bh, fs - 0.6) {
                            st.export_midi = !st.export_midi;
                            st.preset = ExportPreset::Custom;
                            dirty = true;
                        }
                        if toggle_pill(
                            ui,
                            ".LTSTUDIO",
                            st.export_project,
                            pal,
                            82.0 * sc,
                            bh,
                            fs - 0.6,
                        ) {
                            st.export_project = !st.export_project;
                            st.preset = ExportPreset::Custom;
                            dirty = true;
                        }
                    });
                    ui.add_space(4.0 * sc);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("RATE")
                                .font(font_mono((mono_fs - 1.0).max(8.0)))
                                .color(pal.dgray),
                        );
                        for rate in RATES {
                            let label = match rate {
                                22_050 => "22.05k",
                                44_100 => "44.1k",
                                48_000 => "48k",
                                _ => "96k",
                            };
                            let active = app.export_studio.sample_rate == rate;
                            if toggle_pill(ui, label, active, pal, 56.0 * sc, bh, fs - 0.8) {
                                app.export_studio.sample_rate = rate;
                                app.export_studio.preset = ExportPreset::Custom;
                                dirty = true;
                            }
                        }
                        let lim_txt = if eng.limiter_enabled() {
                            let db = if eng.limiter_ceiling() <= 1e-5 {
                                -24.0
                            } else {
                                20.0 * eng.limiter_ceiling().log10()
                            };
                            format!("LIMITER ON ({db:.1} dB)")
                        } else {
                            "LIMITER OFF".to_string()
                        };
                        ui.label(
                            egui::RichText::new(lim_txt)
                                .font(font_mono((mono_fs - 1.2).max(8.0)))
                                .color(if eng.limiter_enabled() {
                                    pal.lgreen
                                } else {
                                    pal.dgray
                                }),
                        );
                    });
                });

                // Range & Seamless Loop card.
                card(ui, pal, "RANGE & SEAMLESS LOOPING", sc, fs, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (r, lbl, w) in [
                            (ExportRange::FullSong, "FULL SONG", 84.0),
                            (ExportRange::LoopRegion, "LOOP REGION", 94.0),
                            (ExportRange::CurrentPattern, "CURRENT PAT", 98.0),
                        ] {
                            let active = app.export_studio.range == r;
                            if toggle_pill(ui, lbl, active, pal, w * sc, bh, fs - 0.8) {
                                app.export_studio.range = r;
                                app.export_studio.preset = ExportPreset::Custom;
                                dirty = true;
                            }
                        }
                    });
                    if app.export_studio.range == ExportRange::LoopRegion {
                        ui.add_space(4.0 * sc);
                        let (s, e) = app
                            .export_studio
                            .resolved_orders(module, app.selected_order);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("START ORD")
                                    .font(font_mono((mono_fs - 1.0).max(8.0)))
                                    .color(pal.dgray),
                            );
                            if bevel_button(
                                ui,
                                "-",
                                pal,
                                false,
                                Some(pal.white),
                                None,
                                Vec2::new(22.0 * sc, bh),
                                fs,
                            )
                            .clicked()
                            {
                                app.export_studio.loop_start_order = s.saturating_sub(1);
                                app.export_studio.preset = ExportPreset::Custom;
                                dirty = true;
                            }
                            ui.label(
                                egui::RichText::new(format!("{s:02X}"))
                                    .font(font_mono(mono_fs))
                                    .color(pal.yellow),
                            );
                            if bevel_button(
                                ui,
                                "+",
                                pal,
                                false,
                                Some(pal.white),
                                None,
                                Vec2::new(22.0 * sc, bh),
                                fs,
                            )
                            .clicked()
                            {
                                app.export_studio.loop_start_order =
                                    (s + 1).min(total_orders - 1);
                                app.export_studio.preset = ExportPreset::Custom;
                                dirty = true;
                            }
                            ui.add_space(10.0 * sc);
                            ui.label(
                                egui::RichText::new("END ORD")
                                    .font(font_mono((mono_fs - 1.0).max(8.0)))
                                    .color(pal.dgray),
                            );
                            if bevel_button(
                                ui,
                                "-",
                                pal,
                                false,
                                Some(pal.white),
                                None,
                                Vec2::new(22.0 * sc, bh),
                                fs,
                            )
                            .clicked()
                            {
                                let next_e = e.saturating_sub(1).max(s + 1);
                                app.export_studio.loop_end_order = Some(next_e);
                                app.export_studio.preset = ExportPreset::Custom;
                                dirty = true;
                            }
                            ui.label(
                                egui::RichText::new(format!("{e:02X}/{total_orders:02X}"))
                                    .font(font_mono(mono_fs))
                                    .color(pal.yellow),
                            );
                            if bevel_button(
                                ui,
                                "+",
                                pal,
                                false,
                                Some(pal.white),
                                None,
                                Vec2::new(22.0 * sc, bh),
                                fs,
                            )
                            .clicked()
                            {
                                let next_e = (e + 1).min(total_orders);
                                app.export_studio.loop_end_order = if next_e == total_orders {
                                    None
                                } else {
                                    Some(next_e)
                                };
                                app.export_studio.preset = ExportPreset::Custom;
                                dirty = true;
                            }
                        });
                    }
                    ui.add_space(4.0 * sc);
                    ui.horizontal_wrapped(|ui| {
                        let st = &mut app.export_studio;
                        if toggle_pill(
                            ui,
                            "TAIL-WRAP WARMUP",
                            st.warmup_loop,
                            pal,
                            132.0 * sc,
                            bh,
                            fs - 0.8,
                        ) {
                            st.warmup_loop = !st.warmup_loop;
                            st.preset = ExportPreset::Custom;
                            dirty = true;
                        }
                        if toggle_pill(
                            ui,
                            "SPLIT INTRO + LOOP",
                            st.split_intro,
                            pal,
                            134.0 * sc,
                            bh,
                            fs - 0.8,
                        ) {
                            st.split_intro = !st.split_intro;
                            st.preset = ExportPreset::Custom;
                            dirty = true;
                        }
                    });
                });

                // Stems & Manifest card.
                card(ui, pal, "STEMS & METADATA", sc, fs, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("STEMS")
                                .font(font_mono((mono_fs - 1.0).max(8.0)))
                                .color(pal.dgray),
                        );
                        for (sm, lbl, w) in [
                            (ExportStemMode::None, "OFF", 48.0),
                            (ExportStemMode::Channels, "PER CHANNEL", 96.0),
                            (ExportStemMode::Groups, "PER GROUP", 86.0),
                        ] {
                            let active = app.export_studio.stem_mode == sm;
                            if toggle_pill(ui, lbl, active, pal, w * sc, bh, fs - 0.8) {
                                app.export_studio.stem_mode = sm;
                                app.export_studio.preset = ExportPreset::Custom;
                                dirty = true;
                            }
                        }
                    });
                    ui.add_space(4.0 * sc);
                    ui.horizontal_wrapped(|ui| {
                        if toggle_pill(
                            ui,
                            "WRITE MANIFEST.JSON",
                            app.export_studio.write_manifest,
                            pal,
                            146.0 * sc,
                            bh,
                            fs - 0.8,
                        ) {
                            app.export_studio.write_manifest = !app.export_studio.write_manifest;
                            app.export_studio.preset = ExportPreset::Custom;
                            dirty = true;
                        }
                        if app.export_studio.preset.target_tag() != "general"
                            && toggle_pill(
                                ui,
                                "ENGINE HELPERS",
                                app.export_studio.emit_engine_helpers,
                                pal,
                                122.0 * sc,
                                bh,
                                fs - 0.8,
                            )
                        {
                            app.export_studio.emit_engine_helpers =
                                !app.export_studio.emit_engine_helpers;
                            dirty = true;
                        }
                        if app.export_studio.write_manifest {
                            let tag = app.export_studio.preset.target_tag().to_ascii_uppercase();
                            ui.label(
                                egui::RichText::new(format!(
                                    "PROFILE: {tag} (loop frames, beats, sections, key/BPM, QA)"
                                ))
                                .font(font_mono((mono_fs - 1.3).max(8.0)))
                                .color(pal.lcyan),
                            );
                        }
                    });
                });
            } else {
                // ── Sound Lab / Instrument One-Shot & Variation Mode ───
                card(ui, pal, "ONE-SHOT SOURCE", sc, fs, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let cur_src = app.export_studio.sfx_source;
                        if toggle_pill(
                            ui,
                            "PRESET",
                            cur_src == ExportSfxSource::Preset,
                            pal,
                            62.0 * sc,
                            bh,
                            fs - 0.8,
                        ) {
                            app.export_studio.sfx_source = ExportSfxSource::Preset;
                            dirty = true;
                        }
                        if toggle_pill(
                            ui,
                            "CURRENT INS",
                            cur_src == ExportSfxSource::CurrentInstrument,
                            pal,
                            92.0 * sc,
                            bh,
                            fs - 0.8,
                        ) {
                            app.export_studio.sfx_source = ExportSfxSource::CurrentInstrument;
                            dirty = true;
                        }
                        if toggle_pill(
                            ui,
                            "ALL INS",
                            cur_src == ExportSfxSource::AllInstruments,
                            pal,
                            64.0 * sc,
                            bh,
                            fs - 0.8,
                        ) {
                            app.export_studio.sfx_source = ExportSfxSource::AllInstruments;
                            dirty = true;
                        }
                        for (gi, g) in module.instrument_groups.iter().enumerate() {
                            let label = if g.name.trim().is_empty() {
                                format!("GRP {:02}", gi + 1)
                            } else {
                                g.name.to_ascii_uppercase()
                            };
                            let w = ((label.len() as f32 * 6.5 + 16.0) * sc).clamp(52.0 * sc, 130.0 * sc);
                            if toggle_pill(
                                ui,
                                &label,
                                cur_src == ExportSfxSource::InstrumentGroup(gi),
                                pal,
                                w,
                                bh,
                                fs - 0.8,
                            ) {
                                app.export_studio.sfx_source =
                                    ExportSfxSource::InstrumentGroup(gi);
                                dirty = true;
                            }
                        }
                    });
                });

                if app.export_studio.sfx_source == ExportSfxSource::Preset {
                let preset_count = synth::preset_count().max(1);
                let cur_idx = app.export_studio.sfx_preset_idx % preset_count;
                let cur_info = synth::preset_info(cur_idx);

                card(ui, pal, "SOUND LAB PRESET", sc, fs, |ui| {
                    ui.horizontal(|ui| {
                        let (tag, hex) = model_tag(cur_info.model);
                        ui.label(
                            egui::RichText::new(format!("[{tag}] {}", cur_info.name))
                                .font(font_mono(mono_fs))
                                .color(Color32::from_rgb(
                                    ((hex >> 16) & 0xFF) as u8,
                                    ((hex >> 8) & 0xFF) as u8,
                                    (hex & 0xFF) as u8,
                                )),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if bevel_button(
                                ui,
                                if sfx_preview_running { "STOP" } else { "PREVIEW" },
                                pal,
                                sfx_preview_running,
                                Some(if sfx_preview_running {
                                    pal.yellow
                                } else {
                                    pal.lgreen
                                }),
                                None,
                                Vec2::new(72.0 * sc, bh),
                                fs - 0.8,
                            )
                            .clicked()
                            {
                                if sfx_preview_running {
                                    stop_preview_sfx = true;
                                } else {
                                    preview_sfx = true;
                                }
                            }
                        });
                    });
                    ui.add_space(3.0 * sc);
                    let list_h = (152.0 * sc).max(110.0);
                    egui::Frame::NONE
                        .fill(pal.scope_bg)
                        .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                        .inner_margin(egui::Margin::same(3))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("lt_export_sfx_presets")
                                .max_height(list_h)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    for i in 0..synth::preset_count() {
                                        let info = synth::preset_info(i);
                                        let (tag, hex) = model_tag(info.model);
                                        let selected = i == cur_idx;
                                        let resp = bevel_button(
                                            ui,
                                            &format!("[{tag}] {}", info.name),
                                            pal,
                                            selected,
                                            Some(if selected {
                                                pal.yellow
                                            } else {
                                                Color32::from_rgb(
                                                    ((hex >> 16) & 0xFF) as u8,
                                                    ((hex >> 8) & 0xFF) as u8,
                                                    (hex & 0xFF) as u8,
                                                )
                                            }),
                                            if selected {
                                                Some(mix(pal.scope_bg, pal.select_bg, 0.55))
                                            } else {
                                                None
                                            },
                                            Vec2::new(ui.available_width(), (18.0 * sc).round()),
                                            (mono_fs - 0.8).max(8.0),
                                        );
                                        if resp.clicked() {
                                            app.export_studio.sfx_preset_idx = i;
                                            preview_sfx = true;
                                            dirty = true;
                                        }
                                    }
                                });
                        });
                });
                } else {
                    let slots = app
                        .export_studio
                        .sfx_target_slots(module, app.selected_instrument);
                    card(
                        ui,
                        pal,
                        &format!("TARGET INSTRUMENTS ({})", slots.len()),
                        sc,
                        fs,
                        |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(if slots.is_empty() {
                                        "No non-empty instruments in this selection."
                                    } else {
                                        "[GEN] = synth recipe (full jitter) · [SMP] = raw sample (pitch jitter)"
                                    })
                                    .font(font_mono((mono_fs - 1.2).max(8.0)))
                                    .color(if slots.is_empty() { pal.lred } else { pal.dgray }),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if bevel_button(
                                            ui,
                                            if sfx_preview_running { "STOP" } else { "PREVIEW" },
                                            pal,
                                            sfx_preview_running,
                                            Some(if sfx_preview_running {
                                                pal.yellow
                                            } else {
                                                pal.lgreen
                                            }),
                                            None,
                                            Vec2::new(72.0 * sc, bh),
                                            fs - 0.8,
                                        )
                                        .clicked()
                                        {
                                            if sfx_preview_running {
                                                stop_preview_sfx = true;
                                            } else {
                                                preview_sfx = true;
                                            }
                                        }
                                    },
                                );
                            });
                            if !slots.is_empty() {
                                ui.add_space(3.0 * sc);
                                egui::Frame::NONE
                                    .fill(pal.scope_bg)
                                    .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                                    .inner_margin(egui::Margin::same(4))
                                    .show(ui, |ui| {
                                        egui::ScrollArea::vertical()
                                            .id_salt("lt_export_target_ins")
                                            .max_height((120.0 * sc).max(80.0))
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                for &slot in &slots {
                                                    let ins = &module.instruments[slot];
                                                    let primary = &ins.samples[0];
                                                    let kind = if primary.generator.is_some() {
                                                        "GEN"
                                                    } else {
                                                        "SMP"
                                                    };
                                                    let ch = if primary.data.is_stereo() {
                                                        "ST"
                                                    } else {
                                                        "MO"
                                                    };
                                                    let nm = if ins.name.trim().is_empty() {
                                                        "(unnamed)"
                                                    } else {
                                                        ins.name.as_str()
                                                    };
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "{:02X} [{kind}|{ch}] {nm}",
                                                            slot + 1
                                                        ))
                                                        .font(font_mono((mono_fs - 0.9).max(8.0)))
                                                        .color(pal.white),
                                                    );
                                                }
                                            });
                                    });
                            }
                        },
                    );
                }

                card(ui, pal, "VARIATION PARAMETERS", sc, fs, |ui| {
                    let st = &mut app.export_studio;
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("RATE")
                                .font(font_mono((mono_fs - 1.0).max(8.0)))
                                .color(pal.dgray),
                        );
                        for (val, lbl, w) in [
                            (None, "NATIVE", 60.0),
                            (Some(44_100), "44.1k", 56.0),
                            (Some(48_000), "48k", 48.0),
                        ] {
                            let active = st.sfx_sample_rate == val;
                            if toggle_pill(ui, lbl, active, pal, w * sc, bh, fs - 0.8) {
                                st.sfx_sample_rate = val;
                                dirty = true;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("COUNT")
                                .font(font_mono((mono_fs - 1.0).max(8.0)))
                                .color(pal.dgray),
                        );
                        if ui
                            .add(egui::Slider::new(&mut st.sfx_count, 1..=32))
                            .changed()
                        {
                            dirty = true;
                        }
                        if st.sfx_count == 1 {
                            ui.label(
                                egui::RichText::new("(1-shot)")
                                    .font(font_mono((mono_fs - 1.3).max(8.0)))
                                    .color(pal.lcyan),
                            );
                        }
                        ui.add_space(10.0 * sc);
                        ui.label(
                            egui::RichText::new("SEED")
                                .font(font_mono((mono_fs - 1.0).max(8.0)))
                                .color(pal.dgray),
                        );
                        if bevel_button(
                            ui,
                            "-",
                            pal,
                            false,
                            Some(pal.white),
                            None,
                            Vec2::new(22.0 * sc, bh),
                            fs,
                        )
                        .clicked()
                        {
                            st.sfx_seed = st.sfx_seed.saturating_sub(1).max(1);
                            dirty = true;
                        }
                        ui.label(
                            egui::RichText::new(format!("{}", st.sfx_seed))
                                .font(font_mono(mono_fs))
                                .color(pal.yellow),
                        );
                        if bevel_button(
                            ui,
                            "+",
                            pal,
                            false,
                            Some(pal.white),
                            None,
                            Vec2::new(22.0 * sc, bh),
                            fs,
                        )
                        .clicked()
                        {
                            st.sfx_seed = st.sfx_seed.saturating_add(1);
                            dirty = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("PITCH (±st)")
                                .font(font_mono((mono_fs - 1.0).max(8.0)))
                                .color(pal.dgray),
                        );
                        dirty |= ui
                            .add(egui::Slider::new(&mut st.sfx_pitch_jitter, 0.0..=12.0))
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("TONE JITTER")
                                .font(font_mono((mono_fs - 1.0).max(8.0)))
                                .color(pal.dgray),
                        );
                        dirty |= ui
                            .add(egui::Slider::new(&mut st.sfx_tone_jitter, 0.0..=0.5))
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("DECAY JITTER")
                                .font(font_mono((mono_fs - 1.0).max(8.0)))
                                .color(pal.dgray),
                        );
                        dirty |= ui
                            .add(egui::Slider::new(&mut st.sfx_decay_jitter, 0.0..=0.5))
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("NORM (dBFS)")
                                .font(font_mono((mono_fs - 1.0).max(8.0)))
                                .color(pal.dgray),
                        );
                        dirty |= ui
                            .add(egui::Slider::new(&mut st.sfx_norm_db, -18.0..=0.0))
                            .changed();
                    });
                    ui.add_space(3.0 * sc);
                    ui.horizontal_wrapped(|ui| {
                        if toggle_pill(
                            ui,
                            "TRIM SILENCE",
                            st.sfx_trim,
                            pal,
                            104.0 * sc,
                            bh,
                            fs - 0.8,
                        ) {
                            st.sfx_trim = !st.sfx_trim;
                            dirty = true;
                        }
                        if toggle_pill(
                            ui,
                            "WRITE VARIATIONS.JSON",
                            st.sfx_manifest,
                            pal,
                            154.0 * sc,
                            bh,
                            fs - 0.8,
                        ) {
                            st.sfx_manifest = !st.sfx_manifest;
                            dirty = true;
                        }
                    });
                });
            }

            // Live description of the selected combination of options.
            let desc = app.export_studio.describe_selection(
                module,
                app.selected_order,
                app.selected_instrument,
                eng.limiter_enabled(),
            );
            card(ui, pal, "WHAT THIS EXPORT DOES", sc, fs, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&desc.headline)
                            .font(font_ui_bold((fs - 0.3).max(8.5)))
                            .color(if desc.ok { pal.yellow } else { pal.lred }),
                    )
                    .wrap(),
                );
                if !desc.details.is_empty() {
                    ui.add_space(3.0 * sc);
                    for (tag, text) in &desc.details {
                        let mut job = egui::text::LayoutJob::default();
                        job.append(
                            &format!("{tag:<6} "),
                            0.0,
                            egui::TextFormat {
                                font_id: font_mono((mono_fs - 1.3).max(8.0)),
                                color: pal.lcyan,
                                ..Default::default()
                            },
                        );
                        job.append(
                            text,
                            0.0,
                            egui::TextFormat {
                                font_id: font_ui((fs - 0.8).max(8.5)),
                                color: pal.lgray,
                                ..Default::default()
                            },
                        );
                        ui.add(egui::Label::new(job).wrap());
                    }
                }
                if !desc.notes.is_empty() {
                    ui.add_space(3.0 * sc);
                    let note_col = mix(pal.yellow, pal.lred, 0.32);
                    for note in &desc.notes {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!("! {note}"))
                                    .font(font_ui((fs - 0.9).max(8.2)))
                                    .color(note_col),
                            )
                            .wrap(),
                        );
                    }
                }
            });
            });
        });

    // ── Right Column: Pre-Flight Preview, Live Progress, CTA, & QA ─────
    let right_inner = panel_frame(ui, right_rect, "PRE-FLIGHT & QA", pal.yellow, pal, header_h);
    let mut rchild = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right_inner.shrink(5.0))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    egui::ScrollArea::vertical()
        .id_salt("lt_export_right")
        .auto_shrink([false, false])
        .show(&mut rchild, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0 * sc;

            let (start_o, end_o) = app
                .export_studio
                .resolved_orders(module, app.selected_order);
            let root_name = JAM_ROOT_NAMES
                .get(module.scale_root_pc() as usize)
                .copied()
                .unwrap_or("C");
            let est_secs = module.rough_duration_secs().max(0.05) as f64;
            let frac = (end_o.saturating_sub(start_o) as f64 / total_orders as f64).clamp(0.0, 1.0);
            let range_secs = est_secs * frac;
            let est_mb = (range_secs * app.export_studio.sample_rate as f64 * 4.0) / 1_048_576.0;
            let (est_passes, est_stems, est_workers) =
                app.export_studio.estimated_passes(module, app.selected_order);

            card(ui, pal, "SONG SUMMARY", sc, fs, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{} BPM  ·  {} CH  ·  {} {}\nORDERS {:02X}..{:02X}  ·  ~{:.1}s  ·  ~{:.1} MB WAV",
                        module.bpm,
                        module.channels,
                        root_name,
                        module.scale_name(),
                        start_o,
                        end_o,
                        range_secs,
                        est_mb
                    ))
                    .font(font_mono((mono_fs - 0.8).max(8.0)))
                    .color(pal.lgray),
                );
                if est_passes > 0 {
                    let thr_note = if est_workers > 1 {
                        format!(" · {est_workers} threads")
                    } else {
                        String::new()
                    };
                    let stem_note = if est_stems > 0 {
                        format!(" · {est_stems} stem(s)")
                    } else {
                        String::new()
                    };
                    ui.add_space(2.0 * sc);
                    ui.label(
                        egui::RichText::new(format!(
                            "WORKLOAD  ~{est_passes} pass(es){stem_note}{thr_note}"
                        ))
                        .font(font_mono((mono_fs - 1.2).max(8.0)))
                        .color(if est_passes >= 12 {
                            pal.yellow
                        } else {
                            pal.lcyan
                        }),
                    );
                    if est_passes >= 12 && !is_exporting {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    "Runs in the background with live progress & Cancel (empty channels skipped automatically).",
                                )
                                .font(font_ui((fs - 1.1).max(8.0)))
                                .color(pal.dgray),
                            )
                            .wrap(),
                        );
                    }
                }
            });

            if let Some(job) = &app.export_studio_job {
                let snap = job.snapshot();
                let pct = (snap.fraction * 100.0).clamp(0.0, 100.0);
                let title = if snap.cancelling {
                    "CANCELLING EXPORT..."
                } else {
                    "EXPORT IN PROGRESS"
                };
                card(ui, pal, title, sc, fs, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&snap.stage)
                                    .font(font_ui_bold((fs - 0.5).max(8.5)))
                                    .color(if snap.cancelling {
                                        pal.yellow
                                    } else {
                                        pal.lcyan
                                    }),
                            )
                            .wrap(),
                        );
                    });
                    ui.add_space(4.0 * sc);

                    // Custom crisp segmented progress bar.
                    let bar_h = (16.0 * sc).round();
                    let bar_w = ui.available_width();
                    let (bar_rect, _) =
                        ui.allocate_exact_size(Vec2::new(bar_w, bar_h), egui::Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(bar_rect, 0.0, pal.scope_bg);
                    let fill_w = (bar_rect.width() * snap.fraction.clamp(0.0, 1.0)).max(2.0);
                    let fill_rect =
                        Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
                    let fill_col = if snap.cancelling {
                        mix(pal.yellow, pal.lred, 0.35)
                    } else {
                        mix(pal.cyan, pal.lgreen, snap.fraction.clamp(0.0, 1.0))
                    };
                    p.rect_filled(fill_rect, 0.0, fill_col);
                    p.rect_stroke(bar_rect, 0.0, Stroke::new(1.0_f32, pal.panel_line), egui::StrokeKind::Inside);
                    p.text(
                        bar_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        format!("{pct:.0}%"),
                        font_mono((mono_fs - 0.5).max(8.5)),
                        pal.white,
                    );

                    ui.add_space(4.0 * sc);
                    let eta_txt = match snap.eta_secs {
                        Some(e) if !snap.cancelling => format!("ETA ~{}", fmt_duration(e)),
                        _ if snap.cancelling => "CLEANING UP...".to_string(),
                        _ => "ETA calculating...".to_string(),
                    };
                    let step_txt = if snap.total_steps > 0 {
                        format!(
                            "STEP {}/{}",
                            snap.step_index.min(snap.total_steps),
                            snap.total_steps
                        )
                    } else {
                        "WORKING".to_string()
                    };
                    let thr_txt = if snap.workers > 1 {
                        format!("  ·  {}T", snap.workers)
                    } else {
                        String::new()
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "{step_txt}  ·  {}  ·  {eta_txt}{thr_txt}",
                            fmt_duration(snap.elapsed_secs)
                        ))
                        .font(font_mono((mono_fs - 1.0).max(8.0)))
                        .color(pal.lgray),
                    );
                    if !snap.current_file.is_empty() {
                        ui.label(
                            egui::RichText::new(format!("FILE  {}", snap.current_file))
                                .font(font_mono((mono_fs - 1.2).max(8.0)))
                                .color(pal.dgray),
                        );
                    }
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("DEST  {}", job.out_dir().display()))
                                .font(font_mono((mono_fs - 1.2).max(8.0)))
                                .color(pal.lcyan),
                        )
                        .wrap(),
                    );

                    if !snap.completed_files.is_empty() {
                        ui.add_space(3.0 * sc);
                        for f in snap.completed_files.iter().rev().take(6) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0 * sc;
                                let (ck_rect, _) = ui.allocate_exact_size(
                                    Vec2::splat((10.0 * sc).clamp(8.0, 12.0)),
                                    egui::Sense::hover(),
                                );
                                draw_vector_check(ui.painter(), ck_rect, pal.lgreen);
                                ui.label(
                                    egui::RichText::new(f)
                                        .font(font_mono((mono_fs - 1.3).max(7.5)))
                                        .color(pal.lgreen),
                                );
                            });
                        }
                        if snap.completed_files.len() > 6 {
                            ui.label(
                                egui::RichText::new(format!(
                                    "  +{} more finished",
                                    snap.completed_files.len() - 6
                                ))
                                .font(font_mono((mono_fs - 1.3).max(7.5)))
                                .color(pal.dgray),
                            );
                        }
                    }

                    ui.add_space(6.0 * sc);
                    let cancel_lbl = if snap.cancelling {
                        "CANCELLING..."
                    } else {
                        "CANCEL EXPORT"
                    };
                    let btn_gap = 6.0 * sc;
                    let open_w = (96.0 * sc).round();
                    let cancel_w = (ui.available_width() - open_w - btn_gap).max(100.0);
                    let job_dir = job.out_dir().to_path_buf();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = btn_gap;
                        if bevel_button(
                            ui,
                            cancel_lbl,
                            pal,
                            true,
                            Some(pal.white),
                            Some(mix(pal.scope_bg, pal.red, 0.48)),
                            Vec2::new(cancel_w, (26.0 * sc).round()),
                            fs,
                        )
                        .clicked()
                            && !snap.cancelling
                        {
                            cancel_export = true;
                        }
                        if bevel_button(
                            ui,
                            "OPEN FOLDER",
                            pal,
                            false,
                            Some(pal.lcyan),
                            None,
                            Vec2::new(open_w, (26.0 * sc).round()),
                            (fs - 0.8).max(8.2),
                        )
                        .clicked()
                        {
                            open_folder = Some(job_dir);
                        }
                    });
                    ui.add_space(2.0 * sc);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "UI stays live — you can switch tabs while exporting.",
                            )
                            .font(font_ui((fs - 1.1).max(8.0)))
                            .color(pal.dgray),
                        )
                        .wrap(),
                    );
                });
            } else {
                let planned = app.export_studio.preview_files(
                    module,
                    app.selected_order,
                    app.selected_instrument,
                );
                card(
                    ui,
                    pal,
                    &format!("OUTPUT FILES ({})", planned.len()),
                    sc,
                    fs,
                    |ui| {
                        if planned.is_empty() {
                            ui.label(
                                egui::RichText::new("Select at least one output format.")
                                    .font(font_ui(fs - 0.5))
                                    .color(pal.lred),
                            );
                        } else {
                            for f in &planned {
                                ui.label(
                                    egui::RichText::new(format!("• {f}"))
                                        .font(font_mono((mono_fs - 0.8).max(8.0)))
                                        .color(pal.white),
                                );
                            }
                        }
                        let dest_display = if app.export_studio.out_dir.trim().is_empty() {
                            "exports"
                        } else {
                            app.export_studio.out_dir.trim()
                        };
                        ui.add_space(3.0 * sc);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!("DEST  {dest_display}"))
                                    .font(font_mono((mono_fs - 1.2).max(8.0)))
                                    .color(pal.lcyan),
                            )
                            .wrap(),
                        );
                    },
                );

                let cta_label = match app.export_studio.mode {
                    ExportMode::Music => "EXPORT NOW",
                    ExportMode::Variations => "GENERATE VARIATIONS",
                };
                let btn_gap = 6.0 * sc;
                let browse_w = (82.0 * sc).round();
                let cta_w = (ui.available_width() - browse_w - btn_gap).max(120.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = btn_gap;
                    if bevel_button(
                        ui,
                        cta_label,
                        pal,
                        true,
                        Some(pal.yellow),
                        Some(mix(pal.scope_bg, pal.green, 0.30)),
                        Vec2::new(cta_w, (30.0 * sc).round()),
                        fs + 1.0,
                    )
                    .clicked()
                    {
                        run_export = true;
                    }
                    if bevel_button(
                        ui,
                        "FOLDER...",
                        pal,
                        false,
                        Some(pal.lcyan),
                        None,
                        Vec2::new(browse_w, (30.0 * sc).round()),
                        (fs - 0.5).max(8.5),
                    )
                    .clicked()
                    {
                        browse_dir = true;
                    }
                });
            }

            if !is_exporting {
                if let Some(last) = &app.export_studio.last_run {
                    let head_col = if last.ok {
                        pal.lgreen
                    } else if last.cancelled {
                        pal.yellow
                    } else {
                        pal.lred
                    };
                    let head_prefix = if last.ok {
                        "[OK] "
                    } else if last.cancelled {
                        "[!] "
                    } else {
                        "[X] "
                    };
                    card(ui, pal, "LAST EXPORT / QA", sc, fs, |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!("{head_prefix}{}", last.headline))
                                    .font(font_ui_bold(fs - 0.2))
                                    .color(head_col),
                            )
                            .wrap(),
                        );
                        if let Some(qa) = &last.loop_qa {
                            let seam_col = if qa.click_warning {
                                pal.lred
                            } else {
                                pal.lgreen
                            };
                            let seam_lbl = if qa.click_warning { "CLICK?" } else { "OK" };
                            ui.add_space(3.0 * sc);
                            ui.label(
                                egui::RichText::new(format!(
                                    "LEN   {:.2}s ({} f)\nPEAK  {:.1} dB   RMS {:.1} dB\nCLIPS {}   DC {:.4}\nSEAM  {:.1} dB  [{}]  WRAP {}",
                                    qa.seconds,
                                    qa.frames,
                                    qa.peak_db,
                                    qa.rms_db,
                                    qa.clip_samples,
                                    qa.dc_offset,
                                    qa.seam_db,
                                    seam_lbl,
                                    if last.tail_wrapped { "ON" } else { "OFF" }
                                ))
                                .font(font_mono((mono_fs - 0.9).max(8.0)))
                                .color(seam_col),
                            );
                            if last.sections > 0 || last.beats > 0 {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "META  {} sections · {} beats · {} stem(s)",
                                        last.sections, last.beats, last.stems
                                    ))
                                    .font(font_mono((mono_fs - 1.1).max(8.0)))
                                    .color(pal.lcyan),
                                );
                            }
                        }
                        if let Some(mp) = &last.manifest_path {
                            ui.label(
                                egui::RichText::new(format!(
                                    "JSON  {}",
                                    mp.file_name()
                                        .map(|s| s.to_string_lossy().into_owned())
                                        .unwrap_or_default()
                                ))
                                .font(font_mono((mono_fs - 1.1).max(8.0)))
                                .color(pal.yellow),
                            );
                        }
                        for p in last.files.iter().take(10) {
                            ui.label(
                                egui::RichText::new(format!(
                                    "  {}",
                                    p.file_name()
                                        .map(|s| s.to_string_lossy().into_owned())
                                        .unwrap_or_default()
                                ))
                                .font(font_mono((mono_fs - 1.3).max(7.5)))
                                .color(pal.lgray),
                            );
                        }
                        if last.files.len() > 10 {
                            ui.label(
                                egui::RichText::new(format!(
                                    "  +{} more...",
                                    last.files.len() - 10
                                ))
                                .font(font_mono((mono_fs - 1.3).max(7.5)))
                                .color(pal.dgray),
                            );
                        }
                        if last.ok {
                            if let Some(dir) = &last.out_dir {
                                ui.add_space(4.0 * sc);
                                if bevel_button(
                                    ui,
                                    "OPEN FOLDER",
                                    pal,
                                    false,
                                    Some(pal.lcyan),
                                    None,
                                    Vec2::new(ui.available_width(), (22.0 * sc).round()),
                                    (fs - 0.6).max(8.5),
                                )
                                .clicked()
                                {
                                    open_folder = Some(dir.clone());
                                }
                            }
                        }
                    });
                }
            }
        });

    if preview_sfx {
        app.export_preview_sfx_preset();
        dirty = true;
    } else if stop_preview_sfx {
        app.lock().stop_preview();
        app.sample_preview_active = false;
        dirty = true;
    }
    if cancel_export {
        app.export_cancel();
        dirty = true;
    }
    if browse_dir {
        app.open_export_dir_browser();
        dirty = true;
    }
    if let Some(dir) = open_folder {
        app.export_open_folder(&dir);
    }
    if run_export {
        app.export_start_active();
        dirty = true;
    }
    dirty
}

fn draw_vector_check(painter: &egui::Painter, rect: Rect, color: Color32) {
    let w = rect.width();
    let h = rect.height();
    let p0 = Pos2::new(rect.min.x + w * 0.14, rect.min.y + h * 0.54);
    let p1 = Pos2::new(rect.min.x + w * 0.40, rect.min.y + h * 0.80);
    let p2 = Pos2::new(rect.min.x + w * 0.88, rect.min.y + h * 0.22);
    let stroke = Stroke::new((w * 0.17).clamp(1.2, 2.2), color);
    painter.line_segment([p0, p1], stroke);
    painter.line_segment([p1, p2], stroke);
}

fn fmt_duration(secs: f64) -> String {
    let s = secs.max(0.0);
    if s < 60.0 {
        format!("{s:.1}s")
    } else {
        let total = s.round() as u64;
        let m = total / 60;
        let rem = total % 60;
        format!("{m}m {rem:02}s")
    }
}
