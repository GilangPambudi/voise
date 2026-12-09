pub fn trim_allocator() {
    unsafe {
        libmimalloc_sys::mi_collect(true);
    }
}

#[cfg(target_os = "windows")]
pub fn working_set_mb() -> f32 {
    use std::mem::size_of;
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;

    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    if ok.is_ok() {
        counters.WorkingSetSize as f32 / (1024.0 * 1024.0)
    } else {
        0.0
    }
}

#[cfg(not(target_os = "windows"))]
pub fn working_set_mb() -> f32 {
    0.0
}
