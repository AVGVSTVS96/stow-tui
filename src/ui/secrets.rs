use crate::app::{App, Focus};
use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState},
    Frame,
};

pub fn render(app: &App, frame: &mut Frame, area: Rect) {
    let focused = matches!(app.focus, Focus::EncryptedFiles);

    let items: Vec<ListItem> = app
        .encrypted_files
        .iter()
        .map(|file| {
            let line = Line::from(vec![
                Span::styled("🔒 ", Style::default().fg(Color::Cyan)),
                Span::raw(file.relative_path.to_string_lossy().to_string()),
            ]);
            ListItem::new(line)
        })
        .collect();

    let border_style = if focused {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let title = format!(" Encrypted Files ({}) ", app.encrypted_files.len());

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border_style)
        .title(title);

    let list = if items.is_empty() {
        List::new(vec![ListItem::new(Line::from(Span::styled(
            "No encrypted files found (check .sops.yaml)",
            Style::default().fg(Color::DarkGray),
        )))])
        .block(block)
    } else {
        List::new(items)
            .block(block)
            .highlight_style(
                Style::default()
                    .add_modifier(Modifier::BOLD)
                    .bg(Color::DarkGray),
            )
            .highlight_symbol("> ")
    };

    let mut state = ListState::default();
    state.select(Some(app.selected_encrypted));

    frame.render_stateful_widget(list, area, &mut state);
}
