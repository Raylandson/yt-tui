use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use directories::ProjectDirs;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AppConfig {
    pub default_download_path: Option<String>,
    pub preferred_video_quality: Option<String>,
    pub default_audio_format: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            default_download_path: None,
            preferred_video_quality: Some("1080p".to_string()),
            default_audio_format: Some("mp3".to_string()),
        }
    }
}

pub fn load_config() -> AppConfig {
    if let Some(proj_dirs) = ProjectDirs::from("com", "yt-tui", "yt-tui") {
        let config_dir = proj_dirs.config_dir();
        let config_file = config_dir.join("config.toml");
        
        if config_file.exists() {
            if let Ok(contents) = std::fs::read_to_string(&config_file) {
                if let Ok(config) = toml::from_str(&contents) {
                    return config;
                }
            }
        }
    }
    AppConfig::default()
}
