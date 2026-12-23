use chrono::Local;
use once_cell::sync::OnceCell;
use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_LOG_BYTES: u64 = 4 * 1024 * 1024; // 4 MB auto-rotation

struct LoggerInner {
    log_path: PathBuf,
    prev_path: PathBuf,
}

static LOGGER: OnceCell<Mutex<LoggerInner>> = OnceCell::new();

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticLogsInfo {
    pub log_path: String,
    pub log_dir: String,
    pub size_bytes: u64,
    pub lines: Vec<String>,
}

/// Initializes the global local diagnostic log file (`<base_dir>/logs/primestation.log`).
pub fn init(base_dir: &Path) -> PathBuf {
    let log_dir = base_dir.join("logs");
    let _ = fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("primestation.log");
    let prev_path = log_dir.join("primestation.prev.log");

    let _ = LOGGER.set(Mutex::new(LoggerInner {
        log_path: log_path.clone(),
        prev_path,
    }));

    info(
        "app",
        &format!(
            "================ PrimeStation v{} (Build #{}, sha={}) started on {} ================",
            env!("CARGO_PKG_VERSION"),
            env!("PRIMESTATION_BUILD_NUMBER"),
            env!("PRIMESTATION_BUILD_SHA"),
            std::env::consts::OS
        ),
    );
    info("app", &format!("Data dir: {}", base_dir.display()));
    info("app", &format!("Log file: {}", log_path.display()));
    log_path
}

pub fn write_log(level: &str, target: &str, message: &str) {
    let ts = Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
    let clean_msg = message.replace('\r', " ").replace('\n', " | ");
    let line = format!("[{}] [{:<5}] [{}] {}\n", ts, level.to_uppercase(), target, clean_msg);

    if let Some(mutex) = LOGGER.get() {
        if let Ok(inner) = mutex.lock() {
            // Rotate when exceeding 4 MB so logs never consume disk space
            if let Ok(meta) = fs::metadata(&inner.log_path) {
                if meta.len() >= MAX_LOG_BYTES {
                    let _ = fs::remove_file(&inner.prev_path);
                    let _ = fs::rename(&inner.log_path, &inner.prev_path);
                }
            }
            if let Ok(mut file) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&inner.log_path)
            {
                let _ = file.write_all(line.as_bytes());
                let _ = file.flush();
            }
        }
    }
}

pub fn info(target: &str, message: &str) {
    write_log("INFO", target, message);
}

pub fn warn(target: &str, message: &str) {
    write_log("WARN", target, message);
}

pub fn error(target: &str, message: &str) {
    write_log("ERROR", target, message);
}

pub fn get_log_path() -> Option<PathBuf> {
    LOGGER
        .get()
        .and_then(|m| m.lock().ok().map(|g| g.log_path.clone()))
}

pub fn read_recent_logs(max_lines: usize) -> DiagnosticLogsInfo {
    let limit = max_lines.clamp(20, 500);
    let Some(path) = get_log_path() else {
        return DiagnosticLogsInfo {
            log_path: String::new(),
            log_dir: String::new(),
            size_bytes: 0,
            lines: Vec::new(),
        };
    };

    let log_dir = path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let content = fs::read_to_string(&path).unwrap_or_default();
    let all_lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
    let start = all_lines.len().saturating_sub(limit);
    let lines = all_lines[start..].to_vec();

    DiagnosticLogsInfo {
        log_path: path.to_string_lossy().to_string(),
        log_dir,
        size_bytes,
        lines,
    }
}

pub fn clear_logs() -> Result<(), String> {
    if let Some(mutex) = LOGGER.get() {
        let inner = mutex.lock().map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&inner.prev_path);
        fs::write(&inner.log_path, "").map_err(|e| e.to_string())?;
    }
    info("app", "Diagnostic log cleared by user");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logger_writes_and_reads_lines() {
        let dir = std::env::temp_dir().join(format!("primestation_log_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = init(&dir);
        info("test", "hello diagnostic log");
        error("browser", "sample error line");
        let snapshot = read_recent_logs(50);
        assert!(!snapshot.lines.is_empty());
        assert!(snapshot.lines.iter().any(|l| l.contains("hello diagnostic log")));
        assert!(path.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
