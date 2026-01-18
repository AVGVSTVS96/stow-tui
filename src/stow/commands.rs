use color_eyre::{eyre::eyre, Result};
use std::path::Path;
use std::process::{Command, Output};

pub enum StowOperation {
    Stow,
    Unstow,
    Restow,
}

pub fn run_stow(
    operation: StowOperation,
    package_name: &str,
    dotfiles_path: &Path,
    target_path: &Path,
) -> Result<String> {
    let mut cmd = Command::new("stow");
    cmd.current_dir(dotfiles_path);
    cmd.arg("-t").arg(target_path);

    match operation {
        StowOperation::Stow => {}
        StowOperation::Unstow => { cmd.arg("-D"); }
        StowOperation::Restow => { cmd.arg("-R"); }
    }

    cmd.arg(package_name);

    check_output(cmd.output()?, "stow")
}

pub fn adopt(package_name: &str, dotfiles_path: &Path, target_path: &Path) -> Result<String> {
    let output = Command::new("stow")
        .current_dir(dotfiles_path)
        .arg("-t")
        .arg(target_path)
        .arg("--adopt")
        .arg(package_name)
        .output()?;

    check_output(output, "stow --adopt")
}

fn check_output(output: Output, command_name: &str) -> Result<String> {
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(eyre!("{} failed: {}", command_name, stderr))
    }
}
