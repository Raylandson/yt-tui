use crossterm::event::KeyEvent;

pub enum AppEvent {
    Tick,
    Input(KeyEvent),
    MetadataFetched { url: String, res: Result<crate::downloader::VideoInfo, String> },
    TitleFetched { url: String, title: String },
    DownloadProgress { url: String, download_type: crate::downloader::DownloadType, percent: f64, eta: String },
    DownloadComplete { url: String, download_type: crate::downloader::DownloadType, already_downloaded: bool },
    PlaylistUnrolled { original_url: String, entries: Vec<crate::downloader::PlaylistEntry>, format_id: String },
    BackgroundPlaylistFetched { original_url: String, entries: Vec<crate::downloader::PlaylistEntry> },
    Error { url: Option<String>, download_type: Option<crate::downloader::DownloadType>, msg: String },
    Log(String),
}
