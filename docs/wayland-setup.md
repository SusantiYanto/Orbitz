# Orbitz on Linux (X11 & Wayland) Setup Guide

Orbitz `v0.1.0` supports both **X11** and **Wayland** sessions natively.

## X11
Works out of the box with 32-bit ARGB per-pixel transparency and empty `XShape` click-through input regions.

## Wayland (Hyprland / Sway / KDE Plasma / GNOME)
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
