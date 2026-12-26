use egui::Color32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
    Debug,
    System,
}

impl LogLevel {
    pub fn label(self) -> &'static str {
        match self {
            LogLevel::Info => "INFO",
            LogLevel::Warn => "WARN",
            LogLevel::Error => "ERROR",
            LogLevel::Debug => "DEBUG",
            LogLevel::System => "GUI",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyledSpan {
    pub text: String,
    pub color: Option<Color32>,
    pub bold: bool,
}

#[derive(Debug, Clone)]
pub struct LogLine {
    pub raw: String,
    pub plain: String,
    pub spans: Vec<StyledSpan>,
    pub level: LogLevel,
}

impl LogLine {
    pub fn from_raw(raw: String) -> Self {
        let has_codes = raw.contains('\x1b') || raw.contains('§');
        let spans = if has_codes {
            parse_ansi_spans(&raw)
        } else {
            let level = detect_log_level(&raw);
            syntax_highlight_plain(&raw, level)
        };
        let plain: String = spans.iter().map(|s| s.text.as_str()).collect();
        let level = detect_log_level(&plain);
        Self {
            raw,
            plain,
            spans,
            level,
        }
    }

    pub fn system(msg: impl Into<String>) -> Self {
        let text = msg.into();
        let span = StyledSpan {
            text: text.clone(),
            color: Some(Color32::from_rgb(59, 130, 246)),
            bold: true,
        };
        Self {
            raw: text.clone(),
            plain: text,
            spans: vec![span],
            level: LogLevel::System,
        }
    }
}

pub fn detect_log_level(plain: &str) -> LogLevel {
    let upper = plain.to_ascii_uppercase();
    if upper.contains(" ERROR")
        || upper.contains("[ERROR]")
        || upper.contains("/ERROR]")
        || upper.contains("FATAL")
        || upper.contains("PANIC")
        || upper.contains("EXCEPTION")
    {
        LogLevel::Error
    } else if upper.contains(" WARN")
        || upper.contains("[WARN]")
        || upper.contains("/WARN]")
        || upper.contains("WARNING")
    {
        LogLevel::Warn
    } else if upper.contains(" DEBUG")
        || upper.contains("[DEBUG]")
        || upper.contains(" TRACE")
        || upper.contains("[TRACE]")
    {
        LogLevel::Debug
    } else {
        LogLevel::Info
    }
}

/// Syntax-highlight standard Minecraft / Soulshale log lines when ANSI codes are not emitted:
/// `[HH:MM:SS] [Thread/LEVEL]: [Plugin] message`
fn syntax_highlight_plain(line: &str, level: LogLevel) -> Vec<StyledSpan> {
    let mut spans = Vec::new();
    let mut rest = line;

    // 1. Leading timestamp `[HH:MM:SS]`
    if rest.starts_with('[') {
        if let Some(end) = rest.find(']') {
            let ts = &rest[..=end];
            if ts.len() >= 8 && ts.contains(':') {
                spans.push(StyledSpan {
                    text: ts.to_string(),
                    color: Some(Color32::from_rgb(115, 125, 145)),
                    bold: false,
                });
                rest = &rest[end + 1..];
            }
        }
    }

    // 2. Thread/Level bracket ` [Server thread/INFO]:`
    let trimmed_start = rest.trim_start_matches(' ');
    let lead_spaces = rest.len() - trimmed_start.len();
    if trimmed_start.starts_with('[') {
        if let Some(end) = trimmed_start.find(']') {
            let bracket = &trimmed_start[..=end];
            if bracket.contains('/') || bracket.eq_ignore_ascii_case("[INFO]") || bracket.eq_ignore_ascii_case("[WARN]") || bracket.eq_ignore_ascii_case("[ERROR]") {
                if lead_spaces > 0 {
                    spans.push(StyledSpan {
                        text: rest[..lead_spaces].to_string(),
                        color: None,
                        bold: false,
                    });
                }
                let lvl_color = match level {
                    LogLevel::Error => Color32::from_rgb(239, 68, 68),
                    LogLevel::Warn => Color32::from_rgb(234, 179, 8),
                    LogLevel::Debug => Color32::from_rgb(148, 163, 184),
                    LogLevel::Info | LogLevel::System => Color32::from_rgb(96, 165, 250),
                };
                spans.push(StyledSpan {
                    text: bracket.to_string(),
                    color: Some(lvl_color),
                    bold: matches!(level, LogLevel::Error | LogLevel::Warn),
                });
                rest = &trimmed_start[end + 1..];
                if let Some(after_colon) = rest.strip_prefix(':') {
                    spans.push(StyledSpan {
                        text: ":".to_string(),
                        color: Some(Color32::from_rgb(115, 125, 145)),
                        bold: false,
                    });
                    rest = after_colon;
                }
            }
        }
    }

    // 3. Optional plugin tag ` [MyWorldsStandalone]`
    let trimmed_msg = rest.trim_start_matches(' ');
    let msg_spaces = rest.len() - trimmed_msg.len();
    if trimmed_msg.starts_with('[') {
        if let Some(end) = trimmed_msg.find(']') {
            let tag = &trimmed_msg[..=end];
            if tag.len() <= 36 {
                if msg_spaces > 0 {
                    spans.push(StyledSpan {
                        text: rest[..msg_spaces].to_string(),
                        color: None,
                        bold: false,
                    });
                }
                spans.push(StyledSpan {
                    text: tag.to_string(),
                    color: Some(Color32::from_rgb(45, 212, 191)),
                    bold: true,
                });
                rest = &trimmed_msg[end + 1..];
            }
        }
    }

    // 4. Remainder colored by semantic status
    if !rest.is_empty() {
        let msg_color = match level {
            LogLevel::Error => Some(Color32::from_rgb(248, 113, 113)),
            LogLevel::Warn => Some(Color32::from_rgb(250, 204, 21)),
            LogLevel::Debug => Some(Color32::from_rgb(148, 163, 184)),
            _ => {
                if rest.contains("Enabling ") || rest.contains("Enabled ") || rest.contains("[PASS]") || rest.contains("Done (") {
                    Some(Color32::from_rgb(74, 222, 128))
                } else if rest.contains("Disabling ") || rest.contains("[FAIL]") {
                    Some(Color32::from_rgb(248, 113, 113))
                } else {
                    None
                }
            }
        };
        spans.push(StyledSpan {
            text: rest.to_string(),
            color: msg_color,
            bold: false,
        });
    }

    if spans.is_empty() {
        spans.push(StyledSpan {
            text: line.to_string(),
            color: None,
            bold: false,
        });
    }
    spans
}

/// Parse ANSI SGR escape sequences (`\x1b[...m`) and Minecraft legacy color codes (`§a`, `§c`, etc.).
pub fn parse_ansi_spans(input: &str) -> Vec<StyledSpan> {
    let mut spans = Vec::new();
    let mut current_color: Option<Color32> = None;
    let mut bold = false;
    let mut buf = String::new();

    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        // ANSI CSI sequence `\x1b[...m`
        if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'[' {
            if !buf.is_empty() {
                spans.push(StyledSpan {
                    text: std::mem::take(&mut buf),
                    color: current_color,
                    bold,
                });
            }
            i += 2;
            let start = i;
            while i < bytes.len() && !(bytes[i] >= 0x40 && bytes[i] <= 0x7e) {
                i += 1;
            }
            if i < bytes.len() {
                let final_byte = bytes[i];
                if final_byte == b'm' {
                    let params = &input[start..i];
                    apply_sgr(params, &mut current_color, &mut bold);
                }
                i += 1;
            }
        } else {
            let ch = input[i..].chars().next().unwrap();
            // Minecraft legacy formatting `§<code>`
            if ch == '§' {
                let next_idx = i + ch.len_utf8();
                if let Some(code_ch) = input[next_idx..].chars().next() {
                    if !buf.is_empty() {
                        spans.push(StyledSpan {
                            text: std::mem::take(&mut buf),
                            color: current_color,
                            bold,
                        });
                    }
                    apply_mc_code(code_ch.to_ascii_lowercase(), &mut current_color, &mut bold);
                    i = next_idx + code_ch.len_utf8();
                    continue;
                }
            }
            buf.push(ch);
            i += ch.len_utf8();
        }
    }

    if !buf.is_empty() {
        spans.push(StyledSpan {
            text: buf,
            color: current_color,
            bold,
        });
    }

    if spans.is_empty() {
        spans.push(StyledSpan {
            text: String::new(),
            color: None,
            bold: false,
        });
    }

    spans
}

fn apply_mc_code(code: char, color: &mut Option<Color32>, bold: &mut bool) {
    match code {
        '0' => *color = Some(Color32::from_rgb(75, 85, 99)),
        '1' => *color = Some(Color32::from_rgb(59, 130, 246)),
        '2' => *color = Some(Color32::from_rgb(34, 197, 94)),
        '3' => *color = Some(Color32::from_rgb(20, 184, 166)),
        '4' => *color = Some(Color32::from_rgb(220, 38, 38)),
        '5' => *color = Some(Color32::from_rgb(168, 85, 247)),
        '6' => *color = Some(Color32::from_rgb(245, 158, 11)),
        '7' => *color = Some(Color32::from_rgb(156, 163, 175)),
        '8' => *color = Some(Color32::from_rgb(107, 114, 128)),
        '9' => *color = Some(Color32::from_rgb(96, 165, 250)),
        'a' => *color = Some(Color32::from_rgb(74, 222, 128)),
        'b' => *color = Some(Color32::from_rgb(56, 189, 248)),
        'c' => *color = Some(Color32::from_rgb(248, 113, 113)),
        'd' => *color = Some(Color32::from_rgb(232, 121, 249)),
        'e' => *color = Some(Color32::from_rgb(250, 204, 21)),
        'f' => *color = None,
        'l' => *bold = true,
        'r' => {
            *color = None;
            *bold = false;
        }
        _ => {}
    }
}

fn apply_sgr(params: &str, color: &mut Option<Color32>, bold: &mut bool) {
    if params.is_empty() {
        *color = None;
        *bold = false;
        return;
    }

    let codes: Vec<u16> = params
        .split(';')
        .filter_map(|p| p.parse::<u16>().ok())
        .collect();

    let mut idx = 0;
    while idx < codes.len() {
        match codes[idx] {
            0 => {
                *color = None;
                *bold = false;
            }
            1 => *bold = true,
            22 => *bold = false,
            30 => *color = Some(Color32::from_rgb(107, 114, 128)),
            31 => *color = Some(Color32::from_rgb(248, 113, 113)),
            32 => *color = Some(Color32::from_rgb(74, 222, 128)),
            33 => *color = Some(Color32::from_rgb(250, 204, 21)),
            34 => *color = Some(Color32::from_rgb(96, 165, 250)),
            35 => *color = Some(Color32::from_rgb(192, 132, 252)),
            36 => *color = Some(Color32::from_rgb(34, 211, 238)),
            37 => *color = Some(Color32::from_rgb(229, 231, 235)),
            39 => *color = None,
            90 => *color = Some(Color32::from_rgb(156, 163, 175)),
            91 => *color = Some(Color32::from_rgb(252, 165, 165)),
            92 => *color = Some(Color32::from_rgb(134, 239, 172)),
            93 => *color = Some(Color32::from_rgb(253, 224, 71)),
            94 => *color = Some(Color32::from_rgb(147, 197, 253)),
            95 => *color = Some(Color32::from_rgb(216, 180, 254)),
            96 => *color = Some(Color32::from_rgb(103, 232, 249)),
            97 => *color = Some(Color32::from_rgb(255, 255, 255)),
            38 if idx + 4 < codes.len() && codes[idx + 1] == 2 => {
                *color = Some(Color32::from_rgb(
                    codes[idx + 2].min(255) as u8,
                    codes[idx + 3].min(255) as u8,
                    codes[idx + 4].min(255) as u8,
                ));
                idx += 4;
            }
            _ => {}
        }
        idx += 1;
    }
}
