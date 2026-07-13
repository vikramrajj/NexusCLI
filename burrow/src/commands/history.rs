use anyhow::Result;

use crate::format::format_bytes;
use crate::history::OperationLog;

pub fn show_history(json: bool) -> Result<()> {
    let log = OperationLog::open()?;
    let entries = log.load_entries()?;

    if json {
        println!("{}", serde_json::to_string_pretty(&entries)?);
        return Ok(());
    }

    if entries.is_empty() {
        println!("No operations logged yet.");
        return Ok(());
    }

    println!("\nRecent operations:\n");
    for entry in entries.iter().take(50) {
        let mode = if entry.dry_run { "dry-run" } else { "done" };
        println!(
            "  {}  [{mode}] {} {} — {} ({})",
            entry.timestamp.format("%Y-%m-%d %H:%M"),
            entry.command,
            entry.action,
            entry.path,
            format_bytes(entry.bytes),
        );
    }
    Ok(())
}
