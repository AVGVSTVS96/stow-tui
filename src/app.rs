use crate::config::Config;
use crate::sops::{self, EncryptedFile, SopsConfig};
use crate::stow::{self, FileStatus, Package};
use crate::tui::Tui;
use crate::ui::{
    self, ConflictOption, ConflictResolver, ConflictResult, FilePicker, FilePickerResult,
    PackageSelector, PackageSelectorResult,
};
use crate::utils::diff;
use color_eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, MouseButton, MouseEventKind};
use std::fs;
use std::path::PathBuf;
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

/// Active dialog state
#[derive(Debug)]
pub enum DialogState {
    None,
    FilePicker(FilePicker),
    PackageSelector {
        selector: PackageSelector,
        pending_file: PathBuf, // File selected from file picker
    },
    ConflictResolver(ConflictResolver),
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
    pub preview_content: Option<String>,
    pub preview_scroll: usize,
    pub preview_file_name: Option<String>,
    pub dialog: DialogState,
    // Layout areas for mouse support
    pub layout_areas: LayoutAreas,
}

/// Stores the rendered areas of each panel for mouse click detection
#[derive(Debug, Default, Clone)]
pub struct LayoutAreas {
    pub packages: Option<ratatui::layout::Rect>,
    pub files: Option<ratatui::layout::Rect>,
    pub status: Option<ratatui::layout::Rect>,
    pub encrypted: Option<ratatui::layout::Rect>,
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
            preview_content: None,
            preview_scroll: 0,
            preview_file_name: None,
            dialog: DialogState::None,
            layout_areas: LayoutAreas::default(),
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

    /// Check if a dialog is currently active
    #[allow(dead_code)] // Future use
    pub fn has_active_dialog(&self) -> bool {
        !matches!(self.dialog, DialogState::None)
    }

    fn handle_events(&mut self) -> Result<()> {
        if event::poll(Duration::from_millis(100))? {
            let evt = event::read()?;

            // Handle mouse events
            if let Event::Mouse(mouse) = evt {
                self.handle_mouse_event(mouse);
                return Ok(());
            }

            // Handle key events
            if let Event::Key(key) = evt {
                if key.kind != KeyEventKind::Press {
                    return Ok(());
                }

                // Handle active dialogs first
                match &mut self.dialog {
                    DialogState::FilePicker(picker) => {
                        if let Some(result) = picker.handle_key(key) {
                            match result {
                                FilePickerResult::Selected(path) => {
                                    // File selected, now show package selector
                                    let pkg_names: Vec<String> =
                                        self.packages.iter().map(|p| p.name.clone()).collect();
                                    self.dialog = DialogState::PackageSelector {
                                        selector: PackageSelector::new(pkg_names),
                                        pending_file: path,
                                    };
                                }
                                FilePickerResult::Cancelled => {
                                    self.dialog = DialogState::None;
                                    self.message = Some("Cancelled".to_string());
                                }
                            }
                        }
                        return Ok(());
                    }
                    DialogState::PackageSelector {
                        selector,
                        pending_file,
                    } => {
                        if let Some(result) = selector.handle_key(key) {
                            match result {
                                PackageSelectorResult::Selected(pkg_name) => {
                                    let file = pending_file.clone();
                                    self.dialog = DialogState::None;
                                    self.add_file_to_package(&file, &pkg_name)?;
                                }
                                PackageSelectorResult::Cancelled => {
                                    self.dialog = DialogState::None;
                                    self.message = Some("Cancelled".to_string());
                                }
                            }
                        }
                        return Ok(());
                    }
                    DialogState::ConflictResolver(resolver) => {
                        if let Some(result) = resolver.handle_key(key) {
                            let file_path = resolver.file_path.clone();
                            match result {
                                ConflictResult::Action(ConflictOption::Adopt) => {
                                    self.dialog = DialogState::None;
                                    self.adopt_single_file(&file_path)?;
                                }
                                ConflictResult::Action(ConflictOption::Overwrite) => {
                                    self.dialog = DialogState::None;
                                    self.overwrite_conflict(&file_path)?;
                                }
                                ConflictResult::Action(ConflictOption::Diff) => {
                                    // Keep dialog open, just open diff
                                    return self.open_diff_for_file(&file_path);
                                }
                                ConflictResult::Action(ConflictOption::Skip)
                                | ConflictResult::Cancelled => {
                                    self.dialog = DialogState::None;
                                }
                            }
                        }
                        return Ok(());
                    }
                    DialogState::None => {}
                }

                // Handle confirmation dialogs
                if let Some(action) = self.pending_confirm.take() {
                    if key.code == KeyCode::Char('y') || key.code == KeyCode::Char('Y') {
                        self.execute_confirmed_action(action)?;
                    } else {
                        self.message = Some("Cancelled".to_string());
                    }
                    return Ok(());
                }

                // Handle preview modal
                if self.preview_content.is_some() {
                    match key.code {
                        KeyCode::Char('q') | KeyCode::Esc => {
                            self.preview_content = None;
                            self.preview_file_name = None;
                            self.preview_scroll = 0;
                        }
                        KeyCode::Char('j') | KeyCode::Down => self.scroll_preview_down(1),
                        KeyCode::Char('k') | KeyCode::Up => self.scroll_preview_up(1),
                        KeyCode::PageDown => self.scroll_preview_down(10),
                        KeyCode::PageUp => self.scroll_preview_up(10),
                        _ => {}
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
                    KeyCode::Char('A') if self.focus == Focus::Packages => self.open_add_file_dialog(),

                    // View diff for conflicts
                    KeyCode::Char('d')
                        if self.focus == Focus::Files || self.focus == Focus::Status =>
                    {
                        return self.open_diff_for_selected();
                    }

                    // Resolve conflict for selected file
                    KeyCode::Char('c') if self.focus == Focus::Files => {
                        self.open_conflict_resolver();
                    }

                    // Encrypted files panel keys
                    KeyCode::Char('E') if self.focus == Focus::EncryptedFiles => {
                        return self.edit_selected_encrypted();
                    }
                    KeyCode::Char('V') if self.focus == Focus::EncryptedFiles => {
                        self.view_decrypted_preview();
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

    fn handle_mouse_event(&mut self, mouse: crossterm::event::MouseEvent) {
        // Only handle left clicks
        if mouse.kind != MouseEventKind::Down(MouseButton::Left) {
            return;
        }

        let x = mouse.column;
        let y = mouse.row;

        // Check which panel was clicked and switch focus
        if let Some(area) = self.layout_areas.packages {
            if x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height {
                self.focus = Focus::Packages;
                // Calculate which item was clicked (accounting for borders)
                let inner_y = y.saturating_sub(area.y + 1);
                if (inner_y as usize) < self.packages.len() {
                    self.selected_package = inner_y as usize;
                    self.selected_file = 0;
                }
                return;
            }
        }

        if let Some(area) = self.layout_areas.files {
            if x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height {
                self.focus = Focus::Files;
                let inner_y = y.saturating_sub(area.y + 1);
                if let Some(pkg) = self.packages.get(self.selected_package) {
                    if (inner_y as usize) < pkg.files.len() {
                        self.selected_file = inner_y as usize;
                    }
                }
                return;
            }
        }

        if let Some(area) = self.layout_areas.status {
            if x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height {
                self.focus = Focus::Status;
                return;
            }
        }

        if let Some(area) = self.layout_areas.encrypted {
            if x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height {
                self.focus = Focus::EncryptedFiles;
                let inner_y = y.saturating_sub(area.y + 1);
                if (inner_y as usize) < self.encrypted_files.len() {
                    self.selected_encrypted = inner_y as usize;
                }
            }
        }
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

    fn scroll_preview_down(&mut self, amount: usize) {
        if let Some(ref content) = self.preview_content {
            let line_count = content.lines().count();
            let max_scroll = line_count.saturating_sub(5);
            self.preview_scroll = (self.preview_scroll + amount).min(max_scroll);
        }
    }

    fn scroll_preview_up(&mut self, amount: usize) {
        self.preview_scroll = self.preview_scroll.saturating_sub(amount);
    }

    fn view_decrypted_preview(&mut self) {
        let Some(file) = self.encrypted_files.get(self.selected_encrypted) else {
            return;
        };

        match sops::commands::decrypt_redacted(&file.absolute_path) {
            Ok(content) => {
                self.preview_content = Some(content);
                self.preview_file_name = Some(file.relative_path.display().to_string());
                self.preview_scroll = 0;
            }
            Err(e) => {
                self.message = Some(format!("Decrypt failed: {}", e));
            }
        }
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
                    return self.open_diff_for_file(&file.target.clone());
                }
            }
        }
        Ok(())
    }

    /// Open diff for a specific file
    fn open_diff_for_file(&mut self, target_path: &PathBuf) -> Result<()> {
        // Find the source file that corresponds to this target
        for pkg in &self.packages {
            for file in &pkg.files {
                if &file.target == target_path && file.status == FileStatus::Conflict && !file.is_dir
                {
                    // Restore terminal before running external command
                    crate::tui::restore()?;

                    // Run delta
                    let _ = diff::open_diff_in_terminal(&file.source, &file.target);

                    // Re-initialize terminal
                    self.should_quit = true;
                    self.message = Some("Diff viewed. Restart to continue.".to_string());
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// Open the file picker dialog for adding a new file
    fn open_add_file_dialog(&mut self) {
        self.dialog = DialogState::FilePicker(FilePicker::new_for_config());
    }

    /// Add a file to the specified package
    fn add_file_to_package(&mut self, file_path: &PathBuf, pkg_name: &str) -> Result<()> {
        // Find the package
        let Some(pkg) = self.packages.iter().find(|p| p.name == pkg_name) else {
            self.message = Some(format!("Package '{}' not found", pkg_name));
            return Ok(());
        };

        // Determine the relative path from target (home) to the file
        let relative_path = if file_path.starts_with(&self.config.target_path) {
            file_path
                .strip_prefix(&self.config.target_path)
                .unwrap()
                .to_path_buf()
        } else {
            // File is outside home, use just the filename
            PathBuf::from(file_path.file_name().unwrap_or_default())
        };

        // Destination in the package
        let dest_in_pkg = pkg.path.join(&relative_path);

        // Create parent directories if needed
        if let Some(parent) = dest_in_pkg.parent() {
            if !parent.exists() {
                fs::create_dir_all(parent)?;
            }
        }

        // Move the file to the package
        fs::rename(file_path, &dest_in_pkg)?;

        // Stow the package to create symlinks
        let result = stow::commands::run_stow(
            stow::commands::StowOperation::Restow,
            pkg_name,
            &self.config.dotfiles_path,
            &self.config.target_path,
        );

        match result {
            Ok(_) => {
                self.message = Some(format!(
                    "Added {} to {} and stowed",
                    relative_path.display(),
                    pkg_name
                ));
                let _ = self.refresh_packages();
            }
            Err(e) => {
                // Try to restore the file on failure
                let _ = fs::rename(&dest_in_pkg, file_path);
                self.message = Some(format!("Failed to stow: {}", e));
            }
        }

        Ok(())
    }

    /// Open the conflict resolver dialog for the selected file
    fn open_conflict_resolver(&mut self) {
        if let Some(pkg) = self.packages.get(self.selected_package) {
            if let Some(file) = pkg.files.get(self.selected_file) {
                if file.status == FileStatus::Conflict && !file.is_dir {
                    self.dialog = DialogState::ConflictResolver(ConflictResolver::new(
                        file.target.clone(),
                    ));
                } else {
                    self.message = Some("No conflict for this file".to_string());
                }
            }
        }
    }

    /// Adopt a single conflicting file (replace dotfiles version with target version)
    fn adopt_single_file(&mut self, target_path: &PathBuf) -> Result<()> {
        // Find which package this file belongs to
        for pkg in &self.packages {
            for file in &pkg.files {
                if &file.target == target_path && file.status == FileStatus::Conflict {
                    // Copy target file to source (overwriting the dotfiles version)
                    fs::copy(target_path, &file.source)?;

                    // Remove the target file
                    fs::remove_file(target_path)?;

                    // Restow to create the symlink
                    let result = stow::commands::run_stow(
                        stow::commands::StowOperation::Restow,
                        &pkg.name,
                        &self.config.dotfiles_path,
                        &self.config.target_path,
                    );

                    self.handle_stow_result(
                        result,
                        format!("Adopted {} into {}", target_path.display(), pkg.name),
                    );
                    return Ok(());
                }
            }
        }
        self.message = Some("Could not find file in any package".to_string());
        Ok(())
    }

    /// Overwrite a conflicting target file with the dotfiles version
    fn overwrite_conflict(&mut self, target_path: &PathBuf) -> Result<()> {
        // Find which package this file belongs to
        for pkg in &self.packages {
            for file in &pkg.files {
                if &file.target == target_path && file.status == FileStatus::Conflict {
                    // Remove the target file
                    fs::remove_file(target_path)?;

                    // Restow to create the symlink
                    let result = stow::commands::run_stow(
                        stow::commands::StowOperation::Restow,
                        &pkg.name,
                        &self.config.dotfiles_path,
                        &self.config.target_path,
                    );

                    self.handle_stow_result(
                        result,
                        format!("Overwrote {} with dotfiles version", target_path.display()),
                    );
                    return Ok(());
                }
            }
        }
        self.message = Some("Could not find file in any package".to_string());
        Ok(())
    }
}
