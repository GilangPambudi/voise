#[cfg(target_os = "windows")]
pub fn set_launch_at_startup(enabled: bool) -> Result<(), String> {
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegDeleteValueW, RegSetValueExW,
    };
    use windows_core::PCWSTR;

    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = "Voise\0".encode_utf16().collect();

    let command = if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        Some(format!("\"{}\" --minimized\0", exe.display()))
    } else {
        None
    };

    let mut hkey = HKEY::default();
    let open_err = unsafe {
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
    if open_err != ERROR_SUCCESS {
        return Err(format!("RegCreateKeyExW failed: {}", open_err.0));
    }

    let result = if let Some(command) = command {
        let mut bytes = Vec::with_capacity(command.len() * 2);
        for unit in command.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let set_err = unsafe {
            RegSetValueExW(
                hkey,
                PCWSTR(value_name.as_ptr()),
                None,
                REG_SZ,
                Some(&bytes),
            )
        };
        if set_err == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("RegSetValueExW failed: {}", set_err.0))
        }
    } else {
        let del_err = unsafe { RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr())) };
        if del_err == ERROR_SUCCESS || del_err == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(format!("RegDeleteValueW failed: {}", del_err.0))
        }
    };

    let _ = unsafe { RegCloseKey(hkey) };
    result
}

#[cfg(target_os = "linux")]
pub fn set_launch_at_startup(enabled: bool) -> Result<(), String> {
    let config_dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .ok_or_else(|| "HOME is not set".to_owned())?;
    let dir = config_dir.join("autostart");
    let path = dir.join("voise.desktop");
    if !enabled {
        return match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(&path, autostart_entry(&exe.to_string_lossy())).map_err(|e| e.to_string())
}

#[cfg(any(target_os = "linux", test))]
fn autostart_entry(exe: &str) -> String {
    let escaped = exe.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "[Desktop Entry]\nType=Application\nName=Voise\nComment=Voice Without Noise\nExec=\"{escaped}\" --minimized\nIcon=voise\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    )
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub fn set_launch_at_startup(_enabled: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_entry_quotes_the_executable() {
        let entry = autostart_entry("/opt/My Apps/voise");
        assert!(entry.contains("Exec=\"/opt/My Apps/voise\" --minimized\n"));
        assert!(entry.starts_with("[Desktop Entry]\nType=Application\n"));
    }
}
