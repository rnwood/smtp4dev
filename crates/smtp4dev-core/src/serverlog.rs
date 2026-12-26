//! In-memory server log buffer (max 500 entries), mirroring Serilog's ServerLogService.
use crate::model::ServerLogEntryDto;
use crate::runtime::HubEvent;
use chrono::{Local, Utc};
use parking_lot::Mutex;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Verbose,
    Debug,
    Information,
    Warning,
    Error,
    Fatal,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verbose => "Verbose",
            Self::Debug => "Debug",
            Self::Information => "Information",
            Self::Warning => "Warning",
            Self::Error => "Error",
            Self::Fatal => "Fatal",
        }
    }
    fn short(self) -> &'static str {
        match self {
            Self::Verbose => "VRB",
            Self::Debug => "DBG",
            Self::Information => "INF",
            Self::Warning => "WRN",
            Self::Error => "ERR",
            Self::Fatal => "FTL",
        }
    }
}

pub struct ServerLog {
    entries: Mutex<Vec<ServerLogEntryDto>>,
    tx: broadcast::Sender<ServerLogEntryDto>,
    hub_tx: Mutex<Option<broadcast::Sender<HubEvent>>>,
    max_entries: usize,
    quiet_stdout: bool,
}

impl Default for ServerLog {
    fn default() -> Self {
        Self::new(500)
    }
}

impl ServerLog {
    pub fn new(max_entries: usize) -> Self {
        let (tx, _) = broadcast::channel(1024);
        Self {
            entries: Mutex::new(Vec::new()),
            tx,
            hub_tx: Mutex::new(None),
            max_entries,
            quiet_stdout: std::env::args().any(|a| a.to_ascii_lowercase().starts_with("--delivertostdout")),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ServerLogEntryDto> {
        self.tx.subscribe()
    }

    pub fn attach_hub(&self, tx: broadcast::Sender<HubEvent>) {
        *self.hub_tx.lock() = Some(tx);
    }

    pub fn log(&self, level: Level, source: &str, message: impl Into<String>, exception: Option<&str>) {
        let message = message.into();
        self.emit(level, source, message.clone(), message, exception, None);
    }

    /// Logs an entry whose API `message` field carries Serilog's quoted
    /// template values while `formattedMessage`/console show the rendered text,
    /// matching the reference Serilog output.
    pub fn log_detailed(
        &self,
        level: Level,
        source: &str,
        message: impl Into<String>,
        formatted_body: impl Into<String>,
        exception: Option<&str>,
    ) {
        self.emit(level, source, message.into(), formatted_body.into(), exception, None);
    }

    fn emit(
        &self,
        level: Level,
        source: &str,
        message: String,
        formatted_body: String,
        exception: Option<&str>,
        _console_override: Option<String>,
    ) {
        let now = Utc::now();
        let exception = exception.unwrap_or("").to_string();
        let local = now.with_timezone(&Local);
        let formatted = format!(
            "{} [{}] {}{}",
            local.format("%Y-%m-%d %H:%M:%S%.3f %:z"),
            level.short(),
            formatted_body,
            if exception.is_empty() { String::new() } else { format!("\r\n{exception}") }
        );
        let formatted = format!("{formatted}\r\n");
        let prefix = match level {
            Level::Verbose => "[VRB] ",
            Level::Debug => "[DBG] ",
            Level::Information => "[INF] ",
            Level::Warning => "[WRN] ",
            Level::Error => "[ERR] ",
            Level::Fatal => "[FTL] ",
        };
        let console_message = format!("{prefix}{}", formatted_body.trim_end());
        let console_exception = exception.clone();
        let entry = ServerLogEntryDto {
            timestamp: now,
            level: level.as_str().to_string(),
            message,
            exception,
            source: if source.is_empty() { "Unknown".into() } else { source.to_string() },
            formatted_message: formatted,
        };
        {
            let mut entries = self.entries.lock();
            entries.push(entry.clone());
            if entries.len() > self.max_entries {
                let excess = entries.len() - self.max_entries;
                entries.drain(0..excess);
            }
        }
        let _ = self.tx.send(entry.clone());
        if let Some(hub) = self.hub_tx.lock().clone() {
            let value = serde_json::to_value(&entry).unwrap_or(serde_json::Value::Null);
            let _ = hub.send(HubEvent { event: "serverlogreceived", args: vec![value] });
        }
        if self.quiet_stdout {
            eprintln!("{console_message}");
            if !console_exception.is_empty() { eprintln!("{console_exception}"); }
        } else {
            println!("{console_message}");
            if !console_exception.is_empty() { println!("{console_exception}"); }
        }
    }

    pub fn info(&self, source: &str, message: impl Into<String>) { self.log(Level::Information, source, message, None); }
    pub fn info_detailed(&self, source: &str, message: impl Into<String>, formatted_body: impl Into<String>) {
        self.log_detailed(Level::Information, source, message, formatted_body, None);
    }
    pub fn warn(&self, source: &str, message: impl Into<String>) { self.log(Level::Warning, source, message, None); }
    pub fn warn_detailed(&self, source: &str, message: impl Into<String>, formatted_body: impl Into<String>) {
        self.log_detailed(Level::Warning, source, message, formatted_body, None);
    }
    pub fn error(&self, source: &str, message: impl Into<String>) { self.log(Level::Error, source, message, None); }
    pub fn debug(&self, source: &str, message: impl Into<String>) { self.log(Level::Debug, source, message, None); }
    pub fn error_with_exception(&self, source: &str, message: impl Into<String>, exception: &str) { self.log(Level::Error, source, message, Some(exception)); }
    pub fn fatal(&self, source: &str, message: impl Into<String>) { self.log(Level::Fatal, source, message, None); }
    pub fn fatal_with_exception(&self, source: &str, message: impl Into<String>, exception: &str) { self.log(Level::Fatal, source, message, Some(exception)); }

    pub fn entries(&self) -> Vec<ServerLogEntryDto> {
        self.entries.lock().clone()
    }

    pub fn filtered(&self, level: Option<&str>, source: Option<&str>, search: Option<&str>) -> Vec<ServerLogEntryDto> {
        self.entries.lock().iter().filter(|e| {
            if let Some(l) = level.filter(|s| !s.is_empty()) {
                if !e.level.eq_ignore_ascii_case(l) { return false; }
            }
            if let Some(s) = source.filter(|s| !s.is_empty()) {
                if !e.source.eq_ignore_ascii_case(s) { return false; }
            }
            if let Some(q) = search.filter(|s| !s.is_empty()) {
                let ql = q.to_lowercase();
                if !e.message.to_lowercase().contains(&ql) && !e.exception.to_lowercase().contains(&ql) { return false; }
            }
            true
        }).cloned().collect()
    }

    pub fn levels(&self) -> Vec<String> {
        let mut v: Vec<String> = self.entries.lock().iter().map(|e| e.level.clone()).collect();
        v.sort();
        v.dedup();
        v
    }

    pub fn sources(&self) -> Vec<String> {
        let mut v: Vec<String> = self.entries.lock().iter().map(|e| e.source.clone()).collect();
        v.sort();
        v.dedup();
        v
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        for e in self.entries.lock().iter() {
            out.push_str(&e.formatted_message);
        }
        out
    }

    pub fn clear(&self) {
        self.entries.lock().clear();
    }
}
