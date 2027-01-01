<div align="center">

<img src="docs/images/hero-banner.png" alt="Orbitz v0.2.0 — Anime-Tactical Radial Quick-Menu for Windows & Linux" width="100%" />

<br />

[![Latest Release](https://img.shields.io/github/v/release/SusantiYanto/Orbitz?style=for-the-badge&logo=github&label=Release&color=FF4E26&labelColor=11131A)](https://github.com/SusantiYanto/Orbitz/releases/latest)
[![Platforms](https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20(1%3A1%20Parity)-D4D8E2?style=for-the-badge&labelColor=11131A)](https://susantiyanto.github.io/Orbitz/)
[![Built With](https://img.shields.io/badge/Engine-Pure%20Rust-18B8FF?style=for-the-badge&logo=rust&labelColor=11131A)](https://www.rust-lang.org/)
[![Idle RAM](https://img.shields.io/badge/Idle%20RAM-0.61%20MB-2EE59D?style=for-the-badge&labelColor=11131A)](#performance--architecture)
[![License](https://img.shields.io/badge/License-MIT-7C8599?style=for-the-badge&labelColor=11131A)](LICENSE)

<p>
  <strong>Flick to launch anything — in a single gesture.</strong><br />
  Ultra-lightweight <strong>Pure Rust</strong> anime-tactical radial quick-menu for apps, websites, folders, media, snippets &amp; shortcuts.<br />
  Engineered for <strong>0.61 MB idle RAM</strong>, <strong>1.94 MB native Win64 binary</strong>, <strong>278 FPS native vector rendering</strong>, <strong>zero WebView</strong>, and <strong>100% offline privacy</strong>.
</p>

<p>
  <a href="https://susantiyanto.github.io/Orbitz/"><strong>⬇ Download Orbitz v0.2.0</strong></a> ·
  <a href="#whats-new-in-v020"><strong>What's New</strong></a> ·
  <a href="#seven-signature-anime-themes"><strong>7 Themes</strong></a> ·
  <a href="#orbitz-studio--taskbar-popover"><strong>Studio &amp; Tray</strong></a> ·
  <a href="#downloads-v020"><strong>Installers</strong></a> ·
  <a href="#installation--usage-guide"><strong>Usage</strong></a> ·
  <a href="#security--integrity-verification"><strong>SHA-256</strong></a>
</p>

</div>

---

## What's New in v0.2.0

- **Redesigned Orbitz Studio v0.2:** Carbon-graphite top navigation bar, dirty-rect 60 FPS fullscreen blitting, instant `WM_PAINT` cache repaint, proportional **Wheel Scale (60%–160%)**, and independent toggles for **Outer Telemetry Ring**, **Bottom Action HUD**, and **Live Cursor Tracking Line**.
- **Zero-Flicker Hold & Toggle + Confirm Selection:** Choose **Release Trigger**, **Left Click**, or **Right Click** to confirm slices; radial wheel opens centered directly on your cursor anywhere on screen.
- **Full 1:1 Windows & Linux Parity:** Direct native Win32 launcher (`CreateProcessW` + `App Paths` + `ShellExecuteW`) on Windows; native `playerctl`/`wpctl`/`pactl` media, auto-detected Linux screenshot & task manager, X11 anti-repeat hold fix, Wayland `zwlr_layer_shell_v1` DPI fix, and Linux tray mode toggle.
- **Smart Launch & Ultra-Low Footprint:** Manual launch opens Orbitz Studio immediately; OS startup (`--background`) runs silently in the tray at **0.61 MB RAM**.

---

## Seven Signature Anime Themes

<p align="center">
  <img src="docs/images/themes-showcase.png" alt="Orbitz v0.2.0 — Seven Bespoke Anime-Tactical Radial Wheel Themes" width="100%" />
</p>

Every theme is hand-engineered with its own **distinct vector silhouette**, **center aperture hub**, **outer telemetry orbital**, **active selection crest**, and **high-contrast bottom nameplate**:

| Theme | Aesthetic Inspiration | Signature Craft |
| :--- | :--- | :--- |
| **`ASTRAL-01`** | *Arknights: Endfield HUD* | Machined stepped gunmetal L-plates, vermilion lock brackets & CAD crosshairs |
| **`SOLAR-INK`** | *Persona 5 / ZZZ Comic Pop* | Skewed jagged comic shards, halftone dot clusters, Phantom Crimson offset pill & Acid-Volt slashes |
| **`ASTROLABE`** | *Honkai: Star Rail / Metaphor* | Pointed cathedral petals, 8-spike brass sun-compass hub & double armillary star ring |
| **`YORHA-02`** | *NieR: Automata OS* | Pure 90° warm parchment military arcs, hairline rules & iconic 3-square mosaic ticks |
| **`SCHALE`** | *Blue Archive Kivotos* | Crisp ice-white chamfered halo wedges & electric sky-azure outer ring |
| **`SAKURA`** | *Inazuma × Demon Slayer Kamon* | M-notched cherry blossom petals, lacquer plum + gold-leaf trim & scalloped *Tanzaku* plaque |
| **`VERDANT`** | *Sumeru Akasha × Zelda Zonai* | Floating carved jade crystals, live emerald neural conduit beam, octagonal frame & 3-leaf crests |

---

## Orbitz Studio & Taskbar Popover

<p align="center">
  <img src="docs/images/studio-showcase.png" alt="Orbitz Studio Configurator and Custom HD Taskbar Popover" width="100%" />
</p>

- **Native Zero-WebView Studio (`orbitz studio`):** Customize 1–8 slots & nested sub-menus across **8 action types** (*App, Website, Folder, Shortcut, Media, Snippet, System, Sub-Menu*), pick built-in vector icons, record primary/fallback triggers, choose **Hold & Flick** or **Toggle & Click** + **Release / Left-Click / Right-Click** confirmation, and tune wheel scale, geometry, HUD overlays & procedural SFX live at 120 FPS.
- **Custom HD Taskbar Popover (Windows) & Native Tray Menu (Linux):** Right-click the tray icon to open Studio, trigger the wheel, toggle Hold/Toggle mode, pause global hooks, reload `orbitz.toml`, or swap themes in one click.

---

## Performance & Architecture

| Metric | Orbitz v0.2.0 |
| :--- | :--- |
| **Release Binary (Windows x64)** | **1.94 MB** *(zero Electron, zero WebView2, zero runtime DLLs)* |
| **Idle Daemon WorkingSet RAM** | **0.61 MB** *(0% idle CPU, pixmap buffers freed immediately on hide)* |
| **Linux Render Benchmark (`1.0x`)** | **3.59 ms / frame (278 FPS)** |
| **Linux Render Benchmark (`1.5x` HiDPI)** | **4.87 ms / frame (205 FPS)** |
| **Linux Render Benchmark (`2.0x` 4K/Retina)** | **5.53 ms / frame (181 FPS)** |
| **Telemetry / Network Calls** | **0** *(100% local offline utility)* |
| **OS Support** | **Windows 10/11 (`x64`) · Linux (`x86_64`, X11 & Wayland)** |

---

## Downloads (v0.2.0)

Visit the [**Orbitz Download Page**](https://susantiyanto.github.io/Orbitz/) (auto-detects your OS) or grab any package directly from [**GitHub Releases (v0.2.0)**](https://github.com/SusantiYanto/Orbitz/releases/tag/v0.2.0):

| Platform | Package | Type | Size |
| :--- | :--- | :--- | :---: |
| **Windows x64** | [`Orbitz-Setup-v0.2.0-win64.exe`](https://github.com/SusantiYanto/Orbitz/releases/download/v0.2.0/Orbitz-Setup-v0.2.0-win64.exe) | Installer *(Recommended)* | `2.81 MB` |
| **Windows x64** | [`Orbitz-v0.2.0-win64-portable.zip`](https://github.com/SusantiYanto/Orbitz/releases/download/v0.2.0/Orbitz-v0.2.0-win64-portable.zip) | Portable ZIP | `0.95 MB` |
| **Linux x86_64** | [`Orbitz-v0.2.0-linux-x86_64.AppImage`](https://github.com/SusantiYanto/Orbitz/releases/download/v0.2.0/Orbitz-v0.2.0-linux-x86_64.AppImage) | Universal AppImage *(Recommended)* | `2.45 MB` |
| **Linux Debian/Ubuntu** | [`orbitz_0.2.0_amd64.deb`](https://github.com/SusantiYanto/Orbitz/releases/download/v0.2.0/orbitz_0.2.0_amd64.deb) | APT `.deb` | `1.41 MB` |
| **Linux Fedora/RHEL** | [`orbitz-0.2.0-1.x86_64.rpm`](https://github.com/SusantiYanto/Orbitz/releases/download/v0.2.0/orbitz-0.2.0-1.x86_64.rpm) | RPM `.rpm` | `1.41 MB` |
| **Linux x86_64** | [`Orbitz-v0.2.0-linux-x86_64.tar.gz`](https://github.com/SusantiYanto/Orbitz/releases/download/v0.2.0/Orbitz-v0.2.0-linux-x86_64.tar.gz) | Portable Tarball | `1.64 MB` |
| **All Platforms** | [`SHA256SUMS.txt`](https://github.com/SusantiYanto/Orbitz/releases/download/v0.2.0/SHA256SUMS.txt) | SHA-256 Manifest | — |

---

## Installation & Usage Guide

### Windows 10 / 11
1. Run `Orbitz-Setup-v0.2.0-win64.exe` *(or extract `Orbitz-v0.2.0-win64-portable.zip` and run `orbitz.exe`)*.
2. Orbitz launches in the tray and opens **Orbitz Studio** immediately on manual launch (at OS startup it stays silent via `--background`).
3. Hold **`Mouse4`** or **`Alt + Q`**, flick toward any slot, and release (or confirm via Left/Right-Click in **Triggers**).

### Linux (Ubuntu, Debian, Fedora, Arch, openSUSE)
- **Debian / Ubuntu / Mint:** `sudo apt install ./orbitz_0.2.0_amd64.deb && orbitz`
- **Fedora / RHEL / openSUSE:** `sudo dnf install ./orbitz-0.2.0-1.x86_64.rpm && orbitz`
- **Universal AppImage:** `chmod +x Orbitz-v0.2.0-linux-x86_64.AppImage && ./Orbitz-v0.2.0-linux-x86_64.AppImage`
- **Portable Tarball:** `tar -xzf Orbitz-v0.2.0-linux-x86_64.tar.gz && ./Orbitz-v0.2.0-linux-x86_64/orbitz`
- **Wayland Shortcut:** Bind any compositor shortcut to `orbitz trigger` — see [docs/wayland-setup.md](docs/wayland-setup.md).

---

## CLI Subcommands

```bash
orbitz                        # Start daemon, system tray & open Orbitz Studio
orbitz --background           # Start silently in system tray (OS login autostart)
orbitz studio                 # Open Orbitz Studio visual configurator
orbitz trigger                # Open radial wheel at cursor via local IPC
orbitz reload                 # Hot-reload orbitz.toml immediately
orbitz bench                  # Run 1.0x / 1.5x / 2.0x CPU vector FPS benchmark
orbitz quit                   # Gracefully stop the running daemon
```

---

## Security & Integrity Verification

Orbitz is **100% offline**, collects **zero telemetry**, and uses per-user local IPC only (Windows Named Pipe / `0600` Unix socket). See [SECURITY.md](SECURITY.md).

- **Windows (PowerShell):** `Get-FileHash .\Orbitz-Setup-v0.2.0-win64.exe -Algorithm SHA256`
- **Linux:** `sha256sum -c SHA256SUMS.txt --ignore-missing`

---

## Build from Source

Requires **Rust 1.85+ (Edition 2024)**:

```bash
git clone https://github.com/SusantiYanto/Orbitz.git
cd Orbitz
cargo test --workspace
cargo build --release
```

On **Linux**, install system libraries first:
```bash
sudo apt-get install -y pkg-config libasound2-dev libgtk-3-dev libayatana-appindicator3-dev
```

---

## License

Licensed under the [MIT License](LICENSE) · Created by [SusantiYanto](https://github.com/SusantiYanto).
