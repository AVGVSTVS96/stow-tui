use super::config::SopsConfig;
use color_eyre::Result;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct EncryptedFile {
    pub relative_path: PathBuf,
    #[allow(dead_code)] // Phase 3
    pub absolute_path: PathBuf,
}

pub fn find_encrypted_files(dotfiles_path: &Path, config: &SopsConfig) -> Result<Vec<EncryptedFile>> {
    let mut files = Vec::new();

    for entry in WalkDir::new(dotfiles_path).min_depth(1) {
        let entry = entry?;
        let path = entry.path();

        if !path.is_file() {
            continue;
        }

        if config.is_encrypted(path, dotfiles_path) {
            let relative_path = path.strip_prefix(dotfiles_path)?.to_path_buf();
            files.push(EncryptedFile {
                relative_path,
                absolute_path: path.to_path_buf(),
            });
        }
    }

    files.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(files)
}
