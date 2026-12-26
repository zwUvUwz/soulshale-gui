use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

use crate::config::runtime::{discover_java_runtimes, LaunchConfig};

/// Run Soulshale directly in headless/CLI pass-through mode (inheriting stdin/stdout/stderr),
/// automatically injecting the configured/highest JDK for Open Bukkit Layer.
pub fn run_headless(server_bin: &Path, working_dir: &Path, extra_args: &[String]) -> ExitCode {
    if !server_bin.is_file() {
        eprintln!(
            "[SoulshaleGUI] Error: Soulshale binary not found at {}",
            server_bin.display()
        );
        return ExitCode::FAILURE;
    }

    let launch_cfg = LaunchConfig::load(&working_dir.join("soulshale-gui.toml"));
    let jdks = discover_java_runtimes(working_dir);

    let mut cmd = Command::new(server_bin);
    cmd.args(extra_args)
        .current_dir(working_dir)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    if !launch_cfg.extra_args.trim().is_empty() {
        cmd.args(launch_cfg.extra_args.split_whitespace());
    }
    if launch_cfg.accept_eula {
        cmd.env("SOULSHALE_EULA", "true");
    }
    if let Some(java_home) = launch_cfg.effective_java_home(&jdks) {
        cmd.env("JAVA_HOME", &java_home);
        let mut new_path = vec![java_home.join("bin"), java_home.join("bin").join("server")];
        if let Some(existing) = std::env::var_os("PATH") {
            new_path.extend(std::env::split_paths(&existing));
        }
        if let Ok(joined) = std::env::join_paths(new_path) {
            cmd.env("PATH", joined);
        }
    }

    match cmd.status() {
        Ok(s) => match s.code() {
            Some(0) => ExitCode::SUCCESS,
            Some(code) => ExitCode::from((code & 0xFF) as u8),
            None => ExitCode::FAILURE,
        },
        Err(e) => {
            eprintln!(
                "[SoulshaleGUI] Failed to launch {}: {e}",
                server_bin.display()
            );
            ExitCode::FAILURE
        }
    }
}
