<div align="center">

<img src="docs/images/hero-banner.png" alt="Orbitz v0.1.0 — Anime-Tactical Radial Quick-Menu for Windows, macOS & Linux" width="100%" />

<br />

[![Latest Release](https://img.shields.io/github/v/release/SusantiYanto/Orbitz?style=for-the-badge&logo=github&label=Release&color=FF4E26&labelColor=11131A)](https://github.com/SusantiYanto/Orbitz/releases/latest)
[![Platforms](https://img.shields.io/badge/Platforms-Windows%20%7C%20macOS%20%7C%20Linux-D4D8E2?style=for-the-badge&labelColor=11131A)](https://susantiyanto.github.io/Orbitz/)
[![Idle RAM](https://img.shields.io/badge/Idle%20RAM-0.60%20MB-2EE59D?style=for-the-badge&labelColor=11131A)](#performance--architecture)
[![Binary Size](https://img.shields.io/badge/Binary-1.76%20MB-18B8FF?style=for-the-badge&labelColor=11131A)](#performance--architecture)
[![License](https://img.shields.io/badge/License-MIT-7C8599?style=for-the-badge&labelColor=11131A)](LICENSE)

<p>
  <strong>Flick to launch anything — in a single gesture.</strong><br />
  Ultra-lightweight <strong>Pure Rust</strong> anime-tactical radial quick-menu for apps, websites, folders &amp; keyboard shortcuts.<br />
  Engineered for <strong>0.60 MB idle RAM</strong>, <strong>1.76 MB single binary</strong>, <strong>120+ FPS native vector rendering</strong>, <strong>zero WebView</strong>, and <strong>zero telemetry</strong>.
</p>

<p>
  <a href="https://susantiyanto.github.io/Orbitz/"><strong>One-Click Download Page (v0.1.0)</strong></a> ·
  <a href="#seven-signature-anime-themes"><strong>7 Themes</strong></a> ·
  <a href="#orbitz-studio--taskbar-popover"><strong>Studio &amp; Tray</strong></a> ·
  <a href="#key-features"><strong>Features</strong></a> ·
  <a href="#downloads-v010"><strong>3-OS Downloads</strong></a> ·
  <a href="#build-from-source"><strong>Build from Source</strong></a>
</p>

</div>

---

## Seven Signature Anime Themes

<p align="center">
  <img src="docs/images/themes-showcase.png" alt="Orbitz v0.1.0 — Seven Bespoke Anime-Tactical Radial Wheel Themes" width="100%" />
</p>

Every theme is engineered from scratch with its own **distinct vector silhouette**, **center aperture hub**, **outer telemetry orbital**, **active selection crest**, and **bottom nameplate** — zero generic reskins:

| Theme | Aesthetic Inspiration | Signature Craft |
| :--- | :--- | :--- |
| **`ASTRAL-01`** | *Arknights: Endfield HUD* | Machined stepped gunmetal L-plates, vermilion lock brackets & CAD crosshairs |
| **`SOLAR-INK`** | *Persona 5 / ZZZ Comic Pop* | Skewed jagged comic shards, halftone dot clusters, starburst ink & Acid-Volt lightning |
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

- **Native Zero-WebView Studio:** Left-click the tray icon (or run `orbitz studio`) to customize all 8 wheel slots, pick from 16 built-in vector icons, record any primary/fallback trigger (`Mouse4`, `Mouse5`, `Alt+Q`, `Ctrl+Space`, etc.), switch themes with live interactive wheel preview, and tune deadzone, wheel size & procedural SFX.
- **Custom HD Taskbar Popover (Windows) & Native Tray (macOS / Linux):** Right-click the tray icon to pause/resume global hooks, trigger the wheel, reload `orbitz.toml`, or swap between all 7 themes in a single click.

---

## Key Features

- **Muscle-Memory Radial Marking Menu:** Hold **`Mouse4`** or **`Alt + Q`** anywhere on screen, flick toward any slot, and release to execute — or switch to **Toggle & Click** mode. Includes angular hysteresis (`6.5°`) and deadzone Schmitt-trigger protection so slight cursor drift never misfires.
- **Expert Flick Zero-Latency Launch:** Fast flicks (`≤ 140 ms`) execute immediately with a sleek marking trail without even waiting for the wheel bloom animation.
- **4 Action Types per Slot (1–8 Slots):**
  - **App:** Launch any executable, `.lnk` shortcut, `.app` bundle, or CLI command with optional arguments.
  - **Website:** Open any URL (`youtube.com`, `https://...`, `localhost:3000`) in your default browser — plus native OS URI schemes (`ms-settings:`, `mailto:`, `steam:`).
  - **Folder:** Jump straight to any directory in Explorer / Finder / file manager.
  - **Shortcut (Hotkey):** Synthesize global OS key chords (`Win+Shift+S`, `Win+.`, `Cmd+Shift+4`, `Ctrl+Cmd+Space`, etc.) natively.
- **Balanced Default 8-Slot Layout:**
  - Cardinals (fastest flicks): **N** `YOUTUBE` · **E** `EXPLORER` · **S** `CMD` · **W** `NOTEPAD`
  - Diagonals (paired tools): **NE** `CAPTURE` · **SE** `SETTING` · **SW** `TASK MGR` · **NW** `EMOJI`
- **Procedural Micro-SFX:** Synthesized in-memory tactile open, tick, confirm, and cancel cues (lazy background audio thread — 0 threads when muted or idle).
- **Human-Readable Config & Hot-Reload:** Stored at standard OS config directory (`orbitz.toml`) with automatic 45 ms debounced hot-reload.

---

## Performance & Architecture

Measured directly on the native Windows release build (`orbitz.exe`):

| Metric | Orbitz v0.1.0 |
| :--- | :--- |
| **Single Release Binary** | **1.76 MB** *(zero Electron, zero WebView2, zero external DLLs)* |
| **Idle WorkingSet RAM** | **0.60 MB** *(1.82 MB private memory; buffers freed immediately on hide)* |
| **Idle CPU Usage** | **~0.00%** *(lock-free idle mouse hook fast-path + 120 ms idle wait)* |
| **Wheel Hover Render Speed (`1.0x`)** | **1.87 ms / frame (535 FPS)** *(locked to silky 120 FPS high-res pacing)* |
| **Wheel Hover Render Speed (`1.5x` HiDPI)** | **3.24 ms / frame (308 FPS)** |
| **Wheel Hover Render Speed (`2.0x` 4K/Retina)** | **5.01 ms / frame (199 FPS)** |
| **Telemetry / Network Calls** | **0** *(100% local offline utility)* |
| **Platform Support** | **Windows 10/11 · macOS 13+ (Apple Silicon & Intel) · Linux (X11 & Wayland)** |

---

## Downloads (v0.1.0)

Visit the [**Orbitz One-Click Download Page**](https://susantiyanto.github.io/Orbitz/) (auto-detects your OS) or download directly from [**GitHub Releases (v0.1.0)**](https://github.com/SusantiYanto/Orbitz/releases/latest):

| Package | Operating System | Architecture |
| :--- | :--- | :---: |
| **`orbitz-windows-x86_64-v0.1.0.zip`** | Windows 10 / 11 | `x86_64` |
| **`orbitz-macos-arm64-v0.1.0.tar.gz`** | macOS 13+ (Apple Silicon M1–M4) | `arm64` |
| **`orbitz-macos-x86_64-v0.1.0.tar.gz`** | macOS 13+ (Intel) | `x86_64` |
| **`orbitz-linux-x86_64-v0.1.0.tar.gz`** | Linux (X11 & XWayland) | `x86_64` |

> **Integrity Verification:** SHA-256 checksums for all release archives are published in `SHA256SUMS.txt` on the Releases page.

---

## Quick Start & OS Setup

### Windows 10 / 11
1. Download and extract **`orbitz-windows-x86_64-v0.1.0.zip`**.
2. Double-click **`orbitz.exe`** (it starts silently in the system tray and opens **Orbitz Studio** on first launch).
3. Hold **`Mouse4`** or **`Alt + Q`**, flick toward any slot, and release!
4. **Left-click** the tray icon to open **Orbitz Studio**, **right-click** for the quick theme & control popover.

### macOS (Apple Silicon & Intel)
1. Download and extract **`orbitz-macos-arm64-v0.1.0.tar.gz`** *(or `x86_64` for Intel Macs)*.
2. Run `./orbitz` from Terminal (or strip quarantine via `xattr -dr com.apple.quarantine ./orbitz`).
3. Grant **Accessibility** permission under **System Settings → Privacy & Security → Accessibility** so `CGEventTap` can listen for global `Mouse4` / `Option+Q` triggers.

### Linux (X11 & Wayland)
1. Download and extract **`orbitz-linux-x86_64-v0.1.0.tar.gz`**.
2. Ensure runtime libraries are installed (`libgtk-3-0`, `libayatana-appindicator3-1`, `libasound2`) and run `./orbitz`.
3. On **X11**, global `Mouse4` & `Alt+Q` triggers work natively via XInput2. On **pure Wayland** (GNOME, KDE, Hyprland, Sway), bind your compositor shortcut to `orbitz trigger` — see [docs/wayland-setup.md](docs/wayland-setup.md).

---

## CLI Subcommands

```bash
orbitz                        # Start background daemon & system tray
orbitz studio                 # Open Orbitz Studio visual configurator
orbitz trigger                # Open radial wheel at cursor via IPC (Wayland / scripts)
orbitz reload                 # Hot-reload orbitz.toml immediately
orbitz bench                  # Run 1.0x / 1.5x / 2.0x CPU vector FPS benchmark
orbitz quit                   # Gracefully stop the running daemon
```

---

## Build from Source

Requires **Rust 1.85+ (Edition 2024)**:

```bash
git clone https://github.com/SusantiYanto/Orbitz.git
cd Orbitz
cargo test --workspace
cargo build --release
```

On **Linux**, install build headers first:
```bash
sudo apt-get install -y pkg-config libasound2-dev libgtk-3-dev libayatana-appindicator3-dev
```

---

## License

Licensed under the [MIT License](LICENSE).
