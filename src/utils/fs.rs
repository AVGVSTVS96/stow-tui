#![allow(dead_code)] // Utility functions for future use

use std::path::Path;

pub fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.starts_with('.'))
        .unwrap_or(false)
}

pub fn relative_to(path: &Path, base: &Path) -> Option<std::path::PathBuf> {
    path.strip_prefix(base).ok().map(|p| p.to_path_buf())
}
