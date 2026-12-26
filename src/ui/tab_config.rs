use std::collections::HashMap;

use egui::{Color32, FontId, RichText, ScrollArea};

use crate::config::properties::{PropValidationError, ServerProperties};
use crate::config::runtime::discover_java_runtimes;
use crate::config::toml_cfg::{SoulshaleToml, SOULSHALE_PROFILES};
use crate::ui::app::{ConfigSubTab, SoulshaleApp};
use crate::ui::icons::Icon;
use crate::ui::theme::{
    card_header, icon_only_button, panel_frame, pill_badge, seg_button, solid_icon_button,
    toast_banner, tool_icon_button, BTN_H,
};

pub fn show(app: &mut SoulshaleApp, ui: &mut egui::Ui) {
    let p = app.palette();
    let t = app.t();

    ui.horizontal(|ui| {
        ui.heading(RichText::new(t.config_title()).strong().color(p.text_primary));
        if app.config_is_dirty() {
            pill_badge(ui, p.warn_bg, p.warn, p.warn, t.unsaved_badge());
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if tool_icon_button(ui, p, true, Icon::Refresh, t.config_reload_disk(), 140.0) {
                app.reload_workspace_files();
                app.jdks = discover_java_runtimes(&app.working_dir);
                app.config_status = Some(("Reloaded configuration & Java runtimes.".into(), false));
            }
        });
    });

    ui.add_space(8.0);

    // Sub-tab segmented switcher with dirty markers
    let launch_lbl = if app.is_launch_dirty() {
        format!("{} •", t.config_tab_launch())
    } else {
        t.config_tab_launch().to_string()
    };
    let props_lbl = if app.is_props_dirty() {
        format!("{} •", t.config_tab_props())
    } else {
        t.config_tab_props().to_string()
    };
    let toml_lbl = if app.is_toml_dirty() {
        format!("{} •", t.config_tab_toml())
    } else {
        t.config_tab_toml().to_string()
    };

    ui.horizontal_wrapped(|ui| {
        if seg_button(
            ui,
            p,
            app.config_sub_tab == ConfigSubTab::ServerProperties,
            &props_lbl,
            148.0,
        ) {
            app.config_sub_tab = ConfigSubTab::ServerProperties;
        }
        if seg_button(
            ui,
            p,
            app.config_sub_tab == ConfigSubTab::SoulshaleToml,
            &toml_lbl,
            136.0,
        ) {
            app.config_sub_tab = ConfigSubTab::SoulshaleToml;
        }
        if seg_button(
            ui,
            p,
            app.config_sub_tab == ConfigSubTab::LaunchRuntime,
            &launch_lbl,
            148.0,
        ) {
            app.config_sub_tab = ConfigSubTab::LaunchRuntime;
        }

        if let Some((msg, is_err)) = &app.config_status {
            ui.add_space(8.0);
            let color = if *is_err { p.err } else { p.ok };
            ui.label(RichText::new(msg).size(12.0).color(color));
        }
    });

    if app.config_is_dirty() {
        ui.add_space(6.0);
        toast_banner(ui, Icon::Warning, p.warn_bg, p.warn, t.config_unsaved_banner());
    }

    ui.add_space(8.0);

    match app.config_sub_tab {
        ConfigSubTab::LaunchRuntime => show_launch_runtime(app, ui),
        ConfigSubTab::ServerProperties => show_server_properties(app, ui),
        ConfigSubTab::SoulshaleToml => show_soulshale_toml(app, ui),
    }
}

fn show_launch_runtime(app: &mut SoulshaleApp, ui: &mut egui::Ui) {
    let p = app.palette();
    let t = app.t();

    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.columns(2, |cols| {
            // Left card: Java Runtime
            panel_frame(p).show(&mut cols[0], |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_min_height(190.0);
                card_header(ui, p, Icon::Download, t.config_group_java());
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Order: plugins/openbukkit/runtime/ -> openbukkit/config.toml -> JAVA_HOME -> PATH",
                    )
                    .size(11.5)
                    .color(p.text_muted),
                );
                ui.add_space(10.0);

                let selected_label = if app.launch_cfg.java_home.trim().is_empty() {
                    format!(
                        "Auto ({})",
                        app.jdks
                            .first()
                            .map(|j| j.label.as_str())
                            .unwrap_or("None found")
                    )
                } else {
                    app.jdks
                        .iter()
                        .find(|j| j.path.to_string_lossy() == app.launch_cfg.java_home)
                        .map(|j| j.label.clone())
                        .unwrap_or_else(|| app.launch_cfg.java_home.clone())
                };

                ui.label(RichText::new("JAVA_HOME").size(12.0).color(p.text_secondary));
                ui.horizontal(|ui| {
                    let combo_w = (ui.available_width() - 102.0).max(160.0);
                    egui::ComboBox::from_id_salt("jdk_combo")
                        .width(combo_w)
                        .selected_text(selected_label)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut app.launch_cfg.java_home,
                                String::new(),
                                "Auto (Highest discovered runtime)",
                            );
                            for jdk in &app.jdks {
                                ui.selectable_value(
                                    &mut app.launch_cfg.java_home,
                                    jdk.path.to_string_lossy().to_string(),
                                    &jdk.label,
                                );
                            }
                        });
                    if tool_icon_button(ui, p, true, Icon::Folder, "Browse", 92.0) {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            app.launch_cfg.java_home = dir.to_string_lossy().to_string();
                        }
                    }
                });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(
                    RichText::new("soulshale.toml — [plugins.openbukkit]")
                        .size(11.5)
                        .strong()
                        .color(p.text_secondary),
                );
                let mut ob_changed = false;
                if ui
                    .checkbox(
                        &mut app.soulshale_toml.openbukkit_auto_setup,
                        "auto-setup — Auto-download layer & Temurin when .jar plugins exist",
                    )
                    .changed()
                {
                    ob_changed = true;
                }
                if ui
                    .checkbox(
                        &mut app.soulshale_toml.openbukkit_auto_update,
                        "auto-update — Replace Open Bukkit layer on startup when newer",
                    )
                    .changed()
                {
                    ob_changed = true;
                }
                if ob_changed {
                    let _ = app.soulshale_toml.sync_fields_to_raw();
                }

                ui.add_space(10.0);
                let downloading = app.jdk_download_rx.is_some();
                if solid_icon_button(
                    ui,
                    !downloading,
                    Icon::Download,
                    if downloading {
                        "Downloading Eclipse Temurin 25..."
                    } else {
                        "Download Temurin 25 (SHA-256)"
                    },
                    p.ok,
                    Color32::WHITE,
                    250.0,
                    BTN_H,
                ) {
                    app.trigger_temurin_download();
                }

                if let Some(status) = &app.jdk_download_status {
                    ui.add_space(6.0);
                    ui.label(RichText::new(status).size(12.0).color(p.accent));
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

            // Right card: Launch Options & Recovery
            panel_frame(p).show(&mut cols[1], |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_min_height(190.0);
                card_header(ui, p, Icon::Sliders, t.config_group_launch());
                ui.add_space(10.0);

                ui.checkbox(
                    &mut app.launch_cfg.accept_eula,
                    "Pass SOULSHALE_EULA=true automatically",
                );
                ui.add_space(4.0);
                ui.checkbox(
                    &mut app.launch_cfg.auto_restart_on_crash,
                    "Auto-restart Soulshale if it exits unexpectedly",
                );
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Extra CLI Args")
                        .size(12.0)
                        .color(p.text_secondary),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut app.launch_cfg.extra_args)
                        .desired_width(f32::INFINITY)
                        .min_size(egui::vec2(180.0, BTN_H))
                        .hint_text("Optional extra flags passed to soulshale"),
                );

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if solid_icon_button(
                        ui,
                        true,
                        Icon::Save,
                        t.config_save_launch(),
                        p.accent,
                        Color32::WHITE,
                        180.0,
                        BTN_H,
                    ) {
                        let path = app.working_dir.join("soulshale-gui.toml");
                        match app.launch_cfg.save(&path) {
                            Ok(()) => {
                                app.saved_launch_cfg = app.launch_cfg.clone();
                                app.config_status = Some((
                                    "Saved soulshale-gui.toml (restart server to apply).".into(),
                                    false,
                                ));
                            }
                            Err(e) => app.config_status = Some((e, true)),
                        }
                    }
                    if app.is_launch_dirty()
                        && tool_icon_button(ui, p, true, Icon::Undo, t.btn_discard(), 110.0)
                    {
                        app.launch_cfg = app.saved_launch_cfg.clone();
                    }
                });
            });
        });
    });
}

fn prop_error_text(t: &crate::i18n::I18n, err: PropValidationError) -> &str {
    match err {
        PropValidationError::InvalidPort => t.config_err_port(),
        PropValidationError::InvalidPositiveInt => t.config_err_pos_int(),
        PropValidationError::InvalidDistance => t.config_err_distance(),
        PropValidationError::EmptyValue => t.config_err_empty(),
    }
}

fn show_server_properties(app: &mut SoulshaleApp, ui: &mut egui::Ui) {
    let p = app.palette();
    let t = app.t();

    // Toolbar: Form/Raw switch + Search + Save/Discard
    ui.horizontal_wrapped(|ui| {
        if seg_button(ui, p, !app.config_props_raw_mode, t.config_mode_form(), 86.0)
            && app.config_props_raw_mode
        {
            app.server_props = ServerProperties::parse(&app.config_props_raw);
            app.config_props_raw_mode = false;
        }
        if seg_button(ui, p, app.config_props_raw_mode, t.config_mode_raw(), 96.0)
            && !app.config_props_raw_mode
        {
            app.config_props_raw = app.server_props.serialize();
            app.config_props_raw_mode = true;
        }

        if !app.config_props_raw_mode {
            ui.add_space(6.0);
            ui.add(
                egui::TextEdit::singleline(&mut app.config_search)
                    .desired_width(220.0)
                    .min_size(egui::vec2(220.0, BTN_H))
                    .hint_text(t.config_search_hint()),
            );
        }

        let effective_props = if app.config_props_raw_mode {
            ServerProperties::parse(&app.config_props_raw)
        } else {
            app.server_props.clone()
        };
        let validation_errs = effective_props.validate();
        let has_errs = !validation_errs.is_empty();

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if solid_icon_button(
                ui,
                !has_errs,
                Icon::Save,
                t.config_save_props(),
                p.accent,
                Color32::WHITE,
                178.0,
                BTN_H,
            ) {
                if app.config_props_raw_mode {
                    app.server_props = ServerProperties::parse(&app.config_props_raw);
                }
                let path = app.working_dir.join("server.properties");
                match app.server_props.save(&path) {
                    Ok(()) => {
                        let ser = app.server_props.serialize();
                        app.saved_props_serialized = ser.clone();
                        app.config_props_raw = ser;
                        app.config_status = Some((
                            "Saved server.properties (restart to apply).".into(),
                            false,
                        ));
                    }
                    Err(e) => app.config_status = Some((e, true)),
                }
            }
            if app.is_props_dirty()
                && tool_icon_button(ui, p, true, Icon::Undo, t.btn_discard(), 108.0)
            {
                app.server_props = ServerProperties::parse(&app.saved_props_serialized);
                app.config_props_raw = app.saved_props_serialized.clone();
            }
        });
    });

    ui.add_space(8.0);

    if app.config_props_raw_mode {
        let preview = ServerProperties::parse(&app.config_props_raw);
        let errs = preview.validate();
        panel_frame(p).show(ui, |ui| {
            if errs.is_empty() {
                ui.label(RichText::new("server.properties: valid").size(11.5).color(p.ok));
            } else {
                let first = errs[0];
                    ui.label(
                        RichText::new(format!("{}: {}", first.0, prop_error_text(&t, first.1)))
                            .size(11.5)
                            .color(p.err),
                    );
            }
            ui.add_space(6.0);
            ScrollArea::vertical()
                .max_height((ui.available_height() - 8.0).max(180.0))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut app.config_props_raw)
                            .font(FontId::monospace(12.2))
                            .desired_width(f32::INFINITY)
                            .desired_rows(24),
                    );
                });
        });
        return;
    }

    // Form Mode — Full-width balanced 2-column grouped cards
    let filter = app.config_search.trim().to_ascii_lowercase();
    let matches_key = |key: &str| filter.is_empty() || key.contains(&filter);

    let err_map: HashMap<&'static str, PropValidationError> =
        app.server_props.validate().into_iter().collect();

    let mut port = app.server_props.get_or("server-port", "25565");
    let mut motd = app.server_props.get_or("motd", "A Soulshale Server");
    let mut max_players = app.server_props.get_or("max-players", "20");
    let mut online_mode = app.server_props.get_bool("online-mode", true);
    let mut whitelist = app.server_props.get_bool("white-list", false);

    let mut difficulty = app.server_props.get_or("difficulty", "normal");
    let mut gamemode = app.server_props.get_or("gamemode", "survival");
    let mut pvp = app.server_props.get_bool("pvp", true);

    let mut view_dist = app.server_props.get_or("view-distance", "10");
    let mut sim_dist = app.server_props.get_or("simulation-distance", "10");
    let mut level_name = app.server_props.get_or("level-name", "world");

    let mut enable_rcon = app.server_props.get_bool("enable-rcon", false);
    let mut rcon_port = app.server_props.get_or("rcon.port", "25575");
    let mut rcon_password = app.server_props.get_or("rcon.password", "");

    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.columns(2, |cols| {
            // LEFT COLUMN: Network & Access + Gameplay
            panel_frame(p).show(&mut cols[0], |ui| {
                ui.set_min_width(ui.available_width());
                card_header(ui, p, Icon::Globe, t.config_group_network());
                ui.add_space(10.0);

                if matches_key("server-port") {
                    field_text_row(
                        ui,
                        p,
                        &t,
                        "server-port",
                        &mut port,
                        err_map.get("server-port").copied(),
                        false,
                        None,
                    );
                    if port != app.server_props.get_or("server-port", "25565") {
                        app.server_props.set("server-port", port);
                    }
                }
                if matches_key("motd") {
                    field_text_row(ui, p, &t, "motd", &mut motd, None, false, None);
                    if motd != app.server_props.get_or("motd", "A Soulshale Server") {
                        app.server_props.set("motd", motd);
                    }
                }
                if matches_key("max-players") {
                    field_text_row(
                        ui,
                        p,
                        &t,
                        "max-players",
                        &mut max_players,
                        err_map.get("max-players").copied(),
                        false,
                        None,
                    );
                    if max_players != app.server_props.get_or("max-players", "20") {
                        app.server_props.set("max-players", max_players);
                    }
                }
                if matches_key("online-mode")
                    && ui
                        .checkbox(&mut online_mode, "online-mode — Authenticate Mojang accounts")
                        .changed()
                {
                    app.server_props
                        .set("online-mode", if online_mode { "true" } else { "false" });
                }
                if matches_key("white-list")
                    && ui
                        .checkbox(&mut whitelist, "white-list — Enable whitelist")
                        .changed()
                {
                    app.server_props
                        .set("white-list", if whitelist { "true" } else { "false" });
                }
            });

            cols[0].add_space(12.0);

            panel_frame(p).show(&mut cols[0], |ui| {
                ui.set_min_width(ui.available_width());
                card_header(ui, p, Icon::Users, t.config_group_gameplay());
                ui.add_space(10.0);

                if matches_key("difficulty") {
                    ui.label(RichText::new("difficulty").size(12.0).color(p.text_secondary));
                    egui::ComboBox::from_id_salt("diff_combo")
                        .width(ui.available_width().min(220.0))
                        .selected_text(&difficulty)
                        .show_ui(ui, |ui| {
                            for d in ["peaceful", "easy", "normal", "hard"] {
                                if ui.selectable_value(&mut difficulty, d.into(), d).changed() {
                                    app.server_props.set("difficulty", d);
                                }
                            }
                        });
                    ui.add_space(6.0);
                }
                if matches_key("gamemode") {
                    ui.label(RichText::new("gamemode").size(12.0).color(p.text_secondary));
                    egui::ComboBox::from_id_salt("gm_combo")
                        .width(ui.available_width().min(220.0))
                        .selected_text(&gamemode)
                        .show_ui(ui, |ui| {
                            for g in ["survival", "creative", "adventure", "spectator"] {
                                if ui.selectable_value(&mut gamemode, g.into(), g).changed() {
                                    app.server_props.set("gamemode", g);
                                }
                            }
                        });
                    ui.add_space(6.0);
                }
                if matches_key("pvp")
                    && ui
                        .checkbox(&mut pvp, "pvp — Allow player-vs-player combat")
                        .changed()
                {
                    app.server_props
                        .set("pvp", if pvp { "true" } else { "false" });
                }
            });

            // RIGHT COLUMN: World & Performance + RCON
            panel_frame(p).show(&mut cols[1], |ui| {
                ui.set_min_width(ui.available_width());
                card_header(ui, p, Icon::Dashboard, t.config_group_world());
                ui.add_space(10.0);

                if matches_key("level-name") {
                    field_text_row(
                        ui,
                        p,
                        &t,
                        "level-name",
                        &mut level_name,
                        err_map.get("level-name").copied(),
                        false,
                        None,
                    );
                    if level_name != app.server_props.get_or("level-name", "world") {
                        app.server_props.set("level-name", level_name);
                    }
                }
                if matches_key("view-distance") {
                    field_text_row(
                        ui,
                        p,
                        &t,
                        "view-distance",
                        &mut view_dist,
                        err_map.get("view-distance").copied(),
                        false,
                        None,
                    );
                    if view_dist != app.server_props.get_or("view-distance", "10") {
                        app.server_props.set("view-distance", view_dist);
                    }
                }
                if matches_key("simulation-distance") {
                    field_text_row(
                        ui,
                        p,
                        &t,
                        "simulation-distance",
                        &mut sim_dist,
                        err_map.get("simulation-distance").copied(),
                        false,
                        None,
                    );
                    if sim_dist != app.server_props.get_or("simulation-distance", "10") {
                        app.server_props.set("simulation-distance", sim_dist);
                    }
                }
            });

            cols[1].add_space(12.0);

            panel_frame(p).show(&mut cols[1], |ui| {
                ui.set_min_width(ui.available_width());
                card_header(ui, p, Icon::Terminal, t.config_group_rcon());
                ui.add_space(10.0);

                if matches_key("enable-rcon")
                    && ui
                        .checkbox(&mut enable_rcon, "enable-rcon — Allow external RCON commands")
                        .changed()
                {
                    app.server_props
                        .set("enable-rcon", if enable_rcon { "true" } else { "false" });
                }
                if matches_key("rcon.port") {
                    field_text_row(
                        ui,
                        p,
                        &t,
                        "rcon.port",
                        &mut rcon_port,
                        err_map.get("rcon.port").copied(),
                        false,
                        None,
                    );
                    if rcon_port != app.server_props.get_or("rcon.port", "25575") {
                        app.server_props.set("rcon.port", rcon_port);
                    }
                }
                if matches_key("rcon.password") {
                    ui.label(
                        RichText::new("rcon.password")
                            .size(12.0)
                            .color(p.text_secondary),
                    );
                    ui.horizontal(|ui| {
                        let w = (ui.available_width() - 36.0).max(120.0);
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut rcon_password)
                                .password(!app.show_rcon_password)
                                .desired_width(w)
                                .min_size(egui::vec2(w, BTN_H))
                                .hint_text(t.config_rcon_empty_hint()),
                        );
                        if resp.changed() {
                            app.server_props.set("rcon.password", rcon_password);
                        }
                        let eye_icon = if app.show_rcon_password {
                            Icon::EyeOff
                        } else {
                            Icon::Eye
                        };
                        let eye_tip = if app.show_rcon_password {
                            t.config_rcon_hide()
                        } else {
                            t.config_rcon_show()
                        };
                        if icon_only_button(ui, p, true, eye_icon, eye_tip, BTN_H) {
                            app.show_rcon_password = !app.show_rcon_password;
                        }
                    });
                }
            });
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn field_text_row(
    ui: &mut egui::Ui,
    p: crate::ui::theme::Palette,
    t: &crate::i18n::I18n,
    label: &str,
    val: &mut String,
    err: Option<PropValidationError>,
    password: bool,
    hint: Option<&str>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(p.text_secondary));
        if let Some(e) = err {
            ui.label(
                RichText::new(format!("• {}", prop_error_text(t, e)))
                    .size(11.0)
                    .color(p.err),
            );
        }
    });
    let mut edit = egui::TextEdit::singleline(val)
        .password(password)
        .desired_width(f32::INFINITY)
        .min_size(egui::vec2(120.0, BTN_H));
    if let Some(h) = hint {
        edit = edit.hint_text(h);
    }
    ui.add(edit);
    ui.add_space(6.0);
}

fn show_soulshale_toml(app: &mut SoulshaleApp, ui: &mut egui::Ui) {
    let p = app.palette();
    let t = app.t();

    panel_frame(p).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Profile:").color(p.text_secondary));
            egui::ComboBox::from_id_salt("profile_combo")
                .selected_text(&app.soulshale_toml.profile)
                .show_ui(ui, |ui| {
                    for &prof in SOULSHALE_PROFILES {
                        ui.selectable_value(&mut app.soulshale_toml.profile, prof.into(), prof);
                    }
                });

            ui.add_space(6.0);
            ui.label(RichText::new("CPU:").color(p.text_secondary));
            ui.add(
                egui::TextEdit::singleline(&mut app.soulshale_toml.budget_cpu)
                    .desired_width(64.0)
                    .min_size(egui::vec2(64.0, BTN_H))
                    .hint_text("auto"),
            );

            ui.label(RichText::new("RAM (MiB):").color(p.text_secondary));
            ui.add(
                egui::TextEdit::singleline(&mut app.soulshale_toml.budget_memory)
                    .desired_width(76.0)
                    .min_size(egui::vec2(76.0, BTN_H))
                    .hint_text("auto"),
            );

            if tool_icon_button(ui, p, true, Icon::Check, "Apply Fields", 118.0) {
                match app.soulshale_toml.sync_fields_to_raw() {
                    Ok(()) => {
                        app.config_status = Some(("Applied fields to TOML buffer.".into(), false));
                    }
                    Err(e) => app.config_status = Some((e, true)),
                }
            }

            let syntax_ok = SoulshaleToml::validate_raw(&app.soulshale_toml.raw).is_ok();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if solid_icon_button(
                    ui,
                    syntax_ok,
                    Icon::Save,
                    t.config_save_toml(),
                    p.accent,
                    Color32::WHITE,
                    168.0,
                    BTN_H,
                ) {
                    let path = app.working_dir.join("soulshale.toml");
                    match app.soulshale_toml.save_raw(&path) {
                        Ok(()) => {
                            app.saved_toml_raw = app.soulshale_toml.raw.clone();
                            app.config_status =
                                Some(("Saved soulshale.toml (restart to apply).".into(), false));
                        }
                        Err(e) => app.config_status = Some((e, true)),
                    }
                }
                if app.is_toml_dirty()
                    && tool_icon_button(ui, p, true, Icon::Undo, t.btn_discard(), 108.0)
                {
                    app.soulshale_toml =
                        SoulshaleToml::parse(app.saved_toml_raw.clone()).unwrap_or_default();
                }
            });
        });

        ui.add_space(8.0);
        match SoulshaleToml::validate_raw(&app.soulshale_toml.raw) {
            Ok(()) => {
                ui.label(RichText::new("TOML syntax: valid").size(11.5).color(p.ok));
            }
            Err(err) => {
                ui.label(RichText::new(err).size(11.5).color(p.err));
            }
        }

        ui.add_space(6.0);
        ScrollArea::vertical()
            .max_height((ui.available_height() - 10.0).max(160.0))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut app.soulshale_toml.raw)
                        .font(FontId::monospace(12.2))
                        .desired_width(f32::INFINITY)
                        .desired_rows(22),
                );
            });
    });
}
