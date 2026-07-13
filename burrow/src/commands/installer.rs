use std::io::{self, Write};

use anyhow::Result;

use crate::commands::remove_path;
use crate::format::format_bytes;
use crate::history::OperationLog;
use crate::scan::installers::scan_installers;

pub struct InstallerOptions {
    pub dry_run: bool,
    pub yes: bool,
}

pub fn run_installer(opts: InstallerOptions) -> Result<()> {
    let log = OperationLog::open()?;
    let items = scan_installers();

    if items.is_empty() {
        println!("No installer files found.");
        return Ok(());
    }

    println!("\nFound installer files:\n");
    for (i, item) in items.iter().enumerate() {
        println!(
            "  {:>2}. {:<50} {}",
            i + 1,
            item.label,
            format_bytes(item.size)
        );
    }

    let total: u64 = items.iter().map(|i| i.size).sum();
    println!("\n  Total: {}\n", format_bytes(total));

    if !opts.yes && !confirm("Remove all listed installers?")? {
        println!("Cancelled.");
        return Ok(());
    }

    let mut freed = 0u64;
    for item in &items {
        match remove_path(&log, "installer", &item.path, item.size, opts.dry_run) {
            Ok(n) => {
                freed += n;
                println!("  ✓ {}", item.label);
            }
            Err(e) => println!("  ✗ {} — {e}", item.label),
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

fn confirm(prompt: &str) -> Result<bool> {
    print!("{prompt} [y/N] ");
    io::stdout().flush()?;
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    Ok(matches!(input.trim().to_lowercase().as_str(), "y" | "yes"))
}
