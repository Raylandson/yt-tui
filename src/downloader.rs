use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
use crate::events::AppEvent;

#[derive(serde::Deserialize, Debug, Clone)]
pub struct PlaylistEntry {
    pub url: String,
    pub title: Option<String>,
}

#[derive(serde::Deserialize, Debug, Clone)]
pub struct VideoInfo {
    pub title: String,
    pub id: String,
    #[serde(default)]
    pub formats: Vec<Format>,
    pub _type: Option<String>,
    #[serde(default)]
    pub original_url: String,
    #[serde(default)]
    pub entries: Option<Vec<PlaylistEntry>>,
}

#[derive(serde::Deserialize, Debug, Clone)]
#[allow(dead_code)]
pub struct Format {
    pub format_id: String,
    pub format_note: Option<String>,
    pub ext: String,
    pub resolution: Option<String>,
    pub acodec: Option<String>,
    pub vcodec: Option<String>,
}

#[derive(serde::Deserialize, serde::Serialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadType {
    Audio,
    Video,
}

impl DownloadType {
    pub fn from_format_id(format_id: &str, formats: &[Format]) -> Self {
        if format_id == "AUDIO_EXTRACT" {
            return DownloadType::Audio;
        }
        if formats.iter().any(|f| f.format_id == format_id && (f.vcodec.as_deref() == Some("none") || f.resolution.as_deref() == Some("audio only"))) {
            return DownloadType::Audio;
        }
        DownloadType::Video
    }

    pub fn from_format_id_simple(format_id: &str) -> Self {
        if format_id == "AUDIO_EXTRACT" {
            DownloadType::Audio
        } else {
            DownloadType::Video
        }
    }
}

pub fn apply_common_yt_dlp_args(cmd: &mut Command, config: &crate::config::AppConfig) {
    let js_runtime = config.js_runtime.as_deref().or_else(|| crate::config::detect_js_runtime());
    if let Some(runtime) = js_runtime {
        cmd.arg("--js-runtimes").arg(runtime);
    }

    let player_clients = config.player_clients.as_deref().unwrap_or("ios,android,web,tv,web_safari");
    if !player_clients.is_empty() {
        cmd.arg("--extractor-args").arg(format!("youtube:player_client={player_clients}"));
    }

    if let Some(browser) = &config.cookies_from_browser {
        cmd.arg("--cookies-from-browser").arg(browser);
    } else if let Some(cookies_path) = &config.cookies_file {
        cmd.arg("--cookies").arg(cookies_path);
    }

    if let Some(extra_args) = &config.extra_args {
        for arg in extra_args {
            cmd.arg(arg);
        }
    }
}

pub async fn fetch_metadata(url: &str, download_playlist: bool, config: &crate::config::AppConfig) -> Result<VideoInfo, String> {
    let mut cmd = Command::new("yt-dlp");
    
    let playlist_arg = if download_playlist { "--flat-playlist" } else { "--no-playlist" };

    cmd.kill_on_drop(true)
        .arg("-J")
        .arg(playlist_arg);

    apply_common_yt_dlp_args(&mut cmd, config);

    let output = cmd.arg(url)
        .output()
        .await
        .map_err(|e| format!("Failed to execute yt-dlp: {}", e))?;

    if !output.status.success() {
        return Err(format!("yt-dlp error: {}", String::from_utf8_lossy(&output.stderr)));
    }

    let mut info: VideoInfo = serde_json::from_slice(&output.stdout).map_err(|e| format!("JSON parse error: {}", e))?;
    info.original_url = url.to_string();
    Ok(info)
}

#[allow(dead_code)]
pub async fn fetch_title(url: &str, config: &crate::config::AppConfig) -> Result<String, String> {
    let mut cmd = Command::new("yt-dlp");
    cmd.kill_on_drop(true)
        .arg("--print")
        .arg("title");

    apply_common_yt_dlp_args(&mut cmd, config);

    let output = cmd.arg(url)
        .output()
        .await
        .map_err(|e| format!("Failed to execute yt-dlp: {}", e))?;

    if !output.status.success() {
        return Err(format!("yt-dlp error: {}", String::from_utf8_lossy(&output.stderr)));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub async fn download_video(url: String, tx: UnboundedSender<AppEvent>, config: crate::config::AppConfig, download_playlist: bool, format_id: String, download_type: DownloadType) {
    let mut cmd = Command::new("yt-dlp");
    
    let playlist_arg = if download_playlist { "--yes-playlist" } else { "--no-playlist" };

    cmd.kill_on_drop(true)
        .arg("--newline")
        .arg("--no-colors")
        .arg(playlist_arg)
        .arg("--progress-template")
        .arg("%(progress._percent_str)s|%(progress._eta_str)s");

    apply_common_yt_dlp_args(&mut cmd, &config);

    if let Some(path) = &config.default_download_path {
        cmd.arg("-P").arg(path);
    }

    if format_id == "AUDIO_EXTRACT" {
        cmd.arg("-f").arg("bestaudio/best");
        cmd.arg("--extract-audio");
        if let Some(audio_format) = &config.default_audio_format {
            cmd.arg("--audio-format").arg(audio_format);
        } else {
            cmd.arg("--audio-format").arg("mp3");
        }
        if config.embed_thumbnail.unwrap_or(true) {
            cmd.arg("--embed-thumbnail");
        }
    } else if format_id.contains("[ext=mp4]") {
        cmd.arg("-f").arg(format_id);
        cmd.arg("--merge-output-format").arg("mp4");
    } else if format_id.contains("[ext=webm]") {
        cmd.arg("-f").arg(format_id);
        cmd.arg("--merge-output-format").arg("webm");
    } else if format_id == "bestvideo+bestaudio/best" {
        // Use config video quality if applicable
        if let Some(quality) = &config.preferred_video_quality {
            cmd.arg("-f").arg(format!("bestvideo[height<={quality}]+bestaudio/best"));
        } else {
            cmd.arg("-f").arg(format_id);
        }
    } else {
        cmd.arg("-f").arg(format_id);
    }

    cmd.arg(&url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => {
            let _ = tx.send(AppEvent::Error { url: Some(url.clone()), download_type: Some(download_type), msg: format!("Failed to spawn yt-dlp: {}", e) });
            return;
        }
    };

    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout).lines();

    let stderr = child.stderr.take().unwrap();
    let tx_err = tx.clone();
    tokio::spawn(async move {
        let mut err_reader = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = err_reader.next_line().await {
            let _ = tx_err.send(AppEvent::Log(line));
        }
    });

    let mut already_downloaded = false;

    while let Ok(Some(line)) = reader.next_line().await {
        if line.contains("has already been downloaded") {
            already_downloaded = true;
        }

        // e.g. " 45.3%|00:15" or "~45.3%|00:15"
        let parts: Vec<&str> = line.trim().split('|').collect();
        let mut parsed_progress = false;
        if parts.len() == 2 {
            let pct_str = parts[0].replace(['~', '%'], "");
            if let Ok(percent) = pct_str.trim().parse::<f64>() {
                let eta = parts[1].trim().to_string();
                let _ = tx.send(AppEvent::DownloadProgress {
                    url: url.clone(),
                    download_type,
                    percent,
                    eta,
                });
                parsed_progress = true;
            }
        }

        if !parsed_progress {
            let _ = tx.send(AppEvent::Log(line));
        }
    }

    match child.wait().await {
        Ok(status) if status.success() => {
            let _ = tx.send(AppEvent::DownloadComplete { url, download_type, already_downloaded });
        }
        Ok(status) => {
            let _ = tx.send(AppEvent::Error { url: Some(url.clone()), download_type: Some(download_type), msg: format!("yt-dlp exited with status {}", status) });
        }
        Err(e) => {
            let _ = tx.send(AppEvent::Error { url: Some(url.clone()), download_type: Some(download_type), msg: format!("Failed to wait on yt-dlp: {}", e) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_download_type_from_format_id() {
        assert_eq!(DownloadType::from_format_id_simple("AUDIO_EXTRACT"), DownloadType::Audio);
        assert_eq!(DownloadType::from_format_id_simple("18"), DownloadType::Video);

        let formats = vec![
            Format {
                format_id: "251".to_string(),
                format_note: Some("medium".to_string()),
                ext: "webm".to_string(),
                resolution: Some("audio only".to_string()),
                acodec: Some("opus".to_string()),
                vcodec: Some("none".to_string()),
            },
            Format {
                format_id: "137".to_string(),
                format_note: Some("1080p".to_string()),
                ext: "mp4".to_string(),
                resolution: Some("1920x1080".to_string()),
                acodec: None,
                vcodec: Some("avc1".to_string()),
            },
        ];

        assert_eq!(DownloadType::from_format_id("251", &formats), DownloadType::Audio);
        assert_eq!(DownloadType::from_format_id("137", &formats), DownloadType::Video);
        assert_eq!(DownloadType::from_format_id("AUDIO_EXTRACT", &formats), DownloadType::Audio);
    }

    #[test]
    fn test_apply_common_yt_dlp_args() {
        let config = crate::config::AppConfig {
            js_runtime: Some("node".to_string()),
            player_clients: Some("ios,android".to_string()),
            cookies_from_browser: Some("firefox".to_string()),
            cookies_file: None,
            extra_args: Some(vec!["--no-check-certificates".to_string()]),
            ..Default::default()
        };

        let mut cmd = Command::new("yt-dlp");
        apply_common_yt_dlp_args(&mut cmd, &config);
        // Ensure cmd is built without errors
    }
}

