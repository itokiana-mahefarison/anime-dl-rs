use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_LOG_FILENAME: &str = "anime-dl.log";

pub fn log_file_path() -> PathBuf {
    PathBuf::from(DEFAULT_LOG_FILENAME)
}

struct FileLogger {
    file: Mutex<File>,
}

impl FileLogger {
    fn new<P: AsRef<Path>>(path: P) -> std::io::Result<Self> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        Ok(Self {
            file: Mutex::new(file),
        })
    }
}

impl log::Log for FileLogger {
    fn enabled(&self, _metadata: &log::Metadata) -> bool {
        true
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            let now = SystemTime::now();
            let timestamp = format_timestamp(now);
            let level = record.level();
            let target = record.target();
            let args = record.args();

            let log_line = format!("[{}] [{:<5}] [{}] {}\n", timestamp, level, target, args);

            if let Ok(mut file) = self.file.lock() {
                let _ = file.write_all(log_line.as_bytes());
                let _ = file.flush();
            }
        }
    }

    fn flush(&self) {
        if let Ok(mut file) = self.file.lock() {
            let _ = file.flush();
        }
    }
}

/// Convert Unix timestamp into UTC "YYYY-MM-DD HH:MM:SS" without external dependencies
pub fn format_timestamp(time: SystemTime) -> String {
    let duration = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let total_secs = duration.as_secs();

    let secs_per_day = 86400;
    let days = (total_secs / secs_per_day) as i64;
    let day_secs = total_secs % secs_per_day;

    let hours = day_secs / 3600;
    let mins = (day_secs % 3600) / 60;
    let secs = day_secs % 60;

    let (year, month, day) = days_to_date(days);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", year, month, day, hours, mins, secs)
}

fn days_to_date(days_since_epoch: i64) -> (i32, u32, u32) {
    // Gregorian calendar calculation
    let z = days_since_epoch + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m, d)
}

/// Initialize the global file logger writing to `./anime-dl.log`
pub fn init() -> Result<PathBuf, Box<dyn std::error::Error + Send + Sync>> {
    let path = log_file_path();
    let logger = FileLogger::new(&path)?;

    // We only set logger if not already set
    let _ = log::set_boxed_logger(Box::new(logger));
    log::set_max_level(log::LevelFilter::Debug);

    log::info!("=== anime-dl-rs started (log file: {}) ===", path.display());
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_timestamp() {
        // 1970-01-01 00:00:00
        let ts = UNIX_EPOCH;
        assert_eq!(format_timestamp(ts), "1970-01-01 00:00:00");

        // 2026-11-29 00:00:00 (approx 1795910400)
        let ts2 = UNIX_EPOCH + std::time::Duration::from_secs(1795910400);
        assert_eq!(&format_timestamp(ts2)[..4], "2026");
    }

    #[test]
    fn test_logger_initialization() {
        let path = log_file_path();
        assert_eq!(path.to_str().unwrap(), DEFAULT_LOG_FILENAME);
    }

    #[test]
    fn test_file_logger_writes_to_file() {
        let temp_log = "test_anime_dl.log";
        {
            let logger = FileLogger::new(temp_log).expect("Should create log file");
            use log::Log;
            let record = log::Record::builder()
                .args(format_args!("Test error message"))
                .level(log::Level::Error)
                .target("test_module")
                .build();
            logger.log(&record);
            logger.flush();
        }
        let content = std::fs::read_to_string(temp_log).expect("Should read log");
        assert!(content.contains("[ERROR] [test_module] Test error message"));
        let _ = std::fs::remove_file(temp_log);
    }
}
