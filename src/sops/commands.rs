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

pub fn decrypt_to_string(file_path: &Path) -> Result<String> {
    let output = Command::new("sops").arg("-d").arg(file_path).output()?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(eyre!("sops decrypt failed: {}", stderr))
    }
}

/// Decrypt a SOPS-encrypted file and return content with sensitive values redacted
pub fn decrypt_redacted(file_path: &Path) -> Result<String> {
    let content = decrypt_to_string(file_path)?;
    Ok(redact_content(&content, file_path))
}

fn redact_content(content: &str, file_path: &Path) -> String {
    let path_str = file_path.to_string_lossy();
    if path_str.ends_with(".env") {
        redact_env_format(content)
    } else if path_str.ends_with(".json") || path_str.ends_with(".encrypted") {
        redact_json_format(content)
    } else {
        redact_generic(content)
    }
}

/// Redact ENV format files: keep key names, mask values with bullets and show length
fn redact_env_format(content: &str) -> String {
    content
        .lines()
        .map(|line| {
            let trimmed = line.trim();
            // Preserve empty lines and pure comments (no = sign)
            if trimmed.is_empty() {
                return line.to_string();
            }
            // Handle export KEY=value, KEY=value, or commented versions like # export KEY=value
            if let Some(idx) = line.find('=') {
                let (key, value) = line.split_at(idx + 1);
                let value_trimmed = value.trim();
                // Skip if no value
                if value_trimmed.is_empty() {
                    return line.to_string();
                }
                // Remove surrounding quotes if present
                let unquoted = value_trimmed
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .or_else(|| {
                        value_trimmed
                            .strip_prefix('\'')
                            .and_then(|s| s.strip_suffix('\''))
                    })
                    .unwrap_or(value_trimmed);
                let len = unquoted.len();
                format!("{}•••••••••• ({})", key, len)
            } else if trimmed.starts_with('#') {
                // Pure comment without = sign, preserve as-is
                line.to_string()
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Redact JSON format: preserve structure, mask string values
fn redact_json_format(content: &str) -> String {
    // Simple line-by-line redaction that preserves JSON structure
    content
        .lines()
        .map(|line| {
            // Find string values (after colon, within quotes)
            if let Some(colon_idx) = line.find(':') {
                let (key_part, value_part) = line.split_at(colon_idx + 1);
                let trimmed = value_part.trim();
                // Check if it's a quoted string value
                if trimmed.starts_with('"') {
                    // Find the closing quote, accounting for trailing comma
                    let has_comma = trimmed.ends_with(',');
                    let value_str = if has_comma {
                        &trimmed[1..trimmed.len() - 2] // Remove quotes and comma
                    } else if trimmed.ends_with('"') {
                        &trimmed[1..trimmed.len() - 1] // Remove quotes only
                    } else {
                        return line.to_string(); // Malformed, keep as-is
                    };
                    let len = value_str.len();
                    let suffix = if has_comma { "\"," } else { "\"" };
                    format!(
                        "{} \"•••••••••• ({} chars){}",
                        key_part, len, suffix
                    )
                } else {
                    line.to_string() // Numbers, booleans, etc. - keep as-is
                }
            } else {
                line.to_string() // Brackets, braces, etc.
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Generic redaction: mask anything after = or : on each line
fn redact_generic(content: &str) -> String {
    content
        .lines()
        .map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
                return line.to_string();
            }
            // Try = first (env-style), then : (yaml/json-style)
            if let Some(idx) = line.find('=') {
                let (key, value) = line.split_at(idx + 1);
                let len = value.trim().len();
                if len > 0 {
                    format!("{}•••••••••• ({})", key, len)
                } else {
                    line.to_string()
                }
            } else if let Some(idx) = line.find(':') {
                let (key, value) = line.split_at(idx + 1);
                let trimmed_val = value.trim();
                let len = trimmed_val.len();
                if len > 0 && !trimmed_val.starts_with('{') && !trimmed_val.starts_with('[') {
                    format!("{} •••••••••• ({})", key, len)
                } else {
                    line.to_string()
                }
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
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
