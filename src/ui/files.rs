use crate::app::{App, Focus};
use crate::stow::FileStatus;
use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
    Frame,
};

/// Render only the files panel
pub fn render_files_only(app: &App, frame: &mut Frame, area: Rect) {
    render_files_panel(app, frame, area);
}

/// Render only the status panel (for new layout with full-height status)
pub fn render_status_only(app: &App, frame: &mut Frame, area: Rect) {
    render_status_panel(app, frame, area);
}

fn render_files_panel(app: &App, frame: &mut Frame, area: Rect) {
    let focused = matches!(app.focus, Focus::Files);

    let items: Vec<ListItem> = if let Some(pkg) = app.packages.get(app.selected_package) {
        pkg.files
            .iter()
            .map(|file| {
                let (icon, color) = get_file_icon(file);

                let name = file
                    .relative_path
                    .to_string_lossy()
                    .to_string();

                let indent = if file.is_dir { "" } else { "  " };

                let line = Line::from(vec![
                    Span::raw(indent),
                    Span::styled(format!("{} ", icon), Style::default().fg(color)),
                    Span::raw(name),
                ]);

                ListItem::new(line)
            })
            .collect()
    } else {
        vec![]
    };

    let border_style = if focused {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let title = if let Some(pkg) = app.packages.get(app.selected_package) {
        format!(" {} ", pkg.name)
    } else {
        " Files ".to_string()
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border_style)
        .title(title);

    let list = List::new(items)
        .block(block)
        .highlight_style(
            Style::default()
                .add_modifier(Modifier::BOLD)
                .bg(Color::DarkGray),
        )
        .highlight_symbol("> ");

    let mut state = ListState::default();
    state.select(Some(app.selected_file));

    frame.render_stateful_widget(list, area, &mut state);
}

fn render_status_panel(app: &App, frame: &mut Frame, area: Rect) {
    let focused = matches!(app.focus, Focus::Status);

    let content = if let Some(pkg) = app.packages.get(app.selected_package) {
        let mut lines = Vec::new();

        // Collect files that need attention
        let conflicts: Vec<_> = pkg.files.iter()
            .filter(|f| f.status == FileStatus::Conflict)
            .collect();
        let not_linked: Vec<_> = pkg.files.iter()
            .filter(|f| f.status == FileStatus::NotLinked)
            .collect();
        let broken: Vec<_> = pkg.files.iter()
            .filter(|f| f.status == FileStatus::BrokenLink)
            .collect();
        let linked_count = pkg.files.iter()
            .filter(|f| f.status == FileStatus::Linked)
            .count();

        // Package summary header
        lines.push(Line::from(Span::styled(
            format!("─── {} ───", pkg.name),
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(""));

        // Summary counts - only show non-zero counts
        if linked_count > 0 {
            lines.push(Line::from(vec![
                Span::styled("✓ ", Style::default().fg(Color::Green)),
                Span::raw(format!("{} linked", linked_count)),
            ]));
        }
        if !not_linked.is_empty() {
            lines.push(Line::from(vec![
                Span::styled("○ ", Style::default().fg(Color::DarkGray)),
                Span::raw(format!("{} not linked", not_linked.len())),
            ]));
        }
        if !conflicts.is_empty() {
            lines.push(Line::from(vec![
                Span::styled("⚠ ", Style::default().fg(Color::Red)),
                Span::styled(format!("{} conflicts", conflicts.len()), Style::default().fg(Color::Red)),
            ]));
        }
        if !broken.is_empty() {
            lines.push(Line::from(vec![
                Span::styled("🔗 ", Style::default().fg(Color::Red)),
                Span::styled(format!("{} broken", broken.len()), Style::default().fg(Color::Red)),
            ]));
        }

        // List conflicts if any
        if !conflicts.is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "─── Conflicts ───",
                Style::default().fg(Color::Red),
            )));
            for file in conflicts.iter().take(5) {
                let name = file.relative_path.to_string_lossy();
                lines.push(Line::from(vec![
                    Span::styled("  ⚠ ", Style::default().fg(Color::Red)),
                    Span::raw(truncate_str(&name, area.width.saturating_sub(6) as usize)),
                ]));
            }
            if conflicts.len() > 5 {
                lines.push(Line::from(Span::styled(
                    format!("  ... and {} more", conflicts.len() - 5),
                    Style::default().fg(Color::DarkGray),
                )));
            }
        }

        // List not linked if any
        if !not_linked.is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "─── Not Linked ───",
                Style::default().fg(Color::DarkGray),
            )));
            for file in not_linked.iter().take(5) {
                let name = file.relative_path.to_string_lossy();
                lines.push(Line::from(vec![
                    Span::styled("  ○ ", Style::default().fg(Color::DarkGray)),
                    Span::raw(truncate_str(&name, area.width.saturating_sub(6) as usize)),
                ]));
            }
            if not_linked.len() > 5 {
                lines.push(Line::from(Span::styled(
                    format!("  ... and {} more", not_linked.len() - 5),
                    Style::default().fg(Color::DarkGray),
                )));
            }
        }

        // Show diff preview for selected conflict file
        if let Some(file) = pkg.files.get(app.selected_file) {
            if file.status == FileStatus::Conflict && !file.is_dir {
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    format!("─── Diff: {} ───", file.relative_path.to_string_lossy()),
                    Style::default().fg(Color::Yellow),
                )));

                if let Some(ref diff_lines) = app.diff_preview {
                    let header_lines = lines.len();
                    let footer_lines = 2;
                    let visible_diff_lines = area.height.saturating_sub(header_lines as u16 + footer_lines + 2) as usize;

                    let total_diff_lines = diff_lines.len();
                    let scroll_offset = app.diff_scroll.min(total_diff_lines.saturating_sub(1));

                    for diff_line in diff_lines.iter().skip(scroll_offset).take(visible_diff_lines) {
                        let color = get_diff_line_color(diff_line);
                        lines.push(Line::from(Span::styled(
                            truncate_str(diff_line, area.width.saturating_sub(3) as usize),
                            Style::default().fg(color),
                        )));
                    }

                    if total_diff_lines > visible_diff_lines {
                        let end_line = (scroll_offset + visible_diff_lines).min(total_diff_lines);
                        lines.push(Line::from(Span::styled(
                            format!("[{}/{}] PgUp/PgDn", end_line, total_diff_lines),
                            Style::default().fg(Color::DarkGray),
                        )));
                    }
                    lines.push(Line::from(Span::styled(
                        "[d] full diff",
                        Style::default().fg(Color::Yellow),
                    )));
                } else {
                    lines.push(Line::from(Span::styled(
                        "(no diff available)",
                        Style::default().fg(Color::DarkGray),
                    )));
                }
            }
        }

        lines
    } else {
        vec![Line::from("No package selected")]
    };

    let border_style = if focused {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border_style)
        .title(" Status ");

    let paragraph = Paragraph::new(content).block(block);

    frame.render_widget(paragraph, area);
}

fn truncate_str(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        s.to_string()
    } else {
        format!("{}…", &s[..max_len.saturating_sub(1)])
    }
}

fn get_file_icon(file: &crate::stow::PackageFile) -> (&'static str, Color) {
    if file.is_dir {
        return ("📁", Color::Blue);
    }

    if file.encrypted {
        return ("🔒", Color::Cyan);
    }

    match file.status {
        FileStatus::Linked => ("✓", Color::Green),
        FileStatus::NotLinked => ("○", Color::DarkGray),
        FileStatus::Conflict => ("⚠", Color::Red),
        FileStatus::BrokenLink => ("🔗", Color::Red),
    }
}

fn get_diff_line_color(line: &str) -> Color {
    match line.chars().next() {
        Some('+') => Color::Green,
        Some('-') => Color::Red,
        Some('@') if line.starts_with("@@") => Color::Cyan,
        _ => Color::DarkGray,
    }
}
