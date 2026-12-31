use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use egui::{
    vec2, Align2, Color32, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke,
    StrokeKind, Vec2, ViewportCommand,
};

use crate::config::plugins::{scan_plugins, PluginEntry, PluginKind};
use crate::config::properties::ServerProperties;
use crate::config::runtime::{
    discover_java_runtimes, global_prefs_path, load_recent_folders_from, push_recent_folder,
    save_recent_folders_to, start_temurin_download, DetectedJdk, DownloadProgress, LaunchConfig,
};
use crate::config::toml_cfg::SoulshaleToml;
use crate::config::worlds::{scan_backups, scan_worlds, BackupInfo, WorldInfo};
use crate::i18n::{I18n, LocaleCatalog};
use crate::resolve_server_binary;
use crate::server::ansi::{LogLevel, LogLine};
use crate::server::log_parser::{parse_log_event, LogEvent};
use crate::server::metrics::{format_uptime, MetricsCollector};
use crate::server::process::{ProcessEvent, RconSettings, ServerProcess, ServerState};

use super::icons::{draw_icon, Icon};
use super::theme::{
    apply_palette, icon_only_button, pill_badge, solid_icon_button, tool_icon_button, Palette,
    BTN_H, BTN_LG_H, RADIUS_CONTROL, RADIUS_PANEL,
};
use super::{
    tab_config, tab_console, tab_overview, tab_players, tab_plugins, tab_worlds,
};

const MAX_LOG_LINES: usize = 4000;
const MAX_RECENT_ALERTS: usize = 15;
const TPS_POLL_INTERVAL_SECS: u64 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Overview,
    Console,
    Players,
    Plugins,
    Worlds,
    Config,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFilter {
    All,
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigSubTab {
    LaunchRuntime,
    ServerProperties,
    SoulshaleToml,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimePluginState {
    /// Plugin is active & running in the current server session (GREEN)
    Running,
    /// Plugin failed to load or disabled itself during boot (RED)
    Failed,
    /// Plugin is disabled on disk (`.disabled`)
    DisabledOnDisk,
    /// Server is offline or status not yet seen
    Idle,
}

#[derive(Debug, Clone)]
pub enum PendingLeaveAction {
    SwitchTab(ActiveTab),
    SwitchFolder(PathBuf),
    CloseWindow,
}

#[derive(Debug, Clone)]
pub struct PlayerRecord {
    pub name: String,
    pub ip: Option<String>,
    pub uuid: Option<String>,
    pub joined_at: Instant,
}

#[derive(Debug, Clone)]
pub struct StatusNotice {
    pub message: String,
    pub is_error: bool,
    pub created_at: Instant,
}

pub struct SoulshaleApp {
    pub working_dir: PathBuf,
    pub server_bin: PathBuf,
    pub recent_folders: Vec<PathBuf>,
    pub process: ServerProcess,
    pub metrics: MetricsCollector,
    pub update_available: Option<String>,
    last_external_scan: Instant,
    last_tps_poll: Instant,
    silent_tps_pending: bool,
    manual_stop_requested: bool,
    applied_dark_mode: bool,
    pub i18n: LocaleCatalog,

    pub jdks: Vec<DetectedJdk>,
    pub launch_cfg: LaunchConfig,
    pub saved_launch_cfg: LaunchConfig,
    pub jdk_download_rx: Option<Receiver<DownloadProgress>>,
    pub jdk_download_status: Option<String>,
    pub jdk_download_progress: Option<(u64, u64)>,

    /// Live runtime plugin status (lowercase canonical plugin names)
    pub running_plugins: BTreeSet<String>,
    pub failed_plugins: BTreeSet<String>,
    pub openbukkit_found_count: Option<usize>,

    pub active_tab: ActiveTab,
    pub logs: VecDeque<LogLine>,
    pub recent_alerts: VecDeque<LogLine>,
    pub log_filter: LogFilter,
    pub log_search: String,
    pub auto_scroll: bool,
    pub console_show_charts: bool,
    pub command_input: String,
    pub command_history: Vec<String>,
    pub history_cursor: Option<usize>,

    pub players: BTreeMap<String, PlayerRecord>,
    pub player_search: String,
    pub selected_player: Option<String>,
    pub kick_reason: String,
    pub tp_target: String,
    pub whisper_text: String,

    pub plugins: Vec<PluginEntry>,
    pub plugin_search: String,
    pub plugin_kind_filter: Option<PluginKind>,
    pub plugin_errors_only: bool,
    pub selected_plugin: Option<usize>,
    pub plugin_restart_notice: bool,
    pub perm_editor_url: Option<String>,
    pub pending_open_perm_editor: bool,

    pub worlds: Vec<WorldInfo>,
    pub backups: Vec<BackupInfo>,
    pub pending_restore_backup: Option<(usize, String)>,
    pub chunkforge: tab_worlds::ChunkForgeUiState,

    pub config_sub_tab: ConfigSubTab,
    pub config_search: String,
    pub config_props_raw_mode: bool,
    pub config_props_raw: String,
    pub show_rcon_password: bool,
    pub server_props: ServerProperties,
    pub saved_props_serialized: String,
    pub soulshale_toml: SoulshaleToml,
    pub saved_toml_raw: String,
    pub config_status: Option<(String, bool)>,

    pub pending_leave: Option<PendingLeaveAction>,
    allow_close_now: bool,
    pub confirm_kill: bool,
    pub notice: Option<StatusNotice>,
    pub autostart_done: bool,
    pub autostart: bool,
}

impl SoulshaleApp {
    pub fn new(working_dir: PathBuf, server_bin: PathBuf, autostart: bool) -> Self {
        let jdks = discover_java_runtimes(&working_dir);
        let launch_cfg = LaunchConfig::load(&working_dir.join("soulshale-gui.toml"));
        let dark = launch_cfg.dark_mode;
        let i18n = build_locale_catalog(&working_dir, &launch_cfg.language);
        let mut recent_folders = global_prefs_path()
            .map(|p| load_recent_folders_from(&p))
            .unwrap_or_default();
        push_recent_folder(&mut recent_folders, &working_dir);
        if let Some(pref_path) = global_prefs_path() {
            let _ = save_recent_folders_to(&pref_path, &recent_folders);
        }

        let mut app = Self {
            working_dir,
            server_bin,
            recent_folders,
            process: ServerProcess::new(),
            metrics: MetricsCollector::new(120),
            update_available: None,
            last_external_scan: Instant::now() - Duration::from_secs(10),
            last_tps_poll: Instant::now(),
            silent_tps_pending: false,
            manual_stop_requested: false,
            applied_dark_mode: dark,
            i18n,
            jdks,
            saved_launch_cfg: launch_cfg.clone(),
            launch_cfg,
            jdk_download_rx: None,
            jdk_download_status: None,
            jdk_download_progress: None,
            running_plugins: BTreeSet::new(),
            failed_plugins: BTreeSet::new(),
            openbukkit_found_count: None,
            active_tab: ActiveTab::Overview,
            logs: VecDeque::with_capacity(MAX_LOG_LINES),
            recent_alerts: VecDeque::with_capacity(MAX_RECENT_ALERTS),
            log_filter: LogFilter::All,
            log_search: String::new(),
            auto_scroll: true,
            console_show_charts: false,
            command_input: String::new(),
            command_history: Vec::new(),
            history_cursor: None,
            players: BTreeMap::new(),
            player_search: String::new(),
            selected_player: None,
            kick_reason: "Kicked by server console".to_string(),
            tp_target: "0 100 0".to_string(),
            whisper_text: String::new(),
            plugins: Vec::new(),
            plugin_search: String::new(),
            plugin_kind_filter: None,
            plugin_errors_only: false,
            selected_plugin: None,
            plugin_restart_notice: false,
            perm_editor_url: None,
            pending_open_perm_editor: false,
            worlds: Vec::new(),
            backups: Vec::new(),
            pending_restore_backup: None,
            chunkforge: tab_worlds::ChunkForgeUiState::default(),
            config_sub_tab: ConfigSubTab::ServerProperties,
            config_search: String::new(),
            config_props_raw_mode: false,
            config_props_raw: String::new(),
            show_rcon_password: false,
            server_props: ServerProperties::default(),
            saved_props_serialized: String::new(),
            soulshale_toml: SoulshaleToml::default(),
            saved_toml_raw: String::new(),
            config_status: None,
            pending_leave: None,
            allow_close_now: false,
            confirm_kill: false,
            notice: None,
            autostart_done: false,
            autostart,
        };
        app.reload_workspace_files();
        app.scan_and_attach_external();
        if !app.process.state().is_active() {
            let jdk_note = app
                .effective_jdk_summary()
                .unwrap_or_else(|| "No JDK found".into());
            app.push_log(LogLine::system(format!(
                "[SoulshaleGUI] Ready — workspace: {} | Runtime: {}",
                app.working_dir.display(),
                jdk_note
            )));
        }
        app
    }

    pub fn t(&self) -> I18n {
        self.i18n.view()
    }

    pub fn palette(&self) -> Palette {
        Palette::for_mode(self.launch_cfg.dark_mode)
    }

    pub fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.launch_cfg.dark_mode = !self.launch_cfg.dark_mode;
        self.saved_launch_cfg.dark_mode = self.launch_cfg.dark_mode;
        self.applied_dark_mode = self.launch_cfg.dark_mode;
        apply_palette(ctx, self.palette());
        let _ = self
            .launch_cfg
            .save(&self.working_dir.join("soulshale-gui.toml"));
    }

    pub fn set_language(&mut self, code: &str) {
        self.i18n.set_language(code);
        let normalized = self.i18n.active_code().to_string();
        self.launch_cfg.language = normalized.clone();
        self.saved_launch_cfg.language = normalized;
        let _ = self
            .launch_cfg
            .save(&self.working_dir.join("soulshale-gui.toml"));
    }

    pub fn is_launch_dirty(&self) -> bool {
        self.launch_cfg.java_home != self.saved_launch_cfg.java_home
            || self.launch_cfg.accept_eula != self.saved_launch_cfg.accept_eula
            || self.launch_cfg.auto_restart_on_crash != self.saved_launch_cfg.auto_restart_on_crash
            || self.launch_cfg.extra_args != self.saved_launch_cfg.extra_args
    }

    pub fn is_props_dirty(&self) -> bool {
        if self.config_props_raw_mode {
            self.config_props_raw != self.saved_props_serialized
        } else {
            self.server_props.serialize() != self.saved_props_serialized
        }
    }

    pub fn is_toml_dirty(&self) -> bool {
        self.soulshale_toml.raw != self.saved_toml_raw
    }

    pub fn config_is_dirty(&self) -> bool {
        self.is_launch_dirty() || self.is_props_dirty() || self.is_toml_dirty()
    }

    pub fn request_tab_switch(&mut self, target: ActiveTab) {
        if self.active_tab == target {
            return;
        }
        if self.active_tab == ActiveTab::Config && self.config_is_dirty() {
            self.pending_leave = Some(PendingLeaveAction::SwitchTab(target));
        } else {
            self.active_tab = target;
        }
    }

    pub fn request_folder_switch(&mut self, dir: PathBuf) {
        if self.process.state().is_active() || dir == self.working_dir {
            return;
        }
        if self.config_is_dirty() {
            self.pending_leave = Some(PendingLeaveAction::SwitchFolder(dir));
        } else {
            self.apply_folder_switch(dir);
        }
    }

    fn apply_folder_switch(&mut self, dir: PathBuf) {
        self.working_dir = dir.clone();
        self.server_bin = resolve_server_binary(None, &self.working_dir);
        push_recent_folder(&mut self.recent_folders, &dir);
        if let Some(pref_path) = global_prefs_path() {
            let _ = save_recent_folders_to(&pref_path, &self.recent_folders);
        }
        self.reload_workspace_files();
        self.scan_and_attach_external();
        self.notify(format!("Switched to {}", dir.display()), false);
    }

    pub fn save_all_dirty_configs(&mut self) -> Result<(), String> {
        if self.is_launch_dirty() {
            let path = self.working_dir.join("soulshale-gui.toml");
            self.launch_cfg.save(&path)?;
            self.saved_launch_cfg = self.launch_cfg.clone();
        }
        if self.is_props_dirty() {
            if self.config_props_raw_mode {
                self.server_props = ServerProperties::parse(&self.config_props_raw);
            }
            let errs = self.server_props.validate();
            if !errs.is_empty() {
                return Err(self.t().config_fix_errors().to_string());
            }
            let path = self.working_dir.join("server.properties");
            self.server_props.save(&path)?;
            let serialized = self.server_props.serialize();
            self.saved_props_serialized = serialized.clone();
            self.config_props_raw = serialized;
        }
        if self.is_toml_dirty() {
            let path = self.working_dir.join("soulshale.toml");
            self.soulshale_toml.save_raw(&path)?;
            self.saved_toml_raw = self.soulshale_toml.raw.clone();
        }
        Ok(())
    }

    pub fn discard_all_dirty_configs(&mut self) {
        self.launch_cfg = self.saved_launch_cfg.clone();
        self.server_props = ServerProperties::parse(&self.saved_props_serialized);
        self.config_props_raw = self.saved_props_serialized.clone();
        self.soulshale_toml = SoulshaleToml::parse(self.saved_toml_raw.clone()).unwrap_or_default();
        self.config_status = None;
    }

    pub fn notify(&mut self, message: impl Into<String>, is_error: bool) {
        self.notice = Some(StatusNotice {
            message: message.into(),
            is_error,
            created_at: Instant::now(),
        });
    }

    pub fn request_graceful_stop(&mut self) {
        self.manual_stop_requested = true;
        let rcon = self.rcon_settings();
        if let Err(e) = self.process.stop_graceful(&rcon) {
            self.notify(e, true);
        } else {
            self.push_log(LogLine::system("[SoulshaleGUI] Sending graceful stop..."));
        }
    }

    pub fn request_restart(&mut self) {
        self.manual_stop_requested = true;
        let rcon = self.rcon_settings();
        if let Err(e) = self.process.request_restart(&rcon) {
            self.notify(e, true);
        }
    }

    /// Resolve a disk plugin entry's live runtime state (Running GREEN / Failed RED / Disabled GRAY).
    pub fn runtime_plugin_state(&self, entry: &PluginEntry) -> RuntimePluginState {
        if !entry.enabled && !entry.parked_disabled {
            return RuntimePluginState::DisabledOnDisk;
        }
        if !self.process.state().is_active() {
            return if entry.parked_disabled {
                RuntimePluginState::DisabledOnDisk
            } else {
                RuntimePluginState::Idle
            };
        }
        let exact = entry.name.to_ascii_lowercase();
        let norm = normalize_plugin_key(&entry.name);
        if self.failed_plugins.contains(&exact)
            || self.failed_plugins.iter().any(|k| plugin_keys_match(&norm, k))
        {
            return RuntimePluginState::Failed;
        }
        if self.running_plugins.contains(&exact)
            || self.running_plugins.iter().any(|k| plugin_keys_match(&norm, k))
        {
            return RuntimePluginState::Running;
        }
        if entry.parked_disabled {
            return RuntimePluginState::DisabledOnDisk;
        }
        if norm == "openbukkit" && !self.running_plugins.is_empty() {
            return RuntimePluginState::Running;
        }
        RuntimePluginState::Idle
    }

    pub fn hot_reload_plugin(&mut self, plugin_name: &str) {
        self.notify(format!("Hot-reloading {plugin_name}..."), false);
        self.send_console_command(&format!("soulshale plugins reload {plugin_name}"));
    }

    pub fn hot_reload_all_java(&mut self) {
        self.running_plugins.clear();
        self.failed_plugins.clear();
        self.notify("Hot-reloading all Java plugins (Open Bukkit Layer)...", false);
        self.send_console_command("soulshale plugins reload");
    }

    pub fn hot_enable_plugin(&mut self, plugin_name: &str) {
        self.notify(format!("Enabling {plugin_name}..."), false);
        self.send_console_command(&format!("soulshale plugins enable {plugin_name}"));
    }

    pub fn hot_disable_plugin(&mut self, plugin_name: &str) {
        self.notify(format!("Disabling {plugin_name}..."), false);
        self.send_console_command(&format!("soulshale plugins disable {plugin_name}"));
    }

    pub fn open_perm_editor(&mut self) {
        if !self.process.state().is_active() {
            self.notify("Start the server first to mint a Permission Editor token.", true);
            return;
        }
        self.pending_open_perm_editor = true;
        self.notify("Minting PermCore Web Editor token (`pc editor`)...", false);
        self.send_console_command("pc editor");
    }

    pub fn hot_load_jars(&mut self, jar_file: Option<&str>) {
        match jar_file {
            Some(f) => {
                self.notify(format!("Hot-loading {f}..."), false);
                self.send_console_command(&format!("soulshale plugins load {f}"));
            }
            None => {
                self.notify("Scanning & hot-loading new plugin JARs...", false);
                self.send_console_command("soulshale plugins load");
            }
        }
    }

    pub fn install_plugin_file(&mut self, src: &Path) -> Result<String, String> {
        let Some(fname_os) = src.file_name() else {
            return Err("Invalid plugin file path.".into());
        };
        let fname = fname_os.to_string_lossy().to_string();
        let lower = fname.to_ascii_lowercase();
        let is_wasm = lower.ends_with(".wasm");
        let is_native = lower.ends_with(".dll") || lower.ends_with(".so") || lower.ends_with(".dylib");
        let is_jar = lower.ends_with(".jar");
        if !is_wasm && !is_native && !is_jar {
            return Err(format!("Unsupported plugin extension: {fname}"));
        }
        let dest_dir = if is_wasm {
            self.working_dir.join("plugins").join("wasm")
        } else {
            self.working_dir.join("plugins")
        };
        std::fs::create_dir_all(&dest_dir)
            .map_err(|e| format!("Failed to create {}: {e}", dest_dir.display()))?;
        let dest = dest_dir.join(&fname);
        std::fs::copy(src, &dest).map_err(|e| format!("Install failed: {e}"))?;
        self.plugins = scan_plugins(&self.working_dir.join("plugins"));
        if self.process.state().is_active() && is_jar {
            self.hot_load_jars(Some(&fname));
        } else {
            self.plugin_restart_notice = true;
            self.notify(format!("Installed {fname} (restart to load)"), false);
        }
        Ok(fname)
    }

    pub fn effective_jdk_summary(&self) -> Option<String> {
        let path = self.launch_cfg.effective_java_home(&self.jdks)?;
        if let Some(found) = self.jdks.iter().find(|j| j.path == path) {
            Some(found.label.clone())
        } else {
            Some(path.display().to_string())
        }
    }

    pub fn effective_jdk_major(&self) -> u32 {
        let Some(path) = self.launch_cfg.effective_java_home(&self.jdks) else {
            return 0;
        };
        self.jdks
            .iter()
            .find(|j| j.path == path)
            .map(|j| j.major_version)
            .unwrap_or_else(|| crate::config::runtime::detect_jdk_major(&path))
    }

    pub fn rcon_settings(&self) -> RconSettings {
        let enabled = self.server_props.get_bool("enable-rcon", false);
        let port = self
            .server_props
            .get("rcon.port")
            .and_then(|s| s.trim().parse::<u16>().ok())
            .unwrap_or(25575);
        let password = self.server_props.get_or("rcon.password", "");
        RconSettings {
            enabled,
            host: "127.0.0.1".into(),
            port,
            password,
        }
    }

    pub fn server_port_display(&self) -> String {
        self.server_props.get_or("server-port", "25565")
    }

    pub fn scan_and_attach_external(&mut self) {
        if self.process.state().is_active() {
            return;
        }
        self.last_external_scan = Instant::now();
        if let Some(pid) = self.process.detect_external(&self.server_bin, &self.working_dir) {
            self.process.attach_external(pid, &self.working_dir);
            self.metrics.mark_started();
            if self.process.state().is_external() {
                self.push_log(LogLine::system(format!(
                    "[SoulshaleGUI] Attached to running Soulshale (PID {pid}) — tailing logs/latest.log."
                )));
                self.notify(format!("Attached to external Soulshale (PID {pid})"), false);
            } else {
                self.push_log(LogLine::system(format!(
                    "[SoulshaleGUI] Reconnected to Soulshale broker (PID {pid}) — full console & graceful Stop restored."
                )));
                self.notify(
                    format!("Reconnected to managed Soulshale (PID {pid})"),
                    false,
                );
            }
        }
    }

    pub fn trigger_temurin_download(&mut self) {
        if self.jdk_download_rx.is_some() {
            return;
        }
        self.jdk_download_status = Some("Starting Eclipse Temurin 25 download...".into());
        self.jdk_download_progress = Some((0, 0));
        self.jdk_download_rx = Some(start_temurin_download(self.working_dir.clone(), 25));
    }

    pub fn reload_workspace_files(&mut self) {
        self.launch_cfg = LaunchConfig::load(&self.working_dir.join("soulshale-gui.toml"));
        self.saved_launch_cfg = self.launch_cfg.clone();
        self.i18n = build_locale_catalog(&self.working_dir, &self.launch_cfg.language);
        self.jdks = discover_java_runtimes(&self.working_dir);
        self.plugins = scan_plugins(&self.working_dir.join("plugins"));
        self.selected_plugin = None;
        self.worlds = scan_worlds(&self.working_dir);
        self.backups = scan_backups(&self.working_dir);

        let props_path = self.working_dir.join("server.properties");
        if props_path.is_file() {
            if let Ok(p) = ServerProperties::load(&props_path) {
                self.server_props = p;
            } else {
                self.server_props = ServerProperties::default();
            }
        } else {
            self.server_props = ServerProperties::default();
        }
        self.saved_props_serialized = self.server_props.serialize();
        self.config_props_raw = self.saved_props_serialized.clone();

        let toml_path = self.working_dir.join("soulshale.toml");
        if toml_path.is_file() {
            if let Ok(t) = SoulshaleToml::load(&toml_path) {
                self.soulshale_toml = t;
            } else {
                self.soulshale_toml = SoulshaleToml::default();
            }
        } else {
            self.soulshale_toml = SoulshaleToml::default();
        }
        self.saved_toml_raw = self.soulshale_toml.raw.clone();
    }

    pub fn push_log(&mut self, line: LogLine) {
        if matches!(line.level, LogLevel::Warn | LogLevel::Error) {
            if self.recent_alerts.len() >= MAX_RECENT_ALERTS {
                self.recent_alerts.pop_front();
            }
            self.recent_alerts.push_back(line.clone());
        }
        if self.logs.len() >= MAX_LOG_LINES {
            self.logs.pop_front();
        }
        self.logs.push_back(line);
    }

    pub fn start_server(&mut self) {
        self.manual_stop_requested = false;
        self.silent_tps_pending = false;
        match self.process.start(
            &self.server_bin,
            &self.working_dir,
            &self.launch_cfg,
            &self.jdks,
        ) {
            Ok(()) => {
                self.metrics.mark_started();
                self.players.clear();
                self.running_plugins.clear();
                self.failed_plugins.clear();
                self.recent_alerts.clear();
                self.openbukkit_found_count = None;
                self.plugin_restart_notice = false;
                let jdk_msg = self
                    .effective_jdk_summary()
                    .unwrap_or_else(|| "system PATH".into());
                self.notify(format!("Starting Soulshale ({jdk_msg})..."), false);
                self.push_log(LogLine::system(format!(
                    "[SoulshaleGUI] Starting {} ({jdk_msg})...",
                    self.server_bin.display()
                )));
            }
            Err(e) => {
                if self.process.state().is_external() {
                    self.metrics.mark_started();
                }
                self.push_log(LogLine::system(format!("[SoulshaleGUI] {e}")));
                self.notify(e, true);
            }
        }
    }

    pub fn send_console_command(&mut self, raw_cmd: &str) {
        let cmd = raw_cmd.trim();
        if cmd.is_empty() {
            return;
        }
        if cmd.eq_ignore_ascii_case("tps") {
            self.silent_tps_pending = false;
        }
        if self
            .command_history
            .last()
            .map(|s| s != cmd)
            .unwrap_or(true)
        {
            self.command_history.push(cmd.to_string());
            if self.command_history.len() > 200 {
                self.command_history.remove(0);
            }
        }
        self.history_cursor = None;

        self.push_log(LogLine::system(format!("> {cmd}")));
        let rcon = self.rcon_settings();
        match self.process.send_command(cmd, &rcon) {
            Ok(Some(reply)) => {
                for l in reply.lines() {
                    let parsed = LogLine::from_raw(l.to_string());
                    if let Some(LogEvent::TpsSample { tps_5s, tps_1m, tps_5m }) =
                        parse_log_event(&parsed.plain)
                    {
                        self.metrics.record_tps(tps_5s, tps_1m, tps_5m);
                    }
                    self.push_log(parsed);
                }
            }
            Ok(None) => {}
            Err(e) => {
                self.push_log(LogLine::system(format!("[SoulshaleGUI] {e}")));
                self.notify(e, true);
            }
        }
    }

    fn poll_tps_if_due(&mut self) {
        if self.process.state() != ServerState::Running {
            return;
        }
        if self.last_tps_poll.elapsed() < Duration::from_secs(TPS_POLL_INTERVAL_SECS) {
            return;
        }
        self.last_tps_poll = Instant::now();
        self.silent_tps_pending = true;
        let rcon = self.rcon_settings();
        let _ = self.process.send_command("tps", &rcon);
    }

    fn poll_server(&mut self) {
        let mut download_finished = false;
        let mut download_result: Option<Result<PathBuf, String>> = None;
        if let Some(rx) = &self.jdk_download_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    DownloadProgress::Status(s) => self.jdk_download_status = Some(s),
                    DownloadProgress::Bytes { downloaded, total } => {
                        self.jdk_download_progress = Some((downloaded, total));
                    }
                    DownloadProgress::Done(path) => {
                        download_finished = true;
                        download_result = Some(Ok(path));
                    }
                    DownloadProgress::Error(e) => {
                        download_finished = true;
                        download_result = Some(Err(e));
                    }
                }
            }
        }
        if download_finished {
            self.jdk_download_rx = None;
            self.jdk_download_progress = None;
            self.jdk_download_status = None;
            if let Some(res) = download_result {
                match res {
                    Ok(path) => {
                        self.jdks = discover_java_runtimes(&self.working_dir);
                        self.notify(
                            format!("Temurin 25 installed to {}", path.display()),
                            false,
                        );
                    }
                    Err(e) => self.notify(format!("Temurin 25 download failed: {e}"), true),
                }
            }
        }

        if let Some(n) = &self.notice {
            if !n.is_error && n.created_at.elapsed() >= Duration::from_secs(5) {
                self.notice = None;
            }
        }

        if !self.process.state().is_active()
            && self.last_external_scan.elapsed() >= Duration::from_secs(2)
        {
            self.scan_and_attach_external();
        }

        let events = self.process.poll();
        let is_stopping = self.process.state() == ServerState::Stopping;
        for ev in events {
            match ev {
                ProcessEvent::Log(line) => {
                    if let Some(url) = extract_perm_editor_url(&line.plain) {
                        let should_open = self.pending_open_perm_editor;
                        self.perm_editor_url = Some(url.clone());
                        if should_open {
                            self.pending_open_perm_editor = false;
                            open_url_in_browser(&url);
                            self.notify(format!("Opened Permission Editor: {url}"), false);
                        }
                    }
                    let mut suppress_line = false;
                    if let Some(log_ev) = parse_log_event(&line.plain) {
                        match log_ev {
                            LogEvent::ServerReady => {
                                self.process.set_running();
                                self.last_tps_poll = Instant::now()
                                    - Duration::from_secs(TPS_POLL_INTERVAL_SECS - 2);
                                self.notify("Server is online.", false);
                            }
                            LogEvent::PlayerJoined { name, ip, uuid } => {
                                let entry =
                                    self.players.entry(name.clone()).or_insert_with(|| {
                                        PlayerRecord {
                                            name,
                                            ip: None,
                                            uuid: None,
                                            joined_at: Instant::now(),
                                        }
                                    });
                                if ip.is_some() {
                                    entry.ip = ip;
                                }
                                if uuid.is_some() {
                                    entry.uuid = uuid;
                                }
                            }
                            LogEvent::PlayerLeft(name) => {
                                self.players.remove(&name);
                                if self.selected_player.as_deref() == Some(name.as_str()) {
                                    self.selected_player = None;
                                }
                            }
                            LogEvent::PlayerListSnapshot(list) => {
                                let mut next = BTreeMap::new();
                                for name in list {
                                    if let Some(existing) = self.players.remove(&name) {
                                        next.insert(name, existing);
                                    } else {
                                        next.insert(
                                            name.clone(),
                                            PlayerRecord {
                                                name,
                                                ip: None,
                                                uuid: None,
                                                joined_at: Instant::now(),
                                            },
                                        );
                                    }
                                }
                                self.players = next;
                            }
                            LogEvent::TpsSample { tps_5s, tps_1m, tps_5m } => {
                                self.metrics.record_tps(tps_5s, tps_1m, tps_5m);
                                if self.silent_tps_pending {
                                    self.silent_tps_pending = false;
                                    suppress_line = true;
                                }
                            }
                            LogEvent::UpdateAvailable(ver) => {
                                self.update_available = Some(ver);
                            }
                            LogEvent::OpenBukkitFound(count) => {
                                self.openbukkit_found_count = Some(count);
                            }
                            LogEvent::JavaPluginEnabled(name)
                            | LogEvent::RustPluginEnabled(name) => {
                                let exact = name.to_ascii_lowercase();
                                let k = normalize_plugin_key(&name);
                                self.failed_plugins.remove(&exact);
                                self.failed_plugins.remove(&k);
                                self.running_plugins.insert(exact);
                                self.running_plugins.insert(k);
                            }
                            LogEvent::JavaPluginDisabled(name)
                            | LogEvent::RustPluginDisabled(name) => {
                                if !is_stopping {
                                    let exact = name.to_ascii_lowercase();
                                    let k = normalize_plugin_key(&name);
                                    self.running_plugins.remove(&exact);
                                    self.running_plugins.remove(&k);
                                    self.failed_plugins.insert(exact);
                                    self.failed_plugins.insert(k);
                                }
                            }
                        }
                    }
                    if !suppress_line {
                        self.push_log(line);
                    }
                }
                ProcessEvent::Exited(code) => {
                    self.metrics.mark_stopped();
                    self.players.clear();
                    self.running_plugins.clear();
                    self.failed_plugins.clear();
                    self.openbukkit_found_count = None;
                    self.silent_tps_pending = false;
                    self.push_log(LogLine::system(format!(
                        "[SoulshaleGUI] Server stopped (exit: {}).",
                        code.map(|c| c.to_string())
                            .unwrap_or_else(|| "terminated".into())
                    )));
                    let crashed = !self.manual_stop_requested && code != Some(0);
                    if self.process.is_restart_pending() {
                        self.process.clear_restart_pending();
                        self.start_server();
                    } else if crashed && self.launch_cfg.auto_restart_on_crash {
                        self.push_log(LogLine::system(
                            "[SoulshaleGUI] Unexpected exit — auto-restarting...",
                        ));
                        self.start_server();
                    }
                }
            }
        }

        self.poll_tps_if_due();
        self.metrics.sample_if_due(self.process.pid());
    }

    fn draw_top_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, p: Palette) {
        let t = self.t();
        let active = self.process.state().is_active();
        let mut next_folder: Option<PathBuf> = None;

        ui.horizontal(|ui| {
            // Right-side controls first so the left breadcrumb never overflows into them
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                // Theme toggle (icon button)
                let theme_icon = if self.launch_cfg.dark_mode {
                    Icon::Sun
                } else {
                    Icon::Moon
                };
                let theme_tip = if self.launch_cfg.dark_mode {
                    t.theme_light()
                } else {
                    t.theme_dark()
                };
                if icon_only_button(ui, p, true, theme_icon, theme_tip, BTN_H) {
                    self.toggle_theme(ctx);
                }

                // Scalable language selector (built-in + drop-in locales/*.toml)
                let cur_short = self
                    .i18n
                    .active_meta()
                    .map(|m| m.short.clone())
                    .unwrap_or_else(|| "EN".to_string());
                let locales: Vec<(String, String)> = self
                    .i18n
                    .available_locales()
                    .into_iter()
                    .map(|m| (m.code.clone(), format!("{} ({})", m.name, m.short)))
                    .collect();
                let mut chosen_lang: Option<String> = None;
                egui::ComboBox::from_id_salt("lang_combo")
                    .width(74.0)
                    .selected_text(cur_short)
                    .show_ui(ui, |ui| {
                        for (code, label) in &locales {
                            let is_sel = code == self.i18n.active_code();
                            if ui.selectable_label(is_sel, label).clicked() && !is_sel {
                                chosen_lang = Some(code.clone());
                            }
                        }
                    });
                if let Some(code) = chosen_lang {
                    self.set_language(&code);
                }

                if let Some(ref ver) = self.update_available {
                    pill_badge(ui, p.accent_bg, p.accent, p.accent, &format!("Update {ver}"));
                }

                // Switch Folder button
                let switch_clicked = tool_icon_button(
                    ui,
                    p,
                    !active,
                    Icon::Folder,
                    t.btn_switch_folder(),
                    122.0,
                );
                if active {
                    // hint via status bar if needed; disabled button already indicates state
                } else if switch_clicked {
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_directory(&self.working_dir)
                        .pick_folder()
                    {
                        next_folder = Some(dir);
                    }
                }

                // Recent folders dropdown
                egui::ComboBox::from_id_salt("recent_folders_combo")
                    .width(120.0)
                    .selected_text(t.recent_folders())
                    .show_ui(ui, |ui| {
                        if self.recent_folders.is_empty() {
                            ui.label(RichText::new(t.no_recent_folders()).color(p.text_muted));
                        } else {
                            let list = self.recent_folders.clone();
                            for folder in list {
                                let name = folder
                                    .file_name()
                                    .map(|s| s.to_string_lossy().to_string())
                                    .unwrap_or_else(|| folder.display().to_string());
                                let is_cur = folder == self.working_dir;
                                let resp = ui
                                    .add_enabled(!active, egui::SelectableLabel::new(is_cur, name))
                                    .on_hover_text(folder.display().to_string());
                                if resp.clicked() && !is_cur {
                                    next_folder = Some(folder);
                                }
                            }
                        }
                    });

                // Left-aligned truncated folder breadcrumb using remaining space
                ui.with_layout(Layout::left_to_right(egui::Align::Center), |ui| {
                    let (ir, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    draw_icon(ui.painter(), ir, Icon::Folder, p.accent);
                    let display = self.working_dir.display().to_string();
                    ui.add(
                        egui::Label::new(
                            RichText::new(&display)
                                .monospace()
                                .size(12.0)
                                .color(p.text_secondary),
                        )
                        .truncate(),
                    )
                    .on_hover_text(display);
                });
            });
        });

        if let Some(dir) = next_folder {
            self.request_folder_switch(dir);
        }
    }

    fn draw_sidebar(&mut self, ui: &mut egui::Ui, p: Palette) {
        let t = self.t();

        // Brand mark
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), p.accent);
            let c = rect.center();
            let diamond = vec![
                egui::pos2(c.x, c.y - 7.0),
                egui::pos2(c.x + 6.5, c.y),
                egui::pos2(c.x, c.y + 7.0),
                egui::pos2(c.x - 6.5, c.y),
            ];
            painter.add(egui::Shape::convex_polygon(
                diamond,
                Color32::WHITE,
                Stroke::NONE,
            ));

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new("Soulshale")
                        .size(15.0)
                        .strong()
                        .color(p.text_primary),
                );
                ui.label(
                    RichText::new("Control Utility")
                        .size(10.5)
                        .color(p.text_muted),
                );
            });
        });

        ui.add_space(12.0);

        // Compact Status Card
        let (dot_color, status_text) = match self.process.state() {
            ServerState::Running => (p.ok, t.status_running()),
            ServerState::Attached(_) => (p.accent, t.status_attached()),
            ServerState::Starting => (p.warn, t.status_starting()),
            ServerState::Stopping => (p.warn, t.status_stopping()),
            ServerState::Stopped => (p.text_muted, t.status_offline()),
        };

        Frame::NONE
            .fill(p.canvas)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(8.0, 8.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.0, dot_color);
                    ui.label(RichText::new(status_text).strong().color(p.text_primary));
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(":{}", self.server_port_display()))
                                .monospace()
                                .size(11.0)
                                .color(p.text_muted),
                        );
                    });
                });
                ui.add_space(3.0);
                let meta = if let Some(pid) = self.process.pid() {
                    format!(
                        "PID {pid}  •  {}  •  {} {}",
                        format_uptime(self.metrics.uptime_secs()),
                        self.players.len(),
                        t.online_suffix()
                    )
                } else {
                    t.ready_to_start().into()
                };
                ui.add(
                    egui::Label::new(RichText::new(meta).size(11.0).color(p.text_muted)).truncate(),
                );
            });

        ui.add_space(14.0);
        ui.label(
            RichText::new(t.nav_sections())
                .size(10.5)
                .strong()
                .color(p.text_muted),
        );
        ui.add_space(4.0);

        self.nav_item(ui, p, ActiveTab::Overview, Icon::Dashboard, t.nav_overview(), None, None);
        self.nav_item(ui, p, ActiveTab::Console, Icon::Terminal, t.nav_console(), None, None);
        self.nav_item(
            ui,
            p,
            ActiveTab::Players,
            Icon::Users,
            t.nav_players(),
            Some(self.players.len().to_string()),
            None,
        );
        let mut running_n = 0usize;
        let mut failed_n = 0usize;
        for entry in &self.plugins {
            match self.runtime_plugin_state(entry) {
                RuntimePluginState::Running => running_n += 1,
                RuntimePluginState::Failed => failed_n += 1,
                _ => {}
            }
        }
        let plugin_badge_col = if self.process.state().is_active() && failed_n > 0 {
            Some(p.err)
        } else {
            None
        };
        let plugin_badge = if self.process.state().is_active() {
            format!("{running_n}/{}", self.plugins.len())
        } else {
            self.plugins.len().to_string()
        };
        self.nav_item(
            ui,
            p,
            ActiveTab::Plugins,
            Icon::Plug,
            t.nav_plugins(),
            Some(plugin_badge),
            plugin_badge_col,
        );
        self.nav_item(
            ui,
            p,
            ActiveTab::Worlds,
            Icon::Globe,
            t.nav_worlds(),
            Some(self.worlds.len().to_string()),
            None,
        );
        let cfg_badge = if self.config_is_dirty() {
            Some("•".to_string())
        } else {
            None
        };
        let cfg_badge_col = if self.config_is_dirty() {
            Some(p.warn)
        } else {
            None
        };
        self.nav_item(
            ui,
            p,
            ActiveTab::Config,
            Icon::Sliders,
            t.nav_config(),
            cfg_badge,
            cfg_badge_col,
        );

        // Bottom Power Controls — uniform widths & heights
        ui.with_layout(Layout::bottom_up(egui::Align::LEFT), |ui| {
            let active = self.process.state().is_active();
            let external = self.process.state().is_external();
            let full_w = ui.available_width();
            let half_w = (full_w - 8.0) * 0.5;

            if active {
                ui.horizontal(|ui| {
                    if tool_icon_button(ui, p, true, Icon::Restart, t.btn_restart(), half_w) {
                        self.request_restart();
                    }
                    if solid_icon_button(
                        ui,
                        true,
                        Icon::Skull,
                        t.btn_kill(),
                        p.err_bg,
                        p.err,
                        half_w,
                        BTN_H,
                    ) {
                        self.confirm_kill = true;
                    }
                });

                ui.add_space(4.0);
                if solid_icon_button(
                    ui,
                    true,
                    Icon::Stop,
                    if external {
                        t.btn_stop_rcon()
                    } else {
                        t.btn_stop_server()
                    },
                    p.err,
                    Color32::WHITE,
                    full_w,
                    BTN_LG_H,
                ) {
                    self.request_graceful_stop();
                }
            } else if solid_icon_button(
                ui,
                true,
                Icon::Play,
                t.btn_start_server(),
                p.ok,
                Color32::WHITE,
                full_w,
                BTN_LG_H,
            ) {
                self.start_server();
            }

            ui.add_space(6.0);
            ui.label(
                RichText::new(t.power_section())
                    .size(10.5)
                    .strong()
                    .color(p.text_muted),
            );
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn nav_item(
        &mut self,
        ui: &mut egui::Ui,
        p: Palette,
        tab: ActiveTab,
        icon: Icon,
        label: &str,
        badge: Option<String>,
        badge_accent: Option<Color32>,
    ) {
        let selected = self.active_tab == tab;
        let (bg, fg, border) = if selected {
            (p.accent_bg, p.accent, Stroke::new(1.0_f32, p.accent))
        } else {
            (Color32::TRANSPARENT, p.text_secondary, Stroke::NONE)
        };

        let resp = Frame::NONE
            .fill(bg)
            .stroke(border)
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_min_height(18.0);
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(vec2(15.0, 15.0), Sense::hover());
                    draw_icon(ui.painter(), ir, icon, fg);
                    ui.label(RichText::new(label).size(12.8).strong().color(fg));
                    if let Some(b) = badge {
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            let b_col = badge_accent.unwrap_or(p.text_secondary);
                            Frame::NONE
                                .fill(p.control)
                                .stroke(Stroke::new(1.0_f32, badge_accent.unwrap_or(p.border)))
                                .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                                .inner_margin(Margin::symmetric(6, 1))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(b).monospace().size(10.5).color(b_col));
                                });
                        });
                    }
                });
            })
            .response
            .interact(Sense::click());

        if resp.clicked() {
            self.request_tab_switch(tab);
        }
    }

    fn draw_status_bar(&self, ui: &mut egui::Ui, p: Palette) {
        let t = self.t();
        // Clip strictly to status bar rectangle so NO text can ever bleed or overlap
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, CornerRadius::ZERO, p.sidebar);
        ui.set_clip_rect(rect);

        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            let jdk_major = self.effective_jdk_major();
            let (jdk_lbl, jdk_col) = if jdk_major >= 25 {
                (format!("Java {jdk_major} OK"), p.ok)
            } else if jdk_major > 0 {
                (format!("Java {jdk_major} ({})", t.need_java_25()), p.warn)
            } else {
                (t.no_jdk().into(), p.err)
            };
            ui.label(RichText::new(jdk_lbl).size(11.5).strong().color(jdk_col));
            ui.label(RichText::new("|").size(11.0).color(p.border_strong));
            ui.label(
                RichText::new(format!("{} {}", self.logs.len(), t.lines_suffix()))
                    .monospace()
                    .size(11.2)
                    .color(p.text_muted),
            );
            if !self.recent_alerts.is_empty() {
                ui.label(RichText::new("|").size(11.0).color(p.border_strong));
                let has_err = self.recent_alerts.iter().any(|l| l.level == LogLevel::Error);
                let col = if has_err { p.err } else { p.warn };
                ui.label(
                    RichText::new(format!("{} !", self.recent_alerts.len()))
                        .monospace()
                        .size(11.2)
                        .strong()
                        .color(col),
                );
            }

            // Left-aligned truncated status message or workspace path in remaining space
            ui.with_layout(Layout::left_to_right(egui::Align::Center), |ui| {
                if let Some(n) = &self.notice {
                    let col = if n.is_error { p.err } else { p.ok };
                    ui.add(
                        egui::Label::new(
                            RichText::new(&n.message).size(11.5).strong().color(col),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&n.message);
                } else {
                    let dir_str = self.working_dir.display().to_string();
                    ui.add(
                        egui::Label::new(
                            RichText::new(&dir_str).size(11.2).color(p.text_muted),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&dir_str);
                }
            });
        });
    }

    fn handle_drag_and_drop(&mut self, ctx: &egui::Context, p: Palette) {
        let t = self.t();
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovering {
            let screen = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop_overlay"),
            ));
            painter.rect_filled(
                screen,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(15, 23, 42, 190),
            );
            let card = screen.shrink(48.0);
            painter.rect(
                card,
                CornerRadius::same(RADIUS_PANEL),
                p.accent_bg,
                Stroke::new(2.0_f32, p.accent),
                StrokeKind::Inside,
            );
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(card.center().x, card.center().y - 18.0),
                vec2(38.0, 38.0),
            );
            draw_icon(&painter, icon_rect, Icon::Upload, p.accent);
            painter.text(
                egui::pos2(card.center().x, card.center().y + 22.0),
                Align2::CENTER_CENTER,
                t.drop_overlay_title(),
                egui::FontId::proportional(16.0),
                Color32::WHITE,
            );
        }

        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if !dropped.is_empty() {
            let mut installed = 0usize;
            for f in dropped {
                if let Some(path) = f.path {
                    match self.install_plugin_file(&path) {
                        Ok(_) => installed += 1,
                        Err(e) => self.notify(e, true),
                    }
                }
            }
            if installed > 0 {
                self.notify(format!("Installed {installed} dropped plugin(s)"), false);
            }
        }
    }

    fn execute_pending_leave(&mut self, ctx: &egui::Context, action: PendingLeaveAction) {
        match action {
            PendingLeaveAction::SwitchTab(tab) => self.active_tab = tab,
            PendingLeaveAction::SwitchFolder(dir) => self.apply_folder_switch(dir),
            PendingLeaveAction::CloseWindow => {
                self.allow_close_now = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
}

impl eframe::App for SoulshaleApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.applied_dark_mode != self.launch_cfg.dark_mode {
            self.applied_dark_mode = self.launch_cfg.dark_mode;
            apply_palette(ctx, self.palette());
        }

        if self.autostart && !self.autostart_done {
            self.autostart_done = true;
            if !self.process.state().is_active() {
                self.start_server();
            }
        }

        // Intercept window close if Configuration has unsaved edits
        if !self.allow_close_now && ctx.input(|i| i.viewport().close_requested()) && self.config_is_dirty() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.pending_leave = Some(PendingLeaveAction::CloseWindow);
        }

        self.poll_server();

        let refresh = if self.process.state().is_active() {
            Duration::from_millis(120)
        } else {
            Duration::from_millis(400)
        };
        ctx.request_repaint_after(refresh);

        let p = self.palette();
        let t = self.t();

        // Force Kill Confirmation Modal
        if self.confirm_kill {
            egui::Window::new(t.kill_modal_title())
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(t.kill_modal_body());
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if solid_icon_button(
                            ui,
                            true,
                            Icon::Skull,
                            t.kill_modal_confirm(),
                            p.err,
                            Color32::WHITE,
                            146.0,
                            BTN_H,
                        ) {
                            self.manual_stop_requested = true;
                            let _ = self.process.force_kill();
                            self.metrics.mark_stopped();
                            self.players.clear();
                            self.running_plugins.clear();
                            self.failed_plugins.clear();
                            self.push_log(LogLine::system("[SoulshaleGUI] Process terminated."));
                            self.confirm_kill = false;
                        }
                        if tool_icon_button(ui, p, true, Icon::X, t.btn_cancel(), 96.0) {
                            self.confirm_kill = false;
                        }
                    });
                });
        }

        // Unsaved Configuration Changes Guard Modal
        if let Some(pending) = self.pending_leave.clone() {
            egui::Window::new(t.unsaved_modal_title())
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(t.unsaved_modal_body());
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if solid_icon_button(
                            ui,
                            true,
                            Icon::Save,
                            t.btn_save(),
                            p.accent,
                            Color32::WHITE,
                            104.0,
                            BTN_H,
                        ) {
                            match self.save_all_dirty_configs() {
                                Ok(()) => {
                                    self.pending_leave = None;
                                    self.execute_pending_leave(ctx, pending.clone());
                                }
                                Err(e) => {
                                    self.config_status = Some((e.clone(), true));
                                    self.notify(e, true);
                                    self.pending_leave = None;
                                }
                            }
                        }
                        if solid_icon_button(
                            ui,
                            true,
                            Icon::Trash,
                            t.btn_discard(),
                            p.err_bg,
                            p.err,
                            118.0,
                            BTN_H,
                        ) {
                            self.discard_all_dirty_configs();
                            self.pending_leave = None;
                            self.execute_pending_leave(ctx, pending);
                        }
                        if tool_icon_button(ui, p, true, Icon::X, t.btn_stay(), 90.0) {
                            self.pending_leave = None;
                        }
                    });
                });
        }

        // Restore Backup Confirmation Modal
        if let Some((idx, world_name)) = self.pending_restore_backup.clone() {
            let fname = self
                .backups
                .get(idx)
                .map(|b| b.file_name.clone())
                .unwrap_or_default();
            egui::Window::new(t.restore_modal_title())
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(RichText::new(format!("{fname} -> {world_name}")).strong().monospace());
                    ui.add_space(4.0);
                    ui.label(t.restore_modal_body());
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if solid_icon_button(
                            ui,
                            !self.process.state().is_active(),
                            Icon::Undo,
                            t.btn_restore(),
                            p.warn,
                            Color32::BLACK,
                            120.0,
                            BTN_H,
                        ) {
                            if let Some(b) = self.backups.get(idx) {
                                match crate::config::worlds::restore_world_backup(
                                    &self.working_dir,
                                    &b.path,
                                    &world_name,
                                ) {
                                    Ok(aside) => {
                                        self.worlds = scan_worlds(&self.working_dir);
                                        self.backups = scan_backups(&self.working_dir);
                                        let note = match aside {
                                            Some(p) => format!(
                                                "Restored {world_name} (previous saved to {})",
                                                p.file_name()
                                                    .map(|s| s.to_string_lossy().to_string())
                                                    .unwrap_or_default()
                                            ),
                                            None => format!("Restored {world_name}"),
                                        };
                                        self.notify(note, false);
                                    }
                                    Err(e) => self.notify(format!("Restore failed: {e}"), true),
                                }
                            }
                            self.pending_restore_backup = None;
                        }
                        if tool_icon_button(ui, p, true, Icon::X, t.btn_cancel(), 90.0) {
                            self.pending_restore_backup = None;
                        }
                    });
                });
        }

        // Fixed Bottom Status Bar (strictly clipped, opaque fill, zero overlap!)
        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(28.0)
            .frame(
                Frame::NONE
                    .fill(p.sidebar)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .inner_margin(Margin::symmetric(12, 4)),
            )
            .show(ctx, |ui| {
                self.draw_status_bar(ui, p);
            });

        // Fixed Left Sidebar
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(228.0)
            .frame(
                Frame::NONE
                    .fill(p.sidebar)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .inner_margin(Margin::same(12)),
            )
            .show(ctx, |ui| {
                self.draw_sidebar(ui, p);
            });

        // Fixed Top Header Bar (folder breadcrumb, recent folders, EN/VI, theme)
        egui::TopBottomPanel::top("top_header")
            .exact_height(44.0)
            .frame(
                Frame::NONE
                    .fill(p.surface)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .inner_margin(Margin::symmetric(14, 7)),
            )
            .show(ctx, |ui| {
                self.draw_top_bar(ctx, ui, p);
            });

        // Pinned Console Command Input Bar
        if self.active_tab == ActiveTab::Console {
            egui::TopBottomPanel::bottom("console_command_bar")
                .frame(
                    Frame::NONE
                        .fill(p.surface)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .inner_margin(Margin::symmetric(14, 8)),
                )
                .show(ctx, |ui| {
                    tab_console::show_command_bar(self, ui);
                });
        }

        // Main Workspace
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(p.canvas).inner_margin(Margin::same(16)))
            .show(ctx, |ui| match self.active_tab {
                ActiveTab::Overview => tab_overview::show(self, ui),
                ActiveTab::Console => tab_console::show(self, ui),
                ActiveTab::Players => tab_players::show(self, ui),
                ActiveTab::Plugins => tab_plugins::show(self, ui),
                ActiveTab::Worlds => tab_worlds::show(self, ui),
                ActiveTab::Config => tab_config::show(self, ui),
            });

        // Global Drag-and-Drop plugin installer overlay
        self.handle_drag_and_drop(ctx, p);
    }
}

pub fn matches_log_filter(filter: LogFilter, level: LogLevel) -> bool {
    match filter {
        LogFilter::All => true,
        LogFilter::Info => matches!(level, LogLevel::Info | LogLevel::System),
        LogFilter::Warn => level == LogLevel::Warn,
        LogFilter::Error => level == LogLevel::Error,
    }
}

pub fn normalize_plugin_key(name: &str) -> String {
    let base = name
        .trim()
        .trim_end_matches(".jar")
        .trim_end_matches(".disabled");
    let mut out = String::new();
    for ch in base.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch == '-' || ch == '_' || ch == '.' || ch == ' ' {
            break;
        }
    }
    if out.is_empty() {
        base.to_ascii_lowercase()
    } else {
        out
    }
}

fn plugin_keys_match(file_key: &str, runtime_key: &str) -> bool {
    file_key == runtime_key
        || file_key.starts_with(runtime_key)
        || runtime_key.starts_with(file_key)
}

/// Extracts a PermCore Web Editor URL (`http(s)://.../?token=...`) from a console log line.
pub fn extract_perm_editor_url(plain: &str) -> Option<String> {
    let start = plain
        .find("http://")
        .or_else(|| plain.find("https://"))?;
    let rest = &plain[start..];
    let end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '"' | '\'' | '>'))
        .unwrap_or(rest.len());
    let candidate = &rest[..end];
    if candidate.contains("token=") {
        Some(candidate.to_owned())
    } else {
        None
    }
}

fn build_locale_catalog(working_dir: &Path, initial_code: &str) -> LocaleCatalog {
    let server_locales = working_dir.join("locales");
    let exe_locales = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("locales")));
    let mut dirs: Vec<&Path> = Vec::new();
    if let Some(ref el) = exe_locales {
        dirs.push(el.as_path());
    }
    dirs.push(server_locales.as_path());
    LocaleCatalog::load_with_dirs(&dirs, initial_code)
}

fn open_url_in_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(test)]
mod perm_editor_tests {
    use super::extract_perm_editor_url;

    #[test]
    fn extracts_permcore_web_editor_token_url() {
        let line = "[11:22:30] [Server thread/INFO]: [permcore] Web Editor ready: http://127.0.0.1:8780/?token=abc123_XYZ-9";
        assert_eq!(
            extract_perm_editor_url(line).as_deref(),
            Some("http://127.0.0.1:8780/?token=abc123_XYZ-9")
        );
        assert_eq!(
            extract_perm_editor_url("[permcore] Web Editor: http://127.0.0.1:8780"),
            None
        );
    }
}
