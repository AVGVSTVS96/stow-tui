use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatus {
    Linked,
    NotLinked,
    Conflict,
    BrokenLink,
}

pub fn check_status(source: &Path, target: &Path) -> FileStatus {
    // If target doesn't exist at all (check symlink_metadata to detect broken symlinks)
    if !target.exists() && target.symlink_metadata().is_err() {
        return FileStatus::NotLinked;
    }

    // Check if target is a broken symlink
    if target.symlink_metadata().is_ok() && !target.exists() {
        return FileStatus::BrokenLink;
    }

    // Both source and target exist - compare canonical paths
    // This handles both direct symlinks AND stow's "folder folding" where
    // a parent directory is symlinked
    let canonical_source = source.canonicalize().ok();
    let canonical_target = target.canonicalize().ok();

    match (canonical_source, canonical_target) {
        (Some(src), Some(tgt)) if src == tgt => FileStatus::Linked,
        (Some(_), Some(_)) => {
            // Both exist but different paths
            // For directories, this is OK - stow merges into existing directories
            // Only files are true conflicts
            if source.is_dir() && target.is_dir() {
                FileStatus::Linked // Directory exists, stow will merge into it
            } else {
                FileStatus::Conflict // File exists at target but isn't linked to source
            }
        }
        (Some(_), None) => FileStatus::BrokenLink,  // Target can't be resolved
        (None, _) => FileStatus::NotLinked,         // Source doesn't exist
    }
}
