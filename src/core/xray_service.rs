use crate::core::config::ConfigManager;
use crate::core::downloader::CoreDownloader;
use crate::core::logger::{AppLogger, LogSource};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct XrayService {
    child: Arc<Mutex<Option<Child>>>,
    logger: AppLogger,
}

impl XrayService {
    pub fn new(logger: AppLogger) -> Self {
        Self {
            child: Arc::new(Mutex::new(None)),
            logger,
        }
    }

    fn pid_file() -> PathBuf {
        ConfigManager::generated_dir().join("xray.pid")
    }

    /// Kill any leftover Xray process from an earlier abnormal CheburNet exit.
    pub fn cleanup_stale() {
        crate::core::system::cleanup_owned_process(&Self::pid_file());
    }

    pub fn detect_binary(custom_path: &str) -> Option<PathBuf> {
        if !custom_path.trim().is_empty() {
            let p = PathBuf::from(custom_path.trim());
            if p.is_file() {
                return Some(p);
            }
        }

        let candidates = [
            CoreDownloader::managed_xray_exe(),
            PathBuf::from("xray.exe"),
            PathBuf::from("tools/xray/xray.exe"),
        ];

        for cand in candidates {
            if cand.is_file() {
                return Some(cand);
            }
        }
        None
    }

    pub fn get_version(binary: &Path) -> String {
        let mut cmd = Command::new(binary);
        cmd.arg("version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP so CTRL_BREAK_EVENT can stop Xray cleanly.
            cmd.creation_flags(0x08000000 | 0x00000200);
        }
        let Ok(mut child) = cmd.spawn() else {
            return String::new();
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(20))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return String::new();
                }
            }
        }
        if let Ok(out) = child.wait_with_output() {
            let s = String::from_utf8_lossy(&out.stdout);
            if let Some(first_line) = s.lines().next() {
                let parts: Vec<&str> = first_line.split_whitespace().collect();
                if parts.len() >= 2 {
                    return parts[1].to_string();
                }
            }
        }
        String::new()
    }

    pub fn is_running(&self) -> bool {
        let mut guard = self.child.lock().unwrap();
        if let Some(child) = guard.as_mut() {
            match child.try_wait() {
                Ok(None) => true,
                _ => {
                    *guard = None;
                    let _ = fs::remove_file(Self::pid_file());
                    false
                }
            }
        } else {
            false
        }
    }

    pub fn start(
        &self,
        binary: &Path,
        config_file: &Path,
        custom_asset_dir: Option<&Path>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.stop();

        let asset_dir =
            custom_asset_dir.unwrap_or_else(|| binary.parent().unwrap_or(Path::new(".")));

        let mut cmd = Command::new(binary);
        cmd.args(["run", "-c", config_file.to_str().unwrap_or_default()])
            .current_dir(binary.parent().unwrap_or(Path::new(".")))
            .env("XRAY_LOCATION_ASSET", asset_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP so CTRL_BREAK_EVENT can stop Xray cleanly.
            cmd.creation_flags(0x08000000 | 0x00000200);
        }

        let mut child = cmd.spawn()?;
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            crate::core::system::attach_kill_on_exit(child.as_raw_handle());
        }
        crate::core::system::remember_process(&child, &Self::pid_file());

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        if let Some(out) = stdout {
            let logger = self.logger.clone();
            std::thread::spawn(move || {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    logger.push(LogSource::Xray, &line);
                }
            });
        }

        if let Some(err) = stderr {
            let logger = self.logger.clone();
            std::thread::spawn(move || {
                let reader = BufReader::new(err);
                for line in reader.lines().map_while(Result::ok) {
                    logger.push(LogSource::Xray, &line);
                }
            });
        }

        *self.child.lock().unwrap() = Some(child);
        Ok(())
    }

    pub fn stop(&self) {
        let mut guard = self.child.lock().unwrap();
        if let Some(mut child) = guard.take() {
            crate::core::system::stop_child_gracefully(&mut child);
        }
        let _ = fs::remove_file(Self::pid_file());
    }
}
