use serde::Serialize;
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use std::process::Command;
use std::time::Duration;
use tauri::{AppHandle, Manager};

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutResult {
    pub shortcut_path: String,
    pub icon_path: Option<String>,
}

/// Convert PNG bytes into a single-image .ico (PNG-compressed, max 256px).
/// No extra image codec is needed: the ICO container simply embeds a PNG.
fn encode_ico(png_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory_with_format(png_bytes, image::ImageFormat::Png)
        .map_err(|e| format!("Invalid PNG image: {e}"))?;
    let mut rgba = img.to_rgba8();

    if rgba.width() > 256 || rgba.height() > 256 {
        let scale = 256.0 / rgba.width().max(rgba.height()) as f32;
        let w = ((rgba.width() as f32 * scale).round() as u32).max(1);
        let h = ((rgba.height() as f32 * scale).round() as u32).max(1);
        rgba = image::imageops::resize(&rgba, w, h, image::imageops::FilterType::Lanczos3);
    }

    let (w, h) = (rgba.width(), rgba.height());
    let mut png_out = Vec::new();
    let mut cursor = Cursor::new(&mut png_out);
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|e| format!("Could not encode icon: {e}"))?;

    let mut ico = Vec::with_capacity(22 + png_out.len());
    // ICONDIR: reserved, type=1 (icon), count=1
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    // ICONDIRENTRY
    ico.push(if w >= 256 { 0 } else { w as u8 });
    ico.push(if h >= 256 { 0 } else { h as u8 });
    ico.push(0); // colors
    ico.push(0); // reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // planes
    ico.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
    ico.extend_from_slice(&(png_out.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes()); // offset
    ico.extend_from_slice(&png_out);
    Ok(ico)
}

fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "Roblox Game".to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn desktop_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let desktop = PathBuf::from(profile).join("Desktop");
        if desktop.is_dir() {
            return desktop;
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let home_path = PathBuf::from(&home);
        let desktop = home_path.join("Desktop");
        if desktop.is_dir() {
            return desktop;
        }
        return home_path;
    }
    std::env::temp_dir()
}

#[cfg(target_os = "windows")]
fn ps_escape(s: &str) -> String {
    s.replace('\'', "''")
}

/// Download a game's PNG icon, convert it to .ico and drop a shortcut on the desktop.
#[tauri::command]
pub async fn create_shortcut(
    app: AppHandle,
    place_id: u64,
    name: String,
    icon_url: Option<String>,
) -> Result<ShortcutResult, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("Mozilla/5.0 (roblox-lazy)")
        .build()
        .map_err(|e| e.to_string())?;

    let icon_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("No app data dir: {e}"))?
        .join("icons");
    fs::create_dir_all(&icon_dir).map_err(|e| format!("Could not create icon dir: {e}"))?;

    let mut icon_path: Option<PathBuf> = None;
    if let Some(url) = icon_url.filter(|u| !u.is_empty()) {
        let downloaded = async {
            let resp = client.get(&url).send().await.ok()?.error_for_status().ok()?;
            resp.bytes().await.ok()
        }
        .await;
        if let Some(bytes) = downloaded {
            if let Ok(ico) = encode_ico(&bytes) {
                let path = icon_dir.join(format!("{place_id}.ico"));
                if fs::write(&path, ico).is_ok() {
                    icon_path = Some(path);
                }
            }
        }
    }

    let url = format!("roblox://placeId={place_id}");
    let file_name = sanitize_name(&name);
    let dir = desktop_dir();

    #[cfg(target_os = "windows")]
    {
        let lnk = dir.join(format!("{file_name}.lnk"));
        let icon_location = match &icon_path {
            Some(p) => format!("{},0", p.to_string_lossy()),
            None => String::new(),
        };
        let ps = format!(
            "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.IconLocation='{}';$s.Save()",
            ps_escape(&lnk.to_string_lossy()),
            ps_escape(&url),
            ps_escape(&icon_location),
        );
        let output = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
            .output()
            .map_err(|e| format!("Could not run PowerShell: {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "Shortcut creation failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        return Ok(ShortcutResult {
            shortcut_path: lnk.to_string_lossy().to_string(),
            icon_path: icon_path.map(|p| p.to_string_lossy().to_string()),
        });
    }

    #[cfg(not(target_os = "windows"))]
    {
        let desktop_file = dir.join(format!("{file_name}.desktop"));
        let icon_line = match &icon_path {
            Some(p) => format!("Icon={}\n", p.to_string_lossy()),
            None => String::new(),
        };
        let content = format!(
            "[Desktop Entry]\nType=Application\nName={name}\nComment=Join {name} on Roblox\nExec=xdg-open \"{url}\"\n{icon_line}Terminal=false\nCategories=Game;\n"
        );
        fs::write(&desktop_file, content).map_err(|e| format!("Could not write shortcut: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&desktop_file, fs::Permissions::from_mode(0o755));
        }
        Ok(ShortcutResult {
            shortcut_path: desktop_file.to_string_lossy().to_string(),
            icon_path: icon_path.map(|p| p.to_string_lossy().to_string()),
        })
    }
}
