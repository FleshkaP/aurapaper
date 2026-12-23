use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowWindow,
    TogglePause,
    Quit,
}

pub struct AppTray {
    _tray: TrayIcon,
    open_id: MenuId,
    pause_id: MenuId,
    quit_id: MenuId,
    pause_item: MenuItem,
}

impl AppTray {
    pub fn create() -> Result<Self, String> {
        let menu = Menu::new();
        let open_item = MenuItem::new("Открыть AuraPaper", true, None);
        let pause_item = MenuItem::new("Пауза обоев", true, None);
        let quit_item = MenuItem::new("Выход", true, None);

        let open_id = open_item.id().clone();
        let pause_id = pause_item.id().clone();
        let quit_id = quit_item.id().clone();

        menu.append(&open_item)
            .map_err(|e| format!("Ошибка меню трея: {e}"))?;
        menu.append(&pause_item)
            .map_err(|e| format!("Ошибка меню трея: {e}"))?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| format!("Ошибка меню трея: {e}"))?;
        menu.append(&quit_item)
            .map_err(|e| format!("Ошибка меню трея: {e}"))?;

        let icon = Icon::from_rgba(render_app_icon_rgba(32), 32, 32)
            .map_err(|e| format!("Ошибка иконки трея: {e}"))?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("AuraPaper — Живые обои")
            .with_icon(icon)
            .build()
            .map_err(|e| format!("Не удалось создать иконку в трее: {e}"))?;

        Ok(Self {
            _tray: tray,
            open_id,
            pause_id,
            quit_id,
            pause_item,
        })
    }

    pub fn set_paused_label(&self, paused: bool) {
        let text = if paused {
            "Продолжить обои"
        } else {
            "Пауза обоев"
        };
        self.pause_item.set_text(text);
    }

    pub fn poll_events(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();

        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            let show = matches!(
                ev,
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } | TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            );
            if show {
                actions.push(TrayAction::ShowWindow);
            }
        }

        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.open_id {
                actions.push(TrayAction::ShowWindow);
            } else if ev.id == self.pause_id {
                actions.push(TrayAction::TogglePause);
            } else if ev.id == self.quit_id {
                actions.push(TrayAction::Quit);
            }
        }

        actions
    }
}

pub fn render_app_icon_rgba(size: u32) -> Vec<u8> {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let center = (size as f32 - 1.0) * 0.5;
    let half = size as f32 * 0.3125;
    let corner_r = size as f32 * 0.17;
    let max_px = size as f32 * 0.38;

    for y in 0..size {
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            let dx = (x as f32 - center).abs();
            let dy = (y as f32 - center).abs();

            if dx > half && dy > half {
                let dist = (dx - half).hypot(dy - half);
                if dist > corner_r {
                    continue;
                }
            }

            let t = (x + y) as f32 / ((size - 1) * 2) as f32;
            let mut r = (90.0 + t * 130.0) as u8;
            let mut g = (85.0 - t * 20.0) as u8;
            let mut b = (240.0 - t * 80.0) as u8;

            let px = x as f32 - size as f32 * 0.35;
            let py = y as f32 - size as f32 * 0.5;
            if px >= 0.0 && px <= max_px && py.abs() <= (max_px - px) * 0.65 {
                r = 255;
                g = 255;
                b = 255;
            }

            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = 255;
        }
    }

    rgba
}

#[cfg(windows)]
pub fn bring_window_to_front_by_title(title: &str) -> bool {
    use std::ptr::null;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };

    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let hwnd = FindWindowW(null(), wide.as_ptr());
        if hwnd.is_null() {
            return false;
        }
        ShowWindow(hwnd, SW_RESTORE);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        true
    }
}

#[cfg(not(windows))]
pub fn bring_window_to_front_by_title(_title: &str) -> bool {
    false
}