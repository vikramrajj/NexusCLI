/// Auto-suggestion system tests.
///
/// Tests fuzzy matching, path completion with gitignore filtering,
/// and persistent history operations.
mod common;

use nexus_core::suggest::completer::NexusCompleter;
use nexus_core::suggest::hinter::NexusHinter;
use nexus_core::suggest::history::PersistentHistory;
use std::fs;
use tempfile::TempDir;

fn seed_tree() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    common::create_mock_tree(
        dir.path(),
        &[
            "nexus",
            "next",
            "nothing",
            "net",
            "server.rs",
            "server.log",
            ".gitignore",
            "nested/",
            "nested/nexus_config.toml",
        ],
    );
    // .gitignore ignores *.log
    fs::write(dir.path().join(".gitignore"), "*.log\n").unwrap();
    dir
}

#[test]
fn partial_string_nex_returns_nexus_next() {
    let history = vec![
        "nexus".to_string(),
        "next".to_string(),
        "nothing".to_string(),
        "net".to_string(),
    ];

    let completer = NexusCompleter::from_history(&history);
    let suggestions = completer.suggest("nex");

    assert!(
        suggestions.contains(&"nexus".to_string()),
        "expected 'nexus' in suggestions: {:?}",
        suggestions
    );
    assert!(
        suggestions.contains(&"next".to_string()),
        "expected 'next' in suggestions: {:?}",
        suggestions
    );
    // "nothing" starts with "n" but "nex" shouldn't fuzzy-match "nothing" strongly
    // "net" also shouldn't match "nex" — it's two chars not three
    assert_eq!(suggestions.len(), 2, "expected exactly 2 matches");
}

#[test]
fn path_completion_excludes_gitignored() {
    let dir = seed_tree();
    let completer = NexusCompleter::from_dir(dir.path());
    let results = completer.complete_path("serv");

    let names: Vec<&str> = results.iter().map(|s| s.as_str()).collect();
    assert!(
        names.contains(&"server.rs"),
        "expected server.rs in path completions: {:?}",
        names
    );
    assert!(
        !names.contains(&"server.log"),
        "server.log should be excluded by .gitignore: {:?}",
        names
    );
}

#[test]
fn empty_query_returns_all_visible() {
    let dir = seed_tree();
    let completer = NexusCompleter::from_dir(dir.path());
    let results = completer.complete_path("");

    // Should include visible files but not gitignored ones
    let names: Vec<&str> = results.iter().map(|s| s.as_str()).collect();
    assert!(names.contains(&"nexus"));
    assert!(names.contains(&"server.rs"));
    assert!(!names.contains(&"server.log"));
    assert!(!names.contains(&".gitignore")); // hidden by default
}

#[test]
fn hinter_predicts_from_history() {
    let hinter = NexusHinter::from_history(&[
        "search Cargo.toml".to_string(),
        "inspect README.md".to_string(),
        "search src/main.rs".to_string(),
    ]);

    let hint = hinter.hint("search");
    assert_eq!(hint, Some("search src/main.rs".to_string()));

    let hint2 = hinter.hint("inspect");
    assert_eq!(hint2, Some("inspect README.md".to_string()));

    let hint3 = hinter.hint("unknown");
    assert!(hint3.is_none());
}

#[test]
fn history_persists_and_loads() {
    let dir = tempfile::tempdir().unwrap();
    let history_path = dir.path().join(".nexus_history");

    // Save
    {
        let mut hist = PersistentHistory::with_path(history_path.clone());
        hist.add("nexus explore".to_string());
        hist.add("nexus search foo".to_string());
        hist.save().unwrap();
    }

    // Load
    let loaded = PersistentHistory::load(history_path).unwrap();
    let entries: Vec<&str> = loaded.entries().iter().map(|s| s.as_str()).collect();
    assert_eq!(entries, vec!["nexus explore", "nexus search foo"]);
}

#[test]
fn history_respects_max_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".nexus_history");

    let mut hist = PersistentHistory::with_path(path.clone());
    for i in 0..150 {
        hist.add(format!("command-{}", i));
    }
    hist.save().unwrap();

    let loaded = PersistentHistory::load(path).unwrap();
    assert_eq!(loaded.entries().len(), 100, "should truncate to max_entries");
}
