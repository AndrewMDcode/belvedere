//! Runs rules: on a timer, and when the user presses "Run now". Also builds previews and undo.

use crate::store::{new_id, Activity, Entry, Store};
use crate::AppState;
use belvedere_core::{apply, plan, Action, Outcome, PlanOptions};
use serde::Serialize;
use std::{fs, path::Path, sync::atomic::Ordering, time::Duration};

#[derive(Serialize)]
pub struct Preview {
    pub file: String,
    pub what: String,
    pub target: Option<String>,
}

fn opts(settle: u32) -> PlanOptions {
    PlanOptions { settle_time: Duration::from_secs(settle as u64), ..PlanOptions::default() }
}

fn describe(a: &Action) -> &'static str {
    match a {
        Action::Move { .. } => "Move",
        Action::Copy { .. } => "Copy",
        Action::Rename { .. } => "Rename",
        Action::Recycle => "Send to Recycle Bin",
        Action::DeletePermanently => "Delete permanently",
    }
}

/// Dry run for the editor. Ignores the "enabled" switch so a new rule can be previewed.
pub fn preview(entry: &Entry, settle: u32) -> Result<Vec<Preview>, String> {
    let mut rule = entry.rule.clone();
    rule.enabled = true;
    let planned = plan(&rule, &opts(settle)).map_err(|e| e.to_string())?;
    Ok(planned
        .into_iter()
        .take(200)
        .map(|p| Preview {
            file: p.file.display().to_string(),
            what: describe(&p.action).to_string(),
            target: p.target.map(|t| t.display().to_string()),
        })
        .collect())
}

/// Run every enabled rule once. Returns the number of files handled.
pub fn run_all(state: &AppState) -> usize {
    // Only one run at a time (timer and "Run now" must not overlap).
    let Ok(_guard) = state.running.try_lock() else { return 0 };
    if state.paused.0.load(Ordering::SeqCst) {
        return 0;
    }
    let (rules, settle) = {
        let s = state.store.lock().unwrap();
        (s.rules.clone(), s.settings.settle_seconds)
    };
    let mut log = vec![];
    for entry in rules.iter().filter(|e| e.rule.enabled) {
        match plan(&entry.rule, &opts(settle)) {
            Err(e) => log.push(activity(&entry.rule.name, "error", "", None, false, Some(e.to_string()))),
            Ok(items) => {
                for item in items {
                    let from = item.file.display().to_string();
                    match apply(&item, &entry.rule.folder) {
                        Ok(o) => log.push(from_outcome(&entry.rule.name, o)),
                        Err(e) => log.push(activity(&entry.rule.name, "error", &from, None, false, Some(e.to_string()))),
                    }
                }
            }
        }
    }
    let n = log.len();
    if n > 0 {
        let mut s = state.store.lock().unwrap();
        s.activity.extend(log);
        let _ = s.save_activity();
    }
    n
}

fn from_outcome(rule: &str, o: Outcome) -> Activity {
    let p = |x: &Path| x.display().to_string();
    match o {
        Outcome::Moved { from, to } => activity(rule, "moved", &p(&from), Some(p(&to)), true, None),
        Outcome::Copied { from, to } => activity(rule, "copied", &p(&from), Some(p(&to)), true, None),
        Outcome::Renamed { from, to } => activity(rule, "renamed", &p(&from), Some(p(&to)), true, None),
        Outcome::Recycled { from } => activity(rule, "recycled", &p(&from), None, true, None),
        Outcome::Deleted { from } => activity(rule, "deleted", &p(&from), None, true, None),
    }
}

fn activity(rule: &str, kind: &str, from: &str, to: Option<String>, ok: bool, message: Option<String>) -> Activity {
    Activity {
        id: new_id(),
        time: chrono::Local::now().to_rfc3339(),
        rule: rule.to_string(),
        kind: kind.to_string(),
        from: from.to_string(),
        to,
        ok,
        message,
        undone: false,
    }
}

/// Undo a move or rename. Copies, Recycle Bin and deletes are not undone here
/// (restore from the Recycle Bin in Windows).
pub fn undo(store: &mut Store, id: &str) -> Result<(), String> {
    let a = store.activity.iter_mut().find(|a| a.id == id).ok_or("activity not found")?;
    if a.undone {
        return Err("already undone".into());
    }
    if a.kind != "moved" && a.kind != "renamed" {
        return Err("only moves and renames can be undone".into());
    }
    let to = a.to.clone().ok_or("no target recorded")?;
    let (from, to) = (Path::new(&a.from).to_path_buf(), Path::new(&to).to_path_buf());
    if !to.exists() {
        return Err("the file is no longer there".into());
    }
    if from.exists() {
        return Err("a file with the original name already exists".into());
    }
    if let Some(dir) = from.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    if fs::rename(&to, &from).is_err() {
        fs::copy(&to, &from).map_err(|e| e.to_string())?;
        fs::remove_file(&to).map_err(|e| e.to_string())?;
    }
    a.undone = true;
    store.save_activity()
}
