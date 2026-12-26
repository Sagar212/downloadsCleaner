use crate::config::GlassTheme;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Margin, Pos2, Rect, Response, Sense, Shadow, Stroke, StrokeKind, Ui, Vec2,
};
use std::fs;
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct GlassPalette {
    pub is_white: bool,
    pub backdrop_fill: Color32,
    pub orb_primary: Color32,
    pub orb_secondary: Color32,
    pub orb_tertiary: Color32,

    pub card_fill: Color32,
    pub card_border: Color32,
    pub card_specular: Color32,
    pub card_shadow: Shadow,

    pub well_fill: Color32,
    pub well_border: Color32,
    pub row_alt_fill: Color32,

    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub text_accent: Color32,
    pub text_on_cta: Color32,

    pub btn_fill: Color32,
    pub btn_hover_fill: Color32,
    pub btn_active_fill: Color32,
    pub btn_border: Color32,
    pub btn_hover_border: Color32,
    pub btn_text: Color32,
    pub btn_disabled_fill: Color32,
    pub btn_disabled_text: Color32,

    pub cta_fill: Color32,
    pub cta_hover_fill: Color32,
    pub cta_active_fill: Color32,
    pub cta_border: Color32,

    pub switch_on_fill: Color32,
    pub switch_off_fill: Color32,
    pub switch_off_border: Color32,
    pub switch_knob: Color32,

    pub badge_fill: Color32,
    pub badge_border: Color32,
    pub badge_text: Color32,

    pub success_text: Color32,
    pub danger_text: Color32,
}

impl GlassPalette {
    pub fn for_theme(theme: GlassTheme) -> Self {
        match theme {
            GlassTheme::WhiteGlass => Self::white_glass(),
            GlassTheme::BlackGlass => Self::black_glass(),
        }
    }

    /// Frosted Pearl / Daylight White Glass with deep high-contrast slate typography
    pub fn white_glass() -> Self {
        Self {
            is_white: true,
            backdrop_fill: Color32::from_rgba_unmultiplied(238, 244, 252, 182),
            orb_primary: Color32::from_rgba_unmultiplied(56, 189, 248, 34),
            orb_secondary: Color32::from_rgba_unmultiplied(139, 92, 246, 26),
            orb_tertiary: Color32::from_rgba_unmultiplied(20, 184, 166, 24),

            card_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 198),
            card_border: Color32::from_rgba_unmultiplied(15, 23, 42, 26),
            card_specular: Color32::from_rgba_unmultiplied(255, 255, 255, 245),
            card_shadow: Shadow {
                offset: [0, 6],
                blur: 18,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(15, 23, 42, 18),
            },

            well_fill: Color32::from_rgba_unmultiplied(241, 245, 251, 205),
            well_border: Color32::from_rgba_unmultiplied(100, 116, 139, 46),
            row_alt_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 150),

            // Deep high-contrast dark ink on frosted white glass
            text_primary: Color32::from_rgb(15, 23, 42),    // #0F172A
            text_secondary: Color32::from_rgb(51, 65, 85),  // #334155
            text_muted: Color32::from_rgb(82, 98, 122),     // Crisp Slate
            text_accent: Color32::from_rgb(3, 105, 161),    // #0369A1 Deep Ocean
            text_on_cta: Color32::from_rgb(255, 255, 255),

            btn_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 224),
            btn_hover_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 250),
            btn_active_fill: Color32::from_rgba_unmultiplied(226, 235, 248, 245),
            btn_border: Color32::from_rgba_unmultiplied(100, 116, 139, 72),
            btn_hover_border: Color32::from_rgba_unmultiplied(37, 99, 235, 155),
            btn_text: Color32::from_rgb(15, 23, 42),
            btn_disabled_fill: Color32::from_rgba_unmultiplied(226, 232, 240, 145),
            btn_disabled_text: Color32::from_rgb(148, 163, 184),

            cta_fill: Color32::from_rgb(37, 99, 235),       // #2563EB Royal Sapphire
            cta_hover_fill: Color32::from_rgb(29, 78, 216), // #1D4ED8
            cta_active_fill: Color32::from_rgb(30, 64, 175),
            cta_border: Color32::from_rgba_unmultiplied(147, 197, 253, 190),

            switch_on_fill: Color32::from_rgb(37, 99, 235),
            switch_off_fill: Color32::from_rgba_unmultiplied(203, 213, 225, 215),
            switch_off_border: Color32::from_rgba_unmultiplied(100, 116, 139, 85),
            switch_knob: Color32::from_rgb(255, 255, 255),

            badge_fill: Color32::from_rgba_unmultiplied(14, 165, 233, 26),
            badge_border: Color32::from_rgba_unmultiplied(2, 132, 199, 95),
            badge_text: Color32::from_rgb(3, 105, 161),

            success_text: Color32::from_rgb(4, 120, 87),
            danger_text: Color32::from_rgb(185, 28, 28),
        }
    }

    /// Smoked Obsidian / Midnight Black Glass with crisp ice-white typography
    pub fn black_glass() -> Self {
        Self {
            is_white: false,
            backdrop_fill: Color32::from_rgba_unmultiplied(10, 14, 24, 184),
            orb_primary: Color32::from_rgba_unmultiplied(14, 165, 233, 30),
            orb_secondary: Color32::from_rgba_unmultiplied(139, 92, 246, 24),
            orb_tertiary: Color32::from_rgba_unmultiplied(16, 185, 129, 18),

            card_fill: Color32::from_rgba_unmultiplied(22, 30, 48, 174),
            card_border: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
            card_specular: Color32::from_rgba_unmultiplied(255, 255, 255, 76),
            card_shadow: Shadow {
                offset: [0, 8],
                blur: 22,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(0, 0, 0, 105),
            },

            well_fill: Color32::from_rgba_unmultiplied(9, 13, 22, 178),
            well_border: Color32::from_rgba_unmultiplied(255, 255, 255, 26),
            row_alt_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 10),

            // Luminous high-contrast light ink on smoked black glass
            text_primary: Color32::from_rgb(248, 250, 252),   // #F8FAFC Pure Ice White
            text_secondary: Color32::from_rgb(218, 227, 238), // Crisp Silver
            text_muted: Color32::from_rgb(148, 163, 184),     // #94A3B8 Cool Slate
            text_accent: Color32::from_rgb(56, 189, 248),     // #38BDF8 Sky Glow
            text_on_cta: Color32::from_rgb(255, 255, 255),

            btn_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
            btn_hover_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 40),
            btn_active_fill: Color32::from_rgba_unmultiplied(56, 189, 248, 52),
            btn_border: Color32::from_rgba_unmultiplied(255, 255, 255, 46),
            btn_hover_border: Color32::from_rgba_unmultiplied(125, 211, 252, 150),
            btn_text: Color32::from_rgb(241, 245, 249),
            btn_disabled_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 10),
            btn_disabled_text: Color32::from_rgb(100, 116, 139),

            cta_fill: Color32::from_rgb(2, 132, 199),        // #0284C7 Cyan Sapphire
            cta_hover_fill: Color32::from_rgb(14, 165, 233), // #0EA5E9
            cta_active_fill: Color32::from_rgb(3, 105, 161),
            cta_border: Color32::from_rgba_unmultiplied(125, 211, 252, 175),

            switch_on_fill: Color32::from_rgb(14, 165, 233),
            switch_off_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 26),
            switch_off_border: Color32::from_rgba_unmultiplied(255, 255, 255, 48),
            switch_knob: Color32::from_rgb(248, 250, 252),

            badge_fill: Color32::from_rgba_unmultiplied(56, 189, 248, 28),
            badge_border: Color32::from_rgba_unmultiplied(125, 211, 252, 105),
            badge_text: Color32::from_rgb(186, 230, 253),

            success_text: Color32::from_rgb(52, 211, 153),
            danger_text: Color32::from_rgb(248, 113, 113),
        }
    }

    /// Returns `(text_color, fill_color, border_color)` tuned for legibility on the active glass theme
    pub fn category_style(&self, cat: &str) -> (Color32, Color32, Color32) {
        if self.is_white {
            match cat {
                "Images" => (
                    Color32::from_rgb(3, 105, 161),
                    Color32::from_rgba_unmultiplied(14, 165, 233, 28),
                    Color32::from_rgba_unmultiplied(2, 132, 199, 95),
                ),
                "Videos" => (
                    Color32::from_rgb(109, 40, 217),
                    Color32::from_rgba_unmultiplied(139, 92, 246, 26),
                    Color32::from_rgba_unmultiplied(124, 58, 237, 95),
                ),
                "Audio" => (
                    Color32::from_rgb(190, 24, 93),
                    Color32::from_rgba_unmultiplied(236, 72, 153, 24),
                    Color32::from_rgba_unmultiplied(219, 39, 119, 95),
                ),
                "Documents" => (
                    Color32::from_rgb(4, 120, 87),
                    Color32::from_rgba_unmultiplied(16, 185, 129, 26),
                    Color32::from_rgba_unmultiplied(5, 150, 105, 95),
                ),
                "Archives" => (
                    Color32::from_rgb(180, 83, 9),
                    Color32::from_rgba_unmultiplied(245, 158, 11, 28),
                    Color32::from_rgba_unmultiplied(217, 119, 6, 95),
                ),
                "Programs" => (
                    Color32::from_rgb(194, 65, 12),
                    Color32::from_rgba_unmultiplied(249, 115, 22, 26),
                    Color32::from_rgba_unmultiplied(234, 88, 12, 95),
                ),
                "Code" => (
                    Color32::from_rgb(29, 78, 216),
                    Color32::from_rgba_unmultiplied(59, 130, 246, 26),
                    Color32::from_rgba_unmultiplied(37, 99, 235, 95),
                ),
                "Folders" => (
                    Color32::from_rgb(67, 56, 202),
                    Color32::from_rgba_unmultiplied(99, 102, 241, 26),
                    Color32::from_rgba_unmultiplied(79, 70, 229, 95),
                ),
                _ => (
                    Color32::from_rgb(51, 65, 85),
                    Color32::from_rgba_unmultiplied(100, 116, 139, 26),
                    Color32::from_rgba_unmultiplied(71, 85, 105, 90),
                ),
            }
        } else {
            match cat {
                "Images" => (
                    Color32::from_rgb(125, 211, 252),
                    Color32::from_rgba_unmultiplied(14, 165, 233, 32),
                    Color32::from_rgba_unmultiplied(56, 189, 248, 105),
                ),
                "Videos" => (
                    Color32::from_rgb(196, 181, 253),
                    Color32::from_rgba_unmultiplied(139, 92, 246, 32),
                    Color32::from_rgba_unmultiplied(167, 139, 250, 105),
                ),
                "Audio" => (
                    Color32::from_rgb(249, 168, 212),
                    Color32::from_rgba_unmultiplied(236, 72, 153, 30),
                    Color32::from_rgba_unmultiplied(244, 114, 182, 105),
                ),
                "Documents" => (
                    Color32::from_rgb(110, 231, 183),
                    Color32::from_rgba_unmultiplied(16, 185, 129, 30),
                    Color32::from_rgba_unmultiplied(52, 211, 153, 105),
                ),
                "Archives" => (
                    Color32::from_rgb(253, 224, 71),
                    Color32::from_rgba_unmultiplied(245, 158, 11, 30),
                    Color32::from_rgba_unmultiplied(251, 191, 36, 105),
                ),
                "Programs" => (
                    Color32::from_rgb(253, 186, 116),
                    Color32::from_rgba_unmultiplied(249, 115, 22, 30),
                    Color32::from_rgba_unmultiplied(251, 146, 60, 105),
                ),
                "Code" => (
                    Color32::from_rgb(147, 197, 253),
                    Color32::from_rgba_unmultiplied(59, 130, 246, 32),
                    Color32::from_rgba_unmultiplied(96, 165, 250, 105),
                ),
                "Folders" => (
                    Color32::from_rgb(165, 180, 252),
                    Color32::from_rgba_unmultiplied(99, 102, 241, 32),
                    Color32::from_rgba_unmultiplied(129, 140, 248, 105),
                ),
                _ => (
                    Color32::from_rgb(226, 232, 240),
                    Color32::from_rgba_unmultiplied(148, 163, 184, 28),
                    Color32::from_rgba_unmultiplied(148, 163, 184, 95),
                ),
            }
        }
    }
}

pub fn semibold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn regular_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn mono_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Loads crisp native Windows 11 Segoe UI, Segoe UI Semibold, and Consolas fonts
pub fn install_windows_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut loaded_semibold = false;

    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert(
            "segoeui".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "segoeui".to_owned());
        }
    }

    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\seguisb.ttf") {
        fonts.font_data.insert(
            "seguisb".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        fonts
            .families
            .insert(FontFamily::Name("semibold".into()), vec!["seguisb".to_owned()]);
        loaded_semibold = true;
    }

    if !loaded_semibold {
        let fallback = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(FontFamily::Name("semibold".into()), fallback);
    }

    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts.font_data.insert(
            "consola".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
            fam.insert(0, "consola".to_owned());
        }
    }

    ctx.set_fonts(fonts);
}

pub fn apply_egui_visuals(ctx: &egui::Context, theme: GlassTheme) {
    let p = GlassPalette::for_theme(theme);
    let mut visuals = match theme {
        GlassTheme::WhiteGlass => egui::Visuals::light(),
        GlassTheme::BlackGlass => egui::Visuals::dark(),
    };

    visuals.override_text_color = Some(p.text_primary);
    visuals.window_fill = p.card_fill;
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.faint_bg_color = p.row_alt_fill;
    visuals.extreme_bg_color = p.well_fill;

    visuals.widgets.noninteractive.bg_fill = p.well_fill;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.card_border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);

    visuals.widgets.inactive.bg_fill = p.btn_fill;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.btn_border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.btn_text);

    visuals.widgets.hovered.bg_fill = p.btn_hover_fill;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.btn_hover_border);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);

    visuals.widgets.active.bg_fill = p.btn_active_fill;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.btn_hover_border);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.scroll.bar_width = 7.0;
    style.visuals = visuals;
    ctx.set_style(style);
}

/// Paints soft ambient glass refraction orbs behind all frosted cards
pub fn paint_ambient_glass_backdrop(ui: &Ui, rect: Rect, p: &GlassPalette) {
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::ZERO, p.backdrop_fill);

    // Layered soft circles to simulate ambient light refraction through frosted glass
    let top_left = Pos2::new(rect.left() + 90.0, rect.top() + 55.0);
    for (r, alpha_div) in [(220.0_f32, 3_u8), (150.0_f32, 2_u8), (85.0_f32, 1_u8)] {
        let c = scale_alpha(p.orb_primary, alpha_div);
        painter.circle_filled(top_left, r, c);
    }

    let top_right = Pos2::new(rect.right() - 80.0, rect.top() + 110.0);
    for (r, alpha_div) in [(210.0_f32, 3_u8), (140.0_f32, 2_u8)] {
        let c = scale_alpha(p.orb_secondary, alpha_div);
        painter.circle_filled(top_right, r, c);
    }

    let bottom_right = Pos2::new(rect.right() - 140.0, rect.bottom() - 70.0);
    for (r, alpha_div) in [(230.0_f32, 3_u8), (145.0_f32, 2_u8)] {
        let c = scale_alpha(p.orb_tertiary, alpha_div);
        painter.circle_filled(bottom_right, r, c);
    }
}

fn scale_alpha(c: Color32, div: u8) -> Color32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, a / div.max(1))
}

/// Renders a frosted glass card with elevation shadow, crisp hairline border, and top specular rim highlight
pub fn glass_card<R>(
    ui: &mut Ui,
    p: &GlassPalette,
    inner_fn: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let resp = Frame::new()
        .fill(p.card_fill)
        .stroke(Stroke::new(1.0_f32, p.card_border))
        .shadow(p.card_shadow)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::symmetric(18, 15))
        .show(ui, inner_fn);

    // Paint subtle top specular light edge across the card's upper rim
    let r = resp.response.rect;
    if r.width() > 36.0 {
        ui.painter().line_segment(
            [
                Pos2::new(r.left() + 16.0, r.top() + 0.75),
                Pos2::new(r.right() - 16.0, r.top() + 0.75),
            ],
            Stroke::new(1.0_f32, p.card_specular),
        );
    }
    resp
}

/// Custom secondary frosted glass pill/rounded button with proper typography & contrast
pub fn glass_button(
    ui: &mut Ui,
    p: &GlassPalette,
    label: &str,
    min_size: Vec2,
    enabled: bool,
) -> Response {
    let font = semibold_font(12.5);
    let text_galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.btn_text);
    let desired = Vec2::new(
        (text_galley.size().x + 26.0).max(min_size.x),
        min_size.y.max(34.0),
    );

    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(desired, sense);

    if ui.is_rect_visible(rect) {
        if enabled && resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        let (fill, border, text_col) = if !enabled {
            (p.btn_disabled_fill, p.card_border, p.btn_disabled_text)
        } else if resp.is_pointer_button_down_on() {
            (p.btn_active_fill, p.btn_hover_border, p.text_primary)
        } else if resp.hovered() {
            (p.btn_hover_fill, p.btn_hover_border, p.text_primary)
        } else {
            (p.btn_fill, p.btn_border, p.btn_text)
        };

        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(10),
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );

        // Specular top sheen on active/enabled buttons
        if enabled {
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 10.0, rect.top() + 1.0),
                    Pos2::new(rect.right() - 10.0, rect.top() + 1.0),
                ],
                Stroke::new(1.0_f32, p.card_specular),
            );
        }

        painter.text(rect.center(), Align2::CENTER_CENTER, label, font, text_col);
    }

    resp
}

/// Primary vibrant CTA button ("Clean & Sort Now")
pub fn primary_glass_cta(
    ui: &mut Ui,
    p: &GlassPalette,
    label: &str,
    min_size: Vec2,
    enabled: bool,
) -> Response {
    let font = semibold_font(13.5);
    let text_galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.text_on_cta);
    let desired = Vec2::new(
        (text_galley.size().x + 34.0).max(min_size.x),
        min_size.y.max(38.0),
    );

    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(desired, sense);

    if ui.is_rect_visible(rect) {
        if enabled && resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        let (fill, border, text_col) = if !enabled {
            (p.btn_disabled_fill, p.card_border, p.btn_disabled_text)
        } else if resp.is_pointer_button_down_on() {
            (p.cta_active_fill, p.cta_border, p.text_on_cta)
        } else if resp.hovered() {
            (p.cta_hover_fill, p.cta_border, p.text_on_cta)
        } else {
            (p.cta_fill, p.cta_border, p.text_on_cta)
        };

        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(11),
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );

        if enabled {
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 11.0, rect.top() + 1.0),
                    Pos2::new(rect.right() - 11.0, rect.top() + 1.0),
                ],
                Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 130),
                ),
            );
        }

        painter.text(rect.center(), Align2::CENTER_CENTER, label, font, text_col);
    }

    resp
}

/// Modern iOS / Windows 11 Fluent pill toggle switch with crisp label
pub fn glass_toggle_switch(ui: &mut Ui, p: &GlassPalette, on: &mut bool, label: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let switch_size = Vec2::new(38.0, 21.0);
        let (rect, resp) = ui.allocate_exact_size(switch_size, Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            *on = !*on;
            changed = true;
        }

        let anim = ui.ctx().animate_bool_responsive(resp.id, *on);
        let painter = ui.painter();
        let radius = rect.height() * 0.5;

        let track_fill = lerp_color(p.switch_off_fill, p.switch_on_fill, anim);
        let border_col = if *on {
            p.cta_border
        } else {
            p.switch_off_border
        };

        painter.rect(
            rect,
            CornerRadius::same(radius as u8),
            track_fill,
            Stroke::new(1.0_f32, border_col),
            StrokeKind::Inside,
        );

        let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), anim);
        let knob_center = Pos2::new(knob_x, rect.center().y);
        painter.circle_filled(knob_center, radius - 3.2, p.switch_knob);

        let lbl_resp = ui.add(
            egui::Label::new(
                egui::RichText::new(label)
                    .font(regular_font(12.5))
                    .color(p.text_secondary),
            )
            .sense(Sense::click()),
        );
        if lbl_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if lbl_resp.clicked() {
            *on = !*on;
            changed = true;
        }
    });
    changed
}

/// Segmented White Glass / Black Glass switcher pill in the header
pub fn segmented_theme_switcher(
    ui: &mut Ui,
    p: &GlassPalette,
    current: &mut GlassTheme,
) -> bool {
    let mut changed = false;
    Frame::new()
        .fill(p.well_fill)
        .stroke(Stroke::new(1.0_f32, p.well_border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
            ui.horizontal(|ui| {
                for (theme_opt, title) in [
                    (GlassTheme::WhiteGlass, "White Glass"),
                    (GlassTheme::BlackGlass, "Black Glass"),
                ] {
                    let selected = *current == theme_opt;
                    let font = semibold_font(12.0);
                    let galley =
                        ui.painter()
                            .layout_no_wrap(title.to_owned(), font.clone(), p.text_primary);
                    let size = Vec2::new(galley.size().x + 22.0, 27.0);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());

                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() && !selected {
                        *current = theme_opt;
                        changed = true;
                    }

                    let painter = ui.painter();
                    if selected {
                        let active_fill = if p.is_white {
                            Color32::from_rgb(255, 255, 255)
                        } else {
                            Color32::from_rgba_unmultiplied(56, 189, 248, 42)
                        };
                        let active_border = if p.is_white {
                            Color32::from_rgba_unmultiplied(15, 23, 42, 28)
                        } else {
                            Color32::from_rgba_unmultiplied(125, 211, 252, 130)
                        };
                        painter.rect(
                            rect,
                            CornerRadius::same(9),
                            active_fill,
                            Stroke::new(1.0_f32, active_border),
                            StrokeKind::Inside,
                        );
                    } else if resp.hovered() {
                        painter.rect_filled(rect, CornerRadius::same(9), p.btn_hover_fill);
                    }

                    let text_col = if selected {
                        if p.is_white {
                            p.text_primary
                        } else {
                            Color32::from_rgb(186, 230, 253)
                        }
                    } else {
                        p.text_muted
                    };

                    // Small circular glass indicator dot next to theme label
                    let dot_center = Pos2::new(rect.left() + 11.0, rect.center().y);
                    let dot_col = match theme_opt {
                        GlassTheme::WhiteGlass => Color32::from_rgb(248, 250, 252),
                        GlassTheme::BlackGlass => Color32::from_rgb(15, 23, 42),
                    };
                    let dot_ring = if p.is_white {
                        Color32::from_rgba_unmultiplied(15, 23, 42, 80)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 140)
                    };
                    painter.circle(dot_center, 4.0, dot_col, Stroke::new(1.0_f32, dot_ring));

                    painter.text(
                        Pos2::new(rect.center().x + 5.0, rect.center().y),
                        Align2::CENTER_CENTER,
                        title,
                        font,
                        text_col,
                    );
                }
            });
        });
    changed
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let [ar, ag, ab, aa] = a.to_srgba_unmultiplied();
    let [br, bg, bb, ba] = b.to_srgba_unmultiplied();
    let mix = |x: u8, y: u8| -> u8 {
        ((x as f32) + ((y as f32) - (x as f32)) * t.clamp(0.0, 1.0)).round() as u8
    };
    Color32::from_rgba_unmultiplied(mix(ar, br), mix(ag, bg), mix(ab, bb), mix(aa, ba))
}
