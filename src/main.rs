use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event as CEvent, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io;
use std::process::Command;
use std::time::Duration;
use tokio::sync::mpsc;
use tui_input::backend::crossterm::EventHandler;

mod state;
mod events;
mod ui;
mod downloader;
mod config;

use state::{App, DownloadStatus};
use events::AppEvent;

fn check_dependencies() -> Result<(), String> {
    let yt_dlp_check = Command::new("yt-dlp").arg("--version").output();
    match yt_dlp_check {
        Ok(output) if output.status.success() => {}
        _ => return Err("yt-dlp is not installed or not in PATH".to_string()),
    }

    let ffmpeg_check = Command::new("ffmpeg").arg("-version").output();
    match ffmpeg_check {
        Ok(output) if output.status.success() => {}
        _ => return Err("ffmpeg is not installed or not in PATH".to_string()),
    }

    Ok(())
}

fn setup_panic_hook() {
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture);
        original_hook(panic_info);
    }));
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Err(e) = check_dependencies() {
        eprintln!("Startup check failed: {}", e);
        std::process::exit(1);
    }
    
    // Setup logging (Phase 5)
    if let Some(proj_dirs) = directories::ProjectDirs::from("com", "yt-tui", "yt-tui") {
        let log_dir = proj_dirs.data_local_dir();
        std::fs::create_dir_all(log_dir)?;
        let file_appender = tracing_appender::rolling::daily(log_dir, "debug.log");
        tracing_subscriber::fmt()
            .with_writer(file_appender)
            .with_ansi(false)
            .init();
    }

    setup_panic_hook();

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let config = config::load_config();
    let mut app = App::new(config.clone());
    if let Some(proj_dirs) = directories::ProjectDirs::from("com", "yt-tui", "yt-tui") {
        let config_path = proj_dirs.config_dir().join("config.toml");
        app.logs.push_back(format!("[LOG] Config path: {}", config_path.display()));
        if config_path.exists() {
            app.logs.push_back("[LOG] Successfully loaded custom config.toml".to_string());
        } else {
            app.logs.push_back("[LOG] config.toml not found, using default settings".to_string());
        }
    }
    if let Some(runtime) = app.config.js_runtime.as_deref().or_else(|| config::detect_js_runtime()) {
        app.logs.push_back(format!("[LOG] Using JS runtime for yt-dlp: {}", runtime));
    } else {
        app.logs.push_back("[LOG] Warning: No JavaScript runtime (node/deno/bun/quickjs) detected. YouTube extraction may fail.".to_string());
    }
    let (tx, mut rx) = mpsc::unbounded_channel();

    let tick_rate = Duration::from_millis(250);
    let tx_tick = tx.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(tick_rate).await;
            if tx_tick.send(AppEvent::Tick).is_err() {
                break;
            }
        }
    });

    let tx_input = tx.clone();
    tokio::task::spawn_blocking(move || {
        loop {
            if tx_input.is_closed() {
                break;
            }
            match crossterm::event::poll(Duration::from_millis(100)) {
                Ok(true) => {
                    #[allow(clippy::collapsible_if)]
                    if let Ok(CEvent::Key(key)) = event::read() {
                        if tx_input.send(AppEvent::Input(key)).is_err() {
                            break;
                        }
                    }
                }
                Ok(false) => {}
                Err(_) => {
                    break;
                }
            }
        }
    });

    loop {
        terminal.draw(|f| ui::draw(f, &app))?;

        if let Some(event) = rx.recv().await {
            match event {
                AppEvent::Tick => {}
                AppEvent::Input(key) => {
                    if (key.modifiers == crossterm::event::KeyModifiers::CONTROL && key.code == KeyCode::Char('c')) || key.code == KeyCode::Esc {
                        app.should_quit = true;
                    } else if key.code == KeyCode::Tab {
                        app.next_tab();
                    } else if key.code == KeyCode::BackTab {
                        app.prev_tab();
                    } else if key.code == KeyCode::F(1) {
                        app.current_tab = state::Tab::Input;
                    } else if key.code == KeyCode::F(2) {
                        app.current_tab = state::Tab::Options;
                    } else if key.code == KeyCode::F(3) {
                        app.current_tab = state::Tab::Queue;
                    } else if key.code == KeyCode::F(4) {
                        app.current_tab = state::Tab::Log;
                    } else if app.current_tab != state::Tab::Input && key.code == KeyCode::Char('1') {
                        app.current_tab = state::Tab::Input;
                    } else if app.current_tab != state::Tab::Input && key.code == KeyCode::Char('2') {
                        app.current_tab = state::Tab::Options;
                    } else if app.current_tab != state::Tab::Input && key.code == KeyCode::Char('3') {
                        app.current_tab = state::Tab::Queue;
                    } else if app.current_tab != state::Tab::Input && key.code == KeyCode::Char('4') {
                        app.current_tab = state::Tab::Log;
                    } else {
                        // Handle input based on current tab
                        if key.modifiers == crossterm::event::KeyModifiers::CONTROL && key.code == KeyCode::Char('p') {
                            app.download_playlist = !app.download_playlist;
                        } else {
                            match app.current_tab {
                                state::Tab::Input => {
                                    match key.code {
                                        KeyCode::Char('n') if key.modifiers.contains(crossterm::event::KeyModifiers::CONTROL) => {
                                            let val = app.input_value.value().to_string();
                                            if !val.is_empty() {
                                                app.input_links.push(val);
                                                app.input_value.reset();
                                            }
                                        }
                                        KeyCode::Char('d') if key.modifiers.contains(crossterm::event::KeyModifiers::CONTROL) => {
                                            app.input_links.clear();
                                            app.input_value.reset();
                                        }
                                        KeyCode::Enter => {
                                            if app.is_fetching_metadata {
                                                continue;
                                            }
                                            let val = app.input_value.value().to_string();
                                            if !val.is_empty() {
                                                app.input_links.push(val);
                                                app.input_value.reset();
                                            }

                                            if !app.input_links.is_empty() {
                                                app.is_fetching_metadata = true;
                                                let tx_meta = tx.clone();
                                                let links = app.input_links.clone();
                                                app.input_links.clear();
                                                let download_pl = app.download_playlist;
                                                
                                                if links.len() == 1 && !download_pl {
                                                    let url_clone = links[0].clone();
                                                    let cfg = app.config.clone();
                                                    tokio::spawn(async move {
                                                        let res = downloader::fetch_metadata(&url_clone, false, &cfg).await;
                                                        let _ = tx_meta.send(AppEvent::MetadataFetched { url: url_clone, res });
                                                    });
                                                } else {
                                                    let is_playlist_mock = download_pl && links.len() == 1;
                                                    let title = if is_playlist_mock { "Playlist".to_string() } else { format!("Batch of {} links", links.len()) };
                                                    let id = if is_playlist_mock { "playlist_mock".to_string() } else { "batch".to_string() };
                                                    
                                                    let entries = if is_playlist_mock {
                                                        None
                                                    } else {
                                                        Some(links.iter().map(|u| crate::downloader::PlaylistEntry { url: u.clone(), title: None }).collect())
                                                    };
                                                    
                                                    let mock_info = crate::downloader::VideoInfo {
                                                        title,
                                                        id: id.clone(),
                                                        formats: vec![],
                                                        _type: Some("playlist".to_string()),
                                                        original_url: if is_playlist_mock { links[0].clone() } else { "batch".to_string() },
                                                        entries,
                                                    };
                                                    let _ = tx_meta.send(AppEvent::MetadataFetched { 
                                                        url: id, 
                                                        res: Ok(mock_info) 
                                                    });
                                                    
                                                    if is_playlist_mock {
                                                         let url_clone = links[0].clone();
                                                         let tx_bg = tx.clone();
                                                         let cfg = app.config.clone();
                                                         tokio::spawn(async move {
                                                             match downloader::fetch_metadata(&url_clone, true, &cfg).await {
                                                                 Ok(downloader::VideoInfo { entries: Some(entries), .. }) => {
                                                                     let _ = tx_bg.send(AppEvent::BackgroundPlaylistFetched { original_url: url_clone, entries });
                                                                 }
                                                                 Ok(_) => {
                                                                     let _ = tx_bg.send(AppEvent::Error {
                                                                         url: Some(url_clone),
                                                                         download_type: None,
                                                                         msg: "No playlist entries found".to_string(),
                                                                     });
                                                                 }
                                                                 Err(e) => {
                                                                     let _ = tx_bg.send(AppEvent::Error {
                                                                         url: Some(url_clone),
                                                                         download_type: None,
                                                                         msg: format!("Failed to fetch playlist: {}", e),
                                                                     });
                                                                 }
                                                             }
                                                         });
                                                     } else {
                                                        for url in links {
                                                            let u = url.clone();
                                                            let tx_bg = tx.clone();
                                                            let cfg = app.config.clone();
                                                            tokio::spawn(async move {
                                                                if let Ok(info) = downloader::fetch_metadata(&u, false, &cfg).await {
                                                                    let _ = tx_bg.send(AppEvent::TitleFetched { url: u, title: info.title });
                                                                }
                                                            });
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        _ => {
                                            app.input_value.handle_event(&CEvent::Key(key));
                                        }
                                    }
                                }
                                state::Tab::Options => {
                                match key.code {
                                    KeyCode::Enter => {
                                        #[allow(clippy::collapsible_if)]
                                        if let Some(metadata) = app.active_metadata.clone() {
                                             if app.options_scroll < app.download_options.len() {
                                                 let format_id = app.download_options[app.options_scroll].1.clone();
                                                 if metadata.id == "playlist_mock" {
                                                     let url = metadata.original_url.clone();
                                                     
                                                     if let Some(entries) = metadata.entries.clone() {
                                                         let _ = tx.send(AppEvent::PlaylistUnrolled {
                                                             original_url: url,
                                                             entries,
                                                             format_id: format_id.clone(),
                                                         });
                                                     } else {
                                                         let dl_type = crate::downloader::DownloadType::from_format_id_simple(&format_id);
                                                         app.add_to_queue(url.clone(), Some("Fetching playlist entries...".to_string()), dl_type);
                                                         app.queue.sort();
                                                         app.pending_playlist_unroll = Some((url.clone(), format_id.clone()));
                                                     }
                                                 } else {
                                                     let is_batch = metadata.id == "batch";
                                                     
                                                     let links: Vec<(String, Option<String>)> = if let Some(entries) = &metadata.entries {
                                                         entries.iter().map(|e| (e.url.clone(), e.title.clone())).collect()
                                                     } else {
                                                         metadata.original_url.split('\n')
                                                             .filter(|s| !s.is_empty())
                                                             .map(|s| (s.to_string(), if is_batch { None } else { Some(metadata.title.clone()) }))
                                                             .collect()
                                                     };
                                                     
                                                     let download_type = crate::downloader::DownloadType::from_format_id(&format_id, &metadata.formats);
                                                     let mut unique_links = Vec::new();
                                                     for (url, title) in links {
                                                         if app.add_to_queue(url.clone(), title.clone(), download_type) {
                                                             unique_links.push((url, title));
                                                         }
                                                     }
                                                     app.queue.sort();
                                                     
                                                     let tx_dl = tx.clone();
                                                     let cfg = app.config.clone();
                                                     let f_id = format_id.clone();
                                                     
                                                     tokio::spawn(async move {
                                                         for (url, _title) in unique_links {
                                                             // dl_playlist is false because we unrolled it
                                                             downloader::download_video(url, tx_dl.clone(), cfg.clone(), false, f_id.clone(), download_type).await;
                                                         }
                                                     });
                                                 }
                                                
                                                app.current_tab = state::Tab::Queue;
                                            }
                                        }
                                    }
                                    KeyCode::Up => {
                                        if app.options_scroll > 0 {
                                            app.options_scroll -= 1;
                                        }
                                    }
                                    KeyCode::Down => {
                                        if app.options_scroll + 1 < app.download_options.len() {
                                            app.options_scroll += 1;
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            state::Tab::Queue => {
                                match key.code {
                                    KeyCode::Up => {
                                        if app.queue.scroll > 0 {
                                            app.queue.scroll -= 1;
                                        }
                                    }
                                    KeyCode::Down => {
                                        if app.queue.scroll + 1 < app.queue.tasks.len() {
                                            app.queue.scroll += 1;
                                        }
                                    }
                                    KeyCode::PageUp => {
                                        app.queue.scroll = app.queue.scroll.saturating_sub(10);
                                    }
                                    KeyCode::PageDown => {
                                        if !app.queue.tasks.is_empty() {
                                            app.queue.scroll = app.queue.scroll.saturating_add(10).min(app.queue.tasks.len() - 1);
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            _ => {}
                        }
                        }
                    }
                }
                AppEvent::MetadataFetched { url, res } => {
                    app.is_fetching_metadata = false;
                    app.input_value.reset();
                    app.input_links.clear();
                    match res {
                        Ok(info) => {
                            if info._type.as_deref() == Some("playlist") {
                                app.download_options = vec![
                                    ("Best Quality (Any Format)".to_string(), "bestvideo+bestaudio/best".to_string()),
                                    ("Best Audio Only".to_string(), "AUDIO_EXTRACT".to_string()),
                                    ("Max 1080p60 (MP4)".to_string(), "bestvideo[height<=1080][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=1080]+bestaudio/best".to_string()),
                                    ("Max 1080p60 (WebM)".to_string(), "bestvideo[height<=1080][ext=webm]+bestaudio/bestvideo[height<=1080]+bestaudio/best".to_string()),
                                    ("Max 720p60 (MP4)".to_string(), "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=720]+bestaudio/best".to_string()),
                                    ("Max 720p60 (WebM)".to_string(), "bestvideo[height<=720][ext=webm]+bestaudio/bestvideo[height<=720]+bestaudio/best".to_string()),
                                ];
                            } else {
                                let mut opts = vec![
                                    ("Best Video + Audio".to_string(), "bestvideo+bestaudio/best".to_string()),
                                    ("Best Audio Only".to_string(), "AUDIO_EXTRACT".to_string()),
                                ];
                                for format in info.formats.iter().rev().take(20) {
                                    let res = format.resolution.as_deref().unwrap_or("audio only");
                                    let ext = &format.ext;
                                    let note = format.format_note.as_deref().unwrap_or("");
                                    let label = format!("{} ({}): {}", res, ext, note);
                                    opts.push((label, format.format_id.clone()));
                                }
                                app.download_options = opts;
                            }
                            app.options_scroll = 0;
                            app.active_metadata = Some(info);
                            app.current_tab = state::Tab::Options;
                        }
                        Err(e) => {
                             tracing::error!("Failed to fetch metadata: {}", e);
                             for line in e.lines() {
                                 if app.logs.len() >= 500 {
                                     app.logs.pop_front();
                                 }
                                 app.logs.push_back(format!("[ERROR] {line}"));
                             }
                             app.queue.tasks.push(state::DownloadTask {
                                 url,
                                 title: None,
                                 status: state::DownloadStatus::Failed(e),
                                 download_type: crate::downloader::DownloadType::Video,
                             });
                             app.queue.sort();
                             app.current_tab = state::Tab::Queue;
                         }
                    }
                },
                AppEvent::TitleFetched { url, title } => {
                    if let Some(task) = app.queue.tasks.iter_mut().find(|t| t.url == url) {
                        task.title = Some(title.clone());
                    }
                    if let Some(entries) = app.active_metadata.as_mut()
                        .filter(|m| m.id == "batch")
                        .and_then(|m| m.entries.as_mut())
                    {
                        for e in entries {
                            if e.url == url {
                                e.title = Some(title.clone());
                            }
                        }
                    }
                },
                AppEvent::BackgroundPlaylistFetched { original_url, entries } => {
                    if let Some(metadata) = app.active_metadata.as_mut().filter(|m| m.id == "playlist_mock" && m.original_url == original_url) {
                        metadata.entries = Some(entries.clone());
                    }
                    #[allow(clippy::collapsible_if)]
                    if let Some((pending_url, format_id)) = app.pending_playlist_unroll.clone() {
                        if pending_url == original_url {
                            app.pending_playlist_unroll = None;
                            let _ = tx.send(AppEvent::PlaylistUnrolled {
                                original_url,
                                entries,
                                format_id,
                            });
                        }
                    }
                },
                AppEvent::PlaylistUnrolled { original_url, entries, format_id } => {
                    app.queue.tasks.retain(|t| t.url != original_url);
                    let download_type = crate::downloader::DownloadType::from_format_id_simple(&format_id);
                    let mut unique_entries = Vec::new();
                    for entry in entries {
                        if app.add_to_queue(entry.url.clone(), entry.title.clone(), download_type) {
                            unique_entries.push(entry);
                        }
                    }
                    app.queue.sort();
                    
                    let tx_dl = tx.clone();
                    let cfg = app.config.clone();
                    tokio::spawn(async move {
                        for entry in unique_entries {
                            crate::downloader::download_video(entry.url, tx_dl.clone(), cfg.clone(), false, format_id.clone(), download_type).await;
                        }
                    });
                },
                AppEvent::DownloadProgress { url, download_type, percent, eta } => {
                    let mut status_changed = false;
                    for task in &mut app.queue.tasks {
                        if task.url == url && task.download_type == download_type {
                            if !matches!(task.status, DownloadStatus::Downloading { .. }) {
                                status_changed = true;
                            }
                            task.status = DownloadStatus::Downloading { percent, eta: eta.clone() };
                        }
                    }
                    if status_changed {
                        app.queue.sort();
                    }
                }
                AppEvent::DownloadComplete { url, download_type, already_downloaded } => {
                    for task in &mut app.queue.tasks {
                        if task.url == url && task.download_type == download_type {
                            if already_downloaded {
                                task.status = DownloadStatus::AlreadyDownloaded;
                            } else {
                                task.status = DownloadStatus::Completed;
                            }
                        }
                    }
                    app.queue.sort();
                },
                AppEvent::Error { url, download_type, msg } => {
                                                     tracing::error!("App Error: {}", msg);
                                                     app.logs.push_back(format!("[ERROR] {}", msg));
                                                     if let Some(url_str) = url {
                                                         let task = if let Some(dl_type) = download_type {
                                                             app.queue.tasks.iter_mut().find(|t| t.url == url_str && t.download_type == dl_type)
                                                         } else {
                                                             None
                                                         };
                                                         let task = if task.is_some() {
                                                             task
                                                         } else {
                                                             app.queue.tasks.iter_mut().find(|t| t.url == url_str)
                                                         };
                                                         if let Some(task) = task {
                                                             task.status = DownloadStatus::Failed(msg.clone());
                                                         }
                                                         if app.pending_playlist_unroll.as_ref().is_some_and(|(pending_url, _)| pending_url == &url_str) {
                                                             app.pending_playlist_unroll = None;
                                                         }
                                                         app.queue.sort();
                                                     }
                                                 }
                AppEvent::Log(msg) => {
                    // Only keep the last 500 logs to prevent memory leak
                    if app.logs.len() >= 500 {
                        app.logs.pop_front();
                    }
                    app.logs.push_back(format!("[LOG] {}", msg));
                }
            }
        }

        if app.should_quit {
            break;
        }
    }

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    Ok(())
}
