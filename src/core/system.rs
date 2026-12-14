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

#[cfg(windows)]
pub fn apply_dark_window_theme(hwnd: windows_sys::Win32::Foundation::HWND) {
    unsafe {
        use windows_sys::Win32::Foundation::HWND;

        #[link(name = "dwmapi")]
        extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: HWND,
                dw_attribute: u32,
                pv_attribute: *const std::ffi::c_void,
                cb_attribute: u32,
            ) -> i32;
        }

        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(hwnd, 20, &dark as *const _ as *const _, 4);
        let caption_col: u32 = 0x00160F0B; // #0B0F16 in 0x00BBGGRR
        let _ = DwmSetWindowAttribute(hwnd, 35, &caption_col as *const _ as *const _, 4);
        let text_col: u32 = 0x00FCFAF8;
        let _ = DwmSetWindowAttribute(hwnd, 36, &text_col as *const _ as *const _, 4);
    }
}

#[cfg(windows)]
pub fn defer_paint_during_window_move(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{RedrawWindow, RDW_INTERNALPAINT};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, WM_EXITSIZEMOVE, WM_MOVING, WM_NCDESTROY, WM_PAINT,
    };

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        subclass_id: usize,
        moving: usize,
    ) -> LRESULT {
        unsafe {
            match message {
                WM_MOVING if moving == 0 => {
                    SetWindowSubclass(hwnd, Some(window_proc), subclass_id, 1);
                }
                // Let DWM carry the existing frame while the Win32 move loop processes input.
                WM_PAINT if moving != 0 => return DefWindowProcW(hwnd, message, wparam, lparam),
                WM_EXITSIZEMOVE if moving != 0 => {
                    SetWindowSubclass(hwnd, Some(window_proc), subclass_id, 0);
                    RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_INTERNALPAINT);
                }
                WM_NCDESTROY => {
                    RemoveWindowSubclass(hwnd, Some(window_proc), subclass_id);
                }
                _ => {}
            }
            DefSubclassProc(hwnd, message, wparam, lparam)
        }
    }

    unsafe { SetWindowSubclass(hwnd, Some(window_proc), 0, 0) };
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

pub fn stop_child_gracefully(child: &mut std::process::Child) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }
    #[cfg(windows)]
    {
        use std::sync::Mutex;
        use windows_sys::Win32::System::Console::{
            AttachConsole, FreeConsole, GenerateConsoleCtrlEvent, GetConsoleProcessList,
            GetStdHandle, SetConsoleCtrlHandler, SetStdHandle, CTRL_BREAK_EVENT, STD_ERROR_HANDLE,
            STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
        };
        static CONSOLE_LOCK: Mutex<()> = Mutex::new(());
        let sent = {
            let _guard = CONSOLE_LOCK.lock().unwrap();
            unsafe {
                let mut pids = [0u32; 1];
                // Never detach an existing console (e.g. cargo test runner).
                if GetConsoleProcessList(pids.as_mut_ptr(), 1) == 0 {
                    let old_in = GetStdHandle(STD_INPUT_HANDLE);
                    let old_out = GetStdHandle(STD_OUTPUT_HANDLE);
                    let old_err = GetStdHandle(STD_ERROR_HANDLE);
                    if AttachConsole(child.id()) != 0 {
                        let _ = SetConsoleCtrlHandler(None, 1);
                        let ok = GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, child.id()) != 0;
                        let _ = FreeConsole();
                        // AttachConsole/FreeConsole leaves stale closed PEB std handles in GUI apps.
                        let _ = SetStdHandle(STD_INPUT_HANDLE, old_in);
                        let _ = SetStdHandle(STD_OUTPUT_HANDLE, old_out);
                        let _ = SetStdHandle(STD_ERROR_HANDLE, old_err);
                        let _ = SetConsoleCtrlHandler(None, 0);
                        ok
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
        };
        if sent {
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
            while std::time::Instant::now() < deadline {
                match child.try_wait() {
                    Ok(Some(_)) => return,
                    Ok(None) => std::thread::sleep(std::time::Duration::from_millis(25)),
                    Err(_) => break,
                }
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(windows)]
static KILL_SWITCH_ENGINE: std::sync::Mutex<Option<usize>> = std::sync::Mutex::new(None);

pub fn enable_kill_switch_firewall() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::{
            FwpmEngineClose0, FwpmEngineOpen0, FwpmFilterAdd0, FWPM_CONDITION_IP_REMOTE_ADDRESS,
            FWPM_DISPLAY_DATA0, FWPM_FILTER0, FWPM_FILTER_CONDITION0,
            FWPM_LAYER_ALE_AUTH_CONNECT_V4, FWPM_LAYER_ALE_AUTH_CONNECT_V6, FWPM_SESSION0,
            FWPM_SESSION_FLAG_DYNAMIC, FWP_ACTION_BLOCK, FWP_ACTION_PERMIT, FWP_CONDITION_VALUE0,
            FWP_CONDITION_VALUE0_0, FWP_MATCH_EQUAL, FWP_UINT8, FWP_V4_ADDR_AND_MASK,
            FWP_V4_ADDR_MASK, FWP_V6_ADDR_AND_MASK, FWP_V6_ADDR_MASK, FWP_VALUE0, FWP_VALUE0_0,
        };

        let mut guard = KILL_SWITCH_ENGINE.lock().unwrap();
        if guard.is_some() {
            return true;
        }

        let mut session: FWPM_SESSION0 = std::mem::zeroed();
        session.flags = FWPM_SESSION_FLAG_DYNAMIC;
        let mut engine: HANDLE = std::ptr::null_mut();
        // RPC_C_AUTHN_WINNT = 10
        if FwpmEngineOpen0(std::ptr::null(), 10, std::ptr::null(), &session, &mut engine) != 0
            || engine.is_null()
        {
            return false;
        }

        let name: Vec<u16> = "CheburNet Kill Switch\0".encode_utf16().collect();
        let mut display = FWPM_DISPLAY_DATA0 {
            name: name.as_ptr() as *mut u16,
            description: std::ptr::null_mut(),
        };

        let add_filter = |layer, weight: u8, action: u32, cond: *mut FWPM_FILTER_CONDITION0, count: u32| -> u32 {
            let mut filter: FWPM_FILTER0 = std::mem::zeroed();
            filter.displayData = display;
            filter.layerKey = layer;
            filter.weight = FWP_VALUE0 {
                r#type: FWP_UINT8,
                Anonymous: FWP_VALUE0_0 { uint8: weight },
            };
            filter.numFilterConditions = count;
            filter.filterCondition = cond;
            filter.action.r#type = action;
            let mut filter_id = 0u64;
            FwpmFilterAdd0(engine, &filter, std::ptr::null_mut(), &mut filter_id)
        };

        let lan_v4: [(u32, u32); 5] = [
            (0x7F000000, 0xFF000000), // 127.0.0.0/8
            (0x0A000000, 0xFF000000), // 10.0.0.0/8
            (0xAC100000, 0xFFF00000), // 172.16.0.0/12
            (0xC0A80000, 0xFFFF0000), // 192.168.0.0/16
            (0xA9FE0000, 0xFFFF0000), // 169.254.0.0/16
        ];
        for (addr, mask) in lan_v4 {
            let mut v4 = FWP_V4_ADDR_AND_MASK { addr, mask };
            let mut cond = FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_IP_REMOTE_ADDRESS,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_V4_ADDR_MASK,
                    Anonymous: FWP_CONDITION_VALUE0_0 {
                        v4AddrMask: &mut v4,
                    },
                },
            };
            if add_filter(
                FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                2,
                FWP_ACTION_PERMIT,
                &mut cond,
                1,
            ) != 0
            {
                FwpmEngineClose0(engine);
                return false;
            }
        }
        if add_filter(
            FWPM_LAYER_ALE_AUTH_CONNECT_V4,
            1,
            FWP_ACTION_BLOCK,
            std::ptr::null_mut(),
            0,
        ) != 0
        {
            FwpmEngineClose0(engine);
            return false;
        }

        let lan_v6: [([u8; 16], u8); 3] = [
            ([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], 128), // ::1/128
            ([0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 10), // fe80::/10
            ([0xfc, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 7), // fc00::/7
        ];
        for (addr, prefix_length) in lan_v6 {
            let mut v6 = FWP_V6_ADDR_AND_MASK {
                addr,
                prefixLength: prefix_length,
            };
            let mut cond = FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_IP_REMOTE_ADDRESS,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_V6_ADDR_MASK,
                    Anonymous: FWP_CONDITION_VALUE0_0 {
                        v6AddrMask: &mut v6,
                    },
                },
            };
            if add_filter(
                FWPM_LAYER_ALE_AUTH_CONNECT_V6,
                2,
                FWP_ACTION_PERMIT,
                &mut cond,
                1,
            ) != 0
            {
                FwpmEngineClose0(engine);
                return false;
            }
        }
        if add_filter(
            FWPM_LAYER_ALE_AUTH_CONNECT_V6,
            1,
            FWP_ACTION_BLOCK,
            std::ptr::null_mut(),
            0,
        ) != 0
        {
            FwpmEngineClose0(engine);
            return false;
        }

        let _ = &mut display;
        *guard = Some(engine as usize);
        true
    }
    #[cfg(not(windows))]
    false
}

pub fn disable_kill_switch_firewall() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::FwpmEngineClose0;

        let engine = KILL_SWITCH_ENGINE.lock().unwrap().take();
        if let Some(handle) = engine {
            FwpmEngineClose0(handle as HANDLE);
        }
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
