## Orbitz v0.1.0 — Anime-Tactical Radial Quick-Menu

**Flick to launch anything — in a single gesture.** Orbitz v0.1.0 is an ultra-lightweight, zero-WebView, **Pure Rust** radial quick-menu app, website, folder & shortcut launcher (`~1.76 MB` binary, `0.60 MB` idle WorkingSet RAM, `120+ FPS` native vector rendering, `0` telemetry) for **Windows, macOS, and Linux**.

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
  - Customize up to 8 wheel slots (**App**, **Website** in default browser, **Folder**, or **Hotkey Shortcut**) with 16 built-in vector icons and live interactive wheel preview.
  - Record custom primary & fallback triggers (`Mouse4`, `Mouse5`, `Alt+Q`, `Ctrl+Space`, or any chord), choose **Hold & Flick** or **Toggle & Click** mode, adjust deadzone, wheel size, outer ring, and procedural SFX volume.
  - Instant hot-reload via human-readable `orbitz.toml`.
- **Custom HD Taskbar Popover (Windows) & Native OS Tray (Linux / macOS):**
  - Left-click to open Orbitz Studio; right-click for instant Active/Paused toggle, Trigger Wheel, Reload Config, and 1-click 7-theme swatch switcher.
- **Engineered for Extreme Efficiency:**
  - Single native binary (`~1.76 MB`), `0.60 MB` idle WorkingSet RAM on Windows (`0%` idle CPU), static wheel layer caching, and high-resolution frame pacing (`199–535 FPS` raw CPU vector render speed).

---

### Packages Included

| File | Platform | Architecture |
| :--- | :--- | :---: |
| `orbitz-windows-x86_64-v0.1.0.zip` | Windows 10 / 11 | `x86_64` |
| `orbitz-macos-arm64-v0.1.0.tar.gz` | macOS 13+ (Apple Silicon M1–M4) | `arm64` |
| `orbitz-macos-x86_64-v0.1.0.tar.gz` | macOS 13+ (Intel) | `x86_64` |
| `orbitz-linux-x86_64-v0.1.0.tar.gz` | Linux (X11 & XWayland) | `x86_64` |
| `SHA256SUMS.txt` | All platforms — SHA-256 checksums for every release archive | — |

---

### Quick Start
- **Windows:** Extract `orbitz-windows-x86_64-v0.1.0.zip` and run `orbitz.exe`. Hold **`Mouse4`** or **`Alt + Q`**, flick toward a slot, and release! Left-click the tray icon for **Orbitz Studio**, right-click for the quick popover.
- **macOS:** Extract `orbitz-macos-arm64-v0.1.0.tar.gz` *(or `x86_64` for Intel)*, run `./orbitz`, and grant **Accessibility** permission under *System Settings → Privacy & Security → Accessibility* for global triggers.
- **Linux:** Extract `orbitz-linux-x86_64-v0.1.0.tar.gz` and run `./orbitz` (global `Mouse4`/`Alt+Q` works natively on X11; on pure Wayland bind a desktop shortcut to `orbitz trigger` — see `wayland-setup.md`).
