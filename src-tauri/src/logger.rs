use chrono::{Duration as ChronoDuration, Local, NaiveDateTime};
use once_cell::sync::OnceCell;
use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

const MAX_LOG_BYTES: u64 = 4 * 1024 * 1024; // 4 MB safety cap
const LOG_RETENTION_HOURS: i64 = 24; // Strictly keep only the last 24 hours of diagnostic logs!

struct LoggerInner {
    log_path: PathBuf,
    prev_path: PathBuf,
}

static LOGGER: OnceCell<Mutex<LoggerInner>> = OnceCell::new();
static WRITE_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticLogsInfo {
    pub log_path: String,
    pub log_dir: String,
    pub size_bytes: u64,
    pub lines: Vec<String>,
}

/// Parses the leading `[YYYY-MM-DD HH:MM:SS.fff]` timestamp from a diagnostic log line.
fn parse_log_line_timestamp(line: &str) -> Option<NaiveDateTime> {
    if !line.starts_with('[') {
        return None;
    }
    let end = line.find(']')?;
    let ts_str = &line[1..end];
    NaiveDateTime::parse_from_str(ts_str, "%Y-%m-%d %H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(ts_str, "%Y-%m-%d %H:%M:%S"))
        .ok()
}

/// Filters log text to keep ONLY lines newer than `cutoff` (strict 24-hour retention!).
/// Untimestamped continuation lines inherit the fate of the preceding timestamped entry.
pub fn filter_lines_within_retention(content: &str, now_local: NaiveDateTime) -> (String, usize) {
    let cutoff = now_local - ChronoDuration::hours(LOG_RETENTION_HOURS);
    let mut kept = String::with_capacity(content.len());
    let mut removed = 0usize;
    let mut last_kept = true;

    for line in content.lines() {
        if let Some(ts) = parse_log_line_timestamp(line) {
            if ts >= cutoff {
                kept.push_str(line);
                kept.push('\n');
                last_kept = true;
            } else {
                removed += 1;
                last_kept = false;
            }
        } else if last_kept {
            kept.push_str(line);
            kept.push('\n');
        } else {
            removed += 1;
        }
    }
    (kept, removed)
}

/// Prunes all log entries older than 24 hours from `log_path` (and deletes stale `prev_path`).
pub fn prune_log_file_24h(log_path: &Path, prev_path: &Path) -> usize {
    if prev_path.exists() {
        if let Ok(meta) = fs::metadata(prev_path) {
            if let Ok(modified) = meta.modified() {
                if SystemTime::now()
                    .duration_since(modified)
                    .unwrap_or_default()
                    >= Duration::from_secs((LOG_RETENTION_HOURS as u64) * 3600)
                {
                    let _ = fs::remove_file(prev_path);
                }
            }
        }
    }

    let Ok(content) = fs::read_to_string(log_path) else {
        return 0;
    };
    if content.is_empty() {
        return 0;
    }

    let now_local = Local::now().naive_local();
    let (kept, removed) = filter_lines_within_retention(&content, now_local);
    if removed > 0 {
        let tmp = log_path.with_extension("log.tmp");
        if fs::write(&tmp, &kept).is_ok() {
            if fs::rename(&tmp, log_path).is_err() {
                let _ = fs::write(log_path, &kept);
                let _ = fs::remove_file(&tmp);
            }
        }
    }
    removed
}

/// Initializes the global local diagnostic log file (`<base_dir>/logs/primestation.log`)
/// and immediately purges any log entries older than 24 hours.
pub fn init(base_dir: &Path) -> PathBuf {
    let log_dir = base_dir.join("logs");
    let _ = fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("primestation.log");
    let prev_path = log_dir.join("primestation.prev.log");

    let pruned = prune_log_file_24h(&log_path, &prev_path);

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
    if pruned > 0 {
        info(
            "app",
            &format!("Auto-pruned {} log lines older than 24 hours", pruned),
        );
    }
    log_path
}

pub fn write_log(level: &str, target: &str, message: &str) {
    let ts = Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
    let clean_msg = message.replace('\r', " ").replace('\n', " | ");
    let line = format!(
        "[{}] [{:<5}] [{}] {}\n",
        ts,
        level.to_uppercase(),
        target,
        clean_msg
    );

    if let Some(mutex) = LOGGER.get() {
        if let Ok(inner) = mutex.lock() {
            let count = WRITE_COUNTER.fetch_add(1, Ordering::Relaxed);
            if count > 0 && count % 180 == 0 {
                let _ = prune_log_file_24h(&inner.log_path, &inner.prev_path);
            }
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
    let limit = max_lines.clamp(20, 800);
    let Some(mutex) = LOGGER.get() else {
        return DiagnosticLogsInfo {
            log_path: String::new(),
            log_dir: String::new(),
            size_bytes: 0,
            lines: Vec::new(),
        };
    };

    let (path, prev_path) = match mutex.lock() {
        Ok(inner) => {
            let _ = prune_log_file_24h(&inner.log_path, &inner.prev_path);
            (inner.log_path.clone(), inner.prev_path.clone())
        }
        Err(_) => return DiagnosticLogsInfo {
            log_path: String::new(),
            log_dir: String::new(),
            size_bytes: 0,
            lines: Vec::new(),
        },
    };
    let _ = prev_path;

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
        let dir =
            std::env::temp_dir().join(format!("primestation_log_test_{}", std::process::id()));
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

    #[test]
    fn prunes_log_lines_older_than_24_hours() {
        let now = NaiveDateTime::parse_from_str("2026-12-26 12:00:00.000", "%Y-%m-%d %H:%M:%S%.f")
            .unwrap();
        let raw = "\
[2026-12-24 10:00:00.000] [INFO ] [app] very old line (50h ago)
[2026-12-25 11:59:59.000] [WARN ] [app] expired line (24h 1s ago)
[2026-12-25 12:05:00.000] [INFO ] [app] fresh line (23h 55m ago)
[2026-12-26 11:58:00.123] [ERROR] [gpu] recent line (2m ago)
";
        let (kept, removed) = filter_lines_within_retention(raw, now);
        assert_eq!(removed, 2);
        assert!(!kept.contains("very old line"));
        assert!(!kept.contains("expired line"));
        assert!(kept.contains("fresh line"));
        assert!(kept.contains("recent line"));
    }
}
