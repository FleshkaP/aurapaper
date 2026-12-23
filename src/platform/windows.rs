use std::ffi::c_void;
use std::io::Error;
use std::ptr::{null, null_mut};
use std::sync::Once;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH, ScreenToClient};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, FindWindowExW,
    FindWindowW, GWL_STYLE, GetWindowLongPtrW, HTTRANSPARENT, HWND_BOTTOM, HWND_TOP, IDC_ARROW,
    LWA_ALPHA, LoadCursorW, MSG, PM_REMOVE, PeekMessageW, RegisterClassExW, SMTO_NORMAL, SW_HIDE,
    SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SendMessageTimeoutW, SetLayeredWindowAttributes, SetParent, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TranslateMessage, WM_CLOSE, WM_ERASEBKGND, WM_NCHITTEST, WNDCLASSEXW, WS_CHILD,
    WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use super::monitors::MonitorRect;

static REGISTER_CLASS: Once = Once::new();

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

enum DesktopTopology {
    /// Windows 10 / Windows 11 <= 23H2: отдельный top-level WorkerW за SHELLDLL_DefView
    ClassicWorkerW { workerw: HWND },
    /// Windows 11 24H2+: Progman владеет SHELLDLL_DefView и дочерним WorkerW
    Win11Raised {
        progman: HWND,
        defview: HWND,
        child_workerw: HWND,
    },
    /// Запасной вариант
    FallbackBottom,
}

unsafe extern "system" fn find_defview_parent(hwnd: HWND, lparam: LPARAM) -> i32 {
    let class_defview = to_wide("SHELLDLL_DefView");
    let defview = unsafe { FindWindowExW(hwnd, null_mut(), class_defview.as_ptr(), null()) };
    if !defview.is_null() {
        let out_ptr = lparam as *mut HWND;
        unsafe { *out_ptr = hwnd };
        return 0;
    }
    1
}

fn detect_desktop_topology() -> DesktopTopology {
    unsafe {
        let progman_cls = to_wide("Progman");
        let workerw_cls = to_wide("WorkerW");
        let defview_cls = to_wide("SHELLDLL_DefView");

        let progman = FindWindowW(progman_cls.as_ptr(), null());
        if !progman.is_null() {
            let mut result: usize = 0;
            SendMessageTimeoutW(
                progman,
                0x052C,
                0x0D,
                0x01,
                SMTO_NORMAL,
                1000,
                &mut result,
            );
            SendMessageTimeoutW(progman, 0x052C, 0, 0, SMTO_NORMAL, 1000, &mut result);
        }

        // 1. Классика (Win10 / Win11 <= 23H2): SHELLDLL_DefView лежит внутри WorkerW (не Progman)
        let mut defview_host: HWND = null_mut();
        EnumWindows(
            Some(find_defview_parent),
            (&mut defview_host as *mut HWND) as LPARAM,
        );

        if !defview_host.is_null() && defview_host != progman {
            let top_workerw = FindWindowExW(null_mut(), defview_host, workerw_cls.as_ptr(), null());
            if !top_workerw.is_null() {
                return DesktopTopology::ClassicWorkerW {
                    workerw: top_workerw,
                };
            }
        }

        // 2. Windows 11 24H2+ ("Raised Desktop"): всё внутри Progman
        if !progman.is_null() {
            let defview = FindWindowExW(progman, null_mut(), defview_cls.as_ptr(), null());
            if !defview.is_null() {
                let child_workerw =
                    FindWindowExW(progman, null_mut(), workerw_cls.as_ptr(), null());
                return DesktopTopology::Win11Raised {
                    progman,
                    defview,
                    child_workerw,
                };
            }
        }

        DesktopTopology::FallbackBottom
    }
}

unsafe extern "system" fn wallpaper_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_CLOSE => 0,
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe fn attach_as_child(hwnd: HWND, parent: HWND) -> bool {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let child_style = (style & !WS_POPUP) | WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;
        SetWindowLongPtrW(hwnd, GWL_STYLE, child_style as isize);

        let prev = SetParent(hwnd, parent);
        if prev.is_null() && Error::last_os_error().raw_os_error().unwrap_or(0) != 0 {
            let popup_style = (style & !WS_CHILD) | WS_POPUP;
            SetWindowLongPtrW(hwnd, GWL_STYLE, popup_style as isize);
            return false;
        }
        true
    }
}

pub struct DesktopWindow {
    hwnd: HWND,
    hinstance: *mut c_void,
    pub rect: MonitorRect,
    defview: HWND,
    child_workerw: HWND,
    is_raised_24h2: bool,
}

impl DesktopWindow {
    pub fn create(rect: MonitorRect) -> Result<Self, String> {
        unsafe {
            let hmod = GetModuleHandleW(null());
            let hinstance = hmod as *mut c_void;
            let class_name = to_wide("AuraPaperDesktopHost");

            REGISTER_CLASS.call_once(|| {
                let mut wc: WNDCLASSEXW = std::mem::zeroed();
                wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
                wc.lpfnWndProc = Some(wallpaper_wnd_proc);
                wc.hInstance = hinstance;
                wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
                wc.hbrBackground = GetStockObject(BLACK_BRUSH) as HBRUSH;
                wc.lpszClassName = class_name.as_ptr();
                RegisterClassExW(&wc);
            });

            let title = to_wide("AuraPaperHost");
            let topology = detect_desktop_topology();

            let use_layered = matches!(topology, DesktopTopology::Win11Raised { .. });
            let mut ex_style = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT;
            if use_layered {
                ex_style |= WS_EX_LAYERED;
            }

            // Сначала создаём самостоятельное WS_POPUP окно (без родителя из чужого процесса)
            let hwnd = CreateWindowExW(
                ex_style,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                rect.x,
                rect.y,
                rect.width as i32,
                rect.height as i32,
                null_mut(),
                null_mut(),
                hinstance,
                null(),
            );

            if hwnd.is_null() {
                return Err(format!(
                    "Не удалось создать Win32-окно: {}",
                    Error::last_os_error()
                ));
            }

            if use_layered {
                SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            }

            let (defview, child_workerw, is_raised_24h2) = match topology {
                DesktopTopology::ClassicWorkerW { workerw } => {
                    if attach_as_child(hwnd, workerw) {
                        let mut pt = POINT {
                            x: rect.x,
                            y: rect.y,
                        };
                        ScreenToClient(workerw, &mut pt);
                        SetWindowPos(
                            hwnd,
                            HWND_TOP,
                            pt.x,
                            pt.y,
                            rect.width as i32,
                            rect.height as i32,
                            SWP_NOACTIVATE | SWP_FRAMECHANGED,
                        );
                    } else {
                        SetWindowPos(
                            hwnd,
                            HWND_BOTTOM,
                            rect.x,
                            rect.y,
                            rect.width as i32,
                            rect.height as i32,
                            SWP_NOACTIVATE | SWP_FRAMECHANGED,
                        );
                    }
                    (null_mut(), null_mut(), false)
                }
                DesktopTopology::Win11Raised {
                    progman,
                    defview,
                    child_workerw,
                } => {
                    if attach_as_child(hwnd, progman) {
                        let mut pt = POINT {
                            x: rect.x,
                            y: rect.y,
                        };
                        ScreenToClient(progman, &mut pt);
                        SetWindowPos(
                            hwnd,
                            defview,
                            pt.x,
                            pt.y,
                            rect.width as i32,
                            rect.height as i32,
                            SWP_NOACTIVATE | SWP_FRAMECHANGED,
                        );
                        if !child_workerw.is_null() {
                            SetWindowPos(
                                child_workerw,
                                hwnd,
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                            );
                        }
                        (defview, child_workerw, true)
                    } else {
                        SetWindowPos(
                            hwnd,
                            HWND_BOTTOM,
                            rect.x,
                            rect.y,
                            rect.width as i32,
                            rect.height as i32,
                            SWP_NOACTIVATE | SWP_FRAMECHANGED,
                        );
                        (null_mut(), null_mut(), false)
                    }
                }
                DesktopTopology::FallbackBottom => {
                    SetWindowPos(
                        hwnd,
                        HWND_BOTTOM,
                        rect.x,
                        rect.y,
                        rect.width as i32,
                        rect.height as i32,
                        SWP_NOACTIVATE | SWP_FRAMECHANGED,
                    );
                    (null_mut(), null_mut(), false)
                }
            };

            Ok(Self {
                hwnd,
                hinstance,
                rect,
                defview,
                child_workerw,
                is_raised_24h2,
            })
        }
    }

    pub fn hwnd_isize(&self) -> isize {
        self.hwnd as isize
    }

    pub fn hinstance_isize(&self) -> isize {
        self.hinstance as isize
    }

    pub fn set_visible(&self, visible: bool) {
        unsafe {
            if visible {
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                if self.is_raised_24h2 && !self.defview.is_null() {
                    SetWindowPos(
                        self.hwnd,
                        self.defview,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    if !self.child_workerw.is_null() {
                        SetWindowPos(
                            self.child_workerw,
                            self.hwnd,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                    }
                }
            } else {
                ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    pub fn pump_messages() {
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

impl Drop for DesktopWindow {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                DestroyWindow(self.hwnd);
            }
            self.hwnd = null_mut();
        }
    }
}