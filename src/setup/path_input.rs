use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    layout::{Constraint, Flex, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph},
    Frame,
};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum PathInputResult {
    Confirmed(PathBuf),
    Cancelled,
}

pub struct PathInput {
    pub input: String,
    pub cursor: usize,
    pub completions: Vec<PathBuf>,
    pub selected_completion: usize,
    pub show_completions: bool,
}

impl PathInput {
    pub fn new() -> Self {
        let default_input = dirs::home_dir()
            .map(|h| format!("{}/", h.display()))
            .unwrap_or_else(|| "~/".to_string());

        let cursor = default_input.len();

        let mut input = Self {
            input: default_input,
            cursor,
            completions: Vec::new(),
            selected_completion: 0,
            show_completions: false,
        };

        input.update_completions();
        input
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Option<PathInputResult> {
        match key.code {
            KeyCode::Enter => {
                let path = self.resolve_path();
                if path.exists() && path.is_dir() {
                    return Some(PathInputResult::Confirmed(path));
                }
                // Path doesn't exist, show completions
                self.show_completions = true;
                None
            }
            KeyCode::Esc => Some(PathInputResult::Cancelled),
            KeyCode::Tab => {
                if key.modifiers.contains(KeyModifiers::SHIFT) {
                    self.prev_completion();
                } else if self.show_completions && !self.completions.is_empty() {
                    self.apply_completion();
                } else {
                    self.show_completions = true;
                    self.update_completions();
                }
                None
            }
            KeyCode::Up => {
                if self.show_completions {
                    self.prev_completion();
                }
                None
            }
            KeyCode::Down => {
                if self.show_completions {
                    self.next_completion();
                }
                None
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.input.clear();
                self.cursor = 0;
                self.update_completions();
                None
            }
            KeyCode::Char('w') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.delete_word_back();
                self.update_completions();
                None
            }
            KeyCode::Backspace => {
                if self.cursor > 0 {
                    self.input.remove(self.cursor - 1);
                    self.cursor -= 1;
                    self.update_completions();
                }
                None
            }
            KeyCode::Delete => {
                if self.cursor < self.input.len() {
                    self.input.remove(self.cursor);
                    self.update_completions();
                }
                None
            }
            KeyCode::Left => {
                if self.cursor > 0 {
                    self.cursor -= 1;
                }
                None
            }
            KeyCode::Right => {
                if self.cursor < self.input.len() {
                    self.cursor += 1;
                }
                None
            }
            KeyCode::Home => {
                self.cursor = 0;
                None
            }
            KeyCode::End => {
                self.cursor = self.input.len();
                None
            }
            KeyCode::Char(c) => {
                self.input.insert(self.cursor, c);
                self.cursor += 1;
                self.update_completions();
                None
            }
            _ => None,
        }
    }

    fn resolve_path(&self) -> PathBuf {
        let expanded = if self.input.starts_with("~/") {
            if let Some(home) = dirs::home_dir() {
                home.join(&self.input[2..])
            } else {
                PathBuf::from(&self.input)
            }
        } else {
            PathBuf::from(&self.input)
        };

        // Canonicalize if possible, otherwise return as-is
        fs::canonicalize(&expanded).unwrap_or(expanded)
    }

    fn update_completions(&mut self) {
        self.completions.clear();
        self.selected_completion = 0;

        let path = self.resolve_path();

        // Determine directory to scan and prefix to match
        let (dir, prefix) = if path.is_dir() {
            (path.clone(), String::new())
        } else if let Some(parent) = path.parent() {
            let file_name = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            (parent.to_path_buf(), file_name)
        } else {
            return;
        };

        let Ok(entries) = fs::read_dir(&dir) else {
            return;
        };

        for entry in entries.flatten() {
            let entry_path = entry.path();

            // Only show directories
            if !entry_path.is_dir() {
                continue;
            }

            let file_name = entry.file_name();
            let name = file_name.to_string_lossy();

            // Skip hidden directories unless user typed a dot
            if name.starts_with('.') && !prefix.starts_with('.') {
                continue;
            }

            // Match prefix (case-insensitive)
            if !prefix.is_empty() && !name.to_lowercase().starts_with(&prefix.to_lowercase()) {
                continue;
            }

            self.completions.push(entry_path);
        }

        // Sort completions alphabetically
        self.completions.sort();

        // Limit to reasonable number
        self.completions.truncate(10);
    }

    fn apply_completion(&mut self) {
        if let Some(completion) = self.completions.get(self.selected_completion) {
            // Convert back to display format
            let display = if let Some(home) = dirs::home_dir() {
                if completion.starts_with(&home) {
                    format!(
                        "~/{}",
                        completion.strip_prefix(&home).unwrap().display()
                    )
                } else {
                    completion.display().to_string()
                }
            } else {
                completion.display().to_string()
            };

            // Add trailing slash for directories
            self.input = if completion.is_dir() && !display.ends_with('/') {
                format!("{}/", display)
            } else {
                display
            };

            self.cursor = self.input.len();
            self.update_completions();
        }
    }

    fn next_completion(&mut self) {
        if !self.completions.is_empty() {
            self.selected_completion = (self.selected_completion + 1) % self.completions.len();
        }
    }

    fn prev_completion(&mut self) {
        if !self.completions.is_empty() {
            self.selected_completion = if self.selected_completion == 0 {
                self.completions.len() - 1
            } else {
                self.selected_completion - 1
            };
        }
    }

    fn delete_word_back(&mut self) {
        if self.cursor == 0 {
            return;
        }

        // Skip trailing whitespace/slashes
        let mut end = self.cursor;
        while end > 0 && matches!(self.input.chars().nth(end - 1), Some(' ' | '/')) {
            end -= 1;
        }

        // Delete until we hit whitespace/slash or beginning
        let mut start = end;
        while start > 0 && !matches!(self.input.chars().nth(start - 1), Some(' ' | '/')) {
            start -= 1;
        }

        if start < self.cursor {
            self.input.drain(start..self.cursor);
            self.cursor = start;
        }
    }

    pub fn render(&self, frame: &mut Frame, area: Rect) {
        // Clear the area
        frame.render_widget(Clear, area);

        // Create centered layout
        let [centered] = Layout::horizontal([Constraint::Percentage(70)])
            .flex(Flex::Center)
            .areas(area);
        let [centered] = Layout::vertical([Constraint::Length(14)])
            .flex(Flex::Center)
            .areas(centered);

        // Background block
        let outer_block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan))
            .title(Span::styled(
                " Setup - Dotfiles Path ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ));

        frame.render_widget(outer_block.clone(), centered);

        let inner = outer_block.inner(centered);

        // Split into sections
        let chunks = Layout::vertical([
            Constraint::Length(2), // Title/message
            Constraint::Length(1), // Spacing
            Constraint::Length(3), // Input field
            Constraint::Length(1), // Spacing
            Constraint::Min(4),    // Completions
            Constraint::Length(1), // Help text
        ])
        .split(inner);

        // Title message
        let message = Paragraph::new(Line::from(vec![
            Span::raw("Enter the path to your dotfiles directory:"),
        ]))
        .style(Style::default().fg(Color::White));
        frame.render_widget(message, chunks[0]);

        // Input field with cursor
        let input_block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Yellow))
            .title(" Path ");

        let input_inner = input_block.inner(chunks[2]);
        frame.render_widget(input_block, chunks[2]);

        // Render input text with cursor
        let before_cursor = &self.input[..self.cursor];
        let cursor_char = self.input.chars().nth(self.cursor).unwrap_or(' ');
        let after_cursor = if self.cursor < self.input.len() {
            &self.input[self.cursor + 1..]
        } else {
            ""
        };

        let input_line = Line::from(vec![
            Span::raw(before_cursor),
            Span::styled(
                cursor_char.to_string(),
                Style::default()
                    .bg(Color::White)
                    .fg(Color::Black),
            ),
            Span::raw(after_cursor),
        ]);

        frame.render_widget(Paragraph::new(input_line), input_inner);

        // Completions list
        if self.show_completions && !self.completions.is_empty() {
            let home = dirs::home_dir();
            let items: Vec<ListItem> = self
                .completions
                .iter()
                .enumerate()
                .map(|(i, path)| {
                    let display = if let Some(ref home) = home {
                        if path.starts_with(home) {
                            format!("~/{}", path.strip_prefix(home).unwrap().display())
                        } else {
                            path.display().to_string()
                        }
                    } else {
                        path.display().to_string()
                    };

                    let style = if i == self.selected_completion {
                        Style::default()
                            .bg(Color::DarkGray)
                            .fg(Color::White)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(Color::Gray)
                    };

                    ListItem::new(format!("  {}/", display)).style(style)
                })
                .collect();

            let list = List::new(items);
            frame.render_widget(list, chunks[4]);
        }

        // Help text
        let help = Line::from(vec![
            Span::styled("[Tab] ", Style::default().fg(Color::Cyan)),
            Span::styled("complete  ", Style::default().fg(Color::DarkGray)),
            Span::styled("[Enter] ", Style::default().fg(Color::Cyan)),
            Span::styled("confirm  ", Style::default().fg(Color::DarkGray)),
            Span::styled("[Esc] ", Style::default().fg(Color::Cyan)),
            Span::styled("cancel", Style::default().fg(Color::DarkGray)),
        ]);
        frame.render_widget(Paragraph::new(help), chunks[5]);
    }
}

impl Default for PathInput {
    fn default() -> Self {
        Self::new()
    }
}
