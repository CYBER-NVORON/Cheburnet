use std::net::TcpListener;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;

pub fn is_admin() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::Security::{
            GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut return_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut return_len,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn relaunch_as_admin() -> bool {
    #[cfg(windows)]
    unsafe {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }

        let exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(_) => return false,
        };
        let verb: Vec<u16> = "runas\0".encode_utf16().collect();
        let file: Vec<u16> = exe
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let params: Vec<u16> = "--elevate-attempted\0".encode_utf16().collect();
        let res = ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            1, // SW_SHOWNORMAL
        );
        res > 32
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn is_elevation_error(err: &str) -> bool {
    let low = err.to_lowercase();
    low.contains("740") || low.contains("повышения") || low.contains("elevation")
}

/// Find an unused localhost TCP port starting at `preferred`.
pub fn find_free_port(preferred: u16, exclude: &[u16]) -> u16 {
    for offset in 0..80u16 {
        let cand = preferred.saturating_add(offset);
        if exclude.contains(&cand) {
            continue;
        }
        if TcpListener::bind(("127.0.0.1", cand)).is_ok() {
            return cand;
        }
    }
    if let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)) {
        if let Ok(addr) = listener.local_addr() {
            return addr.port();
        }
    }
    preferred
}

/// A PID alone can be reused; pair it with the Windows process creation time.
#[cfg(windows)]
fn process_creation_time(handle: windows_sys::Win32::Foundation::HANDLE) -> Option<u64> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetProcessTimes;
    unsafe {
        let mut created: FILETIME = std::mem::zeroed();
        let mut exited: FILETIME = std::mem::zeroed();
        let mut kernel: FILETIME = std::mem::zeroed();
        let mut user: FILETIME = std::mem::zeroed();
        (GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) != 0)
            .then_some(((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64)
    }
}

pub fn remember_process(child: &std::process::Child, path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        if let Some(created) = process_creation_time(child.as_raw_handle()) {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(path, format!("{} {}", child.id(), created));
        }
    }
    #[cfg(not(windows))]
    let _ = (child, path);
}

pub fn cleanup_owned_process(path: &Path) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_TERMINATE,
        };
        if let Ok(record) = std::fs::read_to_string(path) {
            let mut parts = record.split_whitespace();
            if let (Some(pid), Some(created)) = (
                parts.next().and_then(|v| v.parse::<u32>().ok()),
                parts.next().and_then(|v| v.parse::<u64>().ok()),
            ) {
                unsafe {
                    let handle = OpenProcess(
                        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | 0x00100000,
                        0,
                        pid,
                    );
                    if !handle.is_null() {
                        if process_creation_time(handle) == Some(created) {
                            TerminateProcess(handle, 1);
                            WaitForSingleObject(handle, 2000);
                        }
                        CloseHandle(handle);
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_file(path);
}

pub struct SingleInstance {
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
}

impl SingleInstance {
    pub fn acquire() -> std::io::Result<Option<Self>> {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
            use windows_sys::Win32::System::Threading::CreateMutexW;
            let id = crate::core::subscription::SubscriptionManager::sub_id(
                &crate::core::config::ConfigManager::app_data_dir()
                    .to_string_lossy()
                    .to_lowercase(),
            );
            let name: Vec<u16> = format!("Local\\CheburNet-{}\0", id)
                .encode_utf16()
                .collect();
            let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if handle.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(handle);
                return Ok(None);
            }
            Ok(Some(Self { handle }))
        }
        #[cfg(not(windows))]
        Ok(Some(Self {}))
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

pub fn apply_dark_window_theme() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::EnumThreadWindows;

        #[link(name = "dwmapi")]
        extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: HWND,
                dw_attribute: u32,
                pv_attribute: *const std::ffi::c_void,
                cb_attribute: u32,
            ) -> i32;
        }

        unsafe extern "system" fn enum_proc(hwnd: HWND, _lparam: LPARAM) -> BOOL {
            let dark: i32 = 1;
            let _ = DwmSetWindowAttribute(hwnd, 20, &dark as *const _ as *const _, 4);
            let caption_col: u32 = 0x00160F0B; // #0B0F16 in 0x00BBGGRR
            let _ = DwmSetWindowAttribute(hwnd, 35, &caption_col as *const _ as *const _, 4);
            let text_col: u32 = 0x00FCFAF8;
            let _ = DwmSetWindowAttribute(hwnd, 36, &text_col as *const _ as *const _, 4);
            1
        }

        EnumThreadWindows(GetCurrentThreadId(), Some(enum_proc), 0);
    }
}

/// Open native Windows file picker for `.exe` files (either `xray.exe` or Split Tunneling apps).
pub fn pick_exe_file(title: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    unsafe {
        use std::os::windows::ffi::OsStrExt;

        #[repr(C)]
        struct OpenFileNameW {
            l_struct_size: u32,
            hwnd_owner: isize,
            h_instance: isize,
            lpstr_filter: *const u16,
            lpstr_custom_filter: *mut u16,
            n_max_cust_filter: u32,
            n_filter_index: u32,
            lpstr_file: *mut u16,
            n_max_file: u32,
            lpstr_file_title: *mut u16,
            n_max_file_title: u32,
            lpstr_initial_dir: *const u16,
            lpstr_title: *const u16,
            flags: u32,
            n_file_offset: u16,
            n_file_extension: u16,
            lpstr_def_ext: *const u16,
            l_cust_data: isize,
            lpfn_hook: isize,
            lp_template_name: *const u16,
            pv_reserved: *mut std::ffi::c_void,
            dw_reserved: u32,
            flags_ex: u32,
        }

        #[link(name = "comdlg32")]
        extern "system" {
            fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
        }

        let mut file_buf = vec![0u16; 1024];
        let filter: Vec<u16> = "Executable (*.exe)\0*.exe\0All Files (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title_w: Vec<u16> = std::ffi::OsStr::new(title)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut ofn = OpenFileNameW {
            l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
            hwnd_owner: 0,
            h_instance: 0,
            lpstr_filter: filter.as_ptr(),
            lpstr_custom_filter: std::ptr::null_mut(),
            n_max_cust_filter: 0,
            n_filter_index: 1,
            lpstr_file: file_buf.as_mut_ptr(),
            n_max_file: file_buf.len() as u32,
            lpstr_file_title: std::ptr::null_mut(),
            n_max_file_title: 0,
            lpstr_initial_dir: std::ptr::null(),
            lpstr_title: title_w.as_ptr(),
            flags: 0x00080000 | 0x00001000 | 0x00000800 | 0x00000008, // EXPLORER | FILEMUSTEXIST | PATHMUSTEXIST | NOCHANGEDIR
            n_file_offset: 0,
            n_file_extension: 0,
            lpstr_def_ext: std::ptr::null(),
            l_cust_data: 0,
            lpfn_hook: 0,
            lp_template_name: std::ptr::null(),
            pv_reserved: std::ptr::null_mut(),
            dw_reserved: 0,
            flags_ex: 0,
        };

        if GetOpenFileNameW(&mut ofn) != 0 {
            let len = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
            if len > 0 {
                let s = String::from_utf16_lossy(&file_buf[..len]);
                return Some(PathBuf::from(s));
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        None
    }
}

/// Open native Windows folder picker dialog.
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    unsafe {
        use std::os::windows::ffi::OsStrExt;

        #[repr(C)]
        struct BrowseInfoW {
            hwnd_owner: isize,
            pidl_root: *const std::ffi::c_void,
            psz_display_name: *mut u16,
            lpsz_title: *const u16,
            ul_flags: u32,
            lpfn: isize,
            l_param: isize,
            i_image: i32,
        }

        #[link(name = "shell32")]
        extern "system" {
            fn SHBrowseForFolderW(lpbi: *mut BrowseInfoW) -> *mut std::ffi::c_void;
            fn SHGetPathFromIDListW(pidl: *const std::ffi::c_void, psz_path: *mut u16) -> i32;
        }
        #[link(name = "ole32")]
        extern "system" {
            fn CoTaskMemFree(pv: *mut std::ffi::c_void);
            fn CoInitializeEx(pv_reserved: *mut std::ffi::c_void, dw_co_init: u32) -> i32;
        }

        let _ = CoInitializeEx(std::ptr::null_mut(), 0x2); // COINIT_APARTMENTTHREADED

        let mut display = vec![0u16; 260];
        let title_w: Vec<u16> = std::ffi::OsStr::new(title)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut bi = BrowseInfoW {
            hwnd_owner: 0,
            pidl_root: std::ptr::null(),
            psz_display_name: display.as_mut_ptr(),
            lpsz_title: title_w.as_ptr(),
            ul_flags: 0x0001 | 0x0040, // BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE
            lpfn: 0,
            l_param: 0,
            i_image: 0,
        };

        let pidl = SHBrowseForFolderW(&mut bi);
        if !pidl.is_null() {
            let mut path_buf = vec![0u16; 1024];
            let ok = SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr());
            CoTaskMemFree(pidl);
            if ok != 0 {
                let len = path_buf.iter().position(|&c| c == 0).unwrap_or(0);
                if len > 0 {
                    return Some(PathBuf::from(String::from_utf16_lossy(&path_buf[..len])));
                }
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        None
    }
}

pub fn copy_to_clipboard(text: &str) {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        let _ = cb.set_text(text.to_string());
    }
}

/// Returns total (rx_bytes, tx_bytes) across non-loopback active interfaces
pub fn get_network_bytes() -> (u64, u64) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            FreeMibTable, GetIfTable2, MIB_IF_TABLE2,
        };
        use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;

        let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table_ptr) != 0 || table_ptr.is_null() {
            return (0, 0);
        }

        let num = (*table_ptr).NumEntries as usize;
        let rows = std::slice::from_raw_parts((*table_ptr).Table.as_ptr(), num);
        let mut rx_total: u64 = 0;
        let mut tx_total: u64 = 0;

        for row in rows {
            if row.Type == 24 || row.OperStatus != IfOperStatusUp {
                continue;
            }
            if row.InterfaceAndOperStatusFlags._bitfield & 1 != 0 {
                rx_total = rx_total.saturating_add(row.InOctets);
                tx_total = tx_total.saturating_add(row.OutOctets);
            }
        }

        FreeMibTable(table_ptr as *const _);
        (rx_total, tx_total)
    }
    #[cfg(not(windows))]
    {
        (0, 0)
    }
}

#[cfg(windows)]
pub fn attach_kill_on_exit(raw_handle: std::os::windows::io::RawHandle) {
    use std::sync::OnceLock;

    #[repr(C)]
    struct JobObjectBasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    struct JobObjectExtendedLimitInformation {
        basic_limit_information: JobObjectBasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(lp_job_attributes: *mut std::ffi::c_void, lp_name: *const u16)
            -> isize;
        fn SetInformationJobObject(
            h_job: isize,
            job_object_information_class: u32,
            lp_job_object_information: *const std::ffi::c_void,
            cb_job_object_information_length: u32,
        ) -> i32;
        fn AssignProcessToJobObject(h_job: isize, h_process: isize) -> i32;
    }

    const JOB_OBJECT_EXTENDED_LIMIT_INFO: u32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;

    static JOB_HANDLE: OnceLock<isize> = OnceLock::new();
    let job = *JOB_HANDLE.get_or_init(|| unsafe {
        let h = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
        if h != 0 {
            let mut info: JobObjectExtendedLimitInformation = std::mem::zeroed();
            info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                h,
                JOB_OBJECT_EXTENDED_LIMIT_INFO,
                &info as *const _ as *const _,
                std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
            );
        }
        h
    });

    if job != 0 {
        unsafe {
            AssignProcessToJobObject(job, raw_handle as isize);
        }
    }
}

pub fn enable_kill_switch_firewall() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        Command::new("netsh")
            .args([
                "advfirewall",
                "firewall",
                "add",
                "rule",
                "name=CheburNet_KillSwitch",
                "dir=out",
                "action=block",
                "enable=yes",
                "profile=any",
            ])
            .creation_flags(0x08000000)
            .output()
            .is_ok_and(|output| output.status.success())
    }
    #[cfg(not(windows))]
    false
}

pub fn disable_kill_switch_firewall() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("netsh")
            .args([
                "advfirewall",
                "firewall",
                "delete",
                "rule",
                "name=CheburNet_KillSwitch",
            ])
            .creation_flags(0x08000000)
            .output();
    }
}

pub fn open_folder(path: &Path) {
    #[cfg(windows)]
    {
        let _ = Command::new("explorer").arg(path).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}
