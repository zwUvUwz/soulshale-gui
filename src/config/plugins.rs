use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use toml_edit::DocumentMut;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginKind {
    Java,
    RustNative,
    Wasm,
}

impl PluginKind {
    pub fn label(self) -> &'static str {
        match self {
            PluginKind::Java => "Java",
            PluginKind::RustNative => "Rust",
            PluginKind::Wasm => "WASM",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PluginEntry {
    /// Real plugin name (from `plugin.yml`/`paper-plugin.yml` for JARs, `plugin.toml` for Rust, or filename fallback)
    pub name: String,
    /// Optional plugin version parsed from manifest
    pub version: Option<String>,
    /// Actual file or folder name on disk (e.g. `MyWorldsStandalone-1.0.0.jar`)
    pub file_name: String,
    pub kind: PluginKind,
    /// Enabled on disk (not renamed to `.disabled` and not parked in `disabled-plugins.txt`)
    pub enabled: bool,
    /// Disabled via Soulshale's `plugins/openbukkit/disabled-plugins.txt`
    pub parked_disabled: bool,
    pub toggle_path: PathBuf,
    pub size_bytes: u64,
}

/// Read `plugins/openbukkit/disabled-plugins.txt` (lowercase plugin names disabled via `soulshale plugins disable`).
pub fn read_parked_disabled_plugins(plugins_dir: &Path) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    let path = plugins_dir.join("openbukkit").join("disabled-plugins.txt");
    if let Ok(content) = fs::read_to_string(path) {
        for line in content.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() && !trimmed.starts_with('#') {
                set.insert(trimmed.to_ascii_lowercase());
            }
        }
    }
    set
}

/// Scan `<working_dir>/plugins` for Java (.jar), Soulshale Rust native (plugin.toml), and WASM (.wasm) plugins.
pub fn scan_plugins(plugins_dir: &Path) -> Vec<PluginEntry> {
    let mut results = Vec::new();
    let Ok(entries) = fs::read_dir(plugins_dir) else {
        return results;
    };
    let parked = read_parked_disabled_plugins(plugins_dir);

    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = entry.file_name().to_string_lossy().to_string();

        if path.is_file() {
            if let Some(plugin) = classify_plugin_file(&path, &file_name, &parked) {
                results.push(plugin);
            }
        } else if path.is_dir() && !file_name.starts_with('.') {
            let manifest = path.join("plugin.toml");
            let manifest_disabled = path.join("plugin.toml.disabled");
            if manifest.is_file() || manifest_disabled.is_file() {
                let enabled = manifest.is_file();
                let toggle_path = if enabled { manifest } else { manifest_disabled };
                let (name, version) = read_rust_manifest(&toggle_path, &file_name);
                let size_bytes = find_native_binary_size(&path);
                results.push(PluginEntry {
                    name,
                    version,
                    file_name: file_name.clone(),
                    kind: PluginKind::RustNative,
                    enabled,
                    parked_disabled: false,
                    toggle_path,
                    size_bytes,
                });
            }

            if file_name.eq_ignore_ascii_case("wasm") {
                if let Ok(wasm_entries) = fs::read_dir(&path) {
                    for we in wasm_entries.flatten() {
                        let wp = we.path();
                        if wp.is_file() {
                            let wn = we.file_name().to_string_lossy().to_string();
                            if let Some(p) = classify_wasm_file(&wp, &wn) {
                                results.push(p);
                            }
                        }
                    }
                }
            }
        }
    }

    results.sort_by(|a, b| {
        (a.kind as u8)
            .cmp(&(b.kind as u8))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    results
}

fn classify_plugin_file(
    path: &Path,
    file_name: &str,
    parked: &BTreeSet<String>,
) -> Option<PluginEntry> {
    let lower = file_name.to_ascii_lowercase();
    let size_bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);

    if lower.ends_with(".jar") || lower.ends_with(".jar.disabled") {
        let file_enabled = lower.ends_with(".jar");
        let fallback_name = if file_enabled {
            file_name[..file_name.len() - 4].to_string()
        } else {
            file_name[..file_name.len() - ".jar.disabled".len()].to_string()
        };
        let (name, version) = read_jar_plugin_meta(path).unwrap_or((fallback_name, None));
        let parked_disabled = parked.contains(&name.to_ascii_lowercase());
        Some(PluginEntry {
            name,
            version,
            file_name: file_name.to_string(),
            kind: PluginKind::Java,
            enabled: file_enabled && !parked_disabled,
            parked_disabled,
            toggle_path: path.to_path_buf(),
            size_bytes,
        })
    } else {
        classify_wasm_file(path, file_name)
    }
}

fn classify_wasm_file(path: &Path, file_name: &str) -> Option<PluginEntry> {
    let lower = file_name.to_ascii_lowercase();
    let size_bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if lower.ends_with(".wasm") {
        Some(PluginEntry {
            name: file_name[..file_name.len() - ".wasm".len()].to_string(),
            version: None,
            file_name: file_name.to_string(),
            kind: PluginKind::Wasm,
            enabled: true,
            parked_disabled: false,
            toggle_path: path.to_path_buf(),
            size_bytes,
        })
    } else if lower.ends_with(".wasm.disabled") {
        Some(PluginEntry {
            name: file_name[..file_name.len() - ".wasm.disabled".len()].to_string(),
            version: None,
            file_name: file_name.to_string(),
            kind: PluginKind::Wasm,
            enabled: false,
            parked_disabled: false,
            toggle_path: path.to_path_buf(),
            size_bytes,
        })
    } else {
        None
    }
}

/// Extract exact Bukkit/Paper `name` and `version` from `paper-plugin.yml` or `plugin.yml` inside a JAR.
pub fn read_jar_plugin_meta(jar_path: &Path) -> Option<(String, Option<String>)> {
    let file = File::open(jar_path).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;

    for entry_name in ["paper-plugin.yml", "plugin.yml"] {
        if let Ok(mut entry) = archive.by_name(entry_name) {
            let mut content = String::new();
            if entry.read_to_string(&mut content).is_ok() {
                if let Some((name, version)) = parse_plugin_yml_meta(&content) {
                    return Some((name, version));
                }
            }
        }
    }
    None
}

/// Parse top-level `name:` and `version:` fields from a Bukkit `plugin.yml` / `paper-plugin.yml`.
pub fn parse_plugin_yml_meta(yaml: &str) -> Option<(String, Option<String>)> {
    let mut name: Option<String> = None;
    let mut version: Option<String> = None;

    for raw in yaml.lines() {
        // Only inspect top-level keys (no leading indentation)
        if raw.starts_with(' ') || raw.starts_with('\t') {
            continue;
        }
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("name:") {
            let val = clean_yaml_scalar(rest);
            if !val.is_empty() {
                name = Some(val);
            }
        } else if let Some(rest) = line.strip_prefix("version:") {
            let val = clean_yaml_scalar(rest);
            if !val.is_empty() {
                version = Some(val);
            }
        }
        if name.is_some() && version.is_some() {
            break;
        }
    }

    name.map(|n| (n, version))
}

fn clean_yaml_scalar(raw: &str) -> String {
    let without_comment = raw.split(" #").next().unwrap_or(raw).trim();
    without_comment
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_string()
}

fn read_rust_manifest(toml_path: &Path, fallback: &str) -> (String, Option<String>) {
    let Ok(raw) = fs::read_to_string(toml_path) else {
        return (fallback.to_string(), None);
    };
    let Ok(doc) = raw.parse::<DocumentMut>() else {
        return (fallback.to_string(), None);
    };
    let name = doc
        .get("id")
        .or_else(|| doc.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or(fallback)
        .to_string();
    let version = doc
        .get("version")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    (name, version)
}

fn find_native_binary_size(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        if name.ends_with(".dll") || name.ends_with(".so") || name.ends_with(".dylib") {
            total += e.metadata().map(|m| m.len()).unwrap_or(0);
        }
    }
    total
}

/// Offline toggle: rename `<file>` <-> `<file>.disabled` on disk.
pub fn toggle_plugin(entry: &mut PluginEntry) -> Result<(), String> {
    let current = &entry.toggle_path;
    let current_str = current.to_string_lossy().to_string();

    let target = if !current_str.ends_with(".disabled") {
        PathBuf::from(format!("{current_str}.disabled"))
    } else if let Some(stripped) = current_str.strip_suffix(".disabled") {
        PathBuf::from(stripped)
    } else {
        return Err(format!("Unexpected disabled path: {}", current.display()));
    };

    fs::rename(current, &target).map_err(|e| {
        format!(
            "Failed to rename {} -> {}: {e}",
            current.display(),
            target.display()
        )
    })?;

    entry.enabled = !target.to_string_lossy().ends_with(".disabled");
    entry.parked_disabled = false;
    entry.toggle_path = target;
    Ok(())
}

pub fn format_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}
