use std::process::Command;

use anyhow::{bail, Context, Result};

#[derive(Debug, Clone)]
pub struct OptimizeAction {
    pub label: String,
    pub command: &'static str,
    pub args: Vec<String>,
    pub needs_sudo: bool,
}

pub fn default_actions() -> Vec<OptimizeAction> {
    vec![
        OptimizeAction {
            label: "Sync filesystem buffers".to_string(),
            command: "sync",
            args: vec![],
            needs_sudo: false,
        },
        OptimizeAction {
            label: "Drop page cache (frees cached RAM)".to_string(),
            command: "sh",
            args: vec![
                "-c".into(),
                "echo 1 | sudo tee /proc/sys/vm/drop_caches".into(),
            ],
            needs_sudo: true,
        },
        OptimizeAction {
            label: "Vacuum systemd journal (keep 7 days)".to_string(),
            command: "journalctl",
            args: vec!["--vacuum-time=7d".into()],
            needs_sudo: true,
        },
        OptimizeAction {
            label: "Clean APT package cache".to_string(),
            command: "apt-get",
            args: vec!["clean".into()],
            needs_sudo: true,
        },
        OptimizeAction {
            label: "Autoremove unused APT packages".to_string(),
            command: "apt-get",
            args: vec!["autoremove".into(), "-y".into()],
            needs_sudo: true,
        },
        OptimizeAction {
            label: "Update font cache".to_string(),
            command: "fc-cache",
            args: vec!["-f".into()],
            needs_sudo: false,
        },
        OptimizeAction {
            label: "Rebuild ldconfig cache".to_string(),
            command: "ldconfig",
            args: vec![],
            needs_sudo: true,
        },
    ]
}

pub fn run_action(action: &OptimizeAction, dry_run: bool) -> Result<()> {
    if dry_run {
        println!("  [dry-run] {}: {} {:?}", action.label, action.command, action.args);
        return Ok(());
    }

    if action.needs_sudo && !has_sudo() {
        bail!("'{}' requires sudo privileges", action.label);
    }

    let output = Command::new(action.command)
        .args(&action.args)
        .output()
        .with_context(|| format!("run {} {:?}", action.command, action.args))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("{} failed: {stderr}", action.label);
    }

    println!("  ✓ {}", action.label);
    Ok(())
}

fn has_sudo() -> bool {
    Command::new("sudo")
        .args(["-n", "true"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Return only actions whose backing command exists on this system.
pub fn available_actions() -> Vec<OptimizeAction> {
    default_actions()
        .into_iter()
        .filter(|a| command_exists(a.command) || a.command == "sh")
        .collect()
}

fn command_exists(cmd: &str) -> bool {
    Command::new("which")
        .arg(cmd)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}
