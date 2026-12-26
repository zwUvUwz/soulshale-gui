use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
enum PropLine {
    Raw(String),
    Entry { key: String, value: String },
}

/// Lossless `server.properties` editor that preserves comments, blank lines, and key ordering.
#[derive(Debug, Clone, Default)]
pub struct ServerProperties {
    lines: Vec<PropLine>,
    index: HashMap<String, usize>,
}

impl ServerProperties {
    pub fn load(path: &Path) -> Result<Self, String> {
        let content = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Ok(Self::parse(&content))
    }

    pub fn parse(content: &str) -> Self {
        let mut props = Self::default();
        for raw_line in content.lines() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
                props.lines.push(PropLine::Raw(raw_line.to_string()));
                continue;
            }
            if let Some((k, v)) = raw_line.split_once('=') {
                let key = k.trim().to_string();
                let value = v.to_string();
                let idx = props.lines.len();
                props.index.insert(key.clone(), idx);
                props.lines.push(PropLine::Entry { key, value });
            } else {
                props.lines.push(PropLine::Raw(raw_line.to_string()));
            }
        }
        props
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        let &idx = self.index.get(key)?;
        match &self.lines[idx] {
            PropLine::Entry { value, .. } => Some(value.as_str()),
            PropLine::Raw(_) => None,
        }
    }

    pub fn get_or(&self, key: &str, default: &str) -> String {
        self.get(key).unwrap_or(default).to_string()
    }

    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        self.get(key)
            .map(|v| v.trim().eq_ignore_ascii_case("true"))
            .unwrap_or(default)
    }

    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        let key = key.into();
        let value = value.into();
        if let Some(&idx) = self.index.get(&key) {
            self.lines[idx] = PropLine::Entry { key, value };
        } else {
            let idx = self.lines.len();
            self.index.insert(key.clone(), idx);
            self.lines.push(PropLine::Entry { key, value });
        }
    }

    pub fn serialize(&self) -> String {
        let mut out = String::new();
        for (i, line) in self.lines.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            match line {
                PropLine::Raw(s) => out.push_str(s),
                PropLine::Entry { key, value } => {
                    out.push_str(key);
                    out.push('=');
                    out.push_str(value);
                }
            }
        }
        out.push('\n');
        out
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        fs::write(path, self.serialize())
            .map_err(|e| format!("Failed to write {}: {e}", path.display()))
    }

    pub fn validate(&self) -> Vec<(&'static str, PropValidationError)> {
        let mut errs = Vec::new();
        for key in ["server-port", "rcon.port"] {
            if let Some(val) = self.get(key) {
                if parse_port(val).is_none() {
                    errs.push((key, PropValidationError::InvalidPort));
                }
            }
        }
        if let Some(val) = self.get("max-players") {
            if !val.trim().parse::<u32>().map(|n| n >= 1).unwrap_or(false) {
                errs.push(("max-players", PropValidationError::InvalidPositiveInt));
            }
        }
        for key in ["view-distance", "simulation-distance"] {
            if let Some(val) = self.get(key) {
                if !val
                    .trim()
                    .parse::<u32>()
                    .map(|n| (2..=32).contains(&n))
                    .unwrap_or(false)
                {
                    errs.push((key, PropValidationError::InvalidDistance));
                }
            }
        }
        if let Some(val) = self.get("level-name") {
            if val.trim().is_empty() {
                errs.push(("level-name", PropValidationError::EmptyValue));
            }
        }
        errs
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropValidationError {
    InvalidPort,
    InvalidPositiveInt,
    InvalidDistance,
    EmptyValue,
}

fn parse_port(s: &str) -> Option<u16> {
    let p = s.trim().parse::<u16>().ok()?;
    if p >= 1 {
        Some(p)
    } else {
        None
    }
}
