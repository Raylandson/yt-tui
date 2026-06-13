use ratatui::{
    backend::Backend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Gauge, Paragraph, Row, Table, Tabs},
    Frame,
};

use crate::state::{App, DownloadStatus, Tab};

pub fn draw(f: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints(
            [
                Constraint::Length(3),
                Constraint::Min(0),
                Constraint::Length(3),
            ]
            .as_ref(),
        )
        .split(f.area());

    draw_header(f, app, chunks[0]);
    draw_main(f, app, chunks[1]);
    draw_footer(f, app, chunks[2]);
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let titles: Vec<Line> = vec!["Input", "Options", "Queue", "Log"]
        .into_iter()
        .map(|t| Line::from(Span::styled(t, Style::default().fg(Color::Green))))
        .collect();

    let tabs = Tabs::new(titles)
        .block(Block::default().borders(Borders::ALL).title(" yt-tui "))
        .select(app.current_tab.clone() as usize)
        .style(Style::default().fg(Color::Cyan))
        .highlight_style(
            Style::default()
                .add_modifier(Modifier::BOLD)
                .bg(Color::Black),
        );

    f.render_widget(tabs, area);
}

fn draw_main(f: &mut Frame, app: &App, area: Rect) {
    match app.current_tab {
        Tab::Input => draw_input(f, app, area),
        Tab::Options => draw_options(f, app, area),
        Tab::Queue => draw_queue(f, app, area),
        Tab::Log => draw_log(f, app, area),
    }
}

fn draw_input(f: &mut Frame, app: &App, area: Rect) {
    let title = if app.is_fetching_metadata {
        " Enter YouTube URL [FETCHING METADATA...] "
    } else {
        " Enter YouTube URL "
    };
    
    let block = Block::default()
        .borders(Borders::ALL)
        .title(title);
    
    let p = Paragraph::new(app.input_value.value())
        .block(block)
        .style(if app.is_fetching_metadata { Style::default().fg(Color::DarkGray) } else { Style::default().fg(Color::Yellow) });

    f.render_widget(p, area);
}

fn draw_options(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default().borders(Borders::ALL).title(" Options ");
    
    if let Some(metadata) = &app.active_metadata {
        let mut lines = vec![Line::from(Span::styled(format!("Title: {}", metadata.title), Style::default().add_modifier(Modifier::BOLD)))];
        lines.push(Line::from(""));
        
        if metadata._type.as_deref() == Some("playlist") {
            lines.push(Line::from(Span::styled("Type: Playlist (Will download all videos)", Style::default().fg(Color::Magenta))));
            lines.push(Line::from("Format selection is bypassed for playlists. It will use config defaults."));
        } else {
            lines.push(Line::from("Available Formats:"));
            for format in metadata.formats.iter().rev().take(10) { // show best 10
                let res = format.resolution.as_deref().unwrap_or("audio only");
                let ext = &format.ext;
                let note = format.format_note.as_deref().unwrap_or("");
                lines.push(Line::from(format!("- {} ({}): {}", res, ext, note)));
            }
        }

        let p = Paragraph::new(lines).block(block);
        f.render_widget(p, area);
    } else {
        let p = Paragraph::new("No metadata loaded. Enter URL in Input tab.")
            .block(block)
            .style(Style::default().fg(Color::DarkGray));
        f.render_widget(p, area);
    }
}

fn draw_queue(f: &mut Frame, app: &App, area: Rect) {
    let main_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(3)].as_ref())
        .split(area);

    let rows: Vec<Row> = app.queue.tasks.iter().map(|t| {
        let status = match &t.status {
            DownloadStatus::Pending => "Pending".to_string(),
            DownloadStatus::Downloading { percent, eta } => format!("{percent:.1}% | ETA: {eta}"),
            DownloadStatus::Completed => "Completed".to_string(),
            DownloadStatus::Failed(e) => format!("Failed: {e}"),
        };
        Row::new(vec![t.url.clone(), t.title.clone().unwrap_or("Unknown".to_string()), status])
    }).collect();

    let table = Table::new(rows, [Constraint::Percentage(40), Constraint::Percentage(40), Constraint::Percentage(20)])
        .block(Block::default().borders(Borders::ALL).title(" Downloads "))
        .header(Row::new(vec!["URL", "Title", "Status"]).style(Style::default().add_modifier(Modifier::BOLD)));
    
    f.render_widget(table, main_chunks[0]);

    if let Some(active) = app.queue.tasks.iter().find(|t| matches!(t.status, DownloadStatus::Downloading { .. })) {
        if let DownloadStatus::Downloading { percent, .. } = active.status {
            let gauge = Gauge::default()
                .block(Block::default().borders(Borders::ALL).title(" Active Download "))
                .gauge_style(Style::default().fg(Color::Yellow).bg(Color::Black))
                .percent(percent as u16);
            f.render_widget(gauge, main_chunks[1]);
        }
    }
}

fn draw_log(f: &mut Frame, _app: &App, area: Rect) {
    let block = Block::default().borders(Borders::ALL).title(" Logs ");
    let p = Paragraph::new("Log view placeholder").block(block);
    f.render_widget(p, area);
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let pl_status = if app.download_playlist { "ON" } else { "OFF" };
    let text = format!(" [Tab/Shift+Tab] Switch Tabs | [q] Quit | [Enter] Select | [Ctrl+P] Download Playlist: {} ", pl_status);
    let p = Paragraph::new(text)
        .style(Style::default().fg(Color::Gray))
        .block(Block::default().borders(Borders::ALL));
    f.render_widget(p, area);
}
