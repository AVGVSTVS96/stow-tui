use std::path::Path;
use std::process::Command;

/// Get a short diff summary (first N lines)
pub fn get_diff_preview(source: &Path, target: &Path, max_lines: usize) -> Option<Vec<String>> {
    // Use simple diff for preview (no ANSI codes to handle in TUI)
    let output = Command::new("diff")
        .arg("-u")
        .arg("--color=never")
        .arg(target)
        .arg(source)
        .output()
        .ok()?;

    if output.stdout.is_empty() {
        return None;
    }

    let diff_text = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<String> = diff_text
        .lines()
        .skip(2) // Skip the --- and +++ headers
        .take(max_lines)
        .map(|s| s.to_string())
        .collect();

    if lines.is_empty() {
        None
    } else {
        Some(lines)
    }
}

/// Open delta in the terminal to view full diff
pub fn open_diff_in_terminal(source: &Path, target: &Path) -> std::io::Result<()> {
    // Try delta first
    let delta_result = Command::new("delta")
        .arg("--paging=always")
        .arg(target)
        .arg(source)
        .status();

    if delta_result.is_ok() {
        return Ok(());
    }

    // Fall back to diff with less
    Command::new("diff")
        .arg("-u")
        .arg("--color=always")
        .arg(target)
        .arg(source)
        .status()?;

    Ok(())
}
