use crate::{
    APP, CABLE_HOST, CABLE_MAX_BYTES, CABLE_PATH, CABLE_ZIP, EXE, PUBLISHER, RUN_KEY, RUN_VALUE,
    UNINSTALL_KEY, UNINSTALLER, VERSION, archive, cable_setup_name, is_vbcable_render_name,
    native_arch, same_path, user_data_dirs,
};
use std::ffi::c_void;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, HWND, LPARAM, WPARAM,
};
use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, IPersistFile,
};
use windows::Win32::System::LibraryLoader::{
    LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WRITE, REG_DWORD,
    REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegEnumKeyExW, RegEnumValueW, RegGetValueW,
    RegOpenKeyExW, RegSetValueExW,
};
use windows::Win32::System::RestartManager::{
    CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
    RmStartSession,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, INFINITE, OpenProcess, PROCESS_TERMINATE, TerminateProcess,
    WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_PublicDesktop,
    FOLDERID_UserProgramFiles, IShellLinkW, KF_FLAG_CREATE, SEE_MASK_NOASYNC,
    SEE_MASK_NOCLOSEPROCESS, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHELLEXECUTEINFOW, SHChangeNotify,
    SHGetKnownFolderPath, ShellExecuteExW, ShellExecuteW, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, PostMessageW, SW_SHOWNORMAL, WM_CLOSE,
};
use windows::core::{BOOL, GUID, Interface, PCWSTR, PWSTR};

const CABLE_RENDER_KEY: &str =
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\MMDevices\\Audio\\Render";
const DEVICE_STATE_NOT_PRESENT: u32 = 0x4;

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

fn pw(v: &[u16]) -> PCWSTR {
    PCWSTR(v.as_ptr())
}

fn err(e: windows::core::Error) -> String {
    e.to_string()
}

pub fn system_dlls_only() {
    unsafe {
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
}

pub fn init_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

pub fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_CREATE, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s.map(PathBuf::from)
    }
}

pub fn default_dir() -> Option<PathBuf> {
    known_folder(&FOLDERID_UserProgramFiles).map(|p| p.join(APP))
}

pub fn start_menu_link(machine: bool) -> Option<PathBuf> {
    let id = if machine {
        &FOLDERID_CommonPrograms
    } else {
        &FOLDERID_Programs
    };
    known_folder(id).map(|p| p.join(format!("{APP}.lnk")))
}

pub fn desktop_link(machine: bool) -> Option<PathBuf> {
    let id = if machine {
        &FOLDERID_PublicDesktop
    } else {
        &FOLDERID_Desktop
    };
    known_folder(id).map(|p| p.join(format!("{APP}.lnk")))
}

pub fn create_shortcut(link: &Path, target: &Path) -> Result<(), String> {
    let target_w = wide(target);
    let link_w = wide(link);
    let description = wide("Voise: Voice Without Noise");
    unsafe {
        let shell_link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(err)?;
        shell_link.SetPath(pw(&target_w)).map_err(err)?;
        if let Some(dir) = target.parent() {
            let dir_w = wide(dir);
            shell_link.SetWorkingDirectory(pw(&dir_w)).map_err(err)?;
        }
        shell_link.SetDescription(pw(&description)).map_err(err)?;
        shell_link
            .SetIconLocation(pw(&target_w), 0)
            .map_err(err)?;
        let file: IPersistFile = shell_link.cast().map_err(err)?;
        file.Save(pw(&link_w), true).map_err(err)
    }
}

pub fn refresh_icons() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}

fn root(machine: bool) -> HKEY {
    if machine {
        HKEY_LOCAL_MACHINE
    } else {
        HKEY_CURRENT_USER
    }
}

fn sz_bytes(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn set_value(key: HKEY, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> Result<(), String> {
    let name_w = wide(name);
    unsafe {
        RegSetValueExW(key, pw(&name_w), None, kind, Some(data))
            .ok()
            .map_err(err)
    }
}

pub fn register_uninstaller(dir: &Path, size_kb: u32, machine: bool) -> Result<(), String> {
    let key_w = wide(UNINSTALL_KEY);
    let mut key = HKEY::default();
    unsafe {
        RegCreateKeyExW(
            root(machine),
            pw(&key_w),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
        .ok()
        .map_err(err)?;
    }
    let exe = dir.join(EXE);
    let uninstall = dir.join(UNINSTALLER);
    let strings = [
        ("DisplayName", APP.to_string()),
        ("DisplayVersion", VERSION.to_string()),
        ("Publisher", PUBLISHER.to_string()),
        ("DisplayIcon", format!("{},0", exe.display())),
        ("InstallLocation", dir.display().to_string()),
        ("UninstallString", format!("\"{}\"", uninstall.display())),
        (
            "QuietUninstallString",
            format!("\"{}\" /S", uninstall.display()),
        ),
    ];
    let mut result = Ok(());
    for (name, value) in strings {
        result = result.and(set_value(key, name, REG_SZ, &sz_bytes(&value)));
    }
    for (name, value) in [("NoModify", 1u32), ("NoRepair", 1), ("EstimatedSize", size_kb)] {
        result = result.and(set_value(key, name, REG_DWORD, &value.to_le_bytes()));
    }
    unsafe {
        let _ = RegCloseKey(key);
    }
    result
}

fn read_string(hive: HKEY, subkey: &str, value: &str) -> Option<String> {
    let (sub_w, value_w) = (wide(subkey), wide(value));
    let mut buf = [0u16; 1024];
    let mut bytes = std::mem::size_of_val(&buf) as u32;
    let result = unsafe {
        RegGetValueW(
            hive,
            pw(&sub_w),
            pw(&value_w),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..len]);
    (!s.is_empty()).then_some(s)
}

fn registered(machine: bool, value: &str) -> Option<String> {
    read_string(root(machine), UNINSTALL_KEY, value)
}

pub fn registered_dir() -> Option<(PathBuf, bool)> {
    [false, true].into_iter().find_map(|machine| {
        registered(machine, "InstallLocation").map(|d| (PathBuf::from(d), machine))
    })
}

pub fn installed_version(dir: &Path) -> Option<String> {
    [false, true].into_iter().find_map(|machine| {
        let location = registered(machine, "InstallLocation")?;
        same_path(Path::new(&location), dir).then(|| registered(machine, "DisplayVersion"))?
    })
}

pub fn registered_scopes(dir: &Path) -> Vec<bool> {
    [false, true]
        .into_iter()
        .filter(|&machine| {
            registered(machine, "InstallLocation")
                .is_some_and(|location| same_path(Path::new(&location), dir))
        })
        .collect()
}

pub fn unregister_uninstaller(dir: &Path) {
    let key_w = wide(UNINSTALL_KEY);
    for machine in registered_scopes(dir) {
        unsafe {
            let _ = RegDeleteTreeW(root(machine), pw(&key_w));
        }
    }
}

pub fn remove_autostart(dir: &Path) {
    let Some(command) = read_string(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE) else {
        return;
    };
    let exe = dir.join(EXE).display().to_string().to_lowercase();
    if !command.to_lowercase().contains(&exe) {
        return;
    }
    let (key_w, value_w) = (wide(RUN_KEY), wide(RUN_VALUE));
    let mut key = HKEY::default();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, pw(&key_w), None, KEY_SET_VALUE, &mut key)
            == ERROR_SUCCESS
        {
            let _ = RegDeleteValueW(key, pw(&value_w));
            let _ = RegCloseKey(key);
        }
    }
}

pub fn running_from(dir: &Path) -> Vec<u32> {
    let files: Vec<Vec<u16>> = [dir.join(EXE), dir.join(EXE).with_extension("old")]
        .iter()
        .filter(|f| f.exists())
        .map(wide)
        .collect();
    if files.is_empty() {
        return Vec::new();
    }
    let names: Vec<PCWSTR> = files.iter().map(|f| pw(f)).collect();
    let mut pids = Vec::new();
    let mut session = 0u32;
    let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
    unsafe {
        if RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())) != ERROR_SUCCESS {
            return pids;
        }
        if RmRegisterResources(session, Some(&names), None, None) == ERROR_SUCCESS {
            let mut room = 4u32;
            for _ in 0..3 {
                let mut list = vec![RM_PROCESS_INFO::default(); room as usize];
                let (mut needed, mut count, mut reasons) = (0u32, room, 0u32);
                let result = RmGetList(
                    session,
                    &mut needed,
                    &mut count,
                    Some(list.as_mut_ptr()),
                    &mut reasons,
                );
                if result == ERROR_SUCCESS {
                    pids = list[..count.min(room) as usize]
                        .iter()
                        .map(|p| p.Process.dwProcessId)
                        .collect();
                    break;
                }
                if result != ERROR_MORE_DATA {
                    break;
                }
                room = needed.max(room) + 4;
            }
        }
        let _ = RmEndSession(session);
    }
    pids
}

fn close_windows(pids: &[u32]) {
    unsafe extern "system" fn each(window: HWND, data: LPARAM) -> BOOL {
        let pids = unsafe { *(data.0 as *const &[u32]) };
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(window, Some(&mut pid));
            if pids.contains(&pid) {
                let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        BOOL(1)
    }
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&pids as *const &[u32] as isize));
    }
}

fn end_processes(pids: &[u32]) {
    for &pid in pids {
        unsafe {
            if let Ok(process) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(process, 1);
                let _ = CloseHandle(process);
            }
        }
    }
}

pub fn close_running(dir: &Path) -> bool {
    let pause = || std::thread::sleep(std::time::Duration::from_millis(150));
    for (graceful, wait) in [(true, 8), (false, 20)] {
        let pids = running_from(dir);
        if pids.is_empty() {
            return true;
        }
        if graceful {
            close_windows(&pids);
        } else {
            end_processes(&pids);
        }
        for _ in 0..wait {
            if running_from(dir).is_empty() {
                pause();
                return true;
            }
            pause();
        }
    }
    running_from(dir).is_empty()
}

pub fn run_elevated(
    exe: &Path,
    args: &str,
    work_dir: Option<&Path>,
    wait: bool,
) -> Result<u32, String> {
    let (verb, file, params) = (wide("runas"), wide(exe), wide(args));
    let dir_w = work_dir.map(wide);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: pw(&verb),
        lpFile: pw(&file),
        lpParameters: pw(&params),
        lpDirectory: dir_w.as_deref().map_or(PCWSTR::null(), pw),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(err)?;
        if info.hProcess.is_invalid() {
            return Ok(0);
        }
        let mut code = 0u32;
        if wait {
            WaitForSingleObject(info.hProcess, INFINITE);
            let _ = GetExitCodeProcess(info.hProcess, &mut code);
        }
        let _ = CloseHandle(info.hProcess);
        Ok(code)
    }
}

pub fn open_url(url: &str) {
    let (verb, target) = (wide("open"), wide(url));
    unsafe {
        ShellExecuteW(
            None,
            pw(&verb),
            pw(&target),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub fn launch(exe: &Path, via_shell: bool) {
    let _ = if via_shell {
        std::process::Command::new("explorer.exe").arg(exe).spawn()
    } else {
        let mut command = std::process::Command::new(exe);
        if let Some(dir) = exe.parent() {
            command.current_dir(dir);
        }
        command.spawn()
    };
}

pub enum Access {
    Granted,
    Denied,
    Failed(String),
}

pub fn check_writable(dir: &Path) -> Access {
    let classify = |e: std::io::Error| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            Access::Denied
        } else {
            Access::Failed(e.to_string())
        }
    };
    if let Err(e) = std::fs::create_dir_all(dir) {
        return classify(e);
    }
    let probe = dir.join(format!(".voise-setup-{}.tmp", std::process::id()));
    match std::fs::File::create(&probe) {
        Ok(file) => {
            drop(file);
            let _ = std::fs::remove_file(&probe);
            Access::Granted
        }
        Err(e) => classify(e),
    }
}

pub fn temp_uninstaller() -> PathBuf {
    std::env::temp_dir().join(format!("voise-uninstall-{}.exe", std::process::id()))
}

pub fn remove_old_uninstallers() {
    let Ok(list) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    let me = std::env::current_exe().ok();
    for file in list.flatten() {
        let name = file.file_name();
        let name = name.to_string_lossy();
        let path = file.path();
        let is_old = name.starts_with("voise-uninstall-") && name.ends_with(".exe");
        if is_old && me.as_deref().is_none_or(|me| !same_path(me, &path)) {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub fn delete_user_data() {
    for dir in user_data_dirs() {
        let _ = std::fs::remove_dir_all(&dir);
        if let Some(parent) = dir.parent() {
            let _ = std::fs::remove_dir(parent);
        }
    }
}

fn utf16_value(data: &[u8]) -> String {
    let units: Vec<u16> = data
        .iter()
        .step_by(2)
        .zip(data.iter().skip(1).step_by(2))
        .map(|(&low, &high)| u16::from_le_bytes([low, high]))
        .take_while(|&unit| unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

fn endpoint_names_cable(properties: HKEY) -> bool {
    let mut index = 0u32;
    loop {
        let mut name = [0u16; 260];
        let mut name_len = name.len() as u32;
        let mut kind = 0u32;
        let mut data = vec![0u8; 2048];
        let mut data_len = data.len() as u32;
        let result = unsafe {
            RegEnumValueW(
                properties,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_len,
                None,
                Some(&mut kind),
                Some(data.as_mut_ptr()),
                Some(&mut data_len),
            )
        };
        index += 1;
        if result == ERROR_NO_MORE_ITEMS {
            return false;
        }
        if result == ERROR_MORE_DATA {
            continue;
        }
        if result != ERROR_SUCCESS || kind != REG_SZ.0 {
            continue;
        }
        let text = utf16_value(&data[..(data_len as usize).min(data.len())]);
        if is_vbcable_render_name(&text) {
            return true;
        }
    }
}

fn endpoint_is_present(endpoint: HKEY) -> bool {
    let value_w = wide("DeviceState");
    let mut state = 0u32;
    let mut bytes = 4u32;
    let result = unsafe {
        RegGetValueW(
            endpoint,
            PCWSTR::null(),
            pw(&value_w),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut state).cast()),
            Some(&mut bytes),
        )
    };
    result != ERROR_SUCCESS || state & DEVICE_STATE_NOT_PRESENT == 0
}

pub fn vbcable_installed() -> bool {
    let render_w = wide(CABLE_RENDER_KEY);
    let mut render = HKEY::default();
    unsafe {
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, pw(&render_w), None, KEY_READ, &mut render)
            != ERROR_SUCCESS
        {
            return false;
        }
    }
    let mut found = false;
    let mut index = 0u32;
    loop {
        let mut name = [0u16; 128];
        let mut name_len = name.len() as u32;
        let result = unsafe {
            RegEnumKeyExW(
                render,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                None,
                None,
            )
        };
        index += 1;
        if result == ERROR_NO_MORE_ITEMS {
            break;
        }
        if result != ERROR_SUCCESS {
            continue;
        }
        let endpoint_name = String::from_utf16_lossy(&name[..name_len as usize]);
        let (endpoint_w, properties_w) = (
            wide(&endpoint_name),
            wide(format!("{endpoint_name}\\Properties")),
        );
        let mut endpoint = HKEY::default();
        let mut properties = HKEY::default();
        unsafe {
            if RegOpenKeyExW(render, pw(&endpoint_w), None, KEY_READ, &mut endpoint)
                != ERROR_SUCCESS
            {
                continue;
            }
            let present = endpoint_is_present(endpoint);
            let _ = RegCloseKey(endpoint);
            if !present {
                continue;
            }
            if RegOpenKeyExW(render, pw(&properties_w), None, KEY_READ, &mut properties)
                != ERROR_SUCCESS
            {
                continue;
            }
            found = endpoint_names_cable(properties);
            let _ = RegCloseKey(properties);
        }
        if found {
            break;
        }
    }
    unsafe {
        let _ = RegCloseKey(render);
    }
    found
}

struct Internet(*mut c_void);

impl Drop for Internet {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

pub fn download(
    host: &str,
    path: &str,
    dest: &Path,
    max_bytes: u64,
    cancel: &AtomicBool,
    progress: &dyn Fn(u64, u64),
) -> Result<(), String> {
    let agent = wide(format!("Voise Setup/{VERSION}"));
    let (host_w, verb, object) = (wide(host), wide("GET"), wide(path));
    let net = |e: windows::core::Error| format!("The download failed: {e}");
    unsafe {
        let session = Internet(WinHttpOpen(
            pw(&agent),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if session.0.is_null() {
            return Err("Couldn't start an internet connection.".into());
        }
        let _ = WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 30_000);
        let connection = Internet(WinHttpConnect(
            session.0,
            pw(&host_w),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ));
        if connection.0.is_null() {
            return Err(format!("Couldn't connect to {host}."));
        }
        let request = Internet(WinHttpOpenRequest(
            connection.0,
            pw(&verb),
            pw(&object),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err(format!("Couldn't ask {host} for the file."));
        }
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(net)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(net)?;
        let mut status = 0u32;
        let mut size = 4u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut size,
            std::ptr::null_mut(),
        )
        .map_err(net)?;
        if status != 200 {
            return Err(format!("{host} answered with status {status}."));
        }
        let mut total = 0u32;
        let mut size = 4u32;
        let known = WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut total).cast()),
            &mut size,
            std::ptr::null_mut(),
        )
        .is_ok();
        let total = if known { u64::from(total) } else { 0 };
        if total > max_bytes {
            return Err("The file is larger than expected.".into());
        }
        let mut file = std::fs::File::create(dest)
            .map_err(|e| format!("Couldn't write {}: {e}", dest.display()))?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut done = 0u64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled.".into());
            }
            let mut read = 0u32;
            WinHttpReadData(
                request.0,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut read,
            )
            .map_err(net)?;
            if read == 0 {
                break;
            }
            file.write_all(&buf[..read as usize])
                .map_err(|e| format!("Couldn't write {}: {e}", dest.display()))?;
            done += u64::from(read);
            if done > max_bytes {
                return Err("The file is larger than expected.".into());
            }
            progress(done, total);
        }
        file.flush()
            .map_err(|e| format!("Couldn't write {}: {e}", dest.display()))?;
        if done == 0 || (total != 0 && done != total) {
            return Err("The download was cut short.".into());
        }
    }
    Ok(())
}

pub enum CableOutcome {
    Installed,
    Finished,
    Failed(String),
    Cancelled,
}

pub fn install_vbcable(cancel: &AtomicBool, report: &dyn Fn(&str, u32)) -> CableOutcome {
    let base = std::env::temp_dir().join("voise-vbcable");
    let _ = std::fs::remove_dir_all(&base);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let work = base.join(stamp.to_string());
    if let Err(e) = std::fs::create_dir_all(&work) {
        return CableOutcome::Failed(format!("Couldn't create {}: {e}", work.display()));
    }
    let outcome = install_vbcable_in(&work, cancel, report);
    let _ = std::fs::remove_dir_all(&base);
    outcome
}

fn install_vbcable_in(work: &Path, cancel: &AtomicBool, report: &dyn Fn(&str, u32)) -> CableOutcome {
    report("Downloading VB-CABLE from vb-audio.com", 0);
    let zip = work.join(CABLE_ZIP);
    let fetched = download(
        CABLE_HOST,
        CABLE_PATH,
        &zip,
        CABLE_MAX_BYTES,
        cancel,
        &|done, total| {
            let permille = if total == 0 {
                0
            } else {
                (done * 600 / total) as u32
            };
            report("Downloading VB-CABLE from vb-audio.com", permille);
        },
    );
    if let Err(e) = fetched {
        return if cancel.load(Ordering::Relaxed) {
            CableOutcome::Cancelled
        } else {
            CableOutcome::Failed(e)
        };
    }
    report("Unpacking VB-CABLE", 650);
    let pack = work.join("pack");
    if let Err(e) = archive::extract_all(&zip, &pack) {
        return CableOutcome::Failed(format!("Couldn't unpack the download: {e}"));
    }
    let setup_name = cable_setup_name(&native_arch());
    let setup = pack.join(setup_name);
    if !setup.is_file() {
        return CableOutcome::Failed(format!("The download doesn't contain {setup_name}."));
    }
    report(
        "VB-Audio's setup is open: click \"Install Driver\" in its window",
        700,
    );
    if let Err(e) = run_elevated(&setup, "", Some(&pack), true) {
        return CableOutcome::Failed(format!("VB-Audio's setup couldn't be started: {e}"));
    }
    report("Checking for VB-CABLE", 950);
    if vbcable_installed() {
        CableOutcome::Installed
    } else {
        CableOutcome::Finished
    }
}
