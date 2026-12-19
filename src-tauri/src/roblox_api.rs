use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GameResult {
    pub place_id: u64,
    pub universe_id: u64,
    pub name: String,
    pub creator: String,
    pub players: u64,
    pub description: String,
    pub icon_url: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub id: String,
    pub playing: u64,
    pub max_players: u64,
    pub ping: Option<u64>,
    pub fps: Option<f64>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServerPage {
    pub servers: Vec<ServerInfo>,
    pub next_cursor: Option<String>,
}

fn http() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("Mozilla/5.0 (roblox-lazy)")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

async fn fetch_icons(client: &reqwest::Client, place_ids: &[u64]) -> HashMap<u64, String> {
    let mut icons = HashMap::new();
    if place_ids.is_empty() {
        return icons;
    }
    let ids = place_ids
        .iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let url = format!(
        "https://thumbnails.roblox.com/v1/places/gameicons?placeIds={ids}&size=150x150&format=Png&isCircular=false"
    );
    let Ok(resp) = client.get(url).send().await else {
        return icons;
    };
    let Ok(body) = resp.json::<Value>().await else {
        return icons;
    };
    if let Some(data) = body["data"].as_array() {
        for item in data {
            let Some(target) = item["targetId"].as_u64() else {
                continue;
            };
            let Some(image) = item["imageUrl"].as_str() else {
                continue;
            };
            if item["state"].as_str() == Some("Completed") && !image.is_empty() {
                icons.insert(target, image.to_string());
            }
        }
    }
    icons
}

/// Omni-search: finds games by name and enriches them with place icons.
#[tauri::command]
pub async fn omni_search(query: String) -> Result<Vec<GameResult>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }

    let client = http()?;
    let session = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        .to_string();

    let resp = client
        .get("https://apis.roblox.com/search-api/omni-search")
        .query(&[
            ("searchQuery", query),
            ("sessionId", session.as_str()),
            ("pageType", "all"),
        ])
        .send()
        .await
        .map_err(|e| format!("Search failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Search failed: {e}"))?;

    let body: Value = resp.json().await.map_err(|e| format!("Bad search response: {e}"))?;

    let mut results = Vec::new();
    let mut seen = HashSet::new();

    if let Some(groups) = body["searchResults"].as_array() {
        'outer: for group in groups {
            let Some(items) = group["contents"].as_array() else {
                continue;
            };
            for item in items {
                let Some(place_id) = item["rootPlaceId"].as_u64() else {
                    continue;
                };
                if !seen.insert(place_id) {
                    continue;
                }
                results.push(GameResult {
                    place_id,
                    universe_id: item["universeId"].as_u64().unwrap_or(0),
                    name: item["name"].as_str().unwrap_or("Untitled").to_string(),
                    creator: item["creatorName"].as_str().unwrap_or("").to_string(),
                    players: item["playerCount"].as_u64().unwrap_or(0),
                    description: item["description"].as_str().unwrap_or("").to_string(),
                    icon_url: None,
                });
                if results.len() >= 24 {
                    break 'outer;
                }
            }
        }
    }

    let ids: Vec<u64> = results.iter().map(|r| r.place_id).collect();
    let icons = fetch_icons(&client, &ids).await;
    for game in &mut results {
        game.icon_url = icons.get(&game.place_id).cloned();
    }

    Ok(results)
}

/// Public server list for a place.
#[tauri::command]
pub async fn get_servers(place_id: u64, cursor: Option<String>) -> Result<ServerPage, String> {
    let client = http()?;
    let mut query: Vec<(&str, String)> = vec![
        ("sortOrder", "Asc".to_string()),
        ("limit", "50".to_string()),
    ];
    if let Some(c) = cursor.filter(|c| !c.is_empty()) {
        query.push(("cursor", c));
    }

    let resp = client
        .get(format!(
            "https://games.roblox.com/v1/games/{place_id}/servers/Public"
        ))
        .query(&query)
        .send()
        .await
        .map_err(|e| format!("Server list failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Server list failed: {e}"))?;

    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Bad server response: {e}"))?;

    let mut servers = Vec::new();
    if let Some(data) = body["data"].as_array() {
        for item in data {
            let Some(id) = item["id"].as_str() else {
                continue;
            };
            servers.push(ServerInfo {
                id: id.to_string(),
                playing: item["playing"].as_u64().unwrap_or(0),
                max_players: item["maxPlayers"].as_u64().unwrap_or(0),
                ping: item["ping"].as_u64(),
                fps: item["fps"].as_f64(),
            });
        }
    }

    let next_cursor = body["nextPageCursor"].as_str().map(|s| s.to_string());
    Ok(ServerPage {
        servers,
        next_cursor,
    })
}

pub fn game_url(place_id: u64, server_id: Option<&str>) -> String {
    let mut url = format!("roblox://placeId={place_id}");
    if let Some(server) = server_id.filter(|s| !s.is_empty()) {
        url.push_str(&format!("&gameInstanceId={server}"));
    }
    url
}

/// Open a roblox:// deep link with the system protocol handler.
pub fn launch_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
            .map_err(|e| format!("Could not open: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("Could not open: {e}"))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("Could not open: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
pub fn launch_game(place_id: u64, server_id: Option<String>) -> Result<(), String> {
    launch_url(&game_url(place_id, server_id.as_deref()))
}

/// Open an http(s) link in the system browser.
#[tauri::command]
pub fn open_external(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only http(s) links are allowed".to_string());
    }
    launch_url(&url)
}
