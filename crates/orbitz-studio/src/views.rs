use super::*;

impl StudioApp {
    pub(super) fn draw_topbar(&mut self, pm: &mut Pixmap, l: ResponsiveLayout, accent: ColorRgba, s: f32) {
        fill_rect(pm, 0.0, 0.0, l.w * s, TOPBAR_H * s, BG_SIDEBAR);
        // Signature 2px anodized accent signal bar along top edge of chassis
        fill_rect(pm, 0.0, 0.0, l.w * s, 2.0 * s, accent.with_alpha(0.32));
        fill_rect(pm, 0.0, 0.0, 146.0 * s, 2.0 * s, accent);
        fill_rect(
            pm,
            0.0,
            (TOPBAR_H - 1.0) * s,
            l.w * s,
            1.0 * s,
            BORDER_SUBTLE,
        );

        // Left: Brand module (Logo + ORBITZ + mono STUDIO badge)
        let logo_px = (28.0 * s).round().max(16.0) as u32;
        if self
            .logo_pm
            .as_ref()
            .map(|p| p.width() != logo_px)
            .unwrap_or(true)
        {
            self.logo_pm = Some(render_app_logo_pixmap(logo_px));
        }
        if let Some(logo) = self.logo_pm.as_ref() {
            blit_pixmap_over(
                pm,
                logo,
                (16.0 * s).round() as i32,
                ((TOPBAR_H - 26.0) * 0.5 * s).round() as i32,
            );
        }
        draw_text_styled(
            pm,
            "ORBITZ",
            52.0 * s,
            23.0 * s,
            13.2 * s,
            TEXT_PRIMARY,
            TextAlign::Left,
            FontFace::Display,
            0.9 * s,
        );
        draw_text_styled(
            pm,
            "STUDIO // 0.2",
            52.0 * s,
            38.0 * s,
            8.4 * s,
            TEXT_MUTED,
            TextAlign::Left,
            FontFace::Mono,
            0.45 * s,
        );

        // Right: Undo + Live Sync Status / Save Button
        let save_w = 108.0;
        let undo_w = 64.0;
        let right_pad = 16.0;
        let save_x = l.w - right_pad - save_w;
        let undo_x = save_x - 8.0 - undo_w;
        let btn_y = (TOPBAR_H - 30.0) * 0.5 + 1.0;

        self.push_button(
            pm,
            undo_x,
            btn_y,
            undo_w,
            30.0,
            "Undo",
            HitAction::Undo,
            BG_CARD,
            if self.undo_stack.is_empty() {
                TEXT_MUTED
            } else {
                TEXT_SECONDARY
            },
            BORDER_SUBTLE,
            s,
        );

        let save_rect = HitRect {
            x: save_x,
            y: btn_y,
            w: save_w,
            h: 30.0,
            action: HitAction::SaveConfig,
            is_text: false,
        };
        let save_hov = save_rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        self.hits.push(save_rect);
        let save_lbl = if self.unsaved {
            "Save Now"
        } else if self.cfg.general.auto_save {
            "Auto-Saved"
        } else {
            "Synced"
        };
        draw_machined_box(
            pm,
            save_x * s,
            btn_y * s,
            save_w * s,
            30.0 * s,
            5.0 * s,
            if self.unsaved {
                accent
            } else if save_hov {
                BG_CARD_HOVER
            } else {
                BG_INPUT
            },
            if self.unsaved {
                accent
            } else if save_hov {
                BORDER_HOVER
            } else {
                BORDER_SUBTLE
            },
            1.0 * s,
            !self.unsaved,
            s,
        );
        draw_dot(
            pm,
            (save_x + 13.0) * s,
            (btn_y + 15.0) * s,
            3.0 * s,
            if self.unsaved {
                ColorRgba::rgb(0x09, 0x0A, 0x0C)
            } else {
                SUCCESS_COL
            },
        );
        draw_text_styled(
            pm,
            save_lbl,
            (save_x + 24.0) * s,
            (btn_y + 15.0) * s,
            10.4 * s,
            if self.unsaved {
                ColorRgba::rgb(0x09, 0x0A, 0x0C)
            } else {
                TEXT_PRIMARY
            },
            TextAlign::Left,
            FontFace::UiBold,
            0.12 * s,
        );

        // Center: Unified Recessed Hardware Mode Selector Rail
        let tabs_left_bound = 156.0;
        let tabs_right_bound = undo_x - 16.0;
        let avail_w = (tabs_right_bound - tabs_left_bound).max(360.0);
        let tray_pad = 3.0;
        let tab_gap = 3.0;
        let tab_w = ((avail_w - tray_pad * 2.0 - tab_gap * 3.0) / 4.0).clamp(88.0, 144.0);
        let tray_w = tab_w * 4.0 + tab_gap * 3.0 + tray_pad * 2.0;
        let tray_h = 36.0;
        let tray_x = tabs_left_bound + ((avail_w - tray_w) * 0.5).max(0.0);
        let tray_y = (TOPBAR_H - tray_h) * 0.5 + 1.0;

        // Single recessed housing tray (NO 4 detached floating pill borders!)
        draw_rounded_box(
            pm,
            tray_x * s,
            tray_y * s,
            tray_w * s,
            tray_h * s,
            6.5 * s,
            BG_INPUT,
            BORDER_SUBTLE,
            1.0 * s,
        );

        let tab_h = tray_h - tray_pad * 2.0;
        let tab_y = tray_y + tray_pad;
        let start_x = tray_x + tray_pad;

        for (i, &(tab, label, icon_name)) in StudioTab::ALL.iter().enumerate() {
            let tx = start_x + i as f32 * (tab_w + tab_gap);
            let rect = HitRect {
                x: tx,
                y: tab_y,
                w: tab_w,
                h: tab_h,
                action: HitAction::SwitchTab(tab),
                is_text: false,
            };
            let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
            let active = self.tab == tab;
            self.hits.push(rect);

            if active {
                draw_machined_box(
                    pm,
                    rect.x * s,
                    rect.y * s,
                    rect.w * s,
                    rect.h * s,
                    4.8 * s,
                    BG_CARD_HOVER,
                    BORDER_HOVER,
                    1.0 * s,
                    true,
                    s,
                );
                // Crisp hardware LED bar at bottom of active keycap
                fill_rect(
                    pm,
                    (rect.x + rect.w * 0.32) * s,
                    (rect.y + rect.h - 2.2) * s,
                    (rect.w * 0.36) * s,
                    2.0 * s,
                    accent,
                );
            } else if hovered {
                draw_rounded_box(
                    pm,
                    rect.x * s,
                    rect.y * s,
                    rect.w * s,
                    rect.h * s,
                    4.8 * s,
                    BG_CARD.with_alpha(0.65),
                    ColorRgba::new(0, 0, 0, 0),
                    0.0,
                );
            }

            let short_lbl = if tab_w < 116.0 {
                match tab {
                    StudioTab::WheelSlots => "Slots",
                    StudioTab::ThemesLook => "Themes",
                    StudioTab::Triggers => "Triggers",
                    StudioTab::Preferences => "Prefs",
                }
            } else {
                label
            };
            let text_w = measure_text_styled(
                short_lbl,
                11.0 * s,
                if active {
                    FontFace::UiBold
                } else {
                    FontFace::UiRegular
                },
                0.08 * s,
            ) / s;
            let icon_w = 13.5;
            let gap_ic = 6.0;
            let group_w = icon_w + gap_ic + text_w;
            let gx = rect.x + (rect.w - group_w) * 0.5;

            draw_icon(
                pm,
                icon_name,
                (gx + icon_w * 0.5) * s,
                (rect.y + rect.h * 0.5) * s,
                13.0 * s,
                if active { accent } else { TEXT_MUTED },
            );
            draw_text_styled(
                pm,
                short_lbl,
                (gx + icon_w + gap_ic) * s,
                (rect.y + rect.h * 0.5) * s,
                11.0 * s,
                if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
                TextAlign::Left,
                if active {
                    FontFace::UiBold
                } else {
                    FontFace::UiRegular
                },
                0.08 * s,
            );
        }
    }

    /// Tab 1: Spatial Wheel Slots Editor (with Sub-Menu support, Args, Media, Snippet, System, 24 Icons!)
    pub(super) fn draw_tab_wheel_slots(
        &mut self,
        pm: &mut Pixmap,
        l: ResponsiveLayout,
        accent: ColorRgba,
        s: f32,
    ) -> f32 {
        let x0 = l.insp_x + l.insp_pad;
        let cw = l.content_w;
        let mut y = l.body_y + 20.0 - self.scroll_y;

        // Breadcrumb if inside a Sub-Menu
        if let Some(parent_idx) = self.editing_submenu {
            let parent_lbl = self
                .cfg
                .slices
                .get(parent_idx)
                .map(|sl| sl.label.clone())
                .unwrap_or_else(|| "Sub-Menu".to_string());
            self.push_button(
                pm,
                x0,
                y - 4.0,
                96.0,
                26.0,
                "← Root Wheel",
                HitAction::ExitSubMenu,
                BG_CARD_HOVER,
                TEXT_PRIMARY,
                BORDER_HOVER,
                s,
            );
            draw_text_styled(
                pm,
                &format!("Sub-Menu: {parent_lbl}"),
                (x0 + 108.0) * s,
                (y + 9.0) * s,
                12.0 * s,
                accent,
                TextAlign::Left,
                FontFace::UiBold,
                0.1 * s,
            );
            y += 34.0;
        }

        let slice_count = self.active_slices().len();
        if self.selected_slice >= slice_count && slice_count > 0 {
            self.selected_slice = 0;
        }

        // Section Header + Grouped Toolbar (+ Add, Dup, Rotate CCW, Rotate CW, Del)
        let r = x0 + cw;
        draw_section_header(
            pm,
            x0,
            y + 9.0,
            r - 232.0,
            "01",
            &format!("SLOTS ({slice_count}/8)"),
            accent,
            s,
        );
        let ty = y - 3.0;
        self.push_ghost_btn(pm, r - 44.0, ty, 44.0, 24.0, "Del", HitAction::DeleteSlice, s);
        self.push_icon_btn(pm, r - 76.0, ty, 28.0, 24.0, "rotate-cw", HitAction::RotateRight, s);
        self.push_icon_btn(pm, r - 108.0, ty, 28.0, 24.0, "rotate-ccw", HitAction::RotateLeft, s);
        self.push_ghost_btn(pm, r - 154.0, ty, 42.0, 24.0, "Dup", HitAction::DuplicateSlice, s);
        self.push_button(
            pm,
            r - 216.0,
            ty,
            58.0,
            24.0,
            "+ Add",
            HitAction::AddSlice,
            BG_CARD_HOVER,
            TEXT_PRIMARY,
            BORDER_HOVER,
            s,
        );

        y += 28.0;

        // Clockwise Slot Matrix inside ONE clean recessed chassis rack (NO 8 detached SaaS boxes!)
        let cols = 4usize;
        let rows_used = slice_count.clamp(1, 8).div_ceil(cols);
        let rack_pad = 4.0;
        let cell_gap = 4.0;
        let chip_w = (cw - rack_pad * 2.0 - cell_gap * (cols as f32 - 1.0)) / cols as f32;
        let chip_h = 34.0;
        let rack_h = rack_pad * 2.0 + rows_used as f32 * chip_h + (rows_used.saturating_sub(1)) as f32 * cell_gap;
        draw_rounded_box(
            pm,
            x0 * s,
            y * s,
            cw * s,
            rack_h * s,
            6.0 * s,
            BG_INPUT,
            BORDER_SUBTLE,
            1.0 * s,
        );

        for i in 0..slice_count.min(8) {
            let col = i % cols;
            let row = i / cols;
            let sx = x0 + rack_pad + col as f32 * (chip_w + cell_gap);
            let sy = y + rack_pad + row as f32 * (chip_h + cell_gap);
            let rect = HitRect {
                x: sx,
                y: sy,
                w: chip_w,
                h: chip_h,
                action: HitAction::SelectSlice(i),
                is_text: false,
            };
            let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
            let selected = self.selected_slice == i;
            self.hits.push(rect);

            let sl = self.active_slices()[i].clone();
            if selected {
                draw_machined_box(
                    pm,
                    sx * s,
                    sy * s,
                    chip_w * s,
                    chip_h * s,
                    4.5 * s,
                    BG_CARD_HOVER,
                    BORDER_HOVER,
                    1.0 * s,
                    true,
                    s,
                );
                // Signature 3px glowing left indicator rail
                fill_rect(
                    pm,
                    (sx + 1.0) * s,
                    (sy + 6.0) * s,
                    2.6 * s,
                    (chip_h - 12.0) * s,
                    accent,
                );
            } else if hovered {
                draw_rounded_box(
                    pm,
                    sx * s,
                    sy * s,
                    chip_w * s,
                    chip_h * s,
                    4.5 * s,
                    BG_CARD,
                    BORDER_SUBTLE,
                    1.0 * s,
                );
            } else {
                draw_rounded_box(
                    pm,
                    sx * s,
                    sy * s,
                    chip_w * s,
                    chip_h * s,
                    4.5 * s,
                    ColorRgba::rgb(0x12, 0x14, 0x18),
                    ColorRgba::new(0, 0, 0, 0),
                    0.0,
                );
            }

            let dir_lbl = compass_dir_label(i, slice_count);
            draw_icon(
                pm,
                &sl.icon,
                (sx + 13.0) * s,
                (sy + chip_h * 0.5) * s,
                12.0 * s,
                if selected { accent } else { TEXT_MUTED },
            );
            let fitted_lbl = fit_text_to_width(
                &sl.label,
                (chip_w - 48.0).max(18.0) * s,
                10.0 * s,
                if selected { FontFace::UiBold } else { FontFace::UiRegular },
                0.04 * s,
            );
            draw_text_styled(
                pm,
                &fitted_lbl,
                (sx + 23.0) * s,
                (sy + chip_h * 0.5) * s,
                10.0 * s,
                if selected { TEXT_PRIMARY } else { TEXT_SECONDARY },
                TextAlign::Left,
                if selected { FontFace::UiBold } else { FontFace::UiRegular },
                0.04 * s,
            );
            draw_text_styled(
                pm,
                dir_lbl,
                (sx + chip_w - 6.0) * s,
                (sy + chip_h * 0.5) * s,
                7.6 * s,
                if selected { accent.with_alpha(0.9) } else { TEXT_MUTED.with_alpha(0.75) },
                TextAlign::Right,
                FontFace::Mono,
                0.05 * s,
            );
        }

        y += rack_h + 18.0;

        // Selected Slot Editor
        let dir_cur = compass_dir_label(self.selected_slice, slice_count);
        draw_section_header(
            pm,
            x0,
            y,
            x0 + cw,
            "02",
            &format!("SLOT {:02} ({dir_cur}) ACTION", self.selected_slice + 1),
            accent,
            s,
        );
        y += 14.0;

        // 8 Action Types inside ONE unified recessed 4x2 segmented matrix (ZERO detached box clutter!)
        let cur_kind = self.current_slice_kind();
        let all_kinds = [
            (SliceActionKind::App, "App"),
            (SliceActionKind::Url, "Website"),
            (SliceActionKind::Folder, "Folder"),
            (SliceActionKind::Hotkey, "Shortcut"),
            (SliceActionKind::Media, "Media"),
            (SliceActionKind::Snippet, "Snippet"),
            (SliceActionKind::System, "System"),
            (SliceActionKind::SubMenu, "Sub-Menu"),
        ];
        let seg_pad = 3.0;
        let seg_gap = 3.0;
        let kw = (cw - seg_pad * 2.0 - seg_gap * 3.0) / 4.0;
        let kh = 27.0;
        let seg_h = seg_pad * 2.0 + kh * 2.0 + seg_gap;
        draw_rounded_box(
            pm,
            x0 * s,
            y * s,
            cw * s,
            seg_h * s,
            5.5 * s,
            BG_INPUT,
            BORDER_SUBTLE,
            1.0 * s,
        );
        // Subtle machined interior hairlines separating the 4x2 action cells
        let grid_line = ColorRgba::new(0xFF, 0xFF, 0xFF, 13);
        fill_rect(
            pm,
            (x0 + 6.0) * s,
            (y + seg_pad + kh + seg_gap * 0.5) * s,
            (cw - 12.0) * s,
            1.0 * s,
            grid_line,
        );
        for c_div in 1..4 {
            let dx = x0 + seg_pad + c_div as f32 * (kw + seg_gap) - seg_gap * 0.5;
            fill_rect(
                pm,
                dx * s,
                (y + 6.0) * s,
                1.0 * s,
                (seg_h - 12.0) * s,
                grid_line,
            );
        }
        for (i, (k, lbl)) in all_kinds.iter().enumerate() {
            let col = i % 4;
            let row = i / 4;
            let kx = x0 + seg_pad + col as f32 * (kw + seg_gap);
            let ky = y + seg_pad + row as f32 * (kh + seg_gap);
            let disabled = *k == SliceActionKind::SubMenu && self.editing_submenu.is_some();
            let active = cur_kind == *k;
            if !disabled {
                let rect = HitRect {
                    x: kx,
                    y: ky,
                    w: kw,
                    h: kh,
                    action: HitAction::SetSliceKind(*k),
                    is_text: false,
                };
                let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
                self.hits.push(rect);
                if active {
                    draw_machined_box(
                        pm,
                        kx * s,
                        ky * s,
                        kw * s,
                        kh * s,
                        4.0 * s,
                        BG_CARD_HOVER,
                        accent,
                        1.2 * s,
                        true,
                        s,
                    );
                } else if hovered {
                    draw_rounded_box(
                        pm,
                        kx * s,
                        ky * s,
                        kw * s,
                        kh * s,
                        4.0 * s,
                        BG_CARD,
                        ColorRgba::new(0, 0, 0, 0),
                        0.0,
                    );
                }
            }
            draw_text_styled(
                pm,
                lbl,
                (kx + kw * 0.5) * s,
                (ky + kh * 0.5) * s,
                10.4 * s,
                if disabled {
                    TEXT_MUTED.with_alpha(0.38)
                } else if active {
                    TEXT_PRIMARY
                } else {
                    TEXT_SECONDARY
                },
                TextAlign::Center,
                if active { FontFace::UiBold } else { FontFace::UiRegular },
                0.08 * s,
            );
        }

        y += seg_h + 10.0;

        let cur_slice = self.active_slices().get(self.selected_slice).cloned();
        let cur_label = cur_slice.as_ref().map(|sl| sl.label.clone()).unwrap_or_default();
        let cur_icon = cur_slice.as_ref().map(|sl| sl.icon.clone()).unwrap_or_default();

        // Label Input (case-preserving!)
        self.push_text_input(
            pm,
            x0,
            y,
            cw,
            34.0,
            "Label",
            &cur_label,
            "Slot name...",
            TextFieldId::SliceLabel,
            accent,
            s,
        );
        y += 42.0;

        // Action-Specific Controls
        match cur_kind {
            SliceActionKind::App => {
                let target = cur_slice
                    .as_ref()
                    .map(|sl| sl.action.target_display())
                    .unwrap_or_default();
                let args = cur_slice
                    .as_ref()
                    .map(|sl| sl.action.args_display())
                    .unwrap_or_default();
                let btn_w = 86.0;
                self.push_text_input(
                    pm,
                    x0,
                    y,
                    cw - btn_w - 8.0,
                    34.0,
                    "App",
                    &target,
                    "e.g. code, notepad.exe...",
                    TextFieldId::SliceTarget,
                    accent,
                    s,
                );
                self.push_button(
                    pm,
                    x0 + cw - btn_w,
                    y,
                    btn_w,
                    34.0,
                    "Browse",
                    HitAction::BrowseTarget,
                    BG_CARD_HOVER,
                    TEXT_PRIMARY,
                    BORDER_HOVER,
                    s,
                );
                y += 42.0;
                self.push_text_input(
                    pm,
                    x0,
                    y,
                    cw,
                    34.0,
                    "Args",
                    &args,
                    "Optional CLI flags (e.g. --incognito)",
                    TextFieldId::SliceArgs,
                    accent,
                    s,
                );
                y += 42.0;
            }
            SliceActionKind::Url => {
                let target = cur_slice
                    .as_ref()
                    .map(|sl| sl.action.target_display())
                    .unwrap_or_default();
                let btn_w = 90.0;
                self.push_text_input(
                    pm,
                    x0,
                    y,
                    cw - btn_w - 8.0,
                    34.0,
                    "URL",
                    &target,
                    "https://youtube.com or ms-settings:",
                    TextFieldId::SliceTarget,
                    accent,
                    s,
                );
                self.push_button(
                    pm,
                    x0 + cw - btn_w,
                    y,
                    btn_w,
                    34.0,
                    "Paste URL",
                    HitAction::BrowseTarget,
                    BG_CARD_HOVER,
                    TEXT_PRIMARY,
                    BORDER_HOVER,
                    s,
                );
                y += 42.0;
            }
            SliceActionKind::Folder => {
                let target = cur_slice
                    .as_ref()
                    .map(|sl| sl.action.target_display())
                    .unwrap_or_default();
                let btn_w = 86.0;
                self.push_text_input(
                    pm,
                    x0,
                    y,
                    cw - btn_w - 8.0,
                    34.0,
                    "Path",
                    &target,
                    "e.g. ~\\Documents or %USERPROFILE%",
                    TextFieldId::SliceTarget,
                    accent,
                    s,
                );
                self.push_button(
                    pm,
                    x0 + cw - btn_w,
                    y,
                    btn_w,
                    34.0,
                    "Browse",
                    HitAction::BrowseTarget,
                    BG_CARD_HOVER,
                    TEXT_PRIMARY,
                    BORDER_HOVER,
                    s,
                );
                y += 42.0;
            }
            SliceActionKind::Hotkey => {
                let target = cur_slice
                    .as_ref()
                    .map(|sl| sl.action.target_display())
                    .unwrap_or_default();
                let btn_w = 104.0;
                let rec = self.recording == Some(RecordTarget::SliceHotkey);
                self.push_text_input(
                    pm,
                    x0,
                    y,
                    cw - btn_w - 8.0,
                    34.0,
                    "Keys",
                    &target,
                    "e.g. Win+Shift+S",
                    TextFieldId::SliceTarget,
                    accent,
                    s,
                );
                self.push_button(
                    pm,
                    x0 + cw - btn_w,
                    y,
                    btn_w,
                    34.0,
                    if rec { "Press Key..." } else { "Record Key" },
                    HitAction::BrowseTarget,
                    if rec {
                        ColorRgba::rgb(0xFF, 0xC4, 0x00)
                    } else {
                        BG_CARD_HOVER
                    },
                    if rec {
                        ColorRgba::rgb(0x0A, 0x0C, 0x10)
                    } else {
                        TEXT_PRIMARY
                    },
                    BORDER_HOVER,
                    s,
                );
                y += 42.0;
            }
            SliceActionKind::Media => {
                let active_cmd = match cur_slice.as_ref().map(|sl| &sl.action) {
                    Some(ActionConfig::Media { command }) => *command,
                    _ => MediaAction::PlayPause,
                };
                let gap = 6.0;
                let mw = (cw - gap * 2.0) / 3.0;
                for (i, &cmd) in MediaAction::ALL.iter().enumerate() {
                    let bx = x0 + (i % 3) as f32 * (mw + gap);
                    let by = y + (i / 3) as f32 * 34.0;
                    self.push_pill_option(
                        pm,
                        bx,
                        by,
                        mw,
                        28.0,
                        cmd.short_label(),
                        active_cmd == cmd,
                        HitAction::SetMediaAction(cmd),
                        accent,
                        s,
                    );
                }
                y += 72.0;
            }
            SliceActionKind::Snippet => {
                let (txt, restore) = match cur_slice.as_ref().map(|sl| &sl.action) {
                    Some(ActionConfig::Snippet {
                        text,
                        restore_clipboard,
                    }) => (text.clone(), *restore_clipboard),
                    _ => (String::new(), true),
                };
                self.push_text_input(
                    pm,
                    x0,
                    y,
                    cw,
                    34.0,
                    "Text",
                    &txt,
                    "Supports {{date}}, {{time}}, {{clipboard}}",
                    TextFieldId::SliceTarget,
                    accent,
                    s,
                );
                y += 42.0;
                self.push_toggle_switch(
                    pm,
                    x0,
                    y,
                    cw,
                    34.0,
                    "Restore original clipboard after auto-paste",
                    restore,
                    HitAction::ToggleSnippetRestore,
                    accent,
                    s,
                );
                y += 42.0;
            }
            SliceActionKind::System => {
                let active_cmd = match cur_slice.as_ref().map(|sl| &sl.action) {
                    Some(ActionConfig::System { command }) => *command,
                    _ => SystemAction::Screenshot,
                };
                let gap = 6.0;
                let sw = (cw - gap) / 2.0;
                for (i, &cmd) in SystemAction::ALL.iter().enumerate() {
                    let bx = x0 + (i % 2) as f32 * (sw + gap);
                    let by = y + (i / 2) as f32 * 34.0;
                    self.push_pill_option(
                        pm,
                        bx,
                        by,
                        sw,
                        28.0,
                        cmd.label(),
                        active_cmd == cmd,
                        HitAction::SetSystemAction(cmd),
                        accent,
                        s,
                    );
                }
                y += 140.0;
            }
            SliceActionKind::SubMenu => {
                let child_count = match cur_slice.as_ref().map(|sl| &sl.action) {
                    Some(ActionConfig::SubMenu { items }) => items.len(),
                    _ => 0,
                };
                self.push_button(
                    pm,
                    x0,
                    y,
                    cw,
                    36.0,
                    &format!("Open Sub-Menu Editor ({child_count} slots) →"),
                    HitAction::EnterSubMenu(self.selected_slice),
                    accent.with_alpha(0.18),
                    TEXT_PRIMARY,
                    accent,
                    s,
                );
                y += 46.0;
            }
        }

        // Section 3: 24 Built-in Vector Icons inside ONE unified recessed matrix tray (NO 24 noisy card borders!)
        y += 8.0;
        draw_section_header(pm, x0, y, x0 + cw, "03", "ICON GLYPH MATRIX", accent, s);
        y += 14.0;
        let tray_pad = 4.0;
        let icon_gap = 2.0;
        let iw = (cw - tray_pad * 2.0 - icon_gap * 7.0) / 8.0;
        let ih = 36.0;
        let matrix_h = tray_pad * 2.0 + 3.0 * ih + 2.0 * icon_gap;
        draw_rounded_box(
            pm,
            x0 * s,
            y * s,
            cw * s,
            matrix_h * s,
            6.0 * s,
            BG_INPUT,
            BORDER_SUBTLE,
            1.0 * s,
        );
        // Crisp etched interior hairlines for the 8x3 glyph matrix
        let glyph_grid = ColorRgba::new(0xFF, 0xFF, 0xFF, 11);
        for r_div in 1..3 {
            let gy = y + tray_pad + r_div as f32 * (ih + icon_gap) - icon_gap * 0.5;
            fill_rect(pm, (x0 + 6.0) * s, gy * s, (cw - 12.0) * s, 1.0 * s, glyph_grid);
        }
        for c_div in 1..8 {
            let gx = x0 + tray_pad + c_div as f32 * (iw + icon_gap) - icon_gap * 0.5;
            fill_rect(pm, gx * s, (y + 6.0) * s, 1.0 * s, (matrix_h - 12.0) * s, glyph_grid);
        }
        for (i, &icon_name) in AVAILABLE_ICONS.iter().take(24).enumerate() {
            let col = i % 8;
            let row = i / 8;
            let ix = x0 + tray_pad + col as f32 * (iw + icon_gap);
            let iy = y + tray_pad + row as f32 * (ih + icon_gap);
            let rect = HitRect {
                x: ix,
                y: iy,
                w: iw,
                h: ih,
                action: HitAction::AssignIcon(i),
                is_text: false,
            };
            let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
            let active = cur_icon.eq_ignore_ascii_case(icon_name);
            self.hits.push(rect);

            if active {
                draw_machined_box(
                    pm,
                    ix * s,
                    iy * s,
                    iw * s,
                    ih * s,
                    4.5 * s,
                    accent.with_alpha(0.18),
                    accent,
                    1.3 * s,
                    true,
                    s,
                );
            } else if hovered {
                draw_rounded_box(
                    pm,
                    ix * s,
                    iy * s,
                    iw * s,
                    ih * s,
                    4.5 * s,
                    BG_CARD_HOVER,
                    BORDER_SUBTLE,
                    1.0 * s,
                );
            }
            draw_icon(
                pm,
                icon_name,
                (ix + iw * 0.5) * s,
                (iy + ih * 0.5) * s,
                16.0 * s,
                if active || hovered {
                    TEXT_PRIMARY
                } else {
                    TEXT_SECONDARY
                },
            );
        }

        y + matrix_h + 12.0
    }

    /// Tab 2: Dedicated Themes & Wheel Geometry Inspector
    pub(super) fn draw_tab_themes_look(
        &mut self,
        pm: &mut Pixmap,
        l: ResponsiveLayout,
        accent: ColorRgba,
        s: f32,
    ) -> f32 {
        let x0 = l.insp_x + l.insp_pad;
        let cw = l.content_w;
        let mut y = l.body_y + 20.0 - self.scroll_y;

        draw_section_header(pm, x0, y + 6.0, x0 + cw, "01", "VISUAL THEMES (7)", accent, s);
        y += 22.0;

        let gap = 8.0;
        let card_w = (cw - gap) * 0.5;
        let card_h = 54.0;
        for (i, &id) in ThemeId::ALL.iter().enumerate() {
            let col = i % 2;
            let row = i / 2;
            let (cx, cy, w_cur) = if i == ThemeId::ALL.len() - 1 && ThemeId::ALL.len() % 2 == 1 {
                (x0, y + row as f32 * (card_h + gap), cw)
            } else {
                (
                    x0 + col as f32 * (card_w + gap),
                    y + row as f32 * (card_h + gap),
                    card_w,
                )
            };

            let rect = HitRect {
                x: cx,
                y: cy,
                w: w_cur,
                h: card_h,
                action: HitAction::SelectTheme(id),
                is_text: false,
            };
            let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
            let active = self.cfg.general.theme == id;
            self.hits.push(rect);

            draw_machined_box(
                pm,
                cx * s,
                cy * s,
                w_cur * s,
                card_h * s,
                5.5 * s,
                if active {
                    BG_CARD_HOVER
                } else if hovered {
                    ColorRgba::rgb(0x19, 0x1C, 0x22)
                } else {
                    BG_CARD
                },
                if active {
                    accent
                } else if hovered {
                    BORDER_HOVER
                } else {
                    BORDER_SUBTLE
                },
                if active { 1.4 * s } else { 1.0 * s },
                active,
                s,
            );

            // Signature 3-band hardware color cartridge strip with crisp bezel frame!
            let sw = id.preview_swatches();
            let strip_h = card_h - 12.0;
            draw_rounded_box(
                pm,
                (cx + 5.0) * s,
                (cy + 5.0) * s,
                7.0 * s,
                (strip_h + 2.0) * s,
                2.0 * s,
                BG_INPUT,
                BORDER_HOVER.with_alpha(0.75),
                1.0 * s,
            );
            let band_h = strip_h / 3.0;
            for (k, &col_sw) in sw.iter().enumerate() {
                fill_rect(
                    pm,
                    (cx + 6.0) * s,
                    (cy + 6.0 + k as f32 * band_h) * s,
                    5.0 * s,
                    band_h.max(4.0) * s,
                    col_sw,
                );
            }

            if active {
                draw_tag_pill(
                    pm,
                    (cx + w_cur - 54.0) * s,
                    (cy + 10.0) * s,
                    44.0 * s,
                    16.0 * s,
                    accent.with_alpha(0.20),
                    "ACTIVE",
                    accent,
                    s,
                );
            }
            draw_text_styled(
                pm,
                id.short_name(),
                (cx + 20.0) * s,
                (cy + 20.0) * s,
                11.4 * s,
                if active { TEXT_PRIMARY } else { ColorRgba::rgb(0xD8, 0xDA, 0xE0) },
                TextAlign::Left,
                FontFace::UiBold,
                0.25 * s,
            );
            draw_text_styled(
                pm,
                id.subtitle(),
                (cx + 20.0) * s,
                (cy + 37.0) * s,
                9.0 * s,
                if active { accent } else { TEXT_MUTED },
                TextAlign::Left,
                FontFace::Mono,
                0.15 * s,
            );
        }

        let theme_rows = ThemeId::ALL.len().div_ceil(2) as f32;
        y += theme_rows * (card_h + gap) + 16.0;

        draw_section_header(pm, x0, y, x0 + cw, "02", "GEOMETRY & HUD OVERLAYS", accent, s);
        y += 20.0;

        self.push_slider(
            pm,
            x0,
            y,
            cw,
            "Wheel Size (Overall Scale)",
            &format!("{:.0}%", self.cfg.wheel.scale * 100.0),
            (self.cfg.wheel.scale - 0.60) / 1.00,
            SliderId::WheelScale,
            false,
            accent,
            s,
        );
        y += 48.0;

        self.push_slider(
            pm,
            x0,
            y,
            cw,
            "Center Deadzone",
            &format!("{:.0} px", self.cfg.wheel.radius_inner),
            (self.cfg.wheel.radius_inner - 24.0) / 40.0,
            SliderId::Deadzone,
            false,
            accent,
            s,
        );
        y += 48.0;

        self.push_slider(
            pm,
            x0,
            y,
            cw,
            "Wheel Outer Radius",
            &format!("{:.0} px", self.cfg.wheel.radius_outer),
            (self.cfg.wheel.radius_outer - 108.0) / 68.0,
            SliderId::WheelRadius,
            false,
            accent,
            s,
        );
        y += 50.0;

        self.push_toggle_switch(
            pm,
            x0,
            y,
            cw,
            38.0,
            "Outer Telemetry Compass Ring",
            self.cfg.wheel.show_telemetry_ring,
            HitAction::ToggleCompass,
            accent,
            s,
        );
        y += 46.0;

        self.push_toggle_switch(
            pm,
            x0,
            y,
            cw,
            38.0,
            "Bottom Action HUD Nameplate",
            self.cfg.wheel.show_action_pill,
            HitAction::ToggleActionPill,
            accent,
            s,
        );
        y += 46.0;

        self.push_toggle_switch(
            pm,
            x0,
            y,
            cw,
            38.0,
            "Live Cursor Tracking Line",
            self.cfg.wheel.show_cursor_tether,
            HitAction::ToggleCursorTether,
            accent,
            s,
        );

        y + 48.0
    }

    /// Tab 3: Triggers, Mode & Expert Flick Tuning
    pub(super) fn draw_tab_triggers(
        &mut self,
        pm: &mut Pixmap,
        l: ResponsiveLayout,
        accent: ColorRgba,
        s: f32,
    ) -> f32 {
        let x0 = l.insp_x + l.insp_pad;
        let cw = l.content_w;
        let col_gap = 10.0;
        let col_w = (cw - col_gap) * 0.5;
        let mut y = l.body_y + 20.0 - self.scroll_y;

        draw_section_header(pm, x0, y + 6.0, x0 + cw, "01", "GLOBAL TRIGGERS", accent, s);
        y += 22.0;

        let prim_txt = if self.cfg.general.trigger.trim().is_empty() {
            "NONE".to_string()
        } else {
            self.cfg.general.trigger.to_uppercase()
        };
        let fall_txt = if self.cfg.general.fallback_trigger.trim().is_empty() {
            "NONE (DISABLED)".to_string()
        } else {
            self.cfg.general.fallback_trigger.to_uppercase()
        };

        self.push_trigger_card(
            pm,
            x0,
            y,
            col_w,
            60.0,
            "Primary",
            &prim_txt,
            self.recording == Some(RecordTarget::PrimaryTrigger),
            HitAction::StartRecording(RecordTarget::PrimaryTrigger),
            accent,
            s,
        );
        self.push_trigger_card(
            pm,
            x0 + col_w + col_gap,
            y,
            col_w,
            60.0,
            "Fallback (Optional)",
            &fall_txt,
            self.recording == Some(RecordTarget::FallbackTrigger),
            HitAction::StartRecording(RecordTarget::FallbackTrigger),
            accent,
            s,
        );

        y += 68.0;
        // Symmetrical 2-column preset-target controls aligned 1:1 beneath Primary & Fallback cards!
        let fallback_x = x0 + col_w + col_gap;
        let clear_w = 64.0;
        let clear_gap = 6.0;
        let fall_btn_w = (col_w - clear_w - clear_gap).max(80.0);
        let fallback_has_value = !self.cfg.general.fallback_trigger.trim().is_empty();

        // Left column (directly under Primary card): Set Primary target
        draw_rounded_box(
            pm,
            x0 * s,
            y * s,
            col_w * s,
            28.0 * s,
            5.0 * s,
            BG_INPUT,
            BORDER_SUBTLE,
            1.0 * s,
        );
        self.push_pill_option(
            pm,
            x0 + 2.0,
            y + 2.0,
            col_w - 4.0,
            24.0,
            "Set Primary",
            self.preset_for_primary,
            HitAction::SetPresetTarget(true),
            accent,
            s,
        );

        // Right column (directly under Fallback card): Set Fallback target + Clear button flush right!
        draw_rounded_box(
            pm,
            fallback_x * s,
            y * s,
            fall_btn_w * s,
            28.0 * s,
            5.0 * s,
            BG_INPUT,
            BORDER_SUBTLE,
            1.0 * s,
        );
        self.push_pill_option(
            pm,
            fallback_x + 2.0,
            y + 2.0,
            fall_btn_w - 4.0,
            24.0,
            "Set Fallback",
            !self.preset_for_primary,
            HitAction::SetPresetTarget(false),
            accent,
            s,
        );
        self.push_button(
            pm,
            fallback_x + fall_btn_w + clear_gap,
            y + 1.0,
            clear_w,
            26.0,
            "Clear",
            HitAction::ClearFallbackTrigger,
            BG_CARD,
            if fallback_has_value {
                DANGER_COL
            } else {
                TEXT_MUTED
            },
            if fallback_has_value {
                BORDER_HOVER
            } else {
                BORDER_SUBTLE
            },
            s,
        );

        y += 38.0;
        // Unified recessed 4-way quick preset rail
        let p_pad = 3.0;
        let pgap = 3.0;
        let pw = (cw - p_pad * 2.0 - pgap * 3.0) / 4.0;
        draw_rounded_box(
            pm,
            x0 * s,
            y * s,
            cw * s,
            32.0 * s,
            5.5 * s,
            BG_INPUT,
            BORDER_SUBTLE,
            1.0 * s,
        );
        let active_target_str = if self.preset_for_primary {
            self.cfg.general.trigger.clone()
        } else {
            self.cfg.general.fallback_trigger.clone()
        };
        for (i, &tr) in TRIGGER_PRESETS.iter().enumerate() {
            let bx = x0 + p_pad + i as f32 * (pw + pgap);
            self.push_pill_option(
                pm,
                bx,
                y + p_pad,
                pw,
                26.0,
                tr,
                active_target_str.eq_ignore_ascii_case(tr),
                HitAction::SelectTriggerPreset(i),
                accent,
                s,
            );
        }

        y += 52.0;
        draw_section_header(pm, x0, y, x0 + cw, "02", "ACTIVATION MODE", accent, s);
        y += 18.0;
        self.push_mode_card(
            pm,
            x0,
            y,
            col_w,
            56.0,
            "Hold & Flick",
            "Hold to open, release to pick/close",
            self.cfg.general.mode == TriggerMode::Hold,
            HitAction::SelectMode(TriggerMode::Hold),
            accent,
            s,
        );
        self.push_mode_card(
            pm,
            x0 + col_w + col_gap,
            y,
            col_w,
            56.0,
            "Toggle & Click",
            "Tap once to stay open, click to pick",
            self.cfg.general.mode == TriggerMode::Toggle,
            HitAction::SelectMode(TriggerMode::Toggle),
            accent,
            s,
        );

        y += 72.0;
        draw_section_header(pm, x0, y, x0 + cw, "03", "CONFIRM SELECTION", accent, s);
        y += 16.0;

        // Unified 3-way hardware segmented rail: Release | Left Click | Right Click
        let c_pad = 3.0;
        let c_gap = 3.0;
        let c_w = (cw - c_pad * 2.0 - c_gap * 2.0) / 3.0;
        draw_rounded_box(
            pm,
            x0 * s,
            y * s,
            cw * s,
            32.0 * s,
            5.5 * s,
            BG_INPUT,
            BORDER_SUBTLE,
            1.0 * s,
        );
        let confirm_opts = [
            (ConfirmAction::Release, "Release Trigger"),
            (ConfirmAction::LeftClick, "Left Click"),
            (ConfirmAction::RightClick, "Right Click"),
        ];
        for (i, &(opt, lbl)) in confirm_opts.iter().enumerate() {
            let bx = x0 + c_pad + i as f32 * (c_w + c_gap);
            self.push_pill_option(
                pm,
                bx,
                y + c_pad,
                c_w,
                26.0,
                lbl,
                self.cfg.general.confirm == opt,
                HitAction::SelectConfirm(opt),
                accent,
                s,
            );
        }
        y += 42.0;
        let confirm_hint = match (self.cfg.general.mode, self.cfg.general.confirm) {
            (TriggerMode::Hold, ConfirmAction::Release) => {
                "Hold trigger, hover a slice, then release to launch."
            }
            (TriggerMode::Toggle, ConfirmAction::Release) => {
                "Toggle stays open on release · Left-Click launches (Right-Click cancels)."
            }
            (TriggerMode::Hold, ConfirmAction::LeftClick) => {
                "Hold & Left-Click to launch · Releasing trigger without clicking just closes."
            }
            (TriggerMode::Toggle, ConfirmAction::LeftClick) => {
                "Tap to open · Left-Click to launch (Right-Click or outside cancels)."
            }
            (TriggerMode::Hold, ConfirmAction::RightClick) => {
                "Hold & Right-Click to launch · Left-Click or releasing trigger just closes."
            }
            (TriggerMode::Toggle, ConfirmAction::RightClick) => {
                "Tap to open · Right-Click to launch (Left-Click cancels)."
            }
        };
        draw_text_styled(
            pm,
            &fit_text_to_width(confirm_hint, cw * s, 9.6 * s, FontFace::UiRegular, 0.05 * s),
            (x0 + 2.0) * s,
            y * s,
            9.6 * s,
            TEXT_MUTED,
            TextAlign::Left,
            FontFace::UiRegular,
            0.05 * s,
        );

        y += 26.0;
        draw_section_header(pm, x0, y, x0 + cw, "04", "EXPERT FLICK GESTURE", accent, s);
        y += 20.0;

        self.push_slider(
            pm,
            x0,
            y,
            cw,
            "Flick Time Window",
            &format!("{} ms", self.cfg.wheel.expert_flick_ms),
            (self.cfg.wheel.expert_flick_ms as f32 - 80.0) / 180.0,
            SliderId::FlickMs,
            false,
            accent,
            s,
        );
        y += 48.0;

        self.push_slider(
            pm,
            x0,
            y,
            cw,
            "Minimum Flick Distance",
            &format!("{:.0} px", self.cfg.wheel.expert_flick_dist),
            (self.cfg.wheel.expert_flick_dist - 35.0) / 65.0,
            SliderId::FlickDist,
            false,
            accent,
            s,
        );

        y + 44.0
    }

    /// Tab 4: System, Audio & Config Utilities
    pub(super) fn draw_tab_preferences(
        &mut self,
        pm: &mut Pixmap,
        l: ResponsiveLayout,
        accent: ColorRgba,
        s: f32,
    ) -> f32 {
        let x0 = l.insp_x + l.insp_pad;
        let cw = l.content_w;
        let mut y = l.body_y + 20.0 - self.scroll_y;

        draw_section_header(pm, x0, y + 6.0, x0 + cw, "01", "SYSTEM & STARTUP", accent, s);
        y += 22.0;

        self.push_toggle_switch(
            pm,
            x0,
            y,
            cw,
            40.0,
            "Start Orbitz automatically at login",
            self.cfg.general.start_at_login,
            HitAction::ToggleStartAtLogin,
            accent,
            s,
        );
        y += 48.0;

        self.push_toggle_switch(
            pm,
            x0,
            y,
            cw,
            40.0,
            "Auto-save changes immediately",
            self.cfg.general.auto_save,
            HitAction::ToggleAutoSave,
            accent,
            s,
        );
        y += 56.0;
        draw_section_header(pm, x0, y, x0 + cw, "02", "PROCEDURAL MICRO-SFX", accent, s);
        y += 18.0;

        self.push_toggle_switch(
            pm,
            x0,
            y,
            cw,
            40.0,
            "Enable Tactile Sound Effects",
            self.cfg.general.sfx_enabled,
            HitAction::ToggleSfx,
            accent,
            s,
        );
        y += 50.0;

        self.push_slider(
            pm,
            x0,
            y,
            cw,
            "Sound Volume",
            &format!("{:.0}%", self.cfg.general.sfx_volume * 100.0),
            self.cfg.general.sfx_volume,
            SliderId::SfxVolume,
            !self.cfg.general.sfx_enabled,
            accent,
            s,
        );
        y += 54.0;
        draw_section_header(pm, x0, y, x0 + cw, "03", "CONFIGURATION & RESET", accent, s);
        y += 20.0;

        let half = (cw - 8.0) * 0.5;
        self.push_ghost_btn(
            pm,
            x0,
            y,
            half,
            34.0,
            "Open Config Folder",
            HitAction::OpenConfigFolder,
            s,
        );
        self.push_ghost_btn(
            pm,
            x0 + half + 8.0,
            y,
            half,
            34.0,
            "Edit orbitz.toml",
            HitAction::OpenConfigFile,
            s,
        );
        y += 44.0;

        let reset_lbl = if self.confirm_reset_armed {
            "Confirm Reset to Defaults"
        } else {
            "Reset All Settings to Defaults"
        };
        self.push_button(
            pm,
            x0,
            y,
            cw,
            34.0,
            reset_lbl,
            HitAction::ResetDefaults,
            if self.confirm_reset_armed {
                DANGER_COL.with_alpha(0.22)
            } else {
                BG_CARD
            },
            DANGER_COL,
            if self.confirm_reset_armed {
                DANGER_COL
            } else {
                BORDER_SUBTLE
            },
            s,
        );

        y + 44.0
    }

    pub(super) fn draw_right_stage(&mut self, pm: &mut Pixmap, l: ResponsiveLayout, accent: ColorRgba, s: f32) {
        let stage_bg = if self.preview_light_bg {
            ColorRgba::rgb(0xE2, 0xE5, 0xEB)
        } else {
            BG_SIDEBAR
        };
        let stage_fg = if self.preview_light_bg {
            ColorRgba::rgb(0x13, 0x16, 0x1E)
        } else {
            TEXT_PRIMARY
        };
        let stage_sub = if self.preview_light_bg {
            ColorRgba::rgb(0x55, 0x5D, 0x6C)
        } else {
            TEXT_MUTED
        };

        draw_rounded_box(
            pm,
            l.card_x * s,
            l.card_y * s,
            l.card_w * s,
            l.card_h * s,
            8.0 * s,
            stage_bg,
            BORDER_SUBTLE,
            1.0 * s,
        );

        // Top viewport header strip
        let hdr_h = 46.0;
        fill_rect(
            pm,
            (l.card_x + 1.0) * s,
            (l.card_y + hdr_h) * s,
            (l.card_w - 2.0) * s,
            1.0 * s,
            if self.preview_light_bg {
                ColorRgba::rgb(0xCC, 0xD1, 0xDC)
            } else {
                BORDER_SUBTLE
            },
        );

        draw_dot(
            pm,
            (l.card_x + 16.0) * s,
            (l.card_y + 18.0) * s,
            3.0 * s,
            accent,
        );
        let stage_title = if self.editing_submenu.is_some() {
            if l.card_w < 390.0 {
                "SUB-MENU"
            } else {
                "VIEWPORT // SUB-MENU"
            }
        } else if l.card_w < 390.0 {
            "LIVE WHEEL"
        } else {
            "VIEWPORT // LIVE WHEEL"
        };
        let title_budget = (l.card_w - 224.0).max(60.0) * s;
        draw_text_styled(
            pm,
            &fit_text_to_width(stage_title, title_budget, 10.6 * s, FontFace::Mono, 0.35 * s),
            (l.card_x + 26.0) * s,
            (l.card_y + 18.0) * s,
            10.6 * s,
            stage_fg,
            TextAlign::Left,
            FontFace::Mono,
            0.35 * s,
        );
        draw_text_styled(
            pm,
            &fit_text_to_width(
                "Click any slice directly to edit",
                title_budget,
                9.6 * s,
                FontFace::UiRegular,
                0.05 * s,
            ),
            (l.card_x + 26.0) * s,
            (l.card_y + 33.5) * s,
            9.6 * s,
            stage_sub,
            TextAlign::Left,
            FontFace::UiRegular,
            0.05 * s,
        );

        // Stage Top-Right Controls: Unified [Dark | Light] segmented switch + vector Play Test trigger
        let rx = l.card_x + l.card_w - 12.0;
        let ry = l.card_y + 10.0;
        let test_x = rx - 78.0;
        self.push_button(
            pm,
            test_x,
            ry,
            78.0,
            26.0,
            "   Test",
            HitAction::TestSelectedAction,
            accent,
            ColorRgba::rgb(0x09, 0x0A, 0x0C),
            accent,
            s,
        );
        draw_icon(
            pm,
            "play",
            (test_x + 22.0) * s,
            (ry + 13.0) * s,
            11.0 * s,
            ColorRgba::rgb(0x09, 0x0A, 0x0C),
        );

        // Recessed Dark/Light segmented switch housing
        let seg_x = rx - 182.0;
        let seg_w = 96.0;
        draw_rounded_box(
            pm,
            seg_x * s,
            ry * s,
            seg_w * s,
            26.0 * s,
            5.0 * s,
            if self.preview_light_bg {
                ColorRgba::rgb(0xD3, 0xD8, 0xE2)
            } else {
                BG_INPUT
            },
            if self.preview_light_bg {
                ColorRgba::rgb(0xB8, 0xC0, 0xCE)
            } else {
                BORDER_SUBTLE
            },
            1.0 * s,
        );
        self.push_pill_option(
            pm,
            seg_x + 2.0,
            ry + 2.0,
            45.0,
            22.0,
            "Dark",
            !self.preview_light_bg,
            HitAction::TogglePreviewBg(false),
            accent,
            s,
        );
        self.push_pill_option(
            pm,
            seg_x + 49.0,
            ry + 2.0,
            45.0,
            22.0,
            "Light",
            self.preview_light_bg,
            HitAction::TogglePreviewBg(true),
            accent,
            s,
        );

        // Render static viewport backdrop (dot-grid + radial aura + viewfinder brackets) ONCE on ui_dirty!
        let vp_x = l.card_x + 1.0;
        let vp_y = l.card_y + 47.0;
        let vp_w = l.card_w - 2.0;
        let footer_strip_h = 30.0;
        let vp_h = (l.card_h - 48.0 - footer_strip_h).max(160.0);
        self.ensure_stage_bg_cache(vp_x, vp_y, vp_w, vp_h, l.wheel_cx, l.wheel_cy, accent, s);
        if let Some(bg_pm) = self.stage_bg_pm.as_ref() {
            copy_opaque_subrect(
                pm,
                bg_pm,
                0,
                0,
                (vp_x * s).round() as i32,
                (vp_y * s).round() as i32,
                bg_pm.width() as i32,
                bg_pm.height() as i32,
            );
        }

        // Structured 3-cell bottom hardware telemetry strip (static during hover -> drawn ONLY on ui_dirty!)
        let sy = l.card_y + l.card_h - footer_strip_h;
        let strip_bg = if self.preview_light_bg {
            ColorRgba::rgb(0xDC, 0xE0, 0xE8)
        } else {
            BG_SIDEBAR
        };
        let strip_line = if self.preview_light_bg {
            ColorRgba::rgb(0xC2, 0xC8, 0xD4)
        } else {
            BORDER_SUBTLE
        };
        fill_rect(pm, vp_x * s, sy * s, vp_w * s, (footer_strip_h - 1.0) * s, strip_bg);
        fill_rect(pm, vp_x * s, sy * s, vp_w * s, 1.0 * s, strip_line);

        let trig_summary = if self.cfg.general.fallback_trigger.trim().is_empty() {
            self.cfg.general.trigger.to_uppercase()
        } else {
            format!(
                "{} / {}",
                self.cfg.general.trigger.to_uppercase(),
                self.cfg.general.fallback_trigger.to_uppercase()
            )
        };
        let selected_lbl = self
            .active_slices()
            .get(self.selected_slice)
            .map(|sl| sl.label.as_str())
            .unwrap_or("None");
        let mode_lbl = match (self.cfg.general.mode, self.cfg.general.confirm) {
            (TriggerMode::Hold, ConfirmAction::Release) => "HOLD · RELEASE",
            (TriggerMode::Hold, ConfirmAction::LeftClick) => "HOLD · L-CLICK",
            (TriggerMode::Hold, ConfirmAction::RightClick) => "HOLD · R-CLICK",
            (TriggerMode::Toggle, ConfirmAction::RightClick) => "TOGGLE · R-CLICK",
            (TriggerMode::Toggle, _) => "TOGGLE · L-CLICK",
        };
        let cells = [
            ("SLOT", selected_lbl.to_string()),
            ("TRIGGER", trig_summary),
            ("MODE", mode_lbl.to_string()),
        ];
        let cell_w = vp_w / 3.0;
        let lbl_col = if self.preview_light_bg {
            ColorRgba::rgb(0x5A, 0x62, 0x72)
        } else {
            TEXT_MUTED
        };
        let val_col = if self.preview_light_bg {
            ColorRgba::rgb(0x14, 0x18, 0x22)
        } else {
            TEXT_PRIMARY
        };
        for (i, (k, v)) in cells.iter().enumerate() {
            let cx = vp_x + i as f32 * cell_w;
            if i > 0 {
                fill_rect(pm, cx * s, (sy + 6.0) * s, 1.0 * s, (footer_strip_h - 12.0) * s, strip_line);
            }
            let text_str = format!("{k}  {v}");
            let fitted = fit_text_to_width(&text_str, (cell_w - 16.0) * s, 9.2 * s, FontFace::Mono, 0.15 * s);
            draw_text_styled(
                pm,
                &fitted,
                (cx + cell_w * 0.5) * s,
                (sy + footer_strip_h * 0.5) * s,
                9.2 * s,
                if i == 0 { val_col } else { lbl_col },
                TextAlign::Center,
                FontFace::Mono,
                0.15 * s,
            );
        }

        let _ = self.draw_stage_dynamic_only(pm, l, accent, s);
    }

    #[allow(clippy::too_many_arguments)]
    fn ensure_stage_bg_cache(
        &mut self,
        vp_x: f32,
        vp_y: f32,
        vp_w: f32,
        vp_h: f32,
        wheel_cx: f32,
        wheel_cy: f32,
        accent: ColorRgba,
        s: f32,
    ) {
        let bg_pw = (vp_w * s).round().max(1.0) as u32;
        let bg_ph = (vp_h * s).round().max(1.0) as u32;
        let bg_key = (bg_pw, bg_ph, self.preview_light_bg, accent);
        if (self.stage_bg_key != bg_key || self.stage_bg_pm.is_none())
            && let Some(mut bg_pm) = Pixmap::new(bg_pw, bg_ph)
        {
            draw_viewport_backdrop(
                &mut bg_pm,
                0.0,
                0.0,
                vp_w,
                vp_h,
                wheel_cx - vp_x,
                wheel_cy - vp_y,
                self.preview_light_bg,
                accent,
                s,
            );
            self.stage_bg_pm = Some(bg_pm);
            self.stage_bg_key = bg_key;
        }
    }

    /// Ultra-fast wheel-only hover updater: restores ONLY the wheel's `side x side` background
    /// rectangle via opaque `memcpy`, renders & blits the wheel, and returns the damaged pixel rect!
    pub(super) fn draw_stage_dynamic_only(
        &mut self,
        pm: &mut Pixmap,
        l: ResponsiveLayout,
        accent: ColorRgba,
        s: f32,
    ) -> Option<(u32, u32, u32, u32)> {
        let vp_x = l.card_x + 1.0;
        let vp_y = l.card_y + 47.0;
        let vp_w = l.card_w - 2.0;
        let footer_strip_h = 30.0;
        let vp_h = (l.card_h - 48.0 - footer_strip_h).max(160.0);

        self.ensure_stage_bg_cache(vp_x, vp_y, vp_w, vp_h, l.wheel_cx, l.wheel_cy, accent, s);

        let mut wheel_state = self.preview_fsm.render_state(&self.cfg);
        if let Some(parent_idx) = self.editing_submenu {
            wheel_state.mode = WheelViewMode::SubMenu {
                parent_index: parent_idx,
            };
        }

        let eff_scale = (s * l.wheel_fit).clamp(0.35, 3.0);
        let side = wheel_pixmap_dimensions_for_config(&self.cfg, eff_scale);
        let needs_wheel_alloc = self
            .wheel_pm
            .as_ref()
            .map(|p| p.width() != side)
            .unwrap_or(true);
        if needs_wheel_alloc {
            self.wheel_pm = Pixmap::new(side, side);
        }

        let wx = (l.wheel_cx * s - side as f32 * 0.5).round() as i32;
        let wy = (l.wheel_cy * s - side as f32 * 0.5).round() as i32;
        let vp_px_x = (vp_x * s).round() as i32;
        let vp_px_y = (vp_y * s).round() as i32;

        // Restore ONLY the `side x side` wheel patch from cached backdrop via fast row memcpy!
        if let Some(bg_pm) = self.stage_bg_pm.as_ref() {
            copy_opaque_subrect(
                pm,
                bg_pm,
                wx - vp_px_x,
                wy - vp_px_y,
                wx,
                wy,
                side as i32,
                side as i32,
            );
        }

        if let Some(wheel_pm) = self.wheel_pm.as_mut() {
            render_wheel_into(wheel_pm, &wheel_state, &self.cfg, eff_scale);
            blit_pixmap_over(pm, wheel_pm, wx, wy);
        }

        // Compute exact clamped physical damage rect for `softbuffer::present_with_damage`
        let pm_w = pm.width() as i32;
        let pm_h = pm.height() as i32;
        let rx0 = wx.clamp(0, pm_w);
        let ry0 = wy.clamp(0, pm_h);
        let rx1 = (wx + side as i32).clamp(0, pm_w);
        let ry1 = (wy + side as i32).clamp(0, pm_h);
        if rx1 > rx0 && ry1 > ry0 {
            Some((rx0 as u32, ry0 as u32, (rx1 - rx0) as u32, (ry1 - ry0) as u32))
        } else {
            None
        }
    }

}
