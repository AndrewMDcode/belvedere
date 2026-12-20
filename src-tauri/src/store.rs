//! Saves rules, settings and the activity log as JSON files in the app config folder
//! (on Windows: %APPDATA%\app.belvedere.desktop). Never in Program Files.

use belvedere_core::Rule;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{fs, path::{Path, PathBuf}};

#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub id: String,
    #[serde(flatten)]
    pub rule: Rule,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    pub check_every_minutes: u32,
    pub start_at_login: bool,
    /// Skip files changed in the last N seconds (half-written downloads).
    pub settle_seconds: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { check_every_minutes: 5, start_at_login: true, settle_seconds: 60 }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Activity {
    pub id: String,
    pub time: String,
    pub rule: String,
    /// moved, copied, renamed, recycled, deleted, error
    pub kind: String,
    pub from: String,
    pub to: Option<String>,
    pub ok: bool,
    pub message: Option<String>,
    #[serde(default)]
    pub undone: bool,
}

pub struct Store {
    dir: PathBuf,
    pub rules: Vec<Entry>,
    pub settings: Settings,
    pub activity: Vec<Activity>,
}

const MAX_ACTIVITY: usize = 500;

impl Store {
    pub fn load(dir: PathBuf) -> Store {
        let _ = fs::create_dir_all(&dir);
        Store {
            rules: read_json(&dir.join("rules.json")),
            settings: read_json(&dir.join("settings.json")),
            activity: read_json(&dir.join("activity.json")),
            dir,
        }
    }

    pub fn save_rules(&self) -> Result<(), String> { write_json(&self.dir.join("rules.json"), &self.rules) }
    pub fn save_settings(&self) -> Result<(), String> { write_json(&self.dir.join("settings.json"), &self.settings) }
    pub fn save_activity(&mut self) -> Result<(), String> {
        let n = self.activity.len();
        if n > MAX_ACTIVITY {
            self.activity.drain(0..n - MAX_ACTIVITY);
        }
        write_json(&self.dir.join("activity.json"), &self.activity)
    }
}

pub fn new_id() -> String {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{n:x}")
}

fn read_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|_| {
            // Keep the broken file so nothing is lost, then start clean.
            let _ = fs::rename(path, path.with_extension("broken.json"));
            T::default()
        }),
        Err(_) => T::default(),
    }
}

/// Write to a temp file first, then swap. A crash cannot leave half a file.
fn write_json<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text).map_err(|e| format!("could not save {}: {e}", path.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("could not save {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_json_matches_what_the_screens_send() {
        // This is the shape ui/app.js sends. If this breaks, saving rules in the GUI breaks.
        let json = r#"{"id":"","name":"PDFs","folder":"C:/x","enabled":false,"recursive":false,
          "match_mode":"all",
          "conditions":[{"kind":"text","subject":"extension","test":{"op":"is","value":"pdf"}},
                        {"kind":"modified","test":"not_in_the_last","amount":14,"unit":"days"},
                        {"kind":"size","test":"greater_than","value":5,"unit":"mb"},
                        {"kind":"text","subject":"name","test":{"op":"contains_one_of","value":["a","b"]}}],
          "action":{"kind":"move","destination":"PDF"}}"#;
        let e: Entry = serde_json::from_str(json).unwrap();
        assert_eq!(e.rule.conditions.len(), 4);
        let back: Entry = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(back.rule, e.rule);
    }

    #[test]
    fn broken_file_is_kept_and_defaults_used() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("rules.json"), "{ not json").unwrap();
        let s = Store::load(d.path().to_path_buf());
        assert!(s.rules.is_empty());
        assert!(d.path().join("rules.broken.json").exists());
    }
}
