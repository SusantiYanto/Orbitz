# Orbitz on Linux (X11 & Wayland) Setup Guide

Orbitz `v0.1.0` supports **X11**, **native Wayland (`zwlr_layer_shell_v1`)**, and **XWayland** across Ubuntu, Debian, Fedora, Arch, openSUSE, and NixOS.

## X11
Works out of the box with 32-bit ARGB per-pixel transparency, chunked HiDPI rendering, empty `XShape` click-through input regions, and native XInput2 global hooks.

## Wayland (Hyprland / Sway / KDE Plasma 6 / River / Wayfire / GNOME)
- **Hyprland, Sway, KDE Plasma 6, River, Wayfire, Labwc, Niri, Cosmic:** Orbitz automatically uses a native **Wayland `zwlr_layer_shell_v1`** transparent overlay surface with direct Wayland pointer/keyboard input (works even on pure Wayland without XWayland!).
- **GNOME Wayland:** Automatically falls back to XWayland ARGB surface when `DISPLAY` is available.
- **System Tray:** If your desktop or minimal WM does not have `libayatana-appindicator3` / StatusNotifierItem installed, Orbitz automatically continues running cleanly without a tray icon (`orbitz studio` opens the visual configurator at any time).
- **Hotkey Synthesis on Wayland:** Install `wtype` for Wayland-native shortcut chords (or `xdotool` on X11).

Because Wayland compositors isolate global keyboard/mouse hooks by design, bind your preferred shortcut directly to Orbitz's ultra-fast Unix-socket IPC subcommand (< 2 ms latency):

### Hyprland (`~/.config/hypr/hyprland.conf`)
```ini
bind = ALT, Q, exec, orbitz trigger
```

### Sway (`~/.config/sway/config`)
```ini
bindsym Mod1+q exec orbitz trigger
```

### KDE Plasma / GNOME Wayland
Add a custom keyboard shortcut in System Settings running:
- `orbitz trigger` (Opens the Radial Quick-Menu at cursor)
- `orbitz studio` (Opens Orbitz Studio configurator)
