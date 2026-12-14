use crate::core::downloader::{find_zapret_root, CoreDownloader};
use crate::core::logger::{AppLogger, LogSource};
use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct ZapretService {
    child: Arc<Mutex<Option<Child>>>,
    logger: AppLogger,
}

impl ZapretService {
    fn pid_file() -> PathBuf {
        crate::core::config::ConfigManager::generated_dir().join("zapret.pid")
    }

    pub fn new(logger: AppLogger) -> Self {
        Self {
            child: Arc::new(Mutex::new(None)),
            logger,
        }
    }

    pub fn detect_dir(custom_dir: &str) -> Option<PathBuf> {
        if !custom_dir.trim().is_empty() {
            let p = PathBuf::from(custom_dir.trim());
            if p.exists() {
                return find_zapret_root(&p).or(Some(p));
            }
        }

        let candidates = [
            CoreDownloader::managed_zapret_dir(),
            PathBuf::from(r"D:\zapret-discord-youtube"),
            PathBuf::from(r"C:\zapret-discord-youtube"),
            PathBuf::from("zapret"),
            PathBuf::from("tools/zapret"),
        ];

        for cand in candidates {
            if cand.exists() {
                if let Some(root) = find_zapret_root(&cand) {
                    if !Self::list_scripts(&root).is_empty() {
                        return Some(root);
                    }
                }
            }
        }
        None
    }

    pub fn list_scripts(dir: &Path) -> Vec<PathBuf> {
        let mut scripts = Vec::new();
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                if path.is_file() {
                    if let Some(ext) = path.extension() {
                        if ext.to_string_lossy().eq_ignore_ascii_case("bat") {
                            let stem = path
                                .file_stem()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_lowercase();
                            if stem.starts_with("general") {
                                scripts.push(path);
                            }
                        }
                    }
                }
            }
        }
        scripts.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        scripts
    }

    /// Reads domains from Zapret lists so VPN automatically routes Zapret-handled traffic directly.
    pub fn collect_bypass_domains(root: &Path) -> Vec<String> {
        let lists = root.join("lists");
        let mut excluded: HashSet<String> = HashSet::new();
        for excl_name in ["list-exclude.txt", "list-exclude-user.txt"] {
            if let Ok(content) = fs::read_to_string(lists.join(excl_name)) {
                for line in content.lines() {
                    let s = line.trim().to_lowercase();
                    if !s.is_empty() && !s.starts_with('#') {
                        excluded.insert(s);
                    }
                }
            }
        }

        let mut result = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for name in [
            "list-general.txt",
            "list-general-user.txt",
            "list-general-custom.txt",
            "list-google.txt",
        ] {
            if let Ok(content) = fs::read_to_string(lists.join(name)) {
                for line in content.lines() {
                    let s = line.trim().to_lowercase();
                    if s.is_empty() || s.starts_with('#') || s.contains(' ') || s.contains('/') {
                        continue;
                    }
                    if excluded.contains(&s) {
                        continue;
                    }
                    if seen.insert(s.clone()) {
                        result.push(format!("domain:{}", s));
                    }
                }
            }
        }
        result
    }

    pub fn read_user_list(root: &Path, filename: &str) -> Vec<String> {
        let path = root.join("lists").join(filename);
        let Ok(content) = fs::read_to_string(&path) else {
            return Vec::new();
        };
        content
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| l.to_string())
            .collect()
    }

    pub fn write_user_list(root: &Path, filename: &str, items: &[String]) {
        let lists = root.join("lists");
        let _ = fs::create_dir_all(&lists);
        let path = lists.join(filename);
        let mut out = String::from("# CheburNet user list\n");
        for item in items {
            let trimmed = item.trim();
            if !trimmed.is_empty() {
                out.push_str(trimmed);
                out.push('\n');
            }
        }
        let _ = fs::write(&path, out);
    }

    pub fn apply_options(root: &Path, game_filter: &str, ipset_filter: bool) {
        let utils = root.join("utils");
        let _ = fs::create_dir_all(&utils);
        let gf_file = utils.join("game_filter.enabled");
        if game_filter == "off" || game_filter.is_empty() {
            let _ = fs::remove_file(&gf_file);
        } else {
            let _ = fs::write(&gf_file, game_filter);
        }

        let lists = root.join("lists");
        let _ = fs::create_dir_all(&lists);
        let ipset_file = lists.join("ipset-all.txt");
        let backup_file = lists.join("ipset-all.cheburnet-backup.txt");

        if ipset_filter {
            if backup_file.exists() {
                let _ = fs::rename(&backup_file, &ipset_file);
            } else if !ipset_file.exists() {
                let _ = fs::write(&ipset_file, "");
            }
        } else {
            if ipset_file.exists() {
                let content = fs::read_to_string(&ipset_file).unwrap_or_default();
                if !content.contains("203.0.113.113/32") && !content.trim().is_empty() {
                    let _ = fs::copy(&ipset_file, &backup_file);
                }
            }
            let _ = fs::write(&ipset_file, "203.0.113.113/32\n");
        }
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

    pub fn start(&self, script: &Path) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.stop();

        let (winws_exe, args) = Self::parse_winws_command(script)?;
        let workdir = winws_exe.parent().unwrap_or(script.parent().unwrap());

        if let Some(root) = script.parent() {
            Self::prepare_lists(root);
        }

        self.logger.push(
            LogSource::Zapret,
            &format!(
                "Запуск: {} ({} аргументов)",
                winws_exe.display(),
                args.len()
            ),
        );

        let mut cmd = Command::new(&winws_exe);
        cmd.args(&args)
            .current_dir(workdir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP so CTRL_BREAK_EVENT can stop winws cleanly.
            cmd.creation_flags(0x08000000 | 0x00000200);
        }

        let mut child = cmd.spawn()?;
        crate::core::system::remember_process(&child, &Self::pid_file());
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            crate::core::system::attach_kill_on_exit(child.as_raw_handle());
        }

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        if let Some(out) = stdout {
            let logger = self.logger.clone();
            std::thread::spawn(move || {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    logger.push(LogSource::Zapret, &line);
                }
            });
        }

        if let Some(err) = stderr {
            let logger = self.logger.clone();
            std::thread::spawn(move || {
                let reader = BufReader::new(err);
                for line in reader.lines().map_while(Result::ok) {
                    logger.push(LogSource::Zapret, &line);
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

    pub fn cleanup_stale() {
        crate::core::system::cleanup_owned_process(&Self::pid_file());
    }

    pub fn parse_winws_command(
        script: &Path,
    ) -> Result<(PathBuf, Vec<String>), Box<dyn std::error::Error + Send + Sync>> {
        let content = fs::read_to_string(script)?;
        let root = script.parent().unwrap_or(Path::new("."));
        let bin_dir = root.join("bin");
        let lists_dir = root.join("lists");

        let mut text = content
            .replace("^\r\n", " ")
            .replace("^\n", " ")
            .replace('^', "");

        let (gf_tcp, gf_udp) = Self::game_filter_ports(root);

        let root_str = format!("{}\\", root.to_string_lossy().trim_end_matches(['\\', '/']));
        let bin_str = format!(
            "{}\\",
            bin_dir.to_string_lossy().trim_end_matches(['\\', '/'])
        );
        let lists_str = format!(
            "{}\\",
            lists_dir.to_string_lossy().trim_end_matches(['\\', '/'])
        );

        text = text
            .replace("%~dp0", &root_str)
            .replace("%BIN%", &bin_str)
            .replace("%LISTS%", &lists_str)
            .replace("%GameFilterTCP%", &gf_tcp)
            .replace("%GameFilterUDP%", &gf_udp)
            .replace("%GameFilter%", &gf_tcp);

        let winws_idx = text
            .to_lowercase()
            .find("winws.exe")
            .ok_or_else(|| format!("Не найден winws.exe в {}", script.display()))?;

        let before = &text[..winws_idx + 9];
        let mut after = &text[winws_idx + 9..];
        // Strip closing quote around "...\winws.exe" so it doesn't invert quote parsing!
        if let Some(stripped) = after.strip_prefix('"') {
            after = stripped;
        }

        let line_start = before.rfind('\n').map(|i| i + 1).unwrap_or(0);
        let sub = &before[line_start..];
        let exe_token = if let Some(q_start) = sub.rfind('"') {
            sub[q_start + 1..].trim_end_matches('"')
        } else {
            sub.split_whitespace().last().unwrap_or("winws.exe")
        };

        let mut winws_path = PathBuf::from(exe_token);
        if !winws_path.is_absolute() {
            winws_path = root.join(&winws_path);
        }
        if !winws_path.exists() {
            let in_bin = bin_dir.join("winws.exe");
            if in_bin.exists() {
                winws_path = in_bin;
            }
        }

        let end_of_cmd = after.find(['\r', '\n']).unwrap_or(after.len());
        let raw_args = &after[..end_of_cmd];

        let args = parse_command_line_args(raw_args);
        Ok((winws_path, args))
    }

    /// Flowseal service.bat sets unused filter ports to dummy port "12" so --filter-tcp=12 is valid!
    fn game_filter_ports(root: &Path) -> (String, String) {
        let gf_file = root.join("utils").join("game_filter.enabled");
        if let Ok(mode) = fs::read_to_string(&gf_file) {
            let m = mode.trim().to_lowercase();
            return match m.as_str() {
                "all" => ("1024-65535".to_string(), "1024-65535".to_string()),
                "tcp" => ("1024-65535".to_string(), "12".to_string()),
                "udp" => ("12".to_string(), "1024-65535".to_string()),
                _ => ("12".to_string(), "12".to_string()),
            };
        }
        ("12".to_string(), "12".to_string())
    }

    fn prepare_lists(root: &Path) {
        let lists = root.join("lists");
        let _ = fs::create_dir_all(&lists);
        let list_names = [
            "list-general.txt",
            "list-general-user.txt",
            "list-general-custom.txt",
            "list-google.txt",
            "list-exclude.txt",
            "list-exclude-user.txt",
            "ipset-all.txt",
            "ipset-all-user.txt",
            "ipset-all-custom.txt",
            "ipset-exclude.txt",
            "ipset-exclude-user.txt",
        ];
        for name in list_names {
            let path = lists.join(name);
            if !path.exists() {
                let _ = fs::write(&path, "# autogenerated by CheburNet\n");
            }
        }
    }
}

fn parse_command_line_args(cmd: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;

    for ch in cmd.chars() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch.is_whitespace() && !in_quotes {
            if !current.is_empty() {
                args.push(current.clone());
                current.clear();
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_flowseal_bat() {
        let dir = std::env::temp_dir().join("chebur_zp_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::create_dir_all(dir.join("lists")).unwrap();
        fs::write(dir.join("bin").join("winws.exe"), b"").unwrap();

        let bat = dir.join("general.bat");
        let content = r#"@echo off
set "BIN=%~dp0bin\"
set "LISTS=%~dp0lists\"
start "zapret: %~n0" /min "%BIN%winws.exe" --wf-tcp=80,443,%GameFilterTCP% --wf-udp=443,%GameFilterUDP% ^
--filter-udp=443 --hostlist="%LISTS%list-general.txt" --dpi-desync=fake --new ^
--filter-tcp=%GameFilterTCP% --ipset="%LISTS%ipset-all.txt" --dpi-desync=multisplit
"#;
        fs::write(&bat, content).unwrap();

        let (exe, args) = ZapretService::parse_winws_command(&bat).unwrap();
        assert!(exe.ends_with("winws.exe"));
        assert_eq!(args[0], "--wf-tcp=80,443,12");
        assert_eq!(args[1], "--wf-udp=443,12");
        assert_eq!(args[2], "--filter-udp=443");
        assert!(args[3].starts_with("--hostlist="));
        assert!(!args[3].contains('"'));
        assert!(args.contains(&"--filter-tcp=12".to_string()));

        let _ = fs::remove_dir_all(&dir);
    }
}
