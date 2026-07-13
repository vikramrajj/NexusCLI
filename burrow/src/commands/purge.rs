use std::io::{self, Write};

use anyhow::Result;

use crate::commands::remove_path;
use crate::config::load_config;
use crate::format::format_bytes;
use crate::history::OperationLog;
use crate::scan::projects::scan_project_artifacts;

pub struct PurgeOptions {
    pub dry_run: bool,
    pub yes: bool,
}

pub fn run_purge(opts: PurgeOptions) -> Result<()> {
    let config = load_config()?;
    let log = OperationLog::open()?;

    let paths = if config.purge_paths.is_empty() {
        config::default_purge_paths_for_display()
    } else {
        config.purge_paths.clone()
    };

    if paths.is_empty() {
        println!("No project scan paths configured. Edit ~/.config/burrow/config.json");
        return Ok(());
    }

    let artifacts = scan_project_artifacts(&paths, config.purge_recent_days);
    if artifacts.is_empty() {
        println!("No build artifacts found in configured paths.");
        return Ok(());
    }

    println!("\nBuild artifacts found:\n");
    for (i, art) in artifacts.iter().enumerate() {
        let recent = if art.is_recent { " | Recent" } else { "" };
        println!(
            "  {:>2}. {:<20} {:<18} {}{}",
            i + 1,
            art.project,
            art.artifact_type,
            format_bytes(art.size),
            recent
        );
    }

    let selectable: Vec<_> = artifacts
        .iter()
        .filter(|a| !a.is_recent)
        .collect();
    let total: u64 = selectable.iter().map(|a| a.size).sum();

    println!(
        "\n  {} items (excluding recent), total: {}\n",
        selectable.len(),
        format_bytes(total)
    );

    if selectable.is_empty() {
        println!("All artifacts are from recent projects — nothing to purge.");
        return Ok(());
    }

    if !opts.yes && !confirm("Purge non-recent build artifacts?")? {
        println!("Cancelled.");
        return Ok(());
    }

    let mut freed = 0u64;
    for art in selectable {
        match remove_path(&log, "purge", &art.path, art.size, opts.dry_run) {
            Ok(n) => {
                freed += n;
                println!("  ✓ {} — {}", art.project, art.artifact_type);
            }
            Err(e) => println!("  ✗ {} — {e}", art.project),
        }
    }

    println!("\n{}", "=".repeat(68));
    if opts.dry_run {
        println!("Dry run — would free: {}", format_bytes(freed));
    } else {
        println!("Space freed: {}", format_bytes(freed));
    }
    println!("{}", "=".repeat(68));
    Ok(())
}

mod config {
    use crate::safety::home_dir;

    pub fn default_purge_paths_for_display() -> Vec<String> {
        let home = home_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
        [
            home.join("Projects"),
            home.join("projects"),
            home.join("dev"),
            home.join("development"),
            home.join("GitHub"),
        ]
        .into_iter()
        .filter(|p| p.exists())
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
    }
}

fn confirm(prompt: &str) -> Result<bool> {
    print!("{prompt} [y/N] ");
    io::stdout().flush()?;
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    Ok(matches!(input.trim().to_lowercase().as_str(), "y" | "yes"))
}
