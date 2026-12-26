use egui::{Color32, RichText, ScrollArea};

use crate::server::metrics::format_uptime;
use crate::ui::app::SoulshaleApp;
use crate::ui::icons::Icon;
use crate::ui::theme::{
    card_header, empty_state, panel_frame, pill_badge, seg_button, solid_icon_button,
    tool_icon_button, BTN_H,
};

pub fn show(app: &mut SoulshaleApp, ui: &mut egui::Ui) {
    let p = app.palette();
    let t = app.t();

    ui.horizontal(|ui| {
        ui.heading(RichText::new(t.players_title()).strong().color(p.text_primary));
        pill_badge(
            ui,
            p.accent_bg,
            p.accent,
            p.accent,
            &app.players.len().to_string(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if tool_icon_button(ui, p, true, Icon::Refresh, t.players_refresh(), 138.0) {
                app.send_console_command("list");
            }
        });
    });
    ui.add_space(10.0);

    let mut pending_cmd: Option<String> = None;
    let search_lower = app.player_search.trim().to_ascii_lowercase();

    ui.columns(2, |cols| {
        panel_frame(p).show(&mut cols[0], |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(320.0);
            ui.horizontal(|ui| {
                card_header(
                    ui,
                    p,
                    Icon::Users,
                    &format!("{} ({})", t.kpi_players().to_uppercase(), app.players.len()),
                );
            });
            ui.add_space(6.0);
            ui.add(
                egui::TextEdit::singleline(&mut app.player_search)
                    .desired_width(f32::INFINITY)
                    .min_size(egui::vec2(140.0, BTN_H))
                    .hint_text(t.players_search_hint()),
            );
            ui.add_space(6.0);

            if app.players.is_empty() {
                empty_state(ui, p, Icon::Users, t.players_empty());
            } else {
                ScrollArea::vertical().show(ui, |ui| {
                    let records: Vec<_> = app
                        .players
                        .values()
                        .filter(|r| {
                            search_lower.is_empty()
                                || r.name.to_ascii_lowercase().contains(&search_lower)
                                || r.ip
                                    .as_deref()
                                    .is_some_and(|ip| ip.to_ascii_lowercase().contains(&search_lower))
                        })
                        .cloned()
                        .collect();
                    if records.is_empty() {
                        empty_state(ui, p, Icon::Search, "No matching players.");
                    }
                    for rec in records {
                        let selected = app.selected_player.as_deref() == Some(rec.name.as_str());
                        let online_for = format_uptime(rec.joined_at.elapsed().as_secs());
                        let ip_str = rec.ip.as_deref().unwrap_or("local");
                        let label = format!("{}   •   {}   •   {}", rec.name, ip_str, online_for);
                        if ui.selectable_label(selected, label).clicked() {
                            app.selected_player = Some(rec.name);
                        }
                    }
                });
            }
        });

        panel_frame(p).show(&mut cols[1], |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(320.0);
            if let Some(player_name) = app.selected_player.clone() {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&player_name)
                            .size(16.0)
                            .strong()
                            .color(p.accent),
                    );
                });
                if let Some(rec) = app.players.get(&player_name) {
                    let info = format!(
                        "IP: {}  •  Session: {}  •  UUID: {}",
                        rec.ip.as_deref().unwrap_or("unknown"),
                        format_uptime(rec.joined_at.elapsed().as_secs()),
                        rec.uuid.as_deref().unwrap_or("unknown")
                    );
                    ui.label(RichText::new(info).monospace().size(11.0).color(p.text_muted));
                }

                ui.add_space(12.0);
                ui.label(
                    RichText::new(t.section_moderation())
                        .size(11.5)
                        .strong()
                        .color(p.text_secondary),
                );
                ui.horizontal_wrapped(|ui| {
                    if tool_icon_button(ui, p, true, Icon::Check, t.btn_grant_op(), 106.0) {
                        pending_cmd = Some(format!("op {player_name}"));
                    }
                    if tool_icon_button(ui, p, true, Icon::X, t.btn_revoke_op(), 106.0) {
                        pending_cmd = Some(format!("deop {player_name}"));
                    }
                    if solid_icon_button(
                        ui,
                        true,
                        Icon::Skull,
                        t.btn_ban(),
                        p.err,
                        Color32::WHITE,
                        92.0,
                        BTN_H,
                    ) {
                        pending_cmd = Some(format!("ban {player_name}"));
                    }
                });

                ui.add_space(12.0);
                ui.label(
                    RichText::new(t.section_gamemode())
                        .size(11.5)
                        .strong()
                        .color(p.text_secondary),
                );
                ui.horizontal_wrapped(|ui| {
                    for mode in ["survival", "creative", "adventure", "spectator"] {
                        if seg_button(ui, p, false, mode, 88.0) {
                            pending_cmd = Some(format!("gamemode {mode} {player_name}"));
                        }
                    }
                });

                ui.add_space(12.0);
                ui.label(
                    RichText::new(t.section_whisper())
                        .size(11.5)
                        .strong()
                        .color(p.text_secondary),
                );
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 102.0).max(120.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut app.whisper_text)
                            .desired_width(w)
                            .min_size(egui::vec2(w, BTN_H)),
                    );
                    if solid_icon_button(
                        ui,
                        !app.whisper_text.trim().is_empty(),
                        Icon::Play,
                        t.btn_send(),
                        p.accent,
                        Color32::WHITE,
                        92.0,
                        BTN_H,
                    ) {
                        let msg = std::mem::take(&mut app.whisper_text);
                        pending_cmd = Some(format!("tell {player_name} {msg}"));
                    }
                });

                ui.add_space(10.0);
                ui.label(
                    RichText::new(t.section_kick())
                        .size(11.5)
                        .strong()
                        .color(p.text_secondary),
                );
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 102.0).max(120.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut app.kick_reason)
                            .desired_width(w)
                            .min_size(egui::vec2(w, BTN_H)),
                    );
                    if tool_icon_button(ui, p, true, Icon::X, t.btn_kick(), 92.0) {
                        pending_cmd = Some(format!("kick {player_name} {}", app.kick_reason));
                    }
                });

                ui.add_space(10.0);
                ui.label(
                    RichText::new(t.section_teleport())
                        .size(11.5)
                        .strong()
                        .color(p.text_secondary),
                );
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 102.0).max(120.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut app.tp_target)
                            .desired_width(w)
                            .min_size(egui::vec2(w, BTN_H)),
                    );
                    if tool_icon_button(ui, p, true, Icon::Globe, t.btn_tp(), 92.0) {
                        pending_cmd = Some(format!("tp {player_name} {}", app.tp_target));
                    }
                });
            } else {
                empty_state(ui, p, Icon::Users, t.players_select_prompt());
            }
        });
    });

    if let Some(cmd) = pending_cmd {
        app.send_console_command(&cmd);
    }
}
