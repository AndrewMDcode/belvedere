// Hide the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

/// Shared "paused" flag. The rule runner (later step) reads this.
#[derive(Clone, Default)]
pub struct Paused(pub Arc<AtomicBool>);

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
        .setup(|app| {
            let paused = Paused::default();
            app.manage(paused.clone());

            // Turn on start-at-login the first time only. A later setting will let the user change it.
            let marker = app.path().app_config_dir()?.join("autostart-initialized");
            if !marker.exists() {
                let _ = app.autolaunch().enable();
                if let Some(dir) = marker.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(&marker, b"1");
            }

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
