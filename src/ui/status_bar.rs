use eframe::egui;

use super::{state::UiState, theme};

pub fn show(ui: &mut egui::Ui, state: &UiState) {
    let frame = egui::Frame::NONE
        .fill(theme::BG_SURFACE)
        .inner_margin(egui::Margin::symmetric(16, 6));

    egui::Panel::bottom("status_bar")
        .resizable(false)
        .frame(frame)
        .show(ui, |ui| {
            let monitor = state.active_monitor();
            let active_item = monitor
                .active_wallpaper_id
                .and_then(|id| state.find_wallpaper(id));
            let telemetry = &state.telemetry;

            ui.horizontal(|ui| {
                let (dot_color, status_text) = if state.is_global_paused {
                    (theme::WARNING, "На паузе")
                } else if let Some(reason) = telemetry.auto_pause_reason.as_deref() {
                    (theme::WARNING, reason)
                } else if active_item.is_some() {
                    (theme::SUCCESS, "Воспроизведение")
                } else {
                    (theme::TEXT_MUTED, "Ожидание")
                };

                let (dot_rect, _) =
                    ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(dot_rect.center(), 4.5, dot_color);

                ui.label(egui::RichText::new(status_text).size(12.0).color(dot_color));
                ui.separator();

                ui.label(
                    egui::RichText::new(format!("{} ({})", monitor.name, monitor.resolution))
                        .size(12.0)
                        .color(theme::TEXT_MUTED),
                );
                ui.separator();

                if let Some(notice) = telemetry.notice.as_deref() {
                    ui.label(
                        egui::RichText::new(notice)
                            .size(12.0)
                            .color(theme::WARNING),
                    );
                } else {
                    let active_desc = match active_item {
                        Some(w) => format!("{} [{}]", w.title, w.kind.label()),
                        None => "Нет активных обоев".into(),
                    };
                    ui.label(
                        egui::RichText::new(active_desc)
                            .size(12.0)
                            .color(theme::TEXT_PRIMARY),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let backend = if telemetry.backend_name.is_empty() {
                        "GPU"
                    } else {
                        &telemetry.backend_name
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "Закрытие [X] → выгрузить окно (фон в трее) • {backend} • {:.0} / {} FPS",
                            telemetry.actual_fps, state.settings.target_fps
                        ))
                        .size(12.0)
                        .color(theme::TEXT_MUTED),
                    );
                });
            });
        });
}