use color_eyre::Result;
use regex::Regex;
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
struct SopsYaml {
    creation_rules: Option<Vec<CreationRule>>,
}

#[derive(Debug, Deserialize)]
struct CreationRule {
    path_regex: Option<String>,
    #[allow(dead_code)]
    age: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SopsConfig {
    pub patterns: Vec<Regex>,
    #[allow(dead_code)] // Phase 3
    pub config_path: Option<PathBuf>,
}

impl SopsConfig {
    pub fn load(dotfiles_path: &Path) -> Result<Self> {
        // Look for .sops.yaml in common locations
        let possible_paths = [
            dotfiles_path.join(".sops.yaml"),
            dotfiles_path.join("sops/.sops.yaml"),
        ];

        for path in &possible_paths {
            if path.exists() {
                if let Ok(config) = Self::parse(path) {
                    return Ok(config);
                }
            }
        }

        // Also check home directory (stowed location)
        if let Some(home) = dirs::home_dir() {
            let home_sops = home.join(".sops.yaml");
            if home_sops.exists() {
                if let Ok(config) = Self::parse(&home_sops) {
                    return Ok(config);
                }
            }
        }

        Ok(SopsConfig {
            patterns: Vec::new(),
            config_path: None,
        })
    }

    fn parse(path: &Path) -> Result<Self> {
        let contents = std::fs::read_to_string(path)?;
        let yaml: SopsYaml = serde_yaml_ng::from_str(&contents)?;

        let mut patterns = Vec::new();

        if let Some(rules) = yaml.creation_rules {
            for rule in rules {
                if let Some(regex_str) = rule.path_regex {
                    if let Ok(regex) = Regex::new(&regex_str) {
                        patterns.push(regex);
                    }
                }
            }
        }

        Ok(SopsConfig {
            patterns,
            config_path: Some(path.to_path_buf()),
        })
    }

    pub fn is_encrypted(&self, path: &Path, dotfiles_path: &Path) -> bool {
        let relative = path
            .strip_prefix(dotfiles_path)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| path.to_string_lossy().to_string());

        self.patterns.iter().any(|p| p.is_match(&relative))
    }
}
