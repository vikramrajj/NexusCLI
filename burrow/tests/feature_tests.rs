//! End-to-end feature tests for every Burrow command and subsystem.
//!
//! Run with: `cargo test -p burrow --test feature_tests`

mod common;

use serial_test::serial;

use std::fs;
use std::io::Cursor;
use std::path::Path;

use burrow::commands::{clear_directory, remove_path};
use burrow::config::{is_whitelisted, load_config, save_config, BurrowConfig};
use burrow::format::{format_bytes, format_duration, progress_bar};
use burrow::history::OperationLog;
use burrow::safety::{assert_deletable, is_protected};
use burrow::scan::caches::scan_clean_targets;
use burrow::scan::dir_size;
use burrow::scan::disk::{find_large_files, scan_directory};
use burrow::scan::installers::scan_installers;
use burrow::scan::projects::scan_project_artifacts;
use burrow::system::info::collect_snapshot;
use burrow::commands::optimize::{run_optimize, OptimizeOptions};
use burrow::system::optimize::available_actions;
use common::{run_burrow, stderr_str, stdout_str, TestHome};

// ---------------------------------------------------------------------------
// 1. Foundation — format, safety, config
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn feature_format_helpers() {
    assert_eq!(format_bytes(0), "0 B");
    assert_eq!(format_bytes(1_048_576), "1.0 MB");
    assert_eq!(format_duration(3_600), "1h 0m");
    let bar = progress_bar(50.0, 10);
    assert_eq!(bar.chars().filter(|c| *c == '█').count(), 5);
}

#[test]
#[serial]
fn feature_safety_protects_system_and_sensitive_paths() {
    let home = TestHome::new();
    assert!(is_protected(Path::new("/etc/passwd")));
    assert!(is_protected(Path::new("/usr/bin/bash")));
    let ssh_dir = home.join(&[".ssh"]);
    fs::create_dir_all(&ssh_dir).unwrap();
    let key = home.join(&[".ssh", "id_rsa"]);
    fs::write(&key, "secret").unwrap();
    assert!(is_protected(&key));
    let gnupg_dir = home.join(&[".gnupg"]);
    fs::create_dir_all(&gnupg_dir).unwrap();
    let ring = home.join(&[".gnupg", "pubring.kbx"]);
    fs::write(&ring, "gpg").unwrap();
    assert!(is_protected(&ring));
    assert!(!is_protected(&home.join(&[".cache", "safe"])));
}

#[test]
#[serial]
fn feature_safety_blocks_deletion_of_protected_paths() {
    let home = TestHome::new();
    let ssh = home.join(&[".ssh"]);
    fs::create_dir_all(&ssh).unwrap();
    let key = home.join(&[".ssh", "id_rsa"]);
    fs::write(&key, "secret").unwrap();
    assert!(assert_deletable(&key, None).is_err());
}

#[test]
#[serial]
fn feature_config_roundtrip_and_whitelist() {
    let _home = TestHome::new();
    let cfg = BurrowConfig {
        clean_whitelist: vec!["*keepme*".into()],
        purge_paths: vec!["~/projects".into()],
        purge_recent_days: 3,
    };
    save_config(&cfg).unwrap();
    let loaded = load_config().unwrap();
    assert_eq!(loaded.clean_whitelist, cfg.clean_whitelist);
    assert_eq!(loaded.purge_recent_days, 3);

    assert!(is_whitelisted(
        Path::new("/home/user/.cache/keepme/data"),
        &cfg.clean_whitelist
    ));
    assert!(!is_whitelisted(
        Path::new("/home/user/.cache/other"),
        &cfg.clean_whitelist
    ));
}

// ---------------------------------------------------------------------------
// 2. Scan — caches, disk, installers, projects
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn feature_scan_clean_targets_finds_user_cache() {
    let home = TestHome::new();
    home.seed_user_cache(50_000);

    let items = scan_clean_targets(&[]);
    let cache_item = items.iter().find(|i| i.label.contains("User cache"));
    assert!(cache_item.is_some(), "expected user cache in scan results");
    assert!(cache_item.unwrap().size >= 50_000);
}

#[test]
#[serial]
fn feature_scan_clean_targets_respects_whitelist() {
    let home = TestHome::new();
    home.seed_user_cache(10_000);
    let cache_path = home.path().join(".cache");
    let whitelist = vec![cache_path.to_string_lossy().into_owned()];

    let items = scan_clean_targets(&whitelist);
    assert!(
        !items.iter().any(|i| i.path.starts_with(&cache_path)),
        "whitelisted cache should be excluded"
    );
}

#[test]
#[serial]
fn feature_scan_disk_directory_and_large_files() {
    let home = TestHome::new();
    home.write_sized_file("analyze/big.bin", 2 * 1024 * 1024);
    home.write_sized_file("analyze/small.txt", 100);
    fs::create_dir_all(home.join(&["analyze", "subdir"])).unwrap();

    let root = home.join(&["analyze"]);
    let entries = scan_directory(&root, 10);
    assert!(!entries.is_empty());
    assert!(entries[0].size >= entries.last().unwrap().size);

    let large = find_large_files(&root, 1024 * 1024, 5);
    assert_eq!(large.len(), 1);
    assert!(large[0].size >= 2 * 1024 * 1024);
}

#[test]
#[serial]
fn feature_scan_installers_finds_downloads() {
    let home = TestHome::new();
    home.seed_installer("app_1.0_amd64.deb", 15 * 1024 * 1024);

    let items = scan_installers();
    assert!(!items.is_empty());
    assert!(
        items.iter().any(|i| i.label.contains("app_1.0_amd64.deb")),
        "labels: {:?}",
        items.iter().map(|i| &i.label).collect::<Vec<_>>()
    );
}

#[test]
#[serial]
fn feature_scan_project_artifacts_finds_node_modules() {
    let home = TestHome::new();
    let projects = home.join(&["projects"]);
    fs::create_dir_all(&projects).unwrap();
    home.write_config(&format!(
        r#"{{"purge_paths":["{}"],"purge_recent_days":0}}"#,
        projects.to_string_lossy()
    ));

    home.seed_project_with_artifact("my-app", "node_modules", 80_000);

    let artifacts = scan_project_artifacts(&[projects.to_string_lossy().into_owned()], 0);
    assert_eq!(artifacts.len(), 1);
    assert_eq!(artifacts[0].artifact_type, "node_modules");
    assert_eq!(artifacts[0].project, "my-app");
}

// ---------------------------------------------------------------------------
// 3. Commands — clean, purge, installer, history, optimize
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn feature_clean_clears_cache_directory() {
    let home = TestHome::new();
    let cache_file = home.seed_user_cache(4_096);
    let cache_dir = home.path().join(".cache");
    let log = OperationLog::open().unwrap();

    let freed = clear_directory(&log, "clean", &cache_dir, false).unwrap();
    assert!(freed >= 4_096);
    assert!(!cache_file.exists());
    assert!(cache_dir.exists(), "cache dir itself should remain");
}

#[test]
#[serial]
fn feature_clean_dry_run_preserves_files() {
    let home = TestHome::new();
    let cache_file = home.seed_user_cache(2_048);
    let cache_dir = home.path().join(".cache");
    let log = OperationLog::open().unwrap();

    let freed = clear_directory(&log, "clean", &cache_dir, true).unwrap();
    assert!(freed >= 2_048);
    assert!(cache_file.exists(), "dry-run must not delete files");
}

#[test]
#[serial]
fn feature_remove_path_deletes_file_and_logs() {
    let home = TestHome::new();
    let file = home.write_sized_file("to-delete.dat", 512);
    let log = OperationLog::open().unwrap();

    let freed = remove_path(&log, "test", &file, 512, false).unwrap();
    assert_eq!(freed, 512);
    assert!(!file.exists());

    let entries = log.load_entries().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].command, "test");
    assert!(!entries[0].dry_run);
}

#[test]
#[serial]
fn feature_history_json_output() {
    let home = TestHome::new();
    let log = OperationLog::open().unwrap();
    let path = home.write_sized_file("logged.dat", 100);
    log.record("clean", "delete", &path, 100, false).unwrap();

    let entries = log.load_entries().unwrap();
    assert_eq!(entries.len(), 1);

    let mut buf = Vec::new();
    serde_json::to_writer(&mut Cursor::new(&mut buf), &entries).unwrap();
    let parsed: serde_json::Value = serde_json::from_slice(&buf).unwrap();
    assert!(parsed.is_array());
    assert_eq!(parsed[0]["command"], "clean");
}

#[test]
#[serial]
fn feature_optimize_dry_run_lists_actions() {
    let actions = available_actions();
    assert!(!actions.is_empty(), "expected at least one optimize action on Linux");

    run_optimize(OptimizeOptions {
        dry_run: true,
        yes: true,
    })
    .unwrap();
}

#[test]
#[serial]
fn feature_purge_skips_recent_artifacts() {
    let home = TestHome::new();
    let projects = home.join(&["projects"]);
    fs::create_dir_all(&projects).unwrap();
    home.seed_project_with_artifact("fresh-app", "target", 50_000);

    let artifacts = scan_project_artifacts(&[projects.to_string_lossy().into_owned()], 30);
    assert_eq!(artifacts.len(), 1);
    assert!(artifacts[0].is_recent, "new artifact should be marked recent");
}

// ---------------------------------------------------------------------------
// 4. System — status snapshot
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn feature_system_snapshot_has_core_fields() {
    let snap = collect_snapshot();
    assert!(!snap.host.is_empty());
    assert!(!snap.kernel.is_empty());
    assert!(!snap.distro.is_empty());
    assert!(snap.health_score <= 100);
    assert!(snap.cpu.cores > 0);
    assert!(snap.memory.total > 0);
    assert!(!snap.disks.is_empty());

    let json = serde_json::to_value(&snap).unwrap();
    assert!(json.get("health_score").is_some());
    assert!(json.get("cpu").is_some());
    assert!(json.get("memory").is_some());
}

// ---------------------------------------------------------------------------
// 5. CLI — binary invocation for every subcommand surface
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn feature_cli_help_and_version() {
    let help = run_burrow(None, &["--help"]);
    assert!(help.status.success());
    let out = stdout_str(&help);
    assert!(out.contains("clean"));
    assert!(out.contains("analyze"));
    assert!(out.contains("status"));
    assert!(out.contains("purge"));
    assert!(out.contains("optimize"));
    assert!(out.contains("installer"));
    assert!(out.contains("history"));

    let version = run_burrow(None, &["--version"]);
    assert!(version.status.success());
    assert!(stdout_str(&version).contains("burrow"));
}

#[test]
#[serial]
fn feature_cli_status_json() {
    let out = run_burrow(None, &["status", "--json"]);
    assert!(out.status.success(), "stderr: {}", stderr_str(&out));
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("valid status JSON");
    assert!(json["health_score"].is_number());
    assert!(json["cpu"]["cores"].is_number());
    assert!(json["memory"]["total"].is_number());
    assert!(json["disks"].is_array());
}

#[test]
#[serial]
fn feature_cli_analyze_json() {
    let home = TestHome::new();
    home.write_sized_file("docs/readme.txt", 200);
    home.write_sized_file("docs/big.dat", 3 * 1024 * 1024);

    let root = home.join(&["docs"]);
    let out = run_burrow(
        Some(home.path()),
        &["analyze", &root.to_string_lossy(), "--json"],
    );
    assert!(out.status.success(), "stderr: {}", stderr_str(&out));

    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("valid analyze JSON");
    assert_eq!(json["path"], root.to_string_lossy().as_ref());
    assert!(json["entries"].as_array().unwrap().len() >= 2);
    assert!(json["total_size"].as_u64().unwrap() > 0);
}

#[test]
#[serial]
fn feature_cli_clean_dry_run_yes() {
    let home = TestHome::new();
    home.isolate_clean_from_system_paths();
    home.seed_user_cache(8_192);

    let out = run_burrow(Some(home.path()), &["clean", "--dry-run", "--yes"]);
    assert!(out.status.success(), "stderr: {}", stderr_str(&out));
    let text = stdout_str(&out);
    assert!(text.contains("Scanning cache"), "expected scan output");
    assert!(text.contains("Dry run"), "expected dry-run summary");
    assert!(home.path().join(".cache/burrow-test/cache.dat").exists());
}

#[test]
#[serial]
fn feature_cli_clean_yes_deletes_cache() {
    let home = TestHome::new();
    home.isolate_clean_from_system_paths();
    let cache_file = home.seed_user_cache(4_096);

    let out = run_burrow(Some(home.path()), &["clean", "--yes"]);
    assert!(out.status.success(), "stderr: {}", stderr_str(&out));
    assert!(!cache_file.exists(), "clean --yes should remove cache files");
    let text = stdout_str(&out);
    assert!(text.contains("Space freed"));
}

#[test]
#[serial]
fn feature_cli_optimize_dry_run_yes() {
    let out = run_burrow(None, &["optimize", "--dry-run", "--yes"]);
    assert!(out.status.success(), "stderr: {}", stderr_str(&out));
    let text = stdout_str(&out);
    assert!(
        text.contains("dry-run") || text.contains("Dry run") || text.contains("[dry-run]"),
        "unexpected optimize output: {text}"
    );
}

#[test]
#[serial]
fn feature_cli_purge_dry_run_yes() {
    let home = TestHome::new();
    let projects = home.join(&["projects"]);
    fs::create_dir_all(&projects).unwrap();
    home.write_config(&format!(
        r#"{{"purge_paths":["{}"],"purge_recent_days":0}}"#,
        projects.to_string_lossy()
    ));
    home.seed_project_with_artifact("old-app", "target", 60_000);

    let out = run_burrow(Some(home.path()), &["purge", "--dry-run", "--yes"]);
    assert!(out.status.success(), "stderr: {}", stderr_str(&out));
    let text = stdout_str(&out);
    assert!(text.contains("Build artifacts") || text.contains("Dry run"));
    assert!(projects.join("old-app/target").exists());
}

#[test]
#[serial]
fn feature_cli_installer_dry_run_yes() {
    let home = TestHome::new();
    home.seed_installer("tool_2.0_amd64.deb", 12 * 1024 * 1024);

    let out = run_burrow(Some(home.path()), &["installer", "--dry-run", "--yes"]);
    assert!(out.status.success(), "stderr: {}", stderr_str(&out));
    let text = stdout_str(&out);
    assert!(
        text.contains("Found") || text.contains("Dry run") || text.contains("tool_2.0"),
        "unexpected installer output: {text}"
    );
    assert!(home.path().join("Downloads/tool_2.0_amd64.deb").exists());
}

#[test]
#[serial]
fn feature_cli_history_json() {
    let home = TestHome::new();
    let log = OperationLog::open().unwrap();
    let f = home.write_sized_file("hist.dat", 64);
    log.record("clean", "delete", &f, 64, true).unwrap();

    let out = run_burrow(Some(home.path()), &["history", "--json"]);
    assert!(out.status.success(), "stderr: {}", stderr_str(&out));
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("valid history JSON");
    let entries = json.as_array().expect("history array");
    assert!(!entries.is_empty());
    assert_eq!(entries[0]["command"], "clean");
    assert_eq!(entries[0]["dry_run"], true);
}

#[test]
#[serial]
fn feature_cli_clean_respects_protected_ssh() {
    let home = TestHome::new();
    home.isolate_clean_from_system_paths();
    let ssh_dir = home.join(&[".ssh"]);
    fs::create_dir_all(&ssh_dir).unwrap();
    let key = home.join(&[".ssh", "id_rsa"]);
    fs::write(&key, "do-not-delete").unwrap();

    let out = run_burrow(Some(home.path()), &["clean", "--yes"]);
    assert!(out.status.success());
    assert!(key.exists(), ".ssh keys must never be removed by clean");
}

#[test]
#[serial]
fn feature_dir_size_matches_written_bytes() {
    let home = TestHome::new();
    home.write_sized_file("size-test/a.bin", 1_024);
    home.write_sized_file("size-test/b.bin", 2_048);
    let dir = home.join(&["size-test"]);
    let size = dir_size(&dir);
    assert_eq!(size, 3_072);
}
