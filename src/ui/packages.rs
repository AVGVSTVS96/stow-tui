use crate::app::{App, Focus};
use crate::stow::PackageStatus;
use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState},
    Frame,
};

pub fn render(app: &App, frame: &mut Frame, area: Rect) {
    let focused = matches!(app.focus, Focus::Packages);

    let items: Vec<ListItem> = app
        .packages
        .iter()
        .map(|pkg| {
            let (icon, color) = get_status_icon(&pkg.status);

            let line = Line::from(vec![
                Span::styled(format!("{} ", icon), Style::default().fg(color)),
                Span::raw(&pkg.name),
            ]);

            ListItem::new(line)
        })
        .collect();

    let border_style = if focused {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border_style)
        .title(" Packages ");

    let list = List::new(items)
        .block(block)
        .highlight_style(
            Style::default()
                .add_modifier(Modifier::BOLD)
                .bg(Color::DarkGray),
        )
        .highlight_symbol("> ");

    let mut state = ListState::default();
    state.select(Some(app.selected_package));

    frame.render_stateful_widget(list, area, &mut state);
}

fn get_status_icon(status: &PackageStatus) -> (&'static str, Color) {
    match status {
        PackageStatus::FullyStowed => ("✓", Color::Green),
        PackageStatus::PartiallyStowed => ("◐", Color::Yellow),
        PackageStatus::Unstowed => ("○", Color::DarkGray),
        PackageStatus::Conflicts => ("⚠", Color::Red),
    }
}
