pub mod gallery;
pub mod inspector;
pub mod settings_modal;
pub mod sidebar;
pub mod state;
pub mod status_bar;
pub mod theme;
pub mod top_bar;

use std::time::Duration;

use eframe::egui;

pub struct WallpaperApp {
    state: state::UiState,
}

impl WallpaperApp {
    pub fn new(cc: &eframe::CreationContext<'_>, daemon_port: u16) -> Self {
        theme::apply_theme(&cc.egui_ctx);
        Self {
            state: state::UiState::init(daemon_port),
        }
    }
}

impl Drop for WallpaperApp {
    fn drop(&mut self) {
        self.state.persist();
    }
}

impl eframe::App for WallpaperApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui.ctx().request_repaint_after(Duration::from_millis(800));
        self.state.poll_daemon();
        self.state.thumbs.poll(ui.ctx());

        if ui.input(|i| i.viewport().close_requested()) {
            self.state.persist();
        }

        top_bar::show(ui, &mut self.state);
        status_bar::show(ui, &self.state);
        sidebar::show(ui, &mut self.state);
        inspector::show(ui, &mut self.state);
        gallery::show(ui, &mut self.state);

        settings_modal::show(ui.ctx(), &mut self.state);
    }
}