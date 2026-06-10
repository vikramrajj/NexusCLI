mod common;

use common::create_mock_tree;
use nexus_core::engine::walker::{FileWalker, WalkConfig};
use std::fs;
use tempfile::TempDir;

fn setup_deep_tree() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    create_mock_tree(
        dir.path(),
        &[
            ".git/",
            ".git/HEAD",
            ".hidden_notes.txt",
            "src/",
            "src/main.rs",
            "src/lib.rs",
            "docs/",
            "docs/readme.md",
            "Cargo.toml",
            ".env",
        ],
    );
    dir
}

#[tokio::test]
async fn search_finds_hidden_file_when_include_hidden_true() {
    let dir = setup_deep_tree();
    let config = WalkConfig {
        include_hidden: true,
        ..Default::default()
    };
    let walker = FileWalker::new(dir.path()).with_config(config);
    let results = walker.search(".hidden").await.unwrap();

    let names: Vec<&str> = results
        .iter()
        .map(|e| e.relative_path.to_str().unwrap())
        .collect();

    assert!(
        names.contains(&".hidden_notes.txt"),
        "expected .hidden_notes.txt in results, got: {:?}",
        names
    );
}

#[tokio::test]
async fn search_excludes_git_directory() {
    let dir = setup_deep_tree();
    let config = WalkConfig {
        include_hidden: true,
        ..Default::default()
    };
    let walker = FileWalker::new(dir.path()).with_config(config);
    let results = walker.walk().await.unwrap();

    let has_git = results
        .iter()
        .any(|e| e.relative_path.starts_with(".git"));
    assert!(!has_git, "walk should not include .git entries");
}

#[tokio::test]
async fn permission_denied_returns_error() {
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked_dir");
    fs::create_dir(&locked).unwrap();

    // Set permissions to 000
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();

    // Walk from within the locked dir itself
    let walker = FileWalker::new(&locked);
    let result = walker.walk().await;

    // Restore permissions so tempdir cleanup doesn't fail
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).ok();

    assert!(
        result.is_err(),
        "expected PermissionDenied error for 000 dir"
    );
}

#[tokio::test]
async fn metadata_inspection_returns_correct_values() {
    let dir = tempfile::tempdir().unwrap();
    let file_path = dir.path().join("test_file.txt");
    fs::write(&file_path, "Hello, Nexus!").unwrap();

    let walker = FileWalker::new(dir.path());
    let meta = walker.inspect(&file_path).await.unwrap();

    let expected = fs::metadata(&file_path).unwrap();
    assert_eq!(meta.size, expected.len());
    assert!(!meta.is_dir);
    assert!(!meta.is_symlink);
}

#[tokio::test]
async fn walk_respects_max_depth() {
    let dir = tempfile::tempdir().unwrap();
    create_mock_tree(
        dir.path(),
        &[
            "a/",
            "a/b/",
            "a/b/c/",
            "a/b/c/deep.txt",
            "top.txt",
        ],
    );

    let config = WalkConfig {
        max_depth: 2,
        ..Default::default()
    };
    let walker = FileWalker::new(dir.path()).with_config(config);
    let results = walker.walk().await.unwrap();

    let max_depth = results.iter().map(|e| e.depth).max().unwrap_or(0);
    assert!(max_depth <= 2, "max depth exceeded: {}", max_depth);
}
