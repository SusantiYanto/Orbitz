use super::*;

impl StudioApp {
    // --- Reusable Crisp Widgets ---

    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_text_input(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        caption: &str,
        value: &str,
        placeholder: &str,
        id: TextFieldId,
        accent: ColorRgba,
        s: f32,
    ) {
        let rect = HitRect {
            x,
            y,
            w,
            h,
            action: HitAction::FocusTextField(id),
            is_text: true,
        };
        let focused = self.focused_field == Some(id);
        let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        self.hits.push(rect);

        draw_rounded_box(
            pm,
            x * s,
            y * s,
            w * s,
            h * s,
            5.0 * s,
            BG_INPUT,
            if focused {
                accent
            } else if hovered {
                BORDER_HOVER
            } else {
                BORDER_SUBTLE
            },
            if focused { 1.35 * s } else { 1.0 * s },
        );

        // Recessed left silkscreen gutter + hairline vertical divider
        let gutter_w = 56.0;
        fill_rect(
            pm,
            (x + gutter_w) * s,
            (y + 6.0) * s,
            1.0 * s,
            (h - 12.0) * s,
            if focused { accent.with_alpha(0.5) } else { BORDER_SUBTLE },
        );
        if focused {
            fill_rect(
                pm,
                (x + 1.0) * s,
                (y + 5.0) * s,
                2.5 * s,
                (h - 10.0) * s,
                accent,
            );
        }

        draw_text_styled(
            pm,
            &caption.to_ascii_uppercase(),
            (x + 10.0) * s,
            (y + h * 0.5) * s,
            9.0 * s,
            if focused { accent } else { TEXT_MUTED },
            TextAlign::Left,
            FontFace::Mono,
            0.25 * s,
        );

        let text_left = (x + gutter_w + 10.0) * s;
        let text_right = (x + w - 10.0) * s;
        let avail_w = (text_right - text_left).max(20.0);
        let font_px = 11.0 * s;

        if value.is_empty() && !focused {
            draw_text_clipped(
                pm,
                placeholder,
                text_left,
                (y + h * 0.5) * s,
                font_px,
                TEXT_MUTED,
                TextAlign::Left,
                FontFace::UiRegular,
                0.05 * s,
                Some((text_left, text_right)),
            );
            return;
        }

        // Scroll horizontally so the caret always stays visible inside [text_left, text_right]
        let caret_byte = if focused {
            char_to_byte(value, self.text_cursor.caret)
        } else {
            0
        };
        let caret_x_rel = if focused {
            measure_text_styled(&value[..caret_byte], font_px, FontFace::Mono, 0.08 * s)
        } else {
            0.0
        };
        let scroll_px = if focused && caret_x_rel > avail_w - 6.0 * s {
            caret_x_rel - (avail_w - 6.0 * s)
        } else {
            0.0
        };

        // Draw selection highlight if active
        if focused && let Some((lo, hi)) = self.text_cursor.selection_range() {
            let b0 = char_to_byte(value, lo);
            let b1 = char_to_byte(value, hi);
            let sx0 = (text_left
                + measure_text_styled(&value[..b0], font_px, FontFace::Mono, 0.08 * s)
                - scroll_px)
                .clamp(text_left, text_right);
            let sx1 = (text_left
                + measure_text_styled(&value[..b1], font_px, FontFace::Mono, 0.08 * s)
                - scroll_px)
                .clamp(text_left, text_right);
            if sx1 > sx0 {
                fill_rect(
                    pm,
                    sx0,
                    (y + 6.0) * s,
                    sx1 - sx0,
                    (h - 12.0) * s,
                    accent.with_alpha(0.32),
                );
            }
        }

        draw_text_clipped(
            pm,
            value,
            text_left - scroll_px,
            (y + h * 0.5) * s,
            font_px,
            TEXT_PRIMARY,
            TextAlign::Left,
            FontFace::Mono,
            0.08 * s,
            Some((text_left, text_right)),
        );

        // Crisp caret bar
        if focused {
            let cx = (text_left + caret_x_rel - scroll_px).clamp(text_left, text_right);
            fill_rect(pm, cx, (y + 7.0) * s, (1.6 * s).max(1.5), (h - 14.0) * s, accent);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_trigger_card(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        current_key: &str,
        is_recording: bool,
        action: HitAction,
        accent: ColorRgba,
        s: f32,
    ) {
        let rect = HitRect {
            x,
            y,
            w,
            h,
            action,
            is_text: false,
        };
        let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        self.hits.push(rect);

        let rec_amber = ColorRgba::rgb(0xFF, 0xC4, 0x00);
        draw_rounded_box(
            pm,
            x * s,
            y * s,
            w * s,
            h * s,
            8.0 * s,
            if is_recording {
                ColorRgba::rgb(0x23, 0x1D, 0x10)
            } else if hovered {
                BG_CARD_HOVER
            } else {
                BG_CARD
            },
            if is_recording {
                rec_amber
            } else if hovered {
                BORDER_HOVER
            } else {
                BORDER_SUBTLE
            },
            if is_recording { 1.5 * s } else { 1.0 * s },
        );

        draw_text_styled(
            pm,
            label,
            (x + 11.0) * s,
            (y + 15.0) * s,
            10.2 * s,
            if is_recording { rec_amber } else { TEXT_SECONDARY },
            TextAlign::Left,
            FontFace::UiRegular,
            0.05 * s,
        );
        draw_text_styled(
            pm,
            if is_recording { "Recording..." } else { "Record" },
            (x + w - 11.0) * s,
            (y + 15.0) * s,
            10.0 * s,
            if is_recording {
                rec_amber
            } else if hovered {
                accent
            } else {
                TEXT_MUTED
            },
            TextAlign::Right,
            FontFace::UiBold,
            0.05 * s,
        );

        let key_txt = if is_recording {
            "Press key / Mouse4..."
        } else {
            current_key
        };
        // Sculpted mechanical keycap well (subtle 2px bottom depth shadow + beveled key face)
        draw_rounded_box(
            pm,
            (x + 10.0) * s,
            (y + 29.5) * s,
            (w - 20.0) * s,
            23.0 * s,
            4.5 * s,
            ColorRgba::rgb(0x05, 0x06, 0x08),
            ColorRgba::new(0, 0, 0, 0),
            0.0,
        );
        draw_machined_box(
            pm,
            (x + 10.0) * s,
            (y + 27.5) * s,
            (w - 20.0) * s,
            22.5 * s,
            4.5 * s,
            BG_INPUT,
            if is_recording { rec_amber } else { BORDER_HOVER },
            1.0 * s,
            true,
            s,
        );
        draw_text_styled(
            pm,
            &fit_text_to_width(key_txt, (w - 30.0) * s, 10.6 * s, FontFace::Mono, 0.2 * s),
            (x + w * 0.5) * s,
            (y + 39.0) * s,
            10.6 * s,
            if is_recording { rec_amber } else { TEXT_PRIMARY },
            TextAlign::Center,
            FontFace::Mono,
            0.2 * s,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_pill_option(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        active: bool,
        action: HitAction,
        accent: ColorRgba,
        s: f32,
    ) {
        let rect = HitRect {
            x,
            y,
            w,
            h,
            action,
            is_text: false,
        };
        let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        self.hits.push(rect);

        draw_machined_box(
            pm,
            x * s,
            y * s,
            w * s,
            h * s,
            4.5 * s,
            if active {
                BG_CARD_HOVER
            } else if hovered {
                BG_CARD
            } else {
                ColorRgba::rgb(0x13, 0x15, 0x19)
            },
            if active {
                accent
            } else if hovered {
                BORDER_HOVER
            } else {
                BORDER_SUBTLE
            },
            if active { 1.2 * s } else { 1.0 * s },
            active,
            s,
        );
        draw_text_styled(
            pm,
            label,
            (x + w * 0.5) * s,
            (y + h * 0.5) * s,
            10.4 * s,
            if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
            TextAlign::Center,
            FontFace::UiBold,
            0.1 * s,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_mode_card(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        title: &str,
        subtitle: &str,
        active: bool,
        action: HitAction,
        accent: ColorRgba,
        s: f32,
    ) {
        let rect = HitRect {
            x,
            y,
            w,
            h,
            action,
            is_text: false,
        };
        let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        self.hits.push(rect);

        draw_machined_box(
            pm,
            x * s,
            y * s,
            w * s,
            h * s,
            5.5 * s,
            if active {
                BG_CARD_HOVER
            } else if hovered {
                ColorRgba::rgb(0x19, 0x1C, 0x22)
            } else {
                BG_CARD
            },
            if active { accent } else { BORDER_SUBTLE },
            if active { 1.35 * s } else { 1.0 * s },
            active,
            s,
        );
        if active {
            fill_rect(
                pm,
                (x + 1.0) * s,
                (y + 8.0) * s,
                3.0 * s,
                (h - 16.0) * s,
                accent,
            );
        }
        draw_text_styled(
            pm,
            title,
            (x + 14.0) * s,
            (y + 18.0) * s,
            11.4 * s,
            if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
            TextAlign::Left,
            FontFace::UiBold,
            0.12 * s,
        );
        draw_text_styled(
            pm,
            &fit_text_to_width(subtitle, (w - 26.0) * s, 9.6 * s, FontFace::UiRegular, 0.05 * s),
            (x + 14.0) * s,
            (y + 38.0) * s,
            9.6 * s,
            TEXT_MUTED,
            TextAlign::Left,
            FontFace::UiRegular,
            0.05 * s,
        );
        if active {
            draw_dot(pm, (x + w - 13.0) * s, (y + 18.0) * s, 3.0 * s, accent);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_slider(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        value_txt: &str,
        norm: f32,
        id: SliderId,
        disabled: bool,
        accent: ColorRgba,
        s: f32,
    ) {
        let norm = norm.clamp(0.0, 1.0);
        let alpha_mul = if disabled { 0.4 } else { 1.0 };
        draw_text_styled(
            pm,
            label,
            x * s,
            (y + 8.0) * s,
            10.8 * s,
            TEXT_SECONDARY.with_alpha(alpha_mul),
            TextAlign::Left,
            FontFace::UiRegular,
            0.05 * s,
        );
        // Recessed monospace readout badge
        let badge_w = (measure_text_styled(value_txt, 9.8 * s, FontFace::Mono, 0.1 * s) / s + 12.0).max(42.0);
        draw_rounded_box(
            pm,
            (x + w - badge_w) * s,
            (y - 1.0) * s,
            badge_w * s,
            18.0 * s,
            3.5 * s,
            BG_INPUT,
            BORDER_SUBTLE,
            1.0 * s,
        );
        draw_text_styled(
            pm,
            value_txt,
            (x + w - badge_w * 0.5) * s,
            (y + 8.0) * s,
            9.8 * s,
            TEXT_PRIMARY.with_alpha(alpha_mul),
            TextAlign::Center,
            FontFace::Mono,
            0.1 * s,
        );

        let track_y = y + 25.0;
        let track_h = 5.0;
        self.sliders.push(SliderHit {
            x,
            y: track_y,
            w,
            h: track_h,
            id,
            disabled,
        });

        // Subtle graduation ruler ticks underneath fader track
        for step in 0..=8 {
            let frac = step as f32 / 8.0;
            let tx = x + w * frac;
            let tick_h = if step % 4 == 0 { 4.5 } else { 2.5 };
            fill_rect(
                pm,
                tx * s,
                (track_y + track_h + 3.0) * s,
                1.0 * s,
                tick_h * s,
                BORDER_SUBTLE.with_alpha(alpha_mul),
            );
        }

        // Recessed fader groove
        draw_rounded_box(
            pm,
            x * s,
            track_y * s,
            w * s,
            track_h * s,
            2.5 * s,
            BG_INPUT,
            BORDER_SUBTLE,
            1.0 * s,
        );
        if w * norm > 2.0 {
            draw_rounded_box(
                pm,
                x * s,
                track_y * s,
                (w * norm) * s,
                track_h * s,
                2.5 * s,
                accent.with_alpha(alpha_mul),
                ColorRgba::new(0, 0, 0, 0),
                0.0,
            );
        }

        // Sculpted precision hardware fader cap (10x16px machined key with center grip line!)
        let cap_w = 10.0;
        let cap_h = 16.0;
        let cap_x = (x + w * norm - cap_w * 0.5).clamp(x, x + w - cap_w);
        let cap_y = track_y + track_h * 0.5 - cap_h * 0.5;
        draw_machined_box(
            pm,
            cap_x * s,
            cap_y * s,
            cap_w * s,
            cap_h * s,
            3.0 * s,
            TEXT_PRIMARY.with_alpha(alpha_mul),
            ColorRgba::rgb(0x09, 0x0A, 0x0C),
            1.2 * s,
            false,
            s,
        );
        // Machined center grip line on fader cap
        fill_rect(
            pm,
            (cap_x + cap_w * 0.5 - 0.5) * s,
            (cap_y + 3.5) * s,
            1.0 * s,
            (cap_h - 7.0) * s,
            ColorRgba::rgb(0x16, 0x18, 0x1D).with_alpha(alpha_mul),
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_toggle_switch(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        on: bool,
        action: HitAction,
        accent: ColorRgba,
        s: f32,
    ) {
        let rect = HitRect {
            x,
            y,
            w,
            h,
            action,
            is_text: false,
        };
        let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        self.hits.push(rect);

        draw_rounded_box(
            pm,
            x * s,
            y * s,
            w * s,
            h * s,
            5.5 * s,
            if hovered { BG_CARD_HOVER } else { BG_CARD },
            if hovered { BORDER_HOVER } else { BORDER_SUBTLE },
            1.0 * s,
        );
        draw_dot(
            pm,
            (x + 13.0) * s,
            (y + h * 0.5) * s,
            2.6 * s,
            if on { accent } else { TEXT_MUTED.with_alpha(0.45) },
        );
        draw_text_styled(
            pm,
            &fit_text_to_width(label, (w - 82.0) * s, 11.0 * s, FontFace::UiRegular, 0.05 * s),
            (x + 24.0) * s,
            (y + h * 0.5) * s,
            11.0 * s,
            TEXT_PRIMARY,
            TextAlign::Left,
            FontFace::UiRegular,
            0.05 * s,
        );

        // Machined hardware slide-switch matching our fader caps (zero generic iOS bubbles!)
        let sw_w = 38.0;
        let sw_h = 20.0;
        let sw_x = x + w - sw_w - 11.0;
        let sw_y = y + (h - sw_h) * 0.5;
        draw_rounded_box(
            pm,
            sw_x * s,
            sw_y * s,
            sw_w * s,
            sw_h * s,
            4.5 * s,
            if on { accent } else { BG_INPUT },
            if on { accent } else { BORDER_HOVER },
            1.0 * s,
        );
        let knob_w = 14.0;
        let knob_h = 14.0;
        let knob_x = if on {
            sw_x + sw_w - knob_w - 3.0
        } else {
            sw_x + 3.0
        };
        let knob_y = sw_y + 3.0;
        draw_rounded_box(
            pm,
            knob_x * s,
            knob_y * s,
            knob_w * s,
            knob_h * s,
            2.8 * s,
            if on {
                ColorRgba::rgb(0x09, 0x0A, 0x0C)
            } else {
                TEXT_SECONDARY
            },
            ColorRgba::new(0, 0, 0, 0),
            0.0,
        );
        fill_rect(
            pm,
            (knob_x + knob_w * 0.5 - 0.5) * s,
            (knob_y + 3.5) * s,
            1.0 * s,
            (knob_h - 7.0) * s,
            if on { accent.with_alpha(0.65) } else { BG_INPUT },
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_icon_btn(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        icon: &str,
        action: HitAction,
        s: f32,
    ) {
        let rect = HitRect {
            x,
            y,
            w,
            h,
            action,
            is_text: false,
        };
        let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        self.hits.push(rect);
        draw_machined_box(
            pm,
            x * s,
            y * s,
            w * s,
            h * s,
            4.5 * s,
            if hovered { BG_CARD_HOVER } else { BG_CARD },
            if hovered { BORDER_HOVER } else { BORDER_SUBTLE },
            1.0 * s,
            true,
            s,
        );
        draw_icon(
            pm,
            icon,
            (x + w * 0.5) * s,
            (y + h * 0.5) * s,
            12.5 * s,
            if hovered { TEXT_PRIMARY } else { TEXT_SECONDARY },
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_ghost_btn(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        action: HitAction,
        s: f32,
    ) {
        self.push_button(
            pm,
            x,
            y,
            w,
            h,
            label,
            action,
            BG_CARD,
            TEXT_SECONDARY,
            BORDER_SUBTLE,
            s,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_button(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        action: HitAction,
        bg: ColorRgba,
        fg: ColorRgba,
        border: ColorRgba,
        s: f32,
    ) {
        let rect = HitRect {
            x,
            y,
            w,
            h,
            action,
            is_text: false,
        };
        let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        self.hits.push(rect);

        let fill = if hovered {
            ColorRgba::rgb(
                bg.r.saturating_add(14),
                bg.g.saturating_add(14),
                bg.b.saturating_add(14),
            )
        } else {
            bg
        };
        draw_machined_box(
            pm,
            x * s,
            y * s,
            w * s,
            h * s,
            4.5 * s,
            fill,
            if hovered { BORDER_HOVER } else { border },
            1.0 * s,
            true,
            s,
        );
        draw_text_styled(
            pm,
            label,
            (x + w * 0.5) * s,
            (y + h * 0.5) * s,
            10.8 * s,
            fg,
            TextAlign::Center,
            FontFace::UiBold,
            0.12 * s,
        );
    }

}
