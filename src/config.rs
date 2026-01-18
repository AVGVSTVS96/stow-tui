use color_eyre::{eyre::eyre, Result};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    pub dotfiles_path: PathBuf,
    pub target_path: PathBuf,
    #[allow(dead_code)] // Phase 3
    pub sops_age_key_file: PathBuf,
    #[allow(dead_code)] // Phase 3
    pub restore_secrets_script: Option<PathBuf>,
}

#[derive(Debug, Deserialize, Default)]
struct ConfigFile {
    dotfiles_path: Option<String>,
    restore_secrets_script: Option<String>,
}

impl Config {
    pub fn load(cli_dotfiles: Option<PathBuf>) -> Result<Self> {
        let config_file = Self::load_config_file();

        let dotfiles_path = cli_dotfiles
            .or_else(|| std::env::var("DOTFILES").ok().map(PathBuf::from))
            .or_else(|| config_file.dotfiles_path.map(|s| expand_tilde(&s)))
            .or_else(|| dirs::home_dir().map(|h| h.join("dotfiles")))
            .ok_or_else(|| eyre!("Could not determine dotfiles path"))?;

        if !dotfiles_path.exists() {
            return Err(eyre!(
                "Dotfiles directory does not exist: {}",
                dotfiles_path.display()
            ));
        }

        let target_path = dirs::home_dir().ok_or_else(|| eyre!("Could not determine home directory"))?;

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
            .map(|s| expand_tilde(&s))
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
            target_path,
            sops_age_key_file,
            restore_secrets_script,
        })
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
