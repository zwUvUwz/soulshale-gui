use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use sha2::{Digest, Sha256};
use toml_edit::{value, DocumentMut};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JdkSource {
    /// `<working_dir>/plugins/openbukkit/runtime` (Soulshale's official managed runtime)
    OpenBukkitManaged,
    /// Configured in `plugins/openbukkit/config.toml` -> `[jvm] java-home`
    OpenBukkitConfig,
    /// `JAVA_HOME` environment variable
    JavaHomeEnv,
    /// Resolved from `PATH` (`java` / `java.exe`)
    SystemPath,
    /// Official OS locator (e.g. macOS `/usr/libexec/java_home`)
    OsLocator,
}

impl JdkSource {
    pub fn tag(self) -> &'static str {
        match self {
            JdkSource::OpenBukkitManaged => "openbukkit/runtime",
            JdkSource::OpenBukkitConfig => "openbukkit/config.toml",
            JdkSource::JavaHomeEnv => "JAVA_HOME",
            JdkSource::SystemPath => "PATH",
            JdkSource::OsLocator => "OS",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedJdk {
    pub path: PathBuf,
    pub major_version: u32,
    pub source: JdkSource,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchConfig {
    /// Optional explicit JAVA_HOME override (empty = follow Soulshale's standard resolution order)
    pub java_home: String,
    pub accept_eula: bool,
    pub auto_restart_on_crash: bool,
    pub extra_args: String,
    pub show_charts: bool,
    pub dark_mode: bool,
    /// UI language code ("en" default, "vi" supported)
    pub language: String,
}

impl Default for LaunchConfig {
    fn default() -> Self {
        Self {
            java_home: String::new(),
            accept_eula: true,
            auto_restart_on_crash: false,
            extra_args: String::new(),
            show_charts: true,
            dark_mode: true,
            language: "en".to_string(),
        }
    }
}

impl LaunchConfig {
    pub fn load(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let Ok(doc) = raw.parse::<DocumentMut>() else {
            return Self::default();
        };
        Self {
            java_home: doc
                .get("java_home")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            accept_eula: doc
                .get("accept_eula")
                .and_then(|v| v.as_bool())
                .unwrap_or(true),
            auto_restart_on_crash: doc
                .get("auto_restart_on_crash")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            extra_args: doc
                .get("extra_args")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            show_charts: doc
                .get("show_charts")
                .and_then(|v| v.as_bool())
                .unwrap_or(true),
            dark_mode: doc
                .get("dark_mode")
                .and_then(|v| v.as_bool())
                .unwrap_or(true),
            language: doc
                .get("language")
                .and_then(|v| v.as_str())
                .unwrap_or("en")
                .to_string(),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let mut doc = DocumentMut::new();
        doc["java_home"] = value(self.java_home.clone());
        doc["accept_eula"] = value(self.accept_eula);
        doc["auto_restart_on_crash"] = value(self.auto_restart_on_crash);
        doc["extra_args"] = value(self.extra_args.clone());
        doc["show_charts"] = value(self.show_charts);
        doc["dark_mode"] = value(self.dark_mode);
        doc["language"] = value(self.language.clone());
        fs::write(path, doc.to_string())
            .map_err(|e| format!("Failed to save {}: {e}", path.display()))
    }

    /// Resolve effective JAVA_HOME: explicit user choice if valid, otherwise best discovered runtime.
    pub fn effective_java_home(&self, jdks: &[DetectedJdk]) -> Option<PathBuf> {
        if !self.java_home.trim().is_empty() {
            let p = strip_windows_verbatim(PathBuf::from(self.java_home.trim()));
            if is_valid_java_home(&p) {
                return Some(p);
            }
        }
        jdks.first().map(|j| strip_windows_verbatim(j.path.clone()))
    }
}

/// Remove the Windows `\\?\` verbatim path prefix added by `std::fs::canonicalize()`.
/// HotSpot JVM crashes in `classLoader.cpp` (`jimage file name is null`) if `JAVA_HOME` starts with `\\?\`.
pub fn strip_windows_verbatim(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let s = path.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{stripped}"));
        }
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    path
}

/// Production-grade Java discovery (ZERO hardcoded vendor/Program Files paths).
/// Follows Soulshale's official Open Bukkit Layer order:
/// 1. `<working_dir>/plugins/openbukkit/runtime/` (managed runtime)
/// 2. `<working_dir>/plugins/openbukkit/config.toml` -> `[jvm] java-home`
/// 3. `$JAVA_HOME`
/// 4. `java` on `$PATH`
/// 5. macOS `/usr/libexec/java_home` (official OS API)
pub fn discover_java_runtimes(working_dir: &Path) -> Vec<DetectedJdk> {
    let mut candidates: Vec<(PathBuf, JdkSource)> = Vec::new();

    // 1. Soulshale's official managed runtime directory
    let managed = working_dir.join("plugins").join("openbukkit").join("runtime");
    if is_valid_java_home(&managed) {
        candidates.push((managed, JdkSource::OpenBukkitManaged));
    } else if let Ok(entries) = fs::read_dir(&managed) {
        for e in entries.flatten() {
            let p = e.path();
            if is_valid_java_home(&p) {
                candidates.push((p, JdkSource::OpenBukkitManaged));
            }
        }
    }

    // 2. plugins/openbukkit/config.toml -> [jvm] java-home
    let ob_cfg = working_dir
        .join("plugins")
        .join("openbukkit")
        .join("config.toml");
    if let Ok(raw) = fs::read_to_string(&ob_cfg) {
        if let Ok(doc) = raw.parse::<DocumentMut>() {
            if let Some(jh) = doc
                .get("jvm")
                .and_then(|j| j.get("java-home"))
                .and_then(|v| v.as_str())
            {
                let trimmed = jh.trim();
                if !trimmed.is_empty() {
                    candidates.push((PathBuf::from(trimmed), JdkSource::OpenBukkitConfig));
                }
            }
        }
    }

    // 3. JAVA_HOME environment variable
    if let Ok(env_jh) = std::env::var("JAVA_HOME") {
        let trimmed = env_jh.trim();
        if !trimmed.is_empty() {
            candidates.push((PathBuf::from(trimmed), JdkSource::JavaHomeEnv));
        }
    }

    // 4. Resolve every `java` executable on PATH
    if let Some(path_var) = std::env::var_os("PATH") {
        let bin_name = if cfg!(windows) { "java.exe" } else { "java" };
        for dir in std::env::split_paths(&path_var) {
            let exe = dir.join(bin_name);
            if exe.is_file() {
                let resolved = strip_windows_verbatim(fs::canonicalize(&exe).unwrap_or(exe));
                if let Some(home) = resolved.parent().and_then(|b| b.parent()) {
                    candidates.push((strip_windows_verbatim(home.to_path_buf()), JdkSource::SystemPath));
                }
            }
        }
    }

    // 5. macOS official `/usr/libexec/java_home`
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = Command::new("/usr/libexec/java_home").output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    candidates.push((PathBuf::from(s), JdkSource::OsLocator));
                }
            }
        }
    }

    let mut seen = HashSet::new();
    let mut results = Vec::new();

    for (raw_path, source) in candidates {
        let path = strip_windows_verbatim(raw_path);
        if !is_valid_java_home(&path) {
            continue;
        }
        let norm = fs::canonicalize(&path)
            .unwrap_or_else(|_| path.clone())
            .to_string_lossy()
            .to_ascii_lowercase();
        if !seen.insert(norm) {
            continue;
        }

        let major = detect_jdk_major(&path);
        let dir_name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        let label = if major > 0 {
            format!("Java {major} ({}) — {dir_name}", source.tag())
        } else {
            format!("Java ({}) — {dir_name}", source.tag())
        };

        results.push(DetectedJdk {
            path,
            major_version: major,
            source,
            label,
        });
    }

    // Prefer managed openbukkit/runtime >= 25, then highest major version
    results.sort_by(|a, b| {
        let a_managed_ok = a.source == JdkSource::OpenBukkitManaged && a.major_version >= 25;
        let b_managed_ok = b.source == JdkSource::OpenBukkitManaged && b.major_version >= 25;
        b_managed_ok
            .cmp(&a_managed_ok)
            .then_with(|| b.major_version.cmp(&a.major_version))
    });
    results
}

pub fn is_valid_java_home(path: &Path) -> bool {
    let java_bin = if cfg!(windows) {
        path.join("bin").join("java.exe")
    } else {
        path.join("bin").join("java")
    };
    java_bin.is_file()
}

pub fn detect_jdk_major(path: &Path) -> u32 {
    // 1. Official `<jdk>/release` file: JAVA_VERSION="25.0.3"
    if let Ok(content) = fs::read_to_string(path.join("release")) {
        for line in content.lines() {
            if let Some(rest) = line.strip_prefix("JAVA_VERSION=") {
                let ver = rest.trim().trim_matches('"');
                if let Some(m) = parse_java_major(ver) {
                    return m;
                }
            }
        }
    }

    // 2. Fallback: run `java -version` directly
    let java_bin = if cfg!(windows) {
        path.join("bin").join("java.exe")
    } else {
        path.join("bin").join("java")
    };
    if let Ok(out) = Command::new(java_bin).arg("-version").output() {
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        if let Some(start) = text.find('"') {
            if let Some(end) = text[start + 1..].find('"') {
                if let Some(m) = parse_java_major(&text[start + 1..start + 1 + end]) {
                    return m;
                }
            }
        }
    }

    0
}

pub fn parse_java_major(ver: &str) -> Option<u32> {
    let mut parts = ver.split('.');
    let first = parts.next()?.parse::<u32>().ok()?;
    if first == 1 {
        parts.next()?.parse::<u32>().ok()
    } else {
        Some(first)
    }
}

#[derive(Debug, Clone)]
pub enum DownloadProgress {
    Status(String),
    Bytes { downloaded: u64, total: u64 },
    Done(PathBuf),
    Error(String),
}

/// Official Adoptium Temurin API v3 endpoint for the current OS & CPU architecture.
pub fn adoptium_api_url(feature_version: u32) -> Result<String, String> {
    let os = match std::env::consts::OS {
        "windows" => "windows",
        "linux" => "linux",
        "macos" => "mac",
        other => return Err(format!("Unsupported OS for Adoptium auto-download: {other}")),
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "aarch64",
        other => {
            return Err(format!(
                "Unsupported CPU architecture for Adoptium auto-download: {other}"
            ))
        }
    };
    Ok(format!(
        "https://api.adoptium.net/v3/assets/latest/{feature_version}/hotspot?architecture={arch}&image_type=jre&os={os}&vendor=eclipse"
    ))
}

/// Download Eclipse Temurin JRE (`feature_version`, e.g. 25) from Adoptium API v3,
/// verify its SHA-256 checksum, and unpack it directly into `<working_dir>/plugins/openbukkit/runtime/`.
pub fn start_temurin_download(working_dir: PathBuf, feature_version: u32) -> Receiver<DownloadProgress> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let send = |p: DownloadProgress| {
            let _ = tx.send(p);
        };

        let api_url = match adoptium_api_url(feature_version) {
            Ok(u) => u,
            Err(e) => {
                send(DownloadProgress::Error(e));
                return;
            }
        };

        send(DownloadProgress::Status(format!(
            "Querying Adoptium Temurin {feature_version} release metadata..."
        )));

        let json: serde_json::Value = match ureq::get(&api_url).call() {
            Ok(resp) => match resp.into_json() {
                Ok(v) => v,
                Err(e) => {
                    send(DownloadProgress::Error(format!(
                        "Failed to parse Adoptium metadata: {e}"
                    )));
                    return;
                }
            },
            Err(e) => {
                send(DownloadProgress::Error(format!(
                    "Failed to reach Adoptium API: {e}"
                )));
                return;
            }
        };

        let Some(pkg) = json
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|item| item.get("binary"))
            .and_then(|b| b.get("package"))
        else {
            send(DownloadProgress::Error(format!(
                "No Adoptium Temurin {feature_version} package found for this OS/arch."
            )));
            return;
        };

        let Some(download_url) = pkg.get("link").and_then(|v| v.as_str()) else {
            send(DownloadProgress::Error("Missing download link in Adoptium response".into()));
            return;
        };
        let expected_sha256 = pkg
            .get("checksum")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let total_size = pkg.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let archive_name = pkg
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("temurin-runtime.archive");

        let runtime_dir = working_dir.join("plugins").join("openbukkit").join("runtime");
        let tmp_dir = working_dir.join("plugins").join("openbukkit").join(".tmp_runtime");
        let _ = fs::remove_dir_all(&tmp_dir);
        if let Err(e) = fs::create_dir_all(&tmp_dir) {
            send(DownloadProgress::Error(format!("Cannot create temp dir: {e}")));
            return;
        }
        let archive_path = tmp_dir.join(archive_name);

        send(DownloadProgress::Status(format!(
            "Downloading {archive_name}..."
        )));

        let mut reader = match ureq::get(download_url).call() {
            Ok(resp) => resp.into_reader(),
            Err(e) => {
                send(DownloadProgress::Error(format!("Download failed: {e}")));
                return;
            }
        };

        let mut file = match File::create(&archive_path) {
            Ok(f) => f,
            Err(e) => {
                send(DownloadProgress::Error(format!("Cannot write archive: {e}")));
                return;
            }
        };

        let mut hasher = Sha256::new();
        let mut buf = [0u8; 64 * 1024];
        let mut downloaded: u64 = 0;

        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if let Err(e) = file.write_all(&buf[..n]) {
                        send(DownloadProgress::Error(format!("Disk write error: {e}")));
                        return;
                    }
                    hasher.update(&buf[..n]);
                    downloaded += n as u64;
                    send(DownloadProgress::Bytes {
                        downloaded,
                        total: total_size,
                    });
                }
                Err(e) => {
                    send(DownloadProgress::Error(format!("Network read error: {e}")));
                    return;
                }
            }
        }
        drop(file);

        // Verify SHA-256 integrity
        if !expected_sha256.is_empty() {
            send(DownloadProgress::Status("Verifying SHA-256 checksum...".into()));
            let actual = format!("{:x}", hasher.finalize());
            if actual != expected_sha256 {
                let _ = fs::remove_dir_all(&tmp_dir);
                send(DownloadProgress::Error(format!(
                    "SHA-256 mismatch! Expected {expected_sha256}, got {actual}"
                )));
                return;
            }
        }

        // Extract archive into plugins/openbukkit/runtime/
        send(DownloadProgress::Status(
            "Extracting Temurin runtime into plugins/openbukkit/runtime/...".into(),
        ));
        let extract_dir = tmp_dir.join("extracted");
        if let Err(e) = fs::create_dir_all(&extract_dir) {
            send(DownloadProgress::Error(format!("Cannot create extract dir: {e}")));
            return;
        }

        let status = Command::new("tar")
            .arg("-xf")
            .arg(&archive_path)
            .arg("-C")
            .arg(&extract_dir)
            .status();

        match status {
            Ok(s) if s.success() => {}
            Ok(s) => {
                let _ = fs::remove_dir_all(&tmp_dir);
                send(DownloadProgress::Error(format!(
                    "Extraction failed (tar exited with {s})"
                )));
                return;
            }
            Err(e) => {
                let _ = fs::remove_dir_all(&tmp_dir);
                send(DownloadProgress::Error(format!("Failed to invoke tar: {e}")));
                return;
            }
        }

        // Locate the inner JRE root directory (handles single top-level folder and macOS Contents/Home)
        let inner_root = find_extracted_java_home(&extract_dir).unwrap_or(extract_dir.clone());
        let _ = fs::remove_dir_all(&runtime_dir);
        if let Some(parent) = runtime_dir.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Err(e) = fs::rename(&inner_root, &runtime_dir) {
            let _ = fs::remove_dir_all(&tmp_dir);
            send(DownloadProgress::Error(format!(
                "Failed to move runtime into {}: {e}",
                runtime_dir.display()
            )));
            return;
        }
        let _ = fs::remove_dir_all(&tmp_dir);

        send(DownloadProgress::Done(runtime_dir));
    });
    rx
}

fn find_extracted_java_home(dir: &Path) -> Option<PathBuf> {
    if is_valid_java_home(dir) {
        return Some(dir.to_path_buf());
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                if is_valid_java_home(&p) {
                    return Some(p);
                }
                let mac_home = p.join("Contents").join("Home");
                if is_valid_java_home(&mac_home) {
                    return Some(mac_home);
                }
            }
        }
    }
    None
}

pub const MAX_RECENT_FOLDERS: usize = 8;

/// Standard per-user preferences path (`%APPDATA%\SoulshaleGUI\prefs.toml` on Windows,
/// `$XDG_CONFIG_HOME/soulshale-gui/prefs.toml` or `$HOME/.config/soulshale-gui/prefs.toml` on Unix).
pub fn global_prefs_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA")
            .map(|d| PathBuf::from(d).join("SoulshaleGUI").join("prefs.toml"))
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(|d| PathBuf::from(d).join("soulshale-gui").join("prefs.toml"))
            .or_else(|| {
                std::env::var_os("HOME").map(|h| {
                    PathBuf::from(h)
                        .join(".config")
                        .join("soulshale-gui")
                        .join("prefs.toml")
                })
            })
    }
}

pub fn load_recent_folders_from(path: &Path) -> Vec<PathBuf> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(doc) = raw.parse::<DocumentMut>() else {
        return Vec::new();
    };
    let Some(arr) = doc.get("recent_folders").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr.iter() {
        if let Some(s) = item.as_str() {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                out.push(PathBuf::from(trimmed));
            }
        }
    }
    out.truncate(MAX_RECENT_FOLDERS);
    out
}

pub fn push_recent_folder(list: &mut Vec<PathBuf>, folder: &Path) {
    let clean = strip_windows_verbatim(folder.to_path_buf());
    let key = normalize_folder_key(&clean);
    list.retain(|p| normalize_folder_key(p) != key);
    list.insert(0, clean);
    list.truncate(MAX_RECENT_FOLDERS);
}

pub fn save_recent_folders_to(path: &Path, folders: &[PathBuf]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
    }
    let mut doc = fs::read_to_string(path)
        .ok()
        .and_then(|s| s.parse::<DocumentMut>().ok())
        .unwrap_or_default();
    let mut arr = toml_edit::Array::new();
    for p in folders.iter().take(MAX_RECENT_FOLDERS) {
        arr.push(p.to_string_lossy().to_string());
    }
    doc["recent_folders"] = value(arr);
    fs::write(path, doc.to_string())
        .map_err(|e| format!("Failed to save {}: {e}", path.display()))
}

fn normalize_folder_key(p: &Path) -> String {
    let s = strip_windows_verbatim(p.to_path_buf())
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches(['\\', '/'])
        .to_string();
    if cfg!(windows) {
        s.to_ascii_lowercase()
    } else {
        s
    }
}
