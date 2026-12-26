use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::Local;

#[derive(Debug, Clone)]
pub struct WorldInfo {
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct BackupInfo {
    pub file_name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
}

/// Scan the server directory for Minecraft/Soulshale worlds and dimensions.
pub fn scan_worlds(working_dir: &Path) -> Vec<WorldInfo> {
    let mut worlds = Vec::new();
    let Ok(entries) = fs::read_dir(working_dir) else {
        return worlds;
    };

    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || matches!(name.as_str(), "plugins" | "logs" | "cache" | "backups" | "config") {
            continue;
        }

        let is_world = p.join("level.dat").is_file()
            || p.join("dimensions").is_dir()
            || p.join("region").is_dir()
            || p.join("chunks").is_dir();
        if is_world {
            let size_bytes = dir_size(&p, 4);
            worlds.push(WorldInfo {
                name: name.clone(),
                path: p.clone(),
                size_bytes,
            });

            // Also list Soulshale sub-dimensions (`<world>/dimensions/minecraft/*`)
            let dims = p.join("dimensions").join("minecraft");
            if let Ok(dim_entries) = fs::read_dir(&dims) {
                for de in dim_entries.flatten() {
                    let dp = de.path();
                    if dp.is_dir() {
                        let dname = de.file_name().to_string_lossy().to_string();
                        worlds.push(WorldInfo {
                            name: format!("{name} / {dname}"),
                            path: dp.clone(),
                            size_bytes: dir_size(&dp, 3),
                        });
                    }
                }
            }
        }
    }

    worlds.sort_by(|a, b| a.name.cmp(&b.name));
    worlds
}

pub fn scan_backups(working_dir: &Path) -> Vec<BackupInfo> {
    let backup_dir = working_dir.join("backups");
    let mut list = Vec::new();
    let Ok(entries) = fs::read_dir(&backup_dir) else {
        return list;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_file() {
            let size_bytes = e.metadata().map(|m| m.len()).unwrap_or(0);
            list.push(BackupInfo {
                file_name: e.file_name().to_string_lossy().to_string(),
                path: p,
                size_bytes,
            });
        }
    }
    list.sort_by(|a, b| b.file_name.cmp(&a.file_name));
    list
}

/// Create a cross-platform `.tar.gz` backup of a world folder into `<working_dir>/backups/`.
pub fn create_world_backup(working_dir: &Path, world_name: &str) -> Result<PathBuf, String> {
    let backup_dir = working_dir.join("backups");
    fs::create_dir_all(&backup_dir)
        .map_err(|e| format!("Failed to create backups directory: {e}"))?;

    let root_world = world_name.split(" / ").next().unwrap_or(world_name);
    let world_path = working_dir.join(root_world);
    if !world_path.is_dir() {
        return Err(format!("World folder not found: {}", world_path.display()));
    }

    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let archive_name = format!("{root_world}_{stamp}.tar.gz");
    let archive_path = backup_dir.join(&archive_name);

    let status = Command::new("tar")
        .arg("-czf")
        .arg(&archive_path)
        .arg("-C")
        .arg(working_dir)
        .arg(root_world)
        .status()
        .map_err(|e| format!("Failed to run tar: {e}"))?;

    if status.success() {
        Ok(archive_path)
    } else {
        Err(format!("tar exited with status {status}"))
    }
}

/// Safely restore a `.tar.gz` backup into `<working_dir>/<target_world>`.
/// Extracts into a temporary directory first, moves any existing world folder aside
/// as `<world>.pre_restore_<stamp>`, and swaps in the extracted world.
/// Returns the optional safety backup path of the previous world folder.
pub fn restore_world_backup(
    working_dir: &Path,
    backup_path: &Path,
    target_world: &str,
) -> Result<Option<PathBuf>, String> {
    if !backup_path.is_file() {
        return Err(format!("Backup file not found: {}", backup_path.display()));
    }
    let root_world = target_world.split(" / ").next().unwrap_or(target_world).trim();
    if root_world.is_empty() || root_world.contains(['/', '\\']) || root_world == ".." {
        return Err(format!("Invalid world name: {root_world}"));
    }

    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let backup_dir = working_dir.join("backups");
    let tmp_dir = backup_dir.join(format!(".restore_tmp_{stamp}"));
    fs::create_dir_all(&tmp_dir)
        .map_err(|e| format!("Failed to create temp restore dir: {e}"))?;

    let status = Command::new("tar")
        .arg("-xzf")
        .arg(backup_path)
        .arg("-C")
        .arg(&tmp_dir)
        .status()
        .map_err(|e| {
            let _ = fs::remove_dir_all(&tmp_dir);
            format!("Failed to run tar: {e}")
        })?;

    if !status.success() {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(format!("tar extract failed with status {status}"));
    }

    let extracted_root = {
        let direct = tmp_dir.join(root_world);
        if direct.is_dir() {
            direct
        } else {
            let first_dir = fs::read_dir(&tmp_dir)
                .ok()
                .and_then(|rd| {
                    rd.flatten()
                        .map(|e| e.path())
                        .find(|p| p.is_dir())
                });
            match first_dir {
                Some(d) => d,
                None => {
                    let _ = fs::remove_dir_all(&tmp_dir);
                    return Err("Archive did not contain a world directory.".to_string());
                }
            }
        }
    };

    let dest = working_dir.join(root_world);
    let mut safety_path: Option<PathBuf> = None;
    if dest.exists() {
        let aside = backup_dir.join(format!("{root_world}.pre_restore_{stamp}"));
        fs::rename(&dest, &aside).map_err(|e| {
            let _ = fs::remove_dir_all(&tmp_dir);
            format!("Failed to move existing world aside: {e}")
        })?;
        safety_path = Some(aside);
    }

    if let Err(e) = fs::rename(&extracted_root, &dest) {
        if let Some(ref aside) = safety_path {
            let _ = fs::rename(aside, &dest);
        }
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(format!("Failed to place restored world: {e}"));
    }

    let _ = fs::remove_dir_all(&tmp_dir);
    Ok(safety_path)
}

fn dir_size(path: &Path, max_depth: usize) -> u64 {
    if max_depth == 0 {
        return 0;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0u64;
    for e in entries.flatten() {
        let p = e.path();
        if p.is_file() {
            total += e.metadata().map(|m| m.len()).unwrap_or(0);
        } else if p.is_dir() {
            total += dir_size(&p, max_depth - 1);
        }
    }
    total
}
