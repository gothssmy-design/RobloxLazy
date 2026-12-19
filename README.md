<div align="center">

<img src="assets/logo.png" alt="RL logo" width="150" />

# RL — roblox lazy

**A tiny floating Roblox launcher that lives on your desktop.**

Search games, pick a public server, pin favorites to your desktop, and let Panic Hop drop you straight back into the same server after a disconnect.

[![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](https://tauri.app)
[![Rust](https://img.shields.io/badge/Rust-2024-000000?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-2E7D32)](#-launching-games)
[![UI](https://img.shields.io/badge/UI-vanilla%20JS%20%C2%B7%20no%20framework-6B8E23)](#-tech-stack)

<img src="assets/screenshot.png" alt="RL widget" width="330" />

*A 392 × 472 transparent frameless widget — no installs, no browser, no clutter.*

</div>

---

## ✨ Features

| | |
|---|---|
| 🔎 **Omni-Search** | Type a game name (`/` focuses the search box) and RL pulls the best match from Roblox with a live thumbnail and player count. |
| 🌐 **Public Server Picker** | Browse public servers for the selected game — each with its player count — and jump straight into the one you want, or hit **Quick Join**. |
| 📌 **Pin to Desktop** | One click turns a game into a desktop shortcut using its own icon (PNG → ICO → `.lnk` on Windows, `.desktop` on Linux). |
| ⚡ **Panic Hop (`F8`)** | Arms a log watcher that detects disconnects and automatically relaunches you into the same place/server. Toggle it from anywhere with `F8`. |
| 👻 **Auto-kill ghost Roblox** | Optional switch that closes leftover Roblox processes before Panic Hop rejoins, so the relaunch never gets blocked. |
| 💡 **Quick tutorial** | A built-in tutorial dialog explains search, pinning, servers, Panic Hop, and ghost-killing right inside the widget. |
| 🪟 **Floating widget** | Compact, transparent, draggable, always one hotkey away — with a system tray icon when available. |

---

## 🚀 Quick Start

**Prerequisites:** [Node.js](https://nodejs.org) 18+ and a [Rust](https://rustup.rs) toolchain, plus the [Tauri v2 system dependencies](https://tauri.app/start/prerequisites/) for your OS.

```bash
git clone https://github.com/gothssmy-design/RobloxLazy.git
cd RobloxLazy
npm install
npm run tauri dev
```

Build an optimized release binary and installer:

```bash
npm run tauri build
```

> **Linux tip:** the widget's transparency works best on Hyprland/Wayland with a compositor. On X11 make sure a compositor (picom, etc.) is running.

---

## 🎮 Usage

| Action | How |
|---|---|
| Focus search | Press `/` while RL is open — or just start typing in the search box. |
| Launch a game | Search for it, then use **Pick a Server → Quick Join** or choose a specific public server. |
| Pin a game to the desktop | Search for it and click **Pin to Desktop**. |
| Toggle Panic Hop | Press **`F8`** from anywhere while RL is running (needs a game shown in RL). |
| Auto-kill leftover Roblox | Flip the **Auto-kill ghost Roblox** switch on the Panic Hop row. |
| View the tutorial | Click the **`?`** button in the header. |

---

## 🪂 Panic Hop

1. Search for the game you're playing (or about to play) so RL knows its `placeId`. If you joined from RL via **Pick a Server**, RL already knows the `serverId` too.
2. Press **`F8`** anywhere — or click the Panic Hop row — to arm it for the game currently shown. The row reads *“Panic Hop armed for …”* when active; press `F8` again to turn it off.
3. RL tails the newest Roblox / [Sober](https://sober.vinegarhq.org/) log (TuxBlox, Sober, Grapejuice, the native client, or a folder set via `ROBLOX_LAZY_LOG_DIR`) and watches for disconnect messages.
4. On a disconnect it waits a moment, optionally closes ghost Roblox processes, and relaunches the same game/server.

### How `F8` is registered

| Session | Mechanism |
|---|---|
| **Hyprland (Wayland)** | RL temporarily registers a plain `F8` bind through `hyprctl` pointing at `pkill -RTMIN+1 -x roblox-lazy`, and listens for that signal. The bind is re-added after a Hyprland reload and **removed when RL exits**. If you already have your own unmodified `F8` bind, RL leaves it alone. |
| **X11 (Linux)** | Uses the Tauri global-shortcut plugin. |
| **Windows / macOS** | Uses the Tauri global-shortcut plugin. |
| **Other Wayland compositors** | Not supported yet — RL logs a warning and skips `F8` registration. |

<details>
<summary>Why not the Tauri shortcut plugin on Wayland?</summary>

The global-shortcut plugin relies on X11 key grabs, so it cannot see keys on native Wayland sessions. On Hyprland, RL therefore goes through `hyprctl`; the shortcut is active only while RL is running.

</details>

---

## 🐧 Launching Games (Linux)

RL opens `roblox://` deep links through the best launcher it can find, in this order:

1. **[Sober](https://sober.vinegarhq.org/)** — Flatpak `org.vinegarhq.Sober` or a native `sober` binary (**preferred**).
2. **Registered `roblox://` protocol handler** via `xdg-open` (e.g. TuxBlox, Vinegar, or a native Roblox client).

Force a specific route with an environment variable:

```bash
# Use the registered roblox:// protocol handler only
ROBLOX_LAZY_LAUNCHER=protocol npm run tauri dev

# Force Sober
ROBLOX_LAZY_LAUNCHER=sober npm run tauri dev
```

On **Windows** and **macOS**, RL simply opens the `roblox://` URL with the system launcher (`cmd /C start` / `open`).

---

## 🧱 Tech Stack

- **[Tauri 2](https://tauri.app)** — compact native shell with a tiny footprint
- **Rust** backend (`src-tauri/src`) — Roblox API calls, process/log watching, shortcuts, global hotkey
- **Vanilla HTML / CSS / JS** frontend (`src/`) — no framework or bundler
- **Plugins:** `tauri-plugin-opener`, `tauri-plugin-global-shortcut`
- **Crates:** `reqwest` (rustls), `serde`, `image`, `signal-hook` + `libc` (Linux signal handling)

> **Platform focus:** RL is built and tested primarily on Linux (Hyprland/Wayland and X11), with Windows and macOS support in the backend.

### Project Structure

```text
roblox-lazy/
├── assets/                  # README logo + widget screenshot
├── src/                     # widget frontend
│   ├── index.html
│   ├── style.css
│   ├── main.js
│   ├── logo.png
│   └── roblox-covers.webp
└── src-tauri/
    ├── src/
    │   ├── main.rs          # app setup, F8 / Hyprland shortcut wiring
    │   ├── roblox_api.rs    # search, servers, launch URLs
    │   ├── process.rs       # Panic Hop log watcher + ghost killer
    │   └── shortcut.rs      # desktop shortcut (.lnk / .desktop) creation
    ├── icons/               # app icons generated from the RL artwork
    ├── Cargo.toml
    └── tauri.conf.json
```

---

## 🛠️ Troubleshooting

<details>
<summary><b>F8 does nothing</b></summary>

- Make sure RL is running and a game is shown in the widget, then press `F8` (the Panic Hop row should switch to *“Panic Hop armed for …”*).
- On **Hyprland**, run `hyprctl binds -j` and look for an `F8` entry — RL logs `F8 bound via Hyprland` on startup. If you have a conflicting `F8` bind of your own, RL won't override it (it logs `F8 is already bound in Hyprland; not overriding it`); rebind one of them.
- On **X11 / Windows / macOS**, check the terminal for `could not register F8 hotkey` — another app may already hold `F8`.
- On non-Hyprland Wayland, `F8` is skipped by design; click the Panic Hop row instead.
- Restart RL after updating so it can re-register the bind.

</details>

<details>
<summary><b>Search returns nothing</b></summary>

RL queries Roblox's live catalog APIs, so an internet connection is required. If your network blocks Roblox, try a VPN or proxy.

</details>

<details>
<summary><b>Launching fails on Linux</b></summary>

Install [Sober](https://sober.vinegarhq.org/) (`flatpak install flathub org.vinegarhq.Sober`) or make sure a `roblox://` handler is registered (`xdg-mime query default x-scheme-handler/roblox`). You can also force one with `ROBLOX_LAZY_LAUNCHER=sober` or `ROBLOX_LAZY_LAUNCHER=protocol`.

</details>

<details>
<summary><b>No tray icon on Linux</b></summary>

The tray icon needs an AppIndicator library (e.g. `libayatana-appindicator3`). RL runs fine without it and logs *“tray icon unavailable; continuing without tray”* — just close the widget window to quit.

</details>

---

<div align="center">

Made with 🫒 for lazy Roblox sessions.  
Not affiliated with Roblox Corporation.

</div>
