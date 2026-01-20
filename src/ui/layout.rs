use crate::app::{App, DialogState, Focus};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    Frame,
};

use super::{files, help, packages, secrets};

pub fn render(app: &mut App, frame: &mut Frame) {
    // Level 1: Vertical - Content area + Status bar
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(10),    // Main content
            Constraint::Length(1),  // Status bar
        ])
        .split(frame.area());

    // Level 2: Horizontal - Left side (Packages/Files/Encrypted) | Status (full height)
    let main_h = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(60), // Left: Packages + Files + Encrypted
            Constraint::Percentage(40), // Right: Status (full height)
        ])
        .split(outer[0]);

    // Level 3: Vertical - Top row (Packages/Files) | Encrypted Files
    let left_v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(6),     // Packages + Files
            Constraint::Length(6),  // Encrypted Files
        ])
        .split(main_h[0]);

    // Level 4: Horizontal - Packages | Files
    let top_h = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(40), // Packages
            Constraint::Percentage(60), // Files
        ])
        .split(left_v[0]);

    // Store layout areas for mouse support
    app.layout_areas.packages = Some(top_h[0]);
    app.layout_areas.files = Some(top_h[1]);
    app.layout_areas.status = Some(main_h[1]);
    app.layout_areas.encrypted = Some(left_v[1]);

    // Render panels
    packages::render(app, frame, top_h[0]);             // Packages
    files::render_files_only(app, frame, top_h[1]);    // Files (without status)
    files::render_status_only(app, frame, main_h[1]);  // Status (full height)
    secrets::render(app, frame, left_v[1]);            // Encrypted Files

    // Status bar
    render_status_bar(app, frame, outer[1]);

    // Help overlay (if showing)
    if app.show_help {
        help::render(frame);
    }

    // Preview modal (if showing)
    if app.preview_content.is_some() {
        render_preview_modal(app, frame);
    }

    // Render active dialog (on top of everything)
    match &app.dialog {
        DialogState::FilePicker(picker) => {
            picker.render(frame, frame.area());
        }
        DialogState::PackageSelector { selector, .. } => {
            selector.render(frame, frame.area());
        }
        DialogState::ConflictResolver(resolver) => {
            resolver.render(frame, frame.area());
        }
        DialogState::None => {}
    }
}

fn render_status_bar(app: &App, frame: &mut Frame, area: Rect) {
    use ratatui::style::{Color, Modifier, Style};
    use ratatui::text::{Line, Span};
    use ratatui::widgets::Paragraph;

    // Show confirmation prompt if pending
    if let Some(ref action) = app.pending_confirm {
        let line = Line::from(vec![
            Span::styled(
                " CONFIRM ",
                Style::default().fg(Color::Black).bg(Color::Yellow).add_modifier(Modifier::BOLD),
            ),
            Span::raw(" "),
            Span::styled(action.prompt(), Style::default().fg(Color::Yellow)),
        ]);
        frame.render_widget(Paragraph::new(line), area);
        return;
    }

    // Show message if present
    if let Some(ref msg) = app.message {
        let (bg, fg) = if msg.starts_with("Error") || msg.contains("failed") {
            (Color::Red, Color::White)
        } else {
            (Color::Green, Color::Black)
        };
        let line = Line::from(vec![
            Span::styled(format!(" {} ", msg), Style::default().fg(fg).bg(bg)),
        ]);
        frame.render_widget(Paragraph::new(line), area);
        return;
    }

    // Normal status bar
    let focus_indicator = match app.focus {
        Focus::Packages => "Packages",
        Focus::Files => "Files",
        Focus::Status => "Status",
        Focus::EncryptedFiles => "Encrypted",
        Focus::Profiles => "Profiles",
    };

    let keys = match app.focus {
        Focus::Packages => "[s]tow [u]nstow [r]estow [a]dopt [A]dd",
        Focus::Files => "[d]iff [c] resolve conflict",
        Focus::Status => "[j/k] scroll [d]iff [PgUp/PgDn]",
        Focus::EncryptedFiles => "[E]dit [V]iew [R]estore",
        Focus::Profiles => "[Enter] apply [p]review",
    };

    let line = Line::from(vec![
        Span::styled(
            format!(" {} ", focus_indicator),
            Style::default().fg(Color::Black).bg(Color::Cyan),
        ),
        Span::raw(" "),
        Span::styled(keys, Style::default().fg(Color::DarkGray)),
        Span::raw(" | "),
        Span::styled("[Tab] switch  [?] help  [q] quit", Style::default().fg(Color::DarkGray)),
    ]);

    frame.render_widget(Paragraph::new(line), area);
}

fn render_preview_modal(app: &App, frame: &mut Frame) {
    use ratatui::layout::{Constraint, Flex, Layout};
    use ratatui::style::{Color, Modifier, Style};
    use ratatui::text::{Line, Span};
    use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

    let Some(ref content) = app.preview_content else {
        return;
    };

    // Center the modal at 80% width, 80% height
    let [area] = Layout::horizontal([Constraint::Percentage(80)])
        .flex(Flex::Center)
        .areas(frame.area());
    let [area] = Layout::vertical([Constraint::Percentage(80)])
        .flex(Flex::Center)
        .areas(area);

    // Clear the area first
    frame.render_widget(Clear, area);

    // Build title with file name
    let file_name = app
        .preview_file_name
        .as_deref()
        .unwrap_or("encrypted file");
    let title = format!(" {} (decrypted, redacted) ", file_name);

    // Build content lines with scrolling
    let lines: Vec<Line> = content
        .lines()
        .skip(app.preview_scroll)
        .map(|line| Line::from(line.to_string()))
        .collect();

    // Footer with keybindings
    let footer = Line::from(vec![
        Span::styled(" [j/k] ", Style::default().fg(Color::Cyan)),
        Span::styled("scroll  ", Style::default().fg(Color::DarkGray)),
        Span::styled("[q/Esc] ", Style::default().fg(Color::Cyan)),
        Span::styled("close", Style::default().fg(Color::DarkGray)),
    ]);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan))
        .title(Span::styled(
            title,
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ))
        .title_bottom(footer);

    let paragraph = Paragraph::new(lines).block(block).wrap(Wrap { trim: false });

    frame.render_widget(paragraph, area);
}
