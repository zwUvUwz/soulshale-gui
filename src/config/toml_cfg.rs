use std::fs;
use std::path::Path;
use toml_edit::{value, DocumentMut, Item, Table};

pub const SOULSHALE_PROFILES: &[&str] = &[
    "vanilla",
    "balanced",
    "spigot",
    "performance",
    "crowd",
];

#[derive(Debug, Clone)]
pub struct SoulshaleToml {
    pub raw: String,
    pub profile: String,
    pub budget_cpu: String,
    pub budget_memory: String,
    pub parallel_dimensions: Option<bool>,
    pub openbukkit_auto_setup: bool,
    pub openbukkit_auto_update: bool,
}

impl Default for SoulshaleToml {
    fn default() -> Self {
        Self {
            raw: String::new(),
            profile: "balanced".to_string(),
            budget_cpu: String::new(),
            budget_memory: String::new(),
            parallel_dimensions: None,
            openbukkit_auto_setup: true,
            openbukkit_auto_update: false,
        }
    }
}

impl SoulshaleToml {
    pub fn load(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Self::parse(raw)
    }

    pub fn parse(raw: String) -> Result<Self, String> {
        let doc = raw
            .parse::<DocumentMut>()
            .map_err(|e| format!("Invalid TOML syntax: {e}"))?;

        let profile = doc
            .get("profile")
            .and_then(|v| v.as_str())
            .unwrap_or("balanced")
            .to_string();

        let budget_cpu = doc
            .get("performance")
            .and_then(|p| p.get("budget"))
            .and_then(|b| b.get("cpu"))
            .and_then(|v| {
                v.as_float()
                    .map(|f| f.to_string())
                    .or_else(|| v.as_integer().map(|i| i.to_string()))
            })
            .unwrap_or_default();

        let budget_memory = doc
            .get("performance")
            .and_then(|p| p.get("budget"))
            .and_then(|b| b.get("memory"))
            .and_then(|v| v.as_integer().map(|i| i.to_string()))
            .unwrap_or_default();

        let parallel_dimensions = doc
            .get("performance")
            .and_then(|p| p.get("tick"))
            .and_then(|t| t.get("parallel-dimensions"))
            .and_then(|v| v.as_bool());

        let ob = doc.get("plugins").and_then(|p| p.get("openbukkit"));
        let openbukkit_auto_setup = ob
            .and_then(|t| t.get("auto-setup"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let openbukkit_auto_update = ob
            .and_then(|t| t.get("auto-update"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        Ok(Self {
            raw,
            profile,
            budget_cpu,
            budget_memory,
            parallel_dimensions,
            openbukkit_auto_setup,
            openbukkit_auto_update,
        })
    }

    /// Apply structured form fields back onto the comment-preserving `toml_edit` document.
    pub fn sync_fields_to_raw(&mut self) -> Result<(), String> {
        let mut doc = self
            .raw
            .parse::<DocumentMut>()
            .map_err(|e| format!("Invalid TOML syntax: {e}"))?;

        doc["profile"] = value(self.profile.clone());

        if !self.budget_cpu.trim().is_empty() {
            let cpu_val: f64 = self
                .budget_cpu
                .trim()
                .parse()
                .map_err(|_| "performance.budget.cpu must be a number (e.g. 0.0 or 4.0)".to_string())?;
            ensure_nested_table(&mut doc, &["performance", "budget"])["cpu"] = value(cpu_val);
        }

        if !self.budget_memory.trim().is_empty() {
            let mem_val: i64 = self
                .budget_memory
                .trim()
                .parse()
                .map_err(|_| "performance.budget.memory must be an integer in MiB (e.g. 2048)".to_string())?;
            ensure_nested_table(&mut doc, &["performance", "budget"])["memory"] = value(mem_val);
        }

        if let Some(pd) = self.parallel_dimensions {
            ensure_nested_table(&mut doc, &["performance", "tick"])["parallel-dimensions"] =
                value(pd);
        }

        let ob = ensure_nested_table(&mut doc, &["plugins", "openbukkit"]);
        ob["auto-setup"] = value(self.openbukkit_auto_setup);
        ob["auto-update"] = value(self.openbukkit_auto_update);

        self.raw = doc.to_string();
        Ok(())
    }

    pub fn validate_raw(raw: &str) -> Result<(), String> {
        raw.parse::<DocumentMut>()
            .map(|_| ())
            .map_err(|e| format!("TOML syntax error: {e}"))
    }

    pub fn save_raw(&self, path: &Path) -> Result<(), String> {
        Self::validate_raw(&self.raw)?;
        fs::write(path, &self.raw)
            .map_err(|e| format!("Failed to write {}: {e}", path.display()))
    }
}

fn ensure_nested_table<'a>(doc: &'a mut DocumentMut, keys: &[&str]) -> &'a mut Table {
    let mut table = doc.as_table_mut();
    for &key in keys {
        if !table.contains_key(key) || !table[key].is_table() {
            let mut new_tbl = Table::new();
            new_tbl.set_implicit(false);
            table[key] = Item::Table(new_tbl);
        }
        table = table[key].as_table_mut().expect("table ensured");
    }
    table
}
