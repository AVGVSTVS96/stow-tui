use ratatui::{
    layout::{Alignment, Constraint, Flex, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
    Frame,
};

pub fn render(frame: &mut Frame) {
    let area = centered_rect(60, 70, frame.area());

    // Clear the area first
    frame.render_widget(Clear, area);

    let help_text = vec![
        Line::from(Span::styled(
            "stow-tui Help",
            Style::default()
                .add_modifier(Modifier::BOLD)
                .fg(Color::Cyan),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "Navigation",
            Style::default().add_modifier(Modifier::BOLD),
        )),
        Line::from("  j/↓     Move down"),
        Line::from("  k/↑     Move up"),
        Line::from("  Tab     Switch panel"),
        Line::from("  Enter   Select/Expand"),
        Line::from("  Esc     Cancel/Back"),
        Line::from(""),
        Line::from(Span::styled(
            "Packages Panel",
            Style::default().add_modifier(Modifier::BOLD),
        )),
        Line::from("  s       Stow package"),
        Line::from("  u       Unstow package"),
        Line::from("  r       Restow package"),
        Line::from("  a       Adopt (move conflicts into package)"),
        Line::from("  A       Add file to package"),
        Line::from(""),
        Line::from(Span::styled(
            "Files Panel",
            Style::default().add_modifier(Modifier::BOLD),
        )),
        Line::from("  e       Edit file"),
        Line::from("  E       Edit with sops (encrypted)"),
        Line::from("  v       View file"),
        Line::from("  y       Yank (copy) path"),
        Line::from(""),
        Line::from(Span::styled(
            "Encrypted Files Panel",
            Style::default().add_modifier(Modifier::BOLD),
        )),
        Line::from("  E       Edit with sops"),
        Line::from("  R       Run restore-secrets"),
        Line::from(""),
        Line::from(Span::styled(
            "Global",
            Style::default().add_modifier(Modifier::BOLD),
        )),
        Line::from("  P       Open profiles"),
        Line::from("  ?       Toggle help"),
        Line::from("  q       Quit"),
        Line::from(""),
        Line::from(Span::styled(
            "Press any key to close",
            Style::default().fg(Color::DarkGray),
        )),
    ];

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan))
        .title(" Help ");

    let paragraph = Paragraph::new(help_text)
        .block(block)
        .alignment(Alignment::Left);

    frame.render_widget(paragraph, area);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let [area] = Layout::horizontal([Constraint::Percentage(percent_x)])
        .flex(Flex::Center)
        .areas(r);
    let [area] = Layout::vertical([Constraint::Percentage(percent_y)])
        .flex(Flex::Center)
        .areas(area);
    area
}
