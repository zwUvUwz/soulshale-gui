use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use toml_edit::{DocumentMut, Item};

const BUILTIN_EN: &str = include_str!("../locales/en.toml");
const BUILTIN_VI: &str = include_str!("../locales/vi.toml");

#[derive(Debug, Clone)]
pub struct LocaleMeta {
    pub code: String,
    pub name: String,
    pub short: String,
}

#[derive(Debug, Clone)]
pub struct LocalePack {
    pub meta: LocaleMeta,
    strings: BTreeMap<String, String>,
}

/// Extensible TOML-backed localization catalog.
///
/// Built-in locales (`en`, `vi`) are embedded directly into the single binary via `include_str!`.
/// Additional community or user locales can be dropped as `*.toml` files into:
/// - `<server_dir>/locales/`
/// - `<exe_dir>/locales/`
///
/// Missing keys automatically fall back to `en` (and finally to the key name), so partial
/// translations never crash or render blank labels.
#[derive(Debug, Clone)]
pub struct LocaleCatalog {
    packs: BTreeMap<String, LocalePack>,
    active: String,
    active_snapshot: I18n,
}

impl Default for LocaleCatalog {
    fn default() -> Self {
        Self::with_builtins()
    }
}

impl LocaleCatalog {
    pub fn with_builtins() -> Self {
        let mut packs = BTreeMap::new();
        for (fallback_code, raw) in [("en", BUILTIN_EN), ("vi", BUILTIN_VI)] {
            if let Ok(pack) = parse_locale_toml(raw, fallback_code) {
                packs.insert(pack.meta.code.clone(), pack);
            }
        }
        let mut catalog = Self {
            packs,
            active: "en".to_string(),
            active_snapshot: I18n::empty(),
        };
        catalog.rebuild_snapshot();
        catalog
    }

    /// Build catalog with embedded locales plus optional drop-in `*.toml` files from disk.
    pub fn load_with_dirs(dirs: &[&Path], initial_code: &str) -> Self {
        let mut catalog = Self::with_builtins();
        for dir in dirs {
            catalog.load_dir(dir);
        }
        catalog.set_language(initial_code);
        catalog
    }

    /// Load or override locale packs from all `*.toml` files in `dir`.
    pub fn load_dir(&mut self, dir: &Path) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|s| s.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
            })
            .collect();
        paths.sort();

        for path in paths {
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            let fallback_code = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("custom")
                .to_ascii_lowercase();
            let Ok(incoming) = parse_locale_toml(&raw, &fallback_code) else {
                continue;
            };
            let code = incoming.meta.code.clone();
            if let Some(existing) = self.packs.get_mut(&code) {
                // Override matching keys while preserving unspecified built-in strings
                existing.meta = incoming.meta;
                for (k, v) in incoming.strings {
                    existing.strings.insert(k, v);
                }
            } else {
                self.packs.insert(code, incoming);
            }
        }
        self.rebuild_snapshot();
    }

    fn rebuild_snapshot(&mut self) {
        let mut merged = self
            .packs
            .get("en")
            .map(|p| p.strings.clone())
            .unwrap_or_default();
        if let Some(active_pack) = self.packs.get(&self.active) {
            for (k, v) in &active_pack.strings {
                merged.insert(k.clone(), v.clone());
            }
        }
        self.active_snapshot = I18n {
            strings: Arc::new(merged),
        };
    }

    pub fn normalize_code(&self, raw: &str) -> String {
        let lower = raw.trim().to_ascii_lowercase().replace('_', "-");
        if self.packs.contains_key(&lower) {
            return lower;
        }
        if let Some((prefix, _)) = lower.split_once('-') {
            if self.packs.contains_key(prefix) {
                return prefix.to_string();
            }
        }
        "en".to_string()
    }

    pub fn set_language(&mut self, code: &str) {
        self.active = self.normalize_code(code);
        self.rebuild_snapshot();
    }

    pub fn active_code(&self) -> &str {
        &self.active
    }

    pub fn active_meta(&self) -> Option<&LocaleMeta> {
        self.packs
            .get(&self.active)
            .or_else(|| self.packs.get("en"))
            .map(|p| &p.meta)
    }

    pub fn available_locales(&self) -> Vec<&LocaleMeta> {
        let mut list: Vec<_> = self.packs.values().map(|p| &p.meta).collect();
        list.sort_by(|a, b| {
            let a_en = a.code != "en";
            let b_en = b.code != "en";
            a_en.cmp(&b_en).then_with(|| a.code.cmp(&b.code))
        });
        list
    }

    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.active_snapshot
            .strings
            .get(key)
            .map(|s| s.as_str())
            .unwrap_or(key)
    }

    /// Cheap `Arc`-cloned snapshot handle — does NOT borrow `self` or `SoulshaleApp`.
    pub fn view(&self) -> I18n {
        self.active_snapshot.clone()
    }
}

pub fn parse_locale_toml(raw: &str, fallback_code: &str) -> Result<LocalePack, String> {
    let doc = raw
        .parse::<DocumentMut>()
        .map_err(|e| format!("Invalid locale TOML: {e}"))?;

    let meta_tbl = doc.get("meta").and_then(|v| v.as_table());
    let code = meta_tbl
        .and_then(|m| m.get("code"))
        .and_then(|v| v.as_str())
        .unwrap_or(fallback_code)
        .trim()
        .to_ascii_lowercase();
    let name = meta_tbl
        .and_then(|m| m.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or(&code)
        .trim()
        .to_string();
    let short = meta_tbl
        .and_then(|m| m.get("short"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| code.to_ascii_uppercase());

    let mut strings = BTreeMap::new();
    for (section_key, item) in doc.iter() {
        if section_key == "meta" {
            continue;
        }
        flatten_item(section_key, item, &mut strings);
    }

    Ok(LocalePack {
        meta: LocaleMeta { code, name, short },
        strings,
    })
}

fn flatten_item(prefix: &str, item: &Item, out: &mut BTreeMap<String, String>) {
    match item {
        Item::Value(v) => {
            if let Some(s) = v.as_str() {
                out.insert(prefix.to_string(), s.to_string());
            }
        }
        Item::Table(tbl) => {
            for (k, child) in tbl.iter() {
                let full = format!("{prefix}.{k}");
                flatten_item(&full, child, out);
            }
        }
        _ => {}
    }
}

/// Cheap `Arc`-backed localization handle decoupled from `SoulshaleApp` borrows.
#[derive(Debug, Clone)]
pub struct I18n {
    strings: Arc<BTreeMap<String, String>>,
}

impl I18n {
    fn empty() -> Self {
        Self {
            strings: Arc::new(BTreeMap::new()),
        }
    }

    pub fn tr<'a>(&'a self, key: &'static str) -> &'a str {
        self.strings
            .get(key)
            .map(|s| s.as_str())
            .unwrap_or(key)
    }

    // --- Navigation & Shell ---
    pub fn nav_sections(&self) -> &str { self.tr("nav.sections") }
    pub fn nav_overview(&self) -> &str { self.tr("nav.overview") }
    pub fn nav_console(&self) -> &str { self.tr("nav.console") }
    pub fn nav_players(&self) -> &str { self.tr("nav.players") }
    pub fn nav_plugins(&self) -> &str { self.tr("nav.plugins") }
    pub fn nav_worlds(&self) -> &str { self.tr("nav.worlds") }
    pub fn nav_config(&self) -> &str { self.tr("nav.config") }
    pub fn power_section(&self) -> &str { self.tr("nav.power") }

    // --- Buttons & Shell Actions ---
    pub fn btn_start_server(&self) -> &str { self.tr("btn.start_server") }
    pub fn btn_stop_server(&self) -> &str { self.tr("btn.stop_server") }
    pub fn btn_stop_rcon(&self) -> &str { self.tr("btn.stop_rcon") }
    pub fn btn_restart(&self) -> &str { self.tr("btn.restart") }
    pub fn btn_kill(&self) -> &str { self.tr("btn.kill") }
    pub fn btn_switch_folder(&self) -> &str { self.tr("btn.switch_folder") }
    pub fn recent_folders(&self) -> &str { self.tr("btn.recent_folders") }
    pub fn no_recent_folders(&self) -> &str { self.tr("btn.no_recent_folders") }
    pub fn switch_folder_disabled_tip(&self) -> &str { self.tr("btn.switch_folder_disabled_tip") }
    pub fn theme_light(&self) -> &str { self.tr("btn.theme_light") }
    pub fn theme_dark(&self) -> &str { self.tr("btn.theme_dark") }
    pub fn btn_cancel(&self) -> &str { self.tr("btn.cancel") }
    pub fn btn_save(&self) -> &str { self.tr("btn.save") }
    pub fn btn_discard(&self) -> &str { self.tr("btn.discard") }
    pub fn btn_stay(&self) -> &str { self.tr("btn.stay") }
    pub fn btn_refresh(&self) -> &str { self.tr("btn.refresh") }
    pub fn btn_open_folder(&self) -> &str { self.tr("btn.open_folder") }
    pub fn btn_close(&self) -> &str { self.tr("btn.close") }
    pub fn btn_send(&self) -> &str { self.tr("btn.send") }
    pub fn btn_delete(&self) -> &str { self.tr("btn.delete") }
    pub fn btn_restore(&self) -> &str { self.tr("btn.restore") }
    pub fn btn_enable(&self) -> &str { self.tr("btn.enable") }
    pub fn btn_disable(&self) -> &str { self.tr("btn.disable") }
    pub fn btn_reload(&self) -> &str { self.tr("btn.reload") }
    pub fn btn_load(&self) -> &str { self.tr("btn.load") }
    pub fn btn_copy(&self) -> &str { self.tr("btn.copy") }
    pub fn btn_export(&self) -> &str { self.tr("btn.export") }
    pub fn btn_clear(&self) -> &str { self.tr("btn.clear") }
    pub fn unsaved_badge(&self) -> &str { self.tr("btn.unsaved") }

    // --- Status ---
    pub fn status_running(&self) -> &str { self.tr("status.running") }
    pub fn status_attached(&self) -> &str { self.tr("status.attached") }
    pub fn status_starting(&self) -> &str { self.tr("status.starting") }
    pub fn status_stopping(&self) -> &str { self.tr("status.stopping") }
    pub fn status_offline(&self) -> &str { self.tr("status.offline") }
    pub fn ready_to_start(&self) -> &str { self.tr("status.ready_to_start") }
    pub fn online_suffix(&self) -> &str { self.tr("status.online_suffix") }
    pub fn lines_suffix(&self) -> &str { self.tr("status.lines_suffix") }
    pub fn no_jdk(&self) -> &str { self.tr("status.no_jdk") }
    pub fn need_java_25(&self) -> &str { self.tr("status.need_java_25") }

    // --- Modals ---
    pub fn kill_modal_title(&self) -> &str { self.tr("modal.kill_title") }
    pub fn kill_modal_body(&self) -> &str { self.tr("modal.kill_body") }
    pub fn kill_modal_confirm(&self) -> &str { self.tr("modal.kill_confirm") }
    pub fn unsaved_modal_title(&self) -> &str { self.tr("modal.unsaved_title") }
    pub fn unsaved_modal_body(&self) -> &str { self.tr("modal.unsaved_body") }
    pub fn drop_overlay_title(&self) -> &str { self.tr("modal.drop_overlay_title") }

    // --- Overview ---
    pub fn overview_title(&self) -> &str { self.tr("overview.title") }
    pub fn overview_subtitle(&self) -> &str { self.tr("overview.subtitle") }
    pub fn kpi_status(&self) -> &str { self.tr("overview.kpi_status") }
    pub fn kpi_tps(&self) -> &str { self.tr("overview.kpi_tps") }
    pub fn kpi_cpu(&self) -> &str { self.tr("overview.kpi_cpu") }
    pub fn kpi_memory(&self) -> &str { self.tr("overview.kpi_memory") }
    pub fn kpi_players(&self) -> &str { self.tr("overview.kpi_players") }
    pub fn quick_actions(&self) -> &str { self.tr("overview.quick_actions") }
    pub fn qa_save_all(&self) -> &str { self.tr("overview.qa_save_all") }
    pub fn qa_backup_world(&self) -> &str { self.tr("overview.qa_backup_world") }
    pub fn qa_open_server(&self) -> &str { self.tr("overview.qa_open_server") }
    pub fn qa_open_plugins(&self) -> &str { self.tr("overview.qa_open_plugins") }
    pub fn qa_perm_editor(&self) -> &str { self.tr("overview.qa_perm_editor") }
    pub fn server_info(&self) -> &str { self.tr("overview.server_info") }
    pub fn info_binary(&self) -> &str { self.tr("overview.info_binary") }
    pub fn info_port(&self) -> &str { self.tr("overview.info_port") }
    pub fn info_profile(&self) -> &str { self.tr("overview.info_profile") }
    pub fn info_runtime(&self) -> &str { self.tr("overview.info_runtime") }
    pub fn info_plugins(&self) -> &str { self.tr("overview.info_plugins") }
    pub fn info_worlds(&self) -> &str { self.tr("overview.info_worlds") }
    pub fn recent_alerts(&self) -> &str { self.tr("overview.recent_alerts") }
    pub fn no_alerts(&self) -> &str { self.tr("overview.no_alerts") }
    pub fn view_in_console(&self) -> &str { self.tr("overview.view_in_console") }

    // --- Console ---
    pub fn filter_all(&self) -> &str { self.tr("console.filter_all") }
    pub fn filter_info(&self) -> &str { self.tr("console.filter_info") }
    pub fn filter_warn(&self) -> &str { self.tr("console.filter_warn") }
    pub fn filter_error(&self) -> &str { self.tr("console.filter_error") }
    pub fn search_logs_hint(&self) -> &str { self.tr("console.search_hint") }
    pub fn auto_scroll(&self) -> &str { self.tr("console.auto_scroll") }
    pub fn show_graphs(&self) -> &str { self.tr("console.show_graphs") }
    pub fn cmd_hint(&self) -> &str { self.tr("console.cmd_hint") }
    pub fn tab_suggestions(&self) -> &str { self.tr("console.tab_suggestions") }
    pub fn quick_label(&self) -> &str { self.tr("console.quick_label") }

    // --- Players ---
    pub fn players_title(&self) -> &str { self.tr("players.title") }
    pub fn players_refresh(&self) -> &str { self.tr("players.refresh") }
    pub fn players_search_hint(&self) -> &str { self.tr("players.search_hint") }
    pub fn players_empty(&self) -> &str { self.tr("players.empty") }
    pub fn players_select_prompt(&self) -> &str { self.tr("players.select_prompt") }
    pub fn section_moderation(&self) -> &str { self.tr("players.section_moderation") }
    pub fn section_gamemode(&self) -> &str { self.tr("players.section_gamemode") }
    pub fn section_whisper(&self) -> &str { self.tr("players.section_whisper") }
    pub fn section_kick(&self) -> &str { self.tr("players.section_kick") }
    pub fn section_teleport(&self) -> &str { self.tr("players.section_teleport") }
    pub fn btn_grant_op(&self) -> &str { self.tr("players.btn_grant_op") }
    pub fn btn_revoke_op(&self) -> &str { self.tr("players.btn_revoke_op") }
    pub fn btn_ban(&self) -> &str { self.tr("players.btn_ban") }
    pub fn btn_kick(&self) -> &str { self.tr("players.btn_kick") }
    pub fn btn_tp(&self) -> &str { self.tr("players.btn_tp") }

    // --- Plugins ---
    pub fn plugins_title(&self) -> &str { self.tr("plugins.title") }
    pub fn plugins_search_hint(&self) -> &str { self.tr("plugins.search_hint") }
    pub fn plugins_install(&self) -> &str { self.tr("plugins.install") }
    pub fn plugins_install_load(&self) -> &str { self.tr("plugins.install_load") }
    pub fn plugins_reload_all(&self) -> &str { self.tr("plugins.reload_all") }
    pub fn plugins_load_new(&self) -> &str { self.tr("plugins.load_new") }
    pub fn plugins_perm_editor(&self) -> &str { self.tr("plugins.perm_editor") }
    pub fn plugins_rescan(&self) -> &str { self.tr("plugins.rescan") }
    pub fn plugins_filter_errors(&self) -> &str { self.tr("plugins.filter_errors") }
    pub fn plugins_detail_empty(&self) -> &str { self.tr("plugins.detail_empty") }
    pub fn plugins_drop_hint(&self) -> &str { self.tr("plugins.drop_hint") }
    pub fn plugins_recent_logs(&self) -> &str { self.tr("plugins.recent_logs") }
    pub fn plugins_no_logs(&self) -> &str { self.tr("plugins.no_logs") }
    pub fn plugins_open_data(&self) -> &str { self.tr("plugins.open_data") }
    pub fn plugins_offline_notice(&self) -> &str { self.tr("plugins.offline_notice") }

    // --- Worlds & Backups ---
    pub fn worlds_title(&self) -> &str { self.tr("worlds.title") }
    pub fn worlds_save_all(&self) -> &str { self.tr("worlds.save_all") }
    pub fn worlds_list_cmd(&self) -> &str { self.tr("worlds.list_cmd") }
    pub fn worlds_list_header(&self) -> &str { self.tr("worlds.list_header") }
    pub fn backups_header(&self) -> &str { self.tr("worlds.backups_header") }
    pub fn btn_backup_tar(&self) -> &str { self.tr("worlds.btn_backup") }
    pub fn restore_modal_title(&self) -> &str { self.tr("worlds.restore_title") }
    pub fn restore_modal_body(&self) -> &str { self.tr("worlds.restore_body") }
    pub fn restore_running_warn(&self) -> &str { self.tr("worlds.restore_running_warn") }
    pub fn pregen_header(&self) -> &str { self.tr("worlds.pregen_header") }

    // --- Configuration ---
    pub fn config_title(&self) -> &str { self.tr("config.title") }
    pub fn config_reload_disk(&self) -> &str { self.tr("config.reload_disk") }
    pub fn config_tab_launch(&self) -> &str { self.tr("config.tab_launch") }
    pub fn config_tab_props(&self) -> &str { self.tr("config.tab_props") }
    pub fn config_tab_toml(&self) -> &str { self.tr("config.tab_toml") }
    pub fn config_search_hint(&self) -> &str { self.tr("config.search_hint") }
    pub fn config_mode_form(&self) -> &str { self.tr("config.mode_form") }
    pub fn config_mode_raw(&self) -> &str { self.tr("config.mode_raw") }
    pub fn config_group_network(&self) -> &str { self.tr("config.group_network") }
    pub fn config_group_gameplay(&self) -> &str { self.tr("config.group_gameplay") }
    pub fn config_group_world(&self) -> &str { self.tr("config.group_world") }
    pub fn config_group_rcon(&self) -> &str { self.tr("config.group_rcon") }
    pub fn config_group_java(&self) -> &str { self.tr("config.group_java") }
    pub fn config_group_launch(&self) -> &str { self.tr("config.group_launch") }
    pub fn config_save_launch(&self) -> &str { self.tr("config.save_launch") }
    pub fn config_save_props(&self) -> &str { self.tr("config.save_props") }
    pub fn config_save_toml(&self) -> &str { self.tr("config.save_toml") }
    pub fn config_unsaved_banner(&self) -> &str { self.tr("config.unsaved_banner") }
    pub fn config_fix_errors(&self) -> &str { self.tr("config.fix_errors") }
    pub fn config_rcon_show(&self) -> &str { self.tr("config.rcon_show") }
    pub fn config_rcon_hide(&self) -> &str { self.tr("config.rcon_hide") }
    pub fn config_rcon_empty_hint(&self) -> &str { self.tr("config.rcon_empty_hint") }
    pub fn config_err_port(&self) -> &str { self.tr("config.err_port") }
    pub fn config_err_pos_int(&self) -> &str { self.tr("config.err_pos_int") }
    pub fn config_err_distance(&self) -> &str { self.tr("config.err_distance") }
    pub fn config_err_empty(&self) -> &str { self.tr("config.err_empty") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_en_and_vi_have_exact_key_parity() {
        let catalog = LocaleCatalog::with_builtins();
        let en = catalog.packs.get("en").expect("en builtin");
        let vi = catalog.packs.get("vi").expect("vi builtin");

        for (k, v) in &en.strings {
            assert!(!v.trim().is_empty(), "empty en key: {k}");
            let vi_val = vi
                .strings
                .get(k)
                .unwrap_or_else(|| panic!("missing key in vi.toml: {k}"));
            assert!(!vi_val.trim().is_empty(), "empty vi key: {k}");
        }
        for k in vi.strings.keys() {
            assert!(
                en.strings.contains_key(k),
                "extra key in vi.toml not in en.toml: {k}"
            );
        }
    }

    #[test]
    fn external_drop_in_locale_loads_and_falls_back_to_en() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let ja_toml = r#"
[meta]
code = "ja"
name = "日本語"
short = "JA"

[nav]
overview = "概要"
"#;
        fs::write(tmp.path().join("ja.toml"), ja_toml).unwrap();

        let catalog = LocaleCatalog::load_with_dirs(&[tmp.path()], "ja");
        assert_eq!(catalog.active_code(), "ja");
        assert_eq!(catalog.view().nav_overview(), "概要");
        // Missing keys automatically fall back to English
        assert_eq!(catalog.view().nav_console(), "Console");
        assert!(catalog
            .available_locales()
            .iter()
            .any(|m| m.code == "ja" && m.name == "日本語"));
    }

    #[test]
    fn locale_override_merges_into_builtin_language() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let override_vi = r#"
[meta]
code = "vi"
name = "Tiếng Việt"
short = "VI"

[nav]
overview = "Bảng chính"
"#;
        fs::write(tmp.path().join("vi.toml"), override_vi).unwrap();

        let catalog = LocaleCatalog::load_with_dirs(&[tmp.path()], "vi-VN");
        assert_eq!(catalog.active_code(), "vi");
        assert_eq!(catalog.view().nav_overview(), "Bảng chính");
        // Unspecified keys stay from built-in vi.toml
        assert_eq!(catalog.view().nav_console(), "Bảng điều khiển");
    }
}
