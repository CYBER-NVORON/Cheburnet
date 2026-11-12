use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LogSource {
    System,
    Xray,
    Zapret,
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub time: String,
    pub source: LogSource,
    pub level_err: bool,
    pub level_warn: bool,
    pub message: String,
}

impl LogEntry {
    pub fn formatted(&self) -> String {
        let tag = match self.source {
            LogSource::System => "SYS",
            LogSource::Xray => "XRAY",
            LogSource::Zapret => "ZAPRET",
        };
        format!("[{}] [{}] {}", self.time, tag, self.message)
    }
}

#[derive(Clone)]
pub struct AppLogger {
    entries: Arc<Mutex<Vec<LogEntry>>>,
    version: Arc<AtomicU64>,
}

impl AppLogger {
    pub fn new() -> Self {
        Self {
            entries: Arc::new(Mutex::new(Vec::new())),
            version: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn push(&self, source: LogSource, raw: &str) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        let lower = trimmed.to_lowercase();
        let level_err = lower.contains("error")
            || lower.contains("failed")
            || lower.contains("fatal")
            || lower.contains("panic")
            || lower.contains("ошибка");
        let level_warn = !level_err && (lower.contains("warn") || lower.contains("warning"));

        let now = chrono::Local::now().format("%H:%M:%S").to_string();
        let mut guard = self.entries.lock().unwrap();
        if guard.len() >= 1500 {
            guard.drain(0..200);
        }
        guard.push(LogEntry {
            time: now,
            source,
            level_err,
            level_warn,
            message: trimmed.to_string(),
        });
        self.version.fetch_add(1, Ordering::Relaxed);
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Relaxed)
    }

    pub fn entries(&self) -> Vec<LogEntry> {
        self.entries.lock().unwrap().clone()
    }

    pub fn last_error(&self, source: LogSource) -> Option<String> {
        let guard = self.entries.lock().unwrap();
        guard
            .iter()
            .rev()
            .find(|e| e.source == source && e.level_err)
            .map(|e| e.message.clone())
    }

    pub fn clear(&self) {
        self.entries.lock().unwrap().clear();
        self.version.fetch_add(1, Ordering::Relaxed);
    }
}
