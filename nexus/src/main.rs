use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "nexus", version, about = "High-performance async file explorer")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Launch interactive TUI mode (default)
    Explore,
    /// Search for files matching a pattern
    Search {
        /// Pattern to match against file names
        pattern: String,
        /// Root directory to search from (defaults to cwd)
        #[arg(short = 'd', long)]
        directory: Option<PathBuf>,
        /// Include hidden files
        #[arg(short = 'a', long)]
        all: bool,
    },
    /// Show file metadata
    Inspect {
        /// Path to the file or directory
        path: PathBuf,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command.unwrap_or(Command::Explore) {
        Command::Explore => {
            let mut app = nexus_core::ui::App::new()?;
            app.reload().await?;

            let mut stdout = std::io::stdout();
            crossterm::execute!(stdout, crossterm::terminal::EnterAlternateScreen)?;
            crossterm::terminal::enable_raw_mode()?;

            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(stdout))?;

            let result = nexus_core::ui::run_tui(&mut app, &mut terminal).await;

            crossterm::terminal::disable_raw_mode()?;
            crossterm::execute!(
                terminal.backend_mut(),
                crossterm::terminal::LeaveAlternateScreen
            )?;

            result?;
        }
        Command::Search {
            pattern,
            directory,
            all,
        } => {
            let root = directory.unwrap_or_else(|| std::env::current_dir().unwrap());
            let config = nexus_core::engine::walker::WalkConfig {
                include_hidden: all,
                ..Default::default()
            };
            let walker =
                nexus_core::engine::walker::FileWalker::new(&root).with_config(config);
            let results = walker.search(&pattern).await?;

            for entry in &results {
                println!("{}", entry.relative_path.display());
            }
            eprintln!("{} results", results.len());
        }
        Command::Inspect { path } => {
            let walker = nexus_core::engine::walker::FileWalker::new(".");
            let meta = walker.inspect(&path).await?;

            let file_type = if meta.is_dir {
                "directory"
            } else if meta.is_symlink {
                "symlink"
            } else {
                "file"
            };

            println!("  Path: {}", path.display());
            println!("  Type: {}", file_type);
            println!("  Size: {} bytes", meta.size);
            println!(
                "  Mode: {:o}",
                meta.mode & 0o777
            );
            println!(
                "  Modified: {:?}",
                meta.modified
            );
        }
    }

    Ok(())
}
