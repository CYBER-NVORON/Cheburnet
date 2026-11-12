use crate::core::types::{Profile, Settings};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct ConfigManager;

#[cfg(test)]
pub(crate) static TEST_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl ConfigManager {
    pub fn app_data_dir() -> PathBuf {
        if let Ok(chebur_home) = std::env::var("CHEBURNET_HOME") {
            return PathBuf::from(chebur_home);
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("CheburNet");
        }
        PathBuf::from(".").join("data")
    }

    pub fn settings_file() -> PathBuf {
        Self::app_data_dir().join("settings.json")
    }

    pub fn profiles_file() -> PathBuf {
        Self::app_data_dir().join("profiles.json")
    }

    pub fn logs_dir() -> PathBuf {
        Self::app_data_dir().join("logs")
    }

    pub fn generated_dir() -> PathBuf {
        Self::app_data_dir().join("generated")
    }

    pub fn load_settings() -> Settings {
        let path = Self::settings_file();
        read_with_backup(&path, |text| serde_json::from_str(text).ok()).unwrap_or_default()
    }

    pub fn save_settings(settings: &Settings) -> Result<(), Box<dyn std::error::Error>> {
        let path = Self::settings_file();
        let content = serde_json::to_string_pretty(settings)?;
        atomic_write_validated(&path, content.as_bytes(), |bytes| {
            serde_json::from_slice::<Settings>(bytes).is_ok()
        })?;
        Ok(())
    }

    pub fn load_profiles() -> Vec<Profile> {
        let path = Self::profiles_file();
        read_with_backup(&path, parse_profiles).unwrap_or_default()
    }

    pub fn save_profiles(profiles: &[Profile]) -> Result<(), Box<dyn std::error::Error>> {
        let path = Self::profiles_file();
        #[derive(serde::Serialize)]
        struct ProfileContainer<'a> {
            profiles: &'a [Profile],
        }
        let container = ProfileContainer { profiles };
        let content = serde_json::to_string_pretty(&container)?;
        atomic_write_validated(&path, content.as_bytes(), |bytes| {
            std::str::from_utf8(bytes)
                .ok()
                .and_then(parse_profiles)
                .is_some()
        })?;
        Ok(())
    }
}

fn parse_profiles(content: &str) -> Option<Vec<Profile>> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum StoredProfiles {
        List(Vec<Profile>),
        Container { profiles: Vec<Profile> },
    }
    match serde_json::from_str(content).ok()? {
        StoredProfiles::List(profiles) | StoredProfiles::Container { profiles } => Some(profiles),
    }
}

fn read_with_backup<T>(path: &Path, parse: impl Fn(&str) -> Option<T>) -> Option<T> {
    [path.to_path_buf(), path.with_extension("json.bak")]
        .iter()
        .find_map(|p| fs::read_to_string(p).ok().and_then(|text| parse(&text)))
}

/// Replace JSON only after the complete new file has reached disk.
pub fn atomic_write(path: &Path, content: &[u8]) -> std::io::Result<()> {
    atomic_write_validated(path, content, |bytes| {
        serde_json::from_slice::<serde_json::Value>(bytes).is_ok()
    })
}

fn atomic_write_validated(
    path: &Path,
    content: &[u8],
    valid: impl Fn(&[u8]) -> bool,
) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        if path.exists() {
            let previous = fs::read(path)?;
            // Never replace a good backup with an interrupted or malformed file.
            if valid(&previous) {
                fs::write(path.with_extension("json.bak"), previous)?;
            } else {
                fs::copy(path, path.with_extension("json.corrupt"))?;
            }
        }
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_save_recovers_from_corruption_and_preserves_backup() {
        let dir = std::env::temp_dir().join(format!("cheburnet-config-{}", uuid::Uuid::new_v4()));
        let path = dir.join("settings.json");
        atomic_write(&path, br#"{"selected":"first"}"#).unwrap();
        atomic_write(&path, br#"{"selected":"second"}"#).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            r#"{"selected":"second"}"#
        );
        fs::write(&path, "{interrupted").unwrap();
        let recovered: serde_json::Value =
            read_with_backup(&path, |s| serde_json::from_str(s).ok()).unwrap();
        assert_eq!(recovered["selected"], "first");
        atomic_write(&path, br#"{"selected":"recovered"}"#).unwrap();
        assert_eq!(
            fs::read_to_string(path.with_extension("json.corrupt")).unwrap(),
            "{interrupted"
        );
        assert!(fs::read_dir(&dir).unwrap().all(|e| !e
            .unwrap()
            .path()
            .extension()
            .is_some_and(|e| e == "tmp")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn valid_json_with_wrong_schema_does_not_destroy_recovery_copy() {
        let dir = std::env::temp_dir().join(format!("cheburnet-schema-{}", uuid::Uuid::new_v4()));
        let path = dir.join("settings.json");
        let good = serde_json::to_vec(&Settings::default()).unwrap();
        let valid = |bytes: &[u8]| serde_json::from_slice::<Settings>(bytes).is_ok();
        atomic_write_validated(&path, &good, valid).unwrap();
        atomic_write_validated(&path, &good, valid).unwrap();
        fs::write(&path, br#"{"vpn":"invalid"}"#).unwrap();
        atomic_write_validated(&path, &good, valid).unwrap();
        assert_eq!(fs::read(path.with_extension("json.bak")).unwrap(), good);
        assert!(path.with_extension("json.corrupt").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
