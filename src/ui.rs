use ratatui::{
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
                Constraint::Length(4),
            ]
            .as_ref(),
        )
        .split(f.area());

    draw_header(f, app, chunks[0]);
    draw_main(f, app, chunks[1]);
    draw_footer(f, app, chunks[2]);
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let tabs_list = vec!["[1] Input", "[2] Options", "[3] Queue", "[4] Log"];
    let titles: Vec<Line> = tabs_list
        .into_iter()
        .enumerate()
        .map(|(i, t)| {
            if i == app.current_tab as usize {
                Line::from(Span::styled(t, Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)))
            } else {
                Line::from(Span::styled(t, Style::default().fg(Color::Gray)))
            }
        })
        .collect();

    let tabs = Tabs::new(titles)
        .block(Block::default().borders(Borders::ALL).title(" yt-tui "))
        .select(app.current_tab as usize)
        .style(Style::default().fg(Color::Cyan))
        .highlight_style(
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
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
        " Enter YouTube URL(s) [FETCHING METADATA...] "
    } else {
        " Enter YouTube URL(s) (Ctrl+N to add next link) "
    };
    
    let block = Block::default()
        .borders(Borders::ALL)
        .title(title);
    
    let mut lines = Vec::new();
    for link in &app.input_links {
        lines.push(Line::from(link.as_str()));
    }
    lines.push(Line::from(app.input_value.value()));

    let inner_area = block.inner(area);
    let p = Paragraph::new(lines)
        .block(block)
        .style(if app.is_fetching_metadata { Style::default().fg(Color::DarkGray) } else { Style::default().fg(Color::Yellow) });

    f.render_widget(p, area);

    if !app.is_fetching_metadata {
        let cursor_x = inner_area.x.saturating_add(app.input_value.visual_cursor() as u16);
        let cursor_y = inner_area.y.saturating_add(app.input_links.len() as u16);
        f.set_cursor_position((cursor_x, cursor_y));
    }
}

fn draw_options(f: &mut Frame, app: &App, area: Rect) {
    if let Some(metadata) = &app.active_metadata {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(3), Constraint::Min(0)].as_ref())
            .split(area);
            
        let title_block = Block::default().borders(Borders::ALL).title(" Info ");
        let options_block = Block::default().borders(Borders::ALL).title(" Select Format (Up/Down) ");

        let title_text = format!("Title: {}", metadata.title);
        let p = Paragraph::new(Span::styled(title_text, Style::default().add_modifier(Modifier::BOLD)))
            .block(title_block);
        f.render_widget(p, chunks[0]);

        let items: Vec<ratatui::widgets::ListItem> = app.download_options.iter().enumerate().map(|(i, (label, _))| {
            let style = if i == app.options_scroll {
                Style::default().fg(Color::Black).bg(Color::White).add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let display_label = if i == app.options_scroll {
                format!("→ {}", label)
            } else {
                format!("  {}", label)
            };
            ratatui::widgets::ListItem::new(Span::styled(display_label, style))
        }).collect();

        let list = ratatui::widgets::List::new(items).block(options_block);
        
        let mut state = ratatui::widgets::ListState::default();
        state.select(Some(app.options_scroll));
        
        f.render_stateful_widget(list, chunks[1], &mut state);
    } else {
        let p = Paragraph::new("\n\n\nNo metadata loaded.\n\nGo to the [1] Input tab, enter a YouTube URL,\nand press [Enter] to fetch formats.")
            .block(Block::default().borders(Borders::ALL).title(" Info / Formats "))
            .alignment(ratatui::layout::Alignment::Center)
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
        let (status_text, color) = match &t.status {
            DownloadStatus::Pending => ("Pending".to_string(), Color::Gray),
            DownloadStatus::Downloading { percent, eta } => (format!("{percent:.1}% | ETA: {eta}"), Color::Yellow),
            DownloadStatus::Completed => ("Completed".to_string(), Color::Green),
            DownloadStatus::AlreadyDownloaded => ("Already Downloaded".to_string(), Color::Blue),
            DownloadStatus::Failed(e) => (format!("Failed: {e}"), Color::Red),
        };
        let type_prefix = match t.download_type {
            crate::downloader::DownloadType::Audio => "[Audio] ",
            crate::downloader::DownloadType::Video => "[Video] ",
        };
        let title_text = format!("{}{}", type_prefix, t.title.clone().unwrap_or("Unknown".to_string()));
        Row::new(vec![t.url.clone(), title_text, status_text])
            .style(Style::default().fg(color))
    }).collect();

    let total_tasks = app.queue.tasks.len();
    let completed_tasks = app.queue.tasks.iter().filter(|t| matches!(t.status, DownloadStatus::Completed | DownloadStatus::AlreadyDownloaded)).count();

    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Downloads (Up/Down to scroll) ")
        .title(ratatui::text::Line::from(format!(" {}/{} ", completed_tasks, total_tasks)).alignment(ratatui::layout::Alignment::Right));

    let table = Table::new(rows, [Constraint::Percentage(40), Constraint::Percentage(40), Constraint::Percentage(20)])
        .block(block)
        .header(Row::new(vec!["URL", "Title", "Status"]).style(Style::default().add_modifier(Modifier::BOLD).fg(Color::White)))
        .row_highlight_style(Style::default().add_modifier(Modifier::BOLD).bg(Color::DarkGray));
    
    let mut table_state = ratatui::widgets::TableState::default();
    table_state.select(Some(app.queue.scroll));

    f.render_stateful_widget(table, main_chunks[0], &mut table_state);

    let visible_rows = main_chunks[0].height.saturating_sub(3) as usize;
    if total_tasks > visible_rows {
        let mut scrollbar_state = ratatui::widgets::ScrollbarState::default()
            .content_length(total_tasks)
            .position(app.queue.scroll);
            
        let scrollbar = ratatui::widgets::Scrollbar::default()
            .orientation(ratatui::widgets::ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("▲"))
            .end_symbol(Some("▼"));

        f.render_stateful_widget(
            scrollbar,
            main_chunks[0].inner(ratatui::layout::Margin {
                vertical: 1,
                horizontal: 0,
            }),
            &mut scrollbar_state,
        );
    }

    if let Some(active) = app.queue.tasks.iter().find(|t| matches!(t.status, DownloadStatus::Downloading { .. })) {
        #[allow(clippy::collapsible_if)]
        if let DownloadStatus::Downloading { percent, .. } = active.status {
            let title_str = match &active.title {
                Some(t) => {
                    let char_count = t.chars().count();
                    if char_count > 50 {
                        let truncated: String = t.chars().take(47).collect();
                        format!(" Active Download: {}... ", truncated)
                    } else {
                        format!(" Active Download: {} ", t)
                    }
                }
                None => " Active Download ".to_string(),
            };
            let gauge = Gauge::default()
                .block(Block::default().borders(Borders::ALL).title(title_str))
                .gauge_style(Style::default().fg(Color::Yellow).bg(Color::Black))
                .percent(percent as u16);
            f.render_widget(gauge, main_chunks[1]);
        }
    }
}

fn draw_log(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default().borders(Borders::ALL).title(" Logs ");
    
    let mut text: Vec<Line> = app.logs.iter().map(|msg| {
        let style = if msg.starts_with("[ERROR]") {
            Style::default().fg(Color::Red)
        } else {
            Style::default().fg(Color::Gray)
        };
        Line::from(Span::styled(msg, style))
    }).collect();
    
    if text.is_empty() {
        text.push(Line::from(Span::styled("No logs yet.", Style::default().fg(Color::DarkGray))));
    }

    // Scroll to bottom
    let text_len = text.len() as u16;
    let height = area.height.saturating_sub(2); // subtract borders
    let scroll = text_len.saturating_sub(height);

    let p = Paragraph::new(text)
        .block(block)
        .scroll((scroll, 0))
        .wrap(ratatui::widgets::Wrap { trim: false });
        
    f.render_widget(p, area);
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Commands ")
        .style(Style::default().fg(Color::Gray));
        
    let inner_area = block.inner(area);
    f.render_widget(block, area);

    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(33),
            Constraint::Percentage(33),
            Constraint::Percentage(34),
        ])
        .split(inner_area);

    let pl_status = if app.download_playlist { "ON" } else { "OFF" };

    let col1 = Paragraph::new(" [Tab/F1-F4] Switch Tabs\n [Esc/Ctrl+C] Quit");
    let col2 = Paragraph::new(" [Enter] Submit\n [Ctrl+N] Add / [Ctrl+D] Clear");
    let col3 = Paragraph::new(format!(" [Ctrl+P] Playlist: {}\n [1-4] Quick Tab Switching", pl_status));

    f.render_widget(col1, chunks[0]);
    f.render_widget(col2, chunks[1]);
    f.render_widget(col3, chunks[2]);
}
