use crate::error::AudioError;
use crate::windows::ComGuard;
use std::mem::ManuallyDrop;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_DeviceDesc;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemAlloc, STGM_READWRITE};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows_core::{PCWSTR, PWSTR};

fn wide_string_propvariant(value: &str) -> Result<PROPVARIANT, AudioError> {
    let wide: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * std::mem::size_of::<u16>();
    let buffer = unsafe { CoTaskMemAlloc(bytes) } as *mut u16;
    if buffer.is_null() {
        return Err(AudioError::ComError("CoTaskMemAlloc failed".to_owned()));
    }
    unsafe { std::ptr::copy_nonoverlapping(wide.as_ptr(), buffer, wide.len()) };
    Ok(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_LPWSTR,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    pwszVal: PWSTR(buffer),
                },
            }),
        },
    })
}

pub fn rename_endpoint(endpoint_id: &str, new_name: &str) -> Result<(), AudioError> {
    let _com = ComGuard::new_mta();
    let com_err = |e: windows_core::Error| AudioError::ComError(e.to_string());

    let id_wide: Vec<u16> = endpoint_id.encode_utf16().chain(std::iter::once(0)).collect();
    let value = wide_string_propvariant(new_name)?;

    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(com_err)?;
        let device = enumerator
            .GetDevice(PCWSTR(id_wide.as_ptr()))
            .map_err(com_err)?;
        let store = device.OpenPropertyStore(STGM_READWRITE).map_err(com_err)?;
        store
            .SetValue(&PKEY_Device_DeviceDesc, &value)
            .map_err(com_err)?;
        store.Commit().map_err(com_err)?;
    }
    Ok(())
}
