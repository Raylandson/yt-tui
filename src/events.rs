use crossterm::event::KeyEvent;

pub enum AppEvent {
    Tick,
    Input(KeyEvent),
    MetadataFetched { url: String, res: Result<crate::downloader::VideoInfo, String> },
    TitleFetched { url: String, title: String },
    DownloadProgress { url: String, percent: f64, eta: String },
    DownloadComplete { url: String, already_downloaded: bool },
    PlaylistUnrolled { original_url: String, entries: Vec<crate::downloader::PlaylistEntry>, format_id: String },
    BackgroundPlaylistFetched { original_url: String, entries: Vec<crate::downloader::PlaylistEntry> },
    Error { url: Option<String>, msg: String },
    Log(String),
}
