#[derive(Debug, Clone, PartialEq)]
pub enum LogEvent {
    ServerReady,
    PlayerJoined {
        name: String,
        ip: Option<String>,
        uuid: Option<String>,
    },
    PlayerLeft(String),
    PlayerListSnapshot(Vec<String>),
    TpsSample {
        tps_5s: f32,
        tps_1m: f32,
        tps_5m: f32,
    },
    UpdateAvailable(String),
    OpenBukkitFound(usize),
    JavaPluginEnabled(String),
    JavaPluginDisabled(String),
    RustPluginEnabled(String),
    RustPluginDisabled(String),
}

/// Inspect a plain (ANSI-stripped) log line for server lifecycle, TPS, updates, plugins, and players.
pub fn parse_log_event(plain: &str) -> Option<LogEvent> {
    let trimmed = plain.trim();

    if (trimmed.contains("Done (") && trimmed.contains("For help, type"))
        || trimmed.contains("Listening on ")
        || trimmed.contains("Server ready")
    {
        return Some(LogEvent::ServerReady);
    }

    if let Some(idx) = trimmed.find("A new Soulshale version is available:") {
        let rest = trimmed[idx + "A new Soulshale version is available:".len()..].trim();
        let full = rest
            .split("You are running")
            .next()
            .unwrap_or(rest)
            .trim()
            .trim_end_matches('.');
        if !full.is_empty() {
            return Some(LogEvent::UpdateAvailable(full.to_string()));
        }
    }

    // Open Bukkit Layer detected Java plugins
    if let Some(idx) = trimmed.find("Found ") {
        if let Some(end) = trimmed[idx..].find(" Paper/Spigot plugin") {
            let num_str = trimmed[idx + "Found ".len()..idx + end].trim();
            if let Ok(count) = num_str.parse::<usize>() {
                return Some(LogEvent::OpenBukkitFound(count));
            }
        }
    }

    // Rust native plugin enabled/disabled: "Enabled plugin hello 1.0.0" / "Disabling plugin hello"
    if let Some(idx) = trimmed.find("Enabled plugin ") {
        let rest = trimmed[idx + "Enabled plugin ".len()..].trim();
        if let Some(name) = rest.split_whitespace().next() {
            if !name.is_empty() {
                return Some(LogEvent::RustPluginEnabled(name.to_string()));
            }
        }
    }
    if let Some(idx) = trimmed.find("Disabling plugin ") {
        let rest = trimmed[idx + "Disabling plugin ".len()..].trim();
        if let Some(name) = rest.split_whitespace().next() {
            if !name.is_empty() {
                return Some(LogEvent::RustPluginDisabled(name.to_string()));
            }
        }
    }

    // Java plugin enabled: "[MyWorldsStandalone] Enabling MyWorldsStandalone v1.0.0"
    if let Some(idx) = trimmed.find("] Enabling ") {
        let rest = trimmed[idx + "] Enabling ".len()..].trim();
        if let Some(name) = rest.split_whitespace().next() {
            if !name.is_empty() {
                return Some(LogEvent::JavaPluginEnabled(name.to_string()));
            }
        }
    }

    // Java plugin disabled or failed: "[AxTrade] Disabling AxTrade v1.28.2", "Error enabling EconomyGUI:", "Could not load Foo.jar:"
    if let Some(idx) = trimmed.find("] Disabling ") {
        let rest = trimmed[idx + "] Disabling ".len()..].trim();
        if let Some(name) = rest.split_whitespace().next() {
            if !name.is_empty() {
                return Some(LogEvent::JavaPluginDisabled(name.to_string()));
            }
        }
    }
    if let Some(idx) = trimmed.find("Error enabling ") {
        let rest = trimmed[idx + "Error enabling ".len()..].trim();
        if let Some(name) = rest.split(&[':', ' '][..]).next() {
            if !name.is_empty() {
                return Some(LogEvent::JavaPluginDisabled(name.to_string()));
            }
        }
    }
    if let Some(idx) = trimmed.find("Could not load ") {
        let rest = trimmed[idx + "Could not load ".len()..].trim();
        if let Some(token) = rest.split(&[':', ' '][..]).next() {
            let clean = token.trim_end_matches(".jar");
            if !clean.is_empty() && !clean.eq_ignore_ascii_case("plugin") {
                return Some(LogEvent::JavaPluginDisabled(clean.to_string()));
            }
        }
    }

    // TPS output (Soulshale/Paper): "TPS from last 5s, 1m, 5m: 20.00, 19.99, 19.99"
    if let Some(idx) = trimmed.find("TPS from last") {
        if let Some(colon) = trimmed[idx..].find(':') {
            let after = trimmed[idx + colon + 1..].trim();
            let nums: Vec<f32> = after
                .split(',')
                .filter_map(|p| p.trim().trim_start_matches('*').parse::<f32>().ok())
                .collect();
            if let Some(&first) = nums.first() {
                let s5 = first;
                let m1 = *nums.get(1).unwrap_or(&first);
                let m5 = *nums.get(2).unwrap_or(&m1);
                return Some(LogEvent::TpsSample {
                    tps_5s: s5,
                    tps_1m: m1,
                    tps_5m: m5,
                });
            }
        }
    }

    // TPS output (CMI / Spigot compact): "TPS: 20.0 20.0 20.0 20.0 20.0"
    if let Some(idx) = trimmed.find("TPS:") {
        let after = trimmed[idx + "TPS:".len()..].trim();
        let nums: Vec<f32> = after
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter_map(|p| p.trim().trim_start_matches('*').parse::<f32>().ok())
            .collect();
        if let Some(&first) = nums.first() {
            let s5 = first;
            let m1 = *nums.get(1).unwrap_or(&first);
            let m5 = *nums.get(2).unwrap_or(&m1);
            return Some(LogEvent::TpsSample {
                tps_5s: s5,
                tps_1m: m1,
                tps_5m: m5,
            });
        }
    }

    // Soulshale net login: "Steve (uuid) logged in from 127.0.0.1:54199"
    if let Some(idx) = trimmed.find(" logged in from ") {
        let before = trimmed[..idx].trim();
        let ip = trimmed[idx + " logged in from ".len()..]
            .split_whitespace()
            .next()
            .map(|s| s.to_string());
        if let (Some(open), Some(close)) = (before.rfind('('), before.rfind(')')) {
            if close > open {
                let uuid = before[open + 1..close].trim().to_string();
                if let Some(name) = extract_last_token(&before[..open]) {
                    return Some(LogEvent::PlayerJoined {
                        name,
                        ip,
                        uuid: Some(uuid),
                    });
                }
            }
        }
    }

    // Soulshale / Vanilla entity login: "Steve[127.0.0.1:54199] logged in with entity id 1 at ..."
    if let Some(idx) = trimmed.find(" logged in with entity id") {
        let before = trimmed[..idx].trim();
        if let Some(open) = before.rfind('[') {
            let ip = before[open + 1..].trim_end_matches(']').to_string();
            if let Some(name) = extract_last_token(&before[..open]) {
                return Some(LogEvent::PlayerJoined {
                    name,
                    ip: if ip.is_empty() { None } else { Some(ip) },
                    uuid: None,
                });
            }
        }
    }

    // Vanilla / Paper join: "<name> joined the game"
    if let Some(idx) = trimmed.find(" joined the game") {
        if let Some(name) = extract_last_token(&trimmed[..idx]) {
            return Some(LogEvent::PlayerJoined {
                name,
                ip: None,
                uuid: None,
            });
        }
    }

    // Leave / disconnect patterns
    for needle in [" left the game", " lost connection:", " disconnected"] {
        if let Some(idx) = trimmed.find(needle) {
            if let Some(name) = extract_last_token(&trimmed[..idx]) {
                return Some(LogEvent::PlayerLeft(name));
            }
        }
    }

    // `list` command output
    if let Some(idx) = trimmed.find("players online:") {
        let after = trimmed[idx + "players online:".len()..].trim();
        let players = if after.is_empty() {
            Vec::new()
        } else {
            after
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        };
        return Some(LogEvent::PlayerListSnapshot(players));
    }

    None
}

fn extract_last_token(prefix: &str) -> Option<String> {
    let token = prefix.split_whitespace().last()?.trim_matches(|c: char| {
        !c.is_ascii_alphanumeric() && c != '_' && c != '.' && c != '-'
    });
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}
