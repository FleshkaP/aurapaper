#[cfg(windows)]
mod imp {
    use std::ptr::null_mut;

    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey,
        RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };

    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const VALUE_NAME: &str = "AuraPaper";

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn is_enabled() -> bool {
        unsafe {
            let subkey = to_wide(RUN_SUBKEY);
            let value_name = to_wide(VALUE_NAME);
            let mut hkey: HKEY = null_mut();
            let rc = RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_QUERY_VALUE,
                &mut hkey,
            );
            if rc != 0 {
                return false;
            }
            let rc_q = RegQueryValueExW(
                hkey,
                value_name.as_ptr(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            RegCloseKey(hkey);
            rc_q == 0
        }
    }

    pub fn set_enabled(enabled: bool) -> Result<(), String> {
        unsafe {
            let subkey = to_wide(RUN_SUBKEY);
            let value_name = to_wide(VALUE_NAME);
            let mut hkey: HKEY = null_mut();
            let rc = RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            );
            if rc != 0 {
                return Err(format!("Не удалось открыть ветку реестра Run (код {rc})"));
            }

            let res = if enabled {
                let exe = std::env::current_exe()
                    .map_err(|e| format!("Не удалось определить путь к exe: {e}"))?;
                let cmd_line = format!("\"{}\" --minimized", exe.display());
                let wide = to_wide(&cmd_line);
                let byte_len = (wide.len() * std::mem::size_of::<u16>()) as u32;
                let rc_set = RegSetValueExW(
                    hkey,
                    value_name.as_ptr(),
                    0,
                    REG_SZ,
                    wide.as_ptr() as *const u8,
                    byte_len,
                );
                if rc_set == 0 {
                    Ok(())
                } else {
                    Err(format!("Ошибка записи автозапуска в реестр (код {rc_set})"))
                }
            } else {
                let rc_del = RegDeleteValueW(hkey, value_name.as_ptr());
                // 0 = OK, 2 = ERROR_FILE_NOT_FOUND
                if rc_del == 0 || rc_del == 2 {
                    Ok(())
                } else {
                    Err(format!("Ошибка удаления автозапуска (код {rc_del})"))
                }
            };

            RegCloseKey(hkey);
            res
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn is_enabled() -> bool {
        false
    }

    pub fn set_enabled(_enabled: bool) -> Result<(), String> {
        Ok(())
    }
}

pub use imp::{is_enabled, set_enabled};