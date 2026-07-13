use std::io::{self, Write};

use anyhow::Result;
use crate::system::optimize::{available_actions, run_action};

pub struct OptimizeOptions {
    pub dry_run: bool,
    pub yes: bool,
}

pub fn run_optimize(opts: OptimizeOptions) -> Result<()> {
    let actions = available_actions();
    if actions.is_empty() {
        println!("No optimization actions available on this system.");
        return Ok(());
    }

    println!("\nSystem optimization tasks:\n");
    for (i, action) in actions.iter().enumerate() {
        let sudo = if action.needs_sudo { " (sudo)" } else { "" };
        println!("  {:>2}. {}{}", i + 1, action.label, sudo);
    }

    if !opts.yes && !confirm("\nRun all optimizations?")? {
        println!("Cancelled.");
        return Ok(());
    }

    println!();
    let mut ok = 0usize;
    for action in &actions {
        match run_action(action, opts.dry_run) {
            Ok(()) => ok += 1,
            Err(e) => println!("  ✗ {} — {e}", action.label),
        }
    }

    println!("\n{}", "=".repeat(68));
    if opts.dry_run {
        println!("Dry run — {ok}/{} optimizations previewed", actions.len());
    } else {
        println!("Completed {ok}/{} optimizations", actions.len());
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
