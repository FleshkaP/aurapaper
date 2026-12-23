use eframe::egui;

use super::{state::UiState, theme};

pub fn show(ctx: &egui::Context, state: &mut UiState) {
    if !state.show_settings_modal {
        return;
    }

    let mut open = state.show_settings_modal;
    let mut close_clicked = false;
    let mut power_changed = false;
    let mut video_quality_changed = false;
    let mut autostart_toggled = false;
    let mut quit_all_clicked = false;

    egui::Window::new("Настройки движка")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(460.0)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.heading("Оптимизация и качество");
            ui.add_space(6.0);

            if ui
                .add(
                    egui::Slider::new(&mut state.settings.target_fps, 10..=144)
                        .suffix(" FPS")
                        .text("Лимит кадров"),
                )
                .changed()
            {
                power_changed = true;
            }

            if ui
                .add(
                    egui::Slider::new(&mut state.settings.shader_scale, 0.4..=1.0)
                        .step_by(0.05)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                        .text("Качество шейдеров"),
                )
                .changed()
            {
                power_changed = true;
            }

            if ui
                .checkbox(
                    &mut state.settings.prefer_nv12,
                    "Экономия видеопамяти (NV12 — чуть ниже чёткость на аниме)",
                )
                .changed()
            {
                power_changed = true;
                video_quality_changed = true;
            }

            if ui
                .checkbox(
                    &mut state.settings.pause_on_fullscreen,
                    "Автопауза при полноэкранных играх и видео",
                )
                .changed()
            {
                power_changed = true;
            }

            if ui
                .checkbox(
                    &mut state.settings.pause_on_maximized,
                    "Автопауза, когда другое окно поверх экрана (>= 12%)",
                )
                .changed()
            {
                power_changed = true;
            }

            if ui
                .checkbox(
                    &mut state.settings.pause_on_battery,
                    "Ставить на паузу при питании ноутбука от батареи",
                )
                .changed()
            {
                power_changed = true;
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);

            ui.heading("Система и автозапуск");
            ui.add_space(6.0);

            if ui
                .checkbox(
                    &mut state.settings.autostart,
                    "Запускать AuraPaper вместе с Windows (свернутым в трей)",
                )
                .changed()
            {
                autostart_toggled = true;
            }

            if let Some(err) = &state.autostart_error {
                ui.label(egui::RichText::new(err).size(12.0).color(theme::WARNING));
            }

            ui.add_space(6.0);
            ui.label("Папка с обоями:");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut state.settings.library_dir)
                        .desired_width(f32::INFINITY),
                )
                .changed()
            {
                power_changed = true;
            }

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if ui.button("Полностью закрыть движок").clicked() {
                    quit_all_clicked = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Готово").clicked() {
                        close_clicked = true;
                    }
                });
            });
        });

    if power_changed {
        state.sync_power_settings();
    }
    if video_quality_changed {
        state.reapply_active_videos();
    }
    if autostart_toggled {
        state.toggle_autostart();
    }
    if quit_all_clicked {
        state.shutdown_daemon();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    state.show_settings_modal = open && !close_clicked;
}