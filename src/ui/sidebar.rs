use eframe::egui;

use super::{
    state::{CategoryFilter, UiState},
    theme,
};

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    let frame = egui::Frame::NONE
        .fill(theme::BG_SURFACE)
        .inner_margin(egui::Margin::same(12));

    egui::Panel::left("sidebar")
        .default_size(225.0)
        .min_size(190.0)
        .max_size(280.0)
        .resizable(true)
        .frame(frame)
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new("БИБЛИОТЕКА")
                    .size(11.0)
                    .strong()
                    .color(theme::TEXT_MUTED),
            );
            ui.add_space(4.0);

            let categories = [
                CategoryFilter::All,
                CategoryFilter::Favorites,
                CategoryFilter::Video,
                CategoryFilter::Image,
                CategoryFilter::Shader,
                CategoryFilter::Web,
            ];

            for cat in categories {
                let count = state.category_count(cat);
                let is_active = state.active_category == cat;

                let btn = egui::Button::new(cat.label())
                    .right_text(count.to_string())
                    .selected(is_active)
                    .min_size(egui::vec2(ui.available_width(), 32.0));

                if ui.add(btn).clicked() {
                    state.active_category = cat;
                }
            }

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            ui.label(
                egui::RichText::new("МОНИТОРЫ")
                    .size(11.0)
                    .strong()
                    .color(theme::TEXT_MUTED),
            );
            ui.add_space(4.0);

            for i in 0..state.monitors.len() {
                let mon_name = state.monitors[i].name.clone();
                let mon_res = state.monitors[i].resolution.clone();
                let has_active = state.monitors[i].active_wallpaper_id.is_some();
                let active_title = state.monitors[i]
                    .active_wallpaper_id
                    .and_then(|id| state.find_wallpaper(id))
                    .map(|w| w.title.clone())
                    .unwrap_or_else(|| "Обои не выбраны".into());

                let is_selected = state.selected_monitor_idx == i;
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 54.0),
                    egui::Sense::click(),
                );
                let painter = ui.painter().with_clip_rect(rect);

                let bg = if is_selected {
                    theme::BG_ELEVATED
                } else if response.hovered() {
                    theme::BG_CARD_HOVER
                } else {
                    theme::BG_CARD
                };
                let border = if is_selected {
                    theme::ACCENT
                } else {
                    theme::BORDER
                };

                painter.rect_filled(rect, egui::CornerRadius::same(8), bg);
                painter.rect_stroke(
                    rect,
                    egui::CornerRadius::same(8),
                    egui::Stroke::new(if is_selected { 1.5 } else { 1.0 }, border),
                    egui::StrokeKind::Inside,
                );

                let dot_color = if has_active {
                    theme::SUCCESS
                } else {
                    theme::TEXT_MUTED
                };
                painter.circle_filled(
                    egui::pos2(rect.left() + 13.0, rect.top() + 16.0),
                    4.0,
                    dot_color,
                );

                painter.text(
                    egui::pos2(rect.left() + 24.0, rect.top() + 9.0),
                    egui::Align2::LEFT_TOP,
                    format!("{mon_name} • {mon_res}"),
                    egui::FontId::proportional(12.5),
                    theme::TEXT_PRIMARY,
                );
                painter.text(
                    egui::pos2(rect.left() + 24.0, rect.top() + 29.0),
                    egui::Align2::LEFT_TOP,
                    active_title,
                    egui::FontId::proportional(11.5),
                    theme::TEXT_MUTED,
                );

                if response.clicked() {
                    state.selected_monitor_idx = i;
                }
                if response.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }

                ui.add_space(4.0);
            }
        });
}