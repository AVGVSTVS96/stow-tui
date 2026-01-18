mod app;
mod config;
mod sops;
mod stow;
mod tui;
mod ui;
mod utils;

use clap::Parser;
use color_eyre::Result;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "stow-tui")]
#[command(about = "A terminal UI for dotfiles management with GNU Stow and SOPS")]
struct Cli {
    /// Path to dotfiles directory
    #[arg(short, long)]
    dotfiles: Option<PathBuf>,

    /// List packages without starting TUI
    #[arg(short, long)]
    list: bool,
}

fn main() -> Result<()> {
    color_eyre::install()?;
    let cli = Cli::parse();

    let config = config::Config::load(cli.dotfiles)?;

    if cli.list {
        return list_packages(&config);
    }

    let mut app = app::App::new(config)?;
    let mut terminal = tui::init()?;

    let result = app.run(&mut terminal);

    tui::restore()?;
    result
}

fn list_packages(config: &config::Config) -> Result<()> {
    use stow::Package;

    let sops_config = sops::SopsConfig::load(&config.dotfiles_path)?;
    let packages = Package::discover_all(&config.dotfiles_path, &config.target_path)?;

    println!("Dotfiles: {}", config.dotfiles_path.display());
    println!("Found {} packages:\n", packages.len());

    for pkg in &packages {
        let status = match pkg.status {
            stow::PackageStatus::FullyStowed => "\x1b[32m✓\x1b[0m",
            stow::PackageStatus::PartiallyStowed => "\x1b[33m◐\x1b[0m",
            stow::PackageStatus::Unstowed => "\x1b[90m○\x1b[0m",
            stow::PackageStatus::Conflicts => "\x1b[31m⚠\x1b[0m",
        };
        println!("  {} {}", status, pkg.name);
    }

    let encrypted = sops::detect::find_encrypted_files(&config.dotfiles_path, &sops_config)?;
    if !encrypted.is_empty() {
        println!("\nEncrypted files ({}):", encrypted.len());
        for file in &encrypted {
            println!("  🔒 {}", file.relative_path.display());
        }
    }

    Ok(())
}
