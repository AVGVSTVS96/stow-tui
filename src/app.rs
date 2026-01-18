use crate::config::Config;
use crate::sops::{self, EncryptedFile, SopsConfig};
use crate::stow::{self, FileStatus, Package};
use crate::tui::Tui;
use crate::ui;
use crate::utils::diff;
use color_eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Packages,
    Files,
    Status,
    EncryptedFiles,
    #[allow(dead_code)] // Phase 7
    Profiles,
}

/// Actions that require confirmation before executing
#[derive(Debug, Clone)]
pub enum ConfirmAction {
    Unstow(String),          // package name
    Restow(String),          // package name
    Adopt(String),           // package name
    RestoreSecrets,
}

impl ConfirmAction {
    pub fn prompt(&self) -> String {
        match self {
            ConfirmAction::Unstow(pkg) => format!("Unstow '{}'? [y/N]", pkg),
            ConfirmAction::Restow(pkg) => format!("Restow '{}'? [y/N]", pkg),
            ConfirmAction::Adopt(pkg) => format!("Adopt files for '{}'? This will overwrite dotfiles with target versions. [y/N]", pkg),
            ConfirmAction::RestoreSecrets => "Run restore-secrets script? [y/N]".to_string(),
        }
    }
}

pub struct App {
    pub config: Config,
    pub packages: Vec<Package>,
    pub encrypted_files: Vec<EncryptedFile>,
    pub sops_config: SopsConfig,
    pub selected_package: usize,
    pub selected_file: usize,
    pub selected_encrypted: usize,
    pub focus: Focus,
    pub show_help: bool,
    pub should_quit: bool,
    pub message: Option<String>,
    pub diff_preview: Option<Vec<String>>,
    pub diff_scroll: usize,
    pub pending_confirm: Option<ConfirmAction>,
    diff_cache_key: Option<(usize, usize)>, // (package_idx, file_idx) for cache invalidation
}

impl App {
    pub fn new(config: Config) -> Result<Self> {
        let sops_config = SopsConfig::load(&config.dotfiles_path)?;
        let mut packages = Package::discover_all(&config.dotfiles_path, &config.target_path)?;

        // Mark encrypted files in packages
        for pkg in &mut packages {
            for file in &mut pkg.files {
                file.encrypted = sops_config.is_encrypted(&file.source, &config.dotfiles_path);
            }
        }

        let encrypted_files = sops::detect::find_encrypted_files(&config.dotfiles_path, &sops_config)?;

        Ok(App {
            config,
            packages,
            encrypted_files,
            sops_config,
            selected_package: 0,
            selected_file: 0,
            selected_encrypted: 0,
            focus: Focus::Packages,
            show_help: false,
            should_quit: false,
            message: None,
            diff_preview: None,
            diff_scroll: 0,
            pending_confirm: None,
            diff_cache_key: None,
        })
    }

    pub fn run(&mut self, terminal: &mut Tui) -> Result<()> {
        while !self.should_quit {
            self.update_diff_preview();
            terminal.draw(|frame| ui::render(self, frame))?;
            self.handle_events()?;
        }
        Ok(())
    }

    fn handle_events(&mut self) -> Result<()> {
        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    return Ok(());
                }

                // Handle confirmation dialogs first
                if let Some(action) = self.pending_confirm.take() {
                    if key.code == KeyCode::Char('y') || key.code == KeyCode::Char('Y') {
                        self.execute_confirmed_action(action)?;
                    } else {
                        self.message = Some("Cancelled".to_string());
                    }
                    return Ok(());
                }

                // Clear any displayed message on next key press
                if self.message.is_some() {
                    self.message = None;
                    return Ok(());
                }

                // If help is showing, any key closes it
                if self.show_help {
                    self.show_help = false;
                    return Ok(());
                }

                match key.code {
                    // Global keys
                    KeyCode::Char('q') => self.should_quit = true,
                    KeyCode::Char('?') => self.show_help = true,
                    KeyCode::Tab => self.cycle_focus(),
                    KeyCode::Esc => self.focus = Focus::Packages,

                    // Diff scrolling - PageUp/PageDown always work
                    KeyCode::PageDown => self.scroll_diff_down(10),
                    KeyCode::PageUp => self.scroll_diff_up(10),

                    // Navigation - j/k scroll diff when Status focused
                    KeyCode::Char('j') | KeyCode::Down => {
                        if self.focus == Focus::Status {
                            self.scroll_diff_down(1);
                        } else {
                            self.move_down();
                        }
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        if self.focus == Focus::Status {
                            self.scroll_diff_up(1);
                        } else {
                            self.move_up();
                        }
                    }

                    // Left/Right arrow navigation between Packages and Files
                    KeyCode::Right => {
                        if self.focus == Focus::Packages {
                            self.focus = Focus::Files;
                        }
                    }
                    KeyCode::Left => {
                        if self.focus == Focus::Files {
                            self.focus = Focus::Packages;
                        }
                    }

                    // Panel-specific keys - Packages
                    KeyCode::Char('s') if self.focus == Focus::Packages => self.stow_selected(),
                    KeyCode::Char('u') if self.focus == Focus::Packages => self.request_unstow(),
                    KeyCode::Char('r') if self.focus == Focus::Packages => self.request_restow(),
                    KeyCode::Char('a') if self.focus == Focus::Packages => self.request_adopt(),

                    // View diff for conflicts
                    KeyCode::Char('d') if self.focus == Focus::Files || self.focus == Focus::Status => {
                        return self.open_diff_for_selected();
                    }

                    // Encrypted files panel keys
                    KeyCode::Char('E') if self.focus == Focus::EncryptedFiles => {
                        return self.edit_selected_encrypted();
                    }
                    KeyCode::Char('R') if self.focus == Focus::EncryptedFiles => {
                        self.request_restore_secrets();
                    }

                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn execute_confirmed_action(&mut self, action: ConfirmAction) -> Result<()> {
        match action {
            ConfirmAction::Unstow(pkg_name) => {
                self.execute_unstow(&pkg_name);
            }
            ConfirmAction::Restow(pkg_name) => {
                self.execute_restow(&pkg_name);
            }
            ConfirmAction::Adopt(pkg_name) => {
                self.execute_adopt(&pkg_name);
            }
            ConfirmAction::RestoreSecrets => {
                return self.execute_restore_secrets();
            }
        }
        Ok(())
    }

    fn cycle_focus(&mut self) {
        self.focus = match self.focus {
            Focus::Packages => Focus::Files,
            Focus::Files => Focus::Status,
            Focus::Status => Focus::EncryptedFiles,
            Focus::EncryptedFiles => Focus::Packages,
            Focus::Profiles => Focus::Packages,
        };
    }

    fn scroll_diff_down(&mut self, amount: usize) {
        if let Some(ref lines) = self.diff_preview {
            let max_scroll = lines.len().saturating_sub(5); // Keep at least 5 lines visible
            self.diff_scroll = (self.diff_scroll + amount).min(max_scroll);
        }
    }

    fn scroll_diff_up(&mut self, amount: usize) {
        self.diff_scroll = self.diff_scroll.saturating_sub(amount);
    }

    fn move_down(&mut self) {
        match self.focus {
            Focus::Packages => {
                if !self.packages.is_empty() {
                    self.selected_package = (self.selected_package + 1) % self.packages.len();
                    self.selected_file = 0;
                }
            }
            Focus::Files => {
                if let Some(pkg) = self.packages.get(self.selected_package) {
                    if !pkg.files.is_empty() {
                        self.selected_file = (self.selected_file + 1) % pkg.files.len();
                    }
                }
            }
            Focus::EncryptedFiles => {
                if !self.encrypted_files.is_empty() {
                    self.selected_encrypted = (self.selected_encrypted + 1) % self.encrypted_files.len();
                }
            }
            Focus::Status => {} // Handled by scroll_diff_down
            Focus::Profiles => {}
        }
    }

    fn move_up(&mut self) {
        match self.focus {
            Focus::Packages => {
                if !self.packages.is_empty() {
                    self.selected_package = if self.selected_package == 0 {
                        self.packages.len() - 1
                    } else {
                        self.selected_package - 1
                    };
                    self.selected_file = 0;
                }
            }
            Focus::Files => {
                if let Some(pkg) = self.packages.get(self.selected_package) {
                    if !pkg.files.is_empty() {
                        self.selected_file = if self.selected_file == 0 {
                            pkg.files.len() - 1
                        } else {
                            self.selected_file - 1
                        };
                    }
                }
            }
            Focus::EncryptedFiles => {
                if !self.encrypted_files.is_empty() {
                    self.selected_encrypted = if self.selected_encrypted == 0 {
                        self.encrypted_files.len() - 1
                    } else {
                        self.selected_encrypted - 1
                    };
                }
            }
            Focus::Status => {} // Handled by scroll_diff_up
            Focus::Profiles => {}
        }
    }

    // Stow doesn't need confirmation (non-destructive - creates symlinks)
    fn stow_selected(&mut self) {
        let Some(pkg) = self.packages.get(self.selected_package) else {
            return;
        };
        let result = stow::commands::run_stow(
            stow::commands::StowOperation::Stow,
            &pkg.name,
            &self.config.dotfiles_path,
            &self.config.target_path,
        );
        self.handle_stow_result(result, format!("Stowed {}", pkg.name));
    }

    // Request confirmation for destructive operations
    fn request_unstow(&mut self) {
        if let Some(pkg) = self.packages.get(self.selected_package) {
            self.pending_confirm = Some(ConfirmAction::Unstow(pkg.name.clone()));
        }
    }

    fn request_restow(&mut self) {
        if let Some(pkg) = self.packages.get(self.selected_package) {
            self.pending_confirm = Some(ConfirmAction::Restow(pkg.name.clone()));
        }
    }

    fn request_adopt(&mut self) {
        if let Some(pkg) = self.packages.get(self.selected_package) {
            self.pending_confirm = Some(ConfirmAction::Adopt(pkg.name.clone()));
        }
    }

    fn request_restore_secrets(&mut self) {
        if self.config.restore_secrets_script.is_some() {
            self.pending_confirm = Some(ConfirmAction::RestoreSecrets);
        } else {
            self.message = Some("No restore-secrets script configured".to_string());
        }
    }

    // Execute confirmed operations
    fn execute_unstow(&mut self, pkg_name: &str) {
        let result = stow::commands::run_stow(
            stow::commands::StowOperation::Unstow,
            pkg_name,
            &self.config.dotfiles_path,
            &self.config.target_path,
        );
        self.handle_stow_result(result, format!("Unstowed {}", pkg_name));
    }

    fn execute_restow(&mut self, pkg_name: &str) {
        let result = stow::commands::run_stow(
            stow::commands::StowOperation::Restow,
            pkg_name,
            &self.config.dotfiles_path,
            &self.config.target_path,
        );
        self.handle_stow_result(result, format!("Restowed {}", pkg_name));
    }

    fn execute_adopt(&mut self, pkg_name: &str) {
        let result = stow::commands::adopt(
            pkg_name,
            &self.config.dotfiles_path,
            &self.config.target_path,
        );
        self.handle_stow_result(result, format!("Adopted files for {}", pkg_name));
    }

    fn execute_restore_secrets(&mut self) -> Result<()> {
        let Some(script_path) = &self.config.restore_secrets_script else {
            self.message = Some("No restore-secrets script configured".to_string());
            return Ok(());
        };

        // Restore terminal before running script
        crate::tui::restore()?;

        let result = sops::commands::run_restore_secrets(script_path);

        match result {
            Ok(output) => {
                self.message = Some(format!("restore-secrets completed: {}", output.lines().next().unwrap_or("success")));
            }
            Err(e) => {
                self.message = Some(format!("restore-secrets failed: {}", e));
            }
        }

        // Need to quit and restart for terminal to work properly
        self.should_quit = true;
        Ok(())
    }

    fn edit_selected_encrypted(&mut self) -> Result<()> {
        let Some(file) = self.encrypted_files.get(self.selected_encrypted) else {
            return Ok(());
        };

        // Restore terminal before running sops
        crate::tui::restore()?;

        let result = sops::commands::edit_encrypted(&file.absolute_path);

        match result {
            Ok(()) => {
                self.message = Some(format!("Edited {}", file.relative_path.display()));
            }
            Err(e) => {
                self.message = Some(format!("sops edit failed: {}", e));
            }
        }

        // Need to quit and restart for terminal to work properly
        self.should_quit = true;
        Ok(())
    }

    fn handle_stow_result(&mut self, result: Result<String>, success_message: String) {
        match result {
            Ok(_) => {
                self.message = Some(success_message);
                let _ = self.refresh_packages();
            }
            Err(e) => {
                self.message = Some(format!("Error: {}", e));
            }
        }
    }

    fn refresh_packages(&mut self) -> Result<()> {
        self.packages = Package::discover_all(&self.config.dotfiles_path, &self.config.target_path)?;

        for pkg in &mut self.packages {
            for file in &mut pkg.files {
                file.encrypted = self.sops_config.is_encrypted(&file.source, &self.config.dotfiles_path);
            }
        }

        if self.selected_package >= self.packages.len() {
            self.selected_package = self.packages.len().saturating_sub(1);
        }

        if let Some(pkg) = self.packages.get(self.selected_package) {
            if self.selected_file >= pkg.files.len() {
                self.selected_file = pkg.files.len().saturating_sub(1);
            }
        }

        // Invalidate diff cache
        self.diff_cache_key = None;
        self.diff_preview = None;

        Ok(())
    }

    /// Update diff preview if the selected file is a conflict
    pub fn update_diff_preview(&mut self) {
        let cache_key = (self.selected_package, self.selected_file);

        // Check if cache is still valid
        if self.diff_cache_key == Some(cache_key) {
            return;
        }

        self.diff_cache_key = Some(cache_key);
        self.diff_preview = None;
        self.diff_scroll = 0; // Reset scroll when diff changes

        // Only compute diff for conflicts (not directories)
        if let Some(pkg) = self.packages.get(self.selected_package) {
            if let Some(file) = pkg.files.get(self.selected_file) {
                if file.status == FileStatus::Conflict && !file.is_dir {
                    // Load more lines for scrolling (500 should be enough for most diffs)
                    self.diff_preview = diff::get_diff_preview(&file.source, &file.target, 500);
                }
            }
        }
    }

    /// Open full diff in terminal using delta
    fn open_diff_for_selected(&mut self) -> Result<()> {
        if let Some(pkg) = self.packages.get(self.selected_package) {
            if let Some(file) = pkg.files.get(self.selected_file) {
                if file.status == FileStatus::Conflict && !file.is_dir {
                    // Restore terminal before running external command
                    crate::tui::restore()?;

                    // Run delta
                    let _ = diff::open_diff_in_terminal(&file.source, &file.target);

                    // Re-initialize terminal
                    // Note: The terminal will be re-initialized by the caller
                    self.should_quit = true; // Temporary: quit and let user restart
                    self.message = Some("Diff viewed. Restart to continue.".to_string());
                }
            }
        }
        Ok(())
    }
}
