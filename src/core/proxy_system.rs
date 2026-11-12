#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

#[cfg(windows)]
#[link(name = "wininet")]
extern "system" {
    fn InternetSetOptionW(
        h_internet: *mut std::ffi::c_void,
        dw_option: u32,
        lp_buffer: *mut std::ffi::c_void,
        dw_buffer_length: u32,
    ) -> i32;
}

#[cfg(windows)]
const INTERNET_OPTION_SETTINGS_CHANGED: u32 = 39;
#[cfg(windows)]
const INTERNET_OPTION_REFRESH: u32 = 37;

pub struct SystemProxy;

#[cfg(windows)]
#[derive(serde::Serialize, serde::Deserialize)]
struct ProxySnapshot {
    server: String,
    values: Vec<(String, Option<(u32, Vec<u8>)>)>,
}

#[cfg(windows)]
fn snapshot_path() -> std::path::PathBuf {
    crate::core::config::ConfigManager::app_data_dir().join("proxy-backup.json")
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
            let previous = if path.exists() {
                Some(serde_json::from_slice::<ProxySnapshot>(&std::fs::read(
                    &path,
                )?)?)
            } else {
                None
            };
            let current = internet_reg_value("ProxyServer", None)?;
            let still_owned = previous.as_ref().is_some_and(|old| {
                let bytes: Vec<u8> = to_wide(&old.server)
                    .iter()
                    .flat_map(|c| c.to_le_bytes())
                    .collect();
                current
                    .as_ref()
                    .is_some_and(|(_, current)| current == &bytes)
            });
            let mut snapshot = if still_owned {
                previous.unwrap()
            } else {
                let mut values = Vec::new();
                for key in ["ProxyEnable", "ProxyServer", "ProxyOverride"] {
                    values.push((key.to_string(), internet_reg_value(key, None)?));
                }
                ProxySnapshot {
                    server: server.clone(),
                    values,
                }
            };
            snapshot.server = server.clone();
            crate::core::config::atomic_write(&path, &serde_json::to_vec(&snapshot)?)?;
            let result = (|| {
                set_internet_reg_sz("ProxyServer", &server)?;
                set_internet_reg_sz("ProxyOverride", override_hosts)?;
                set_internet_reg_dword("ProxyEnable", 1)
            })();
            if let Err(error) = result {
                let _ = Self::disable();
                return Err(error);
            }
            Self::notify_windows();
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
            if !path.exists() {
                return Ok(());
            }
            let snapshot: ProxySnapshot = serde_json::from_slice(&std::fs::read(&path)?)?;
            let current = internet_reg_value("ProxyServer", None)?;
            let owned: Vec<u8> = to_wide(&snapshot.server)
                .iter()
                .flat_map(|c| c.to_le_bytes())
                .collect();
            // Another application may have taken over the system proxy meanwhile.
            if current.as_ref().is_some_and(|(_, bytes)| bytes == &owned) {
                for (key, value) in &snapshot.values {
                    internet_reg_value(key, Some(value.as_ref()))?;
                }
            }
            std::fs::remove_file(&path)?;
            let _ = std::fs::remove_file(path.with_extension("json.bak"));
            Self::notify_windows();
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
                INTERNET_OPTION_REFRESH,
                std::ptr::null_mut(),
                0,
            );
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Temporarily changes HKCU proxy settings; run explicitly in isolation"]
    fn restores_original_windows_proxy_values() {
        let _environment = crate::core::config::TEST_ENV_LOCK.lock().unwrap();
        let home = std::env::temp_dir().join(format!("cheburnet-proxy-{}", uuid::Uuid::new_v4()));
        std::env::set_var("CHEBURNET_HOME", &home);
        let keys = ["ProxyEnable", "ProxyServer", "ProxyOverride"];
        let before: Vec<_> = keys
            .iter()
            .map(|key| internet_reg_value(key, None).unwrap())
            .collect();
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
        let after: Vec<_> = keys
            .iter()
            .map(|key| internet_reg_value(key, None).unwrap())
            .collect();
        assert_eq!(before, after);
        assert!(!snapshot_path().exists());
        drop(restore);
        std::fs::remove_dir_all(home).unwrap();
    }
}

#[cfg(windows)]
fn internet_reg_value(
    name: &str,
    write: Option<Option<&(u32, Vec<u8>)>>,
) -> Result<Option<(u32, Vec<u8>)>, Box<dyn std::error::Error + Send + Sync>> {
    use windows_sys::Win32::System::Registry::*;
    let subkey = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings");
    let name = to_wide(name);
    let mut key: HKEY = std::ptr::null_mut();
    unsafe {
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            &mut key,
        );
        if status != 0 {
            return Err(std::io::Error::from_raw_os_error(status as i32).into());
        }
        let result = if let Some(value) = write {
            let status = match value {
                Some((kind, bytes)) => RegSetValueExW(
                    key,
                    name.as_ptr(),
                    0,
                    *kind,
                    bytes.as_ptr(),
                    bytes.len() as u32,
                ),
                None => RegDeleteValueW(key, name.as_ptr()),
            };
            if status == 0 || status == 2 {
                Ok(None)
            } else {
                Err(std::io::Error::from_raw_os_error(status as i32).into())
            }
        } else {
            let mut kind = 0;
            let mut len = 0;
            let status = RegQueryValueExW(
                key,
                name.as_ptr(),
                std::ptr::null(),
                &mut kind,
                std::ptr::null_mut(),
                &mut len,
            );
            if status == 2 {
                Ok(None)
            } else if status != 0 {
                Err(std::io::Error::from_raw_os_error(status as i32).into())
            } else {
                let mut bytes = vec![0; len as usize];
                let status = RegQueryValueExW(
                    key,
                    name.as_ptr(),
                    std::ptr::null(),
                    &mut kind,
                    bytes.as_mut_ptr(),
                    &mut len,
                );
                bytes.truncate(len as usize);
                if status == 0 {
                    Ok(Some((kind, bytes)))
                } else {
                    Err(std::io::Error::from_raw_os_error(status as i32).into())
                }
            }
        };
        RegCloseKey(key);
        result
    }
}

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(windows)]
fn set_internet_reg_dword(
    name: &str,
    val: u32,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_DWORD,
    };

    let subkey = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings");
    let val_name = to_wide(name);
    let mut hkey: HKEY = std::ptr::null_mut();

    unsafe {
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if status != 0 {
            return Err(format!("RegOpenKeyExW failed: {}", status).into());
        }
        let bytes = val.to_le_bytes();
        let set_status = RegSetValueExW(
            hkey,
            val_name.as_ptr(),
            0,
            REG_DWORD,
            bytes.as_ptr(),
            bytes.len() as u32,
        );
        RegCloseKey(hkey);
        if set_status != 0 {
            return Err(format!("RegSetValueExW failed: {}", set_status).into());
        }
    }
    Ok(())
}

#[cfg(windows)]
fn set_internet_reg_sz(
    name: &str,
    val: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ,
    };

    let subkey = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings");
    let val_name = to_wide(name);
    let wide_val = to_wide(val);
    let mut hkey: HKEY = std::ptr::null_mut();

    unsafe {
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if status != 0 {
            return Err(format!("RegOpenKeyExW failed: {}", status).into());
        }
        let byte_len = (wide_val.len() * 2) as u32;
        let set_status = RegSetValueExW(
            hkey,
            val_name.as_ptr(),
            0,
            REG_SZ,
            wide_val.as_ptr() as *const u8,
            byte_len,
        );
        RegCloseKey(hkey);
        if set_status != 0 {
            return Err(format!("RegSetValueExW failed: {}", set_status).into());
        }
    }
    Ok(())
}
