use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Sense, Stroke, Vec2};

use crate::config::worlds::{create_world_backup, scan_backups};
use crate::server::ansi::LogLevel;
use crate::server::metrics::format_uptime;
use crate::server::process::ServerState;
use crate::ui::app::{ActiveTab, LogFilter, RuntimePluginState, SoulshaleApp};
use crate::ui::charts::metric_sparkline_card;
use crate::ui::icons::Icon;
use crate::ui::theme::{
    card_header, empty_state, kpi_card, panel_frame, pill_badge, solid_icon_button,
    tool_icon_button, BTN_H, RADIUS_CONTROL,
};

pub fn show(app: &mut SoulshaleApp, ui: &mut egui::Ui) {
    let p = app.palette();
    let t = app.t();
    let active = app.process.state().is_active();

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Header
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.heading(RichText::new(t.overview_title()).strong().color(p.text_primary));
                    ui.label(
                        RichText::new(t.overview_subtitle())
                            .size(12.0)
                            .color(p.text_muted),
                    );
                });
            });

            ui.add_space(12.0);

            // 1. Five Uniform KPI Cards
            let (status_val, status_sub, status_col) = match app.process.state() {
                ServerState::Running => (
                    t.status_running(),
                    format_uptime(app.metrics.uptime_secs()),
                    p.ok,
                ),
                ServerState::Attached(pid) => (
                    t.status_attached(),
                    format!("PID {pid}"),
                    p.accent,
                ),
                ServerState::Starting => (t.status_starting(), "...".into(), p.warn),
                ServerState::Stopping => (t.status_stopping(), "...".into(), p.warn),
                ServerState::Stopped => (t.status_offline(), t.ready_to_start().into(), p.text_muted),
            };

            let (tps_val, tps_sub, tps_col) = match app.metrics.latest_tps() {
                Some((s5, m1, m5)) => {
                    let col = if s5 >= 19.0 {
                        p.ok
                    } else if s5 >= 16.0 {
                        p.warn
                    } else {
                        p.err
                    };
                    (format!("{s5:.2}"), format!("1m {m1:.1} • 5m {m5:.1}"), col)
                }
                None => (
                    "—".into(),
                    if active {
                        "polling 10s".into()
                    } else {
                        t.status_offline().into()
                    },
                    p.text_muted,
                ),
            };

            let max_players = app.server_props.get_or("max-players", "20");

            ui.columns(5, |cols| {
                kpi_card(
                    &mut cols[0],
                    p,
                    Icon::Play,
                    t.kpi_status(),
                    status_val,
                    &status_sub,
                    status_col,
                );
                kpi_card(
                    &mut cols[1],
                    p,
                    Icon::Refresh,
                    t.kpi_tps(),
                    &tps_val,
                    &tps_sub,
                    tps_col,
                );
                kpi_card(
                    &mut cols[2],
                    p,
                    Icon::Sliders,
                    t.kpi_cpu(),
                    &format!("{:.1}%", app.metrics.latest_cpu()),
                    &format!("{} cores", app.metrics.cpu_cores()),
                    p.warn,
                );
                kpi_card(
                    &mut cols[3],
                    p,
                    Icon::Dashboard,
                    t.kpi_memory(),
                    &format!("{:.1} MiB", app.metrics.latest_mem_mib()),
                    &format!("{} procs", app.metrics.child_count() + usize::from(active)),
                    p.accent,
                );
                kpi_card(
                    &mut cols[4],
                    p,
                    Icon::Users,
                    t.kpi_players(),
                    &format!("{} / {max_players}", app.players.len()),
                    t.online_suffix(),
                    p.violet,
                );
            });

            ui.add_space(12.0);

            // 2. Live Sparkline Charts
            let ram_vals: Vec<f64> = app.metrics.history().iter().map(|m| m.memory_mib).collect();
            let cpu_vals: Vec<f64> = app.metrics.history().iter().map(|m| m.cpu_percent).collect();
            let tps_vals: Vec<f64> = app.metrics.tps_history().iter().map(|x| x.tps).collect();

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
                    &format!("{tps_val} TPS"),
                    &tps_sub,
                    &tps_vals,
                    Some(20.0),
                    " TPS",
                    tps_col,
                    true,
                );
            });

            ui.add_space(12.0);

            // 3. Quick Actions + Server Info (2 balanced columns)
            let mut running_n = 0usize;
            let mut failed_n = 0usize;
            let mut disabled_n = 0usize;
            for entry in &app.plugins {
                match app.runtime_plugin_state(entry) {
                    RuntimePluginState::Running => running_n += 1,
                    RuntimePluginState::Failed => failed_n += 1,
                    RuntimePluginState::DisabledOnDisk => disabled_n += 1,
                    RuntimePluginState::Idle => {}
                }
            }

            ui.columns(2, |cols| {
                panel_frame(p).show(&mut cols[0], |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.set_min_height(148.0);
                    card_header(ui, p, Icon::Play, t.quick_actions());
                    ui.add_space(10.0);

                    ui.horizontal_wrapped(|ui| {
                        if active {
                            if solid_icon_button(
                                ui,
                                true,
                                Icon::Stop,
                                t.btn_stop_server(),
                                p.err,
                                Color32::WHITE,
                                134.0,
                                BTN_H,
                            ) {
                                app.request_graceful_stop();
                            }
                            if tool_icon_button(
                                ui,
                                p,
                                true,
                                Icon::Restart,
                                t.btn_restart(),
                                118.0,
                            ) {
                                app.request_restart();
                            }
                        } else if solid_icon_button(
                            ui,
                            true,
                            Icon::Play,
                            t.btn_start_server(),
                            p.ok,
                            Color32::WHITE,
                            134.0,
                            BTN_H,
                        ) {
                            app.start_server();
                        }

                        if tool_icon_button(ui, p, active, Icon::Save, t.qa_save_all(), 118.0) {
                            app.send_console_command("save-all");
                        }

                        let root_world = app.server_props.get_or("level-name", "world");
                        if tool_icon_button(
                            ui,
                            p,
                            true,
                            Icon::Archive,
                            t.qa_backup_world(),
                            130.0,
                        ) {
                            match create_world_backup(&app.working_dir, &root_world) {
                                Ok(path) => {
                                    app.backups = scan_backups(&app.working_dir);
                                    app.notify(
                                        format!(
                                            "Backup: {}",
                                            path.file_name()
                                                .map(|s| s.to_string_lossy().to_string())
                                                .unwrap_or_default()
                                        ),
                                        false,
                                    );
                                }
                                Err(e) => app.notify(e, true),
                            }
                        }

                        if tool_icon_button(ui, p, true, Icon::Folder, t.qa_open_server(), 126.0) {
                            open_path(&app.working_dir);
                        }
                        if tool_icon_button(ui, p, true, Icon::Plug, t.qa_open_plugins(), 130.0) {
                            open_path(&app.working_dir.join("plugins"));
                        }
                        if tool_icon_button(
                            ui,
                            p,
                            active,
                            Icon::ExternalLink,
                            t.qa_perm_editor(),
                            132.0,
                        ) {
                            app.open_perm_editor();
                        }
                    });
                });

                panel_frame(p).show(&mut cols[1], |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.set_min_height(148.0);
                    card_header(ui, p, Icon::Globe, t.server_info());
                    ui.add_space(10.0);

                    let bin_name = app
                        .server_bin
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| app.server_bin.display().to_string());
                    let jdk_summary = app
                        .effective_jdk_summary()
                        .unwrap_or_else(|| t.no_jdk().into());
                    let plugins_text = if active {
                        format!(
                            "{} total  •  {} running  •  {} err  •  {} off",
                            app.plugins.len(),
                            running_n,
                            failed_n,
                            disabled_n
                        )
                    } else {
                        format!("{} total  •  {} off", app.plugins.len(), disabled_n)
                    };

                    egui::Grid::new("overview_info_grid")
                        .num_columns(2)
                        .spacing([18.0, 6.0])
                        .show(ui, |ui| {
                            info_row(ui, p, t.info_binary(), &bin_name);
                            info_row(ui, p, t.info_port(), &format!(":{}", app.server_port_display()));
                            info_row(ui, p, t.info_profile(), &app.soulshale_toml.profile);
                            info_row(ui, p, t.info_runtime(), &jdk_summary);
                            info_row(ui, p, t.info_plugins(), &plugins_text);
                            info_row(
                                ui,
                                p,
                                t.info_worlds(),
                                &format!("{} ({} backups)", app.worlds.len(), app.backups.len()),
                            );
                        });
                });
            });

            ui.add_space(12.0);

            // 4. Recent Warnings & Errors Feed
            panel_frame(p).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    card_header(ui, p, Icon::Warning, t.recent_alerts());
                    if !app.recent_alerts.is_empty() {
                        pill_badge(
                            ui,
                            p.warn_bg,
                            p.warn,
                            p.warn,
                            &app.recent_alerts.len().to_string(),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if tool_icon_button(
                            ui,
                            p,
                            true,
                            Icon::Terminal,
                            t.view_in_console(),
                            140.0,
                        ) {
                            app.log_filter = if app
                                .recent_alerts
                                .iter()
                                .any(|l| l.level == LogLevel::Error)
                            {
                                LogFilter::Error
                            } else {
                                LogFilter::Warn
                            };
                            app.request_tab_switch(ActiveTab::Console);
                        }
                    });
                });

                ui.add_space(8.0);
                if app.recent_alerts.is_empty() {
                    empty_state(ui, p, Icon::Check, t.no_alerts());
                } else {
                    let mut jump_to: Option<LogFilter> = None;
                    for line in app.recent_alerts.iter().rev() {
                        let (bg, fg, tag) = if line.level == LogLevel::Error {
                            (p.err_bg, p.err, "ERROR")
                        } else {
                            (p.warn_bg, p.warn, "WARN")
                        };
                        let resp = Frame::NONE
                            .fill(bg)
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 80)))
                            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(tag)
                                            .monospace()
                                            .size(10.5)
                                            .strong()
                                            .color(fg),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&line.plain)
                                                .monospace()
                                                .size(11.5)
                                                .color(p.text_primary),
                                        )
                                        .truncate(),
                                    );
                                });
                            })
                            .response
                            .interact(Sense::click());
                        if resp.clicked() {
                            jump_to = Some(if line.level == LogLevel::Error {
                                LogFilter::Error
                            } else {
                                LogFilter::Warn
                            });
                        }
                        let _ = Vec2::ZERO;
                    }
                    if let Some(filter) = jump_to {
                        app.log_filter = filter;
                        app.request_tab_switch(ActiveTab::Console);
                    }
                }
            });
        });
}

fn info_row(ui: &mut egui::Ui, p: crate::ui::theme::Palette, label: &str, value: &str) {
    ui.label(RichText::new(label).size(12.0).color(p.text_muted));
    ui.add(
        egui::Label::new(
            RichText::new(value)
                .monospace()
                .size(12.0)
                .color(p.text_primary),
        )
        .truncate(),
    );
    ui.end_row();
}

fn open_path(path: &std::path::Path) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(path).spawn();

    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}
