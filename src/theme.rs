use crate::config::GlassTheme;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Margin, Pos2, Rect, Response, Sense, Shadow, Stroke, StrokeKind, Ui, Vec2,
};
use std::f32::consts::TAU;
use std::fs;
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct GlassPalette {
    pub is_white: bool,
    pub backdrop_fill: Color32,
    pub ambient_glow: Color32,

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
    pub accent: Color32,
    pub accent_soft_fill: Color32,
    pub accent_border: Color32,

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
    pub cta_text: Color32,

    pub switch_on_fill: Color32,
    pub switch_off_fill: Color32,
    pub switch_off_border: Color32,
    pub switch_knob: Color32,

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

    /// Minimal Frosted Daylight White Glass
    pub fn white_glass() -> Self {
        Self {
            is_white: true,
            backdrop_fill: Color32::from_rgba_unmultiplied(245, 246, 248, 196),
            ambient_glow: Color32::from_rgba_unmultiplied(245, 158, 11, 18),

            card_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 214),
            card_border: Color32::from_rgba_unmultiplied(24, 24, 27, 20),
            card_specular: Color32::from_rgba_unmultiplied(255, 255, 255, 250),
            card_shadow: Shadow {
                offset: [0, 4],
                blur: 14,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(15, 23, 42, 14),
            },

            well_fill: Color32::from_rgba_unmultiplied(240, 242, 245, 210),
            well_border: Color32::from_rgba_unmultiplied(24, 24, 27, 20),
            row_alt_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 150),

            text_primary: Color32::from_rgb(17, 24, 39),    // #111827 Crisp Charcoal
            text_secondary: Color32::from_rgb(63, 63, 70),  // #3F3F46 Zinc 700
            text_muted: Color32::from_rgb(113, 113, 122),   // #71717A Zinc 500
            accent: Color32::from_rgb(180, 83, 9),          // #B45309 Deep Honey Amber
            accent_soft_fill: Color32::from_rgba_unmultiplied(245, 158, 11, 26),
            accent_border: Color32::from_rgba_unmultiplied(217, 119, 6, 90),

            btn_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 228),
            btn_hover_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 255),
            btn_active_fill: Color32::from_rgba_unmultiplied(228, 228, 231, 240),
            btn_border: Color32::from_rgba_unmultiplied(24, 24, 27, 30),
            btn_hover_border: Color32::from_rgba_unmultiplied(24, 24, 27, 75),
            btn_text: Color32::from_rgb(24, 24, 27),
            btn_disabled_fill: Color32::from_rgba_unmultiplied(228, 228, 231, 130),
            btn_disabled_text: Color32::from_rgb(161, 161, 170),

            cta_fill: Color32::from_rgb(24, 24, 27),        // #18181B Minimal Obsidian Pill
            cta_hover_fill: Color32::from_rgb(39, 39, 42),  // #27272A
            cta_active_fill: Color32::from_rgb(9, 9, 11),
            cta_border: Color32::from_rgba_unmultiplied(245, 158, 11, 140),
            cta_text: Color32::from_rgb(255, 255, 255),

            switch_on_fill: Color32::from_rgb(217, 119, 6),
            switch_off_fill: Color32::from_rgba_unmultiplied(212, 212, 216, 220),
            switch_off_border: Color32::from_rgba_unmultiplied(24, 24, 27, 35),
            switch_knob: Color32::from_rgb(255, 255, 255),

            success_text: Color32::from_rgb(5, 150, 105),
            danger_text: Color32::from_rgb(220, 38, 38),
        }
    }

    /// True Minimal Smoked Black Glass (Neutral Obsidian — zero blue wash!)
    pub fn black_glass() -> Self {
        Self {
            is_white: false,
            backdrop_fill: Color32::from_rgba_unmultiplied(9, 9, 11, 200),
            ambient_glow: Color32::from_rgba_unmultiplied(245, 158, 11, 14),

            card_fill: Color32::from_rgba_unmultiplied(20, 20, 23, 188),
            card_border: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
            card_specular: Color32::from_rgba_unmultiplied(255, 255, 255, 46),
            card_shadow: Shadow {
                offset: [0, 8],
                blur: 20,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(0, 0, 0, 130),
            },

            well_fill: Color32::from_rgba_unmultiplied(11, 11, 13, 205),
            well_border: Color32::from_rgba_unmultiplied(255, 255, 255, 16),
            row_alt_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 8),

            text_primary: Color32::from_rgb(250, 250, 250),   // #FAFAFA Crisp Pure White
            text_secondary: Color32::from_rgb(212, 212, 216), // #D4D4D8 Zinc 300
            text_muted: Color32::from_rgb(142, 142, 152),     // Neutral Zinc 400
            accent: Color32::from_rgb(251, 191, 36),          // #FBBF24 Warm Honey Gold
            accent_soft_fill: Color32::from_rgba_unmultiplied(245, 158, 11, 24),
            accent_border: Color32::from_rgba_unmultiplied(251, 191, 36, 90),

            btn_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 16),
            btn_hover_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 30),
            btn_active_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 42),
            btn_border: Color32::from_rgba_unmultiplied(255, 255, 255, 28),
            btn_hover_border: Color32::from_rgba_unmultiplied(255, 255, 255, 68),
            btn_text: Color32::from_rgb(244, 244, 245),
            btn_disabled_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 8),
            btn_disabled_text: Color32::from_rgb(95, 95, 105),

            cta_fill: Color32::from_rgb(245, 158, 11),        // #F59E0B Bee Honey Gold
            cta_hover_fill: Color32::from_rgb(251, 191, 36),  // #FBBF24
            cta_active_fill: Color32::from_rgb(217, 119, 6),
            cta_border: Color32::from_rgba_unmultiplied(254, 243, 199, 170),
            cta_text: Color32::from_rgb(10, 10, 12),          // Crisp Obsidian Ink on Gold!

            switch_on_fill: Color32::from_rgb(245, 158, 11),
            switch_off_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
            switch_off_border: Color32::from_rgba_unmultiplied(255, 255, 255, 36),
            switch_knob: Color32::from_rgb(250, 250, 250),

            success_text: Color32::from_rgb(52, 211, 153),
            danger_text: Color32::from_rgb(248, 113, 113),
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
    style.spacing.scroll.bar_width = 6.0;
    style.visuals = visuals;
    ctx.set_style(style);
}

pub fn paint_minimal_glass_backdrop(ui: &Ui, rect: Rect, p: &GlassPalette) {
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::ZERO, p.backdrop_fill);

    // Subtle warm honey ambient corner glow (very minimal, keeps glass neutral)
    let glow_pos = Pos2::new(rect.left() + 70.0, rect.top() + 36.0);
    for (r, div) in [(180.0_f32, 3_u8), (110.0_f32, 2_u8)] {
        let [cr, cg, cb, ca] = p.ambient_glow.to_srgba_unmultiplied();
        painter.circle_filled(
            glow_pos,
            r,
            Color32::from_rgba_unmultiplied(cr, cg, cb, ca / div),
        );
    }
}

/// Paints the custom BeeCleaner hexagon-bee emblem
pub fn paint_bee_logo(ui: &mut Ui, size: f32, p: &GlassPalette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    let c = rect.center();
    let r = size * 0.46;

    // Rounded obsidian/amber badge base
    let bg = if p.is_white {
        Color32::from_rgb(24, 24, 27)
    } else {
        Color32::from_rgba_unmultiplied(245, 158, 11, 32)
    };
    let border = Color32::from_rgba_unmultiplied(251, 191, 36, 150);
    painter.rect(
        rect,
        CornerRadius::same(10),
        bg,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );

    // Honeycomb hexagon outline
    let hex: Vec<Pos2> = (0..6)
        .map(|i| {
            let angle = (i as f32) * (TAU / 6.0) - (TAU / 4.0);
            Pos2::new(c.x + r * 0.72 * angle.cos(), c.y + r * 0.72 * angle.sin())
        })
        .collect();
    painter.add(egui::Shape::closed_line(
        hex,
        Stroke::new(1.5_f32, Color32::from_rgb(251, 191, 36)),
    ));

    // Minimalist geometric bee core + stripes
    painter.circle_filled(c, r * 0.30, Color32::from_rgb(251, 191, 36));
    painter.line_segment(
        [
            Pos2::new(c.x - r * 0.22, c.y),
            Pos2::new(c.x + r * 0.22, c.y),
        ],
        Stroke::new(1.6_f32, Color32::from_rgb(15, 15, 18)),
    );
}

/// Minimal icon-only Sun / Crescent Moon glass button (ZERO text labels!)
pub fn sun_moon_icon_toggle(ui: &mut Ui, p: &GlassPalette, theme: &mut GlassTheme) -> bool {
    let size = Vec2::splat(34.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let clicked = resp.clicked();
    if clicked {
        *theme = match *theme {
            GlassTheme::WhiteGlass => GlassTheme::BlackGlass,
            GlassTheme::BlackGlass => GlassTheme::WhiteGlass,
        };
    }

    if ui.is_rect_visible(rect) {
        let fill = if resp.is_pointer_button_down_on() {
            p.btn_active_fill
        } else if resp.hovered() {
            p.btn_hover_fill
        } else {
            p.btn_fill
        };
        let border = if resp.hovered() {
            p.btn_hover_border
        } else {
            p.btn_border
        };

        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(17),
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );

        let c = rect.center();
        match *theme {
            GlassTheme::BlackGlass => {
                // Currently Night -> show crisp Sun icon (or night moon? Let's draw Sun to switch to light, or Moon representing current mode?
                // Wait: showing Sun in WhiteGlass and Crescent Moon in BlackGlass — or Sun/Moon toggle!
                // Let's draw a crisp Crescent Moon for BlackGlass (Night) and crisp Sun for WhiteGlass (Day) so the active symbol immediately reflects Night vs Sun!
                paint_crescent_moon(painter, c, fill, Color32::from_rgb(251, 191, 36));
            }
            GlassTheme::WhiteGlass => {
                paint_sun_symbol(painter, c, Color32::from_rgb(217, 119, 6));
            }
        }
    }

    clicked
}

fn paint_sun_symbol(painter: &egui::Painter, c: Pos2, col: Color32) {
    painter.circle_filled(c, 4.2, col);
    for i in 0..8 {
        let a = (i as f32) * (TAU / 8.0);
        let p1 = Pos2::new(c.x + 6.4 * a.cos(), c.y + 6.4 * a.sin());
        let p2 = Pos2::new(c.x + 8.6 * a.cos(), c.y + 8.6 * a.sin());
        painter.line_segment([p1, p2], Stroke::new(1.5_f32, col));
    }
}

fn paint_crescent_moon(painter: &egui::Painter, c: Pos2, mask_bg: Color32, col: Color32) {
    painter.circle_filled(c, 6.6, col);
    // Cut out an offset circle using the button's background color to form a clean crescent
    let mask_col = if mask_bg.a() < 200 {
        Color32::from_rgb(24, 24, 28)
    } else {
        mask_bg
    };
    painter.circle_filled(Pos2::new(c.x + 2.9, c.y - 2.3), 5.6, mask_col);
}

pub fn glass_card<R>(
    ui: &mut Ui,
    p: &GlassPalette,
    inner_fn: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let resp = Frame::new()
        .fill(p.card_fill)
        .stroke(Stroke::new(1.0_f32, p.card_border))
        .shadow(p.card_shadow)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(16, 13))
        .show(ui, inner_fn);

    let r = resp.response.rect;
    if r.width() > 32.0 {
        ui.painter().line_segment(
            [
                Pos2::new(r.left() + 14.0, r.top() + 0.75),
                Pos2::new(r.right() - 14.0, r.top() + 0.75),
            ],
            Stroke::new(1.0_f32, p.card_specular),
        );
    }
    resp
}

pub fn glass_button(
    ui: &mut Ui,
    p: &GlassPalette,
    label: &str,
    min_size: Vec2,
    enabled: bool,
) -> Response {
    let font = semibold_font(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.btn_text);
    let desired = Vec2::new(
        (galley.size().x + 22.0).max(min_size.x),
        min_size.y.max(31.0),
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

        ui.painter().rect(
            rect,
            CornerRadius::same(9),
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font, text_col);
    }

    resp
}

pub fn primary_glass_cta(
    ui: &mut Ui,
    p: &GlassPalette,
    label: &str,
    min_size: Vec2,
    enabled: bool,
) -> Response {
    let font = semibold_font(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.cta_text);
    let desired = Vec2::new(
        (galley.size().x + 28.0).max(min_size.x),
        min_size.y.max(35.0),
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
            (p.cta_active_fill, p.cta_border, p.cta_text)
        } else if resp.hovered() {
            (p.cta_hover_fill, p.cta_border, p.cta_text)
        } else {
            (p.cta_fill, p.cta_border, p.cta_text)
        };

        ui.painter().rect(
            rect,
            CornerRadius::same(10),
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font, text_col);
    }

    resp
}

pub fn glass_toggle_switch(ui: &mut Ui, p: &GlassPalette, on: &mut bool, label: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let switch_size = Vec2::new(34.0, 19.0);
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
            p.accent_border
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
        painter.circle_filled(
            Pos2::new(knob_x, rect.center().y),
            radius - 3.0,
            p.switch_knob,
        );

        let lbl = ui.add(
            egui::Label::new(
                egui::RichText::new(label)
                    .font(regular_font(12.0))
                    .color(p.text_secondary),
            )
            .sense(Sense::click()),
        );
        if lbl.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if lbl.clicked() {
            *on = !*on;
            changed = true;
        }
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
