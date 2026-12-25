//! Windows startup (HKCU Run registry) helpers for hidden-to-tray autostart.

use std::path::Path;

pub const AUTOSTART_ARG: &str = "--autostart";
#[cfg(windows)]
const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const VALUE_NAME: &str = "Semester";

/// Builds the quoted Windows Run command string for silent tray startup.
pub fn build_run_command(exe_path: &Path) -> String {
    format!("\"{}\" {AUTOSTART_ARG}", exe_path.display())
}

/// Returns true if process argv includes `--autostart`.
pub fn has_autostart_arg<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().any(|arg| arg.as_ref() == AUTOSTART_ARG)
}

#[cfg(windows)]
mod imp {
    use super::{RUN_SUBKEY, VALUE_NAME, build_run_command};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW,
    };
    use windows::core::PCWSTR;

    fn encode_wide_z(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        let subkey = encode_wide_z(RUN_SUBKEY);
        let value_name = encode_wide_z(VALUE_NAME);

        if enable {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Failed to locate app executable: {e}"))?;
            let command = build_run_command(&exe);
            let wide = encode_wide_z(&command);
            let bytes = unsafe {
                std::slice::from_raw_parts(
                    wide.as_ptr() as *const u8,
                    wide.len() * std::mem::size_of::<u16>(),
                )
            };

            let mut hkey = HKEY::default();
            let err = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    PCWSTR(subkey.as_ptr()),
                    None,
                    PCWSTR::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_SET_VALUE,
                    None,
                    &mut hkey,
                    None,
                )
            };
            if err.0 != 0 {
                return Err(format!("Failed to open Windows startup key (code {})", err.0));
            }
            let write_err = unsafe {
                RegSetValueExW(hkey, PCWSTR(value_name.as_ptr()), None, REG_SZ, Some(bytes))
            };
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            if write_err.0 != 0 {
                return Err(format!(
                    "Failed to write Windows startup entry (code {})",
                    write_err.0
                ));
            }
            Ok(())
        } else {
            let mut hkey = HKEY::default();
            let err = unsafe {
                RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    PCWSTR(subkey.as_ptr()),
                    None,
                    KEY_SET_VALUE,
                    &mut hkey,
                )
            };
            if err == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            if err.0 != 0 {
                return Err(format!("Failed to open Windows startup key (code {})", err.0));
            }
            let del_err = unsafe { RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr())) };
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            if del_err.0 != 0 && del_err != ERROR_FILE_NOT_FOUND {
                return Err(format!(
                    "Failed to remove Windows startup entry (code {})",
                    del_err.0
                ));
            }
            Ok(())
        }
    }

    pub fn is_enabled() -> bool {
        let subkey = encode_wide_z(RUN_SUBKEY);
        let value_name = encode_wide_z(VALUE_NAME);
        let mut hkey = HKEY::default();
        let err = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                None,
                KEY_READ,
                &mut hkey,
            )
        };
        if err.0 != 0 {
            return false;
        }
        let mut cb_data: u32 = 0;
        let query_err = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(value_name.as_ptr()),
                None,
                None,
                None,
                Some(&mut cb_data),
            )
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        query_err.0 == 0 && cb_data > 2
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn set_enabled(_enable: bool) -> Result<(), String> {
        Ok(())
    }

    pub fn is_enabled() -> bool {
        false
    }
}

pub use imp::{is_enabled, set_enabled};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn formats_quoted_autostart_command() {
        let cmd = build_run_command(&PathBuf::from(
            r"C:\Users\me\AppData\Local\Semester\Semester.exe",
        ));
        assert_eq!(
            cmd,
            "\"C:\\Users\\me\\AppData\\Local\\Semester\\Semester.exe\" --autostart"
        );
    }

    #[test]
    fn detects_autostart_flag_exact_match() {
        assert!(has_autostart_arg(["Semester.exe", "--autostart"]));
        assert!(!has_autostart_arg(["Semester.exe"]));
        assert!(!has_autostart_arg(["Semester.exe", "--autostart-foo"]));
    }
}
