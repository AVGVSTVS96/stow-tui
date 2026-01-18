use super::symlink::FileStatus;
use color_eyre::Result;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageStatus {
    FullyStowed,
    PartiallyStowed,
    Unstowed,
    Conflicts,
}

#[derive(Debug, Clone)]
pub struct PackageFile {
    pub relative_path: PathBuf,
    pub source: PathBuf,
    pub target: PathBuf,
    pub status: FileStatus,
    pub is_dir: bool,
    pub encrypted: bool,
}

#[derive(Debug, Clone)]
pub struct Package {
    pub name: String,
    #[allow(dead_code)] // Used by refresh()
    pub path: PathBuf,
    pub files: Vec<PackageFile>,
    pub status: PackageStatus,
}

impl Package {
    pub fn discover_all(dotfiles_path: &Path, target_path: &Path) -> Result<Vec<Package>> {
        let mut packages = Vec::new();

        for entry in std::fs::read_dir(dotfiles_path)? {
            let entry = entry?;
            let path = entry.path();

            if !path.is_dir() {
                continue;
            }

            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();

            // Skip hidden directories and common non-package dirs
            if name.starts_with('.') || name == "target" || name == "node_modules" {
                continue;
            }

            let package = Package::load(&path, &name, target_path)?;
            packages.push(package);
        }

        packages.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(packages)
    }

    pub fn load(path: &Path, name: &str, target_path: &Path) -> Result<Package> {
        let mut files = Vec::new();

        for entry in WalkDir::new(path).min_depth(1) {
            let entry = entry?;
            let source = entry.path().to_path_buf();
            let relative_path = source.strip_prefix(path)?.to_path_buf();

            // Compute target path (where stow would create symlink)
            let target = target_path.join(&relative_path);

            let status = super::symlink::check_status(&source, &target);
            let is_dir = entry.file_type().is_dir();

            files.push(PackageFile {
                relative_path,
                source,
                target,
                status,
                is_dir,
                encrypted: false, // Will be set by sops module later
            });
        }

        // Sort: directories first, then alphabetically
        files.sort_by(|a, b| {
            match (a.is_dir, b.is_dir) {
                (true, false) => std::cmp::Ordering::Less,
                (false, true) => std::cmp::Ordering::Greater,
                _ => a.relative_path.cmp(&b.relative_path),
            }
        });

        let status = Self::compute_status(&files);

        Ok(Package {
            name: name.to_string(),
            path: path.to_path_buf(),
            files,
            status,
        })
    }

    fn compute_status(files: &[PackageFile]) -> PackageStatus {
        let non_dir_files: Vec<_> = files.iter().filter(|f| !f.is_dir).collect();

        if non_dir_files.is_empty() {
            return PackageStatus::Unstowed;
        }

        let linked_count = non_dir_files
            .iter()
            .filter(|f| f.status == FileStatus::Linked)
            .count();

        let conflict_count = non_dir_files
            .iter()
            .filter(|f| f.status == FileStatus::Conflict)
            .count();

        if conflict_count > 0 {
            PackageStatus::Conflicts
        } else if linked_count == non_dir_files.len() {
            PackageStatus::FullyStowed
        } else if linked_count > 0 {
            PackageStatus::PartiallyStowed
        } else {
            PackageStatus::Unstowed
        }
    }

    #[allow(dead_code)] // Future use
    pub fn refresh(&mut self, target_path: &Path) -> Result<()> {
        *self = Package::load(&self.path, &self.name, target_path)?;
        Ok(())
    }
}
