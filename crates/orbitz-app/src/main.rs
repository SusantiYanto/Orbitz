#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod showcase;

use crossbeam_channel::{select, unbounded};
#[cfg(not(target_os = "windows"))]
use muda::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use notify::{EventKind, RecursiveMode, Watcher};
use orbitz_audio::SfxEngine;
use orbitz_core::fsm::SfxCue;
use orbitz_core::{
    GestureCommand, GestureEvent, GestureFsm, OrbitzConfig, Point2D, ThemeId, TriggerMode,
    TriggerSpec,
};
use orbitz_platform::actions::execute_action;
use orbitz_platform::ipc::{IpcCommand, send_ipc_command, start_ipc_server};
use orbitz_platform::{
    HookConfig, OverlaySurface, PlatformInputEvent, PlatformRuntime, PopupWindowEvent,
};
use orbitz_render::{
    Pixmap, TRAY_POPUP_LOGICAL_H, TRAY_POPUP_LOGICAL_W, TrayPopupAction, TrayPopupHit,
    TrayPopupState, clear_wheel_cache, export_logo_assets, hit_test_tray_popup,
    hit_test_tray_popup_detailed, render_tray_icon, render_tray_popup, render_tray_popup_into,
    render_wheel, render_wheel_into, tray_popup_dimensions, wheel_pixmap_dimensions_for_config,
};
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if !args.is_empty() {
        orbitz_platform::attach_parent_console();
    }

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let config_path = OrbitzConfig::default_config_path();

    let mut is_autostart = false;
    if let Some(cmd) = args.first().map(|s| s.as_str()) {
        match cmd {
            "--background" | "--autostart" => {
                is_autostart = true;
            }
            "studio" | "--studio" => {
                if let Err(err) = orbitz_studio::run_studio(config_path) {
                    eprintln!("Orbitz Studio error: {err}");
                    std::process::exit(1);
                }
                return;
            }
            "trigger" => {
                dispatch_cli_ipc(&IpcCommand::TriggerWheel);
                return;
            }
            "reload" => {
                dispatch_cli_ipc(&IpcCommand::ReloadConfig);
                return;
            }
            "quit" => {
                dispatch_cli_ipc(&IpcCommand::Quit);
                return;
            }
            "export-logo" => {
                let out_dir = args
                    .get(1)
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("assets"));
                if let Err(err) = export_logo_assets(&out_dir) {
                    eprintln!("Logo export error: {err}");
                    std::process::exit(1);
                }
                println!("Exported Orbitz logo assets to {}", out_dir.display());
                return;
            }
            "bench" => {
                run_render_benchmark();
                return;
            }
            "export-showcase" => {
                let out_dir = args
                    .get(1)
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("docs/images"));
                if let Err(err) = showcase::export_all_showcase_assets(&out_dir) {
                    eprintln!("Showcase export error: {err}");
                    std::process::exit(1);
                }
                println!("Exported Orbitz editorial showcase assets to {}", out_dir.display());
                return;
            }
            "preview-export" => {
                let out_dir = args
                    .get(1)
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("previews"));
                if let Err(err) = export_visual_previews(&out_dir) {
                    eprintln!("Preview export error: {err}");
                    std::process::exit(1);
                }
                println!("Exported Orbitz visual previews to {}", out_dir.display());
                return;
            }
            "--help" | "-h" | "help" => {
                print_help();
                return;
            }
            _ => {
                eprintln!("Unknown subcommand '{cmd}'.");
                print_help();
                std::process::exit(2);
            }
        }
    }

    if let Err(err) = run_daemon(config_path, is_autostart) {
        log::error!("Orbitz daemon failed: {err}");
        eprintln!("Orbitz daemon failed: {err}");
        std::process::exit(1);
    }
}

fn dispatch_cli_ipc(cmd: &IpcCommand) {
    if let Err(err) = send_ipc_command(cmd) {
        eprintln!("{err}");
        std::process::exit(1);
    }
}

fn print_help() {
    println!(
        "Orbitz v{} — Ultra-Lightweight Pure Rust Anime-Tactical Radial Quick-Menu\n\n\
         USAGE:\n  \
         orbitz                        Start daemon, system tray & open Orbitz Studio\n  \
         orbitz --background           Start silently in system tray (used at OS login)\n  \
         orbitz studio                 Open transient Orbitz Studio visual configurator\n  \
         orbitz trigger                Trigger radial menu at cursor via IPC (Wayland/CLI)\n  \
         orbitz preview-export [DIR]   Render PNG previews of all themes & Studio tabs\n  \
         orbitz export-logo [DIR]      Export Orbitz PNG (512px) and multi-res Windows ICO\n  \
         orbitz bench                  Run 1.0x / 1.5x / 2.0x vector FPS benchmark\n  \
         orbitz reload                 Hot-reload orbitz.toml\n  \
         orbitz quit                   Stop the running daemon\n",
        env!("CARGO_PKG_VERSION")
    );
}

fn build_hook_config(cfg: &OrbitzConfig, paused: bool) -> HookConfig {
    HookConfig {
        primary_trigger: TriggerSpec::parse(&cfg.general.trigger),
        fallback_trigger: TriggerSpec::parse(&cfg.general.fallback_trigger),
        paused,
    }
}

fn spawn_studio_subprocess() {
    // Focus existing Orbitz Studio window immediately if already open (single-instance!).
    if orbitz_platform::focus_existing_studio_window() {
        return;
    }
    if let Ok(exe) = env::current_exe() {
        let _ = Command::new(exe).arg("studio").spawn();
    }
}

fn run_daemon(config_path: PathBuf, is_autostart: bool) -> Result<(), String> {
    let first_run = !config_path.exists();
    let mut cfg = OrbitzConfig::load_or_create(&config_path).map_err(|e| e.to_string())?;

    // Preserve installer-registered autostart on first run instead of deleting it!
    if first_run && orbitz_platform::is_start_at_login_enabled() {
        cfg.general.start_at_login = true;
        let _ = cfg.save_to_path(&config_path);
    }

    let ipc_rx = match start_ipc_server() {
        Ok(rx) => rx,
        Err(_) => {
            if !is_autostart {
                let _ = send_ipc_command(&IpcCommand::OpenStudio);
            }
            return Ok(());
        }
    };
    let mut hooks_paused = false;
    let mut hooks_suspended_until: Option<Instant> = None;

    if let Err(err) = orbitz_platform::sync_start_at_login(cfg.general.start_at_login) {
        log::warn!("Could not sync start_at_login: {err}");
    }

    let (platform, input_rx) = PlatformRuntime::init(build_hook_config(&cfg, hooks_paused))?;
    let mut wheel_overlay = platform.create_overlay("orbitz-wheel")?;
    let mut tray_popup = platform.create_tray_popup()?;

    #[cfg(target_os = "linux")]
    let gtk_ready = match gtk::init() {
        Ok(()) => true,
        Err(err) => {
            log::warn!("GTK init failed (system tray unavailable; daemon & CLI IPC still active): {err}");
            false
        }
    };

    let (cfg_tx, cfg_rx) = unbounded::<()>();
    let mut _watcher = notify::recommended_watcher(move |res: Result<notify::Event, _>| {
        if let Ok(ev) = res
            && matches!(ev.kind, EventKind::Modify(_) | EventKind::Create(_))
        {
            let _ = cfg_tx.try_send(());
        }
    })
    .ok();
    if let (Some(w), Some(dir)) = (_watcher.as_mut(), config_path.parent()) {
        let _ = w.watch(dir, RecursiveMode::NonRecursive);
    }

    let (rgba, iw, ih) = render_tray_icon(32);
    let icon = Icon::from_rgba(rgba, iw, ih).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    let _tray = match TrayIconBuilder::new()
        .with_tooltip("Orbitz — Radial Quick-Menu (Left-click: Studio, Right-click: Menu)")
        .with_icon(icon)
        .build()
    {
        Ok(t) => Some(t),
        Err(err) => {
            log::warn!("System tray icon unavailable (continuing in background mode): {err}");
            None
        }
    };

    #[cfg(not(target_os = "windows"))]
    let (
        item_studio,
        item_trigger,
        item_toggle_mode,
        item_reload,
        item_pause,
        item_quit,
        theme_items,
        _tray,
    ) = {
        let tray_menu = Menu::new();
        let item_studio = MenuItem::new("Open Orbitz Studio", true, None);
        let item_trigger = MenuItem::new("Trigger Wheel", true, None);
        let item_toggle_mode = CheckMenuItem::new(
            "Toggle Mode (Tap to Open)",
            true,
            cfg.general.mode == TriggerMode::Toggle,
            None,
        );
        let theme_submenu = Submenu::new("Theme", true);
        let mut theme_items: Vec<(ThemeId, CheckMenuItem)> = Vec::with_capacity(ThemeId::ALL.len());
        for theme_id in ThemeId::ALL {
            let item = CheckMenuItem::new(
                theme_id.display_name(),
                true,
                cfg.general.theme == theme_id,
                None,
            );
            let _ = theme_submenu.append(&item);
            theme_items.push((theme_id, item));
        }
        let item_reload = MenuItem::new("Reload orbitz.toml", true, None);
        let item_pause = CheckMenuItem::new("Pause Global Hooks", true, false, None);
        let item_quit = MenuItem::new("Quit Orbitz", true, None);
        let _ = tray_menu.append_items(&[
            &item_studio,
            &item_trigger,
            &item_toggle_mode,
            &PredefinedMenuItem::separator(),
            &theme_submenu,
            &PredefinedMenuItem::separator(),
            &item_reload,
            &item_pause,
            &PredefinedMenuItem::separator(),
            &item_quit,
        ]);
        #[cfg(target_os = "linux")]
        let can_build_tray = gtk_ready;
        #[cfg(not(target_os = "linux"))]
        let can_build_tray = true;

        let tray = if can_build_tray {
            match TrayIconBuilder::new()
                .with_tooltip("Orbitz — Radial Quick-Menu")
                .with_icon(icon)
                .with_menu(Box::new(tray_menu))
                .build()
            {
                Ok(t) => Some(t),
                Err(err) => {
                    log::warn!(
                        "System tray icon unavailable ({err}); Orbitz daemon remains active via global hooks & CLI"
                    );
                    None
                }
            }
        } else {
            None
        };
        (
            item_studio,
            item_trigger,
            item_toggle_mode,
            item_reload,
            item_pause,
            item_quit,
            theme_items,
            tray,
        )
    };

    let sfx = SfxEngine::spawn();
    let mut fsm = GestureFsm::new();

    let mut wheel_pixmap: Option<Pixmap> = None;
    let mut popup_pixmap: Option<Pixmap> = None;
    let mut popup_pos: (i32, i32) = (0, 0);
    let mut popup_scale: f32 = 1.0;
    let mut popup_hovered: Option<TrayPopupAction> = None;

    let mut pending_reload_at: Option<Instant> = None;
    let mut pending_input: Option<PlatformInputEvent> = None;
    let mut pending_ipc: Option<IpcCommand> = None;
    let mut pending_tray: Option<TrayIconEvent> = None;
    #[cfg(not(target_os = "windows"))]
    let mut pending_menu: Option<MenuEvent> = None;

    let start_time = Instant::now();
    let mut last_tick = Instant::now();
    #[cfg(not(target_os = "windows"))]
    let menu_rx = MenuEvent::receiver();
    let tray_rx = TrayIconEvent::receiver();

    if !is_autostart {
        spawn_studio_subprocess();
    }

    platform.trim_idle_memory();

    log::info!(
        "Orbitz v{} daemon active (trigger='{}', fallback='{}', theme='{}', config='{}')",
        env!("CARGO_PKG_VERSION"),
        cfg.general.trigger,
        cfg.general.fallback_trigger,
        cfg.general.theme.display_name(),
        config_path.display()
    );

    loop {
        platform.pump_events();
        #[cfg(target_os = "linux")]
        if gtk_ready {
            while gtk::events_pending() {
                gtk::main_iteration_do(false);
            }
        }

        // Safety auto-resume if Studio crashed while recording a shortcut
        if let Some(deadline) = hooks_suspended_until
            && Instant::now() >= deadline
        {
            hooks_suspended_until = None;
            platform.update_hook_config(build_hook_config(&cfg, hooks_paused));
        }

        let effective_paused = hooks_paused || hooks_suspended_until.is_some();

        // 1. Drain tray icon clicks
        while let Some(ev) = pending_tray.take().or_else(|| tray_rx.try_recv().ok()) {
            if let TrayIconEvent::Click {
                button,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                match button {
                    MouseButton::Left => {
                        if tray_popup.is_visible() {
                            tray_popup.hide();
                            popup_pixmap = None;
                            popup_hovered = None;
                            platform.trim_idle_memory();
                        }
                        spawn_studio_subprocess();
                    }
                    MouseButton::Right if cfg!(target_os = "windows") => {
                        if tray_popup.is_visible() {
                            tray_popup.hide();
                            popup_pixmap = None;
                            popup_hovered = None;
                            platform.trim_idle_memory();
                        } else {
                            if fsm.is_active() {
                                let now_ms = start_time.elapsed().as_millis() as u64;
                                let cmds = fsm.handle(GestureEvent::Cancel { now_ms }, &cfg);
                                apply_fsm_commands(
                                    cmds,
                                    &cfg,
                                    &platform,
                                    &sfx,
                                    wheel_overlay.as_mut(),
                                    &mut wheel_pixmap,
                                );
                            }
                            let cursor = platform.cursor_position();
                            let mon = platform.monitor_at_point(cursor);
                            popup_scale = mon.scale_factor().clamp(1.0, 3.0);
                            let (pw, ph) = tray_popup_dimensions(popup_scale);
                            let pw_f = TRAY_POPUP_LOGICAL_W * popup_scale;
                            let ph_f = TRAY_POPUP_LOGICAL_H * popup_scale;
                            let margin = 8.0 * popup_scale;
                            let min_x = mon.x as f32 + margin;
                            let max_x = (mon.x + mon.width) as f32 - pw_f - margin;
                            let min_y = mon.y as f32 + margin;
                            let max_y = (mon.y + mon.height) as f32 - ph_f - margin;
                            let px = (cursor.x - pw_f * 0.5)
                                .clamp(min_x, max_x.max(min_x))
                                .round() as i32;
                            let above_y = cursor.y - ph_f - 10.0 * popup_scale;
                            let py = if above_y >= min_y {
                                above_y
                            } else {
                                (cursor.y + 12.0 * popup_scale).clamp(min_y, max_y.max(min_y))
                            }
                            .round() as i32;

                            popup_pos = (px, py);
                            popup_hovered = None;
                            let mut pm = Pixmap::new(pw, ph).expect("valid popup pixmap");
                            render_tray_popup_into(
                                &mut pm,
                                &cfg,
                                TrayPopupState {
                                    paused: hooks_paused,
                                    hovered: None,
                                },
                                popup_scale,
                            );
                            tray_popup.show_pixmap(px, py, &pm);
                            popup_pixmap = Some(pm);
                        }
                    }
                    _ => {}
                }
            }
        }

        // 1b. Handle interactive hover / hover-leave / click / dismiss inside custom taskbar popup
        while let Some(pev) = tray_popup.poll_event() {
            match pev {
                PopupWindowEvent::HoverMoved {
                    local_px_x,
                    local_px_y,
                } => {
                    let lx = local_px_x as f32 / popup_scale;
                    let ly = local_px_y as f32 / popup_scale;
                    let next_hover = hit_test_tray_popup(lx, ly);
                    tray_popup.set_pointer_cursor(next_hover.is_some());
                    if next_hover != popup_hovered {
                        popup_hovered = next_hover;
                        if let Some(pm) = popup_pixmap.as_mut() {
                            render_tray_popup_into(
                                pm,
                                &cfg,
                                TrayPopupState {
                                    paused: hooks_paused,
                                    hovered: popup_hovered,
                                },
                                popup_scale,
                            );
                            tray_popup.update_pixmap(popup_pos.0, popup_pos.1, pm);
                        }
                    }
                }
                PopupWindowEvent::HoverLeft => {
                    tray_popup.set_pointer_cursor(false);
                    if popup_hovered.is_some() {
                        popup_hovered = None;
                        if let Some(pm) = popup_pixmap.as_mut() {
                            render_tray_popup_into(
                                pm,
                                &cfg,
                                TrayPopupState {
                                    paused: hooks_paused,
                                    hovered: None,
                                },
                                popup_scale,
                            );
                            tray_popup.update_pixmap(popup_pos.0, popup_pos.1, pm);
                        }
                    }
                }
                PopupWindowEvent::LeftClicked {
                    local_px_x,
                    local_px_y,
                } => {
                    let lx = local_px_x as f32 / popup_scale;
                    let ly = local_px_y as f32 / popup_scale;
                    match hit_test_tray_popup_detailed(lx, ly) {
                        TrayPopupHit::OutsideCard => {
                            tray_popup.hide();
                            popup_pixmap = None;
                            popup_hovered = None;
                            platform.trim_idle_memory();
                        }
                        TrayPopupHit::InsideCard => {}
                        TrayPopupHit::Action(action) => match action {
                            TrayPopupAction::OpenStudio => {
                                tray_popup.hide();
                                popup_pixmap = None;
                                popup_hovered = None;
                                spawn_studio_subprocess();
                                platform.trim_idle_memory();
                            }
                            TrayPopupAction::TriggerWheel => {
                                tray_popup.hide();
                                popup_pixmap = None;
                                popup_hovered = None;
                                // Open near cursor on the ACTIVE monitor (clamped safely!) instead of jumping to Monitor 1 center!
                                let cursor = platform.cursor_position();
                                let mon = platform.monitor_at_point(cursor);
                                let now_ms = start_time.elapsed().as_millis() as u64;
                                let out = fsm.handle(
                                    GestureEvent::TriggerPressed {
                                        cursor,
                                        monitor: mon,
                                        now_ms,
                                        force_toggle: true,
                                    },
                                    &cfg,
                                );
                                apply_fsm_commands(
                                    out,
                                    &cfg,
                                    &platform,
                                    &sfx,
                                    wheel_overlay.as_mut(),
                                    &mut wheel_pixmap,
                                );
                            }
                            TrayPopupAction::ToggleMode => {
                                cfg.general.mode = match cfg.general.mode {
                                    TriggerMode::Hold => TriggerMode::Toggle,
                                    TriggerMode::Toggle => TriggerMode::Hold,
                                };
                                let _ = cfg.save_to_path(&config_path);
                                sfx.play(
                                    SfxCue::SectorTick { index: 1 },
                                    cfg.general.sfx_enabled,
                                    cfg.general.sfx_volume,
                                );
                                if let Some(pm) = popup_pixmap.as_mut() {
                                    render_tray_popup_into(
                                        pm,
                                        &cfg,
                                        TrayPopupState {
                                            paused: hooks_paused,
                                            hovered: popup_hovered,
                                        },
                                        popup_scale,
                                    );
                                    tray_popup.update_pixmap(popup_pos.0, popup_pos.1, pm);
                                }
                            }
                            TrayPopupAction::TogglePause => {
                                hooks_paused = !hooks_paused;
                                platform.update_hook_config(build_hook_config(
                                    &cfg,
                                    hooks_paused || hooks_suspended_until.is_some(),
                                ));
                                if let Some(pm) = popup_pixmap.as_mut() {
                                    render_tray_popup_into(
                                        pm,
                                        &cfg,
                                        TrayPopupState {
                                            paused: hooks_paused,
                                            hovered: popup_hovered,
                                        },
                                        popup_scale,
                                    );
                                    tray_popup.update_pixmap(popup_pos.0, popup_pos.1, pm);
                                }
                            }
                            TrayPopupAction::SelectTheme(theme_id) => {
                                cfg.general.theme = theme_id;
                                let _ = cfg.save_to_path(&config_path);
                                clear_wheel_cache();
                                sfx.play(
                                    SfxCue::SectorTick { index: 2 },
                                    cfg.general.sfx_enabled,
                                    cfg.general.sfx_volume,
                                );
                                if let Some(pm) = popup_pixmap.as_mut() {
                                    render_tray_popup_into(
                                        pm,
                                        &cfg,
                                        TrayPopupState {
                                            paused: hooks_paused,
                                            hovered: popup_hovered,
                                        },
                                        popup_scale,
                                    );
                                    tray_popup.update_pixmap(popup_pos.0, popup_pos.1, pm);
                                }
                            }
                            TrayPopupAction::Quit => {
                                tray_popup.hide();
                                wheel_overlay.hide();
                                return Ok(());
                            }
                        },
                    }
                }
                PopupWindowEvent::Dismissed => {
                    tray_popup.hide();
                    popup_pixmap = None;
                    popup_hovered = None;
                    platform.trim_idle_memory();
                }
            }
        }

        #[cfg(not(target_os = "windows"))]
        while let Some(ev) = pending_menu.take().or_else(|| menu_rx.try_recv().ok()) {
            if ev.id == item_studio.id() {
                spawn_studio_subprocess();
            } else if ev.id == item_trigger.id() {
                let cursor = platform.cursor_position();
                let monitor = platform.monitor_at_point(cursor);
                let now_ms = start_time.elapsed().as_millis() as u64;
                let out = fsm.handle(
                    GestureEvent::TriggerPressed {
                        cursor,
                        monitor,
                        now_ms,
                        force_toggle: true,
                    },
                    &cfg,
                );
                apply_fsm_commands(
                    out,
                    &cfg,
                    &platform,
                    &sfx,
                    wheel_overlay.as_mut(),
                    &mut wheel_pixmap,
                );
            } else if ev.id == item_toggle_mode.id() {
                cfg.general.mode = match cfg.general.mode {
                    TriggerMode::Hold => TriggerMode::Toggle,
                    TriggerMode::Toggle => TriggerMode::Hold,
                };
                item_toggle_mode.set_checked(cfg.general.mode == TriggerMode::Toggle);
                let _ = cfg.save_to_path(&config_path);
                sfx.play(
                    SfxCue::SectorTick { index: 1 },
                    cfg.general.sfx_enabled,
                    cfg.general.sfx_volume,
                );
            } else if ev.id == item_reload.id() {
                reload_config(&config_path, &mut cfg, effective_paused, &platform);
                item_toggle_mode.set_checked(cfg.general.mode == TriggerMode::Toggle);
                for (tid, item) in &theme_items {
                    item.set_checked(cfg.general.theme == *tid);
                }
            } else if ev.id == item_pause.id() {
                hooks_paused = !hooks_paused;
                item_pause.set_checked(hooks_paused);
                platform.update_hook_config(build_hook_config(
                    &cfg,
                    hooks_paused || hooks_suspended_until.is_some(),
                ));
            } else if ev.id == item_quit.id() {
                wheel_overlay.hide();
                return Ok(());
            } else if let Some((chosen_theme, _)) =
                theme_items.iter().find(|(_, item)| ev.id == item.id())
            {
                let chosen_theme = *chosen_theme;
                cfg.general.theme = chosen_theme;
                let _ = cfg.save_to_path(&config_path);
                clear_wheel_cache();
                for (tid, item) in &theme_items {
                    item.set_checked(*tid == chosen_theme);
                }
                sfx.play(
                    SfxCue::SectorTick { index: 2 },
                    cfg.general.sfx_enabled,
                    cfg.general.sfx_volume,
                );
            }
        }

        // 2. Debounced config hot-reload (45ms settle window)
        while cfg_rx.try_recv().is_ok() {
            pending_reload_at = Some(Instant::now() + Duration::from_millis(45));
        }
        if let Some(deadline) = pending_reload_at
            && Instant::now() >= deadline
        {
            pending_reload_at = None;
            reload_config(&config_path, &mut cfg, effective_paused, &platform);
            #[cfg(not(target_os = "windows"))]
            {
                item_toggle_mode.set_checked(cfg.general.mode == TriggerMode::Toggle);
                for (tid, item) in &theme_items {
                    item.set_checked(cfg.general.theme == *tid);
                }
            }
        }

        // 3. Drain IPC commands
        let now_ms = start_time.elapsed().as_millis() as u64;
        while let Some(cmd) = pending_ipc.take().or_else(|| ipc_rx.try_recv().ok()) {
            match cmd {
                IpcCommand::TriggerWheel => {
                    if tray_popup.is_visible() {
                        tray_popup.hide();
                        popup_pixmap = None;
                        popup_hovered = None;
                    }
                    let cursor = platform.cursor_position();
                    let monitor = platform.monitor_at_point(cursor);
                    let out = fsm.handle(
                        GestureEvent::TriggerPressed {
                            cursor,
                            monitor,
                            now_ms,
                            force_toggle: true,
                        },
                        &cfg,
                    );
                    apply_fsm_commands(
                        out,
                        &cfg,
                        &platform,
                        &sfx,
                        wheel_overlay.as_mut(),
                        &mut wheel_pixmap,
                    );
                }
                IpcCommand::ReloadConfig => {
                    reload_config(&config_path, &mut cfg, effective_paused, &platform);
                    #[cfg(not(target_os = "windows"))]
                    {
                        item_toggle_mode.set_checked(cfg.general.mode == TriggerMode::Toggle);
                        for (tid, item) in &theme_items {
                            item.set_checked(cfg.general.theme == *tid);
                        }
                    }
                }
                IpcCommand::OpenStudio => spawn_studio_subprocess(),
                IpcCommand::SuspendHooks(suspend) => {
                    hooks_suspended_until = if suspend {
                        Some(Instant::now() + Duration::from_secs(20))
                    } else {
                        None
                    };
                    platform.update_hook_config(build_hook_config(
                        &cfg,
                        hooks_paused || hooks_suspended_until.is_some(),
                    ));
                }
                IpcCommand::Quit => {
                    wheel_overlay.hide();
                    return Ok(());
                }
            }
        }

        // 4. Drain global platform input events (coalesce PointerMoved bursts per frame)
        let mut latest_pointer_move: Option<Point2D> = None;
        while let Some(ev) = pending_input.take().or_else(|| input_rx.try_recv().ok()) {
            if let PlatformInputEvent::PointerMoved { cursor } = ev {
                latest_pointer_move = Some(cursor);
                continue;
            }
            if let Some(cursor) = latest_pointer_move.take() {
                let now_ms = start_time.elapsed().as_millis() as u64;
                let cmds = fsm.handle(GestureEvent::PointerMoved { cursor, now_ms }, &cfg);
                apply_fsm_commands(
                    cmds,
                    &cfg,
                    &platform,
                    &sfx,
                    wheel_overlay.as_mut(),
                    &mut wheel_pixmap,
                );
            }

            let now_ms = start_time.elapsed().as_millis() as u64;
            let gesture_ev = match ev {
                PlatformInputEvent::WheelTriggerPressed { cursor, monitor } => {
                    if tray_popup.is_visible() {
                        tray_popup.hide();
                        popup_pixmap = None;
                        popup_hovered = None;
                    }
                    Some(GestureEvent::TriggerPressed {
                        cursor,
                        monitor,
                        now_ms,
                        force_toggle: false,
                    })
                }
                PlatformInputEvent::WheelTriggerReleased { cursor } => {
                    Some(GestureEvent::TriggerReleased { cursor, now_ms })
                }
                PlatformInputEvent::PointerMoved { .. } => None,
                PlatformInputEvent::LeftClicked { cursor } => {
                    Some(GestureEvent::LeftClicked { cursor, now_ms })
                }
                PlatformInputEvent::RightClicked { cursor } => {
                    Some(GestureEvent::RightClicked { cursor, now_ms })
                }
                PlatformInputEvent::CancelPressed => Some(GestureEvent::Cancel { now_ms }),
            };

            if let Some(gev) = gesture_ev {
                let cmds = fsm.handle(gev, &cfg);
                apply_fsm_commands(
                    cmds,
                    &cfg,
                    &platform,
                    &sfx,
                    wheel_overlay.as_mut(),
                    &mut wheel_pixmap,
                );
            }
        }
        if let Some(cursor) = latest_pointer_move {
            let now_ms = start_time.elapsed().as_millis() as u64;
            let cmds = fsm.handle(GestureEvent::PointerMoved { cursor, now_ms }, &cfg);
            apply_fsm_commands(
                cmds,
                &cfg,
                &platform,
                &sfx,
                wheel_overlay.as_mut(),
                &mut wheel_pixmap,
            );
        }

        // Sync lock-free OS hook flags using `is_capturing_input()` (NEVER swallows clicks during ClosingTrail!)
        platform.set_wheel_state(fsm.is_capturing_input(), fsm.is_toggle_mode_open());

        // 5. Tick & render only while active AND dirty
        if fsm.is_active() {
            let now = Instant::now();
            let dt = now.duration_since(last_tick).as_secs_f32().clamp(0.001, 0.05);
            last_tick = now;
            let now_ms = start_time.elapsed().as_millis() as u64;

            let cmds = fsm.handle(GestureEvent::Tick { dt_sec: dt, now_ms }, &cfg);
            apply_fsm_commands(
                cmds,
                &cfg,
                &platform,
                &sfx,
                wheel_overlay.as_mut(),
                &mut wheel_pixmap,
            );

            if fsm.needs_redraw() {
                let frame_start = Instant::now();
                let scale = fsm.active_scale();
                let side = wheel_pixmap_dimensions_for_config(&cfg, scale);
                let needs_new = wheel_pixmap
                    .as_ref()
                    .map(|p| p.width() != side)
                    .unwrap_or(true);
                if needs_new {
                    wheel_pixmap = Pixmap::new(side, side);
                }
                if let Some(pm) = wheel_pixmap.as_mut() {
                    let state = fsm.render_state(&cfg);
                    render_wheel_into(pm, &state, &cfg, scale);
                    let half_px = fsm.active_half_extent() * scale;
                    let sx = (state.center_screen.x - half_px).round() as i32;
                    let sy = (state.center_screen.y - half_px).round() as i32;
                    wheel_overlay.show_pixmap(sx, sy, pm);
                }
                fsm.mark_rendered();
                let target = Duration::from_micros(8333);
                let spent = frame_start.elapsed();
                if let Some(rem) = target.checked_sub(spent) {
                    platform.sleep_high_res(rem);
                }
            } else {
                let active_wait = if fsm.is_visible() {
                    Duration::from_millis(24)
                } else {
                    Duration::from_millis(5)
                };
                select! {
                    recv(input_rx) -> ev => if let Ok(ev) = ev { pending_input = Some(ev); },
                    recv(ipc_rx) -> cmd => if let Ok(cmd) = cmd { pending_ipc = Some(cmd); },
                    default(active_wait) => {}
                }
            }
        } else {
            last_tick = Instant::now();
            if wheel_pixmap.is_some() {
                wheel_pixmap = None;
                platform.trim_idle_memory();
            }
            // Responsive 25ms Win32 message pump cadence while idle (~0.0% CPU, instant tray response!)
            let wait_ms = if tray_popup.is_visible() {
                8
            } else if cfg!(target_os = "windows") {
                25
            } else {
                40
            };
            #[cfg(target_os = "windows")]
            select! {
                recv(input_rx) -> ev => if let Ok(ev) = ev { pending_input = Some(ev); },
                recv(ipc_rx) -> cmd => if let Ok(cmd) = cmd { pending_ipc = Some(cmd); },
                recv(tray_rx) -> ev => if let Ok(ev) = ev { pending_tray = Some(ev); },
                recv(cfg_rx) -> ev => if ev.is_ok() {
                    pending_reload_at = Some(Instant::now() + Duration::from_millis(45));
                },
                default(Duration::from_millis(wait_ms)) => {}
            }
            #[cfg(not(target_os = "windows"))]
            select! {
                recv(input_rx) -> ev => if let Ok(ev) = ev { pending_input = Some(ev); },
                recv(ipc_rx) -> cmd => if let Ok(cmd) = cmd { pending_ipc = Some(cmd); },
                recv(tray_rx) -> ev => if let Ok(ev) = ev { pending_tray = Some(ev); },
                recv(menu_rx) -> ev => if let Ok(ev) = ev { pending_menu = Some(ev); },
                recv(cfg_rx) -> ev => if ev.is_ok() {
                    pending_reload_at = Some(Instant::now() + Duration::from_millis(45));
                },
                default(Duration::from_millis(wait_ms)) => {}
            }
        }
    }
}

fn apply_fsm_commands(
    cmds: Vec<GestureCommand>,
    cfg: &OrbitzConfig,
    platform: &PlatformRuntime,
    sfx: &SfxEngine,
    wheel_overlay: &mut dyn OverlaySurface,
    wheel_pixmap: &mut Option<Pixmap>,
) {
    for cmd in cmds {
        match cmd {
            GestureCommand::ShowWheel { .. } => {}
            GestureCommand::HideWheel => {
                wheel_overlay.hide();
                *wheel_pixmap = None;
                clear_wheel_cache();
                platform.trim_idle_memory();
            }
            GestureCommand::PlaySfx(cue) => {
                sfx.play(cue, cfg.general.sfx_enabled, cfg.general.sfx_volume);
            }
            GestureCommand::ExecuteAction(action) => {
                execute_action(action, platform);
            }
        }
    }
}

fn reload_config(
    path: &Path,
    cfg: &mut OrbitzConfig,
    paused: bool,
    platform: &PlatformRuntime,
) {
    match OrbitzConfig::load_from_path(path) {
        Ok(new_cfg) => {
            let autostart_changed = new_cfg.general.start_at_login != cfg.general.start_at_login;
            *cfg = new_cfg;
            clear_wheel_cache();
            platform.update_hook_config(build_hook_config(cfg, paused));
            if autostart_changed
                && let Err(err) = orbitz_platform::sync_start_at_login(cfg.general.start_at_login)
            {
                log::warn!("Could not sync start_at_login: {err}");
            }
            log::info!("Hot-reloaded orbitz.toml successfully");
        }
        Err(err) => {
            log::warn!("Ignored invalid orbitz.toml update: {err}");
        }
    }
}

fn run_render_benchmark() {
    let cfg = OrbitzConfig::default();
    let mut fsm = GestureFsm::new();
    let center = Point2D::new(500.0, 500.0);
    fsm.handle(
        GestureEvent::TriggerPressed {
            cursor: center,
            monitor: orbitz_core::MonitorRect::default(),
            now_ms: 0,
            force_toggle: true,
        },
        &cfg,
    );
    fsm.handle(
        GestureEvent::PointerMoved {
            cursor: Point2D::new(582.0, 455.0),
            now_ms: 40,
        },
        &cfg,
    );
    for t in 0..90 {
        fsm.handle(
            GestureEvent::Tick {
                dt_sec: 1.0 / 120.0,
                now_ms: 45 + t * 8,
            },
            &cfg,
        );
    }
    let settled_state = fsm.render_state(&cfg);
    let mut bloom_state = settled_state;
    bloom_state.bloom_progress = 0.72;

    for scale in [1.0_f32, 1.5, 2.0] {
        let side = wheel_pixmap_dimensions_for_config(&cfg, scale);
        let mut pm = Pixmap::new(side, side).expect("valid bench pixmap");

        render_wheel_into(&mut pm, &settled_state, &cfg, scale);
        let iters = 150u32;
        let start = Instant::now();
        for _ in 0..iters {
            render_wheel_into(&mut pm, &settled_state, &cfg, scale);
        }
        let avg_ms = start.elapsed().as_secs_f64() * 1000.0 / iters as f64;
        let max_fps = 1000.0 / avg_ms;

        let start2 = Instant::now();
        for _ in 0..40 {
            render_wheel_into(&mut pm, &bloom_state, &cfg, scale);
        }
        let bloom_ms = start2.elapsed().as_secs_f64() * 1000.0 / 40.0;
        let bloom_fps = 1000.0 / bloom_ms;

        eprintln!(
            "Wheel {scale:.1}x ({side}x{side}): hover={avg_ms:.2}ms ({max_fps:.0} FPS) | bloom={bloom_ms:.2}ms ({bloom_fps:.0} FPS)"
        );
    }
}

/// Renders high-DPI PNG previews of all 7 signature themes, all 4 Studio tabs, min/max layouts & Tray Popup.
fn export_visual_previews(out_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let mut cfg = OrbitzConfig::default();

    for theme_id in ThemeId::ALL {
        cfg.general.theme = theme_id;
        let mut fsm = GestureFsm::new();
        let center = Point2D::new(500.0, 500.0);
        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: center,
                monitor: orbitz_core::MonitorRect::default(),
                now_ms: 0,
                force_toggle: false,
            },
            &cfg,
        );
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(582.0, 455.0),
                now_ms: 60,
            },
            &cfg,
        );
        for t in 0..35 {
            fsm.handle(
                GestureEvent::Tick {
                    dt_sec: 1.0 / 120.0,
                    now_ms: 65 + t * 8,
                },
                &cfg,
            );
        }
        let state = fsm.render_state(&cfg);
        let pm = render_wheel(&state, &cfg, 2.0);
        let fname = format!("wheel_{:?}.png", theme_id).to_ascii_lowercase();
        pm.save_png(out_dir.join(fname))
            .map_err(|e| e.to_string())?;
    }

    cfg.general.theme = ThemeId::Astral01;
    orbitz_studio::export_studio_preview(
        &cfg,
        orbitz_studio::StudioTab::WheelSlots,
        &out_dir.join("studio_tab1_apps.png"),
    )?;
    orbitz_studio::export_studio_preview(
        &cfg,
        orbitz_studio::StudioTab::ThemesLook,
        &out_dir.join("studio_tab2_shortcut.png"),
    )?;
    orbitz_studio::export_studio_preview(
        &cfg,
        orbitz_studio::StudioTab::Triggers,
        &out_dir.join("studio_tab3_triggers.png"),
    )?;
    orbitz_studio::export_studio_preview(
        &cfg,
        orbitz_studio::StudioTab::Preferences,
        &out_dir.join("studio_tab4_prefs.png"),
    )?;
    orbitz_studio::export_studio_preview_sized(
        &cfg,
        orbitz_studio::StudioTab::WheelSlots,
        1920.0,
        1040.0,
        1.0,
        &out_dir.join("studio_maximized.png"),
    )?;
    let popup_pm = render_tray_popup(
        &cfg,
        TrayPopupState {
            paused: false,
            hovered: Some(TrayPopupAction::OpenStudio),
        },
        2.0,
    );
    popup_pm
        .save_png(out_dir.join("tray_popup.png"))
        .map_err(|e| e.to_string())?;
    Ok(())
}
