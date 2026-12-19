use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::roblox_api;

#[derive(Default, Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PanicHopState {
    pub enabled: bool,
    pub place_id: Option<u64>,
    pub server_id: Option<String>,
    #[serde(default)]
    pub auto_kill: bool,
    pub last_trigger: Option<u64>,
}

pub struct HopState(pub Mutex<PanicHopState>);

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LogTail {
    pub path: String,
    pub lines: Vec<String>,
}

const DISCONNECT_PATTERNS: &[&str] = &[
    "lost connection",
    "connection to the game was lost",
    "disconnected from",
    "you have been kicked",
    "disconnect from server",
    "failed to connect to the game",
];

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn log_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(custom) = std::env::var("ROBLOX_LAZY_LOG_DIR") {
        if !custom.is_empty() {
            dirs.push(PathBuf::from(custom));
        }
    }
    #[cfg(target_os = "windows")]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join("Roblox").join("Logs"));
    }
    if let Ok(home) = std::env::var("HOME") {
        let h = PathBuf::from(&home);
        // TuxBlox / Linux wrappers
        dirs.push(h.join(".tuxblox").join("logs"));
        dirs.push(h.join(".tuxblox").join("roblox").join("logs"));
        // Sober (Flatpak): wrapper logs and Roblox player logs
        let sober = h.join(".var/app/org.vinegarhq.Sober/data/sober");
        dirs.push(sober.join("sober_logs"));
        dirs.push(sober.join("appData/logs"));
        dirs.push(sober.join("exe/logs"));
        // Grapejuice
        dirs.push(h.join(".local/share/grapejuice/logs"));
        // macOS
        dirs.push(h.join("Library/Logs/Roblox"));
        // Dev fallback
        dirs.push(h.join(".roblox-lazy/logs"));
    }
    dirs
}

fn latest_log() -> Option<PathBuf> {
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for dir in log_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let modified = meta.modified().unwrap_or(UNIX_EPOCH.into());
            if best.as_ref().is_none_or(|(t, _)| modified > *t) {
                best = Some((modified, path));
            }
        }
    }
    best.map(|(_, p)| p)
}

fn read_tail(path: &PathBuf, max_bytes: u64, max_lines: usize) -> Result<Vec<String>, String> {
    let mut file = File::open(path).map_err(|e| format!("Could not open log: {e}"))?;
    let len = file
        .metadata()
        .map_err(|e| format!("Could not read log metadata: {e}"))?
        .len();
    let start = len.saturating_sub(max_bytes);
    file.seek(SeekFrom::Start(start))
        .map_err(|e| format!("Could not seek log: {e}"))?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)
        .map_err(|e| format!("Could not read log: {e}"))?;
    let text = String::from_utf8_lossy(&buf);
    let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    let skip = lines.len().saturating_sub(max_lines);
    Ok(lines.into_iter().skip(skip).collect())
}

pub fn spawn_hop_monitor(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last_file: Option<PathBuf> = None;
        let mut offset: u64 = 0;
        let mut last_trigger = Instant::now() - Duration::from_secs(60);

        loop {
            std::thread::sleep(Duration::from_secs(2));

            let Some(path) = latest_log() else {
                continue;
            };
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            let size = meta.len();

            if last_file.as_ref() != Some(&path) {
                // New log file: start reading from its current end so old
                // disconnects don't trigger a hop.
                last_file = Some(path);
                offset = size;
                continue;
            }
            if size <= offset {
                offset = size;
                continue;
            }

            let chunk_len = (size - offset).min(256 * 1024);
            let mut file = match File::open(&path) {
                Ok(f) => f,
                Err(_) => continue,
            };
            if file.seek(SeekFrom::Start(offset)).is_err() {
                continue;
            }
            let mut buf = Vec::new();
            if file.take(chunk_len).read_to_end(&mut buf).is_err() {
                continue;
            }
            offset = size;

            let text = String::from_utf8_lossy(&buf).to_lowercase();
            let disconnected = DISCONNECT_PATTERNS.iter().any(|p| text.contains(p));
            if !disconnected {
                continue;
            }

            let state = app.state::<HopState>();
            let (enabled, place_id, server_id) = {
                let s = state.0.lock().unwrap();
                (s.enabled, s.place_id, s.server_id.clone())
            };
            if !enabled || place_id.is_none() || last_trigger.elapsed() < Duration::from_secs(15) {
                continue;
            }
            last_trigger = Instant::now();

            // Wait a moment so the old game process is gone before re-launching.
            std::thread::sleep(Duration::from_secs(3));
            let auto_kill = {
                let s = state.0.lock().unwrap();
                s.auto_kill
            };
            if auto_kill {
                let _ = kill_ghost_exe();
            }
            let url = roblox_api::game_url(place_id.unwrap(), server_id.as_deref());
            let result = roblox_api::launch_url(&url);

            if let Ok(mut s) = state.0.lock() {
                s.last_trigger = Some(now_ms());
            }

            let payload = match &result {
                Ok(()) => serde_json::json!({
                    "ok": true,
                    "url": url,
                    "message": "Disconnect detected — hopped back in!",
                }),
                Err(err) => serde_json::json!({
                    "ok": false,
                    "url": url,
                    "message": format!("Panic Hop failed: {err}"),
                }),
            };
            let _ = app.emit("panic-hop", payload);
        }
    });
}

#[tauri::command]
pub fn get_panic_hop(state: State<HopState>) -> PanicHopState {
    state.0.lock().map(|s| s.clone()).unwrap_or_default()
}

#[tauri::command]
pub fn set_panic_hop(
    state: State<HopState>,
    enabled: bool,
    place_id: Option<u64>,
    server_id: Option<String>,
) -> Result<PanicHopState, String> {
    if enabled && place_id.is_none() {
        return Err("Open a game first so Panic Hop knows where to hop.".to_string());
    }
    let mut s = state.0.lock().map_err(|_| "State lock poisoned".to_string())?;
    s.enabled = enabled;
    s.place_id = place_id;
    s.server_id = server_id.filter(|id| !id.is_empty());
    Ok(s.clone())
}

#[tauri::command]
pub fn set_auto_kill(state: State<HopState>, enabled: bool) -> Result<PanicHopState, String> {
    let mut s = state.0.lock().map_err(|_| "State lock poisoned".to_string())?;
    s.auto_kill = enabled;
    Ok(s.clone())
}

/// Read the tail of the newest Roblox log file.
#[tauri::command]
pub fn get_log_tail(lines: Option<usize>) -> Result<LogTail, String> {
    let path = latest_log().ok_or_else(|| {
        "No Roblox logs found. Launch Roblox once so it creates a log file.".to_string()
    })?;
    let wanted = lines.unwrap_or(80).clamp(1, 500);
    let tail = read_tail(&path, 256 * 1024, wanted)?;
    Ok(LogTail {
        path: path.to_string_lossy().to_string(),
        lines: tail,
    })
}

/// Kill leftover RobloxPlayerBeta / crash handler processes.
#[tauri::command]
pub fn kill_ghost_exe() -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        let mut killed = Vec::new();
        for name in ["RobloxPlayerBeta.exe", "RobloxCrashHandler.exe"] {
            let output = Command::new("taskkill")
                .args(["/F", "/IM", name])
                .output()
                .map_err(|e| format!("taskkill failed: {e}"))?;
            if output.status.success() {
                killed.push(name);
            }
        }
        if killed.is_empty() {
            Ok("No ghost Roblox processes found.".to_string())
        } else {
            Ok(format!("Killed: {}", killed.join(", ")))
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let mut killed = Vec::new();
        for pattern in ["RobloxPlayerBeta", "RobloxCrashHandler"] {
            let running = Command::new("pgrep")
                .args(["-f", pattern])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            if running {
                let _ = Command::new("pkill").args(["-9", "-f", pattern]).status();
                killed.push(pattern);
            }
        }
        if killed.is_empty() {
            Ok("No ghost Roblox processes found.".to_string())
        } else {
            Ok(format!("Killed: {}", killed.join(", ")))
        }
    }
}
