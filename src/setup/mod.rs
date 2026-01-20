pub mod discover;
pub mod path_input;

pub use discover::discover_dotfiles_repo;
pub use path_input::{PathInput, PathInputResult};

use color_eyre::{eyre::eyre, Result};
use std::fs;
use std::path::PathBuf;

/// Attempt to resolve the dotfiles path through auto-discovery.
/// Returns Some(path) if a valid dotfiles repo is found, None otherwise.
pub fn resolve_dotfiles_path() -> Result<Option<PathBuf>> {
    let result = discover_dotfiles_repo();

    if let Some(path) = result.dotfiles_path {
        // Verify it still looks valid
        if path.exists() && path.join(".git").exists() {
            return Ok(Some(path));
        }
    }

    Ok(None)
}

/// Save the dotfiles path to the config file.
/// Creates ~/.config/stow-tui/config.toml if it doesn't exist.
pub fn save_dotfiles_path(path: &std::path::Path) -> Result<()> {
    let config_dir = dirs::config_dir()
        .ok_or_else(|| eyre!("Could not determine config directory"))?
        .join("stow-tui");

    // Create config directory if it doesn't exist
    if !config_dir.exists() {
        fs::create_dir_all(&config_dir)?;
    }

    let config_path = config_dir.join("config.toml");

    // Convert path to string, using ~ for home directory
    let path_str = if let Some(home) = dirs::home_dir() {
        if path.starts_with(&home) {
            format!("~/{}", path.strip_prefix(&home).unwrap().display())
        } else {
            path.display().to_string()
        }
    } else {
        path.display().to_string()
    };

    // Read existing config or create new
    let mut config_content = if config_path.exists() {
        fs::read_to_string(&config_path)?
    } else {
        String::new()
    };

    // Simple TOML update - if dotfiles_path exists, replace it; otherwise add it
    if config_content.contains("dotfiles_path") {
        // Replace existing dotfiles_path line
        let lines: Vec<&str> = config_content.lines().collect();
        let new_lines: Vec<String> = lines
            .into_iter()
            .map(|line| {
                if line.trim().starts_with("dotfiles_path") {
                    format!("dotfiles_path = \"{}\"", path_str)
                } else {
                    line.to_string()
                }
            })
            .collect();
        config_content = new_lines.join("\n");
    } else {
        // Add dotfiles_path at the beginning
        if config_content.is_empty() {
            config_content = format!("dotfiles_path = \"{}\"", path_str);
        } else {
            config_content = format!("dotfiles_path = \"{}\"\n{}", path_str, config_content);
        }
    }

    // Ensure trailing newline
    if !config_content.ends_with('\n') {
        config_content.push('\n');
    }

    fs::write(&config_path, config_content)?;

    Ok(())
}
