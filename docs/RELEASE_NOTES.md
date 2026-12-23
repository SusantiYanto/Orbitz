## Orbitz v0.1.0 — Anime-Tactical Radial Quick-Menu (Windows, Linux & macOS)

**Flick to launch anything — in a single gesture.** Orbitz v0.1.0 is an ultra-lightweight, zero-WebView, **Pure Rust** radial quick-menu for apps, websites, folders & keyboard shortcuts (`~1.87 MB` binary, `0.60 MB` idle WorkingSet RAM, `120+ FPS` native vector rendering, `0` telemetry).

### Highlights
- **7 Bespoke Anime-Tactical Wheel Themes** *(each with its own vector silhouette, center hub, outer frame & nameplate)*:
  - **ASTRAL-01** *(Endfield HUD)* — Gunmetal + Signal Vermilion stepped industrial plates.
  - **SOLAR-INK** *(Persona 5 / ZZZ Pop)* — Chalk White + Crimson + Acid-Volt jagged comic shards & starburst backdrop.
  - **ASTROLABE** *(Star Rail / Metaphor)* — Midnight Navy + Antique Brass cathedral petals & dual armillary ring.
  - **YORHA-02** *(NieR: Automata OS)* — Warm Parchment + Olive Charcoal pure military arcs & 3-square mosaic ticks.
  - **SCHALE** *(Blue Archive)* — Crisp Ice White + Electric Sky Azure halo wedges.
  - **SAKURA** *(Sakura Kamon)* — Lacquer Plum + Sakura Blossom Pink + Gold-Leaf M-notched cherry blossom petals & *Tanzaku* shrine plaque.
  - **VERDANT** *(Akasha / Zonai)* — Carved Jade-Obsidian + Luminous Emerald + Bronze-Gold floating jade crystals, neural circuit conduits & octagonal outer frame.
- **Native Orbitz Studio (Zero-WebView Configurator):**
  - Customize 1–8 wheel slots (**App**, **Website**, **Folder**, or **Hotkey**) with 16 built-in vector icons, instant clipboard paste, and live 120 FPS interactive preview.
  - Record custom primary & fallback triggers (`Mouse4`, `Mouse5`, `Alt+Q`, `Ctrl+Space`, etc.), choose **Hold & Flick** or **Toggle & Click**, and tune deadzone, wheel radius & procedural SFX.
- **True Cross-Platform Native Support:**
  - **Windows 10 / 11 (`x64`, `x86`, `arm64`):** PerMonitorV2 HiDPI layered overlay, custom HD taskbar popover, per-user Named Pipe IPC, native Win32 clipboard, high-resolution 120 FPS waitable timer, and `start_at_login` registry sync.
  - **Linux (`x86_64`, `aarch64`):** Native X11 (`XInput2` + chunked HiDPI ARGB `XShape` + `XTEST`) **and** native Wayland (`zwlr_layer_shell_v1` for Hyprland, Sway, KDE Plasma 6, River, Wayfire, Niri) with XWayland fallback, `fontconfig` auto-detection, cross-DE default apps, and graceful tray-less fallback.
  - **macOS 13+ (`arm64`, `x64`, `universal`):** Native `Orbitz.app` bundle, Quartz Core `CALayer` Retina overlay with mixed-DPI multi-monitor accuracy, `CGEventTap` drag/key-repeat/right-click handling, and LaunchAgent autostart.

---

### Release Packages Included (20 Packages + `SHA256SUMS.txt` + Source)

#### Windows
- **64-bit (`x64`):** `Orbitz_0.1.0_windows-x64-setup.exe` · `Orbitz_0.1.0_windows-x64.msi` · `Orbitz_0.1.0_windows-x64-portable.zip`
- **32-bit (`x86`):** `Orbitz_0.1.0_windows-x86-setup.exe` · `Orbitz_0.1.0_windows-x86.msi` · `Orbitz_0.1.0_windows-x86-portable.zip`
- **ARM64 (`arm64`):** `Orbitz_0.1.0_windows-arm64-setup.exe` · `Orbitz_0.1.0_windows-arm64.msi` · `Orbitz_0.1.0_windows-arm64-portable.zip`

#### Linux
- **Universal AppImage:** `Orbitz_0.1.0_linux-x86_64.AppImage` · `Orbitz_0.1.0_linux-aarch64.AppImage`
- **Debian / Ubuntu (`.deb`):** `Orbitz_0.1.0_amd64.deb` · `Orbitz_0.1.0_arm64.deb`
- **Fedora / RHEL / openSUSE (`.rpm`):** `Orbitz_0.1.0_x86_64.rpm` · `Orbitz_0.1.0_aarch64.rpm`
- **Portable Archive (`.tar.gz`):** `Orbitz_0.1.0_linux-x86_64.tar.gz` · `Orbitz_0.1.0_linux-aarch64.tar.gz`

#### macOS
- **Apple Silicon (`arm64`):** `Orbitz_0.1.0_macos-arm64.dmg`
- **Intel (`x64`):** `Orbitz_0.1.0_macos-x64.dmg`
- **Universal (`arm64` + `x64`):** `Orbitz_0.1.0_macos-universal.dmg`

#### Integrity & Source
- **`SHA256SUMS.txt`** — SHA-256 checksums for all 20 packages.
- **Source Code** — `Source code (zip)` and `Source code (tar.gz)` attached automatically below.

---

### How to Install & Use
- **Windows:** Run `Orbitz_0.1.0_windows-x64-setup.exe` *(or `.msi` / extract `-portable.zip`)*. Hold **`Mouse4`** or **`Alt + Q`**, flick toward a slot, and release! Left-click the tray icon to open **Orbitz Studio**; right-click for the quick theme & control popover.
- **Linux:** Install `.deb` (`sudo apt install ./Orbitz_0.1.0_amd64.deb`), `.rpm` (`sudo dnf install ./Orbitz_0.1.0_x86_64.rpm`), or run the `.AppImage` (`chmod +x Orbitz_*.AppImage && ./Orbitz_*.AppImage`). Global `Mouse4`/`Alt+Q` works natively on X11; on Wayland, bind a desktop shortcut to `orbitz trigger`.
- **macOS:** Open `Orbitz_0.1.0_macos-universal.dmg` and drag `Orbitz.app` into `/Applications`. Because community builds are ad-hoc signed, on first open right-click `Orbitz.app` → **Open** (or run `xattr -dr com.apple.quarantine /Applications/Orbitz.app`), then grant **Accessibility** permission under *System Settings → Privacy & Security → Accessibility*.

---

### Security & Checksum Verification
Orbitz is **100% offline** with **zero telemetry** and no listening network ports. Verify your download against `SHA256SUMS.txt`:
- **Windows (PowerShell):** `Get-FileHash .\Orbitz_0.1.0_windows-x64-setup.exe -Algorithm SHA256`
- **Linux:** `sha256sum -c SHA256SUMS.txt --ignore-missing`
- **macOS:** `shasum -a 256 -c SHA256SUMS.txt --ignore-missing`
