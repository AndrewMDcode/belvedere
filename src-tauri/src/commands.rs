use crate::runner::{self, Preview};
use crate::store::{new_id, Activity, Entry, Settings};
use crate::AppState;
use serde::Serialize;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt;

#[derive(Serialize)]
pub struct Snapshot {
    rules: Vec<Entry>,
    settings: Settings,
    activity: Vec<Activity>,
    paused: bool,
}

#[tauri::command]
pub async fn get_state(state: State<'_, AppState>) -> Result<Snapshot, String> {
    let s = state.store.lock().unwrap();
    let mut activity = s.activity.clone();
    activity.reverse(); // newest first
    Ok(Snapshot {
        rules: s.rules.clone(),
        settings: s.settings.clone(),
        activity,
        paused: state.paused.0.load(Ordering::SeqCst),
    })
}

/// Add (empty id) or update a rule. New rules arrive switched off by the editor.
#[tauri::command]
pub async fn save_rule(state: State<'_, AppState>, mut entry: Entry) -> Result<Entry, String> {
    if entry.rule.name.trim().is_empty() {
        return Err("Give the rule a name.".into());
    }
    if entry.rule.folder.as_os_str().is_empty() {
        return Err("Choose a folder to watch.".into());
    }
    if entry.rule.conditions.is_empty() {
        return Err("Add at least one condition.".into());
    }
    let mut s = state.store.lock().unwrap();
    if entry.id.is_empty() {
        entry.id = new_id();
        s.rules.push(entry.clone());
    } else if let Some(slot) = s.rules.iter_mut().find(|e| e.id == entry.id) {
        *slot = entry.clone();
    } else {
        s.rules.push(entry.clone());
    }
    s.save_rules()?;
    Ok(entry)
}

#[tauri::command]
pub async fn delete_rule(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut s = state.store.lock().unwrap();
    s.rules.retain(|e| e.id != id);
    s.save_rules()
}

#[tauri::command]
pub async fn set_rule_enabled(state: State<'_, AppState>, id: String, enabled: bool) -> Result<(), String> {
    let mut s = state.store.lock().unwrap();
    let e = s.rules.iter_mut().find(|e| e.id == id).ok_or("rule not found")?;
    e.rule.enabled = enabled;
    s.save_rules()
}

#[tauri::command]
pub async fn preview_rule(state: State<'_, AppState>, entry: Entry) -> Result<Vec<Preview>, String> {
    let settle = state.store.lock().unwrap().settings.settle_seconds;
    runner::preview(&entry, settle)
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, state: State<'_, AppState>, settings: Settings) -> Result<(), String> {
    if settings.check_every_minutes == 0 {
        return Err("Check interval must be at least 1 minute.".into());
    }
    let launch = app.autolaunch();
    let _ = if settings.start_at_login { launch.enable() } else { launch.disable() };
    let mut s = state.store.lock().unwrap();
    s.settings = settings;
    s.save_settings()
}

#[tauri::command]
pub async fn run_now(state: State<'_, AppState>) -> Result<usize, String> {
    Ok(runner::run_all(&state))
}

#[tauri::command]
pub async fn undo_activity(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut s = state.store.lock().unwrap();
    runner::undo(&mut s, &id)
}

#[tauri::command]
pub async fn clear_activity(state: State<'_, AppState>) -> Result<(), String> {
    let mut s = state.store.lock().unwrap();
    s.activity.clear();
    s.save_activity()
}
