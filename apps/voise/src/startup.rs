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

#[cfg(not(target_os = "windows"))]
pub fn set_launch_at_startup(_enabled: bool) -> Result<(), String> {
    Ok(())
}
