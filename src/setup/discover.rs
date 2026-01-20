use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct DiscoveryResult {
    pub dotfiles_path: Option<PathBuf>,
    #[allow(dead_code)] // Future: display confidence to user
    pub confidence: usize,
}

/// Attempt to auto-discover a dotfiles repository by following symlinks
/// in ~/.config and ~/ to find a common git repository.
pub fn discover_dotfiles_repo() -> DiscoveryResult {
    let Some(home) = dirs::home_dir() else {
        return DiscoveryResult {
            dotfiles_path: None,
            confidence: 0,
        };
    };

    let mut repo_counts: HashMap<PathBuf, usize> = HashMap::new();

    // Scan ~/.config/* for symlinks
    let config_dir = home.join(".config");
    if config_dir.exists() {
        scan_directory_for_symlinks(&config_dir, &mut repo_counts);
    }

    // Scan ~/.* for dotfile symlinks (hidden files/dirs in home)
    scan_home_dotfiles(&home, &mut repo_counts);

    // Find the repository with the highest count that meets our criteria
    let mut best_match: Option<(PathBuf, usize)> = None;

    for (repo_path, count) in repo_counts {
        // Require at least 2 symlinks pointing to this repo
        if count < 2 {
            continue;
        }

        // Verify it's a valid dotfiles repo
        if !is_valid_dotfiles_repo(&repo_path) {
            continue;
        }

        match &best_match {
            Some((_, best_count)) if count > *best_count => {
                best_match = Some((repo_path, count));
            }
            None => {
                best_match = Some((repo_path, count));
            }
            _ => {}
        }
    }

    match best_match {
        Some((path, count)) => DiscoveryResult {
            dotfiles_path: Some(path),
            confidence: count,
        },
        None => DiscoveryResult {
            dotfiles_path: None,
            confidence: 0,
        },
    }
}

/// Scan a directory for symlinks and track their parent git repositories
fn scan_directory_for_symlinks(dir: &PathBuf, repo_counts: &mut HashMap<PathBuf, usize>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();

        // Check if it's a symlink
        if !path.symlink_metadata().map(|m| m.is_symlink()).unwrap_or(false) {
            continue;
        }

        // Follow the symlink to its real path
        let Ok(real_path) = fs::canonicalize(&path) else {
            continue;
        };

        // Find the git repository this path belongs to
        if let Some(repo_root) = find_git_repo_root(&real_path) {
            *repo_counts.entry(repo_root).or_insert(0) += 1;
        }
    }
}

/// Scan home directory for dotfile symlinks (files/dirs starting with .)
fn scan_home_dotfiles(home: &PathBuf, repo_counts: &mut HashMap<PathBuf, usize>) {
    let Ok(entries) = fs::read_dir(home) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();

        // Only look at hidden files/directories (but not .config, we handle that separately)
        if !name.starts_with('.') || name == ".config" || name == "." || name == ".." {
            continue;
        }

        // Skip common non-dotfiles hidden directories
        if matches!(
            name.as_ref(),
            ".cache" | ".local" | ".Trash" | ".npm" | ".cargo" | ".rustup"
        ) {
            continue;
        }

        // Check if it's a symlink
        if !path.symlink_metadata().map(|m| m.is_symlink()).unwrap_or(false) {
            continue;
        }

        // Follow the symlink to its real path
        let Ok(real_path) = fs::canonicalize(&path) else {
            continue;
        };

        // Find the git repository this path belongs to
        if let Some(repo_root) = find_git_repo_root(&real_path) {
            *repo_counts.entry(repo_root).or_insert(0) += 1;
        }
    }
}

/// Walk up from a path to find the root of its git repository
fn find_git_repo_root(path: &std::path::Path) -> Option<PathBuf> {
    let mut current = if path.is_file() {
        path.parent()?.to_path_buf()
    } else {
        path.to_path_buf()
    };

    loop {
        let git_dir = current.join(".git");
        if git_dir.exists() {
            return Some(current);
        }

        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => return None,
        }
    }
}

/// Check if a directory looks like a valid dotfiles repository
fn is_valid_dotfiles_repo(path: &PathBuf) -> bool {
    // Must have .git directory
    if !path.join(".git").exists() {
        return false;
    }

    // Count subdirectories that look like stow packages
    // (non-hidden, non-empty directories)
    let mut package_count = 0;

    let Ok(entries) = fs::read_dir(path) else {
        return false;
    };

    for entry in entries.flatten() {
        let entry_path = entry.path();
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();

        // Skip hidden files/directories
        if name.starts_with('.') {
            continue;
        }

        // Must be a directory
        if !entry_path.is_dir() {
            continue;
        }

        // Must not be empty
        if fs::read_dir(&entry_path)
            .map(|mut d| d.next().is_some())
            .unwrap_or(false)
        {
            package_count += 1;
        }
    }

    // Require at least 2 potential stow packages
    package_count >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_git_repo_root_none() {
        let path = PathBuf::from("/tmp/nonexistent");
        assert!(find_git_repo_root(&path).is_none());
    }
}
