use serde::{Deserialize, Serialize};
use std::path::PathBuf;

fn default_true() -> bool {
    true
}
fn default_success_text() -> String {
    "密码已找到".into()
}
fn default_fail_text() -> String {
    "未找到密码".into()
}
fn default_author() -> String {
    "brovast".into()
}
fn default_slogan() -> String {
    "简洁、专注、本地运行".into()
}
fn default_scale() -> f32 {
    1.0
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AppConfig {
    pub dark: bool,
    pub mode: String,
    pub charset: usize,
    pub min_len: usize,
    pub max_len: usize,
    pub mask: String,
    pub wordlist: String,
    pub variants: bool,
    pub custom_charset: String,
    #[serde(default = "default_true")]
    pub voice_enabled: bool,
    #[serde(default = "default_success_text")]
    pub voice_success: String,
    #[serde(default = "default_fail_text")]
    pub voice_fail: String,
    #[serde(default)]
    pub music_success: String,
    #[serde(default)]
    pub music_fail: String,
    #[serde(default = "default_author")]
    pub author: String,
    #[serde(default = "default_slogan")]
    pub slogan: String,
    #[serde(default)]
    pub qq: String,
    #[serde(default = "default_scale")]
    pub font_scale: f32,
    #[serde(default)]
    pub guide_seen: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            dark: true,
            mode: "brute".into(),
            charset: 0,
            min_len: 1,
            max_len: 6,
            mask: String::new(),
            wordlist: String::new(),
            variants: true,
            custom_charset: String::new(),
            voice_enabled: true,
            voice_success: default_success_text(),
            voice_fail: default_fail_text(),
            music_success: String::new(),
            music_fail: String::new(),
            author: default_author(),
            slogan: default_slogan(),
            qq: String::new(),
            font_scale: 1.0,
            guide_seen: false,
        }
    }
}

fn config_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("FileunLock")
    } else {
        std::env::temp_dir().join("FileunLock")
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let path = config_dir().join("config.json");
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let dir = config_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(dir.join("config.json"), json);
        }
    }
}
