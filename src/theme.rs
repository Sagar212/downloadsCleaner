use crate::config::GlassTheme;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Id,
    Margin, Pos2, Rect, Response, Sense, Shadow, Stroke, StrokeKind, Ui, Vec2,
};
use std::f32::consts::TAU;
use std::fs;
use std::sync::Arc;

/// Fluent motion duration (170 ms — right inside the 150–200 ms Windows 11 Fluent motion spec).
pub const FLUENT_ANIM_SECS: f32 = 0.17;

/// Four-layer Windows 11 Fluent Material Design palette + iOS Storage Segment colors.
#[derive(Clone, Copy)]
pub struct FluentPalette {
    pub is_light: bool,

    // Layer 1: Mica (Main window canvas)
    pub mica_bg: Color32,
    pub divider: Color32,

    // Layer 2: Acrylic (Floating panels, nav sidebar, overlays)
    pub acrylic_fill: Color32,
    pub acrylic_border: Color32,
    pub acrylic_highlight: Color32,
    pub acrylic_shadow: Shadow,

    // Layer 3: Frosted Glass (Cards & secondary surfaces, 12px radius)
    pub frosted_fill: Color32,
    pub frosted_hover_fill: Color32,
    pub frosted_border: Color32,
    pub frosted_hover_border: Color32,
    pub frosted_shadow: Shadow,

    // Layer 4: Solid Surface (Buttons, inputs, compact data tables)
    pub solid_fill: Color32,
    pub solid_hover_fill: Color32,
    pub solid_active_fill: Color32,
    pub solid_border: Color32,
    pub solid_hover_border: Color32,
    pub solid_disabled_fill: Color32,
    pub solid_disabled_text: Color32,

    pub table_bg: Color32,
    pub table_header_bg: Color32,
    pub table_row_alt: Color32,
    pub table_row_hover: Color32,
    pub table_border: Color32,

    // Typography
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,

    // Honey Gold Accent (used sparingly)
    pub accent: Color32,
    pub accent_text: Color32,
    pub accent_subtle_fill: Color32,
    pub accent_subtle_border: Color32,

    // Primary CTA button
    pub cta_fill: Color32,
    pub cta_hover_fill: Color32,
    pub cta_active_fill: Color32,
    pub cta_text: Color32,

    // Switches & Status semantics
    pub track_off: Color32,
    pub track_border: Color32,
    pub knob_col: Color32,
    pub success: Color32,
    pub danger: Color32,

    // iOS-style Segmented Drive Storage Bar Palette
    pub seg_apps: Color32,
    pub seg_videos: Color32,
    pub seg_audio: Color32,
    pub seg_photos: Color32,
    pub seg_docs: Color32,
    pub seg_system: Color32,
    pub seg_track: Color32,
}

impl FluentPalette {
    pub fn for_theme(theme: GlassTheme) -> Self {
        match theme {
            GlassTheme::WhiteGlass => Self::fluent_light(),
            GlassTheme::BlackGlass => Self::fluent_dark(),
        }
    }

    pub fn fluent_dark() -> Self {
        Self {
            is_light: false,

            mica_bg: Color32::from_rgba_unmultiplied(22, 22, 25, 156),
            divider: Color32::from_rgba_unmultiplied(255, 255, 255, 16),

            acrylic_fill: Color32::from_rgba_unmultiplied(30, 30, 34, 206),
            acrylic_border: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            acrylic_highlight: Color32::from_rgba_unmultiplied(255, 255, 255, 28),
            acrylic_shadow: Shadow {
                offset: [0, 6],
                blur: 16,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(0, 0, 0, 95),
            },

            frosted_fill: Color32::from_rgba_unmultiplied(38, 38, 43, 178),
            frosted_hover_fill: Color32::from_rgba_unmultiplied(48, 48, 55, 204),
            frosted_border: Color32::from_rgba_unmultiplied(255, 255, 255, 17),
            frosted_hover_border: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
            frosted_shadow: Shadow {
                offset: [0, 3],
                blur: 10,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(0, 0, 0, 65),
            },

            solid_fill: Color32::from_rgb(45, 45, 50),
            solid_hover_fill: Color32::from_rgb(58, 58, 65),
            solid_active_fill: Color32::from_rgb(36, 36, 40),
            solid_border: Color32::from_rgba_unmultiplied(255, 255, 255, 24),
            solid_hover_border: Color32::from_rgba_unmultiplied(255, 255, 255, 48),
            solid_disabled_fill: Color32::from_rgba_unmultiplied(45, 45, 50, 110),
            solid_disabled_text: Color32::from_rgb(108, 108, 118),

            table_bg: Color32::from_rgb(26, 26, 30),
            table_header_bg: Color32::from_rgb(33, 33, 38),
            table_row_alt: Color32::from_rgba_unmultiplied(255, 255, 255, 7),
            table_row_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 16),
            table_border: Color32::from_rgba_unmultiplied(255, 255, 255, 18),

            text_primary: Color32::from_rgb(248, 248, 250),
            text_secondary: Color32::from_rgb(200, 200, 208),
            text_muted: Color32::from_rgb(142, 142, 152),

            accent: Color32::from_rgb(245, 158, 11),
            accent_text: Color32::from_rgb(251, 191, 36),
            accent_subtle_fill: Color32::from_rgba_unmultiplied(245, 158, 11, 26),
            accent_subtle_border: Color32::from_rgba_unmultiplied(251, 191, 36, 72),

            cta_fill: Color32::from_rgb(245, 158, 11),
            cta_hover_fill: Color32::from_rgb(251, 191, 36),
            cta_active_fill: Color32::from_rgb(217, 119, 6),
            cta_text: Color32::from_rgb(15, 15, 18),

            track_off: Color32::from_rgb(52, 52, 58),
            track_border: Color32::from_rgba_unmultiplied(255, 255, 255, 42),
            knob_col: Color32::from_rgb(250, 250, 252),
            success: Color32::from_rgb(52, 211, 153),
            danger: Color32::from_rgb(248, 113, 113),

            // iOS Storage Category Palette (Dark Mica)
            seg_apps: Color32::from_rgb(59, 130, 246),   // #3B82F6 Electric Blue (Apps)
            seg_videos: Color32::from_rgb(168, 85, 247), // #A855F7 Vivid Purple (Videos)
            seg_audio: Color32::from_rgb(244, 63, 94),   // #F43F5E Rose Pink (Music)
            seg_photos: Color32::from_rgb(16, 185, 129), // #10B981 Emerald (Photos)
            seg_docs: Color32::from_rgb(245, 158, 11),   // #F59E0B Honey Amber (Docs & Archives)
            seg_system: Color32::from_rgb(100, 116, 139),// #64748B Cool Slate (System & Other)
            seg_track: Color32::from_rgb(24, 24, 28),
        }
    }

    pub fn fluent_light() -> Self {
        Self {
            is_light: true,

            mica_bg: Color32::from_rgba_unmultiplied(243, 243, 246, 174),
            divider: Color32::from_rgba_unmultiplied(0, 0, 0, 16),

            acrylic_fill: Color32::from_rgba_unmultiplied(250, 250, 252, 216),
            acrylic_border: Color32::from_rgba_unmultiplied(0, 0, 0, 16),
            acrylic_highlight: Color32::from_rgba_unmultiplied(255, 255, 255, 245),
            acrylic_shadow: Shadow {
                offset: [0, 4],
                blur: 12,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(15, 23, 42, 12),
            },

            frosted_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 212),
            frosted_hover_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 248),
            frosted_border: Color32::from_rgba_unmultiplied(0, 0, 0, 15),
            frosted_hover_border: Color32::from_rgba_unmultiplied(0, 0, 0, 28),
            frosted_shadow: Shadow {
                offset: [0, 2],
                blur: 8,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(15, 23, 42, 10),
            },

            solid_fill: Color32::from_rgb(255, 255, 255),
            solid_hover_fill: Color32::from_rgb(244, 244, 248),
            solid_active_fill: Color32::from_rgb(235, 235, 240),
            solid_border: Color32::from_rgba_unmultiplied(0, 0, 0, 22),
            solid_hover_border: Color32::from_rgba_unmultiplied(0, 0, 0, 44),
            solid_disabled_fill: Color32::from_rgba_unmultiplied(235, 235, 240, 150),
            solid_disabled_text: Color32::from_rgb(156, 156, 166),

            table_bg: Color32::from_rgb(255, 255, 255),
            table_header_bg: Color32::from_rgb(245, 246, 248),
            table_row_alt: Color32::from_rgba_unmultiplied(0, 0, 0, 5),
            table_row_hover: Color32::from_rgba_unmultiplied(0, 0, 0, 12),
            table_border: Color32::from_rgba_unmultiplied(0, 0, 0, 16),

            text_primary: Color32::from_rgb(20, 20, 24),
            text_secondary: Color32::from_rgb(72, 72, 82),
            text_muted: Color32::from_rgb(116, 116, 128),

            accent: Color32::from_rgb(217, 119, 6),
            accent_text: Color32::from_rgb(180, 83, 9),
            accent_subtle_fill: Color32::from_rgba_unmultiplied(245, 158, 11, 24),
            accent_subtle_border: Color32::from_rgba_unmultiplied(217, 119, 6, 75),

            cta_fill: Color32::from_rgb(194, 100, 8),
            cta_hover_fill: Color32::from_rgb(217, 119, 6),
            cta_active_fill: Color32::from_rgb(161, 78, 7),
            cta_text: Color32::from_rgb(255, 255, 255),

            track_off: Color32::from_rgb(212, 212, 218),
            track_border: Color32::from_rgba_unmultiplied(0, 0, 0, 34),
            knob_col: Color32::from_rgb(255, 255, 255),
            success: Color32::from_rgb(5, 150, 105),
            danger: Color32::from_rgb(220, 38, 38),

            // iOS Storage Category Palette (Light Mica)
            seg_apps: Color32::from_rgb(37, 99, 235),    // #2563EB Crisp Royal Blue
            seg_videos: Color32::from_rgb(147, 51, 234), // #9333EA Vivid Violet
            seg_audio: Color32::from_rgb(225, 29, 72),   // #E11D48 Crimson Rose
            seg_photos: Color32::from_rgb(5, 150, 105),  // #059669 Deep Emerald
            seg_docs: Color32::from_rgb(217, 119, 6),    // #D97706 Honey Amber
            seg_system: Color32::from_rgb(148, 163, 184),// #94A3B8 Soft Slate
            seg_track: Color32::from_rgb(229, 231, 235),
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// TYPOGRAPHY: Segoe UI Variable + Semibold + Bold + Consolas
// ─────────────────────────────────────────────────────────────────────────────

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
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

    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert(
            "segoeui".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "segoeui".to_owned());
        }
    }
    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\SegUIVar.ttf") {
        fonts.font_data.insert(
            "segoeuivar".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "segoeuivar".to_owned());
        }
    }

    let prop_fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\seguisb.ttf") {
        fonts.font_data.insert(
            "seguisb".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        let mut chain = vec!["seguisb".to_owned()];
        chain.extend(prop_fallback.clone());
        fonts
            .families
            .insert(FontFamily::Name("semibold".into()), chain);
    } else {
        fonts
            .families
            .insert(FontFamily::Name("semibold".into()), prop_fallback.clone());
    }

    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\segoeuib.ttf") {
        fonts.font_data.insert(
            "segoeuib".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        let mut chain = vec!["segoeuib".to_owned()];
        chain.extend(prop_fallback.clone());
        fonts
            .families
            .insert(FontFamily::Name("bold".into()), chain);
    } else {
        let sb = fonts
            .families
            .get(&FontFamily::Name("semibold".into()))
            .cloned()
            .unwrap_or(prop_fallback);
        fonts.families.insert(FontFamily::Name("bold".into()), sb);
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
    let p = FluentPalette::for_theme(theme);
    let mut visuals = match theme {
        GlassTheme::WhiteGlass => egui::Visuals::light(),
        GlassTheme::BlackGlass => egui::Visuals::dark(),
    };

    visuals.override_text_color = Some(p.text_primary);
    visuals.window_fill = p.frosted_fill;
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.faint_bg_color = p.table_row_alt;
    visuals.extreme_bg_color = p.table_bg;
    visuals.selection.bg_fill = p.accent_subtle_fill;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);

    visuals.widgets.noninteractive.bg_fill = p.table_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.frosted_border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);

    visuals.widgets.inactive.bg_fill = p.solid_fill;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.solid_border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);

    visuals.widgets.hovered.bg_fill = p.solid_hover_fill;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.solid_hover_border);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);

    visuals.widgets.active.bg_fill = p.solid_active_fill;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);

    let mut style = (*ctx.style()).clone();
    style.animation_time = FLUENT_ANIM_SECS;
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.scroll.bar_width = 6.0;
    style.visuals = visuals;
    ctx.set_style(style);
}

// ─────────────────────────────────────────────────────────────────────────────
// MATERIAL LAYER SURFACES (Mica • Acrylic • Frosted Glass • Solid Surface)
// ─────────────────────────────────────────────────────────────────────────────

pub fn paint_mica_canvas(ui: &Ui, rect: Rect, p: &FluentPalette) {
    ui.painter().rect_filled(rect, CornerRadius::ZERO, p.mica_bg);
}

pub fn acrylic_panel<R>(
    ui: &mut Ui,
    p: &FluentPalette,
    margin: Margin,
    inner_fn: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let resp = Frame::new()
        .fill(p.acrylic_fill)
        .stroke(Stroke::new(1.0_f32, p.acrylic_border))
        .shadow(p.acrylic_shadow)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(margin)
        .show(ui, inner_fn);

    let r = resp.response.rect;
    if r.width() > 28.0 {
        ui.painter().line_segment(
            [
                Pos2::new(r.left() + 12.0, r.top() + 0.75),
                Pos2::new(r.right() - 12.0, r.top() + 0.75),
            ],
            Stroke::new(1.0_f32, p.acrylic_highlight),
        );
    }
    resp
}

pub fn frosted_card<R>(
    ui: &mut Ui,
    p: &FluentPalette,
    inner_fn: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    Frame::new()
        .fill(p.frosted_fill)
        .stroke(Stroke::new(1.0_f32, p.frosted_border))
        .shadow(p.frosted_shadow)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, inner_fn)
}

pub fn solid_table_frame<R>(
    ui: &mut Ui,
    p: &FluentPalette,
    inner_fn: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    Frame::new()
        .fill(p.table_bg)
        .stroke(Stroke::new(1.0_f32, p.table_border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(0))
        .show(ui, inner_fn)
}

// ─────────────────────────────────────────────────────────────────────────────
// VECTOR FLUENT ICONS (Including Settings Gear) & BRAND EMBLEM
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FluentIcon {
    Dashboard,
    Sort,
    FolderSizes,
    Duplicates,
    Clean,
    Videos,
    Drive,
    Settings,
}

pub fn paint_fluent_icon(
    painter: &egui::Painter,
    center: Pos2,
    size: f32,
    icon: FluentIcon,
    col: Color32,
) {
    let half = size * 0.5;
    let stroke = Stroke::new(1.45_f32, col);

    match icon {
        FluentIcon::Dashboard => {
            let gap = 1.3;
            let cell = half - gap * 0.5 - 0.6;
            let tl = Rect::from_min_size(
                Pos2::new(center.x - gap * 0.5 - cell, center.y - gap * 0.5 - cell),
                Vec2::splat(cell),
            );
            let tr = Rect::from_min_size(
                Pos2::new(center.x + gap * 0.5, center.y - gap * 0.5 - cell),
                Vec2::splat(cell),
            );
            let bl = Rect::from_min_size(
                Pos2::new(center.x - gap * 0.5 - cell, center.y + gap * 0.5),
                Vec2::splat(cell),
            );
            let br = Rect::from_min_size(
                Pos2::new(center.x + gap * 0.5, center.y + gap * 0.5),
                Vec2::splat(cell),
            );
            for r in [tl, tr, bl, br] {
                painter.rect_stroke(r, CornerRadius::same(2), stroke, StrokeKind::Inside);
            }
        }
        FluentIcon::Sort => {
            let r = Rect::from_center_size(
                Pos2::new(center.x, center.y + 0.8),
                Vec2::new(size - 2.0, size - 4.5),
            );
            painter.rect_stroke(r, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.line_segment(
                [
                    Pos2::new(r.left() + 1.0, r.top() - 1.8),
                    Pos2::new(r.left() + 6.0, r.top() - 1.8),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - 2.8, center.y + 1.0),
                    Pos2::new(center.x + 2.8, center.y + 1.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + 0.8, center.y - 1.0),
                    Pos2::new(center.x + 2.8, center.y + 1.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + 0.8, center.y + 3.0),
                    Pos2::new(center.x + 2.8, center.y + 1.0),
                ],
                stroke,
            );
        }
        FluentIcon::FolderSizes => {
            let left = center.x - half + 1.2;
            let widths = [size - 2.4, (size - 2.4) * 0.68, (size - 2.4) * 0.42];
            let ys = [center.y - 4.4, center.y, center.y + 4.4];
            for (w, y) in widths.into_iter().zip(ys) {
                let bar = Rect::from_min_size(Pos2::new(left, y - 1.2), Vec2::new(w, 2.4));
                painter.rect_filled(bar, CornerRadius::same(1), col);
            }
        }
        FluentIcon::Duplicates => {
            let back = Rect::from_center_size(
                Pos2::new(center.x - 1.8, center.y - 1.6),
                Vec2::new(size - 5.5, size - 4.5),
            );
            let front = Rect::from_center_size(
                Pos2::new(center.x + 1.8, center.y + 1.6),
                Vec2::new(size - 5.5, size - 4.5),
            );
            painter.rect_stroke(back, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.rect_stroke(front, CornerRadius::same(2), stroke, StrokeKind::Inside);
        }
        FluentIcon::Clean => {
            let r_outer = half - 1.0;
            let r_inner = r_outer * 0.34;
            let mut pts = Vec::with_capacity(8);
            for i in 0..8 {
                let angle = (i as f32) * (TAU / 8.0) - (TAU / 4.0);
                let rad = if i % 2 == 0 { r_outer } else { r_inner };
                pts.push(Pos2::new(
                    center.x + rad * angle.cos(),
                    center.y + rad * angle.sin(),
                ));
            }
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        FluentIcon::Videos => {
            let r = Rect::from_center_size(center, Vec2::new(size - 1.8, size - 4.0));
            painter.rect_stroke(r, CornerRadius::same(3), stroke, StrokeKind::Inside);
            let tri = vec![
                Pos2::new(center.x - 1.6, center.y - 2.4),
                Pos2::new(center.x + 2.6, center.y),
                Pos2::new(center.x - 1.6, center.y + 2.4),
            ];
            painter.add(egui::Shape::convex_polygon(tri, col, Stroke::NONE));
        }
        FluentIcon::Drive => {
            let r = Rect::from_center_size(center, Vec2::new(size - 1.6, size * 0.56));
            painter.rect_stroke(r, CornerRadius::same(3), stroke, StrokeKind::Inside);
            painter.circle_filled(Pos2::new(r.right() - 3.6, center.y), 1.3, col);
            painter.line_segment(
                [
                    Pos2::new(r.left() + 3.0, center.y),
                    Pos2::new(r.left() + 7.5, center.y),
                ],
                stroke,
            );
        }
        FluentIcon::Settings => {
            // Precision 8-tooth Fluent gear wheel
            let body_r = half * 0.62;
            let tooth_inner = body_r + 0.1;
            let tooth_outer = half - 0.6;
            painter.circle_stroke(center, body_r, Stroke::new(1.45_f32, col));
            painter.circle_stroke(center, half * 0.25, Stroke::new(1.25_f32, col));
            for i in 0..8 {
                let a = (i as f32) * (TAU / 8.0);
                let p1 = Pos2::new(
                    center.x + tooth_inner * a.cos(),
                    center.y + tooth_inner * a.sin(),
                );
                let p2 = Pos2::new(
                    center.x + tooth_outer * a.cos(),
                    center.y + tooth_outer * a.sin(),
                );
                painter.line_segment([p1, p2], Stroke::new(1.8_f32, col));
            }
        }
    }
}

pub fn paint_bee_logo(ui: &mut Ui, size: f32, p: &FluentPalette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    let c = rect.center();
    let r = size * 0.46;

    let bg = if p.is_light {
        Color32::from_rgb(24, 24, 28)
    } else {
        Color32::from_rgba_unmultiplied(245, 158, 11, 28)
    };
    let border = Color32::from_rgba_unmultiplied(245, 158, 11, 130);
    painter.rect(
        rect,
        CornerRadius::same(9),
        bg,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );

    let hex: Vec<Pos2> = (0..6)
        .map(|i| {
            let angle = (i as f32) * (TAU / 6.0) - (TAU / 4.0);
            Pos2::new(c.x + r * 0.72 * angle.cos(), c.y + r * 0.72 * angle.sin())
        })
        .collect();
    painter.add(egui::Shape::closed_line(
        hex,
        Stroke::new(1.45_f32, Color32::from_rgb(251, 191, 36)),
    ));

    painter.circle_filled(c, r * 0.28, Color32::from_rgb(251, 191, 36));
    painter.line_segment(
        [
            Pos2::new(c.x - r * 0.21, c.y),
            Pos2::new(c.x + r * 0.21, c.y),
        ],
        Stroke::new(1.5_f32, Color32::from_rgb(18, 18, 22)),
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// iOS / macOS MULTI-SEGMENT STORAGE BAR & LEGEND PRIMITIVES
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
pub struct StorageSegment {
    pub color: Color32,
    pub bytes: u64,
}

/// Renders an Apple iOS / macOS Settings -> Storage style multi-segment horizontal pill bar
/// with 170ms animated segment widths, crisp 1.5px separators, and rounded outer capsule caps.
pub fn paint_ios_segmented_bar(
    ui: &mut Ui,
    p: &FluentPalette,
    id_salt: impl std::hash::Hash,
    total_capacity_bytes: u64,
    segments: &[StorageSegment],
    height: f32,
) {
    let width = ui.available_width().max(40.0);
    let (track_rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());

    if !ui.is_rect_visible(track_rect) {
        return;
    }

    let painter = ui.painter();
    let r = (height * 0.5).round() as u8;

    // Track capsule (represents Free / Available capacity)
    painter.rect(
        track_rect,
        CornerRadius::same(r),
        p.seg_track,
        Stroke::new(1.0_f32, p.divider),
        StrokeKind::Inside,
    );

    if total_capacity_bytes == 0 {
        return;
    }

    let sum_seg: u64 = segments.iter().map(|s| s.bytes).sum();
    let denom = total_capacity_bytes.max(sum_seg).max(1) as f64;

    // Animate each segment smoothly over 170ms
    let base_id = Id::new(id_salt);
    let mut active_widths: Vec<(Color32, f32)> = Vec::with_capacity(segments.len());

    for (idx, seg) in segments.iter().enumerate() {
        let target_frac = if seg.bytes > 0 {
            (seg.bytes as f64 / denom).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let anim_frac = ui.ctx().animate_value_with_time(
            base_id.with(idx),
            target_frac,
            FLUENT_ANIM_SECS,
        );
        if anim_frac > 0.0015 {
            // Ensure tiny non-zero categories remain at least 4.5px wide so they stay legible
            let px = (width * anim_frac).max(4.5);
            active_widths.push((seg.color, px));
        }
    }

    if active_widths.is_empty() {
        return;
    }

    let gap = 1.5_f32;
    let total_gaps = gap * (active_widths.len().saturating_sub(1) as f32);
    let raw_px_sum: f32 = active_widths.iter().map(|(_, w)| *w).sum();
    let max_usable = (width - total_gaps).max(4.0);

    // If minimum-width boosts or 100% usage pushed sum > max_usable, scale proportionally
    let scale = if raw_px_sum > max_usable {
        max_usable / raw_px_sum
    } else {
        1.0
    };

    let count = active_widths.len();
    let fills_to_right_edge = (raw_px_sum * scale + total_gaps) >= (width - 3.0);
    let mut cursor_x = track_rect.left();

    for (i, (col, raw_w)) in active_widths.into_iter().enumerate() {
        let seg_w = (raw_w * scale).max(2.0);
        let right_x = (cursor_x + seg_w).min(track_rect.right());
        if right_x > cursor_x {
            let seg_rect = Rect::from_min_max(
                Pos2::new(cursor_x, track_rect.top()),
                Pos2::new(right_x, track_rect.bottom()),
            );

            let left_r = if i == 0 { r } else { 2 };
            let right_r = if i + 1 == count && fills_to_right_edge {
                r
            } else if i + 1 == count {
                r.min(4)
            } else {
                2
            };

            painter.rect_filled(
                seg_rect,
                CornerRadius {
                    nw: left_r,
                    sw: left_r,
                    ne: right_r,
                    se: right_r,
                },
                col,
            );
        }
        cursor_x = right_x + gap;
    }
}

/// Renders a compact iOS-style category dot + label + byte size legend chip
pub fn render_storage_legend_chip(
    ui: &mut Ui,
    p: &FluentPalette,
    dot_color: Color32,
    label: &str,
    size_text: &str,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
        ui.painter()
            .circle_filled(dot_rect.center(), 3.6, dot_color);
        ui.label(
            egui::RichText::new(label)
                .font(regular_font(11.5))
                .color(p.text_secondary),
        );
        ui.label(
            egui::RichText::new(size_text)
                .font(mono_font(11.0))
                .color(p.text_primary),
        );
    });
}

// ─────────────────────────────────────────────────────────────────────────────
// FLUENT INTERACTIVE CONTROLS (170ms Smooth Animated Transitions)
// ─────────────────────────────────────────────────────────────────────────────

/// Minimal icon-only Sun / Crescent Moon toggle (ZERO text labels)
pub fn sun_moon_icon_toggle(ui: &mut Ui, p: &FluentPalette, theme: &mut GlassTheme) -> bool {
    let size = Vec2::splat(30.0);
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
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), FLUENT_ANIM_SECS);
        let fill = if resp.is_pointer_button_down_on() {
            p.solid_active_fill
        } else {
            lerp_color(p.solid_fill, p.solid_hover_fill, hover_t)
        };
        let border = lerp_color(p.solid_border, p.solid_hover_border, hover_t);

        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(8),
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );

        let c = rect.center();
        match *theme {
            GlassTheme::BlackGlass => {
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
    painter.circle_filled(c, 3.8, col);
    for i in 0..8 {
        let a = (i as f32) * (TAU / 8.0);
        let p1 = Pos2::new(c.x + 5.8 * a.cos(), c.y + 5.8 * a.sin());
        let p2 = Pos2::new(c.x + 7.8 * a.cos(), c.y + 7.8 * a.sin());
        painter.line_segment([p1, p2], Stroke::new(1.4_f32, col));
    }
}

fn paint_crescent_moon(painter: &egui::Painter, c: Pos2, mask_bg: Color32, col: Color32) {
    painter.circle_filled(c, 5.8, col);
    painter.circle_filled(Pos2::new(c.x + 2.6, c.y - 2.0), 4.9, mask_bg);
}

/// Compact Icon-Only Fluent Button (e.g. bottom-sidebar Settings gear button)
pub fn fluent_icon_button(
    ui: &mut Ui,
    p: &FluentPalette,
    id_salt: &str,
    icon: FluentIcon,
    selected: bool,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let hov_t = ui.ctx().animate_bool_with_time(
            Id::new(id_salt).with("ic_h"),
            resp.hovered(),
            FLUENT_ANIM_SECS,
        );
        let sel_t = ui.ctx().animate_bool_with_time(
            Id::new(id_salt).with("ic_s"),
            selected,
            FLUENT_ANIM_SECS,
        );

        let fill = if selected {
            p.accent_subtle_fill
        } else if resp.is_pointer_button_down_on() {
            p.solid_active_fill
        } else {
            lerp_color(p.solid_fill, p.solid_hover_fill, hov_t)
        };
        let border = if selected {
            p.accent_subtle_border
        } else {
            lerp_color(p.solid_border, p.solid_hover_border, hov_t)
        };
        let icon_col = lerp_color(p.text_secondary, p.accent_text, sel_t.max(hov_t * 0.5));

        ui.painter().rect(
            rect,
            CornerRadius::same(8),
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        paint_fluent_icon(ui.painter(), rect.center(), 15.5, icon, icon_col);
    }
    resp
}

pub fn fluent_nav_item(
    ui: &mut Ui,
    p: &FluentPalette,
    icon: FluentIcon,
    label: &str,
    badge: Option<&str>,
    selected: bool,
) -> Response {
    let desired = Vec2::new(ui.available_width(), 36.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("nav_h"), resp.hovered(), FLUENT_ANIM_SECS);
        let sel_t = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("nav_s"), selected, FLUENT_ANIM_SECS);

        let painter = ui.painter();
        let bg_alpha_fill = lerp_color(
            Color32::TRANSPARENT,
            p.frosted_hover_fill,
            hover_t.max(sel_t * 0.85),
        );
        if bg_alpha_fill.a() > 0 {
            painter.rect(
                rect,
                CornerRadius::same(8),
                bg_alpha_fill,
                Stroke::new(
                    1.0_f32,
                    lerp_color(Color32::TRANSPARENT, p.frosted_border, sel_t),
                ),
                StrokeKind::Inside,
            );
        }

        if sel_t > 0.01 {
            let pill_h = 16.0 * sel_t;
            let pill_rect = Rect::from_center_size(
                Pos2::new(rect.left() + 2.5, rect.center().y),
                Vec2::new(3.0, pill_h),
            );
            painter.rect_filled(pill_rect, CornerRadius::same(2), p.accent);
        }

        let icon_col = lerp_color(p.text_secondary, p.accent_text, sel_t);
        let text_col = if selected || resp.hovered() {
            p.text_primary
        } else {
            p.text_secondary
        };

        paint_fluent_icon(
            painter,
            Pos2::new(rect.left() + 18.0, rect.center().y),
            15.0,
            icon,
            icon_col,
        );

        let font = if selected {
            semibold_font(13.0)
        } else {
            regular_font(13.0)
        };
        painter.text(
            Pos2::new(rect.left() + 34.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            text_col,
        );

        if let Some(b) = badge {
            let b_font = mono_font(10.5);
            let galley = painter.layout_no_wrap(b.to_owned(), b_font, p.text_muted);
            let pill_w = (galley.size().x + 10.0).max(20.0);
            let badge_rect = Rect::from_center_size(
                Pos2::new(rect.right() - pill_w * 0.5 - 8.0, rect.center().y),
                Vec2::new(pill_w, 18.0),
            );
            painter.rect_filled(badge_rect, CornerRadius::same(9), p.accent_subtle_fill);
            painter.text(
                badge_rect.center(),
                Align2::CENTER_CENTER,
                b,
                mono_font(10.5),
                p.accent_text,
            );
        }
    }

    resp
}

pub fn fluent_quick_action_card(
    ui: &mut Ui,
    p: &FluentPalette,
    id_salt: &str,
    icon: FluentIcon,
    title: &str,
    subtitle: &str,
    width: f32,
) -> Response {
    let desired = Vec2::new(width, 66.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let hover_t = ui.ctx().animate_bool_with_time(
            Id::new(id_salt).with("qa_hover"),
            resp.hovered(),
            FLUENT_ANIM_SECS,
        );

        let fill = if resp.is_pointer_button_down_on() {
            p.solid_active_fill
        } else {
            lerp_color(p.frosted_fill, p.frosted_hover_fill, hover_t)
        };
        let border = lerp_color(p.frosted_border, p.frosted_hover_border, hover_t);

        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(12),
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );

        let icon_box = Rect::from_center_size(
            Pos2::new(rect.left() + 28.0, rect.center().y),
            Vec2::splat(34.0),
        );
        let badge_bg = lerp_color(p.solid_fill, p.accent_subtle_fill, hover_t);
        let badge_border = lerp_color(p.solid_border, p.accent_subtle_border, hover_t);
        painter.rect(
            icon_box,
            CornerRadius::same(9),
            badge_bg,
            Stroke::new(1.0_f32, badge_border),
            StrokeKind::Inside,
        );
        paint_fluent_icon(painter, icon_box.center(), 16.0, icon, p.accent);

        painter.text(
            Pos2::new(icon_box.right() + 12.0, rect.center().y - 8.5),
            Align2::LEFT_CENTER,
            title,
            semibold_font(13.0),
            p.text_primary,
        );
        painter.text(
            Pos2::new(icon_box.right() + 12.0, rect.center().y + 9.0),
            Align2::LEFT_CENTER,
            subtitle,
            regular_font(11.5),
            p.text_muted,
        );

        let chev_col = lerp_color(p.text_muted, p.text_primary, hover_t);
        let cx = rect.right() - 16.0 + hover_t * 2.0;
        let cy = rect.center().y;
        painter.line_segment(
            [Pos2::new(cx - 2.5, cy - 3.5), Pos2::new(cx + 1.5, cy)],
            Stroke::new(1.4_f32, chev_col),
        );
        painter.line_segment(
            [Pos2::new(cx - 2.5, cy + 3.5), Pos2::new(cx + 1.5, cy)],
            Stroke::new(1.4_f32, chev_col),
        );
    }

    resp
}

pub fn fluent_button(
    ui: &mut Ui,
    p: &FluentPalette,
    label: &str,
    min_size: Vec2,
    enabled: bool,
) -> Response {
    let font = semibold_font(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.text_primary);
    let desired = Vec2::new(
        (galley.size().x + 20.0).max(min_size.x),
        min_size.y.max(28.0),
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

        let hover_t = ui.ctx().animate_bool_with_time(
            resp.id.with("btn_h"),
            enabled && resp.hovered(),
            FLUENT_ANIM_SECS,
        );

        let (fill, border, text_col) = if !enabled {
            (p.solid_disabled_fill, p.frosted_border, p.solid_disabled_text)
        } else if resp.is_pointer_button_down_on() {
            (p.solid_active_fill, p.solid_hover_border, p.text_primary)
        } else {
            (
                lerp_color(p.solid_fill, p.solid_hover_fill, hover_t),
                lerp_color(p.solid_border, p.solid_hover_border, hover_t),
                p.text_primary,
            )
        };

        ui.painter().rect(
            rect,
            CornerRadius::same(7),
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font, text_col);
    }

    resp
}

/// Dedicated compact 56×22 table-row action button (e.g. "Show" / "Open") that sits cleanly
/// centered inside a 34px row with 6px vertical margin above and below (zero overlap).
pub fn fluent_table_action_button(ui: &mut Ui, p: &FluentPalette, label: &str) -> Response {
    let desired = Vec2::new(56.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        let hover_t = ui.ctx().animate_bool_with_time(
            resp.id.with("tbl_act_h"),
            resp.hovered(),
            FLUENT_ANIM_SECS,
        );

        let (fill, border, text_col) = if resp.is_pointer_button_down_on() {
            (p.solid_active_fill, p.accent, p.accent_text)
        } else if resp.hovered() {
            (p.solid_hover_fill, p.accent_subtle_border, p.text_primary)
        } else {
            (
                lerp_color(p.solid_fill, p.solid_hover_fill, hover_t),
                p.solid_border,
                p.text_secondary,
            )
        };

        ui.painter().rect(
            rect,
            CornerRadius::same(5),
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            semibold_font(11.0),
            text_col,
        );
    }

    resp
}

pub fn primary_fluent_cta(
    ui: &mut Ui,
    p: &FluentPalette,
    label: &str,
    min_size: Vec2,
    enabled: bool,
) -> Response {
    let font = semibold_font(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.cta_text);
    let desired = Vec2::new(
        (galley.size().x + 24.0).max(min_size.x),
        min_size.y.max(32.0),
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

        let hover_t = ui.ctx().animate_bool_with_time(
            resp.id.with("cta_h"),
            enabled && resp.hovered(),
            FLUENT_ANIM_SECS,
        );

        let (fill, border, text_col) = if !enabled {
            (p.solid_disabled_fill, p.frosted_border, p.solid_disabled_text)
        } else if resp.is_pointer_button_down_on() {
            (p.cta_active_fill, p.accent, p.cta_text)
        } else {
            (
                lerp_color(p.cta_fill, p.cta_hover_fill, hover_t),
                p.accent_subtle_border,
                p.cta_text,
            )
        };

        ui.painter().rect(
            rect,
            CornerRadius::same(8),
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font, text_col);
    }

    resp
}

pub fn fluent_pill_tab(
    ui: &mut Ui,
    p: &FluentPalette,
    label: &str,
    selected: bool,
) -> Response {
    let font = semibold_font(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.text_primary);
    let desired = Vec2::new(galley.size().x + 22.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let sel_t = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("pill_s"), selected, FLUENT_ANIM_SECS);
        let hov_t = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("pill_h"), resp.hovered(), FLUENT_ANIM_SECS);

        let bg = if selected {
            lerp_color(p.solid_fill, p.accent_subtle_fill, sel_t)
        } else {
            lerp_color(Color32::TRANSPARENT, p.solid_hover_fill, hov_t)
        };
        let border = if selected {
            p.accent_subtle_border
        } else {
            Color32::TRANSPARENT
        };

        ui.painter().rect(
            rect,
            CornerRadius::same(6),
            bg,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        let col = if selected {
            p.accent_text
        } else if resp.hovered() {
            p.text_primary
        } else {
            p.text_secondary
        };
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font, col);
    }
    resp
}

pub fn fluent_toggle_switch(ui: &mut Ui, p: &FluentPalette, on: &mut bool, label: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let switch_size = Vec2::new(36.0, 19.0);
        let (rect, resp) = ui.allocate_exact_size(switch_size, Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            *on = !*on;
            changed = true;
        }

        let anim = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("sw"), *on, FLUENT_ANIM_SECS);
        let painter = ui.painter();
        let radius = rect.height() * 0.5;

        let track_fill = lerp_color(p.track_off, p.accent, anim);
        let border_col = lerp_color(p.track_border, p.accent, anim);

        painter.rect(
            rect,
            CornerRadius::same(radius as u8),
            track_fill,
            Stroke::new(1.0_f32, border_col),
            StrokeKind::Inside,
        );

        let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), anim);
        let knob_col = if *on && !p.is_light {
            Color32::from_rgb(18, 18, 22)
        } else {
            p.knob_col
        };
        painter.circle_filled(Pos2::new(knob_x, rect.center().y), radius - 3.2, knob_col);

        if !label.is_empty() {
            let lbl = ui.add(
                egui::Label::new(
                    egui::RichText::new(label)
                        .font(regular_font(12.5))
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
        }
    });
    changed
}

pub fn paint_fluent_meter(
    ui: &mut Ui,
    p: &FluentPalette,
    id_salt: impl std::hash::Hash,
    fraction: f32,
    height: f32,
    bar_color: Color32,
) {
    let target = fraction.clamp(0.0, 1.0);
    let animated = ui
        .ctx()
        .animate_value_with_time(Id::new(id_salt), target, FLUENT_ANIM_SECS);
    let (bg_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());

    if ui.is_rect_visible(bg_rect) {
        let r = (height * 0.5).round() as u8;
        ui.painter()
            .rect_filled(bg_rect, CornerRadius::same(r), p.divider);
        if animated > 0.004 {
            let mut fill_rect = bg_rect;
            fill_rect.set_width((bg_rect.width() * animated).max(height));
            ui.painter()
                .rect_filled(fill_rect, CornerRadius::same(r), bar_color);
        }
    }
}

pub fn render_live_scan_banner(
    ui: &mut Ui,
    p: &FluentPalette,
    stage: &str,
    stats_line: &str,
    on_cancel: impl FnOnce(),
) {
    acrylic_panel(ui, p, Margin::symmetric(14, 10), |ui| {
        ui.horizontal(|ui| {
            let t = ui.input(|i| i.time) as f32;
            let pulse = ((t * 5.0).sin() * 0.5 + 0.5).clamp(0.25, 1.0);
            let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            let [r, g, b, _] = p.accent.to_srgba_unmultiplied();
            ui.painter().circle_filled(
                dot_rect.center(),
                4.0,
                Color32::from_rgba_unmultiplied(r, g, b, (pulse * 255.0) as u8),
            );

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    egui::RichText::new(stage)
                        .font(semibold_font(12.5))
                        .color(p.text_primary),
                );
                ui.label(
                    egui::RichText::new(stats_line)
                        .font(mono_font(11.5))
                        .color(p.accent_text),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if fluent_button(ui, p, "Cancel", Vec2::new(72.0, 28.0), true).clicked() {
                    on_cancel();
                }
            });
        });

        ui.add_space(6.0);
        let (track, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), Sense::hover());
        ui.painter()
            .rect_filled(track, CornerRadius::same(2), p.divider);
        let t = (ui.input(|i| i.time) * 0.85).fract() as f32;
        let seg_w = track.width() * 0.28;
        let start_x = track.left() - seg_w + (track.width() + seg_w) * t;
        let clipped_left = start_x.max(track.left());
        let clipped_right = (start_x + seg_w).min(track.right());
        if clipped_right > clipped_left {
            let seg = Rect::from_min_max(
                Pos2::new(clipped_left, track.top()),
                Pos2::new(clipped_right, track.bottom()),
            );
            ui.painter()
                .rect_filled(seg, CornerRadius::same(2), p.accent);
        }
    });
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let [ar, ag, ab, aa] = a.to_srgba_unmultiplied();
    let [br, bg, bb, ba] = b.to_srgba_unmultiplied();
    let mix = |x: u8, y: u8| -> u8 { ((x as f32) + ((y as f32) - (x as f32)) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(mix(ar, br), mix(ag, bg), mix(ab, bb), mix(aa, ba))
}
