use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, Stroke};

use crate::core::types::WallpaperKind;

pub const BG_BASE: Color32 = Color32::from_rgb(15, 17, 23);
pub const BG_SURFACE: Color32 = Color32::from_rgb(22, 25, 34);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(31, 36, 49);
pub const BG_CARD: Color32 = Color32::from_rgb(26, 30, 41);
pub const BG_CARD_HOVER: Color32 = Color32::from_rgb(34, 40, 54);
pub const BG_INPUT: Color32 = Color32::from_rgb(17, 20, 28);

pub const BORDER: Color32 = Color32::from_rgb(45, 51, 68);
pub const BORDER_LIGHT: Color32 = Color32::from_rgb(72, 82, 108);

pub const ACCENT: Color32 = Color32::from_rgb(99, 102, 241);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(122, 125, 250);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 240, 248);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(142, 152, 174);

pub const SUCCESS: Color32 = Color32::from_rgb(34, 197, 94);
pub const WARNING: Color32 = Color32::from_rgb(245, 158, 11);
pub const GOLD: Color32 = Color32::from_rgb(250, 204, 21);

pub fn apply_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);

    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_BASE;
    visuals.window_fill = BG_SURFACE;
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = BG_ELEVATED;

    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);

    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_MUTED);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = BG_CARD_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_CARD_HOVER;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_LIGHT);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.weak_bg_fill = ACCENT;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_HOVER);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    ctx.set_visuals(visuals);

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.window_margin = Margin::same(16);
    });
}

pub fn kind_color(kind: WallpaperKind) -> Color32 {
    match kind {
        WallpaperKind::Video => Color32::from_rgb(79, 70, 229),
        WallpaperKind::Image => Color32::from_rgb(16, 185, 129),
        WallpaperKind::Shader => Color32::from_rgb(236, 72, 153),
        WallpaperKind::Web => Color32::from_rgb(14, 165, 233),
    }
}

pub fn draw_pill_badge(
    painter: &egui::Painter,
    pos: Pos2,
    anchor_right: bool,
    text: &str,
    bg: Color32,
    fg: Color32,
) {
    let galley = painter.layout_no_wrap(text.to_owned(), egui::FontId::proportional(10.5), fg);
    let pad = egui::vec2(7.0, 3.0);
    let size = galley.size() + pad * 2.0;
    let rect = if anchor_right {
        Rect::from_min_size(Pos2::new(pos.x - size.x, pos.y), size)
    } else {
        Rect::from_min_size(pos, size)
    };
    painter.rect_filled(rect, CornerRadius::same(5), bg);
    painter.galley(rect.min + pad, galley, fg);
}

pub fn draw_preview_artwork(
    painter: &egui::Painter,
    rect: Rect,
    accent_rgb: [u8; 3],
    kind: WallpaperKind,
    corner_radius: u8,
) {
    let base = Color32::from_rgb(
        accent_rgb[0] / 5 + 14,
        accent_rgb[1] / 5 + 14,
        accent_rgb[2] / 5 + 20,
    );
    painter.rect_filled(rect, CornerRadius::same(corner_radius), base);

    let p = painter.with_clip_rect(rect);
    let glow_big = Color32::from_rgba_unmultiplied(accent_rgb[0], accent_rgb[1], accent_rgb[2], 70);
    let glow_mid = Color32::from_rgba_unmultiplied(accent_rgb[0], accent_rgb[1], accent_rgb[2], 130);
    let highlight = Color32::from_rgba_unmultiplied(255, 255, 255, 32);

    match kind {
        WallpaperKind::Video => {
            p.circle_filled(
                Pos2::new(rect.left() + rect.width() * 0.28, rect.top() + rect.height() * 0.35),
                rect.height() * 0.48,
                glow_big,
            );
            p.circle_filled(
                Pos2::new(rect.right() - rect.width() * 0.22, rect.bottom() - rect.height() * 0.25),
                rect.height() * 0.32,
                glow_mid,
            );
            let c = rect.center();
            let r = (rect.height() * 0.16).clamp(11.0, 22.0);
            p.circle_filled(c, r, Color32::from_rgba_unmultiplied(0, 0, 0, 130));
            p.circle_stroke(c, r, Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 255, 255, 165)));
            let tri = vec![
                Pos2::new(c.x - r * 0.26, c.y - r * 0.42),
                Pos2::new(c.x + r * 0.48, c.y),
                Pos2::new(c.x - r * 0.26, c.y + r * 0.42),
            ];
            p.add(egui::Shape::convex_polygon(tri, Color32::WHITE, Stroke::NONE));
        }
        WallpaperKind::Shader => {
            for i in 0..5 {
                let offset = i as f32 * rect.width() * 0.18;
                p.line_segment(
                    [
                        Pos2::new(rect.left() + offset, rect.bottom()),
                        Pos2::new(rect.left() + offset + rect.height() * 0.9, rect.top()),
                    ],
                    Stroke::new(2.0, highlight),
                );
            }
            p.circle_filled(rect.center(), rect.height() * 0.42, glow_mid);
        }
        WallpaperKind::Image => {
            p.circle_filled(
                Pos2::new(rect.right() - rect.width() * 0.28, rect.top() + rect.height() * 0.30),
                rect.height() * 0.24,
                glow_mid,
            );
            let hill_left = vec![
                Pos2::new(rect.left(), rect.bottom()),
                Pos2::new(rect.left() + rect.width() * 0.38, rect.top() + rect.height() * 0.42),
                Pos2::new(rect.left() + rect.width() * 0.78, rect.bottom()),
            ];
            let hill_right = vec![
                Pos2::new(rect.left() + rect.width() * 0.35, rect.bottom()),
                Pos2::new(rect.left() + rect.width() * 0.74, rect.top() + rect.height() * 0.50),
                Pos2::new(rect.right(), rect.bottom()),
            ];
            p.add(egui::Shape::convex_polygon(hill_left, glow_big, Stroke::NONE));
            p.add(egui::Shape::convex_polygon(hill_right, glow_mid, Stroke::NONE));
        }
        WallpaperKind::Web => {
            p.circle_filled(rect.center(), rect.height() * 0.46, glow_big);
            p.circle_stroke(rect.center(), rect.height() * 0.30, Stroke::new(1.5, glow_mid));
            p.circle_stroke(rect.center(), rect.height() * 0.16, Stroke::new(1.5, highlight));
        }
    }
}