#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Input,
    Options,
    Queue,
    Log,
}

impl Tab {
    pub fn next(&self) -> Self {
        match self {
            Tab::Input => Tab::Options,
            Tab::Options => Tab::Queue,
            Tab::Queue => Tab::Log,
            Tab::Log => Tab::Input,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            Tab::Input => Tab::Log,
            Tab::Options => Tab::Input,
            Tab::Queue => Tab::Options,
            Tab::Log => Tab::Queue,
        }
    }
}

pub enum DownloadStatus {
    Pending,
    Downloading { percent: f64, eta: String },
    Completed,
    AlreadyDownloaded,
    Failed(String),
}

pub struct DownloadTask {
    pub url: String,
    pub title: Option<String>,
    pub status: DownloadStatus,
    pub download_type: crate::downloader::DownloadType,
}

pub struct DownloadQueue {
    pub tasks: Vec<DownloadTask>,
    pub scroll: usize,
}

impl DownloadQueue {
    pub fn new() -> Self {
        Self { tasks: Vec::new(), scroll: 0 }
    }

    pub fn add(&mut self, url: String, title: Option<String>, download_type: crate::downloader::DownloadType) {
        self.tasks.push(DownloadTask {
            url,
            title,
            status: DownloadStatus::Pending,
            download_type,
        });
    }

    pub fn sort(&mut self) {
        self.tasks.sort_by(|a, b| {
            // Downloading > Pending > Completed/AlreadyDownloaded > Failed
            let rank = |status: &DownloadStatus| match status {
                DownloadStatus::Downloading { .. } => 0,
                DownloadStatus::Pending => 1,
                DownloadStatus::Completed => 2,
                DownloadStatus::AlreadyDownloaded => 2,
                DownloadStatus::Failed(_) => 3,
            };
            rank(&a.status).cmp(&rank(&b.status))
        });
        if self.tasks.is_empty() {
            self.scroll = 0;
        } else if self.scroll >= self.tasks.len() {
            self.scroll = self.tasks.len() - 1;
        }
    }
}

pub struct App {
    pub current_tab: Tab,
    pub queue: DownloadQueue,
    pub should_quit: bool,
    pub input_value: tui_input::Input,
    pub active_metadata: Option<crate::downloader::VideoInfo>,
    pub config: crate::config::AppConfig,
    pub is_fetching_metadata: bool,
    pub download_playlist: bool,
    pub download_options: Vec<(String, String)>,
    pub options_scroll: usize,
    pub input_links: Vec<String>,
    pub logs: std::collections::VecDeque<String>,
    pub pending_playlist_unroll: Option<(String, String)>,
}

impl App {
    pub fn new(config: crate::config::AppConfig) -> Self {
        Self {
            current_tab: Tab::Input,
            queue: DownloadQueue::new(),
            should_quit: false,
            input_value: tui_input::Input::default(),
            active_metadata: None,
            config,
            is_fetching_metadata: false,
            download_playlist: false,
            download_options: Vec::new(),
            options_scroll: 0,
            input_links: Vec::new(),
            logs: std::collections::VecDeque::new(),
            pending_playlist_unroll: None,
        }
    }

    pub fn next_tab(&mut self) {
        self.current_tab = self.current_tab.next();
    }

    pub fn prev_tab(&mut self) {
        self.current_tab = self.current_tab.prev();
    }

    pub fn add_to_queue(&mut self, url: String, title: Option<String>, download_type: crate::downloader::DownloadType) -> bool {
        if self.queue.tasks.iter().any(|t| t.url == url && t.download_type == download_type) {
            false
        } else {
            self.queue.add(url, title, download_type);
            true
        }
    }
}
