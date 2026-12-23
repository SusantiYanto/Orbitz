<div align="center">

<img src="docs/images/hero-banner.png" alt="Orbitz v0.1.0 — Anime-Tactical Radial Quick-Menu for Windows, Linux & macOS" width="100%" />

<br />

[![Latest Release](https://img.shields.io/github/v/release/SusantiYanto/Orbitz?style=for-the-badge&logo=github&label=Release&color=FF4E26&labelColor=11131A)](https://github.com/SusantiYanto/Orbitz/releases/latest)
[![Platforms](https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20%7C%20macOS-D4D8E2?style=for-the-badge&labelColor=11131A)](https://susantiyanto.github.io/Orbitz/)
[![Built With](https://img.shields.io/badge/Engine-Pure%20Rust-18B8FF?style=for-the-badge&logo=rust&labelColor=11131A)](https://www.rust-lang.org/)
[![Idle RAM](https://img.shields.io/badge/Idle%20RAM-0.60%20MB-2EE59D?style=for-the-badge&labelColor=11131A)](#performance--architecture)
[![License](https://img.shields.io/badge/License-MIT-7C8599?style=for-the-badge&labelColor=11131A)](LICENSE)

<p>
  <strong>Flick to launch anything — in a single gesture.</strong><br />
  Ultra-lightweight <strong>Pure Rust</strong> anime-tactical radial quick-menu for apps, websites, folders &amp; keyboard shortcuts.<br />
  Engineered for <strong>0.60 MB idle RAM</strong>, <strong>~1.87 MB single binary</strong>, <strong>120+ FPS native vector rendering</strong>, <strong>zero WebView</strong>, and <strong>100% offline privacy</strong>.
</p>

<p>
  <a href="https://susantiyanto.github.io/Orbitz/"><strong>⬇ Download Orbitz v0.1.0</strong></a> ·
  <a href="#seven-signature-anime-themes"><strong>7 Themes</strong></a> ·
  <a href="#orbitz-studio--taskbar-popover"><strong>Studio &amp; Tray</strong></a> ·
  <a href="#downloads-v010"><strong>All 20 Packages</strong></a> ·
  <a href="#installation--usage-guide"><strong>Install &amp; Usage</strong></a> ·
  <a href="#security--integrity-verification"><strong>Security &amp; SHA-256</strong></a> ·
  <a href="#build-from-source"><strong>Build from Source</strong></a>
</p>

</div>

---

## What Is Orbitz?

**Orbitz** is a zero-bloat, native radial quick-menu built from the ground up in **Pure Rust**. Instead of alt-tabbing, digging through Start Menus, or cluttering your desktop with shortcuts, you simply hold **`Mouse4`** (or **`Alt + Q`**) anywhere on screen, flick your cursor toward one of 8 customizable slots, and release — launching apps, websites, folders, or OS keyboard shortcuts in a single fluid muscle-memory motion.

Every pixel — from the 7 bespoke anime-tactical radial wheels to the native **Orbitz Studio** visual configurator and the custom HD Windows taskbar popover — is rendered natively with `tiny-skia` + `fontdue` with **zero Electron, zero WebView2, zero runtime DLLs, and zero telemetry**.

---

## Seven Signature Anime Themes

<p align="center">
  <img src="docs/images/themes-showcase.png" alt="Orbitz v0.1.0 — Seven Bespoke Anime-Tactical Radial Wheel Themes" width="100%" />
</p>

Every theme is hand-engineered with its own **distinct vector silhouette**, **center aperture hub**, **outer telemetry orbital**, **active selection crest**, and **bottom nameplate** — zero generic color swaps:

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

- **Native Zero-WebView Studio (`orbitz studio`):** Left-click the tray icon to customize up to 8 wheel slots, pick from 16 built-in vector icons, browse executables/folders or paste URLs instantly, record any primary/fallback trigger (`Mouse4`, `Mouse5`, `Alt+Q`, `Ctrl+Space`, etc.), preview all 7 themes live at 120 FPS, and tune deadzone, wheel radius, telemetry ring & procedural SFX.
- **Custom HD Taskbar Popover (Windows) & Full Native Tray Menu (Linux / macOS):** Right-click the tray icon to open Studio, trigger the wheel, pause/resume global hooks, reload `orbitz.toml`, or swap between all 7 themes in a single click.

---

## Key Features

- **Muscle-Memory Radial Marking Menu:** Hold **`Mouse4`** or **`Alt + Q`** anywhere on screen, flick toward any slot, and release — or switch to **Toggle & Click** mode. Angular hysteresis (`6.5°`) and Schmitt-trigger deadzone protection eliminate accidental misfires.
- **Expert Flick Zero-Latency Launch:** Fast flicks (`≤ 140 ms`) execute immediately with a sleek marking trail without waiting for the bloom animation.
- **4 Action Types per Slot (1–8 Slots):**
  - **App:** Launch any executable, `.lnk` shortcut, `.app` bundle, `.desktop` file, or CLI binary with optional arguments.
  - **Website:** Open any URL (`youtube.com`, `https://...`, `localhost:3000`) in your default browser — plus native OS URI schemes (`ms-settings:`, `mailto:`, `steam:`).
  - **Folder:** Jump straight to any directory (`~`, Documents, project folders) in Explorer / Finder / file manager.
  - **Shortcut (Hotkey):** Synthesize global OS key chords (`Win+Shift+S`, `Win+.`, `Cmd+Shift+4`, `Ctrl+Cmd+Space`, etc.) natively.
- **Balanced Default 8-Slot Clock Layout:**
  - Cardinals (fastest flicks): **N** `YOUTUBE` · **E** `EXPLORER` · **S** `CMD` · **W** `NOTEPAD`
  - Diagonals (paired tools): **NE** `CAPTURE` · **SE** `SETTING` · **SW** `TASK MGR` · **NW** `EMOJI`
- **Procedural Micro-SFX:** Synthesized in-memory tactile open, tick, confirm, and cancel cues (lazy background audio worker — 0 threads when muted or idle, supports `F32`/`F64`/`I16`/`I32`/`U16` devices).
- **Start at Login & Hot-Reload Config:** Human-readable `orbitz.toml` with automatic 45 ms debounced hot-reload and native OS autostart registration (`start_at_login = true`).

---

## Performance & Architecture

Measured directly on the native Windows release build (`orbitz.exe`):

| Metric | Orbitz v0.1.0 |
| :--- | :--- |
| **Single Release Binary** | **~1.87 MB** *(zero Electron, zero WebView2, zero external DLLs)* |
| **Idle WorkingSet RAM** | **0.60 MB** *(pixmap & DIB buffers freed immediately on hide)* |
| **Idle CPU Usage** | **~0.00%** *(lock-free mouse hook fast-path + event-driven `select!` idle sleep)* |
| **Wheel Hover Render (`1.0x`)** | **1.74 ms / frame (576 FPS)** *(locked to silky 120 FPS high-res pacing)* |
| **Wheel Hover Render (`1.5x` HiDPI)** | **4.45 ms / frame (225 FPS)** |
| **Wheel Hover Render (`2.0x` 4K/Retina)** | **4.53 ms / frame (221 FPS)** |
| **Telemetry / Network Calls** | **0** *(100% local offline utility)* |
| **OS Support** | **Windows 10/11 (`x64`/`x86`/`arm64`) · Linux (`x86_64`/`aarch64`, X11 & Wayland) · macOS 13+ (`arm64`/`x64`/`universal`)** |

---

## Downloads (v0.1.0)

Visit the [**Orbitz Download Page**](https://susantiyanto.github.io/Orbitz/) (auto-detects your OS) or download any of the **20 official packages** + **`SHA256SUMS.txt`** + **Source Code** from [**GitHub Releases (v0.1.0)**](https://github.com/SusantiYanto/Orbitz/releases/latest):

### Windows (Windows 10 & Windows 11)

| Architecture | Installer (`.exe`) | Enterprise MSI (`.msi`) | Portable Archive (`.zip`) |
| :--- | :--- | :--- | :--- |
| **64-bit (`x64`) — Recommended** | `Orbitz_0.1.0_windows-x64-setup.exe` | `Orbitz_0.1.0_windows-x64.msi` | `Orbitz_0.1.0_windows-x64-portable.zip` |
| **32-bit (`x86`)** | `Orbitz_0.1.0_windows-x86-setup.exe` | `Orbitz_0.1.0_windows-x86.msi` | `Orbitz_0.1.0_windows-x86-portable.zip` |
| **ARM64 (`arm64`)** | `Orbitz_0.1.0_windows-arm64-setup.exe` | `Orbitz_0.1.0_windows-arm64.msi` | `Orbitz_0.1.0_windows-arm64-portable.zip` |

### Linux (X11, Native Wayland `wlr-layer-shell`, & XWayland)

| Format / Distro | `x86_64` (`amd64`) | `aarch64` (`arm64`) |
| :--- | :--- | :--- |
| **Universal AppImage** | `Orbitz_0.1.0_linux-x86_64.AppImage` | `Orbitz_0.1.0_linux-aarch64.AppImage` |
| **Ubuntu / Debian / Mint / Pop!_OS** | `Orbitz_0.1.0_amd64.deb` | `Orbitz_0.1.0_arm64.deb` |
| **Fedora / RHEL / openSUSE** | `Orbitz_0.1.0_x86_64.rpm` | `Orbitz_0.1.0_aarch64.rpm` |
| **Portable Tarball** | `Orbitz_0.1.0_linux-x86_64.tar.gz` | `Orbitz_0.1.0_linux-aarch64.tar.gz` |

### macOS (macOS 13+ Apple Silicon & Intel)

| Format | File | Description |
| :--- | :--- | :--- |
| **Universal Disk Image (Recommended)** | `Orbitz_0.1.0_macos-universal.dmg` | Single universal `Orbitz.app` for both Apple Silicon & Intel Macs |
| **Apple Silicon (`arm64`)** | `Orbitz_0.1.0_macos-arm64.dmg` | Native M1–M4 build |
| **Intel (`x64`)** | `Orbitz_0.1.0_macos-x64.dmg` | Native Intel x86_64 build |

### Checksums & Source Code
- **`SHA256SUMS.txt`** — SHA-256 checksum manifest for every release package.
- **Source Code** — Official `Source code (zip)` and `Source code (tar.gz)` archives attached automatically to every GitHub Release.

---

## Installation & Usage Guide

### Windows 10 / 11
1. **Installer (Recommended):** Run `Orbitz_0.1.0_windows-x64-setup.exe` *(or `.msi` / `x86` / `arm64`)* and follow the wizard.
   - *Portable option:* Extract `Orbitz_0.1.0_windows-x64-portable.zip` anywhere and double-click `orbitz.exe`.
2. Orbitz starts silently in the system tray and opens **Orbitz Studio** automatically on first launch.
3. **Hold `Mouse4` or `Alt + Q`**, flick toward any slot, and release to launch!
4. **Right-click** anywhere (or press **`Esc`**) while the wheel is open to cancel cleanly.
5. **Left-click** the system tray icon to open **Orbitz Studio**; **right-click** for the custom HD theme & control popover.

### Linux (Ubuntu, Debian, Fedora, Arch, openSUSE, NixOS)
- **Ubuntu / Debian / Mint:**
  ```bash
  sudo apt install ./Orbitz_0.1.0_amd64.deb
  orbitz
  ```
- **Fedora / RHEL / openSUSE:**
  ```bash
  sudo dnf install ./Orbitz_0.1.0_x86_64.rpm
  orbitz
  ```
- **Universal AppImage (any distro):**
  ```bash
  chmod +x Orbitz_0.1.0_linux-x86_64.AppImage
  ./Orbitz_0.1.0_linux-x86_64.AppImage
  ```
- **Portable `.tar.gz`:**
  ```bash
  tar -xzf Orbitz_0.1.0_linux-x86_64.tar.gz
  ./Orbitz_0.1.0_linux-x86_64/orbitz
  ```
- **X11 vs. Wayland:**
  - On **X11**, global `Mouse4` & `Alt+Q` triggers work out of the box via XInput2.
  - On **Wayland** (*Hyprland, Sway, KDE Plasma 6, River, Wayfire, Niri, GNOME*), Orbitz uses native **`zwlr_layer_shell_v1`** (or XWayland fallback on GNOME). Bind a compositor shortcut to `orbitz trigger` — see [docs/wayland-setup.md](docs/wayland-setup.md).
  - If your desktop lacks `libayatana-appindicator3`, Orbitz still runs cleanly without a tray icon (`orbitz studio` opens the configurator anytime).

### macOS (Apple Silicon & Intel)
1. Open **`Orbitz_0.1.0_macos-universal.dmg`** *(or `arm64.dmg` / `x64.dmg`)* and drag **`Orbitz.app`** into **`/Applications`**.
2. **First Launch (Gatekeeper):** Right-click `Orbitz.app` → **Open**, or run:
   ```bash
   xattr -dr com.apple.quarantine /Applications/Orbitz.app
   ```
3. Grant **Accessibility** permission under **System Settings → Privacy & Security → Accessibility** so `CGEventTap` can listen for global `Mouse4` / `Option+Q` triggers.
4. Click the **Orbitz** menu bar icon to open **Orbitz Studio**, switch themes, trigger the wheel, or pause hooks.

---

## CLI Subcommands

```bash
orbitz                        # Start background daemon & system tray
orbitz studio                 # Open Orbitz Studio visual configurator
orbitz trigger                # Open radial wheel at cursor via local IPC (Wayland / scripts)
orbitz reload                 # Hot-reload orbitz.toml immediately
orbitz bench                  # Run 1.0x / 1.5x / 2.0x CPU vector FPS benchmark
orbitz quit                   # Gracefully stop the running daemon
```

---

## Security & Integrity Verification

Orbitz is **100% offline**, collects **zero telemetry**, and uses per-user local IPC only (Windows Named Pipe `\\.\pipe\orbitz-ipc-<user>` / Unix socket with `0600` permissions — no listening TCP ports). See [SECURITY.md](SECURITY.md) for full details.

Always verify your download against **`SHA256SUMS.txt`** from the Release page:

- **Windows (PowerShell):**
  ```powershell
  Get-FileHash .\Orbitz_0.1.0_windows-x64-setup.exe -Algorithm SHA256
  ```
- **Linux:**
  ```bash
  sha256sum -c SHA256SUMS.txt --ignore-missing
  ```
- **macOS:**
  ```bash
  shasum -a 256 -c SHA256SUMS.txt --ignore-missing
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

Licensed under the [MIT License](LICENSE) · Created by [SusantiYanto](https://github.com/SusantiYanto).
