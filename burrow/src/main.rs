use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use burrow::commands::clean::{run_clean, CleanOptions};
use burrow::commands::history::show_history;
use burrow::commands::installer::{run_installer, InstallerOptions};
use burrow::commands::optimize::{run_optimize, OptimizeOptions};
use burrow::commands::purge::{run_purge, PurgeOptions};
use burrow::ui::analyze::run_analyze;
use burrow::ui::menu::run_menu;
use burrow::ui::status::run_status;

#[derive(Parser)]
#[command(
    name = "burrow",
    version,
    about = "Mole-inspired Linux system cleaner — clean, analyze, optimize, and monitor from the terminal",
    long_about = "Burrow is a terminal-based system maintenance toolkit for Linux.\n\
                  Inspired by Mole (https://github.com/tw93/mole) for macOS."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Deep clean caches, logs, temp files, and trash
    Clean {
        /// Preview without deleting anything
        #[arg(long)]
        dry_run: bool,
        /// Verbose output
        #[arg(long)]
        debug: bool,
        /// Skip confirmation prompt
        #[arg(short, long)]
        yes: bool,
    },
    /// Refresh system caches and services
    Optimize {
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        yes: bool,
    },
    /// Visual disk space explorer
    Analyze {
        /// Directory to analyze (defaults to $HOME)
        path: Option<PathBuf>,
        /// Output as JSON
        #[arg(long)]
        json: bool,
    },
    /// Live system health dashboard
    Status {
        /// Output as JSON
        #[arg(long)]
        json: bool,
    },
    /// Remove project build artifacts (node_modules, target, etc.)
    Purge {
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        yes: bool,
    },
    /// Find and remove installer files
    Installer {
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        yes: bool,
    },
    /// Show operation history
    History {
        #[arg(long)]
        json: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        None => run_menu(),
        Some(Command::Clean { dry_run, debug, yes }) => run_clean(CleanOptions {
            dry_run,
            debug,
            yes,
        }),
        Some(Command::Optimize { dry_run, yes }) => run_optimize(OptimizeOptions { dry_run, yes }),
        Some(Command::Analyze { path, json }) => run_analyze(path, json),
        Some(Command::Status { json }) => run_status(json),
        Some(Command::Purge { dry_run, yes }) => run_purge(PurgeOptions { dry_run, yes }),
        Some(Command::Installer { dry_run, yes }) => run_installer(InstallerOptions { dry_run, yes }),
        Some(Command::History { json }) => show_history(json),
    }
}
