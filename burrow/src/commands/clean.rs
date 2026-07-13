use std::io::{self, Write};

use anyhow::Result;

use crate::commands::clear_directory;
use crate::config::load_config;
use crate::format::format_bytes;
use crate::history::OperationLog;
use crate::scan::caches::scan_clean_targets;

pub struct CleanOptions {
    pub dry_run: bool,
    pub debug: bool,
    pub yes: bool,
}

pub fn run_clean(opts: CleanOptions) -> Result<()> {
    let config = load_config()?;
    let log = OperationLog::open()?;

    println!("\nScanning cache directories...\n");

    let targets = scan_clean_targets(&config.clean_whitelist);
    if targets.is_empty() {
        println!("Nothing to clean — all caches are empty or whitelisted.");
        return Ok(());
    }

    let total: u64 = targets.iter().map(|t| t.size).sum();
    for item in &targets {
        println!(
            "  • {:<45} {}",
            item.label,
            format_bytes(item.size)
        );
    }
    println!("\n  Total reclaimable: {}\n", format_bytes(total));

    if !opts.yes && !confirm("Proceed with cleanup?")? {
        println!("Cancelled.");
        return Ok(());
    }

    let mut freed = 0u64;
    for item in &targets {
        if opts.debug {
            eprintln!("  cleaning {} ({})", item.path.display(), item.label);
        }
        match clear_directory(&log, "clean", &item.path, opts.dry_run) {
            Ok(n) => {
                freed += n;
                println!("  ✓ {:<45} {}", item.label, format_bytes(n));
            }
            Err(e) => {
                println!("  ✗ {:<45} skipped ({e})", item.label);
            }
        }
    }

    print_summary(freed, opts.dry_run);
    Ok(())
}

fn confirm(prompt: &str) -> Result<bool> {
    print!("{prompt} [y/N] ");
    io::stdout().flush()?;
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    Ok(matches!(input.trim().to_lowercase().as_str(), "y" | "yes"))
}

fn print_summary(freed: u64, dry_run: bool) {
    println!("\n{}", "=".repeat(68));
    if dry_run {
        println!("Dry run — would free: {}", format_bytes(freed));
    } else {
        println!("Space freed: {}", format_bytes(freed));
    }
    println!("{}", "=".repeat(68));
}
