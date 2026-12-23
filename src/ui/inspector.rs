use eframe::egui;

use crate::core::types::{FitMode, WallpaperKind};

use super::{state::UiState, theme};

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    let frame = egui::Frame::NONE
        .fill(theme::BG_SURFACE)
        .inner_margin(egui::Margin::same(14));

    egui::Panel::right("inspector")
        .default_size(310.0)
        .min_size(265.0)
        .max_size(380.0)
        .resizable(true)
        .frame(frame)
        .show(ui, |ui| {
            let selected_id = state.selected_wallpaper_id;
            let active_id = state.active_monitor().active_wallpaper_id;
            let monitor_name = state.active_monitor().name.clone();

            let Some(idx) =
                selected_id.and_then(|id| state.wallpapers.iter().position(|w| w.id == id))
            else {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        egui::RichText::new(
                            "Выберите обои в галерее,\nчтобы настроить параметры движка",
                        )
                        .color(theme::TEXT_MUTED),
                    );
                });
                return;
            };

            let item_snapshot = state.wallpapers[idx].clone();
            let thumb_tex_id = state.thumbs.texture(&item_snapshot).map(|t| t.id());
            let item_id = item_snapshot.id;
            let is_active = active_id == Some(item_id);

            let mut apply_clicked = false;
            let mut stop_clicked = false;
            let mut reset_clicked = false;
            let mut params_changed = false;
            let mut fav_changed = false;

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let item = &mut state.wallpapers[idx];

                    let preview_w = ui.available_width();
                    let preview_rect = ui
                        .allocate_exact_size(
                            egui::vec2(preview_w, preview_w * (9.0 / 16.0)),
                            egui::Sense::hover(),
                        )
                        .0;
                    let painter = ui.painter().with_clip_rect(preview_rect);

                    if let Some(tex_id) = thumb_tex_id {
                        let uv =
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                        painter.add(
                            egui::epaint::RectShape::filled(
                                preview_rect,
                                egui::CornerRadius::same(8),
                                egui::Color32::WHITE,
                            )
                            .with_texture(tex_id, uv),
                        );
                    } else {
                        theme::draw_preview_artwork(
                            &painter,
                            preview_rect,
                            item.accent_rgb,
                            item.kind,
                            8,
                        );
                    }

                    theme::draw_pill_badge(
                        &painter,
                        preview_rect.min + egui::vec2(10.0, 10.0),
                        false,
                        item.kind.label(),
                        theme::kind_color(item.kind),
                        egui::Color32::WHITE,
                    );
                    painter.rect_stroke(
                        preview_rect,
                        egui::CornerRadius::same(8),
                        egui::Stroke::new(1.0, theme::BORDER),
                        egui::StrokeKind::Inside,
                    );

                    ui.add_space(10.0);

                    ui.label(
                        egui::RichText::new(&item.title)
                            .size(16.5)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.label(
                        egui::RichText::new(format!("{} • {}", item.author, item.resolution))
                            .size(12.0)
                            .color(theme::TEXT_MUTED),
                    );
                    ui.label(
                        egui::RichText::new(&item.file_path)
                            .size(11.0)
                            .color(theme::TEXT_MUTED),
                    );

                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        let apply_text = if is_active {
                            format!("⏹ Стоп ({monitor_name})")
                        } else {
                            format!("Применить на {monitor_name}")
                        };
                        let apply_fill = if is_active {
                            theme::SUCCESS
                        } else {
                            theme::ACCENT
                        };
                        let apply_fg = if is_active {
                            theme::BG_BASE
                        } else {
                            egui::Color32::WHITE
                        };

                        let btn_w = (ui.available_width() - 44.0).max(120.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(apply_text).strong().color(apply_fg),
                                )
                                .fill(apply_fill)
                                .min_size(egui::vec2(btn_w, 34.0)),
                            )
                            .clicked()
                        {
                            if is_active {
                                stop_clicked = true;
                            } else {
                                apply_clicked = true;
                            }
                        }

                        let fav_icon = if item.favorite { "★" } else { "☆" };
                        let fav_color = if item.favorite {
                            theme::GOLD
                        } else {
                            theme::TEXT_PRIMARY
                        };
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new(fav_icon).color(fav_color))
                                    .min_size(egui::vec2(36.0, 34.0)),
                            )
                            .on_hover_text("Добавить в избранное")
                            .clicked()
                        {
                            item.favorite = !item.favorite;
                            fav_changed = true;
                        }
                    });

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(8.0);

                    ui.label(
                        egui::RichText::new("ПАРАМЕТРЫ ДВИЖКА")
                            .size(11.0)
                            .strong()
                            .color(theme::TEXT_MUTED),
                    );
                    ui.add_space(6.0);

                    let has_audio = matches!(item.kind, WallpaperKind::Video | WallpaperKind::Web);
                    if ui
                        .add_enabled(
                            has_audio,
                            egui::Slider::new(&mut item.volume, 0.0..=1.0)
                                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                                .text("Громкость"),
                        )
                        .on_disabled_hover_text("Звук доступен только для Видео и Web-сцен")
                        .changed()
                    {
                        params_changed = true;
                    }

                    let is_animated = item.kind != WallpaperKind::Image
                        || item.file_path.to_lowercase().ends_with(".gif");
                    if ui
                        .add_enabled(
                            is_animated,
                            egui::Slider::new(&mut item.speed, 0.25..=2.5)
                                .step_by(0.05)
                                .suffix("x")
                                .text("Скорость"),
                        )
                        .changed()
                    {
                        params_changed = true;
                    }

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("Масштаб:");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let prev_mode = item.fit_mode;
                            egui::ComboBox::from_id_salt("fit_mode_combo")
                                .width(175.0)
                                .selected_text(item.fit_mode.label())
                                .show_ui(ui, |ui| {
                                    for mode in [
                                        FitMode::Fill,
                                        FitMode::Fit,
                                        FitMode::FitBlur,
                                        FitMode::Stretch,
                                        FitMode::Center,
                                    ] {
                                        ui.selectable_value(
                                            &mut item.fit_mode,
                                            mode,
                                            mode.label(),
                                        );
                                    }
                                });
                            if item.fit_mode != prev_mode {
                                params_changed = true;
                            }
                        });
                    });

                    ui.add_space(4.0);
                    if ui
                        .add_enabled(
                            item.kind == WallpaperKind::Video,
                            egui::Checkbox::new(&mut item.loop_playback, "Зациклить видео"),
                        )
                        .changed()
                    {
                        params_changed = true;
                    }

                    ui.add_space(12.0);
                    if ui.button("Сбросить параметры").clicked() {
                        reset_clicked = true;
                    }
                });

            if reset_clicked {
                let item = &mut state.wallpapers[idx];
                item.volume = 0.25;
                item.speed = 1.0;
                item.fit_mode = FitMode::Fill;
                item.loop_playback = true;
                params_changed = true;
            }

            if params_changed {
                state.sync_params_for_wallpaper(item_id);
            } else if fav_changed {
                state.persist();
            }

            if apply_clicked {
                state.apply_to_active_monitor(item_id);
            } else if stop_clicked {
                state.stop_active_monitor();
            }
        });
}