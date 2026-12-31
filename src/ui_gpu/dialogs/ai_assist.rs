//! AI Assist chat, settings, MCP status, and write-confirmation modal.

use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2};

use crate::engine::Engine;
use crate::ui::app::{
    ai_chat_lines, Action, AiField, AiTab, App, AI_PROVIDER_PRESETS, AI_STARTER_PROMPTS,
};
use crate::ui_gpu::theme::{font_mono, font_ui, font_ui_bold, mapped, mix, Palette};
use crate::ui_gpu::widgets::bevel_button;

use super::show_modal_frame_ex;

pub(super) fn draw_ai_assist(
    ctx: &egui::Context,
    app: &mut App,
    _eng: &Engine,
    pal: &Palette,
    sc: f32,
    act: &mut Option<Action>,
) -> bool {
    let fs = (10.5 * sc).clamp(9.0, 12.5);
    let mono_fs = (9.5 * sc).clamp(8.5, 11.5);
    let bh = (20.0 * sc).round();
    let mut dirty = false;

    let tab = app.ai_state.tab;
    let configured = app.ai_state.configured;
    let busy = app.ai_state.busy;
    let scanning = app.ai_state.scanning;
    let lines = ai_chat_lines(&app.ai_state);
    let mut prompt = app.ai_state.prompt.clone();
    let mut base_url = app.ai_state.config.base_url.clone();
    let mut model = app.ai_state.config.model.clone();
    let mut api_key = app.ai_state.config.api_key.clone();
    let discovered = app.ai_state.discovered.clone();
    let pending_info = app
        .ai_state
        .pending_write
        .as_ref()
        .map(|pw| (pw.request.action.clone(), pw.request.path.clone()));
    let has_pending_write = pending_info.is_some();

    let title = if configured {
        let m_short: String = model.chars().take(24).collect();
        format!("AI ASSIST   [{m_short}]")
    } else {
        "AI ASSIST   [NOT CONFIGURED]".to_string()
    };
    let mcp_badge = match &app.mcp_bridge {
        Some(b) => format!("MCP LIVE :{}", b.port),
        None => "MCP HEADLESS".to_string(),
    };
    let mcp_col = if app.mcp_bridge.is_some() {
        pal.lgreen
    } else {
        pal.dgray
    };
    let needs_setup = !busy && !configured && app.ai_state.last_stats.is_none();

    let (status_txt, status_col) = if busy {
        let elapsed = app
            .ai_state
            .started_at
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0);
        let spin = ['|', '/', '-', '\\'][((elapsed * 8.0) as usize) % 4];
        if let Some(p) = &app.ai_state.progress {
            let speed = if p.tokens > 0 && p.tok_per_sec > 0.0 {
                format!("{}t {:.1} tok/s", p.tokens, p.tok_per_sec)
            } else if p.tokens > 0 {
                format!("{}t", p.tokens)
            } else {
                "waiting".to_string()
            };
            (
                format!(
                    "{spin} R{}/{} {elapsed:4.1}s | {speed:14} | {}",
                    p.round, p.max_rounds, p.phase
                ),
                pal.yellow,
            )
        } else {
            (format!("{spin} Working... {elapsed:4.1}s"), pal.yellow)
        }
    } else if let Some(stats) = &app.ai_state.last_stats {
        (format!("Last turn: {stats}"), pal.lcyan)
    } else if needs_setup {
        (
            "Setup required: local AI or API key in SETTINGS".to_string(),
            pal.yellow,
        )
    } else {
        (
            "Ready - streaming + live tok/s enabled".to_string(),
            pal.dgray,
        )
    };

    let mut do_history_prev = false;
    let mut do_history_next = false;
    let mut do_cycle_field = false;
    let focus_before = app.ai_state.focus;
    let focus_request_key = egui::Id::new("lt_ai_focus_req");
    let prompt_id = egui::Id::new("lt_ai_prompt_edit");
    let prompt_h_key = egui::Id::new("lt_ai_prompt_h");
    let modal_size_key = egui::Id::new("lt_ai_modal_size");
    let autofocus_key = egui::Id::new("lt_ai_autofocus_done");

    let win = ctx.screen_rect();
    let default_size = Vec2::new(740.0 * sc, 500.0 * sc);
    let min_modal = Vec2::new(520.0 * sc, 360.0 * sc);
    let max_modal = Vec2::new(
        (win.width() - 24.0).max(min_modal.x),
        (win.height() - 24.0).max(min_modal.y),
    );
    let mut modal_size = ctx
        .data(|d| d.get_temp::<Vec2>(modal_size_key))
        .unwrap_or(default_size);
    modal_size.x = modal_size.x.clamp(min_modal.x, max_modal.x).round();
    modal_size.y = modal_size.y.clamp(min_modal.y, max_modal.y).round();

    let default_prompt_h = (56.0 * sc).round();
    let min_prompt_h = (36.0 * sc).round();
    let max_prompt_h = (modal_size.y * 0.45)
        .max(min_prompt_h + 20.0)
        .min(240.0 * sc);
    let prompt_h = ctx
        .data(|d| d.get_temp::<f32>(prompt_h_key))
        .unwrap_or(default_prompt_h)
        .clamp(min_prompt_h, max_prompt_h)
        .round();

    // Auto-focus the prompt input once when AI Assist opens on the Chat tab so
    // typing and Ctrl+V work immediately without clicking first.
    let autofocus_done = ctx
        .data(|d| d.get_temp::<bool>(autofocus_key))
        .unwrap_or(false);
    if !autofocus_done && tab == AiTab::Chat && !busy && !has_pending_write {
        ctx.data_mut(|d| {
            d.insert_temp(focus_request_key, AiField::Prompt);
            d.insert_temp(autofocus_key, true);
        });
    }

    let mut resize_delta = Vec2::ZERO;
    let mut resize_reset = false;
    let mut prompt_resize_delta = 0.0_f32;
    let mut prompt_resize_reset = false;
    let below_chat_key = egui::Id::new("lt_ai_below_chat_h");
    let mut chat_bottom_y: Option<f32> = None;
    let mut chat_overhead = 0.0_f32;

    let (closed, help) = show_modal_frame_ex(
        ctx,
        "lt_dlg_ai",
        &title,
        None,
        modal_size,
        pal,
        sc,
        true,
        true,
        Some(egui::Id::new("lt_dlg_ai_pos")),
        |ui| {
            // Top tab bar + MCP status badge.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if bevel_button(
                    ui,
                    "CHAT",
                    pal,
                    tab == AiTab::Chat,
                    Some(if tab == AiTab::Chat {
                        pal.yellow
                    } else {
                        pal.lgray
                    }),
                    None,
                    Vec2::new(74.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                    && !has_pending_write
                {
                    *act = Some(Action::AiTab(AiTab::Chat));
                    ctx.data_mut(|d| d.insert_temp(focus_request_key, AiField::Prompt));
                }
                if bevel_button(
                    ui,
                    "SETTINGS",
                    pal,
                    tab == AiTab::Settings,
                    Some(if tab == AiTab::Settings {
                        pal.yellow
                    } else {
                        pal.lgray
                    }),
                    None,
                    Vec2::new(88.0 * sc, bh),
                    fs - 0.5,
                )
                .clicked()
                    && !has_pending_write
                {
                    *act = Some(Action::AiTab(AiTab::Settings));
                    ctx.data_mut(|d| d.insert_temp(focus_request_key, AiField::BaseUrl));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(&mcp_badge)
                            .font(font_mono(mono_fs))
                            .color(mcp_col),
                    );
                });
            });
            ui.add_space(4.0);

            // Blocking write-confirmation modal box inside AI Assist.
            if let Some((ref req_action, ref req_path)) = pending_info {
                egui::Frame::none()
                    .fill(mix(pal.scope_bg, pal.yellow, 0.14))
                    .stroke(Stroke::new(2.0_f32, pal.yellow))
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("CONFIRM FILE WRITE")
                                .font(font_ui_bold(fs + 0.5))
                                .color(pal.yellow),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(req_action)
                                .font(font_ui(fs))
                                .color(pal.white),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("Destination:")
                                .font(font_ui_bold(fs - 0.5))
                                .color(pal.lblue),
                        );
                        let clean: String = req_path
                            .chars()
                            .map(|c| if c.is_control() { ' ' } else { c })
                            .collect();
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(clean)
                                    .font(font_mono(mono_fs))
                                    .color(pal.lcyan),
                            )
                            .selectable(true),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(
                                "Enter = ALLOW   Esc = DENY   AI requested this file write",
                            )
                            .font(font_ui(fs - 0.8))
                            .color(pal.dgray),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if bevel_button(
                                ui,
                                "ALLOW",
                                pal,
                                true,
                                Some(pal.white),
                                Some(mix(pal.scope_bg, pal.green, 0.4)),
                                Vec2::new(96.0 * sc, bh + 2.0),
                                fs,
                            )
                            .clicked()
                            {
                                *act = Some(Action::AiWriteAllow);
                            }
                            if bevel_button(
                                ui,
                                "DENY",
                                pal,
                                false,
                                Some(pal.yellow),
                                Some(mix(pal.scope_bg, pal.red, 0.35)),
                                Vec2::new(96.0 * sc, bh + 2.0),
                                fs,
                            )
                            .clicked()
                            {
                                *act = Some(Action::AiWriteDeny);
                            }
                        });
                    });
                ui.add_space(6.0);
            }

            ui.add_enabled_ui(!has_pending_write, |ui| {
            if tab == AiTab::Chat {
                // Measure exact height below the chat log from the previous frame so
                // resizing the modal, prompt box, or DPI never leaves dead bottom space.
                let cached_below = ctx
                    .data(|d| d.get_temp::<f32>(below_chat_key))
                    .unwrap_or(prompt_h + 52.0 + 36.0 * sc);
                let chat_h = (ui.available_height() - cached_below).max(72.0 * sc);
                let chat_top_y = ui.cursor().top();

                // Selectable chat log with YOU > / AI > accent bars.
                let chat_frame = egui::Frame::none()
                    .fill(pal.scope_bg)
                    .stroke(Stroke::new(1.0_f32, pal.panel_line))
                    .inner_margin(egui::Margin::same(4.0))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("lt_ai_chat")
                            .max_height(chat_h)
                            .min_scrolled_height(chat_h)
                            .auto_shrink([false, false])
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                for (col_u32, text) in &lines {
                                    let is_you = text.starts_with("YOU>")
                                        || text.starts_with("YOU >")
                                        || text.starts_with("You >");
                                    let is_ai = text.starts_with("AI >") || text.starts_with("AI  >");
                                    let fg = mapped(app.theme, *col_u32);
                                    let bg = if is_you {
                                        mix(pal.scope_bg, pal.blue, if pal.is_light { 0.10 } else { 0.25 })
                                    } else if is_ai {
                                        mix(pal.scope_bg, pal.cyan, if pal.is_light { 0.08 } else { 0.12 })
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    let row = egui::Frame::none()
                                        .fill(bg)
                                        .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                                        .show(ui, |ui| {
                                            ui.horizontal_top(|ui| {
                                                let text_w = ui.available_width().max(60.0);
                                                ui.allocate_ui_with_layout(
                                                    Vec2::new(text_w, 0.0),
                                                    egui::Layout::top_down(egui::Align::Min),
                                                    |ui| {
                                                        ui.set_width(text_w);
                                                        ui.add(
                                                            egui::Label::new(
                                                                egui::RichText::new(text)
                                                                    .font(font_ui(fs - 0.4))
                                                                    .color(fg),
                                                            )
                                                            .wrap()
                                                            .selectable(true),
                                                        );
                                                    },
                                                );
                                            });
                                        });
                                    if is_you {
                                        ui.painter().rect_filled(Rect::from_min_size(row.response.rect.min, Vec2::new(2.5, row.response.rect.height())), 0.0, pal.yellow);
                                    } else if is_ai {
                                        ui.painter().rect_filled(Rect::from_min_size(row.response.rect.min, Vec2::new(2.5, row.response.rect.height())), 0.0, pal.lcyan);
                                    }
                                }
                            });
                    });
                chat_bottom_y = Some(chat_frame.response.rect.max.y);
                chat_overhead = (chat_frame.response.rect.max.y - chat_top_y - chat_h).max(0.0);

                // Live progress / tok/s / setup status strip + OPEN SETTINGS CTA.
                ui.add_space(4.0);
                egui::Frame::none()
                    .fill(if busy { mix(pal.scope_bg, pal.blue, if pal.is_light { 0.10 } else { 0.28 }) } else if needs_setup { mix(pal.scope_bg, pal.yellow, 0.16) } else { pal.scope_bg })
                    .stroke(Stroke::new(1.0_f32, if busy { pal.lcyan } else if needs_setup { pal.yellow } else { pal.panel_line }))
                    .inner_margin(egui::Margin::symmetric(6.0, 3.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(&status_txt).font(font_mono(mono_fs - 0.3)).color(status_col));
                            if needs_setup {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if bevel_button(ui, "OPEN SETTINGS", pal, true, Some(pal.yellow), None, Vec2::new(108.0 * sc, (17.0 * sc).round()), fs - 1.1).clicked() {
                                        *act = Some(Action::AiTab(AiTab::Settings));
                                    }
                                });
                            }
                        });
                    });

                // 3 quick starter prompt chips.
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let gap = 5.0;
                    let cw = ((ui.available_width() - gap * 2.0) / 3.0).floor();
                    ui.spacing_mut().item_spacing.x = gap;
                    for (idx, _p) in AI_STARTER_PROMPTS.iter().enumerate() {
                        let short = match idx {
                            0 => "Acid 126 BPM",
                            1 => "Analyze mix",
                            _ => "Arrange & fix",
                        };
                        if bevel_button(ui, short, pal, false, Some(pal.lcyan), None, Vec2::new(cw, (18.0 * sc).round()), fs - 0.8).clicked() && !busy && !has_pending_write {
                            *act = Some(Action::AiUseStarter(idx));
                            ctx.data_mut(|d| d.insert_temp(focus_request_key, AiField::Prompt));
                        }
                    }
                });

                // Draggable horizontal splitter between chat/chips and multiline prompt box.
                let (split_r, split_resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 6.0),
                    Sense::click_and_drag(),
                );
                let sp = ui.painter();
                let sc_line = if split_resp.dragged() {
                    pal.lcyan
                } else if split_resp.hovered() {
                    pal.cyan
                } else {
                    pal.panel_line_dim
                };
                sp.rect_filled(
                    Rect::from_center_size(split_r.center(), Vec2::new(split_r.width(), 1.5)),
                    0.0,
                    sc_line,
                );
                for dx in [-14.0, 0.0, 14.0] {
                    sp.rect_filled(
                        Rect::from_center_size(
                            Pos2::new(split_r.center().x + dx, split_r.center().y),
                            Vec2::splat(2.0),
                        ),
                        0.0,
                        if split_resp.hovered() || split_resp.dragged() { pal.white } else { pal.dgray },
                    );
                }
                if split_resp.hovered() || split_resp.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
                }
                if split_resp.double_clicked() {
                    prompt_resize_reset = true;
                } else if split_resp.dragged() {
                    // Dragging UP increases prompt height.
                    prompt_resize_delta = -split_resp.drag_delta().y;
                }

                // Consume plain Enter *before* TextEdit::multiline so bare Enter sends
                // cleanly while Shift+Enter inserts a newline.
                let prompt_focused = ctx.memory(|m| m.has_focus(prompt_id));
                let mut send_on_enter = false;
                if prompt_focused && !busy && !has_pending_write {
                    let plain_enter = ctx.input(|i| {
                        i.events.iter().any(|ev| {
                            matches!(
                                ev,
                                egui::Event::Key {
                                    key: egui::Key::Enter,
                                    pressed: true,
                                    modifiers,
                                    ..
                                } if !modifiers.shift
                                    && !modifiers.ctrl
                                    && !modifiers.alt
                                    && !modifiers.command
                            )
                        })
                    });
                    if plain_enter {
                        let _ = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                        send_on_enter = true;
                    }
                }

                // Multiline prompt box (full selection, Ctrl+A/C/X/V/Z, drag-resize) + SEND / UNDO / CLR.
                ui.horizontal(|ui| {
                    let btns_w = 64.0 * sc;
                    let pw = (ui.available_width() - btns_w - 6.0).max(160.0);
                    let mut te_resp_opt: Option<egui::Response> = None;
                    egui::Frame::none()
                        .fill(pal.scope_bg)
                        .stroke(Stroke::new(
                            1.0_f32,
                            if prompt_focused { pal.lcyan } else { pal.panel_line },
                        ))
                        .inner_margin(egui::Margin::same(3.0))
                        .show(ui, |ui| {
                            ui.set_width(pw - 8.0);
                            ui.set_min_height(prompt_h - 6.0);
                            egui::ScrollArea::vertical()
                                .id_salt("lt_ai_prompt_scroll")
                                .max_height(prompt_h - 6.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let te = egui::TextEdit::multiline(&mut prompt)
                                        .id(prompt_id)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(2)
                                        .lock_focus(false)
                                        .hint_text("Type or paste (Ctrl+V) a request — Enter sends, Shift+Enter newline...")
                                        .font(font_ui(fs));
                                    te_resp_opt = Some(ui.add_enabled(!busy && !has_pending_write, te));
                                });
                        });

                    if let Some(resp) = te_resp_opt {
                        if ctx.data(|d| d.get_temp::<AiField>(focus_request_key)) == Some(AiField::Prompt) {
                            resp.request_focus();
                            ctx.data_mut(|d| d.remove_temp::<AiField>(focus_request_key));
                        }
                        if resp.gained_focus() || resp.clicked() {
                            *act = Some(Action::AiFocus(AiField::Prompt));
                        }
                        if resp.changed() {
                            app.ai_state.prompt = prompt.clone();
                            app.ai_state.cursor = app.ai_state.prompt.chars().count();
                            dirty = true;
                        }
                        // Only cycle history with ArrowUp/Down when prompt is single-line.
                        if resp.has_focus() && !busy && !has_pending_write && !prompt.contains('\n') {
                            if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                                do_history_prev = true;
                            } else if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                                do_history_next = true;
                            }
                        }
                    }

                    let send_ready = !busy && !has_pending_write && !prompt.trim().is_empty();
                    if send_on_enter && send_ready {
                        *act = Some(Action::AiSend);
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        let side_bh = ((prompt_h - 6.0) / 3.0).clamp(15.0 * sc, bh + 2.0).round();
                        if bevel_button(
                            ui,
                            if busy { "..." } else { "SEND" },
                            pal,
                            send_ready,
                            Some(if send_ready { pal.white } else { pal.dgray }),
                            if send_ready { Some(mix(pal.scope_bg, pal.green, 0.36)) } else { None },
                            Vec2::new(btns_w - 4.0, side_bh),
                            fs - 0.8,
                        )
                        .clicked()
                            && send_ready
                        {
                            *act = Some(Action::AiSend);
                        }
                        if bevel_button(
                            ui,
                            "UNDO",
                            pal,
                            false,
                            Some(if app.can_undo() { pal.yellow } else { pal.dgray }),
                            None,
                            Vec2::new(btns_w - 4.0, side_bh),
                            fs - 1.0,
                        )
                        .clicked()
                            && app.can_undo()
                        {
                            *act = Some(Action::Undo);
                        }
                        if bevel_button(
                            ui,
                            "CLR",
                            pal,
                            false,
                            Some(pal.lgray),
                            None,
                            Vec2::new(btns_w - 4.0, side_bh),
                            fs - 1.0,
                        )
                        .clicked()
                        {
                            *act = Some(Action::AiClear);
                            ctx.data_mut(|d| d.insert_temp(focus_request_key, AiField::Prompt));
                        }
                    });
                });
            } else {
                // Settings tab with stable IDs, Tab field cycling & Enter-to-save.
                egui::Frame::none()
                    .fill(pal.scope_bg)
                    .stroke(Stroke::new(1.0_f32, pal.panel_line))
                    .inner_margin(egui::Margin::same(8.0))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new("PRESETS").font(font_ui_bold(fs - 0.5)).color(pal.lblue));
                            for (i, (name, _, _)) in AI_PROVIDER_PRESETS.iter().enumerate() {
                                if bevel_button(ui, name, pal, false, Some(pal.lcyan), None, Vec2::new(96.0 * sc, bh - 2.0), fs - 0.8).clicked() {
                                    *act = Some(Action::AiPreset(i));
                                }
                            }
                        });
                        ui.add_space(8.0);
                        let req_focus = ctx.data(|d| d.get_temp::<AiField>(focus_request_key));
                        let mut save_on_enter = false;
                        for (field, id_str, lbl, val_ref, is_pw) in [
                            (AiField::BaseUrl, "lt_ai_cfg_base_url", "BASE URL", &mut base_url, false),
                            (AiField::Model, "lt_ai_cfg_model", "MODEL", &mut model, false),
                            (AiField::ApiKey, "lt_ai_cfg_api_key", "API KEY", &mut api_key, true),
                        ] {
                            ui.horizontal(|ui| {
                                ui.add_sized([88.0 * sc, bh], egui::Label::new(egui::RichText::new(lbl).font(font_ui_bold(fs - 0.5)).color(if focus_before == field { pal.yellow } else { pal.lblue })));
                                let te = egui::TextEdit::singleline(val_ref)
                                    .id(egui::Id::new(id_str))
                                    .password(is_pw)
                                    .font(font_mono(fs - 0.5));
                                let r = ui.add_sized(Vec2::new(ui.available_width() - 8.0, bh + 2.0), te);
                                if req_focus == Some(field) {
                                    r.request_focus();
                                    ctx.data_mut(|d| d.remove_temp::<AiField>(focus_request_key));
                                }
                                if r.gained_focus() || r.clicked() {
                                    *act = Some(Action::AiFocus(field));
                                }
                                if r.changed() {
                                    match field {
                                        AiField::BaseUrl => app.ai_state.config.base_url = val_ref.clone(),
                                        AiField::Model => app.ai_state.config.model = val_ref.clone(),
                                        AiField::ApiKey => app.ai_state.config.api_key = val_ref.clone(),
                                        AiField::Prompt => {}
                                    }
                                    dirty = true;
                                }
                                if (r.has_focus() || r.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                    save_on_enter = true;
                                }
                            });
                        }
                        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
                            do_cycle_field = true;
                        }
                        if save_on_enter {
                            *act = Some(Action::AiSaveConfig);
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if bevel_button(ui, "SAVE SETTINGS", pal, true, Some(pal.white), Some(mix(pal.scope_bg, pal.green, 0.36)), Vec2::new(116.0 * sc, bh + 2.0), fs - 0.5).clicked() {
                                *act = Some(Action::AiSaveConfig);
                            }
                            if bevel_button(
                                ui,
                                if scanning { "SCANNING..." } else { "SCAN LOCAL AI" },
                                pal,
                                !scanning,
                                Some(pal.lcyan),
                                None,
                                Vec2::new(128.0 * sc, bh + 2.0),
                                fs - 0.5,
                            )
                            .clicked()
                                && !scanning
                            {
                                *act = Some(Action::AiScanLocal);
                            }
                        });
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("LOCAL MODELS (Ollama :11434, llama.cpp :8080, LM Studio :1234)")
                                .font(font_ui_bold(fs - 0.8))
                                .color(pal.lblue),
                        );
                        egui::Frame::none()
                            .fill(pal.black)
                            .stroke(Stroke::new(1.0_f32, pal.panel_line_dim))
                            .inner_margin(egui::Margin::same(4.0))
                            .show(ui, |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt("lt_ai_disc")
                                    .max_height((ui.available_height() - 18.0).max(80.0 * sc))
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        if discovered.is_empty() {
                                            ui.label(
                                                egui::RichText::new(if scanning {
                                                    "Probing local servers..."
                                                } else {
                                                    "Click SCAN LOCAL AI to detect running Ollama / llama.cpp models."
                                                })
                                                .font(font_ui(fs - 0.6))
                                                .color(pal.dgray),
                                            );
                                        }
                                        for (di, dm) in discovered.iter().enumerate() {
                                            let active = model == dm.model && base_url == dm.base_url;
                                            let lbl = format!("{:<10}  {}   ({})", dm.provider, dm.model, dm.base_url);
                                            if bevel_button(
                                                ui,
                                                &lbl,
                                                pal,
                                                active,
                                                Some(if active { pal.yellow } else { pal.white }),
                                                None,
                                                Vec2::new(ui.available_width() - 4.0, bh - 2.0),
                                                fs - 0.8,
                                            )
                                            .clicked()
                                            {
                                                *act = Some(Action::AiSelectDiscovered(di));
                                            }
                                        }
                                    });
                            });
                    });
            }
            });

            // Footer with shortcut hint, char count, CLOSE, and window resize grip.
            ui.add_space(4.0);
            let footer_resp = ui.horizontal(|ui| {
                let footer_hint = if tab == AiTab::Chat {
                    format!(
                        "{} chars · Enter send · Shift+Enter newline · Ctrl+V paste",
                        app.ai_state.prompt.chars().count()
                    )
                } else {
                    "Keys stored in ai_config (0600), never in .ltstudio.".to_string()
                };
                ui.label(
                    egui::RichText::new(footer_hint)
                        .font(font_ui(fs - 1.4))
                        .color(mix(pal.lblue, pal.dgray, 0.4)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Bottom-right corner resize grip for the whole AI Assist window.
                    let (gr, g_resp) =
                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::click_and_drag());
                    let gp = ui.painter();
                    let gc = if g_resp.dragged() {
                        pal.lcyan
                    } else if g_resp.hovered() {
                        pal.yellow
                    } else {
                        pal.panel_line
                    };
                    for off in [3.0, 7.0, 11.0] {
                        gp.line_segment(
                            [
                                Pos2::new(gr.max.x - off, gr.max.y),
                                Pos2::new(gr.max.x, gr.max.y - off),
                            ],
                            Stroke::new(1.2_f32, gc),
                        );
                    }
                    if g_resp.hovered() || g_resp.dragged() {
                        ctx.set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                    }
                    if g_resp.double_clicked() {
                        resize_reset = true;
                    } else if g_resp.dragged() {
                        resize_delta = g_resp.drag_delta();
                    }
                    if bevel_button(
                        ui,
                        "CLOSE",
                        pal,
                        true,
                        Some(pal.yellow),
                        None,
                        Vec2::new(72.0 * sc, bh - 2.0),
                        fs - 0.5,
                    )
                    .clicked()
                    {
                        *act = Some(Action::AiClose);
                    }
                });
            });
            if let Some(c_bot) = chat_bottom_y {
                let below = (footer_resp.response.rect.max.y - c_bot).max(0.0);
                let measured = (below + chat_overhead).round();
                let prev = ctx.data(|d| d.get_temp::<f32>(below_chat_key));
                if prev.is_none_or(|p| (p - measured).abs() > 1.0) {
                    ctx.data_mut(|d| d.insert_temp(below_chat_key, measured));
                    ctx.request_repaint();
                }
            }
        },
    );

    if prompt_resize_reset {
        ctx.data_mut(|d| d.remove::<f32>(prompt_h_key));
        dirty = true;
    } else if prompt_resize_delta.abs() > 0.0 {
        let next = (prompt_h + prompt_resize_delta).clamp(min_prompt_h, max_prompt_h);
        ctx.data_mut(|d| d.insert_temp(prompt_h_key, next));
        dirty = true;
    }
    if resize_reset {
        ctx.data_mut(|d| d.remove::<Vec2>(modal_size_key));
        dirty = true;
    } else if resize_delta != Vec2::ZERO {
        let next = Vec2::new(
            (modal_size.x + resize_delta.x).clamp(min_modal.x, max_modal.x),
            (modal_size.y + resize_delta.y).clamp(min_modal.y, max_modal.y),
        );
        ctx.data_mut(|d| d.insert_temp(modal_size_key, next));
        dirty = true;
    }

    if do_history_prev {
        app.ai_history_prev();
        let len = app.ai_state.prompt.chars().count();
        if let Some(mut state) = egui::TextEdit::load_state(ctx, prompt_id) {
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(len),
                )));
            state.store(ctx, prompt_id);
        }
        dirty = true;
    } else if do_history_next {
        app.ai_history_next();
        let len = app.ai_state.prompt.chars().count();
        if let Some(mut state) = egui::TextEdit::load_state(ctx, prompt_id) {
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(len),
                )));
            state.store(ctx, prompt_id);
        }
        dirty = true;
    }
    if do_cycle_field {
        app.ai_cycle_field();
        ctx.data_mut(|d| d.insert_temp(focus_request_key, app.ai_state.focus));
        dirty = true;
    }
    if help {
        *act = Some(Action::OpenContextHelp);
    } else if closed {
        ctx.data_mut(|d| d.remove::<bool>(autofocus_key));
        *act = Some(Action::AiClose);
    }
    dirty
}
