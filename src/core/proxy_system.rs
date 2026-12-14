use std::path::{Path, PathBuf};

#[cfg(windows)]
use windows_sys::Win32::Networking::WinInet::{
    InternetQueryOptionW, InternetSetOptionW, INTERNET_OPTION_PER_CONNECTION_OPTION,
    INTERNET_OPTION_PROXY_SETTINGS_CHANGED, INTERNET_OPTION_REFRESH,
    INTERNET_OPTION_SETTINGS_CHANGED, INTERNET_PER_CONN_FLAGS, INTERNET_PER_CONN_FLAGS_UI,
    INTERNET_PER_CONN_OPTIONW, INTERNET_PER_CONN_OPTIONW_0, INTERNET_PER_CONN_OPTION_LISTW,
    INTERNET_PER_CONN_PROXY_BYPASS, INTERNET_PER_CONN_PROXY_SERVER, PROXY_TYPE_DIRECT,
    PROXY_TYPE_PROXY,
};

#[cfg(not(windows))]
const PROXY_TYPE_DIRECT: u32 = 0x00000001;
#[cfg(not(windows))]
const PROXY_TYPE_PROXY: u32 = 0x00000002;

pub struct SystemProxy;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct ProxySnapshot {
    server: String,
    was_enabled: bool,
    previous_server: Option<String>,
    previous_bypass: Option<String>,
}

fn snapshot_path() -> PathBuf {
    crate::core::config::ConfigManager::app_data_dir().join("proxy-backup.json")
}

fn is_cheburnet_proxy(server: &str) -> bool {
    let mut parts = server.trim().split(';');
    let (Some(http), Some(https), Some(socks), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    http.strip_prefix("http=127.0.0.1:")
        .is_some_and(|p| p.parse::<u16>().is_ok())
        && https
            .strip_prefix("https=127.0.0.1:")
            .is_some_and(|p| p.parse::<u16>().is_ok())
        && socks
            .strip_prefix("socks=127.0.0.1:")
            .is_some_and(|p| p.parse::<u16>().is_ok())
}

fn load_snapshot(path: &Path) -> Option<ProxySnapshot> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice::<ProxySnapshot>(&bytes).ok()
}

fn flags_with_manual_proxy(current_flags: u32) -> u32 {
    current_flags | PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY
}

fn flags_without_manual_proxy(current_flags: u32) -> u32 {
    (current_flags & !PROXY_TYPE_PROXY) | PROXY_TYPE_DIRECT
}

fn plan_disable(
    current_flags: u32,
    current_server: Option<&str>,
    snapshot: Option<&ProxySnapshot>,
) -> Option<(u32, Option<String>, Option<String>)> {
    let owned = current_server.is_some_and(is_cheburnet_proxy)
        || snapshot.is_some_and(|snap| current_server == Some(snap.server.as_str()))
        || (snapshot.is_some()
            && (current_flags & PROXY_TYPE_PROXY) != 0
            && current_server.is_none());
    if !owned {
        return None;
    }

    if let Some(snap) = snapshot.filter(|s| s.was_enabled) {
        if let Some(prev_server) = snap
            .previous_server
            .as_deref()
            .filter(|s| !is_cheburnet_proxy(s))
        {
            return Some((
                flags_with_manual_proxy(current_flags),
                Some(prev_server.to_string()),
                snap.previous_bypass.clone(),
            ));
        }
    }

    Some((flags_without_manual_proxy(current_flags), None, None))
}

impl SystemProxy {
    pub fn enable(
        http_port: u16,
        socks_port: u16,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let server = format!(
            "http=127.0.0.1:{};https=127.0.0.1:{};socks=127.0.0.1:{}",
            http_port, http_port, socks_port
        );
        let override_hosts = "<local>;127.*;192.168.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*";

        #[cfg(windows)]
        {
            let path = snapshot_path();
            let previous = load_snapshot(&path);
            let (current_flags, current_server, current_bypass) = query_per_conn_proxy()?;
            let already_owned = current_server.as_deref().is_some_and(is_cheburnet_proxy)
                || previous
                    .as_ref()
                    .is_some_and(|old| current_server.as_deref() == Some(old.server.as_str()));

            let snapshot = if already_owned {
                match previous {
                    Some(mut old)
                        if !old
                            .previous_server
                            .as_deref()
                            .is_some_and(is_cheburnet_proxy) =>
                    {
                        old.server = server.clone();
                        old
                    }
                    _ => ProxySnapshot {
                        server: server.clone(),
                        was_enabled: false,
                        previous_server: None,
                        previous_bypass: None,
                    },
                }
            } else {
                ProxySnapshot {
                    server: server.clone(),
                    was_enabled: (current_flags & PROXY_TYPE_PROXY) != 0,
                    previous_server: current_server,
                    previous_bypass: current_bypass,
                }
            };

            crate::core::config::atomic_write(&path, &serde_json::to_vec(&snapshot)?)?;
            if let Err(error) = apply_per_conn_proxy(
                flags_with_manual_proxy(current_flags),
                Some(&server),
                Some(override_hosts),
            ) {
                let _ = Self::disable();
                return Err(error);
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (server, override_hosts);
        }
        Ok(())
    }

    pub fn disable() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        #[cfg(windows)]
        {
            let path = snapshot_path();
            let snapshot = load_snapshot(&path);
            let (current_flags, current_server, _) = query_per_conn_proxy()?;
            if let Some((flags, server, bypass)) =
                plan_disable(current_flags, current_server.as_deref(), snapshot.as_ref())
            {
                apply_per_conn_proxy(flags, server.as_deref(), bypass.as_deref())?;
            }
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::remove_file(path.with_extension("json.bak"));
        }
        Ok(())
    }

    pub fn notify_windows() {
        #[cfg(windows)]
        unsafe {
            InternetSetOptionW(
                std::ptr::null_mut(),
                INTERNET_OPTION_SETTINGS_CHANGED,
                std::ptr::null_mut(),
                0,
            );
            InternetSetOptionW(
                std::ptr::null_mut(),
                INTERNET_OPTION_PROXY_SETTINGS_CHANGED,
                std::ptr::null_mut(),
                0,
            );
            InternetSetOptionW(
                std::ptr::null_mut(),
                INTERNET_OPTION_REFRESH,
                std::ptr::null_mut(),
                0,
            );
        }
    }
}

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(windows)]
unsafe fn take_global_wstr(ptr: *mut u16) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    let mut len = 0usize;
    while len < 32768 && *ptr.add(len) != 0 {
        len += 1;
    }
    let value = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
    windows_sys::Win32::Foundation::GlobalFree(ptr as *mut _);
    (!value.is_empty()).then_some(value)
}

#[cfg(windows)]
fn query_per_conn_proxy(
) -> Result<(u32, Option<String>, Option<String>), Box<dyn std::error::Error + Send + Sync>> {
    for flags_option in [INTERNET_PER_CONN_FLAGS_UI, INTERNET_PER_CONN_FLAGS] {
        let mut options = [
            INTERNET_PER_CONN_OPTIONW {
                dwOption: flags_option,
                Value: INTERNET_PER_CONN_OPTIONW_0 { dwValue: 0 },
            },
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_PROXY_SERVER,
                Value: INTERNET_PER_CONN_OPTIONW_0 {
                    pszValue: std::ptr::null_mut(),
                },
            },
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_PROXY_BYPASS,
                Value: INTERNET_PER_CONN_OPTIONW_0 {
                    pszValue: std::ptr::null_mut(),
                },
            },
        ];
        let mut list = INTERNET_PER_CONN_OPTION_LISTW {
            dwSize: std::mem::size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
            pszConnection: std::ptr::null_mut(),
            dwOptionCount: options.len() as u32,
            dwOptionError: 0,
            pOptions: options.as_mut_ptr(),
        };
        let mut list_size = list.dwSize;
        let ok = unsafe {
            InternetQueryOptionW(
                std::ptr::null_mut(),
                INTERNET_OPTION_PER_CONNECTION_OPTION,
                &mut list as *mut _ as *mut _,
                &mut list_size,
            )
        };
        if ok != 0 {
            let flags = unsafe { options[0].Value.dwValue };
            let server = unsafe { take_global_wstr(options[1].Value.pszValue) };
            let bypass = unsafe { take_global_wstr(options[2].Value.pszValue) };
            return Ok((flags, server, bypass));
        }
    }
    Err(std::io::Error::last_os_error().into())
}

#[cfg(windows)]
fn apply_per_conn_proxy(
    flags: u32,
    server: Option<&str>,
    bypass: Option<&str>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut server_w = server.map(to_wide);
    let mut bypass_w = bypass.map(to_wide);
    let mut options = [
        INTERNET_PER_CONN_OPTIONW {
            dwOption: INTERNET_PER_CONN_FLAGS,
            Value: INTERNET_PER_CONN_OPTIONW_0 { dwValue: flags },
        },
        INTERNET_PER_CONN_OPTIONW {
            dwOption: INTERNET_PER_CONN_PROXY_SERVER,
            Value: INTERNET_PER_CONN_OPTIONW_0 {
                pszValue: server_w
                    .as_mut()
                    .map_or(std::ptr::null_mut(), |v| v.as_mut_ptr()),
            },
        },
        INTERNET_PER_CONN_OPTIONW {
            dwOption: INTERNET_PER_CONN_PROXY_BYPASS,
            Value: INTERNET_PER_CONN_OPTIONW_0 {
                pszValue: bypass_w
                    .as_mut()
                    .map_or(std::ptr::null_mut(), |v| v.as_mut_ptr()),
            },
        },
    ];
    let mut list = INTERNET_PER_CONN_OPTION_LISTW {
        dwSize: std::mem::size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
        pszConnection: std::ptr::null_mut(),
        dwOptionCount: options.len() as u32,
        dwOptionError: 0,
        pOptions: options.as_mut_ptr(),
    };
    let ok = unsafe {
        InternetSetOptionW(
            std::ptr::null_mut(),
            INTERNET_OPTION_PER_CONNECTION_OPTION,
            &mut list as *mut _ as *mut _,
            list.dwSize,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    SystemProxy::notify_windows();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROXY_TYPE_AUTO_PROXY_URL: u32 = 0x00000004;
    const PROXY_TYPE_AUTO_DETECT: u32 = 0x00000008;

    #[test]
    fn recognizes_cheburnet_loopback_proxy_strings() {
        assert!(is_cheburnet_proxy(
            "http=127.0.0.1:10819;https=127.0.0.1:10819;socks=127.0.0.1:10818"
        ));
        assert!(!is_cheburnet_proxy(
            "http=127.0.0.1:8080;https=127.0.0.1:8080"
        ));
        assert!(!is_cheburnet_proxy("10.0.0.1:3128"));
    }

    #[test]
    fn preserves_auto_proxy_and_auto_detect_flags() {
        let base = PROXY_TYPE_AUTO_PROXY_URL | PROXY_TYPE_AUTO_DETECT;
        let enabled = flags_with_manual_proxy(base);
        assert_eq!(enabled, base | PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY);
        let disabled = flags_without_manual_proxy(enabled);
        assert_eq!(disabled, base | PROXY_TYPE_DIRECT);
    }

    #[test]
    fn plan_disable_handles_missing_corrupt_and_third_party_states() {
        let chebur = "http=127.0.0.1:10819;https=127.0.0.1:10819;socks=127.0.0.1:10818";
        let pac_flags = PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY | PROXY_TYPE_AUTO_PROXY_URL;

        // Missing or corrupt backup must still clear stuck CheburNet proxy while keeping PAC flag.
        assert_eq!(
            plan_disable(pac_flags, Some(chebur), None),
            Some((PROXY_TYPE_DIRECT | PROXY_TYPE_AUTO_PROXY_URL, None, None))
        );

        // Guard against a snapshot whose previous_server was already a CheburNet loopback proxy.
        let loopback_snap = ProxySnapshot {
            server: chebur.into(),
            was_enabled: true,
            previous_server: Some(chebur.into()),
            previous_bypass: Some("<local>".into()),
        };
        assert_eq!(
            plan_disable(pac_flags, Some(chebur), Some(&loopback_snap)),
            Some((PROXY_TYPE_DIRECT | PROXY_TYPE_AUTO_PROXY_URL, None, None))
        );

        // Restores a genuine user-configured proxy.
        let real_snap = ProxySnapshot {
            server: chebur.into(),
            was_enabled: true,
            previous_server: Some("corp-proxy:8080".into()),
            previous_bypass: Some("<local>;*.corp".into()),
        };
        assert_eq!(
            plan_disable(pac_flags, Some(chebur), Some(&real_snap)),
            Some((
                pac_flags,
                Some("corp-proxy:8080".into()),
                Some("<local>;*.corp".into())
            ))
        );

        // Leaves another app's proxy untouched.
        assert_eq!(
            plan_disable(pac_flags, Some("other-app:9000"), Some(&real_snap)),
            None
        );

        // Legacy v1 or corrupt backup parses as None without error.
        let dir = std::env::temp_dir().join(format!("cheburnet-snap-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let legacy = dir.join("proxy-backup.json");
        std::fs::write(&legacy, br#"{"server":"x","values":[]}"#).unwrap();
        assert_eq!(load_snapshot(&legacy), None);
        std::fs::write(&legacy, b"{broken").unwrap();
        assert_eq!(load_snapshot(&legacy), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "Temporarily changes WinINet proxy settings; run explicitly in isolation"]
    fn restores_original_windows_proxy_values() {
        let _environment = crate::core::config::TEST_ENV_LOCK.lock().unwrap();
        let home = std::env::temp_dir().join(format!("cheburnet-proxy-{}", uuid::Uuid::new_v4()));
        std::env::set_var("CHEBURNET_HOME", &home);
        let before = query_per_conn_proxy().unwrap();
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                let _ = SystemProxy::disable();
            }
        }
        let restore = Restore;
        SystemProxy::enable(63891, 63892).unwrap();
        SystemProxy::enable(63893, 63894).unwrap();
        assert!(snapshot_path().exists());
        SystemProxy::disable().unwrap();
        let after = query_per_conn_proxy().unwrap();
        assert_eq!(before, after);
        assert!(!snapshot_path().exists());
        drop(restore);
        std::fs::remove_dir_all(home).unwrap();
    }
}
