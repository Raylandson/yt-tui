use serde::{Deserialize, Serialize};
use directories::ProjectDirs;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AppConfig {
    pub default_download_path: Option<String>,
    pub preferred_video_quality: Option<String>,
    pub default_audio_format: Option<String>,
    pub embed_thumbnail: Option<bool>,
    pub js_runtime: Option<String>,
    pub player_clients: Option<String>,
    pub cookies_from_browser: Option<String>,
    pub cookies_file: Option<String>,
    pub extra_args: Option<Vec<String>>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            default_download_path: None,
            preferred_video_quality: Some("1080p".to_string()),
            default_audio_format: Some("mp3".to_string()),
            embed_thumbnail: Some(true),
            js_runtime: None,
            player_clients: None,
            cookies_from_browser: None,
            cookies_file: None,
            extra_args: None,
        }
    }
}

pub fn detect_js_runtime() -> Option<&'static str> {
    const RUNTIMES: [&str; 4] = ["deno", "node", "bun", "quickjs"];
    RUNTIMES.into_iter().find(|&runtime| {
        std::process::Command::new(runtime)
            .arg("--version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

pub fn load_config() -> AppConfig {
    if let Some(proj_dirs) = ProjectDirs::from("com", "yt-tui", "yt-tui") {
        let config_file = proj_dirs.config_dir().join("config.toml");
        #[allow(clippy::collapsible_if)]
        if let Ok(contents) = std::fs::read_to_string(config_file) {
            if let Ok(config) = toml::from_str(&contents) {
                return config;
            }
        }
    }
    AppConfig::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = AppConfig::default();
        assert_eq!(config.preferred_video_quality.as_deref(), Some("1080p"));
        assert_eq!(config.default_audio_format.as_deref(), Some("mp3"));
        assert_eq!(config.embed_thumbnail, Some(true));
        assert!(config.js_runtime.is_none());
        assert!(config.player_clients.is_none());
    }

    #[test]
    fn test_parse_custom_config() {
        let toml_str = r#"
            default_download_path = "/tmp"
            preferred_video_quality = "720p"
            default_audio_format = "opus"
            embed_thumbnail = false
            js_runtime = "node"
            player_clients = "ios,android"
            cookies_from_browser = "firefox"
            extra_args = ["--geo-bypass"]
        "#;
        let config: AppConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(config.default_download_path.as_deref(), Some("/tmp"));
        assert_eq!(config.preferred_video_quality.as_deref(), Some("720p"));
        assert_eq!(config.default_audio_format.as_deref(), Some("opus"));
        assert_eq!(config.embed_thumbnail, Some(false));
        assert_eq!(config.js_runtime.as_deref(), Some("node"));
        assert_eq!(config.player_clients.as_deref(), Some("ios,android"));
        assert_eq!(config.cookies_from_browser.as_deref(), Some("firefox"));
        assert_eq!(config.extra_args, Some(vec!["--geo-bypass".to_string()]));
    }

    #[test]
    fn test_detect_js_runtime() {
        let detected = detect_js_runtime();
        // Since node is installed on the system, detected should be Some("node") or another runtime
        assert!(detected.is_some());
    }
}


