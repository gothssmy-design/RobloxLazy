<p align="center">
  <img src="assets/logo.png" alt="RL logo" width="140" />
</p>

<h1 align="center">RL (roblox lazy)</h1>

A tiny transparent Tauri widget for searching Roblox games, picking public servers, creating desktop shortcuts, and Panic Hopping back into a game after a disconnect.

<p align="center">
  <img src="assets/screenshot.png" alt="RL widget" width="300" />
</p>

## Run

```bash
npm install
npm run tauri dev
```

Build a release binary with `npm run tauri build`.

## Launching games (Linux)

RL launches `roblox://` deep links through an existing launcher on your system:

1. [Sober](https://sober.vinegarhq.org/) — Flatpak `org.vinegarhq.Sober`, or a native `sober` binary (preferred).
2. The registered `roblox://` protocol handler via `xdg-open` (for example TuxBlox or a native Roblox client).

Force a specific launcher with an environment variable:

```bash
ROBLOX_LAZY_LAUNCHER=protocol npm run tauri dev
ROBLOX_LAZY_LAUNCHER=sober npm run tauri dev
```

## Features

- Omni-Search with live player counts and icons
- Public server picker with per-server join
- Panic Hop (`F8` anywhere) that watches Roblox/Sober logs and reconnects to the same place/server. On Hyprland (Wayland) RL temporarily binds `F8` through `hyprctl` and removes the bind on exit; on X11 it uses the global-shortcut plugin.
- Auto-kill leftover ghost Roblox processes before hopping
- Pin to Desktop: PNG icon → ICO → `.lnk` (Windows) / `.desktop` (Linux)
- Log tail viewer and quick tutorial
