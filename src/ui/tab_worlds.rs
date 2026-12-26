use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use egui::{Color32, ProgressBar, RichText, ScrollArea};

use crate::config::plugins::format_size;
use crate::config::worlds::{create_world_backup, scan_backups, scan_worlds};
use crate::ui::app::SoulshaleApp;
use crate::ui::icons::Icon;
use crate::ui::theme::{
    card_header, empty_state, panel_frame, pill_badge, solid_icon_button, tool_button,
    tool_icon_button, BTN_H,
};

const SHAPES: [&str; 9] = [
    "square",
    "circle",
    "rectangle",
    "triangle",
    "diamond",
    "star",
    "ellipse",
    "pentagon",
    "hexagon",
];

const PATTERNS: [&str; 6] = [
    "concentric",
    "loop",
    "spiral",
    "region",
    "world",
    "csv",
];

/// Parsed telemetry snapshot from `plugins/chunkforge/tasks/status.json`.
#[derive(Debug, Clone, Default)]
pub struct ChunkForgeStatus {
    pub any_running: bool,
    pub active_world: Option<String>,
    pub server_mspt: f64,
    pub server_tps: f64,
    pub trim_busy: bool,
    pub trim_active: bool,
    pub throttle_reason: Option<String>,
    pub tasks: Vec<ChunkForgeTaskStatus>,
    pub last_trim: Option<ChunkForgeTrimSummary>,
    pub undo_runs: Vec<ChunkForgeUndoRun>,
}

#[derive(Debug, Clone)]
pub struct ChunkForgeTaskStatus {
    pub world: String,
    pub shape: String,
    pub pattern: String,
    pub state: String,
    pub processed: u64,
    pub total: u64,
    pub percent: f64,
    pub rate_cps: f64,
    pub eta_secs: Option<u64>,
    pub current_cx: i32,
    pub current_cz: i32,
    pub concurrency: usize,
}

#[derive(Debug, Clone)]
pub struct ChunkForgeTrimSummary {
    pub world: String,
    pub run_id: String,
    pub removed: u64,
    pub freed_bytes: u64,
    pub format: String,
}

#[derive(Debug, Clone)]
pub struct ChunkForgeUndoRun {
    pub world: String,
    pub run_id: String,
    pub bytes: u64,
}

/// UI control state for the desktop ChunkForge pre-generator panel.
#[derive(Debug, Clone)]
pub struct ChunkForgeUiState {
    pub world: String,
    pub shape_idx: usize,
    pub pattern_idx: usize,
    pub center_x: String,
    pub center_z: String,
    pub radius_x: String,
    pub radius_z: String,
    pub max_inhabited_ticks: String,
    pub confirm_cancel_at: Option<Instant>,
    pub confirm_trim_at: Option<Instant>,
    pub cached_status: Option<ChunkForgeStatus>,
    pub last_poll: Instant,
}

impl Default for ChunkForgeUiState {
    fn default() -> Self {
        Self {
            world: "world".to_owned(),
            shape_idx: 0,
            pattern_idx: 0,
            center_x: "0".to_owned(),
            center_z: "0".to_owned(),
            radius_x: "1000".to_owned(),
            radius_z: "1000".to_owned(),
            max_inhabited_ticks: "0".to_owned(),
            confirm_cancel_at: None,
            confirm_trim_at: None,
            cached_status: None,
            last_poll: Instant::now() - Duration::from_secs(10),
        }
    }
}

pub fn parse_status_json(raw: &str) -> Option<ChunkForgeStatus> {
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;
    let tasks = v
        .get("tasks")
        .and_then(|t| t.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    Some(ChunkForgeTaskStatus {
                        world: item.get("world")?.as_str()?.to_owned(),
                        shape: item
                            .get("shape")
                            .and_then(|x| x.as_str())
                            .unwrap_or("square")
                            .to_owned(),
                        pattern: item
                            .get("pattern")
                            .and_then(|x| x.as_str())
                            .unwrap_or("concentric")
                            .to_owned(),
                        state: item
                            .get("state")
                            .and_then(|x| x.as_str())
                            .unwrap_or("idle")
                            .to_owned(),
                        processed: item.get("processed").and_then(|x| x.as_u64()).unwrap_or(0),
                        total: item.get("total").and_then(|x| x.as_u64()).unwrap_or(0),
                        percent: item.get("percent").and_then(|x| x.as_f64()).unwrap_or(0.0),
                        rate_cps: item.get("rate_cps").and_then(|x| x.as_f64()).unwrap_or(0.0),
                        eta_secs: item.get("eta_secs").and_then(|x| x.as_u64()),
                        current_cx: item.get("current_cx").and_then(|x| x.as_i64()).unwrap_or(0)
                            as i32,
                        current_cz: item.get("current_cz").and_then(|x| x.as_i64()).unwrap_or(0)
                            as i32,
                        concurrency: item.get("concurrency").and_then(|x| x.as_u64()).unwrap_or(0)
                            as usize,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let last_trim = v.get("last_trim").and_then(|lt| {
        if lt.is_null() {
            return None;
        }
        Some(ChunkForgeTrimSummary {
            world: lt.get("world")?.as_str()?.to_owned(),
            run_id: lt.get("run_id")?.as_str()?.to_owned(),
            removed: lt.get("removed").and_then(|x| x.as_u64()).unwrap_or(0),
            freed_bytes: lt.get("freed_bytes").and_then(|x| x.as_u64()).unwrap_or(0),
            format: lt
                .get("format")
                .and_then(|x| x.as_str())
                .unwrap_or("SOULSHALE")
                .to_owned(),
        })
    });

    let undo_runs = v
        .get("undo_runs")
        .and_then(|u| u.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    Some(ChunkForgeUndoRun {
                        world: item.get("world")?.as_str()?.to_owned(),
                        run_id: item.get("run_id")?.as_str()?.to_owned(),
                        bytes: item.get("bytes").and_then(|x| x.as_u64()).unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Some(ChunkForgeStatus {
        any_running: v
            .get("any_running")
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
        active_world: v
            .get("active_world")
            .and_then(|x| x.as_str())
            .map(str::to_owned),
        server_mspt: v.get("server_mspt").and_then(|x| x.as_f64()).unwrap_or(0.0),
        server_tps: v.get("server_tps").and_then(|x| x.as_f64()).unwrap_or(20.0),
        trim_busy: v.get("trim_busy").and_then(|x| x.as_bool()).unwrap_or(false),
        trim_active: v
            .get("trim_active")
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
        throttle_reason: v
            .get("throttle_reason")
            .and_then(|x| x.as_str())
            .map(str::to_owned),
        tasks,
        last_trim,
        undo_runs,
    })
}

fn load_status_from_disk(working_dir: &Path) -> Option<ChunkForgeStatus> {
    let path = working_dir
        .join("plugins")
        .join("chunkforge")
        .join("tasks")
        .join("status.json");
    let raw = fs::read_to_string(path).ok()?;
    parse_status_json(&raw)
}

fn format_eta(eta_secs: Option<u64>) -> String {
    match eta_secs {
        Some(secs) => {
            let h = secs / 3600;
            let m = (secs % 3600) / 60;
            let s = secs % 60;
            format!("{h:02}:{m:02}:{s:02}")
        }
        None => "--:--:--".to_owned(),
    }
}

/// Map GUI world label to Soulshale's built-in dimension key for `soulshale pregen`.
fn to_dimension_key(world: &str) -> String {
    let w = world.trim();
    if w.is_empty() || w.eq_ignore_ascii_case("world") || w.eq_ignore_ascii_case("overworld") {
        "minecraft:overworld".to_owned()
    } else if w.contains(':') {
        w.to_owned()
    } else {
        match w.to_ascii_lowercase().as_str() {
            "the_nether" | "nether" => "minecraft:the_nether".to_owned(),
            "the_end" | "end" => "minecraft:the_end".to_owned(),
            _ => w.to_owned(),
        }
    }
}

/// Format Soulshale built-in engine pregen commands (zero plugin dependency).
pub fn format_native_pregen_start(ui: &ChunkForgeUiState) -> Vec<String> {
    let dim = to_dimension_key(&ui.world);
    let shape = if ui.shape_idx == 1 {
        "circle"
    } else {
        "square"
    };
    let cx = ui.center_x.trim().parse::<i64>().unwrap_or(0);
    let cz = ui.center_z.trim().parse::<i64>().unwrap_or(0);
    let r = ui.radius_x.trim().parse::<u64>().unwrap_or(1000).max(16);
    vec![
        format!("soulshale pregen start {dim} center {cx} {cz} radius {r} blocks shape {shape}"),
        "soulshale pregen confirm".to_owned(),
    ]
}

/// Format ChunkForge plugin commands (`/cf`, never legacy `/chunky`).
pub fn format_start_command(ui: &ChunkForgeUiState) -> Vec<String> {
    let world = if ui.world.trim().is_empty() {
        "world"
    } else {
        ui.world.trim()
    };
    let shape = SHAPES.get(ui.shape_idx).copied().unwrap_or("square");
    let pattern = PATTERNS.get(ui.pattern_idx).copied().unwrap_or("concentric");
    let cx = ui.center_x.trim().parse::<f64>().unwrap_or(0.0);
    let cz = ui.center_z.trim().parse::<f64>().unwrap_or(0.0);
    let rx = ui.radius_x.trim().parse::<f64>().unwrap_or(1000.0).max(0.0);
    let rz = ui.radius_z.trim().parse::<f64>().unwrap_or(rx).max(0.0);

    vec![
        format!("cf world {world}"),
        format!("cf shape {shape}"),
        format!("cf pattern {pattern}"),
        format!("cf center {cx} {cz}"),
        format!("cf radius {rx} {rz}"),
        "cf start".to_owned(),
    ]
}

fn infer_world_from_backup_name(file_name: &str, fallback: &str) -> String {
    // Expected format: `<world>_YYYYMMDD_HHMMSS.tar.gz`
    let stem = file_name
        .strip_suffix(".tar.gz")
        .or_else(|| file_name.strip_suffix(".tgz"))
        .unwrap_or(file_name);
    let parts: Vec<&str> = stem.rsplitn(3, '_').collect();
    if parts.len() == 3 && parts[0].len() == 6 && parts[1].len() == 8 {
        parts[2].to_string()
    } else {
        fallback.to_string()
    }
}

pub fn show(app: &mut SoulshaleApp, ui: &mut egui::Ui) {
    let p = app.palette();
    let t = app.t();
    let server_active = app.process.state().is_active();

    if app.chunkforge.last_poll.elapsed() >= Duration::from_millis(500) {
        app.chunkforge.cached_status = load_status_from_disk(&app.working_dir);
        app.chunkforge.last_poll = Instant::now();
    }

    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.heading(RichText::new(t.worlds_title()).strong().color(p.text_primary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if tool_icon_button(ui, p, true, Icon::Refresh, t.btn_refresh(), 96.0) {
                    app.worlds = scan_worlds(&app.working_dir);
                    app.backups = scan_backups(&app.working_dir);
                    app.chunkforge.cached_status = load_status_from_disk(&app.working_dir);
                }
                if tool_icon_button(ui, p, server_active, Icon::Save, t.worlds_save_all(), 102.0) {
                    app.send_console_command("save-all");
                }
                if tool_icon_button(
                    ui,
                    p,
                    server_active,
                    Icon::Globe,
                    t.worlds_list_cmd(),
                    92.0,
                ) {
                    app.send_console_command("wm list");
                }
            });
        });

        ui.add_space(10.0);

        show_chunkforge_panel(app, ui);

        ui.add_space(12.0);

        let mut backup_world: Option<String> = None;
        let mut delete_backup: Option<usize> = None;
        let mut restore_backup: Option<(usize, String)> = None;
        let default_world = app.server_props.get_or("level-name", "world");

        ui.columns(2, |cols| {
            panel_frame(p).show(&mut cols[0], |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_min_height(210.0);
                card_header(
                    ui,
                    p,
                    Icon::Globe,
                    &format!("{} ({})", t.worlds_list_header(), app.worlds.len()),
                );
                ui.add_space(8.0);
                if app.worlds.is_empty() {
                    empty_state(ui, p, Icon::Globe, "No worlds found yet.");
                } else {
                    ScrollArea::vertical()
                        .id_salt("worlds_scroll")
                        .max_height(280.0)
                        .show(ui, |ui| {
                            egui::Grid::new("worlds_grid")
                                .num_columns(3)
                                .striped(true)
                                .spacing([14.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("WORLD").size(10.5).strong().color(p.text_muted),
                                    );
                                    ui.label(
                                        RichText::new("SIZE").size(10.5).strong().color(p.text_muted),
                                    );
                                    ui.label(
                                        RichText::new("ACTION").size(10.5).strong().color(p.text_muted),
                                    );
                                    ui.end_row();

                                    for w in &app.worlds {
                                        ui.label(RichText::new(&w.name).color(p.text_primary));
                                        ui.label(
                                            RichText::new(format_size(w.size_bytes))
                                                .monospace()
                                                .size(12.0)
                                                .color(p.text_secondary),
                                        );
                                        if !w.name.contains(" / ") {
                                            if tool_icon_button(
                                                ui,
                                                p,
                                                true,
                                                Icon::Archive,
                                                t.btn_backup_tar(),
                                                96.0,
                                            ) {
                                                backup_world = Some(w.name.clone());
                                            }
                                        } else {
                                            ui.label(
                                                RichText::new("dimension")
                                                    .size(11.0)
                                                    .color(p.text_muted),
                                            );
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                }
            });

            panel_frame(p).show(&mut cols[1], |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_min_height(210.0);
                ui.horizontal(|ui| {
                    card_header(
                        ui,
                        p,
                        Icon::Archive,
                        &format!("{} ({})", t.backups_header(), app.backups.len()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if tool_icon_button(ui, p, true, Icon::Folder, t.btn_open_folder(), 112.0) {
                            let bdir = app.working_dir.join("backups");
                            let _ = std::fs::create_dir_all(&bdir);
                            open_folder(&bdir);
                        }
                    });
                });
                ui.add_space(8.0);
                if app.backups.is_empty() {
                    empty_state(
                        ui,
                        p,
                        Icon::Archive,
                        "No backups yet. Click Backup on a world.",
                    );
                } else {
                    ScrollArea::vertical()
                        .id_salt("backups_scroll")
                        .max_height(280.0)
                        .show(ui, |ui| {
                            egui::Grid::new("backups_grid")
                                .num_columns(3)
                                .striped(true)
                                .spacing([12.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("ARCHIVE")
                                            .size(10.5)
                                            .strong()
                                            .color(p.text_muted),
                                    );
                                    ui.label(
                                        RichText::new("SIZE").size(10.5).strong().color(p.text_muted),
                                    );
                                    ui.label(
                                        RichText::new("ACTIONS")
                                            .size(10.5)
                                            .strong()
                                            .color(p.text_muted),
                                    );
                                    ui.end_row();

                                    for (idx, b) in app.backups.iter().enumerate() {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&b.file_name)
                                                    .size(12.0)
                                                    .color(p.accent),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(&b.file_name);
                                        ui.label(
                                            RichText::new(format_size(b.size_bytes))
                                                .monospace()
                                                .size(11.5)
                                                .color(p.text_secondary),
                                        );
                                        ui.horizontal(|ui| {
                                            let r_btn = tool_icon_button(
                                                ui,
                                                p,
                                                !server_active,
                                                Icon::Undo,
                                                t.btn_restore(),
                                                88.0,
                                            );
                                            if r_btn {
                                                let target = infer_world_from_backup_name(
                                                    &b.file_name,
                                                    &default_world,
                                                );
                                                restore_backup = Some((idx, target));
                                            }
                                            if solid_icon_button(
                                                ui,
                                                true,
                                                Icon::Trash,
                                                t.btn_delete(),
                                                p.err,
                                                Color32::WHITE,
                                                78.0,
                                                BTN_H,
                                            ) {
                                                delete_backup = Some(idx);
                                            }
                                        });
                                        ui.end_row();
                                    }
                                });
                            if server_active {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(t.restore_running_warn())
                                        .size(11.0)
                                        .color(p.text_muted),
                                );
                            }
                        });
                }
            });
        });

        if let Some(world_name) = backup_world {
            match create_world_backup(&app.working_dir, &world_name) {
                Ok(path) => {
                    app.backups = scan_backups(&app.working_dir);
                    app.notify(
                        format!(
                            "Created backup: {}",
                            path.file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_default()
                        ),
                        false,
                    );
                }
                Err(e) => app.notify(format!("Backup failed: {e}"), true),
            }
        }

        if let Some(req) = restore_backup {
            app.pending_restore_backup = Some(req);
        }

        if let Some(idx) = delete_backup {
            if let Some(b) = app.backups.get(idx) {
                match std::fs::remove_file(&b.path) {
                    Ok(()) => {
                        let name = b.file_name.clone();
                        app.backups = scan_backups(&app.working_dir);
                        app.notify(format!("Deleted backup {name}"), false);
                    }
                    Err(e) => app.notify(format!("Delete failed: {e}"), true),
                }
            }
        }
    });
}

fn show_chunkforge_panel(app: &mut SoulshaleApp, ui: &mut egui::Ui) {
    let p = app.palette();
    let t = app.t();
    let server_active = app.process.state().is_active();
    let has_chunkforge = app
        .plugins
        .iter()
        .any(|pl| pl.name.eq_ignore_ascii_case("chunkforge") && pl.enabled);
    let mut cmds_to_send: Vec<String> = Vec::new();
    let mut refresh_now = false;

    let mut world_choices: Vec<String> = Vec::new();
    for w in &app.worlds {
        let base = if let Some((_, dim)) = w.name.split_once(" / ") {
            match dim {
                "overworld" => w.name.split(" / ").next().unwrap_or("world").to_owned(),
                other => format!("minecraft:{other}"),
            }
        } else {
            w.name.clone()
        };
        if !world_choices.contains(&base) {
            world_choices.push(base);
        }
    }
    if let Some(ref st) = app.chunkforge.cached_status {
        for task in &st.tasks {
            if !world_choices.contains(&task.world) {
                world_choices.push(task.world.clone());
            }
        }
    }
    if world_choices.is_empty() {
        world_choices.push("world".to_owned());
    }

    panel_frame(p).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            card_header(ui, p, Icon::Dashboard, t.pregen_header());
            if has_chunkforge {
                pill_badge(ui, p.accent_bg, p.accent, p.accent, "cf + native");
            } else {
                pill_badge(ui, p.control, p.text_secondary, p.border, "soulshale pregen");
            }
            if !server_active {
                pill_badge(ui, p.control, p.text_muted, p.border, t.status_offline());
            } else if let Some(ref st) = app.chunkforge.cached_status {
                let (lbl, col, bg) = if st.any_running {
                    ("RUNNING", p.ok, p.ok_bg)
                } else if st.trim_active {
                    ("TRIMMING", p.warn, p.warn_bg)
                } else {
                    ("IDLE", p.text_muted, p.control)
                };
                pill_badge(ui, bg, col, col, lbl);
                ui.label(
                    RichText::new(format!(
                        "TPS {:.1}  •  MSPT {:.1}ms",
                        st.server_tps, st.server_mspt
                    ))
                    .monospace()
                    .size(11.0)
                    .color(p.text_secondary),
                );
                if let Some(ref reason) = st.throttle_reason {
                    ui.label(RichText::new(format!("[{reason}]")).size(11.0).color(p.warn));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if has_chunkforge && tool_icon_button(ui, p, true, Icon::Refresh, t.btn_refresh(), 92.0) {
                    refresh_now = true;
                }
                if tool_button(ui, p, server_active, "Status", 72.0) {
                    if has_chunkforge {
                        cmds_to_send.push("cf progress".to_owned());
                    } else {
                        cmds_to_send.push("soulshale pregen status".to_owned());
                    }
                }
            });
        });

        ui.add_space(10.0);

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("World:").size(12.0).color(p.text_secondary));
            egui::ComboBox::from_id_salt("cf_world_combo")
                .selected_text(&app.chunkforge.world)
                .width(150.0)
                .show_ui(ui, |ui| {
                    for w in &world_choices {
                        ui.selectable_value(&mut app.chunkforge.world, w.clone(), w);
                    }
                });

            ui.add_space(8.0);
            ui.label(RichText::new("Shape:").size(12.0).color(p.text_secondary));
            let shape_limit = if has_chunkforge { SHAPES.len() } else { 2 };
            if app.chunkforge.shape_idx >= shape_limit {
                app.chunkforge.shape_idx = 0;
            }
            let cur_shape = SHAPES
                .get(app.chunkforge.shape_idx)
                .copied()
                .unwrap_or("square");
            egui::ComboBox::from_id_salt("cf_shape_combo")
                .selected_text(cur_shape)
                .width(110.0)
                .show_ui(ui, |ui| {
                    for (idx, s) in SHAPES.iter().take(shape_limit).enumerate() {
                        ui.selectable_value(&mut app.chunkforge.shape_idx, idx, *s);
                    }
                });

            if has_chunkforge {
                ui.add_space(8.0);
                ui.label(RichText::new("Pattern:").size(12.0).color(p.text_secondary));
                let cur_pat = PATTERNS
                    .get(app.chunkforge.pattern_idx)
                    .copied()
                    .unwrap_or("concentric");
                egui::ComboBox::from_id_salt("cf_pattern_combo")
                    .selected_text(cur_pat)
                    .width(115.0)
                    .show_ui(ui, |ui| {
                        for (idx, pat) in PATTERNS.iter().enumerate() {
                            ui.selectable_value(&mut app.chunkforge.pattern_idx, idx, *pat);
                        }
                    });
            }
        });

        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Center X:").size(12.0).color(p.text_secondary));
            ui.add(egui::TextEdit::singleline(&mut app.chunkforge.center_x).desired_width(64.0));
            ui.label(RichText::new("Z:").size(12.0).color(p.text_secondary));
            ui.add(egui::TextEdit::singleline(&mut app.chunkforge.center_z).desired_width(64.0));
            if tool_button(ui, p, server_active, "Spawn", 62.0) {
                if has_chunkforge {
                    cmds_to_send.push(format!("cf world {}", app.chunkforge.world.trim()));
                    cmds_to_send.push("cf spawn".to_owned());
                } else {
                    let dim = to_dimension_key(&app.chunkforge.world);
                    let r = app.chunkforge.radius_x.trim().parse::<u64>().unwrap_or(1000).max(16);
                    let shape = if app.chunkforge.shape_idx == 1 { "circle" } else { "square" };
                    cmds_to_send.push(format!("soulshale pregen start {dim} spawn radius {r} blocks shape {shape}"));
                    cmds_to_send.push("soulshale pregen confirm".to_owned());
                }
            }

            ui.add_space(10.0);
            ui.label(RichText::new("Radius X:").size(12.0).color(p.text_secondary));
            ui.add(egui::TextEdit::singleline(&mut app.chunkforge.radius_x).desired_width(64.0));
            if has_chunkforge {
                ui.label(RichText::new("Z:").size(12.0).color(p.text_secondary));
                ui.add(egui::TextEdit::singleline(&mut app.chunkforge.radius_z).desired_width(64.0));
            }

            for preset in ["500", "1000", "2500", "5000"] {
                if tool_button(ui, p, true, preset, 52.0) {
                    app.chunkforge.radius_x = preset.to_owned();
                    app.chunkforge.radius_z = preset.to_owned();
                }
            }
            if tool_button(ui, p, server_active, "WorldBorder", 92.0) {
                if has_chunkforge {
                    cmds_to_send.push(format!("cf world {}", app.chunkforge.world.trim()));
                    cmds_to_send.push("cf worldborder".to_owned());
                } else {
                    let dim = to_dimension_key(&app.chunkforge.world);
                    cmds_to_send.push(format!("soulshale pregen start {dim} worldborder"));
                    cmds_to_send.push("soulshale pregen confirm".to_owned());
                }
            }
        });

        ui.add_space(8.0);

        let confirm_cancel = app
            .chunkforge
            .confirm_cancel_at
            .is_some_and(|ts| ts.elapsed() < Duration::from_secs(15));
        let confirm_trim = app
            .chunkforge
            .confirm_trim_at
            .is_some_and(|ts| ts.elapsed() < Duration::from_secs(15));

        ui.horizontal_wrapped(|ui| {
            if solid_icon_button(ui, server_active, Icon::Play, "Start", p.ok, Color32::WHITE, 88.0, BTN_H) {
                if has_chunkforge {
                    cmds_to_send.extend(format_start_command(&app.chunkforge));
                } else {
                    cmds_to_send.extend(format_native_pregen_start(&app.chunkforge));
                }
            }
            if solid_icon_button(
                ui,
                server_active,
                Icon::Stop,
                "Pause",
                p.warn,
                Color32::BLACK,
                88.0,
                BTN_H,
            ) {
                if has_chunkforge {
                    cmds_to_send.push(format!("cf pause {}", app.chunkforge.world.trim()));
                } else {
                    cmds_to_send.push(format!("soulshale pregen pause {}", to_dimension_key(&app.chunkforge.world)));
                }
            }
            if solid_icon_button(
                ui,
                server_active,
                Icon::Refresh,
                "Continue",
                p.accent,
                Color32::WHITE,
                98.0,
                BTN_H,
            ) {
                if has_chunkforge {
                    cmds_to_send.push(format!("cf continue {}", app.chunkforge.world.trim()));
                } else {
                    cmds_to_send.push(format!("soulshale pregen continue {}", to_dimension_key(&app.chunkforge.world)));
                }
            }
            let cancel_label = if confirm_cancel {
                "Confirm Cancel"
            } else {
                "Cancel"
            };
            if solid_icon_button(
                ui,
                server_active,
                Icon::X,
                cancel_label,
                p.err,
                Color32::WHITE,
                if confirm_cancel { 126.0 } else { 88.0 },
                BTN_H,
            ) {
                if confirm_cancel {
                    app.chunkforge.confirm_cancel_at = None;
                    if has_chunkforge {
                        cmds_to_send.push(format!("cf cancel {}", app.chunkforge.world.trim()));
                        cmds_to_send.push("cf confirm".to_owned());
                    } else {
                        cmds_to_send.push(format!("soulshale pregen cancel {}", to_dimension_key(&app.chunkforge.world)));
                    }
                } else {
                    app.chunkforge.confirm_cancel_at = Some(Instant::now());
                }
            }

            if has_chunkforge {
                ui.add_space(10.0);
                ui.label(RichText::new("Max Inhabited:").size(11.0).color(p.text_muted));
                ui.add(
                    egui::TextEdit::singleline(&mut app.chunkforge.max_inhabited_ticks)
                        .desired_width(56.0),
                );
                let trim_label = if confirm_trim { "Confirm Trim" } else { "Trim" };
                if tool_button(ui, p, server_active, trim_label, if confirm_trim { 104.0 } else { 68.0 }) {
                    if confirm_trim {
                        app.chunkforge.confirm_trim_at = None;
                        let shape = SHAPES
                            .get(app.chunkforge.shape_idx)
                            .copied()
                            .unwrap_or("square");
                        let cx = app.chunkforge.center_x.trim().parse::<f64>().unwrap_or(0.0);
                        let cz = app.chunkforge.center_z.trim().parse::<f64>().unwrap_or(0.0);
                        let rx = app
                            .chunkforge
                            .radius_x
                            .trim()
                            .parse::<f64>()
                            .unwrap_or(1000.0);
                        let rz = app
                            .chunkforge
                            .radius_z
                            .trim()
                            .parse::<f64>()
                            .unwrap_or(rx);
                        let inh = app
                            .chunkforge
                            .max_inhabited_ticks
                            .trim()
                            .parse::<i64>()
                            .unwrap_or(0);
                        cmds_to_send.push(format!(
                            "cf trim {} {shape} {cx} {cz} {rx} {rz} {inh}",
                            app.chunkforge.world.trim()
                        ));
                    } else {
                        app.chunkforge.confirm_trim_at = Some(Instant::now());
                    }
                }
                if tool_button(ui, p, server_active, "List Undo", 80.0) {
                    cmds_to_send.push(format!("cf trim list {}", app.chunkforge.world.trim()));
                }
            }
        });

        ui.add_space(8.0);

        if !has_chunkforge {
            egui::Frame::NONE
                .fill(p.control)
                .stroke(egui::Stroke::new(1.0_f32, p.border))
                .corner_radius(egui::CornerRadius::same(crate::ui::theme::RADIUS_CONTROL))
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new(if server_active {
                            "Using Soulshale built-in `soulshale pregen` (click Status or check Console for progress)."
                        } else {
                            "Start the server to run built-in `soulshale pregen`."
                        })
                        .monospace()
                        .size(11.0)
                        .color(p.text_secondary),
                    );
                });
        } else if let Some(ref st) = app.chunkforge.cached_status {
            let selected_task = st
                .tasks
                .iter()
                .find(|task| task.world.eq_ignore_ascii_case(app.chunkforge.world.trim()))
                .or_else(|| st.tasks.first());

            if let Some(task) = selected_task {
                let frac = (task.percent / 100.0).clamp(0.0, 1.0) as f32;
                let bar_text = format!(
                    "{} [{}]  •  {:.2}% ({}/{})  •  {:.1} cps  •  ETA {}  •  win={}  •  ({},{})",
                    task.world,
                    task.state.to_uppercase(),
                    task.percent,
                    task.processed,
                    task.total,
                    task.rate_cps,
                    format_eta(task.eta_secs),
                    task.concurrency,
                    task.current_cx,
                    task.current_cz,
                );
                let fill = match task.state.as_str() {
                    "running" => p.ok,
                    "paused" => p.warn,
                    "completed" => p.accent,
                    _ => p.err,
                };
                ui.add(
                    ProgressBar::new(frac)
                        .fill(fill)
                        .text(RichText::new(bar_text).monospace().size(11.0)),
                );
            } else {
                egui::Frame::NONE
                    .fill(p.control)
                    .stroke(egui::Stroke::new(1.0_f32, p.border))
                    .corner_radius(egui::CornerRadius::same(crate::ui::theme::RADIUS_CONTROL))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(
                            RichText::new(if server_active {
                                "No active ChunkForge tasks."
                            } else {
                                "Server offline — start server to run pre-generation."
                            })
                            .monospace()
                            .size(11.0)
                            .color(p.text_secondary),
                        );
                    });
            }

            if let Some(ref lt) = st.last_trim {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "Last Trim: {} ({}) removed {} chunks, freed {} (run {})",
                        lt.world,
                        lt.format,
                        lt.removed,
                        format_size(lt.freed_bytes),
                        lt.run_id
                    ))
                    .size(11.0)
                    .color(p.text_secondary),
                );
            }

            if !st.undo_runs.is_empty() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Undo Runs:")
                            .size(11.0)
                            .strong()
                            .color(p.text_muted),
                    );
                    for run in st.undo_runs.iter().take(4) {
                        if tool_button(
                            ui,
                            p,
                            server_active,
                            &format!("Restore {} ({})", run.run_id, format_size(run.bytes)),
                            180.0,
                        ) {
                            cmds_to_send
                                .push(format!("cf trim undo {} {}", run.run_id, run.world));
                        }
                    }
                });
            }
        } else {
            egui::Frame::NONE
                .fill(p.control)
                .stroke(egui::Stroke::new(1.0_f32, p.border))
                .corner_radius(egui::CornerRadius::same(crate::ui::theme::RADIUS_CONTROL))
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new(if server_active {
                            "ChunkForge ready (`cf`). Waiting for telemetry (plugins/chunkforge/tasks/status.json)."
                        } else {
                            "Server offline — start server to run pre-generation."
                        })
                        .monospace()
                        .size(11.0)
                        .color(p.text_secondary),
                    );
                });
        }
    });

    if refresh_now {
        app.chunkforge.cached_status = load_status_from_disk(&app.working_dir);
        app.chunkforge.last_poll = Instant::now();
    }
    for cmd in cmds_to_send {
        app.send_console_command(&cmd);
    }
}

fn open_folder(path: &Path) {
    #[cfg(target_os = "windows")]
    let _ = Command::new("explorer").arg(path).spawn();

    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(path).spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(path).spawn();
}
