use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("FileunLock")
    } else {
        std::env::temp_dir().join("FileunLock")
    }
}

/// Current local time (UTC+8) as `YYYY-MM-DD HH:MM:SS`.
pub fn now_string() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        + 8 * 3600;
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let z = days as i64 + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        y,
        m,
        d,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CrackRecord {
    pub time: String,
    pub file: String,
    pub format: String,
    pub mode: String,
    pub success: bool,
    pub password: Option<String>,
    pub attempts: u64,
    pub duration_ms: u64,
}

fn history_path() -> PathBuf {
    data_dir().join("stats.json")
}

pub fn load_history() -> Vec<CrackRecord> {
    std::fs::read_to_string(history_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_history(records: &[CrackRecord]) {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(records) {
        let _ = std::fs::write(history_path(), json);
    }
}

pub fn add_record(record: CrackRecord) {
    let mut records = load_history();
    records.insert(0, record);
    records.truncate(100);
    save_history(&records);
}

pub fn clear_history() {
    save_history(&[]);
}
