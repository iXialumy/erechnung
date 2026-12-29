use crate::error::{CliError, CliResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Off = 0,
    Error = 1,
    Warn = 2,
    Info = 3,
    Debug = 4,
    Trace = 5,
}

impl LogLevel {
    pub fn parse(raw: &str) -> CliResult<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" => Ok(Self::Off),
            "error" => Ok(Self::Error),
            "warn" | "warning" => Ok(Self::Warn),
            "info" => Ok(Self::Info),
            "debug" => Ok(Self::Debug),
            "trace" => Ok(Self::Trace),
            other => Err(CliError::Validation(format!(
                "invalid log level '{other}' (expected one of: off, error, warn, info, debug, trace)"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Logger {
    level: LogLevel,
}

impl Logger {
    pub fn new(level: LogLevel) -> Self {
        Self { level }
    }

    pub fn error(&self, msg: &str) {
        if self.level >= LogLevel::Error {
            eprintln!("[ERROR] {msg}");
        }
    }

    pub fn warn(&self, msg: &str) {
        if self.level >= LogLevel::Warn {
            eprintln!("[WARN]  {msg}");
        }
    }

    pub fn info(&self, msg: &str) {
        if self.level >= LogLevel::Info {
            eprintln!("[INFO]  {msg}");
        }
    }

    pub fn debug(&self, msg: &str) {
        if self.level >= LogLevel::Debug {
            eprintln!("[DEBUG] {msg}");
        }
    }
}
