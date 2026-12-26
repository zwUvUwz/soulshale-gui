use std::path::Path;
use std::process::Command;

use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Sense, Stroke, Vec2};

use crate::config::plugins::{format_size, scan_plugins, toggle_plugin, PluginKind};
use crate::server::ansi::LogLevel;
use crate::ui::app::{ActiveTab, ConfigSubTab, RuntimePluginState, SoulshaleApp};
use crate::ui::icons::Icon;
use crate::ui::theme::{
    card_header, empty_state, panel_frame, pill_badge, seg_button, solid_icon_button,
    toast_banner, tool_icon_button, BTN_H, RADIUS_CONTROL,
};

enum PluginRowAction {
    HotReload(String),
    HotEnable(String),
    HotDisable(String),
    HotLoadJar(String),
    DiskToggle(usize),
}

pub fn show(app: &mut SoulshaleApp, ui: &mut egui::Ui) {
    let p = app.palette();
    let t = app.t();
    let server_active = app.process.state().is_active();

    let java_count = app.plugins.iter().filter(|x| x.kind == PluginKind::Java).count();
    let rust_count = app
        .plugins
        .iter()
        .filter(|x| x.kind == PluginKind::RustNative)
        .count();
    let wasm_count = app.plugins.iter().filter(|x| x.kind == PluginKind::Wasm).count();

    let states: Vec<RuntimePluginState> = app
        .plugins
        .iter()
        .map(|entry| app.runtime_plugin_state(entry))
        .collect();

    let running_count = states
        .iter()
        .filter(|&&s| s == RuntimePluginState::Running)
        .count();
    let failed_count = states
        .iter()
        .filter(|&&s| s == RuntimePluginState::Failed)
        .count();
    let disabled_count = states
        .iter()
        .filter(|&&s| s == RuntimePluginState::DisabledOnDisk)
        .count();

    // Header + global actions
    ui.horizontal_wrapped(|ui| {
        ui.heading(RichText::new(t.plugins_title()).strong().color(p.text_primary));
        if server_active {
            pill_badge(ui, p.ok_bg, p.ok, p.ok, &format!("{running_count} on"));
            if failed_count > 0 {
                pill_badge(ui, p.err_bg, p.err, p.err, &format!("{failed_count} err"));
            }
            pill_badge(ui, p.control, p.text_muted, p.border, &format!("{disabled_count} off"));
        } else {
            pill_badge(
                ui,
                p.control,
                p.text_secondary,
                p.border,
                &app.plugins.len().to_string(),
            );
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if tool_icon_button(ui, p, true, Icon::Folder, t.btn_open_folder(), 114.0) {
                open_in_file_manager(&app.working_dir.join("plugins"));
            }
            if solid_icon_button(
                ui,
                server_active,
                Icon::ExternalLink,
                t.plugins_perm_editor(),
                p.ok,
                Color32::WHITE,
                132.0,
                BTN_H,
            ) {
                app.open_perm_editor();
            }
            if tool_icon_button(ui, p, true, Icon::Refresh, t.plugins_rescan(), 86.0) {
                app.plugins = scan_plugins(&app.working_dir.join("plugins"));
                app.notify(format!("Scanned {} plugins", app.plugins.len()), false);
            }
            if tool_icon_button(ui, p, server_active, Icon::Upload, t.plugins_load_new(), 106.0) {
                app.hot_load_jars(None);
            }
            if tool_icon_button(
                ui,
                p,
                server_active,
                Icon::Restart,
                t.plugins_reload_all(),
                108.0,
            ) {
                app.hot_reload_all_java();
            }
            if solid_icon_button(
                ui,
                true,
                Icon::Upload,
                if server_active {
                    t.plugins_install_load()
                } else {
                    t.plugins_install()
                },
                p.accent,
                Color32::WHITE,
                132.0,
                BTN_H,
            ) {
                if let Some(file) = rfd::FileDialog::new()
                    .add_filter("Plugins", &["jar", "wasm", "dll", "so", "dylib"])
                    .pick_file()
                {
                    if let Err(e) = app.install_plugin_file(&file) {
                        app.notify(e, true);
                    }
                }
            }
        });
    });

    ui.add_space(8.0);

    // Open Bukkit Layer Runtime Strip (quiet standby strip when 0 Java plugins are present)
    let jdk_major = app.effective_jdk_major();
    let jdk_summary = app
        .effective_jdk_summary()
        .unwrap_or_else(|| "None detected".into());
    let downloading = app.jdk_download_rx.is_some();
    let (banner_bg, banner_fg, banner_border, banner_text) = if java_count == 0 && !downloading {
        (
            p.control,
            p.text_muted,
            p.border,
            "Open Bukkit Layer: Standby (0 Java plugins — JVM not started)".to_string(),
        )
    } else if jdk_major >= 25 {
        (
            p.ok_bg,
            p.ok,
            p.ok,
            format!("Open Bukkit Runtime: {jdk_summary}  •  Hot-Reload ready"),
        )
    } else {
        (
            p.warn_bg,
            p.warn,
            p.warn,
            format!("Open Bukkit requires Java 25+ (current: {jdk_summary})."),
        )
    };

    Frame::NONE
        .fill(banner_bg)
        .stroke(Stroke::new(1.0_f32, banner_border))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(banner_text).size(12.0).color(banner_fg));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if tool_icon_button(ui, p, true, Icon::Sliders, "JDK Settings", 112.0) {
                        app.config_sub_tab = ConfigSubTab::LaunchRuntime;
                        app.request_tab_switch(ActiveTab::Config);
                    }
                    if (java_count > 0 || downloading)
                        && solid_icon_button(
                            ui,
                            !downloading,
                            Icon::Download,
                            if downloading {
                                "Downloading..."
                            } else {
                                "Temurin 25"
                            },
                            p.ok,
                            Color32::WHITE,
                            116.0,
                            BTN_H,
                        )
                    {
                        app.trigger_temurin_download();
                    }
                });
            });
            if let Some(status) = &app.jdk_download_status {
                ui.add_space(4.0);
                ui.label(RichText::new(status).size(11.5).color(p.accent));
                if let Some((done, total)) = app.jdk_download_progress {
                    if total > 0 {
                        let frac = (done as f32 / total as f32).clamp(0.0, 1.0);
                        ui.add(egui::ProgressBar::new(frac).text(format!(
                            "{:.1} / {:.1} MiB ({:.0}%)",
                            done as f64 / 1_048_576.0,
                            total as f64 / 1_048_576.0,
                            frac * 100.0
                        )));
                    }
                }
            }
        });

    ui.add_space(8.0);

    // Filter chips + Search + drag-drop hint
    ui.horizontal_wrapped(|ui| {
        if seg_button(
            ui,
            p,
            app.plugin_kind_filter.is_none() && !app.plugin_errors_only,
            &format!("{} ({})", t.filter_all(), app.plugins.len()),
            84.0,
        ) {
            app.plugin_kind_filter = None;
            app.plugin_errors_only = false;
        }
        if seg_button(
            ui,
            p,
            app.plugin_kind_filter == Some(PluginKind::Java) && !app.plugin_errors_only,
            &format!("Java ({java_count})"),
            78.0,
        ) {
            app.plugin_kind_filter = Some(PluginKind::Java);
            app.plugin_errors_only = false;
        }
        if seg_button(
            ui,
            p,
            app.plugin_kind_filter == Some(PluginKind::RustNative) && !app.plugin_errors_only,
            &format!("Rust ({rust_count})"),
            78.0,
        ) {
            app.plugin_kind_filter = Some(PluginKind::RustNative);
            app.plugin_errors_only = false;
        }
        if seg_button(
            ui,
            p,
            app.plugin_kind_filter == Some(PluginKind::Wasm) && !app.plugin_errors_only,
            &format!("WASM ({wasm_count})"),
            84.0,
        ) {
            app.plugin_kind_filter = Some(PluginKind::Wasm);
            app.plugin_errors_only = false;
        }
        if seg_button(
            ui,
            p,
            app.plugin_errors_only,
            &format!("{} ({failed_count})", t.plugins_filter_errors()),
            82.0,
        ) {
            app.plugin_errors_only = !app.plugin_errors_only;
            if app.plugin_errors_only {
                app.plugin_kind_filter = None;
            }
        }

        ui.add_space(6.0);
        ui.add(
            egui::TextEdit::singleline(&mut app.plugin_search)
                .desired_width(210.0)
                .min_size(egui::vec2(210.0, BTN_H))
                .hint_text(t.plugins_search_hint()),
        );
    });

    if app.plugin_restart_notice {
        ui.add_space(6.0);
        toast_banner(ui, Icon::Warning, p.warn_bg, p.warn, t.plugins_offline_notice());
    }

    ui.add_space(8.0);

    let search = app.plugin_search.to_ascii_lowercase();
    let filter = app.plugin_kind_filter;
    let errors_only = app.plugin_errors_only;
    let mut action: Option<PluginRowAction> = None;
    let avail_h = ui.available_height().max(240.0);

    // Master-Detail 2-column layout (compact table left + rich inspector right)
    ui.columns(2, |cols| {
        // LEFT: Filtered plugin list
        panel_frame(p).show(&mut cols[0], |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(t.plugins_drop_hint())
                    .size(11.0)
                    .color(p.text_muted),
            );
            ui.add_space(6.0);

            ScrollArea::vertical()
                .id_salt("plugins_list_scroll")
                .max_height((avail_h - 52.0).max(160.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut shown = 0usize;
                    for (idx, plugin) in app.plugins.iter().enumerate() {
                        let st = states[idx];
                        if errors_only && st != RuntimePluginState::Failed {
                            continue;
                        }
                        if let Some(k) = filter {
                            if plugin.kind != k {
                                continue;
                            }
                        }
                        if !search.is_empty()
                            && !plugin.name.to_ascii_lowercase().contains(&search)
                            && !plugin.file_name.to_ascii_lowercase().contains(&search)
                        {
                            continue;
                        }
                        shown += 1;

                        let selected = app.selected_plugin == Some(idx);
                        let kind_color = match plugin.kind {
                            PluginKind::Java => p.warn,
                            PluginKind::RustNative => p.accent,
                            PluginKind::Wasm => p.violet,
                        };
                        let (dot_col, name_col) = match st {
                            RuntimePluginState::Running => (p.ok, p.text_primary),
                            RuntimePluginState::Failed => (p.err, p.err),
                            RuntimePluginState::DisabledOnDisk => (p.text_muted, p.text_muted),
                            RuntimePluginState::Idle => (p.text_secondary, p.text_primary),
                        };

                        let bg = if selected {
                            p.accent_bg
                        } else if shown.is_multiple_of(2) {
                            p.surface_elevated
                        } else {
                            Color32::TRANSPARENT
                        };
                        let border = if selected {
                            Stroke::new(1.0_f32, p.accent)
                        } else {
                            Stroke::NONE
                        };

                        let resp = Frame::NONE
                            .fill(bg)
                            .stroke(border)
                            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (r, _) =
                                        ui.allocate_exact_size(Vec2::new(7.0, 7.0), Sense::hover());
                                    ui.painter().circle_filled(r.center(), 3.5, dot_col);
                                    ui.label(
                                        RichText::new(plugin.kind.label())
                                            .size(10.5)
                                            .strong()
                                            .color(kind_color),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&plugin.name).size(12.5).color(name_col),
                                        )
                                        .truncate(),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(format_size(plugin.size_bytes))
                                                    .monospace()
                                                    .size(11.0)
                                                    .color(p.text_muted),
                                            );
                                        },
                                    );
                                });
                            })
                            .response
                            .interact(Sense::click());

                        if resp.clicked() {
                            app.selected_plugin = Some(idx);
                        }
                    }

                    if shown == 0 {
                        empty_state(ui, p, Icon::Search, "No plugins match the current filter.");
                    }
                });
        });

        // RIGHT: Detail Inspector + Filtered Plugin Logs
        panel_frame(p).show(&mut cols[1], |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height((avail_h - 14.0).max(180.0));

            let Some(sel_idx) = app.selected_plugin.filter(|&i| i < app.plugins.len()) else {
                empty_state(ui, p, Icon::Plug, t.plugins_detail_empty());
                return;
            };

            let plugin = app.plugins[sel_idx].clone();
            let st = states[sel_idx];
            let (status_txt, status_col, status_bg) = match st {
                RuntimePluginState::Running => ("Running", p.ok, p.ok_bg),
                RuntimePluginState::Failed => ("Stopped / Error", p.err, p.err_bg),
                RuntimePluginState::DisabledOnDisk => ("Disabled", p.text_muted, p.control),
                RuntimePluginState::Idle => ("Ready", p.text_secondary, p.control),
            };
            let kind_col = match plugin.kind {
                PluginKind::Java => p.warn,
                PluginKind::RustNative => p.accent,
                PluginKind::Wasm => p.violet,
            };

            ui.horizontal(|ui| {
                ui.heading(RichText::new(&plugin.name).strong().color(p.text_primary));
                pill_badge(ui, p.control, kind_col, kind_col, plugin.kind.label());
                pill_badge(ui, status_bg, status_col, status_col, status_txt);
            });
            ui.add_space(6.0);

            egui::Grid::new("plugin_detail_grid")
                .num_columns(2)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Version").size(12.0).color(p.text_muted));
                    ui.label(
                        RichText::new(plugin.version.as_deref().unwrap_or("—"))
                            .monospace()
                            .size(12.0)
                            .color(p.text_primary),
                    );
                    ui.end_row();
                    ui.label(RichText::new("File").size(12.0).color(p.text_muted));
                    ui.label(
                        RichText::new(&plugin.file_name)
                            .monospace()
                            .size(11.5)
                            .color(p.text_secondary),
                    );
                    ui.end_row();
                    ui.label(RichText::new("Size").size(12.0).color(p.text_muted));
                    ui.label(
                        RichText::new(format_size(plugin.size_bytes))
                            .monospace()
                            .size(12.0)
                            .color(p.text_primary),
                    );
                    ui.end_row();
                });

            ui.add_space(10.0);

            // Action buttons
            ui.horizontal_wrapped(|ui| {
                if server_active && plugin.kind == PluginKind::Java {
                    let is_disk_disabled = plugin
                        .toggle_path
                        .to_string_lossy()
                        .ends_with(".disabled");
                    if is_disk_disabled {
                        if tool_icon_button(ui, p, true, Icon::Check, "Unpark", 96.0) {
                            action = Some(PluginRowAction::DiskToggle(sel_idx));
                        }
                    } else {
                        match st {
                            RuntimePluginState::Running => {
                                if tool_icon_button(ui, p, true, Icon::Restart, t.btn_reload(), 96.0)
                                {
                                    action = Some(PluginRowAction::HotReload(plugin.name.clone()));
                                }
                                if tool_icon_button(ui, p, true, Icon::X, t.btn_disable(), 96.0) {
                                    action =
                                        Some(PluginRowAction::HotDisable(plugin.name.clone()));
                                }
                            }
                            RuntimePluginState::Failed | RuntimePluginState::DisabledOnDisk => {
                                if solid_icon_button(
                                    ui,
                                    true,
                                    Icon::Play,
                                    t.btn_enable(),
                                    p.ok,
                                    Color32::WHITE,
                                    96.0,
                                    BTN_H,
                                ) {
                                    action = Some(PluginRowAction::HotEnable(plugin.name.clone()));
                                }
                                if tool_icon_button(ui, p, true, Icon::Restart, t.btn_reload(), 96.0)
                                {
                                    action = Some(PluginRowAction::HotReload(plugin.name.clone()));
                                }
                            }
                            RuntimePluginState::Idle => {
                                if tool_icon_button(ui, p, true, Icon::Upload, t.btn_load(), 96.0) {
                                    action =
                                        Some(PluginRowAction::HotLoadJar(plugin.file_name.clone()));
                                }
                                if tool_icon_button(ui, p, true, Icon::X, t.btn_disable(), 96.0) {
                                    action =
                                        Some(PluginRowAction::HotDisable(plugin.name.clone()));
                                }
                            }
                        }
                    }
                } else if plugin.enabled {
                    if tool_icon_button(ui, p, true, Icon::X, t.btn_disable(), 100.0) {
                        action = Some(PluginRowAction::DiskToggle(sel_idx));
                    }
                } else if solid_icon_button(
                    ui,
                    true,
                    Icon::Check,
                    t.btn_enable(),
                    p.ok,
                    Color32::WHITE,
                    100.0,
                    BTN_H,
                ) {
                    action = Some(PluginRowAction::DiskToggle(sel_idx));
                }

                // Open config/data folder if it exists
                let data_dir = if plugin.toggle_path.is_file() {
                    app.working_dir.join("plugins").join(&plugin.name)
                } else {
                    plugin.toggle_path.clone()
                };
                if data_dir.is_dir() {
                    if tool_icon_button(ui, p, true, Icon::Folder, t.plugins_open_data(), 132.0) {
                        open_in_file_manager(&data_dir);
                    }
                } else if let Some(parent) = plugin.toggle_path.parent() {
                    if tool_icon_button(ui, p, true, Icon::Folder, t.plugins_open_data(), 132.0) {
                        open_in_file_manager(parent);
                    }
                }
            });

            ui.add_space(12.0);
            card_header(ui, p, Icon::Terminal, t.plugins_recent_logs());
            ui.add_space(6.0);

            let needle = plugin.name.to_ascii_lowercase();
            let matching_logs: Vec<_> = app
                .logs
                .iter()
                .rev()
                .filter(|l| l.plain.to_ascii_lowercase().contains(&needle))
                .take(30)
                .collect();

            Frame::NONE
                .fill(p.console_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    let log_h = (ui.available_height() - 8.0).max(100.0);
                    ScrollArea::vertical()
                        .id_salt("plugin_logs_scroll")
                        .max_height(log_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if matching_logs.is_empty() {
                                ui.label(
                                    RichText::new(t.plugins_no_logs())
                                        .size(12.0)
                                        .color(p.text_muted),
                                );
                            } else {
                                for line in matching_logs.iter().rev() {
                                    let col = match line.level {
                                        LogLevel::Error => p.err,
                                        LogLevel::Warn => p.warn,
                                        LogLevel::System => p.accent,
                                        _ => p.text_primary,
                                    };
                                    ui.label(
                                        RichText::new(&line.plain)
                                            .monospace()
                                            .size(11.2)
                                            .color(col),
                                    );
                                }
                            }
                        });
                });
        });
    });

    if let Some(act) = action {
        match act {
            PluginRowAction::HotReload(name) => app.hot_reload_plugin(&name),
            PluginRowAction::HotEnable(name) => app.hot_enable_plugin(&name),
            PluginRowAction::HotDisable(name) => app.hot_disable_plugin(&name),
            PluginRowAction::HotLoadJar(jar_name) => app.hot_load_jars(Some(&jar_name)),
            PluginRowAction::DiskToggle(idx) => {
                if let Some(entry) = app.plugins.get_mut(idx) {
                    let name = entry.name.clone();
                    match toggle_plugin(entry) {
                        Ok(()) => {
                            let enabled = entry.enabled;
                            app.plugin_restart_notice = true;
                            app.notify(
                                format!(
                                    "{name} {} on disk",
                                    if enabled { "enabled" } else { "disabled" }
                                ),
                                false,
                            );
                        }
                        Err(e) => app.notify(e, true),
                    }
                }
            }
        }
    }
}

fn open_in_file_manager(path: &Path) {
    #[cfg(target_os = "windows")]
    let _ = Command::new("explorer").arg(path).spawn();

    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(path).spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(path).spawn();
}
