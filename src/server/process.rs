use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use sysinfo::{Pid, ProcessesToUpdate, System};

use crate::config::runtime::{DetectedJdk, LaunchConfig};
use crate::server::ansi::LogLine;
use crate::server::rcon::send_rcon_command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerState {
    Stopped,
    Starting,
    Running,
    Stopping,
    /// Attached to an already-running external Soulshale process (PID).
    Attached(u32),
}

impl ServerState {
    pub fn label(self) -> String {
        match self {
            ServerState::Stopped => "Stopped".into(),
            ServerState::Starting => "Starting...".into(),
            ServerState::Running => "Running".into(),
            ServerState::Stopping => "Stopping...".into(),
            ServerState::Attached(pid) => format!("Attached (PID {pid})"),
        }
    }

    pub fn is_active(self) -> bool {
        !matches!(self, ServerState::Stopped)
    }

    pub fn is_external(self) -> bool {
        matches!(self, ServerState::Attached(_))
    }
}

#[derive(Debug, Clone)]
pub struct RconSettings {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub password: String,
}

impl Default for RconSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            host: "127.0.0.1".into(),
            port: 25575,
            password: String::new(),
        }
    }
}

pub enum ProcessEvent {
    Log(LogLine),
    Exited(Option<i32>),
}

pub struct ServerProcess {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    external_pid: Option<u32>,
    tail_stop: Option<Arc<AtomicBool>>,
    rx: Option<Receiver<ProcessEvent>>,
    state: ServerState,
    restart_pending: bool,
    sys_probe: System,
}

impl Default for ServerProcess {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerProcess {
    pub fn new() -> Self {
        Self {
            child: None,
            stdin: None,
            external_pid: None,
            tail_stop: None,
            rx: None,
            state: ServerState::Stopped,
            restart_pending: false,
            sys_probe: System::new(),
        }
    }

    pub fn state(&self) -> ServerState {
        self.state
    }

    pub fn set_running(&mut self) {
        if self.state == ServerState::Starting {
            self.state = ServerState::Running;
        }
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.as_ref().map(|c| c.id()).or(self.external_pid)
    }

    pub fn is_restart_pending(&self) -> bool {
        self.restart_pending
    }

    pub fn clear_restart_pending(&mut self) {
        self.restart_pending = false;
    }

    /// Scan OS processes for an already-running Soulshale server belonging to `server_bin` or `working_dir`.
    pub fn detect_external(&mut self, server_bin: &Path, working_dir: &Path) -> Option<u32> {
        self.sys_probe.refresh_processes(ProcessesToUpdate::All, true);
        let self_pid = std::process::id();
        let target_bin = normalize_path(server_bin);
        let target_dir = normalize_path(working_dir);

        for (pid, proc_) in self.sys_probe.processes() {
            let pid_u32 = pid.as_u32();
            if pid_u32 == self_pid {
                continue;
            }
            let name = proc_.name().to_string_lossy().to_ascii_lowercase();
            if !name.starts_with("soulshale") || name.contains("gui") {
                continue;
            }

            let exe_matches = proc_
                .exe()
                .map(|p| normalize_path(p) == target_bin)
                .unwrap_or(false);
            let cwd_matches = proc_
                .cwd()
                .map(|p| normalize_path(p) == target_dir)
                .unwrap_or(false);

            if exe_matches || cwd_matches {
                return Some(pid_u32);
            }
        }
        None
    }

    /// Attach to an externally running Soulshale process and tail its `logs/latest.log`.
    pub fn attach_external(&mut self, pid: u32, working_dir: &Path) {
        self.stop_tailer();
        self.child = None;
        self.stdin = None;
        self.external_pid = Some(pid);
        self.state = ServerState::Attached(pid);

        let (tx, rx) = mpsc::channel::<ProcessEvent>();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let log_path = working_dir.join("logs").join("latest.log");
        spawn_log_tailer(log_path, tx, stop_flag.clone());

        self.rx = Some(rx);
        self.tail_stop = Some(stop_flag);
    }

    pub fn detach_external(&mut self) {
        self.stop_tailer();
        self.external_pid = None;
        self.rx = None;
        self.state = ServerState::Stopped;
    }

    fn stop_tailer(&mut self) {
        if let Some(flag) = self.tail_stop.take() {
            flag.store(true, Ordering::Relaxed);
        }
    }

    pub fn start(
        &mut self,
        server_bin: &Path,
        working_dir: &Path,
        launch_cfg: &LaunchConfig,
        jdks: &[DetectedJdk],
    ) -> Result<(), String> {
        if self.child.is_some() || self.external_pid.is_some() {
            return Err("Server is already running or attached".into());
        }

        // Guard against launching a duplicate server if Soulshale is already running externally
        if let Some(existing_pid) = self.detect_external(server_bin, working_dir) {
            self.attach_external(existing_pid, working_dir);
            return Err(format!(
                "Soulshale is already running (PID {existing_pid}) — attached instead of starting a duplicate."
            ));
        }

        if !server_bin.is_file() {
            return Err(format!(
                "Soulshale binary not found at: {}",
                server_bin.display()
            ));
        }

        let mut cmd = Command::new(server_bin);
        cmd.current_dir(working_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        if !launch_cfg.extra_args.trim().is_empty() {
            cmd.args(launch_cfg.extra_args.split_whitespace());
        }

        if launch_cfg.accept_eula {
            cmd.env("SOULSHALE_EULA", "true");
        }
        cmd.env("CLICOLOR_FORCE", "1");
        cmd.env("FORCE_COLOR", "1");

        // Inject highest/selected JDK (e.g. JDK 25) so Open Bukkit Layer loads Java plugins cleanly
        if let Some(java_home) = launch_cfg.effective_java_home(jdks) {
            cmd.env("JAVA_HOME", &java_home);
            let mut new_path_entries = vec![
                java_home.join("bin"),
                java_home.join("bin").join("server"),
            ];
            if let Some(existing_path) = std::env::var_os("PATH") {
                new_path_entries.extend(std::env::split_paths(&existing_path));
            }
            if let Ok(joined) = std::env::join_paths(new_path_entries) {
                cmd.env("PATH", joined);
            }
        }

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn {}: {e}", server_bin.display()))?;

        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let (tx, rx) = mpsc::channel::<ProcessEvent>();

        if let Some(out) = stdout {
            spawn_reader(out, tx.clone());
        }
        if let Some(err) = stderr {
            spawn_reader(err, tx);
        }

        self.child = Some(child);
        self.stdin = stdin;
        self.external_pid = None;
        self.rx = Some(rx);
        self.state = ServerState::Starting;
        self.restart_pending = false;
        Ok(())
    }

    pub fn send_command(&mut self, cmd: &str, rcon: &RconSettings) -> Result<Option<String>, String> {
        if let Some(stdin) = self.stdin.as_mut() {
            let clean = cmd.trim().trim_start_matches('/');
            writeln!(stdin, "{clean}")
                .and_then(|_| stdin.flush())
                .map_err(|e| format!("Failed to write command: {e}"))?;
            return Ok(None);
        }

        if self.external_pid.is_some() {
            if rcon.enabled && !rcon.password.is_empty() {
                let resp = send_rcon_command(&rcon.host, rcon.port, &rcon.password, cmd)?;
                return Ok(if resp.trim().is_empty() {
                    None
                } else {
                    Some(resp)
                });
            }
            return Err(
                "Attached to external server (no stdin pipe). Enable RCON in Config tab to send commands, or Stop & Start from GUI."
                    .into(),
            );
        }

        Err("Server is not running".into())
    }

    pub fn stop_graceful(&mut self, rcon: &RconSettings) -> Result<(), String> {
        if self.child.is_some() {
            self.state = ServerState::Stopping;
            let _ = self.send_command("stop", rcon)?;
            return Ok(());
        }

        if self.external_pid.is_some() {
            if rcon.enabled && !rcon.password.is_empty() {
                self.state = ServerState::Stopping;
                let _ = self.send_command("stop", rcon)?;
                return Ok(());
            }
            return Err(
                "Cannot gracefully send `stop` to an externally started server without RCON enabled. Use Kill or stop it in its terminal."
                    .into(),
            );
        }

        Ok(())
    }

    pub fn request_restart(&mut self, rcon: &RconSettings) -> Result<(), String> {
        if !self.state.is_active() {
            self.restart_pending = true;
            return Ok(());
        }
        self.restart_pending = true;
        self.stop_graceful(rcon)
    }

    pub fn force_kill(&mut self) -> Result<(), String> {
        self.restart_pending = false;
        self.stop_tailer();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(ext_pid) = self.external_pid.take() {
            self.sys_probe.refresh_processes(ProcessesToUpdate::All, true);
            if let Some(proc_) = self.sys_probe.process(Pid::from_u32(ext_pid)) {
                proc_.kill();
            }
        }
        self.stdin = None;
        self.state = ServerState::Stopped;
        Ok(())
    }

    /// Drain pending log events and check if the managed or attached process has exited.
    pub fn poll(&mut self) -> Vec<ProcessEvent> {
        let mut events = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }

        if let Some(child) = self.child.as_mut() {
            let mut exited_code = None;
            let mut has_exited = false;
            match child.try_wait() {
                Ok(Some(status)) => {
                    has_exited = true;
                    exited_code = status.code();
                }
                Ok(None) => {}
                Err(_) => has_exited = true,
            }

            if has_exited {
                self.child = None;
                self.stdin = None;
                self.state = ServerState::Stopped;
                if let Some(rx) = &self.rx {
                    while let Ok(ev) = rx.try_recv() {
                        events.push(ev);
                    }
                }
                events.push(ProcessEvent::Exited(exited_code));
            }
        } else if let Some(ext_pid) = self.external_pid {
            self.sys_probe.refresh_processes(ProcessesToUpdate::All, true);
            if self.sys_probe.process(Pid::from_u32(ext_pid)).is_none() {
                self.stop_tailer();
                self.external_pid = None;
                self.state = ServerState::Stopped;
                events.push(ProcessEvent::Exited(Some(0)));
            }
        }

        events
    }
}

impl Drop for ServerProcess {
    fn drop(&mut self) {
        self.stop_tailer();
        // NEVER kill an externally attached server when the user closes the GUI!
        if self.child.is_some() {
            let dummy = RconSettings::default();
            let _ = self.stop_graceful(&dummy);
            for _ in 0..30 {
                if let Some(child) = self.child.as_mut() {
                    if let Ok(Some(_)) = child.try_wait() {
                        self.child = None;
                        return;
                    }
                }
                thread::sleep(Duration::from_millis(100));
            }
            let _ = self.force_kill();
        }
    }
}

fn normalize_path(path: &Path) -> String {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let s = resolved.to_string_lossy().to_string();
    let trimmed = s.strip_prefix(r"\\?\").unwrap_or(&s);
    if cfg!(windows) {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_string()
    }
}

fn spawn_reader<R: std::io::Read + Send + 'static>(reader: R, tx: Sender<ProcessEvent>) {
    thread::spawn(move || {
        let mut buf = BufReader::new(reader);
        let mut line = String::new();
        loop {
            line.clear();
            match buf.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let trimmed = line.trim_end_matches(&['\r', '\n'][..]).to_string();
                    if tx.send(ProcessEvent::Log(LogLine::from_raw(trimmed))).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
}

fn spawn_log_tailer(log_path: PathBuf, tx: Sender<ProcessEvent>, stop: Arc<AtomicBool>) {
    thread::spawn(move || {
        let mut offset: u64 = 0;

        // Initial load: read last ~200 lines if latest.log exists
        if let Ok(content) = std::fs::read_to_string(&log_path) {
            offset = content.len() as u64;
            let all_lines: Vec<&str> = content.lines().collect();
            let start = all_lines.len().saturating_sub(200);
            for l in &all_lines[start..] {
                if tx
                    .send(ProcessEvent::Log(LogLine::from_raw((*l).to_string())))
                    .is_err()
                {
                    return;
                }
            }
        }

        while !stop.load(Ordering::Relaxed) {
            if let Ok(mut file) = File::open(&log_path) {
                if let Ok(meta) = file.metadata() {
                    let len = meta.len();
                    if len < offset {
                        offset = 0; // log rotated
                    }
                    if len > offset && file.seek(SeekFrom::Start(offset)).is_ok() {
                        let mut reader = BufReader::new(file);
                        let mut line = String::new();
                        loop {
                            line.clear();
                            match reader.read_line(&mut line) {
                                Ok(0) => break,
                                Ok(n) => {
                                    offset += n as u64;
                                    let trimmed =
                                        line.trim_end_matches(&['\r', '\n'][..]).to_string();
                                    if tx
                                        .send(ProcessEvent::Log(LogLine::from_raw(trimmed)))
                                        .is_err()
                                    {
                                        return;
                                    }
                                }
                                Err(_) => break,
                            }
                        }
                    }
                }
            }
            thread::sleep(Duration::from_millis(250));
        }
    });
}

pub fn default_working_dir() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}
