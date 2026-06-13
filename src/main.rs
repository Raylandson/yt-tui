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
use tracing_subscriber;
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
    let mut app = App::new(config);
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
            if crossterm::event::poll(Duration::from_millis(100)).unwrap() {
                if let CEvent::Key(key) = event::read().unwrap() {
                    if tx_input.send(AppEvent::Input(key)).is_err() {
                        break;
                    }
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
                    if key.modifiers == crossterm::event::KeyModifiers::CONTROL && key.code == KeyCode::Char('c') {
                        app.should_quit = true;
                    } else if key.code == KeyCode::Esc {
                        app.should_quit = true;
                    } else if key.code == KeyCode::Char('q') && app.current_tab != state::Tab::Input {
                        app.should_quit = true;
                    } else if key.code == KeyCode::Tab {
                        app.next_tab();
                    } else if key.code == KeyCode::BackTab {
                        app.prev_tab();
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
                                                
                                                if links.len() == 1 {
                                                    let url_clone = links[0].clone();
                                                    tokio::spawn(async move {
                                                        let res = downloader::fetch_metadata(&url_clone, download_pl).await;
                                                        let _ = tx_meta.send(AppEvent::MetadataFetched { url: url_clone, res });
                                                    });
                                                } else {
                                                    let mock_info = crate::downloader::VideoInfo {
                                                        title: format!("Batch of {} links", links.len()),
                                                        id: "batch".to_string(),
                                                        formats: vec![],
                                                        _type: Some("playlist".to_string()),
                                                        original_url: links.join("\n"),
                                                        entries: None,
                                                    };
                                                    let _ = tx_meta.send(AppEvent::MetadataFetched { 
                                                        url: "batch".to_string(), 
                                                        res: Ok(mock_info) 
                                                    });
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
                                        if let Some(metadata) = app.active_metadata.clone() {
                                            if app.options_scroll < app.download_options.len() {
                                                let format_id = app.download_options[app.options_scroll].1.clone();
                                                let is_batch = metadata.id == "batch";
                                                
                                                let links: Vec<(String, Option<String>)> = if let Some(entries) = &metadata.entries {
                                                    entries.iter().map(|e| (e.url.clone(), e.title.clone())).collect()
                                                } else {
                                                    metadata.original_url.split('\n')
                                                        .filter(|s| !s.is_empty())
                                                        .map(|s| (s.to_string(), if is_batch { None } else { Some(metadata.title.clone()) }))
                                                        .collect()
                                                };
                                                
                                                for (url, title) in &links {
                                                    app.add_to_queue(url.clone(), title.clone());
                                                    
                                                    if is_batch && title.is_none() {
                                                        let tx_meta = tx.clone();
                                                        let u = url.clone();
                                                        tokio::spawn(async move {
                                                            match downloader::fetch_metadata(&u, false).await {
                                                                Ok(info) => {
                                                                    let _ = tx_meta.send(AppEvent::TitleFetched { url: u, title: info.title });
                                                                }
                                                                Err(e) => {
                                                                    let _ = tx_meta.send(AppEvent::Log(format!("Title fetch failed for {}: {}", u, e)));
                                                                }
                                                            }
                                                        });
                                                    }
                                                }
                                                
                                                let tx_dl = tx.clone();
                                                let cfg = app.config.clone();
                                                let f_id = format_id.clone();
                                                
                                                tokio::spawn(async move {
                                                    for (url, _title) in links {
                                                        // dl_playlist is false because we unrolled it
                                                        downloader::download_video(url, tx_dl.clone(), cfg.clone(), false, f_id.clone()).await;
                                                    }
                                                });
                                                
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
                                    ("Max 1080p60 (MP4)".to_string(), "bestvideo[height<=1080][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=1080]+bestaudio/best".to_string()),
                                    ("Max 1080p60 (WebM)".to_string(), "bestvideo[height<=1080][ext=webm]+bestaudio/bestvideo[height<=1080]+bestaudio/best".to_string()),
                                    ("Max 720p60 (MP4)".to_string(), "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=720]+bestaudio/best".to_string()),
                                    ("Max 720p60 (WebM)".to_string(), "bestvideo[height<=720][ext=webm]+bestaudio/bestvideo[height<=720]+bestaudio/best".to_string()),
                                    ("Best Audio Only".to_string(), "AUDIO_EXTRACT".to_string()),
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
                            app.logs.push(format!("[ERROR] Metadata fetch failed for {}: {}", url, e));
                            app.queue.tasks.push(state::DownloadTask {
                                url,
                                title: None,
                                status: state::DownloadStatus::Failed(e),
                            });
                            app.current_tab = state::Tab::Queue;
                        }
                    }
                },
                AppEvent::TitleFetched { url, title } => {
                    if let Some(task) = app.queue.tasks.iter_mut().find(|t| t.url == url) {
                        task.title = Some(title);
                    }
                },
                AppEvent::DownloadProgress { url, percent, eta } => {
                    for task in &mut app.queue.tasks {
                        if task.url == url {
                            task.status = DownloadStatus::Downloading { percent, eta: eta.clone() };
                        }
                    }
                }
                AppEvent::DownloadComplete { url } => {
                    for task in &mut app.queue.tasks {
                        if task.url == url {
                            task.status = DownloadStatus::Completed;
                        }
                    }
                }
                AppEvent::Error { url, msg } => {
                    tracing::error!("App Error: {}", msg);
                    app.logs.push(format!("[ERROR] {}", msg));
                    if let Some(url_str) = url {
                        if let Some(task) = app.queue.tasks.iter_mut().find(|t| t.url == url_str) {
                            task.status = DownloadStatus::Failed(msg);
                        }
                    }
                }
                AppEvent::Log(msg) => {
                    // Only keep the last 500 logs to prevent memory leak
                    if app.logs.len() > 500 {
                        app.logs.remove(0);
                    }
                    app.logs.push(format!("[LOG] {}", msg));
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
