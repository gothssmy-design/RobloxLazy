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
            // The plugin's Linux backend uses an X11 key grab, which only
            // works on X11 sessions. On Hyprland we instead register an exec
            // bind that signals this process (works on Wayland too).
            let on_wayland =
                std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
            if on_wayland {
                #[cfg(target_os = "linux")]
                if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
                    hyprland_shortcut::spawn(app.handle().clone());
                } else {
                    eprintln!(
                        "roblox-lazy: F8 global hotkey needs X11 or Hyprland; skipping registration."
                    );
                }
            } else if let Err(err) = app.global_shortcut().register(f8) {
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
        .build(tauri::generate_context!())
        .expect("error while building roblox-lazy")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                #[cfg(target_os = "linux")]
                hyprland_shortcut::cleanup();
            }
        });
}

/// F8 on Hyprland (Wayland): register `pkill -USR1 -x roblox-lazy` as an
/// unmodified F8 bind and turn SIGUSR1 into the toggle event.
#[cfg(target_os = "linux")]
mod hyprland_shortcut {
    use signal_hook::iterator::Signals;
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tauri::{AppHandle, Emitter};

    /// Whether the F8 bind currently registered was added by this process.
    static BIND_OWNED: AtomicBool = AtomicBool::new(false);

    // SIGUSR1 is used by JavaScriptCore's GC, so use an otherwise unused
    // realtime signal instead.
    fn hop_signal() -> i32 {
        libc::SIGRTMIN() + 1
    }

    const BIND_COMMAND: &str = "pkill -RTMIN+1 -x roblox-lazy";

    fn hyprctl(args: &[&str]) -> Result<String, String> {
        let out = Command::new("hyprctl")
            .args(args)
            .output()
            .map_err(|e| format!("could not run hyprctl: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "hyprctl failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn plain_f8_bound() -> Result<bool, String> {
        let raw = hyprctl(&["binds", "-j"])?;
        let binds: serde_json::Value =
            serde_json::from_str(&raw).map_err(|e| format!("bad hyprctl binds json: {e}"))?;
        Ok(binds
            .as_array()
            .into_iter()
            .flatten()
            .any(|bind| {
                let key = bind.get("key").and_then(|v| v.as_str()).unwrap_or("");
                let modmask = bind.get("modmask").and_then(|v| v.as_u64()).unwrap_or(0);
                modmask == 0 && key.eq_ignore_ascii_case("F8")
            }))
    }

    fn add_bind() -> Result<(), String> {
        // Hyprland 0.57+ uses Lua config: hl.bind("F8", dispatcher).
        let lua = format!(
            "hl.bind(\"F8\", hl.dsp.exec_cmd(\"{BIND_COMMAND}\"))"
        );
        if hyprctl(&["eval", &lua]).is_ok() && plain_f8_bound().unwrap_or(false) {
            return Ok(());
        }
        // Older Hyprland versions use keyword binds.
        let _ = hyprctl(&["keyword", "bind", &format!(", F8, exec, {BIND_COMMAND}")]);
        if plain_f8_bound()? {
            return Ok(());
        }
        Err("could not add an F8 bind in Hyprland".to_string())
    }

    /// Returns `true` when a new bind was added, `false` when an F8 bind
    /// already existed.
    fn ensure_bind() -> Result<bool, String> {
        if plain_f8_bound()? {
            BIND_OWNED.store(false, Ordering::SeqCst);
            return Ok(false);
        }
        add_bind()?;
        BIND_OWNED.store(true, Ordering::SeqCst);
        Ok(true)
    }

    /// Remove our F8 bind when RL exits so F8 is not swallowed afterwards.
    pub fn cleanup() {
        if !BIND_OWNED.swap(false, Ordering::SeqCst) {
            return;
        }
        if !plain_f8_bound().unwrap_or(false) {
            return;
        }
        // Hyprland 0.57+ (Lua config) first, then the legacy keyword syntax.
        if hyprctl(&["eval", "hl.unbind(\"F8\")"]).is_err()
            || plain_f8_bound().unwrap_or(false)
        {
            let _ = hyprctl(&["keyword", "unbind", ", F8"]);
        }
    }

    pub fn spawn(app: AppHandle) {
        std::thread::spawn(move || {
            let mut signals = match Signals::new([hop_signal()]) {
                Ok(s) => s,
                Err(err) => {
                    eprintln!("roblox-lazy: could not listen for toggle signal: {err}");
                    return;
                }
            };
            for _ in signals.forever() {
                let _ = app.emit("toggle-panic-hop", ());
            }
        });

        std::thread::spawn(|| {
            match ensure_bind() {
                Ok(true) => eprintln!("roblox-lazy: F8 bound via Hyprland"),
                Ok(false) => {
                    eprintln!("roblox-lazy: F8 is already bound in Hyprland; not overriding it")
                }
                Err(err) => eprintln!("roblox-lazy: {err}"),
            }

            // Dynamic binds are dropped when Hyprland reloads its config, so
            // re-add ours when that happens.
            let Ok(sig) = std::env::var("HYPRLAND_INSTANCE_SIGNATURE") else {
                return;
            };
            let runtime =
                std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
            let sock = format!("{runtime}/hypr/{sig}/.socket2.sock");
            let Ok(stream) = std::os::unix::net::UnixStream::connect(sock) else {
                return;
            };
            use std::io::{BufRead, BufReader};
            for line in BufReader::new(stream).lines() {
                let Ok(line) = line else { break };
                if line.starts_with("configreloaded") {
                    let _ = ensure_bind();
                }
            }
        });
    }
}
