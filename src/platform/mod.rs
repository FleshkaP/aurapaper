pub mod autostart;
pub mod fullscreen;
pub mod monitors;
pub mod tray;

#[cfg(windows)]
pub mod windows;

#[cfg(not(windows))]
pub mod windows {
    use super::monitors::MonitorRect;

    pub struct DesktopWindow {
        pub rect: MonitorRect,
    }

    impl DesktopWindow {
        pub fn create(rect: MonitorRect) -> Result<Self, String> {
            Ok(Self { rect })
        }

        pub fn hwnd_isize(&self) -> isize {
            0
        }

        pub fn hinstance_isize(&self) -> isize {
            0
        }

        pub fn set_visible(&self, _visible: bool) {}
        pub fn pump_messages() {}
    }
}

#[cfg(windows)]
pub fn trim_process_memory() {
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

#[cfg(not(windows))]
pub fn trim_process_memory() {}