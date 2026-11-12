use crate::core::config::ConfigManager;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

const XRAY_RELEASE_API: &str = "https://api.github.com/repos/XTLS/Xray-core/releases/latest";
const XRAY_FALLBACK_URL: &str =
    "https://github.com/XTLS/Xray-core/releases/download/v26.11.9/Xray-windows-64.zip";
const WINTUN_URL: &str = "https://www.wintun.net/builds/wintun-0.14.1.zip";
const ZAPRET_RELEASE_API: &str =
    "https://api.github.com/repos/Flowseal/zapret-discord-youtube/releases/latest";
const ZAPRET_IPSET_URL: &str = "https://raw.githubusercontent.com/Flowseal/zapret-discord-youtube/main/.service/ipset-service.txt";
const ZAPRET_HOSTS_URL: &str =
    "https://raw.githubusercontent.com/Flowseal/zapret-discord-youtube/main/.service/hosts";

pub struct CoreDownloader;

impl CoreDownloader {
    pub fn managed_xray_dir() -> PathBuf {
        ConfigManager::app_data_dir().join("tools").join("xray")
    }

    pub fn managed_xray_exe() -> PathBuf {
        Self::managed_xray_dir().join("xray.exe")
    }

    pub fn managed_zapret_dir() -> PathBuf {
        ConfigManager::app_data_dir().join("tools").join("zapret")
    }

    pub fn download_xray(
        progress: impl Fn(&str),
    ) -> Result<PathBuf, Box<dyn std::error::Error + Send + Sync>> {
        progress("Поиск последней версии Xray-core...");
        let download_url = match fetch_github_asset_url(XRAY_RELEASE_API, "Xray-windows-64.zip") {
            Ok((tag, url)) => {
                progress(&format!("Скачивание Xray-core {}...", tag));
                url
            }
            Err(_) => {
                progress("Скачивание Xray-core v26.11.9...");
                XRAY_FALLBACK_URL.to_string()
            }
        };

        let bytes = download_bytes(&download_url)?;
        progress("Распаковка Xray-core и баз GeoIP/GeoSite...");

        let installed_dir = Self::managed_xray_dir();
        let target_dir =
            installed_dir.with_file_name(format!("xray-update-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&target_dir)?;
        let _cleanup = StagingCleanup(target_dir.clone());
        if installed_dir.join("wintun.dll").is_file() {
            fs::copy(
                installed_dir.join("wintun.dll"),
                target_dir.join("wintun.dll"),
            )?;
        }

        let reader = Cursor::new(bytes);
        let mut archive = zip::ZipArchive::new(reader)?;
        if archive.len() > 10000
            || archive
                .decompressed_size()
                .is_some_and(|size| size > 512 * 1024 * 1024)
        {
            return Err("Архив превышает допустимый размер распаковки".into());
        }
        for i in 0..archive.len() {
            let mut file = archive.by_index(i)?;
            let name = file.name().to_string();
            if file.is_dir() {
                continue;
            }
            let file_name = Path::new(&name)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            if matches!(file_name, "xray.exe" | "geoip.dat" | "geosite.dat") {
                let out_path = target_dir.join(file_name);
                let mut out = fs::File::create(&out_path)?;
                std::io::copy(&mut file, &mut out)?;
            }
        }

        // Also download wintun.dll if missing so TUN mode works independently of Happ
        let wintun_dest = target_dir.join("wintun.dll");
        if !wintun_dest.exists() {
            progress("Загрузка драйвера Wintun (для TUN)...");
            if let Ok(wt_bytes) = download_bytes(WINTUN_URL) {
                if let Ok(mut wt_arch) = zip::ZipArchive::new(Cursor::new(wt_bytes)) {
                    for i in 0..wt_arch.len() {
                        if let Ok(mut f) = wt_arch.by_index(i) {
                            let fname = f.name().to_lowercase();
                            if fname.ends_with("amd64/wintun.dll") {
                                if let Ok(mut out) = fs::File::create(&wintun_dest) {
                                    let _ = std::io::copy(&mut f, &mut out);
                                }
                                break;
                            }
                        }
                    }
                }
            }
        }

        let exe_path = target_dir.join("xray.exe");
        if !exe_path.is_file() {
            return Err("Не удалось извлечь xray.exe из архива".into());
        }

        install_directory(&target_dir, &installed_dir)?;
        progress("Xray-core готов к работе!");
        Ok(Self::managed_xray_exe())
    }

    pub fn download_zapret(
        progress: impl Fn(&str),
    ) -> Result<PathBuf, Box<dyn std::error::Error + Send + Sync>> {
        progress("Поиск последней версии Zapret...");
        let (tag, url) = fetch_github_asset_url(ZAPRET_RELEASE_API, ".zip")?;
        progress(&format!("Скачивание Zapret {}...", tag));

        let bytes = download_bytes(&url)?;
        progress("Распаковка Zapret...");

        let installed_dir = Self::managed_zapret_dir();
        let target_dir =
            installed_dir.with_file_name(format!("zapret-update-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&target_dir)?;
        let _cleanup = StagingCleanup(target_dir.clone());

        let reader = Cursor::new(bytes);
        let mut archive = zip::ZipArchive::new(reader)?;
        if archive.len() > 10000
            || archive
                .decompressed_size()
                .is_some_and(|size| size > 512 * 1024 * 1024)
        {
            return Err("Архив превышает допустимый размер распаковки".into());
        }
        for i in 0..archive.len() {
            let mut file = archive.by_index(i)?;
            let Some(enclosed) = file.enclosed_name().map(|p| p.to_path_buf()) else {
                continue;
            };
            let out_path = target_dir.join(&enclosed);
            if file.is_dir() {
                fs::create_dir_all(&out_path)?;
            } else {
                if let Some(parent) = out_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                let mut out = fs::File::create(&out_path)?;
                std::io::copy(&mut file, &mut out)?;
            }
        }

        // Find root inside extracted dir (might be inside a subfolder)
        let root = find_zapret_root(&target_dir).ok_or("В архиве не найден Zapret")?;
        if !root.join("bin").join("winws.exe").is_file() {
            return Err("В архиве не найден bin/winws.exe; предыдущая установка сохранена".into());
        }
        if let Some(old_root) = find_zapret_root(&installed_dir) {
            if let Ok(entries) = fs::read_dir(old_root.join("lists")) {
                fs::create_dir_all(root.join("lists"))?;
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    let text = name.to_string_lossy();
                    if entry.path().is_file()
                        && (text.contains("-user") || text.contains("-custom"))
                    {
                        fs::copy(entry.path(), root.join("lists").join(name))?;
                    }
                }
            }
        }
        let relative_root = root.strip_prefix(&target_dir)?.to_path_buf();
        install_directory(&target_dir, &installed_dir)?;
        progress("Zapret установлен!");
        Ok(installed_dir.join(relative_root))
    }

    pub fn update_ipset(
        zapret_root: &Path,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let bytes = download_bytes(ZAPRET_IPSET_URL)?;
        let list_file = zapret_root.join("lists").join("ipset-all.txt");
        if let Some(parent) = list_file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&list_file, bytes)?;
        Ok(())
    }

    pub fn update_hosts() -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let remote_bytes = download_bytes(ZAPRET_HOSTS_URL)?;
        let remote_text = String::from_utf8_lossy(&remote_bytes).trim().to_string();
        if remote_text.is_empty() {
            return Err("Пустой файл hosts от Flowseal".into());
        }

        let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        let hosts_path = PathBuf::from(sys_root)
            .join("System32")
            .join("drivers")
            .join("etc")
            .join("hosts");
        let current = fs::read_to_string(&hosts_path).unwrap_or_default();

        let begin = "# CheburNet Flowseal zapret hosts BEGIN";
        let end = "# CheburNet Flowseal zapret hosts END";
        let block = format!("{}\n{}\n{}", begin, remote_text, end);

        let updated = if let (Some(b_idx), Some(e_idx)) = (current.find(begin), current.find(end)) {
            let mut s = String::new();
            s.push_str(&current[..b_idx]);
            s.push_str(&block);
            s.push_str(&current[e_idx + end.len()..]);
            s
        } else {
            format!("{}\n\n{}\n", current.trim_end(), block)
        };

        fs::write(&hosts_path, updated)?;
        Ok("Файл hosts обновлён".to_string())
    }
}

fn fetch_github_asset_url(
    api_url: &str,
    asset_match: &str,
) -> Result<(String, String), Box<dyn std::error::Error + Send + Sync>> {
    let resp = ureq::get(api_url)
        .set("User-Agent", "CheburNet/2.0")
        .set("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(12))
        .call()?;

    let text = resp.into_string()?;
    let json: serde_json::Value = serde_json::from_str(&text)?;
    let tag = json["tag_name"].as_str().unwrap_or("latest").to_string();
    let assets = json["assets"].as_array().ok_or("No assets in release")?;

    for asset in assets {
        let name = asset["name"].as_str().unwrap_or("");
        if name.contains(asset_match) && !name.ends_with(".dgst") {
            if let Some(url) = asset["browser_download_url"].as_str() {
                return Ok((tag, url.to_string()));
            }
        }
    }
    Err(format!("Asset matching '{}' not found", asset_match).into())
}

fn download_bytes(url: &str) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>> {
    let resp = ureq::get(url)
        .set("User-Agent", "CheburNet/2.0")
        .timeout(std::time::Duration::from_secs(120))
        .call()?;
    let mut reader = resp.into_reader().take(128 * 1024 * 1024 + 1);
    let mut buf = Vec::new();
    reader.read_to_end(&mut buf)?;
    if buf.len() > 128 * 1024 * 1024 {
        return Err("Размер загрузки превышает 128 МБ".into());
    }
    Ok(buf)
}

pub fn find_zapret_root(base: &Path) -> Option<PathBuf> {
    if !base.exists() {
        return None;
    }
    if base.join("service.bat").exists() || base.join("bin").exists() {
        return Some(base.to_path_buf());
    }
    if let Ok(entries) = fs::read_dir(base) {
        for entry in entries.filter_map(Result::ok) {
            let p = entry.path();
            if p.is_dir() && (p.join("service.bat").exists() || p.join("bin").exists()) {
                return Some(p);
            }
        }
    }
    Some(base.to_path_buf())
}

struct StagingCleanup(PathBuf);

impl Drop for StagingCleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn install_directory(staging: &Path, target: &Path) -> std::io::Result<()> {
    let backup = target.with_extension(format!("previous-{}", uuid::Uuid::new_v4()));
    let had_previous = target.exists();
    if had_previous {
        fs::rename(target, &backup)?;
    }
    if let Err(error) = fs::rename(staging, target) {
        if had_previous {
            fs::rename(&backup, target)?;
        }
        return Err(error);
    }
    if had_previous {
        let _ = fs::remove_dir_all(backup);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_update_preserves_previous_installation() {
        let dir = std::env::temp_dir().join(format!("cheburnet-update-{}", uuid::Uuid::new_v4()));
        let target = dir.join("installed");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("core.exe"), "working").unwrap();
        assert!(install_directory(&dir.join("missing"), &target).is_err());
        assert_eq!(
            fs::read_to_string(target.join("core.exe")).unwrap(),
            "working"
        );
        let staging = dir.join("staging");
        fs::create_dir_all(&staging).unwrap();
        fs::write(staging.join("core.exe"), "updated").unwrap();
        install_directory(&staging, &target).unwrap();
        assert_eq!(
            fs::read_to_string(target.join("core.exe")).unwrap(),
            "updated"
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
