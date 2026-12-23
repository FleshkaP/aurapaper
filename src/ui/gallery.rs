use eframe::egui;

use crate::core::types::WallpaperKind;

use super::{
    state::{CategoryFilter, UiState},
    theme,
};

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    let frame = egui::Frame::NONE
        .fill(theme::BG_BASE)
        .inner_margin(egui::Margin::same(16));

    egui::CentralPanel::default()
        .frame(frame)
        .show(ui, |ui| {
            let filtered = state.filtered_indices();

            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(state.active_category.label())
                        .size(16.0)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                ui.label(
                    egui::RichText::new(format!("({})", filtered.len()))
                        .size(14.0)
                        .color(theme::TEXT_MUTED),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new("Двойной клик — сразу применить")
                            .size(12.0)
                            .color(theme::TEXT_MUTED),
                    );
                });
            });

            ui.add_space(10.0);

            if filtered.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(80.0);
                        ui.label(
                            egui::RichText::new("Подходящие обои не найдены")
                                .size(15.0)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(8.0);
                        if ui.button("Сбросить фильтры").clicked() {
                            state.active_category = CategoryFilter::All;
                            state.search_query.clear();
                        }
                    });
                });
                return;
            }

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let spacing = 12.0;
                    let min_card_width = 205.0;
                    let available_w = (ui.available_width() - 4.0).max(min_card_width);
                    let cols = ((available_w + spacing) / (min_card_width + spacing))
                        .floor()
                        .max(1.0) as usize;
                    let card_w =
                        (available_w - spacing * (cols.saturating_sub(1) as f32)) / cols as f32;
                    let thumb_h = card_w * (9.0 / 16.0);

                    for row in filtered.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = spacing;
                            for &idx in row {
                                draw_card(ui, state, idx, card_w, thumb_h);
                            }
                        });
                        ui.add_space(spacing);
                    }
                });
        });
}

fn draw_card(
    ui: &mut egui::Ui,
    state: &mut UiState,
    idx: usize,
    card_w: f32,
    thumb_h: f32,
) {
    let item_snapshot = state.wallpapers[idx].clone();
    let thumb_tex_id = state.thumbs.texture(&item_snapshot).map(|t| t.id());

    let item_id = item_snapshot.id;
    let is_selected = state.selected_wallpaper_id == Some(item_id);
    let is_active = state.active_monitor().active_wallpaper_id == Some(item_id);

    let card_h = thumb_h + 54.0;
    let (card_rect, response) =
        ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::click());
    let painter = ui.painter().with_clip_rect(card_rect);

    let bg = if is_selected {
        theme::BG_ELEVATED
    } else if response.hovered() {
        theme::BG_CARD_HOVER
    } else {
        theme::BG_CARD
    };
    painter.rect_filled(card_rect, egui::CornerRadius::same(10), bg);

    let thumb_rect = egui::Rect::from_min_size(
        card_rect.min + egui::vec2(5.0, 5.0),
        egui::vec2(card_w - 10.0, thumb_h - 5.0),
    );

    if let Some(tex_id) = thumb_tex_id {
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.add(
            egui::epaint::RectShape::filled(
                thumb_rect,
                egui::CornerRadius::same(7),
                egui::Color32::WHITE,
            )
            .with_texture(tex_id, uv),
        );

        if item_snapshot.kind == WallpaperKind::Video {
            let c = thumb_rect.center();
            let r = (thumb_rect.height() * 0.14).clamp(10.0, 18.0);
            painter.circle_filled(c, r, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 135));
            painter.circle_stroke(
                c,
                r,
                egui::Stroke::new(1.2, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 180)),
            );
            let tri = vec![
                egui::pos2(c.x - r * 0.25, c.y - r * 0.40),
                egui::pos2(c.x + r * 0.46, c.y),
                egui::pos2(c.x - r * 0.25, c.y + r * 0.40),
            ];
            painter.add(egui::Shape::convex_polygon(
                tri,
                egui::Color32::WHITE,
                egui::Stroke::NONE,
            ));
        }
    } else {
        theme::draw_preview_artwork(
            &painter,
            thumb_rect,
            item_snapshot.accent_rgb,
            item_snapshot.kind,
            7,
        );
    }

    theme::draw_pill_badge(
        &painter,
        thumb_rect.min + egui::vec2(8.0, 8.0),
        false,
        item_snapshot.kind.label(),
        theme::kind_color(item_snapshot.kind),
        egui::Color32::WHITE,
    );

    if is_active {
        theme::draw_pill_badge(
            &painter,
            egui::pos2(thumb_rect.right() - 8.0, thumb_rect.top() + 8.0),
            true,
            "Активно",
            theme::SUCCESS,
            theme::BG_BASE,
        );
    } else if item_snapshot.favorite {
        theme::draw_pill_badge(
            &painter,
            egui::pos2(thumb_rect.right() - 8.0, thumb_rect.top() + 8.0),
            true,
            "★",
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 150),
            theme::GOLD,
        );
    }

    let text_clip = painter.with_clip_rect(card_rect.shrink2(egui::vec2(10.0, 0.0)));
    text_clip.text(
        egui::pos2(card_rect.left() + 10.0, thumb_rect.bottom() + 8.0),
        egui::Align2::LEFT_TOP,
        item_snapshot.title,
        egui::FontId::proportional(13.5),
        theme::TEXT_PRIMARY,
    );
    text_clip.text(
        egui::pos2(card_rect.left() + 10.0, thumb_rect.bottom() + 28.0),
        egui::Align2::LEFT_TOP,
        format!("{} • {}", item_snapshot.author, item_snapshot.resolution),
        egui::FontId::proportional(11.5),
        theme::TEXT_MUTED,
    );

    let border_color = if is_selected {
        theme::ACCENT
    } else if is_active {
        theme::SUCCESS
    } else if response.hovered() {
        theme::BORDER_LIGHT
    } else {
        theme::BORDER
    };
    let border_width = if is_selected || is_active { 1.5 } else { 1.0 };

    painter.rect_stroke(
        card_rect,
        egui::CornerRadius::same(10),
        egui::Stroke::new(border_width, border_color),
        egui::StrokeKind::Inside,
    );

    if response.clicked() {
        state.selected_wallpaper_id = Some(item_id);
    }
    if response.double_clicked() {
        state.selected_wallpaper_id = Some(item_id);
        state.apply_to_active_monitor(item_id);
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}