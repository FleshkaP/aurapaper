#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OcclusionReason {
    None,
    Fullscreen,
    Maximized,
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
    };
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed,
    };

    use super::OcclusionReason;

    pub fn is_on_battery() -> bool {
        unsafe {
            let mut sps: SYSTEM_POWER_STATUS = std::mem::zeroed();
            if GetSystemPowerStatus(&mut sps) != 0 {
                return sps.ACLineStatus == 0;
            }
            false
        }
    }

    fn is_ignored_window(hwnd: HWND) -> bool {
        unsafe {
            let mut buf = [0u16; 128];
            let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if len > 0 {
                let cls = String::from_utf16_lossy(&buf[..len as usize]);
                if matches!(
                    cls.as_str(),
                    "Progman"
                        | "WorkerW"
                        | "Shell_TrayWnd"
                        | "Shell_SecondaryTrayWnd"
                        | "NotifyIconOverflowWindow"
                        | "Windows.UI.Core.CoreWindow"
                        | "ForegroundStaging"
                ) {
                    return true;
                }
            }

            let mut title_buf = [0u16; 128];
            let tlen = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
            if tlen > 0 {
                let title = String::from_utf16_lossy(&title_buf[..tlen as usize]);
                if title.starts_with("AuraPaper") {
                    return true;
                }
            }
            false
        }
    }

    pub fn detect_occlusion(
        check_fullscreen: bool,
        check_maximized: bool,
        _unused: isize,
    ) -> OcclusionReason {
        if !check_fullscreen && !check_maximized {
            return OcclusionReason::None;
        }

        unsafe {
            let fg = GetForegroundWindow();
            if fg.is_null() {
                return OcclusionReason::None;
            }

            let mut pid: u32 = 0;
            GetWindowThreadProcessId(fg, &mut pid);
            if pid == std::process::id() {
                return OcclusionReason::None;
            }

            if IsWindowVisible(fg) == 0 || IsIconic(fg) != 0 {
                return OcclusionReason::None;
            }

            if is_ignored_window(fg) {
                return OcclusionReason::None;
            }

            let hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTOPRIMARY);
            if hmon.is_null() {
                return OcclusionReason::None;
            }

            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(hmon, &mut mi) == 0 {
                return OcclusionReason::None;
            }

            let mut wr: RECT = std::mem::zeroed();
            if GetWindowRect(fg, &mut wr) == 0 {
                return OcclusionReason::None;
            }

            if check_fullscreen {
                let covers_monitor = wr.left <= mi.rcMonitor.left + 1
                    && wr.top <= mi.rcMonitor.top + 1
                    && wr.right >= mi.rcMonitor.right - 1
                    && wr.bottom >= mi.rcMonitor.bottom - 1;
                if covers_monitor {
                    return OcclusionReason::Fullscreen;
                }
            }

            if check_maximized {
                if IsZoomed(fg) != 0 {
                    return OcclusionReason::Maximized;
                }
                let inter_w =
                    (wr.right.min(mi.rcWork.right) - wr.left.max(mi.rcWork.left)).max(0) as i64;
                let inter_h =
                    (wr.bottom.min(mi.rcWork.bottom) - wr.top.max(mi.rcWork.top)).max(0) as i64;
                let work_area = ((mi.rcWork.right - mi.rcWork.left).max(1) as i64)
                    * ((mi.rcWork.bottom - mi.rcWork.top).max(1) as i64);
                // Пауза при любом открытом окне, перекрывающем >= 12% экрана
                if (inter_w * inter_h) * 100 >= work_area * 12 {
                    return OcclusionReason::Maximized;
                }
            }

            OcclusionReason::None
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::OcclusionReason;

    pub fn is_on_battery() -> bool {
        false
    }

    pub fn detect_occlusion(
        _check_fullscreen: bool,
        _check_maximized: bool,
        _unused: isize,
    ) -> OcclusionReason {
        OcclusionReason::None
    }
}

pub use imp::{detect_occlusion, is_on_battery};