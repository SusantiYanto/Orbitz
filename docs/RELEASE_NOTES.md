## Orbitz v0.2.0 — Windows & Linux Release

**Flick to launch anything — in a single gesture.** Orbitz v0.2.0 is a major precision & cross-platform upgrade for the Pure Rust, zero-WebView anime-tactical radial quick-menu (`1.94 MB` Win64 binary, `0.61 MB` idle daemon RAM, `278 FPS` native CPU vector rendering, `0` telemetry).

---

### What's New in v0.2.0

#### Precision Wheel Engine & Input
- **Zero-Flicker Hold & Flick vs. Toggle & Click:** Rewrote low-level mouse & keyboard hook tracking with paired DOWN/UP state latches (plus X11 `query_keymap()` auto-repeat filtering on Linux), completely eliminating trigger flicker when moving across screens.
- **Selectable Confirm Selection Mode:** Choose how to confirm a slice right inside **Triggers → `03 // CONFIRM SELECTION`**:
  - **Release Trigger** (classic Hold & Flick muscle memory)
  - **Left Click** (click left button to launch; Right-Click or outside cancels)
  - **Right Click** (click right button to launch; Left-Click cancels)
- **Cursor-Centered Spawn:** Radial wheel now opens centered directly on your cursor anywhere on screen (even near monitor edges).
- **Proportional Wheel Size (60%–160%):** Scale the entire radial wheel cleanly while maintaining crisp vector sharpness and proportional deadzone.
- **Independent HUD Overlay Toggles:** Toggle **Outer Telemetry Compass Ring**, **Bottom Action HUD Nameplate** (with WCAG AAA high-contrast styling across all 7 themes including `SOLAR-INK`), and **Live Cursor Tracking Line** individually.

#### Redesigned Orbitz Studio v0.2
- **Carbon-Graphite Top-Nav Chassis:** Clean top navigation bar (`Wheel Slots`, `Themes & Look`, `Triggers`, `Preferences`), recessed control trays, hardware slide-switches, ruler faders, and pure vector icons.
- **60 FPS Fullscreen Performance:** Cached calibration backdrop, opaque row `memcpy`, `softbuffer::present_with_damage` dirty-rect wheel updates, and instant `< 0.2 ms` `WM_PAINT` cache repaint when uncovering or resizing Studio.
- **Smart Launch Behavior:** Opening `orbitz` manually opens **Orbitz Studio** immediately; OS login startup runs silently via `--background` in the system tray (**0.61 MB RAM**).
- **Script-Gated Lazy Font Loading:** Non-ASCII symbol/CJK/emoji fallback fonts are loaded lazily only when needed, slashing Studio memory usage.

#### Full 1:1 Windows & Linux Parity
- **Windows (`x64`):** Replaced shell-based app launching with direct Win32 `CreateProcessW` + `App Paths` Registry + `ShellExecuteW` (never hijacks your browser for apps, supports UAC-elevated binaries like `taskmgr.exe`, console shells, `.lnk` shortcuts, and native URI schemes).
- **Linux (`x86_64`, X11 & Wayland):**
  - Native media & volume actions via `playerctl`, `wpctl`, and `pactl` with `XF86Audio*` key fallback.
  - Auto-detected native Screenshot (`gnome-screenshot`, `spectacle`, `xfce4-screenshooter`, `flameshot`, `grimblast`, `hyprshot`, fallback `Print`) and Task Manager (`gnome-system-monitor`, `plasma-systemmonitor`, `ksysguard`, `xfce4-taskmanager`, `missioncenter`, etc.).
  - Fixed Wayland `zwlr_layer_shell_v1` HiDPI buffer scaling for custom `wheel.scale` & `radius_outer` plus mouse-trigger button release.
  - Added `Toggle Mode (Tap to Open)` to the Linux tray menu and `focus_existing_studio_window()` single-instance window focus.

---

### Release Packages Included (6 Packages + `SHA256SUMS.txt` + Source)

#### Windows (`x64`)
- **`Orbitz-Setup-v0.2.0-win64.exe`** — Inno Setup 64-bit installer *(Recommended)*
- **`Orbitz-v0.2.0-win64-portable.zip`** — Standalone portable ZIP archive

#### Linux (`x86_64` / `amd64`)
- **`Orbitz-v0.2.0-linux-x86_64.AppImage`** — Universal AppImage *(Recommended)*
- **`orbitz_0.2.0_amd64.deb`** — Debian / Ubuntu / Mint / Pop!_OS package
- **`orbitz-0.2.0-1.x86_64.rpm`** — Fedora / RHEL / openSUSE package
- **`Orbitz-v0.2.0-linux-x86_64.tar.gz`** — Portable tarball with Wayland setup guide

#### Integrity & Source
- **`SHA256SUMS.txt`** — Verified SHA-256 checksums for all 6 packages.
- **Source Code** — `Source code (zip)` and `Source code (tar.gz)` attached automatically below.

---

### Checksum Verification
- **Windows (PowerShell):** `Get-FileHash .\Orbitz-Setup-v0.2.0-win64.exe -Algorithm SHA256`
- **Linux:** `sha256sum -c SHA256SUMS.txt --ignore-missing`
