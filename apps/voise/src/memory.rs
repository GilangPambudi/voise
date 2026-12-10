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

#[cfg(target_os = "linux")]
pub fn working_set_mb() -> f32 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| parse_vm_rss_kb(&status))
        .map_or(0.0, |kb| kb as f32 / 1024.0)
}

#[cfg(any(target_os = "linux", test))]
fn parse_vm_rss_kb(status: &str) -> Option<u64> {
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|value| value.parse().ok())
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub fn working_set_mb() -> f32 {
    0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_resident_set_from_proc_status() {
        let status = "Name:\tvoise\nVmPeak:\t  900000 kB\nVmRSS:\t   38912 kB\nThreads:\t12\n";
        assert_eq!(parse_vm_rss_kb(status), Some(38_912));
        assert_eq!(parse_vm_rss_kb("Name:\tvoise\n"), None);
    }
}
