mod common;

use std::path::Path;
use std::time::{Duration, SystemTime};

use nexus_core::engine::ranking::{RankingEngine, ScoreEntry};

fn now() -> SystemTime {
    SystemTime::now()
}

fn hours_ago(h: u64) -> SystemTime {
    now() - Duration::from_secs(h * 3600)
}

#[test]
fn test_score_entry_serialization() {
    let entry = ScoreEntry {
        path: Path::new("src/main.rs").to_path_buf(),
        frequency: 42,
        last_accessed: now(),
        score: 42.0,
    };

    let json = serde_json::to_string(&entry).unwrap();
    let parsed: ScoreEntry = serde_json::from_str(&json).unwrap();

    assert_eq!(parsed.path, entry.path);
    assert_eq!(parsed.frequency, 42);
    assert_eq!(parsed.score, 42.0);
}

#[test]
fn test_frecency_score_calculation() {
    // Just accessed → score = frequency × 1/(1+0) = frequency
    let score_now = RankingEngine::compute_score(10, now(), now());
    assert!((score_now - 10.0).abs() < 0.001);

    // 1 hour ago → score = 10 × 1/(1+1) = 5
    let score_1h = RankingEngine::compute_score(10, hours_ago(1), now());
    assert!((score_1h - 5.0).abs() < 0.001);

    // 9 hours ago → score = 10 × 1/(1+9) = 1
    let score_9h = RankingEngine::compute_score(10, hours_ago(9), now());
    assert!((score_9h - 1.0).abs() < 0.001);

    // 0 frequency → score = 0 regardless of time
    let score_zero = RankingEngine::compute_score(0, hours_ago(5), now());
    assert!((score_zero - 0.0).abs() < 0.001);

    // High frequency + recent = high score
    let high = RankingEngine::compute_score(100, hours_ago(0), now());
    assert!((high - 100.0).abs() < 0.001);
}

#[test]
fn test_record_access_increments_frequency() {
    let mut engine = RankingEngine::new(10);
    let path = Path::new("src/auth.rs");

    engine.record_access(path);
    assert_eq!(engine.get_score(path), Some(1.0));

    engine.record_access(path);
    assert_eq!(engine.get_score(path), Some(2.0));

    engine.record_access(path);
    assert_eq!(engine.get_score(path), Some(3.0));
}

#[test]
fn test_ranking_engine_sorts_by_score_descending() {
    let mut engine = RankingEngine::new(100);

    // auth.rs accessed 10 times
    for _ in 0..10 {
        engine.record_access(Path::new("src/auth.rs"));
    }
    // main.rs accessed 3 times
    for _ in 0..3 {
        engine.record_access(Path::new("src/main.rs"));
    }
    // lib.rs accessed 7 times
    for _ in 0..7 {
        engine.record_access(Path::new("src/lib.rs"));
    }

    let hot = engine.hot_files(10);
    assert_eq!(hot.len(), 3);
    assert_eq!(hot[0].path, Path::new("src/auth.rs")); // 10
    assert_eq!(hot[1].path, Path::new("src/lib.rs")); // 7
    assert_eq!(hot[2].path, Path::new("src/main.rs")); // 3
}

#[test]
fn test_ranking_engine_decays_over_time() {
    // Both accessed same number of times, but at different times
    let score_old = RankingEngine::compute_score(5, hours_ago(24), now()); // 5/(1+24) = 0.2
    let score_new = RankingEngine::compute_score(5, hours_ago(0), now()); // 5/(1+0) = 5.0

    assert!(score_new > score_old);
    assert!((score_old - 0.2).abs() < 0.1);
    assert!((score_new - 5.0).abs() < 0.001);
}

#[test]
fn test_hot_files_limit() {
    let mut engine = RankingEngine::new(100);
    let files = &[
        "a.rs", "b.rs", "c.rs", "d.rs", "e.rs", "f.rs", "g.rs",
    ];

    for (i, file) in files.iter().enumerate() {
        for _ in 0..(i + 1) {
            engine.record_access(Path::new(file));
        }
    }

    // Ask for top 3 — should get g, f, e (most accessed)
    let hot = engine.hot_files(3);
    assert_eq!(hot.len(), 3);
    assert_eq!(hot[0].path, Path::new("g.rs")); // 7 accesses
    assert_eq!(hot[1].path, Path::new("f.rs")); // 6
    assert_eq!(hot[2].path, Path::new("e.rs")); // 5
}

#[test]
fn test_empty_store_returns_no_hot_files() {
    let engine = RankingEngine::new(100);
    let hot = engine.hot_files(5);
    assert!(hot.is_empty());
}

#[test]
fn test_get_score_returns_none_for_unknown_path() {
    let engine = RankingEngine::new(100);
    assert_eq!(engine.get_score(Path::new("unknown.rs")), None);
}

#[test]
fn test_scores_persist_and_load() {
    let dir = tempfile::tempdir().unwrap();
    let store_path = dir.path().join("scores.json");

    // Save
    {
        let mut engine = RankingEngine::new(100);
        engine.record_access(Path::new("src/auth.rs"));
        engine.record_access(Path::new("src/auth.rs"));
        engine.record_access(Path::new("src/main.rs"));
        engine.save(&store_path).unwrap();
    }

    // Load
    let loaded = RankingEngine::load(&store_path).unwrap();
    assert_eq!(loaded.get_score(Path::new("src/auth.rs")), Some(2.0));
    assert_eq!(loaded.get_score(Path::new("src/main.rs")), Some(1.0));
    assert_eq!(loaded.get_score(Path::new("nonexistent.rs")), None);
}

#[test]
fn test_scores_truncate_to_max() {
    let dir = tempfile::tempdir().unwrap();
    let store_path = dir.path().join("scores.json");

    {
        let mut engine = RankingEngine::new(3);
        engine.record_access(Path::new("a.rs"));
        engine.record_access(Path::new("b.rs"));
        engine.record_access(Path::new("c.rs"));
        engine.record_access(Path::new("d.rs")); // should evict oldest (a.rs)
        engine.save(&store_path).unwrap();
    }

    let loaded = RankingEngine::load(&store_path).unwrap();
    let hot = loaded.hot_files(10);
    assert_eq!(hot.len(), 3, "max_entries=3 should cap at 3");
    // a.rs should be evicted since it was the first and least recently touched
    let paths: Vec<&str> = hot.iter().map(|e| e.path.to_str().unwrap()).collect();
    assert!(!paths.contains(&"a.rs"), "a.rs should be evicted");
}

#[test]
fn test_load_nonexistent_file_returns_empty() {
    let engine = RankingEngine::load(Path::new("/tmp/does_not_exist_nexus.json")).unwrap();
    assert!(engine.hot_files(10).is_empty());
}

#[test]
fn test_multiple_access_same_file_doesnt_duplicate() {
    let mut engine = RankingEngine::new(100);

    engine.record_access(Path::new("src/lib.rs"));
    engine.record_access(Path::new("src/lib.rs"));
    engine.record_access(Path::new("src/lib.rs"));

    let hot = engine.hot_files(10);
    assert_eq!(hot.len(), 1);
    assert_eq!(hot[0].frequency, 3);
}
