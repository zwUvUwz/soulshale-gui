//! Detached loopback process broker for `soulshale-gui`.
//!
//! When the GUI starts a server, it spawns `soulshale-gui --broker --broker-spec <file>`.
//! The broker owns the child `soulshale.exe` stdin/stdout/stderr pipes, buffers the most
//! recent console lines in memory, and serves an authenticated loopback TCP control
//! channel described in `<working_dir>/.soulshale-gui-broker.json`.
//!
//! Closing or force-killing the GUI only drops its TCP connection. Reopening the GUI
//! reconnects to the existing broker, replays buffered logs, and restores full graceful
//! `stop`, `restart`, and console-command control without requiring RCON.

use std::collections::hash_map::RandomState;
use std::collections::VecDeque;
use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitCode, Stdio};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::server::ansi::LogLine;
use crate::server::process::{ProcessEvent, ServerState};

/// Metadata file written into the server working directory while a broker is active.
pub const BROKER_STATE_FILE: &str = ".soulshale-gui-broker.json";

/// Maximum recent console lines kept in memory for replay on GUI reconnect.
const LOG_RING_CAPACITY: usize = 2_000;

/// Maximum single protocol line length accepted from a client (guards against abuse).
const MAX_LINE_BYTES: usize = 64 * 1024;

/// State written to `.soulshale-gui-broker.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokerInfo {
    pub port: u16,
    pub token: String,
    pub broker_pid: u32,
    pub server_pid: u32,
}

impl BrokerInfo {
    pub fn state_path(working_dir: &Path) -> PathBuf {
        working_dir.join(BROKER_STATE_FILE)
    }

    pub fn load(working_dir: &Path) -> Option<Self> {
        let raw = fs::read_to_string(Self::state_path(working_dir)).ok()?;
        let val: Value = serde_json::from_str(&raw).ok()?;
        Some(Self {
            port: val.get("port")?.as_u64()? as u16,
            token: val.get("token")?.as_str()?.to_string(),
            broker_pid: val.get("broker_pid")?.as_u64()? as u32,
            server_pid: val.get("server_pid")?.as_u64()? as u32,
        })
    }

    pub fn save_atomic(&self, working_dir: &Path) -> Result<(), String> {
        let target = Self::state_path(working_dir);
        let tmp = target.with_extension("json.tmp");
        let payload = json!({
            "port": self.port,
            "token": self.token,
            "broker_pid": self.broker_pid,
            "server_pid": self.server_pid,
        });
        let bytes = serde_json::to_vec(&payload)
            .map_err(|e| format!("Failed to serialize broker state: {e}"))?;
        let mut f = File::create(&tmp)
            .map_err(|e| format!("Failed to write temp broker state {}: {e}", tmp.display()))?;
        f.write_all(&bytes)
            .and_then(|_| f.sync_all())
            .map_err(|e| format!("Failed to flush broker state {}: {e}", tmp.display()))?;
        drop(f);
        fs::rename(&tmp, &target).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("Failed to move broker state to {}: {e}", target.display())
        })
    }

    pub fn remove(working_dir: &Path) {
        let _ = fs::remove_file(Self::state_path(working_dir));
    }
}

/// Launch specification passed to `soulshale-gui --broker --broker-spec <path>`.
#[derive(Debug, Clone)]
pub struct BrokerLaunchSpec {
    pub server_bin: PathBuf,
    pub working_dir: PathBuf,
    pub extra_args: Vec<String>,
    pub accept_eula: bool,
    pub java_home: Option<PathBuf>,
}

impl BrokerLaunchSpec {
    pub fn write_temp(&self) -> Result<PathBuf, String> {
        let nonce = generate_token();
        let path = std::env::temp_dir().join(format!("soulshale-broker-spec-{}.json", &nonce[..16]));
        let val = json!({
            "server_bin": self.server_bin.to_string_lossy(),
            "working_dir": self.working_dir.to_string_lossy(),
            "extra_args": self.extra_args,
            "accept_eula": self.accept_eula,
            "java_home": self.java_home.as_ref().map(|p| p.to_string_lossy().into_owned()),
        });
        let bytes =
            serde_json::to_vec(&val).map_err(|e| format!("Failed to serialize broker spec: {e}"))?;
        fs::write(&path, bytes)
            .map_err(|e| format!("Failed to write broker spec {}: {e}", path.display()))?;
        Ok(path)
    }

    pub fn read_and_remove(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read broker spec {}: {e}", path.display()))?;
        let _ = fs::remove_file(path);
        let val: Value = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid broker spec JSON: {e}"))?;
        let server_bin = PathBuf::from(
            val.get("server_bin")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing server_bin in broker spec".to_string())?,
        );
        let working_dir = PathBuf::from(
            val.get("working_dir")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing working_dir in broker spec".to_string())?,
        );
        let extra_args = val
            .get("extra_args")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let accept_eula = val
            .get("accept_eula")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let java_home = val
            .get("java_home")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        Ok(Self {
            server_bin,
            working_dir,
            extra_args,
            accept_eula,
            java_home,
        })
    }
}

/// Active client connection from the GUI to a running broker.
pub struct BrokerClient {
    pub server_pid: u32,
    pub broker_pid: u32,
    pub initial_state: ServerState,
    writer: TcpStream,
    stop_flag: Arc<std::sync::atomic::AtomicBool>,
}

impl BrokerClient {
    /// Sends a console command to the brokered server's stdin pipe.
    pub fn send_command(&mut self, cmd: &str) -> Result<(), String> {
        let clean = cmd.trim().trim_start_matches('/').replace(['\r', '\n'], " ");
        let line = json!({ "op": "cmd", "cmd": clean }).to_string();
        writeln!(self.writer, "{line}")
            .and_then(|_| self.writer.flush())
            .map_err(|e| format!("Broker connection lost while sending command: {e}"))
    }

    /// Requests a graceful `stop` via the brokered server's stdin pipe.
    pub fn stop_graceful(&mut self) -> Result<(), String> {
        let line = json!({ "op": "stop" }).to_string();
        writeln!(self.writer, "{line}")
            .and_then(|_| self.writer.flush())
            .map_err(|e| format!("Broker connection lost while stopping server: {e}"))
    }

    /// Requests a hard kill of the brokered server process.
    pub fn force_kill(&mut self) -> Result<(), String> {
        let line = json!({ "op": "kill" }).to_string();
        writeln!(self.writer, "{line}")
            .and_then(|_| self.writer.flush())
            .map_err(|e| format!("Broker connection lost while killing server: {e}"))
    }

    /// Notifies the broker that the GUI is detaching (server keeps running).
    pub fn detach(&mut self) {
        self.stop_flag
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = writeln!(self.writer, "{}", json!({ "op": "detach" }));
        let _ = self.writer.flush();
        let _ = self.writer.shutdown(std::net::Shutdown::Both);
    }
}

impl Drop for BrokerClient {
    fn drop(&mut self) {
        self.detach();
    }
}

/// Attempts to connect to an existing broker described in `<working_dir>/.soulshale-gui-broker.json`.
///
/// Removes stale state files when the broker is no longer reachable.
pub fn try_connect(working_dir: &Path, tx: Sender<ProcessEvent>) -> Option<BrokerClient> {
    let info = BrokerInfo::load(working_dir)?;
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], info.port));
    let stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(500)) {
        Ok(s) => s,
        Err(_) => {
            BrokerInfo::remove(working_dir);
            return None;
        }
    };
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let mut writer = stream.try_clone().ok()?;
    let auth_line = json!({ "op": "auth", "token": info.token }).to_string();
    if writeln!(writer, "{auth_line}")
        .and_then(|_| writer.flush())
        .is_err()
    {
        return None;
    }

    let mut reader = BufReader::new(stream);
    let mut hello = String::new();
    if reader.read_line(&mut hello).ok()? == 0 {
        return None;
    }
    let hello_val: Value = serde_json::from_str(hello.trim()).ok()?;
    if hello_val.get("type").and_then(|v| v.as_str()) != Some("ok") {
        return None;
    }
    let server_pid = hello_val
        .get("server_pid")
        .and_then(|v| v.as_u64())
        .unwrap_or(info.server_pid as u64) as u32;
    let initial_state = parse_state_str(
        hello_val
            .get("state")
            .and_then(|v| v.as_str())
            .unwrap_or("running"),
    );

    // Clear read timeout for long-lived event streaming.
    let _ = reader.get_ref().set_read_timeout(None);
    let stop_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_for_thread = stop_flag.clone();

    thread::spawn(move || {
        let mut line = String::new();
        loop {
            if stop_for_thread.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let Ok(msg) = serde_json::from_str::<Value>(line.trim()) else {
                        continue;
                    };
                    match msg.get("type").and_then(|v| v.as_str()) {
                        Some("log") => {
                            if let Some(text) = msg.get("line").and_then(|v| v.as_str()) {
                                if tx
                                    .send(ProcessEvent::Log(LogLine::from_raw(text.to_string())))
                                    .is_err()
                                {
                                    return;
                                }
                            }
                        }
                        Some("exit") => {
                            let code = msg.get("code").and_then(|v| v.as_i64()).map(|c| c as i32);
                            let _ = tx.send(ProcessEvent::Exited(code));
                            return;
                        }
                        Some("state") => {
                            // Server state updates arrive implicitly via log parsing / exit.
                        }
                        _ => {}
                    }
                }
            }
        }
        if !stop_for_thread.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = tx.send(ProcessEvent::Exited(None));
        }
    });

    Some(BrokerClient {
        server_pid,
        broker_pid: info.broker_pid,
        initial_state,
        writer,
        stop_flag,
    })
}

/// Spawns a detached `soulshale-gui --broker` process and connects to it.
pub fn spawn_and_connect(
    spec: &BrokerLaunchSpec,
    tx: Sender<ProcessEvent>,
) -> Result<BrokerClient, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("Failed to locate current executable for broker: {e}"))?;
    let spec_path = spec.write_temp()?;

    let mut cmd = Command::new(&exe);
    cmd.arg("--broker")
        .arg("--broker-spec")
        .arg(&spec_path)
        .current_dir(&spec.working_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS | CREATE_NO_WINDOW);
    }

    if let Err(e) = cmd.spawn() {
        let _ = fs::remove_file(&spec_path);
        return Err(format!("Failed to spawn broker process: {e}"));
    }

    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        if let Some(client) = try_connect(&spec.working_dir, tx.clone()) {
            return Ok(client);
        }
        thread::sleep(Duration::from_millis(50));
    }

    Err("Timed out waiting for broker process to start".into())
}

/// Entrypoint for `soulshale-gui --broker --broker-spec <path>`.
pub fn run_broker_from_spec(spec_path: &Path) -> ExitCode {
    let spec = match BrokerLaunchSpec::read_and_remove(spec_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[SoulshaleBroker] {e}");
            return ExitCode::FAILURE;
        }
    };
    match run_broker_loop(spec, None) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("[SoulshaleBroker] {e}");
            ExitCode::FAILURE
        }
    }
}

struct BrokerShared {
    stdin: Option<ChildStdin>,
    child: Option<Child>,
    server_pid: u32,
    state: &'static str,
    logs: VecDeque<String>,
    clients: Vec<TcpStream>,
    exited: Option<Option<i32>>,
}

impl BrokerShared {
    fn push_log(&mut self, line: String) {
        if line.contains("Done (") && line.contains("For help, type") {
            self.state = "running";
        }
        if self.logs.len() >= LOG_RING_CAPACITY {
            self.logs.pop_front();
        }
        let payload = format!("{}\n", json!({ "type": "log", "line": line }));
        self.logs.push_back(line);
        self.broadcast(&payload);
    }

    fn set_state(&mut self, state: &'static str) {
        if self.state != state {
            self.state = state;
            let payload = format!("{}\n", json!({ "type": "state", "state": state }));
            self.broadcast(&payload);
        }
    }

    fn broadcast(&mut self, frame: &str) {
        self.clients.retain_mut(|stream| {
            stream
                .write_all(frame.as_bytes())
                .and_then(|_| stream.flush())
                .is_ok()
        });
    }
}

/// Runs the broker loop until the child process exits.
///
/// `ready_tx` (used by tests) receives the bound [`BrokerInfo`] once listening.
pub fn run_broker_loop(
    spec: BrokerLaunchSpec,
    ready_tx: Option<Sender<BrokerInfo>>,
) -> Result<(), String> {
    if !spec.server_bin.is_file() {
        return Err(format!(
            "Soulshale binary not found at: {}",
            spec.server_bin.display()
        ));
    }

    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Failed to bind broker loopback socket: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Failed to query broker socket addr: {e}"))?
        .port();
    let _ = listener.set_nonblocking(true);

    let mut cmd = Command::new(&spec.server_bin);
    cmd.current_dir(&spec.working_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if !spec.extra_args.is_empty() {
        cmd.args(&spec.extra_args);
    }
    if spec.accept_eula {
        cmd.env("SOULSHALE_EULA", "true");
    }
    cmd.env("CLICOLOR_FORCE", "1");
    cmd.env("FORCE_COLOR", "1");

    if let Some(java_home) = &spec.java_home {
        cmd.env("JAVA_HOME", java_home);
        let mut entries = vec![java_home.join("bin"), java_home.join("bin").join("server")];
        if let Some(existing) = std::env::var_os("PATH") {
            entries.extend(std::env::split_paths(&existing));
        }
        if let Ok(joined) = std::env::join_paths(entries) {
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
        .map_err(|e| format!("Failed to spawn {}: {e}", spec.server_bin.display()))?;
    let server_pid = child.id();
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let token = generate_token();
    let info = BrokerInfo {
        port,
        token: token.clone(),
        broker_pid: std::process::id(),
        server_pid,
    };
    info.save_atomic(&spec.working_dir)?;
    if let Some(tx) = ready_tx {
        let _ = tx.send(info.clone());
    }

    let shared = Arc::new(std::sync::Mutex::new(BrokerShared {
        stdin,
        child: Some(child),
        server_pid,
        state: "starting",
        logs: VecDeque::with_capacity(256),
        clients: Vec::new(),
        exited: None,
    }));

    if let Some(out) = stdout {
        spawn_pipe_forwarder(out, shared.clone());
    }
    if let Some(err) = stderr {
        spawn_pipe_forwarder(err, shared.clone());
    }

    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                let s = shared.clone();
                let expected = token.clone();
                thread::spawn(move || handle_client(stream, s, &expected));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => {}
        }

        let exited_now = {
            let mut guard = match shared.lock() {
                Ok(g) => g,
                Err(_) => break,
            };
            if let Some(child) = guard.child.as_mut() {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        let code = status.code();
                        guard.child = None;
                        guard.stdin = None;
                        guard.state = "stopped";
                        guard.exited = Some(code);
                        let frame = format!("{}\n", json!({ "type": "exit", "code": code }));
                        guard.broadcast(&frame);
                        true
                    }
                    Ok(None) => false,
                    Err(_) => {
                        guard.child = None;
                        guard.stdin = None;
                        guard.exited = Some(None);
                        true
                    }
                }
            } else {
                true
            }
        };

        if exited_now {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }

    // Give stdout/stderr forwarders a moment to flush final lines before exiting.
    thread::sleep(Duration::from_millis(120));
    BrokerInfo::remove(&spec.working_dir);
    Ok(())
}

fn spawn_pipe_forwarder<R: std::io::Read + Send + 'static>(
    reader: R,
    shared: Arc<std::sync::Mutex<BrokerShared>>,
) {
    thread::spawn(move || {
        let mut buf = BufReader::new(reader);
        let mut line = String::new();
        loop {
            line.clear();
            match buf.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let trimmed = line.trim_end_matches(&['\r', '\n'][..]).to_string();
                    if let Ok(mut guard) = shared.lock() {
                        guard.push_log(trimmed);
                    } else {
                        break;
                    }
                }
            }
        }
    });
}

fn handle_client(
    stream: TcpStream,
    shared: Arc<std::sync::Mutex<BrokerShared>>,
    expected_token: &str,
) {
    // On Windows, sockets accepted from a non-blocking listener inherit non-blocking mode!
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);

    // Require AUTH token on first line before revealing logs or accepting commands.
    let mut auth_line = String::new();
    if reader.read_line(&mut auth_line).ok().unwrap_or(0) == 0 || auth_line.len() > MAX_LINE_BYTES {
        return;
    }
    let Ok(auth_val) = serde_json::from_str::<Value>(auth_line.trim()) else {
        return;
    };
    let provided = auth_val
        .get("token")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if auth_val.get("op").and_then(|v| v.as_str()) != Some("auth")
        || !constant_time_eq(provided.as_bytes(), expected_token.as_bytes())
    {
        let _ = writeln!(writer, "{}", json!({ "type": "error", "error": "unauthorized" }));
        let _ = writer.flush();
        return;
    }

    // Clear read timeout for persistent control session.
    let _ = reader.get_ref().set_read_timeout(None);

    // Send hello + replay ring buffer + register client atomically under mutex.
    {
        let Ok(mut guard) = shared.lock() else {
            return;
        };
        let hello = json!({
            "type": "ok",
            "server_pid": guard.server_pid,
            "state": guard.state,
        });
        if writeln!(writer, "{hello}").and_then(|_| writer.flush()).is_err() {
            return;
        }
        for line in &guard.logs {
            let frame = json!({ "type": "log", "line": line });
            if writeln!(writer, "{frame}").is_err() {
                return;
            }
        }
        if let Some(code) = guard.exited {
            let _ = writeln!(writer, "{}", json!({ "type": "exit", "code": code }));
            let _ = writer.flush();
            return;
        }
        if writer.flush().is_err() {
            return;
        }
        if let Ok(cloned) = writer.try_clone() {
            guard.clients.push(cloned);
        }
    }

    let mut line = String::new();
    loop {
        line.clear();
        let n = match reader.read_line(&mut line) {
            Ok(n) => n,
            Err(_) => break,
        };
        if n == 0 || line.len() > MAX_LINE_BYTES {
            break;
        }
        let Ok(msg) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        match msg.get("op").and_then(|v| v.as_str()) {
            Some("cmd") => {
                if let Some(cmd_text) = msg.get("cmd").and_then(|v| v.as_str()) {
                    let clean = cmd_text.trim().trim_start_matches('/').replace(['\r', '\n'], " ");
                    if let Ok(mut guard) = shared.lock() {
                        if let Some(stdin) = guard.stdin.as_mut() {
                            let _ = writeln!(stdin, "{clean}").and_then(|_| stdin.flush());
                        }
                    }
                }
            }
            Some("stop") => {
                if let Ok(mut guard) = shared.lock() {
                    guard.set_state("stopping");
                    if let Some(stdin) = guard.stdin.as_mut() {
                        let _ = writeln!(stdin, "stop").and_then(|_| stdin.flush());
                    }
                }
            }
            Some("kill") => {
                if let Ok(mut guard) = shared.lock() {
                    guard.stdin = None;
                    if let Some(child) = guard.child.as_mut() {
                        let _ = child.kill();
                    }
                }
                break;
            }
            Some("detach") => break,
            _ => {}
        }
    }
}

fn parse_state_str(s: &str) -> ServerState {
    match s {
        "starting" => ServerState::Starting,
        "stopping" => ServerState::Stopping,
        "stopped" => ServerState::Stopped,
        _ => ServerState::Running,
    }
}

/// Constant-time equality comparison to avoid timing leaks on token auth.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn generate_token() -> String {
    let mut hasher = Sha256::new();
    for i in 0..4u64 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(i);
        hasher.update(h.finish().to_le_bytes());
    }
    hasher.update(std::process::id().to_le_bytes());
    if let Ok(dur) = SystemTime::now().duration_since(UNIX_EPOCH) {
        hasher.update(dur.as_nanos().to_le_bytes());
    }
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn constant_time_eq_works() {
        assert!(constant_time_eq(b"abcdef", b"abcdef"));
        assert!(!constant_time_eq(b"abcdef", b"abcdeg"));
        assert!(!constant_time_eq(b"abc", b"abcdef"));
    }

    #[test]
    fn broker_rejects_bad_token_replays_logs_and_stops_cleanly_after_reconnect() {
        let dir = tempfile::tempdir().expect("tempdir");
        #[cfg(windows)]
        let (bin, args) = (
            PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"),
            vec![
                "-NoProfile".into(),
                "-Command".into(),
                "[Console]::Out.WriteLine('BROKER_BOOT'); [Console]::Out.Flush(); $a=[Console]::In.ReadLine(); [Console]::Out.WriteLine('GOT:'+$a); [Console]::Out.Flush(); $b=[Console]::In.ReadLine(); [Console]::Out.WriteLine('STOPPING:'+$b); [Console]::Out.Flush()".into(),
            ],
        );
        #[cfg(not(windows))]
        let (bin, args) = (
            PathBuf::from("/bin/sh"),
            vec![
                "-c".into(),
                "echo BROKER_BOOT; read LINE; echo GOT:$LINE; read STOP; echo STOPPING:$STOP".into(),
            ],
        );

        let spec = BrokerLaunchSpec {
            server_bin: bin,
            working_dir: dir.path().to_path_buf(),
            extra_args: args,
            accept_eula: true,
            java_home: None,
        };
        let (ready_tx, ready_rx) = mpsc::channel();
        let loop_handle = thread::spawn(move || run_broker_loop(spec, Some(ready_tx)));
        let info = ready_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("broker ready");

        // Wrong token must be rejected immediately.
        let mut bad = TcpStream::connect(("127.0.0.1", info.port)).expect("connect bad");
        writeln!(bad, "{}", json!({ "op": "auth", "token": "wrong" })).unwrap();
        bad.flush().unwrap();
        let mut resp = String::new();
        BufReader::new(bad).read_line(&mut resp).unwrap();
        assert!(resp.contains("unauthorized"), "expected unauthorized, got {resp}");

        // First client connects, receives boot line, then detaches (simulating killed GUI).
        let (tx1, rx1) = mpsc::channel();
        let mut c1 = try_connect(dir.path(), tx1).expect("connect c1");
        let mut saw_boot = false;
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if let Ok(ProcessEvent::Log(l)) = rx1.recv_timeout(Duration::from_millis(100)) {
                if l.plain.contains("BROKER_BOOT") {
                    saw_boot = true;
                    break;
                }
            }
        }
        assert!(saw_boot, "c1 did not receive BROKER_BOOT");
        c1.detach();
        drop(c1);

        // Second client reconnects: must replay BROKER_BOOT, send command, and gracefully stop.
        let (tx2, rx2) = mpsc::channel();
        let mut c2 = try_connect(dir.path(), tx2).expect("connect c2");
        c2.send_command("hello_world").expect("send cmd");
        c2.stop_graceful().expect("stop graceful");

        let mut seen_logs = Vec::new();
        let mut saw_replay = false;
        let mut saw_cmd = false;
        let mut saw_stop = false;
        let mut saw_exit = false;
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline && !saw_exit {
            match rx2.recv_timeout(Duration::from_millis(100)) {
                Ok(ProcessEvent::Log(l)) => {
                    if l.plain.contains("BROKER_BOOT") {
                        saw_replay = true;
                    }
                    if l.plain.contains("GOT:hello_world") {
                        saw_cmd = true;
                    }
                    if l.plain.contains("STOPPING:stop") {
                        saw_stop = true;
                    }
                    seen_logs.push(l.plain);
                }
                Ok(ProcessEvent::Exited(_)) => saw_exit = true,
                Err(_) => {}
            }
        }

        assert!(saw_replay, "c2 did not get replayed BROKER_BOOT; seen={seen_logs:?}");
        assert!(saw_cmd, "child did not receive command via reconnected broker; seen={seen_logs:?}");
        assert!(saw_stop, "child did not receive graceful stop via reconnected broker; seen={seen_logs:?}");
        assert!(saw_exit, "did not receive Exited event; seen={seen_logs:?}");

        loop_handle.join().expect("join broker").expect("broker ok");
        assert!(
            !BrokerInfo::state_path(dir.path()).exists(),
            "broker state file should be cleaned up on exit"
        );
    }
}
