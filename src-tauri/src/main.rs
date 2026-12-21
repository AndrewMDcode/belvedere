// Hide the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod runner;
mod store;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

/// Shared "paused" flag. The rule runner (later step) reads this.
#[derive(Clone, Default)]
pub struct Paused(pub Arc<AtomicBool>);

pub struct AppState {
    pub store: Mutex<store::Store>,
    pub paused: Paused,
    pub running: Mutex<()>,
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        // A second launch opens the first window instead of starting a copy.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        // Per-user start at login (no admin rights needed).
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::save_rule,
            commands::delete_rule,
            commands::set_rule_enabled,
            commands::preview_rule,
            commands::save_settings,
            commands::run_now,
            commands::undo_activity,
            commands::clear_activity,
        ])
        .setup(|app| {
            let paused = Paused::default();
            let store = store::Store::load(app.path().app_config_dir()?);

            // Keep Windows start-at-login in step with the saved setting.
            let launch = app.autolaunch();
            let want = store.settings.start_at_login;
            if want != launch.is_enabled().unwrap_or(false) {
                let _ = if want { launch.enable() } else { launch.disable() };
            }

            app.manage(AppState { store: Mutex::new(store), paused: paused.clone(), running: Mutex::new(()) });

            // Timer: run all enabled rules every N minutes.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let mut last = Instant::now();
                loop {
                    std::thread::sleep(Duration::from_secs(5));
                    let state = handle.state::<AppState>();
                    let every = state.store.lock().unwrap().settings.check_every_minutes.max(1) as u64;
                    if last.elapsed() >= Duration::from_secs(every * 60) {
                        last = Instant::now();
                        runner::run_all(&state);
                    }
                }
            });

            let open = MenuItem::with_id(app, "open", "Open Belvedere", true, None::<&str>)?;
            let pause = CheckMenuItem::with_id(app, "pause", "Pause rules", true, false, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &pause, &sep, &quit])?;

            let pause_item = pause.clone();
            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Belvedere")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "open" => show_main(app),
                    "pause" => {
                        let now = pause_item.is_checked().unwrap_or(false);
                        paused.0.store(now, Ordering::SeqCst);
                        if let Some(tray) = app.tray_by_id("main") {
                            let _ = tray.set_tooltip(Some(if now { "Belvedere (paused)" } else { "Belvedere" }));
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;

            // First run: show the window so the user can see the app started.
            // Later runs at login: stay in the tray.
            if std::env::args().any(|a| a == "--hidden") {
                // started by autostart: stay hidden
            } else {
                show_main(app.handle());
            }
            Ok(())
        })
        // Closing the window hides it. Belvedere keeps running in the tray.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Belvedere");
}
