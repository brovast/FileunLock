use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::stats::data_dir;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SavedProgress {
    pub path: String,
    pub mode: String,
    pub charset_index: usize,
    pub min_len: usize,
    pub max_len: usize,
    pub mask: String,
    pub wordlist: String,
    pub variants: bool,
    pub custom_charset: String,
    pub next_index: u64,
    pub attempts: u64,
    pub saved_at: String,
}

fn progress_path() -> PathBuf {
    data_dir().join("progress.json")
}

pub fn save(p: &SavedProgress) {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(p) {
        let _ = std::fs::write(progress_path(), json);
    }
}

pub fn load() -> Option<SavedProgress> {
    std::fs::read_to_string(progress_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

pub fn clear() {
    let _ = std::fs::remove_file(progress_path());
}
