use color_eyre::{eyre::eyre, Result};
use std::path::Path;
use std::process::Command;

pub fn edit_encrypted(file_path: &Path) -> Result<()> {
    let status = Command::new("sops").arg(file_path).status()?;

    if status.success() {
        Ok(())
    } else {
        Err(eyre!("sops edit failed"))
    }
}

#[allow(dead_code)] // Future: redacted preview
pub fn decrypt_to_string(file_path: &Path) -> Result<String> {
    let output = Command::new("sops").arg("-d").arg(file_path).output()?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(eyre!("sops decrypt failed: {}", stderr))
    }
}

pub fn run_restore_secrets(script_path: &Path) -> Result<String> {
    let output = Command::new(script_path).output()?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(eyre!("restore-secrets failed: {}", stderr))
    }
}
