use crossterm::event::KeyEvent;

pub enum AppEvent {
    Tick,
    Input(KeyEvent),
    MetadataFetched { url: String, res: Result<crate::downloader::VideoInfo, String> },
    DownloadProgress { url: String, percent: f64, eta: String },
    DownloadComplete { url: String },
    Error(String),
}
