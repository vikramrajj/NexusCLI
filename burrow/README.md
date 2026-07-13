# Burrow — Linux System Cleaner

**A [Mole](https://github.com/tw93/mole)-inspired terminal toolkit for Linux.**

Clean caches, analyze disk usage, optimize system helpers, purge project build artifacts, and monitor system health — from one Rust binary.

Part of the [NexusCLI](https://github.com/vikramrajj/NexusCLI) workspace (sibling tool: **nexus**, an AI-native code explorer).

[![CI](https://github.com/vikramrajj/NexusCLI/actions/workflows/ci.yml/badge.svg)](https://github.com/vikramrajj/NexusCLI/actions/workflows/ci.yml)
[![License: GPL-3.0](https://img.shields.io/badge/License-GPL%203.0-blue.svg)](https://www.gnu.org/licenses/gpl-3.0)

---

## What Burrow does

| Command | Purpose |
|---------|---------|
| `clean` | User caches, browser caches, dev tool caches (npm, cargo, pip), package manager caches, trash, thumbnails |
| `optimize` | sync, drop page cache (when permitted), journal vacuum, apt clean/autoremove, font cache, ldconfig |
| `analyze` | Interactive disk map with size bars, directory drill-down, large file finder |
| `status` | CPU, memory, disk, load average, top processes, health score |
| `purge` | Project artifacts: `node_modules`, `target`, `venv`, `.next`, `dist`, and more |
| `installer` | Leftover `.deb` / `.rpm` / `.AppImage` / archives under Downloads & Desktop |
| `history` | Review the operation log |

---

## Install

From the workspace root:

```bash
git clone https://github.com/vikramrajj/NexusCLI.git
cd NexusCLI
cargo build --release -p burrow
./target/release/burrow --help

# or install to ~/.cargo/bin
cargo install --path burrow
```

**Platform:** Linux (primary). Uses `sysinfo`, `/proc`-friendly paths, and apt-oriented optimize steps where available.

---

## Quick start

```bash
burrow                         # Interactive menu
burrow clean                   # Deep cleanup (caches, logs, temp, trash)
burrow clean --dry-run         # Preview without deleting
burrow clean -y                # Skip confirmation
burrow optimize                # Refresh caches & system services
burrow optimize --dry-run
burrow analyze                 # Visual disk explorer (TUI), default $HOME
burrow analyze ~/Downloads
burrow analyze --json ~        # Machine-readable sizes
burrow status                  # Live system health dashboard
burrow status --json           # JSON (also auto when stdout is piped)
burrow purge                   # Remove project build artifacts
burrow purge --dry-run
burrow installer               # Find installer leftovers
burrow history                 # Operation log
burrow history --json
burrow --help
```

---

## Safety first

Burrow is designed so a tired 2 a.m. cleanup does not brick your machine.

| Guardrail | Behavior |
|-----------|----------|
| **Protected paths** | Never touches `/etc`, `/usr`, `~/.ssh`, `~/.gnupg`, `~/.config`, keyrings, etc. |
| **Dry-run** | `--dry-run` on destructive commands |
| **Confirmation** | Interactive confirm unless `-y` / `--yes` |
| **Operation log** | `~/.config/burrow/operations.log` (disable with `BURROW_NO_OPLOG=1`) |
| **Whitelist** | Skip paths matching patterns in config |

### Config (`~/.config/burrow/config.json`)

```json
{
  "clean_whitelist": ["*spotify*"],
  "purge_paths": ["~/development", "~/projects"],
  "purge_recent_days": 7
}
```

Projects modified within `purge_recent_days` are marked **Recent** and skipped by default on purge.

---

## Keyboard shortcuts

### Interactive menu
`↑↓` / `jk` navigate · `Enter` select · `q` quit

### Analyze TUI
`↑↓` navigate · `h`/`l` parent/enter dir · `L` toggle large files · `o` open in file manager · `q` quit

### Status dashboard
Auto-refreshes ~0.8s · `q` quit

---

## Scripting / automation

```bash
# Health check for monitoring
burrow status --json | jq '.health_score, .memory'

# Disk report for a path
burrow analyze --json ~/development > disk-report.json

# Safe preview before cleanup
burrow clean --dry-run
burrow purge --dry-run
```

---

## Testing

```bash
# All unit + feature tests
cargo test -p burrow

# Feature/integration suite only
cargo test -p burrow --test feature_tests
```

The feature suite covers:

| Area | Coverage |
|------|----------|
| Foundation | format helpers, safety, config whitelist |
| Scan | caches, disk analyze, installers, project artifacts |
| Commands | clean, purge, history, optimize (library API) |
| System | status snapshot + JSON serialization |
| CLI | `--help`, `status --json`, `analyze --json`, and each subcommand |

Tests use an isolated `HOME` under `target/test-homes/` and whitelist system paths so CI never deletes host files.

---

## Architecture (short)

```
burrow/
├── src/
│   ├── main.rs           # clap CLI entry
│   ├── commands/         # clean, optimize, purge, installer, history
│   ├── scan/             # caches, disk, installers, projects
│   ├── system/           # status info, optimize helpers
│   ├── ui/               # menu, analyze TUI, status dashboard
│   ├── safety.rs         # protected paths + boundary checks
│   ├── config.rs         # JSON config
│   └── history.rs        # operation log
└── tests/feature_tests.rs
```

Stack: **Rust**, **clap**, **ratatui** / **crossterm**, **sysinfo**, **walkdir**, **serde**.

---

## License

**GPL-3.0-or-later** — inspired by [Mole](https://github.com/tw93/mole) (GPL-3.0).

---

## See also

- [NexusCLI root README](../README.md) — Nexus code intelligence + workspace overview
- [Mole](https://github.com/tw93/mole) — macOS predecessor that inspired the feature set
