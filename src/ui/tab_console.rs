use egui::text::LayoutJob;
use egui::{
    Color32, CornerRadius, FontId, Frame, Key, Margin, RichText, ScrollArea, Stroke, TextFormat,
    Vec2,
};

use crate::config::plugins::PluginKind;
use crate::server::ansi::LogLevel;
use crate::ui::app::{matches_log_filter, normalize_plugin_key, LogFilter, SoulshaleApp};
use crate::ui::charts::metric_sparkline_card;
use crate::ui::icons::Icon;
use crate::ui::theme::{
    seg_button, solid_icon_button, toast_banner, tool_icon_button, BTN_H, RADIUS_CONTROL,
};

const QUICK_COMMANDS: &[&str] = &["list", "tps", "plugins", "save-all"];

/// Soulshale native + common Minecraft server commands for Tab autocomplete.
pub const BASE_COMMANDS: &[(&str, &str)] = &[
    ("help", "Show server commands"),
    ("list", "List online players"),
    ("tps", "Measure server tick rate"),
    ("plugins", "List loaded plugins"),
    ("version", "Show Soulshale / OpenBukkit version"),
    ("save-all", "Save all loaded worlds"),
    ("stop", "Gracefully stop the server"),
    ("op ", "Grant operator to player"),
    ("deop ", "Revoke operator from player"),
    ("gamemode ", "Change player gamemode"),
    ("kick ", "Kick a player"),
    ("ban ", "Ban a player"),
    ("pardon ", "Unban a player"),
    ("tp ", "Teleport a player"),
    ("tell ", "Send private message to player"),
    ("say ", "Broadcast server message"),
    ("time set ", "Set world time (day/night/noon)"),
    ("weather ", "Set weather (clear/rain/thunder)"),
    ("difficulty ", "Set world difficulty"),
    ("whitelist ", "Manage server whitelist"),
    ("soulshale pregen ", "Soulshale native world pre-generator"),
    ("soulshale plugins reload ", "Hot-reload a Java plugin"),
    ("soulshale plugins reload", "Hot-reload ALL Java plugins"),
    ("soulshale plugins enable ", "Hot-enable a Java plugin"),
    ("soulshale plugins disable ", "Hot-disable a Java plugin"),
    ("soulshale plugins load ", "Hot-load a new JAR file"),
    ("as ", "AdminSuite commands"),
    ("wm ", "WorldMgr commands"),
    ("pc ", "PermCore commands"),
    ("ba ", "BlockAudit commands"),
    ("mp ", "MotdPing commands"),
    ("ph ", "PlaceholderHub commands"),
    ("mcmmostats ", "McMmoStats commands"),
    ("chunky ", "ChunkForge pregen commands"),
];

pub fn show(app: &mut SoulshaleApp, ui: &mut egui::Ui) {
    let p = app.palette();
    let t = app.t();

    // Optional compact sparklines strip (main charts live on Overview tab)
    if app.console_show_charts {
        let ram_vals: Vec<f64> = app.metrics.history().iter().map(|m| m.memory_mib).collect();
        let cpu_vals: Vec<f64> = app.metrics.history().iter().map(|m| m.cpu_percent).collect();
        let tps_vals: Vec<f64> = app.metrics.tps_history().iter().map(|x| x.tps).collect();

        let (tps_head, tps_sub, tps_col) = match app.metrics.latest_tps() {
            Some((s5, m1, m5)) => {
                let col = if s5 >= 19.0 {
                    p.ok
                } else if s5 >= 16.0 {
                    p.warn
                } else {
                    p.err
                };
                (format!("{s5:.2} TPS"), format!("1m {m1:.1} • 5m {m5:.1}"), col)
            }
            None => (
                "— TPS".into(),
                if app.process.state().is_active() {
                    "Auto 10s".into()
                } else {
                    t.status_offline().into()
                },
                p.text_muted,
            ),
        };

        ui.columns(3, |cols| {
            metric_sparkline_card(
                &mut cols[0],
                p,
                t.kpi_memory(),
                &format!("{:.1} MiB", app.metrics.latest_mem_mib()),
                &format!("{} child", app.metrics.child_count()),
                &ram_vals,
                None,
                " MiB",
                p.accent,
                true,
            );
            metric_sparkline_card(
                &mut cols[1],
                p,
                t.kpi_cpu(),
                &format!("{:.1}%", app.metrics.latest_cpu()),
                &format!("{} cores", app.metrics.cpu_cores()),
                &cpu_vals,
                Some(100.0),
                "%",
                p.warn,
                true,
            );
            metric_sparkline_card(
                &mut cols[2],
                p,
                t.kpi_tps(),
                &tps_head,
                &tps_sub,
                &tps_vals,
                Some(20.0),
                " TPS",
                tps_col,
                true,
            );
        });
        ui.add_space(10.0);
    }

    // External attach notice
    if app.process.state().is_external() {
        let rcon = app.rcon_settings();
        let notice = if rcon.enabled && !rcon.password.is_empty() {
            format!(
                "Attached to external server ({}) — tailing logs/latest.log, commands via RCON :{}.",
                app.process.state().label(),
                rcon.port
            )
        } else {
            format!(
                "Attached to external server ({}) — tailing logs/latest.log. Enable RCON in Configuration to send commands.",
                app.process.state().label()
            )
        };
        toast_banner(ui, Icon::ExternalLink, p.accent_bg, p.accent, &notice);
        ui.add_space(8.0);
    }

    // Clean Flat Console Toolbar
    ui.horizontal_wrapped(|ui| {
        if seg_button(ui, p, app.log_filter == LogFilter::All, t.filter_all(), 64.0) {
            app.log_filter = LogFilter::All;
        }
        if seg_button(ui, p, app.log_filter == LogFilter::Info, t.filter_info(), 72.0) {
            app.log_filter = LogFilter::Info;
        }
        if seg_button(ui, p, app.log_filter == LogFilter::Warn, t.filter_warn(), 76.0) {
            app.log_filter = LogFilter::Warn;
        }
        if seg_button(ui, p, app.log_filter == LogFilter::Error, t.filter_error(), 62.0) {
            app.log_filter = LogFilter::Error;
        }

        ui.add_space(4.0);
        ui.add(
            egui::TextEdit::singleline(&mut app.log_search)
                .desired_width(200.0)
                .min_size(egui::vec2(200.0, BTN_H))
                .hint_text(t.search_logs_hint()),
        );

        ui.checkbox(&mut app.auto_scroll, t.auto_scroll());
        ui.checkbox(&mut app.console_show_charts, t.show_graphs());

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if tool_icon_button(ui, p, true, Icon::Trash, t.btn_clear(), 74.0) {
                app.logs.clear();
                app.recent_alerts.clear();
            }
            if tool_icon_button(ui, p, true, Icon::Download, t.btn_export(), 80.0) {
                if let Some(save_path) = rfd::FileDialog::new()
                    .set_file_name("soulshale-console.log")
                    .save_file()
                {
                    let text: String = app
                        .logs
                        .iter()
                        .map(|l| l.plain.as_str())
                        .collect::<Vec<_>>()
                        .join("\n");
                    match std::fs::write(&save_path, text) {
                        Ok(()) => app.notify(format!("Exported to {}", save_path.display()), false),
                        Err(e) => app.notify(format!("Export failed: {e}"), true),
                    }
                }
            }
            if tool_icon_button(ui, p, true, Icon::Copy, t.btn_copy(), 76.0) {
                let text: String = app
                    .logs
                    .iter()
                    .map(|l| l.plain.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                ui.ctx().copy_text(text);
                app.notify("Console log copied to clipboard.", false);
            }
        });
    });

    ui.add_space(8.0);

    // Full-Bleed Crisp Colored Console Output
    let available = ui.available_height().max(120.0);
    let search_lower = app.log_search.trim().to_ascii_lowercase();

    Frame::NONE
        .fill(p.console_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .max_height((available - 20.0).max(100.0))
                .auto_shrink([false, false])
                .stick_to_bottom(app.auto_scroll)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    for line in &app.logs {
                        if !matches_log_filter(app.log_filter, line.level) {
                            continue;
                        }
                        if !search_lower.is_empty()
                            && !line.plain.to_ascii_lowercase().contains(&search_lower)
                        {
                            continue;
                        }

                        if is_plugin_list_line(&line.plain) && !app.running_plugins.is_empty() {
                            let job = build_colored_plugin_list_job(app, &line.plain, p);
                            ui.label(job);
                            continue;
                        }

                        let default_color = match line.level {
                            LogLevel::Error => p.err,
                            LogLevel::Warn => p.warn,
                            LogLevel::Debug => p.text_muted,
                            LogLevel::System => p.accent,
                            LogLevel::Info => p.text_primary,
                        };

                        let highlight_bg = if p.dark {
                            Color32::from_rgba_unmultiplied(245, 180, 35, 90)
                        } else {
                            Color32::from_rgba_unmultiplied(253, 224, 71, 180)
                        };

                        let mut job = LayoutJob::default();
                        for span in &line.spans {
                            let color = match span.color {
                                Some(c) if !p.dark && is_too_light_for_light_mode(c) => {
                                    darken_for_light_mode(c)
                                }
                                Some(c) => c,
                                None => default_color,
                            };
                            append_with_highlight(
                                &mut job,
                                &span.text,
                                &search_lower,
                                color,
                                highlight_bg,
                            );
                        }
                        ui.label(job);
                    }
                });
        });
}

fn append_with_highlight(
    job: &mut LayoutJob,
    text: &str,
    needle_lower: &str,
    color: Color32,
    highlight_bg: Color32,
) {
    let fmt = |bg: Color32| TextFormat {
        font_id: FontId::monospace(12.2),
        color,
        background: bg,
        ..Default::default()
    };
    if needle_lower.is_empty() {
        job.append(text, 0.0, fmt(Color32::TRANSPARENT));
        return;
    }
    let hay_lower = text.to_ascii_lowercase();
    let mut cursor = 0usize;
    let nlen = needle_lower.len();
    while let Some(rel) = hay_lower[cursor..].find(needle_lower) {
        let start = cursor + rel;
        let end = start + nlen;
        if start > cursor && text.is_char_boundary(start) {
            job.append(&text[cursor..start], 0.0, fmt(Color32::TRANSPARENT));
        }
        if text.is_char_boundary(start) && text.is_char_boundary(end) {
            job.append(&text[start..end], 0.0, fmt(highlight_bg));
            cursor = end;
        } else {
            break;
        }
    }
    if cursor < text.len() {
        job.append(&text[cursor..], 0.0, fmt(Color32::TRANSPARENT));
    }
}

/// Pinned bottom Console Command Bar with Quick buttons + live interactive TAB command suggestions.
pub fn show_command_bar(app: &mut SoulshaleApp, ui: &mut egui::Ui) {
    let p = app.palette();
    let t = app.t();
    let mut pending_cmd: Option<String> = None;

    let suggestions = compute_suggestions(app, &app.command_input);
    if !suggestions.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(t.tab_suggestions())
                    .size(11.0)
                    .strong()
                    .color(p.text_muted),
            );
            for (idx, (completion, hint)) in suggestions.iter().take(6).enumerate() {
                let is_first = idx == 0;
                let (bg, fg, border) = if is_first {
                    (p.accent_bg, p.accent, Stroke::new(1.0_f32, p.accent))
                } else {
                    (p.control, p.text_primary, Stroke::new(1.0_f32, p.border))
                };
                let btn = egui::Button::new(
                    RichText::new(completion).monospace().size(11.5).color(fg),
                )
                .fill(bg)
                .stroke(border)
                .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                .min_size(Vec2::new(0.0, 22.0));

                let resp = ui.add(btn);
                if !hint.is_empty() {
                    resp.clone().on_hover_text(hint);
                }
                if resp.clicked() {
                    app.command_input = completion.clone();
                }
            }
        });
        ui.add_space(4.0);
    }

    ui.horizontal(|ui| {
        ui.label(RichText::new(t.quick_label()).size(11.5).color(p.text_muted));
        for &qc in QUICK_COMMANDS {
            if seg_button(ui, p, false, qc, 74.0) {
                pending_cmd = Some(qc.to_string());
            }
        }
    });

    ui.add_space(6.0);

    ui.horizontal(|ui| {
        let input_id = egui::Id::new("console_cmd_input");
        let tab_pressed = ui.memory(|m| m.has_focus(input_id))
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Tab));

        if tab_pressed {
            if let Some((best, _)) = suggestions.first() {
                app.command_input = best.clone();
            }
        }

        let input_resp = ui.add(
            egui::TextEdit::singleline(&mut app.command_input)
                .id(input_id)
                .desired_width((ui.available_width() - 96.0).max(160.0))
                .min_size(egui::vec2(160.0, BTN_H))
                .font(FontId::monospace(12.2))
                .lock_focus(true)
                .hint_text(t.cmd_hint()),
        );

        if input_resp.has_focus() {
            if ui.input(|i| i.key_pressed(Key::ArrowUp)) && !app.command_history.is_empty() {
                let next = match app.history_cursor {
                    None => app.command_history.len() - 1,
                    Some(0) => 0,
                    Some(c) => c - 1,
                };
                app.history_cursor = Some(next);
                app.command_input = app.command_history[next].clone();
            } else if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                if let Some(c) = app.history_cursor {
                    if c + 1 < app.command_history.len() {
                        app.history_cursor = Some(c + 1);
                        app.command_input = app.command_history[c + 1].clone();
                    } else {
                        app.history_cursor = None;
                        app.command_input.clear();
                    }
                }
            }
        }

        let enter_pressed = input_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let send_clicked = solid_icon_button(
            ui,
            true,
            Icon::Play,
            t.btn_send(),
            p.accent,
            Color32::WHITE,
            88.0,
            BTN_H,
        );

        if enter_pressed || send_clicked {
            let cmd = std::mem::take(&mut app.command_input);
            if !cmd.trim().is_empty() {
                pending_cmd = Some(cmd);
            }
            if enter_pressed {
                input_resp.request_focus();
            }
        }
    });

    if let Some(cmd) = pending_cmd {
        app.send_console_command(&cmd);
    }
}

/// Build context-aware command & argument completions (Soulshale native + plugins + players).
pub fn compute_suggestions(app: &SoulshaleApp, raw_input: &str) -> Vec<(String, String)> {
    let trimmed = raw_input.trim_start().trim_start_matches('/');
    if trimmed.is_empty() {
        return Vec::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    let mut out: Vec<(String, String)> = Vec::new();

    for prefix in [
        "soulshale plugins reload ",
        "soulshale plugins enable ",
        "soulshale plugins disable ",
    ] {
        if let Some(arg) = lower.strip_prefix(prefix) {
            for pl in &app.plugins {
                if pl.kind == PluginKind::Java && pl.name.to_ascii_lowercase().starts_with(arg) {
                    out.push((
                        format!("{prefix}{}", pl.name),
                        pl.version.clone().unwrap_or_else(|| pl.file_name.clone()),
                    ));
                }
            }
            return out;
        }
    }

    if let Some(arg) = lower.strip_prefix("soulshale plugins load ") {
        for pl in &app.plugins {
            if pl.kind == PluginKind::Java && pl.file_name.to_ascii_lowercase().starts_with(arg) {
                out.push((
                    format!("soulshale plugins load {}", pl.file_name),
                    pl.name.clone(),
                ));
            }
        }
        return out;
    }

    if let Some(arg) = lower.strip_prefix("gamemode ") {
        for mode in ["survival", "creative", "adventure", "spectator"] {
            if mode.starts_with(arg) {
                out.push((format!("gamemode {mode} "), format!("Set {mode} mode")));
            }
        }
        if !out.is_empty() {
            return out;
        }
    }

    for prefix in ["op ", "deop ", "kick ", "ban ", "tp ", "tell "] {
        if let Some(arg) = lower.strip_prefix(prefix) {
            for name in app.players.keys() {
                if name.to_ascii_lowercase().starts_with(arg) {
                    out.push((format!("{prefix}{name}"), "Online player".into()));
                }
            }
            return out;
        }
    }

    if let Some(arg) = lower.strip_prefix("wm ") {
        for sub in ["list", "info ", "create ", "unload ", "reload", "tp "] {
            if sub.starts_with(arg) {
                out.push((format!("wm {sub}"), "WorldMgr".into()));
            }
        }
        return out;
    }

    for &(cmd, desc) in BASE_COMMANDS {
        if cmd.starts_with(&lower) && cmd != lower {
            out.push((cmd.to_string(), desc.to_string()));
        }
    }
    out
}

fn is_plugin_list_line(plain: &str) -> bool {
    plain.contains("System chat:  - ") || plain.contains("System chat:    ")
}

fn build_colored_plugin_list_job(
    app: &SoulshaleApp,
    plain: &str,
    p: crate::ui::theme::Palette,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let split_at = plain
        .find("System chat:  - ")
        .map(|i| i + "System chat:  - ".len())
        .or_else(|| plain.find("System chat:    ").map(|i| i + "System chat:    ".len()))
        .unwrap_or(0);

    job.append(
        &plain[..split_at],
        0.0,
        TextFormat {
            font_id: FontId::monospace(12.2),
            color: p.text_muted,
            ..Default::default()
        },
    );

    let list_part = &plain[split_at..];
    for (idx, item) in list_part.split(',').enumerate() {
        if idx > 0 {
            job.append(
                ",",
                0.0,
                TextFormat {
                    font_id: FontId::monospace(12.2),
                    color: p.text_muted,
                    ..Default::default()
                },
            );
        }
        let exact = item.trim().to_ascii_lowercase();
        let key = normalize_plugin_key(item);
        let col = if app.failed_plugins.contains(&exact) || app.failed_plugins.contains(&key) {
            p.err
        } else if app.running_plugins.contains(&exact)
            || app.running_plugins.contains(&key)
            || key == "open"
            || key == "hello"
            || key == "packets"
            || key == "webassembly"
        {
            p.ok
        } else {
            p.text_primary
        };
        job.append(
            item,
            0.0,
            TextFormat {
                font_id: FontId::monospace(12.2),
                color: col,
                ..Default::default()
            },
        );
    }
    job
}

fn is_too_light_for_light_mode(c: Color32) -> bool {
    let lum = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    lum > 180.0
}

fn darken_for_light_mode(c: Color32) -> Color32 {
    Color32::from_rgb(
        ((c.r() as f32) * 0.62) as u8,
        ((c.g() as f32) * 0.62) as u8,
        ((c.b() as f32) * 0.62) as u8,
    )
}
