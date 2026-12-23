use eframe::egui;

use super::{state::UiState, theme};

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    let frame = egui::Frame::NONE
        .fill(theme::BG_SURFACE)
        .inner_margin(egui::Margin::symmetric(16, 10));

    egui::Panel::top("top_bar")
        .resizable(false)
        .frame(frame)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("AuraPaper")
                        .size(18.0)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );

                ui.add_space(20.0);

                ui.add(
                    egui::TextEdit::singleline(&mut state.search_query)
                        .hint_text("Поиск по названию или автору...")
                        .desired_width(250.0),
                );

                if !state.search_query.is_empty()
                    && ui
                        .button("Очистить")
                        .on_hover_text("Сбросить поисковый запрос")
                        .clicked()
                {
                    state.search_query.clear();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("⚙ Настройки").clicked() {
                        state.show_settings_modal = true;
                    }

                    let pause_label = if state.is_global_paused {
                        "▶ Продолжить"
                    } else {
                        "⏸ Пауза всех"
                    };
                    let pause_fill = if state.is_global_paused {
                        theme::WARNING
                    } else {
                        theme::BG_ELEVATED
                    };
                    let pause_text_color = if state.is_global_paused {
                        theme::BG_BASE
                    } else {
                        theme::TEXT_PRIMARY
                    };

                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(pause_label).color(pause_text_color),
                            )
                            .fill(pause_fill),
                        )
                        .clicked()
                    {
                        state.toggle_global_pause();
                    }

                    if state.active_monitor().active_wallpaper_id.is_some()
                        && ui
                            .button("⏹ Убрать с экрана")
                            .on_hover_text("Остановить живые обои на выбранном мониторе")
                            .clicked()
                    {
                        state.stop_active_monitor();
                    }

                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("+ Добавить файл")
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(theme::ACCENT),
                        )
                        .clicked()
                    {
                        state.pick_and_add_wallpaper();
                    }
                });
            });
        });
}