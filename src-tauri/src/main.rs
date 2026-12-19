// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod process;
mod roblox_api;
mod shortcut;

use process::{HopState, PanicHopState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut, ShortcutState};

/// True only when the tray icon was created successfully. Without a tray
/// (e.g. missing libayatana-appindicator on Linux) closing the window quits.
static TRAY_AVAILABLE: AtomicBool = AtomicBool::new(false);

fn toggle_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        } else {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

fn setup_tray(app: &mut tauri::App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "Show / Hide", true, None::<&str>)?;
    let hop_item = MenuItem::with_id(app, "hop", "Toggle Panic Hop (F8)", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &hop_item, &quit_item])?;

    let mut tray = TrayIconBuilder::with_id("main-tray")
        .tooltip("roblox-lazy")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => toggle_window(app),
            "hop" => {
                let _ = app.emit("toggle-panic-hop", ());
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
                toggle_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .manage(HopState(Mutex::new(PanicHopState::default())))
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // ---- Tray icon (optional: skip if the desktop lacks appindicator) ----
            let previous_hook = std::panic::take_hook();
            std::panic::set_hook(Box::new(|_| {}));
            let tray_ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| setup_tray(app)))
                .map(|result| result.is_ok())
                .unwrap_or(false);
            std::panic::set_hook(previous_hook);
            TRAY_AVAILABLE.store(tray_ok, Ordering::SeqCst);
            if !tray_ok {
                eprintln!(
                    "roblox-lazy: tray icon unavailable (missing appindicator library); continuing without tray."
                );
            }

            // ---- Global F8 hotkey: toggle Panic Hop ----
            let f8 = Shortcut::new(None, Code::F8);
            app.handle().plugin(
                tauri_plugin_global_shortcut::Builder::new()
                    .with_handler(move |app, shortcut, event| {
                        if shortcut == &f8 && event.state() == ShortcutState::Pressed {
                            let _ = app.emit("toggle-panic-hop", ());
                        }
                    })
                    .build(),
            )?;
            if let Err(err) = app.global_shortcut().register(f8) {
                eprintln!("roblox-lazy: could not register F8 hotkey: {err}");
            }

            // ---- Panic Hop log watcher ----
            process::spawn_hop_monitor(app.handle().clone());

            Ok(())
        })
        .on_window_event(|window, event| {
            // With a tray, closing hides the window. Without one, let it close.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if TRAY_AVAILABLE.load(Ordering::SeqCst) {
                    let _ = window.hide();
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            roblox_api::omni_search,
            roblox_api::get_servers,
            roblox_api::launch_game,
            roblox_api::open_external,
            shortcut::create_shortcut,
            process::get_panic_hop,
            process::set_panic_hop,
            process::set_auto_kill,
            process::get_log_tail,
            process::kill_ghost_exe,
        ])
        .run(tauri::generate_context!())
        .expect("error while running roblox-lazy");
}
