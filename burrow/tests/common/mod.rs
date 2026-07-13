//! Shared fixtures for Burrow integration / feature tests.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

/// Isolated HOME directory for tests. Restores env vars on drop.
pub struct TestHome {
    _dir: TempDir,
    old_home: Option<String>,
    old_no_oplog: Option<String>,
}

impl TestHome {
    /// Create a temp home and set `HOME` so Burrow reads/writes only inside it.
    pub fn new() -> Self {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/test-homes");
        std::fs::create_dir_all(&base).expect("test-homes dir");
        let dir = TempDir::new_in(&base).expect("temp home");
        let old_home = std::env::var("HOME").ok();
        let old_no_oplog = std::env::var("BURROW_NO_OPLOG").ok();
        std::env::set_var("HOME", dir.path());
        std::env::remove_var("BURROW_NO_OPLOG");

        Self {
            _dir: dir,
            old_home,
            old_no_oplog,
        }
    }

    pub fn path(&self) -> &Path {
        self._dir.path()
    }

    pub fn join(&self, parts: &[&str]) -> PathBuf {
        parts.iter().fold(self.path().to_path_buf(), |acc, p| acc.join(p))
    }

    /// Write a file with `size` bytes of payload under `relative`.
    pub fn write_sized_file(&self, relative: &str, size: usize) -> PathBuf {
        let path = self.join(&relative.split('/').collect::<Vec<_>>());
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        let mut file = fs::File::create(&path).expect("create file");
        let chunk = "x".repeat(8192);
        let mut written = 0usize;
        while written < size {
            let n = (size - written).min(chunk.len());
            file.write_all(&chunk.as_bytes()[..n]).expect("write");
            written += n;
        }
        path
    }

    /// Create a mock project tree with a build artifact directory.
    pub fn seed_project_with_artifact(&self, project: &str, artifact: &str, file_size: usize) {
        let artifact_path = format!("projects/{project}/{artifact}");
        self.write_sized_file(&format!("{artifact_path}/data.bin"), file_size);
    }

    /// Create user cache content discoverable by `scan_clean_targets`.
    pub fn seed_user_cache(&self, file_size: usize) -> PathBuf {
        self.write_sized_file(".cache/burrow-test/cache.dat", file_size)
    }

    /// Create a fake installer in Downloads.
    pub fn seed_installer(&self, name: &str, size: usize) -> PathBuf {
        self.write_sized_file(&format!("Downloads/{name}"), size)
    }

    /// Write burrow config.json under ~/.config/burrow/.
    pub fn write_config(&self, json: &str) {
        let config_dir = self.join(&[".config", "burrow"]);
        fs::create_dir_all(&config_dir).expect("config dir");
        fs::write(config_dir.join("config.json"), json).expect("write config");
    }

    /// Prevent `burrow clean` from touching system paths (e.g. `/tmp`) during tests.
    pub fn isolate_clean_from_system_paths(&self) {
        self.write_config(
            r#"{
  "clean_whitelist": [
    "/tmp",
    "/var/cache",
    "/var/log"
  ]
}"#,
        );
    }
}

impl Drop for TestHome {
    fn drop(&mut self) {
        match &self.old_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
        match &self.old_no_oplog {
            Some(v) => std::env::set_var("BURROW_NO_OPLOG", v),
            None => std::env::remove_var("BURROW_NO_OPLOG"),
        }
    }
}

/// Path to the `burrow` binary under test.
pub fn burrow_bin() -> PathBuf {
    if let Ok(path) = std::env::var("CARGO_BIN_EXE_burrow") {
        let p = PathBuf::from(&path);
        if p.exists() {
            return p;
        }
    }
    // Fallback for environments where CARGO_BIN_EXE_* is unset at runtime.
    let debug = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target/debug/burrow");
    if debug.exists() {
        return debug;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target/release/burrow")
}

/// Run the burrow CLI with optional HOME override and return full output.
pub fn run_burrow(home: Option<&Path>, args: &[&str]) -> std::process::Output {
    let mut cmd = std::process::Command::new(burrow_bin());
    if let Some(h) = home {
        cmd.env("HOME", h);
        cmd.env_remove("BURROW_NO_OPLOG");
    }
    cmd.args(args).output().expect("spawn burrow")
}

pub fn stdout_str(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub fn stderr_str(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}
