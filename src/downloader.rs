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

pub async fn fetch_metadata(url: &str, download_playlist: bool) -> Result<VideoInfo, String> {
    let mut cmd = Command::new("yt-dlp");
    
    let playlist_arg = if download_playlist { "--flat-playlist" } else { "--no-playlist" };

    let output = cmd.kill_on_drop(true)
        .arg("-J")
        .arg(playlist_arg)
        .arg(url)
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
pub async fn fetch_title(url: &str) -> Result<String, String> {
    let output = Command::new("yt-dlp")
        .kill_on_drop(true)
        .arg("--print")
        .arg("title")
        .arg(url)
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

    if let Some(path) = config.default_download_path {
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
        if let Some(quality) = config.preferred_video_quality {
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
