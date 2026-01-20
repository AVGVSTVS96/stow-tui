use color_eyre::{eyre::eyre, Result};
use serde::Deserialize;
use std::path::PathBuf;

/// Result of loading configuration
#[derive(Debug)]
pub enum ConfigLoadResult {
    /// Configuration loaded successfully
    Ok(Config),
    /// No dotfiles path found - need to run setup
    NeedsSetup(PathBuf), // target_path (home directory) for setup UI
}

#[derive(Debug, Clone)]
pub struct Config {
    pub dotfiles_path: PathBuf,
    pub target_path: PathBuf,
    #[allow(dead_code)] // Future: verify age key exists
    pub sops_age_key_file: PathBuf,
    pub restore_secrets_script: Option<PathBuf>,
}

#[derive(Debug, Deserialize, Default)]
struct ConfigFile {
    dotfiles_path: Option<String>,
    restore_secrets_script: Option<String>,
}

impl Config {
    /// Load configuration with the following priority:
    /// 1. CLI argument
    /// 2. $DOTFILES environment variable
    /// 3. Config file (~/.config/stow-tui/config.toml)
    /// 4. Auto-discovery (follow symlinks to find git repo)
    /// 5. Default ~/dotfiles
    /// 6. Return NeedsSetup for interactive prompt
    pub fn load(cli_dotfiles: Option<PathBuf>) -> Result<ConfigLoadResult> {
        let config_file = Self::load_config_file();
        let target_path =
            dirs::home_dir().ok_or_else(|| eyre!("Could not determine home directory"))?;

        // Priority 1: CLI argument
        if let Some(path) = cli_dotfiles {
            if path.exists() {
                return Ok(ConfigLoadResult::Ok(Self::build(path, &target_path, &config_file)?));
            }
            return Err(eyre!(
                "Dotfiles directory does not exist: {}",
                path.display()
            ));
        }

        // Priority 2: $DOTFILES environment variable
        if let Ok(env_path) = std::env::var("DOTFILES") {
            let path = PathBuf::from(&env_path);
            if path.exists() {
                return Ok(ConfigLoadResult::Ok(Self::build(path, &target_path, &config_file)?));
            }
        }

        // Priority 3: Config file
        if let Some(ref config_path) = config_file.dotfiles_path {
            let path = expand_tilde(config_path);
            if path.exists() {
                return Ok(ConfigLoadResult::Ok(Self::build(path, &target_path, &config_file)?));
            }
        }

        // Priority 4: Auto-discovery
        if let Ok(Some(discovered)) = crate::setup::resolve_dotfiles_path() {
            return Ok(ConfigLoadResult::Ok(Self::build(discovered, &target_path, &config_file)?));
        }

        // Priority 5: Default ~/dotfiles
        let default_path = target_path.join("dotfiles");
        if default_path.exists() {
            return Ok(ConfigLoadResult::Ok(Self::build(default_path, &target_path, &config_file)?));
        }

        // Nothing found - need setup
        Ok(ConfigLoadResult::NeedsSetup(target_path))
    }

    /// Build a Config from a known dotfiles path
    fn build(dotfiles_path: PathBuf, target_path: &std::path::Path, config_file: &ConfigFile) -> Result<Self> {
        let sops_age_key_file = std::env::var("SOPS_AGE_KEY_FILE")
            .ok()
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dirs::config_dir()
                    .unwrap_or_else(|| target_path.join(".config"))
                    .join("sops/age/key.txt")
            });

        let restore_secrets_script = config_file
            .restore_secrets_script
            .as_ref()
            .map(|s| expand_tilde(s))
            .or_else(|| {
                let default = target_path.join(".local/bin/restore-secrets");
                if default.exists() {
                    Some(default)
                } else {
                    None
                }
            });

        Ok(Config {
            dotfiles_path,
            target_path: target_path.to_path_buf(),
            sops_age_key_file,
            restore_secrets_script,
        })
    }

    /// Create a Config from a dotfiles path (used after setup)
    pub fn from_dotfiles_path(dotfiles_path: PathBuf) -> Result<Self> {
        let config_file = Self::load_config_file();
        let target_path =
            dirs::home_dir().ok_or_else(|| eyre!("Could not determine home directory"))?;
        Self::build(dotfiles_path, &target_path, &config_file)
    }

    fn load_config_file() -> ConfigFile {
        let config_path = dirs::config_dir()
            .map(|d| d.join("stow-tui/config.toml"))
            .filter(|p| p.exists());

        if let Some(path) = config_path {
            if let Ok(contents) = std::fs::read_to_string(&path) {
                if let Ok(config) = toml::from_str(&contents) {
                    return config;
                }
            }
        }

        ConfigFile::default()
    }
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(stripped) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(stripped);
        }
    }
    PathBuf::from(path)
}
