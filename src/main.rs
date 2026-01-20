mod app;
mod config;
mod setup;
mod sops;
mod stow;
mod tui;
mod ui;
mod utils;

use clap::Parser;
use color_eyre::Result;
use config::ConfigLoadResult;
use crossterm::event::{self, Event, KeyEventKind};
use std::path::PathBuf;
use std::time::Duration;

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

    match config::Config::load(cli.dotfiles)? {
        ConfigLoadResult::Ok(config) => {
            if cli.list {
                return list_packages(&config);
            }
            run_app(config)
        }
        ConfigLoadResult::NeedsSetup(_target_path) => {
            if cli.list {
                eprintln!("No dotfiles directory configured. Run stow-tui to set up.");
                std::process::exit(1);
            }
            run_setup()
        }
    }
}

fn run_app(config: config::Config) -> Result<()> {
    let mut app = app::App::new(config)?;
    let mut terminal = tui::init()?;

    let result = app.run(&mut terminal);

    tui::restore()?;
    result
}

fn run_setup() -> Result<()> {
    let mut terminal = tui::init()?;
    let mut path_input = setup::PathInput::new();

    loop {
        terminal.draw(|frame| {
            path_input.render(frame, frame.area());
        })?;

        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }

                if let Some(result) = path_input.handle_key(key) {
                    match result {
                        setup::PathInputResult::Confirmed(path) => {
                            // Save the path to config
                            setup::save_dotfiles_path(&path)?;

                            // Restore terminal temporarily to show message
                            tui::restore()?;
                            println!("Saved dotfiles path: {}", path.display());
                            println!("Starting stow-tui...\n");

                            // Load config and run the app
                            let config = config::Config::from_dotfiles_path(path)?;
                            return run_app(config);
                        }
                        setup::PathInputResult::Cancelled => {
                            tui::restore()?;
                            println!("Setup cancelled.");
                            return Ok(());
                        }
                    }
                }
            }
        }
    }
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
