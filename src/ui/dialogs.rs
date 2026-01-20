use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::{Constraint, Flex, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph},
    Frame,
};
use std::fs;
use std::path::{Path, PathBuf};

/// Result from file picker dialog
#[derive(Debug, Clone)]
pub enum FilePickerResult {
    Selected(PathBuf),
    Cancelled,
}

/// Result from package selector dialog
#[derive(Debug, Clone)]
pub enum PackageSelectorResult {
    Selected(String),
    Cancelled,
}

/// File picker dialog for selecting files from the filesystem
#[derive(Debug)]
pub struct FilePicker {
    pub current_dir: PathBuf,
    pub entries: Vec<DirEntry>,
    pub selected: usize,
    pub scroll_offset: usize,
    pub filter_dotfiles: bool,
}

#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_symlink: bool,
}

impl FilePicker {
    #[allow(dead_code)] // Available for custom start directories
    pub fn new(start_dir: Option<PathBuf>) -> Self {
        let current_dir = start_dir
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("/"));

        let mut picker = Self {
            current_dir,
            entries: Vec::new(),
            selected: 0,
            scroll_offset: 0,
            filter_dotfiles: false,
        };
        picker.refresh_entries();
        picker
    }

    pub fn new_for_config() -> Self {
        // Start in ~/.config if it exists, otherwise home
        let start = dirs::home_dir()
            .map(|h| {
                let config = h.join(".config");
                if config.exists() {
                    config
                } else {
                    h
                }
            })
            .unwrap_or_else(|| PathBuf::from("/"));

        let mut picker = Self {
            current_dir: start,
            entries: Vec::new(),
            selected: 0,
            scroll_offset: 0,
            filter_dotfiles: false,
        };
        picker.refresh_entries();
        picker
    }

    fn refresh_entries(&mut self) {
        self.entries.clear();
        self.selected = 0;
        self.scroll_offset = 0;

        // Add parent directory entry if not at root
        if let Some(parent) = self.current_dir.parent() {
            self.entries.push(DirEntry {
                name: "..".to_string(),
                path: parent.to_path_buf(),
                is_dir: true,
                is_symlink: false,
            });
        }

        let Ok(read_dir) = fs::read_dir(&self.current_dir) else {
            return;
        };

        let mut dirs: Vec<DirEntry> = Vec::new();
        let mut files: Vec<DirEntry> = Vec::new();

        for entry in read_dir.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();

            // Skip hidden files if filter is on (but always show .config)
            if self.filter_dotfiles && name.starts_with('.') && name != ".config" {
                continue;
            }

            let metadata = entry.metadata().ok();
            let is_dir = metadata.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let is_symlink = path.symlink_metadata().map(|m| m.is_symlink()).unwrap_or(false);

            let entry = DirEntry {
                name,
                path,
                is_dir,
                is_symlink,
            };

            if is_dir {
                dirs.push(entry);
            } else {
                files.push(entry);
            }
        }

        // Sort directories and files separately, then combine
        dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

        self.entries.extend(dirs);
        self.entries.extend(files);
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Option<FilePickerResult> {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => Some(FilePickerResult::Cancelled),
            KeyCode::Enter => {
                if let Some(entry) = self.entries.get(self.selected) {
                    if entry.is_dir {
                        self.current_dir = entry.path.clone();
                        self.refresh_entries();
                        None
                    } else {
                        Some(FilePickerResult::Selected(entry.path.clone()))
                    }
                } else {
                    None
                }
            }
            KeyCode::Char('j') | KeyCode::Down => {
                if !self.entries.is_empty() {
                    self.selected = (self.selected + 1) % self.entries.len();
                    self.adjust_scroll();
                }
                None
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if !self.entries.is_empty() {
                    self.selected = if self.selected == 0 {
                        self.entries.len() - 1
                    } else {
                        self.selected - 1
                    };
                    self.adjust_scroll();
                }
                None
            }
            KeyCode::Char('g') => {
                self.selected = 0;
                self.scroll_offset = 0;
                None
            }
            KeyCode::Char('G') => {
                if !self.entries.is_empty() {
                    self.selected = self.entries.len() - 1;
                    self.adjust_scroll();
                }
                None
            }
            KeyCode::Char('h') | KeyCode::Left | KeyCode::Backspace => {
                // Go to parent directory
                if let Some(parent) = self.current_dir.parent() {
                    self.current_dir = parent.to_path_buf();
                    self.refresh_entries();
                }
                None
            }
            KeyCode::Char('l') | KeyCode::Right => {
                // Enter directory
                if let Some(entry) = self.entries.get(self.selected) {
                    if entry.is_dir {
                        self.current_dir = entry.path.clone();
                        self.refresh_entries();
                    }
                }
                None
            }
            KeyCode::Char('.') => {
                self.filter_dotfiles = !self.filter_dotfiles;
                self.refresh_entries();
                None
            }
            KeyCode::Char('~') => {
                if let Some(home) = dirs::home_dir() {
                    self.current_dir = home;
                    self.refresh_entries();
                }
                None
            }
            KeyCode::PageDown => {
                if !self.entries.is_empty() {
                    self.selected = (self.selected + 10).min(self.entries.len() - 1);
                    self.adjust_scroll();
                }
                None
            }
            KeyCode::PageUp => {
                self.selected = self.selected.saturating_sub(10);
                self.adjust_scroll();
                None
            }
            _ => None,
        }
    }

    fn adjust_scroll(&mut self) {
        let visible_height = 15; // Approximate visible items
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + visible_height {
            self.scroll_offset = self.selected - visible_height + 1;
        }
    }

    pub fn render(&self, frame: &mut Frame, _area: Rect) {
        // Center the modal at 70% width, 70% height
        let [area] = Layout::horizontal([Constraint::Percentage(70)])
            .flex(Flex::Center)
            .areas(frame.area());
        let [area] = Layout::vertical([Constraint::Percentage(70)])
            .flex(Flex::Center)
            .areas(area);

        frame.render_widget(Clear, area);

        // Shorten path for display
        let display_path = shorten_path(&self.current_dir);
        let title = format!(" Select File - {} ", display_path);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan))
            .title(Span::styled(
                title,
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ));

        let inner = block.inner(area);
        frame.render_widget(block, area);

        // Split into list and help
        let chunks = Layout::vertical([Constraint::Min(3), Constraint::Length(2)]).split(inner);

        // File list
        let visible_height = chunks[0].height as usize;
        let items: Vec<ListItem> = self
            .entries
            .iter()
            .enumerate()
            .skip(self.scroll_offset)
            .take(visible_height)
            .map(|(i, entry)| {
                let icon = if entry.name == ".." {
                    "↩ "
                } else if entry.is_dir {
                    if entry.is_symlink {
                        "📁→"
                    } else {
                        "📁 "
                    }
                } else if entry.is_symlink {
                    "🔗 "
                } else {
                    "   "
                };

                let style = if i == self.selected {
                    Style::default()
                        .bg(Color::DarkGray)
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD)
                } else if entry.is_dir {
                    Style::default().fg(Color::Blue)
                } else if entry.is_symlink {
                    Style::default().fg(Color::Cyan)
                } else {
                    Style::default()
                };

                ListItem::new(format!("{}{}", icon, entry.name)).style(style)
            })
            .collect();

        let list = List::new(items);
        frame.render_widget(list, chunks[0]);

        // Help text
        let help = Line::from(vec![
            Span::styled("[Enter] ", Style::default().fg(Color::Cyan)),
            Span::styled("select  ", Style::default().fg(Color::DarkGray)),
            Span::styled("[h/l] ", Style::default().fg(Color::Cyan)),
            Span::styled("navigate  ", Style::default().fg(Color::DarkGray)),
            Span::styled("[.] ", Style::default().fg(Color::Cyan)),
            Span::styled("toggle hidden  ", Style::default().fg(Color::DarkGray)),
            Span::styled("[~] ", Style::default().fg(Color::Cyan)),
            Span::styled("home  ", Style::default().fg(Color::DarkGray)),
            Span::styled("[Esc] ", Style::default().fg(Color::Cyan)),
            Span::styled("cancel", Style::default().fg(Color::DarkGray)),
        ]);
        frame.render_widget(Paragraph::new(help), chunks[1]);
    }
}

/// Package selector dialog
#[derive(Debug)]
pub struct PackageSelector {
    pub packages: Vec<String>,
    pub selected: usize,
    pub scroll_offset: usize,
}

impl PackageSelector {
    pub fn new(packages: Vec<String>) -> Self {
        Self {
            packages,
            selected: 0,
            scroll_offset: 0,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Option<PackageSelectorResult> {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => Some(PackageSelectorResult::Cancelled),
            KeyCode::Enter => self
                .packages
                .get(self.selected)
                .map(|pkg| PackageSelectorResult::Selected(pkg.clone())),
            KeyCode::Char('j') | KeyCode::Down => {
                if !self.packages.is_empty() {
                    self.selected = (self.selected + 1) % self.packages.len();
                    self.adjust_scroll();
                }
                None
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if !self.packages.is_empty() {
                    self.selected = if self.selected == 0 {
                        self.packages.len() - 1
                    } else {
                        self.selected - 1
                    };
                    self.adjust_scroll();
                }
                None
            }
            KeyCode::Char('g') => {
                self.selected = 0;
                self.scroll_offset = 0;
                None
            }
            KeyCode::Char('G') => {
                if !self.packages.is_empty() {
                    self.selected = self.packages.len() - 1;
                    self.adjust_scroll();
                }
                None
            }
            _ => None,
        }
    }

    fn adjust_scroll(&mut self) {
        let visible_height = 10;
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + visible_height {
            self.scroll_offset = self.selected - visible_height + 1;
        }
    }

    pub fn render(&self, frame: &mut Frame, _area: Rect) {
        // Center the modal at 50% width, 50% height
        let [area] = Layout::horizontal([Constraint::Percentage(50)])
            .flex(Flex::Center)
            .areas(frame.area());
        let [area] = Layout::vertical([Constraint::Percentage(50)])
            .flex(Flex::Center)
            .areas(area);

        frame.render_widget(Clear, area);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Yellow))
            .title(Span::styled(
                " Select Package ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ));

        let inner = block.inner(area);
        frame.render_widget(block, area);

        // Split into list and help
        let chunks = Layout::vertical([Constraint::Min(3), Constraint::Length(2)]).split(inner);

        // Package list
        let visible_height = chunks[0].height as usize;
        let items: Vec<ListItem> = self
            .packages
            .iter()
            .enumerate()
            .skip(self.scroll_offset)
            .take(visible_height)
            .map(|(i, pkg)| {
                let style = if i == self.selected {
                    Style::default()
                        .bg(Color::DarkGray)
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };

                ListItem::new(format!("  {}", pkg)).style(style)
            })
            .collect();

        let list = List::new(items);
        frame.render_widget(list, chunks[0]);

        // Help text
        let help = Line::from(vec![
            Span::styled("[Enter] ", Style::default().fg(Color::Yellow)),
            Span::styled("select  ", Style::default().fg(Color::DarkGray)),
            Span::styled("[j/k] ", Style::default().fg(Color::Yellow)),
            Span::styled("navigate  ", Style::default().fg(Color::DarkGray)),
            Span::styled("[Esc] ", Style::default().fg(Color::Yellow)),
            Span::styled("cancel", Style::default().fg(Color::DarkGray)),
        ]);
        frame.render_widget(Paragraph::new(help), chunks[1]);
    }
}

/// Conflict resolution dialog
#[derive(Debug)]
pub struct ConflictResolver {
    pub file_path: PathBuf,
    pub options: Vec<ConflictOption>,
    pub selected: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictOption {
    Adopt,     // Replace dotfiles version with target version
    Overwrite, // Replace target with dotfiles version (restow)
    Diff,      // View diff
    Skip,      // Do nothing
}

impl ConflictOption {
    fn label(&self) -> &'static str {
        match self {
            ConflictOption::Adopt => "Adopt (keep target version, update dotfiles)",
            ConflictOption::Overwrite => "Overwrite (replace target with dotfiles version)",
            ConflictOption::Diff => "View diff",
            ConflictOption::Skip => "Skip (do nothing)",
        }
    }

    #[allow(dead_code)] // Future: use for compact display
    fn short_label(&self) -> &'static str {
        match self {
            ConflictOption::Adopt => "[a] Adopt",
            ConflictOption::Overwrite => "[o] Overwrite",
            ConflictOption::Diff => "[d] View diff",
            ConflictOption::Skip => "[Esc] Skip",
        }
    }
}

#[derive(Debug, Clone)]
pub enum ConflictResult {
    Action(ConflictOption),
    Cancelled,
}

impl ConflictResolver {
    pub fn new(file_path: PathBuf) -> Self {
        Self {
            file_path,
            options: vec![
                ConflictOption::Adopt,
                ConflictOption::Overwrite,
                ConflictOption::Diff,
                ConflictOption::Skip,
            ],
            selected: 0,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Option<ConflictResult> {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => Some(ConflictResult::Cancelled),
            KeyCode::Enter => Some(ConflictResult::Action(self.options[self.selected])),
            KeyCode::Char('a') => Some(ConflictResult::Action(ConflictOption::Adopt)),
            KeyCode::Char('o') => Some(ConflictResult::Action(ConflictOption::Overwrite)),
            KeyCode::Char('d') => Some(ConflictResult::Action(ConflictOption::Diff)),
            KeyCode::Char('j') | KeyCode::Down => {
                self.selected = (self.selected + 1) % self.options.len();
                None
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.selected = if self.selected == 0 {
                    self.options.len() - 1
                } else {
                    self.selected - 1
                };
                None
            }
            _ => None,
        }
    }

    pub fn render(&self, frame: &mut Frame, _area: Rect) {
        // Center the modal
        let [area] = Layout::horizontal([Constraint::Percentage(60)])
            .flex(Flex::Center)
            .areas(frame.area());
        let [area] = Layout::vertical([Constraint::Length(12)])
            .flex(Flex::Center)
            .areas(area);

        frame.render_widget(Clear, area);

        let display_path = shorten_path(&self.file_path);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Yellow))
            .title(Span::styled(
                " Resolve Conflict ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ));

        let inner = block.inner(area);
        frame.render_widget(block, area);

        let chunks =
            Layout::vertical([Constraint::Length(2), Constraint::Min(3), Constraint::Length(2)])
                .split(inner);

        // File path
        let path_line = Line::from(vec![
            Span::styled("File: ", Style::default().fg(Color::DarkGray)),
            Span::styled(display_path, Style::default().fg(Color::White)),
        ]);
        frame.render_widget(Paragraph::new(path_line), chunks[0]);

        // Options
        let items: Vec<ListItem> = self
            .options
            .iter()
            .enumerate()
            .map(|(i, opt)| {
                let style = if i == self.selected {
                    Style::default()
                        .bg(Color::DarkGray)
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                ListItem::new(format!("  {}", opt.label())).style(style)
            })
            .collect();

        let list = List::new(items);
        frame.render_widget(list, chunks[1]);

        // Help
        let help = Line::from(vec![
            Span::styled("[a] ", Style::default().fg(Color::Yellow)),
            Span::styled("adopt  ", Style::default().fg(Color::DarkGray)),
            Span::styled("[o] ", Style::default().fg(Color::Yellow)),
            Span::styled("overwrite  ", Style::default().fg(Color::DarkGray)),
            Span::styled("[d] ", Style::default().fg(Color::Yellow)),
            Span::styled("diff  ", Style::default().fg(Color::DarkGray)),
            Span::styled("[Esc] ", Style::default().fg(Color::Yellow)),
            Span::styled("skip", Style::default().fg(Color::DarkGray)),
        ]);
        frame.render_widget(Paragraph::new(help), chunks[2]);
    }
}

/// Helper to shorten paths for display
fn shorten_path(path: &Path) -> String {
    if let Some(home) = dirs::home_dir() {
        if path.starts_with(&home) {
            return format!("~/{}", path.strip_prefix(&home).unwrap().display());
        }
    }
    path.display().to_string()
}
