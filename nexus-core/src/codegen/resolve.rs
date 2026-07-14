//! Symbol name resolution with same-file / import-aware / same-module preference.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A candidate symbol for name resolution.
#[derive(Debug, Clone)]
pub struct ResolveCandidate {
    pub id: u64,
    pub file_path: PathBuf,
}

/// Resolve a symbol name to an ID.
///
/// Preference order when multiple symbols share the name:
/// 1. Same file as the edge
/// 2. Import-aware match (module path from import hints; stronger than bare name stem)
/// 3. Same parent directory as the edge file
/// 4. Same top-level directory (e.g. both under `src/`)
/// 5. First candidate (stable fallback)
pub fn resolve_name(
    name_map: &HashMap<String, Vec<ResolveCandidate>>,
    name: &str,
    edge_file: Option<&Path>,
    import_hints: &[String],
) -> Option<u64> {
    let candidates = name_map.get(name)?;
    if candidates.is_empty() {
        return None;
    }
    if candidates.len() == 1 {
        return Some(candidates[0].id);
    }

    if let Some(edge_file) = edge_file {
        // 1. Same file — always strongest
        if let Some(c) = candidates.iter().find(|c| c.file_path == edge_file) {
            return Some(c.id);
        }

        // 2. Import-aware BEFORE same-parent so multi-file crates resolve correctly
        if !import_hints.is_empty() {
            if let Some(id) = best_import_match(candidates, name, import_hints) {
                return Some(id);
            }
        }

        // 3. Same parent directory
        if let Some(edge_parent) = edge_file.parent() {
            if let Some(c) = candidates
                .iter()
                .find(|c| c.file_path.parent() == Some(edge_parent))
            {
                return Some(c.id);
            }
        }

        // 4. Same top-level component (src/, lib/, ...)
        if let Some(top) = edge_file.components().next() {
            let top = top.as_os_str();
            if let Some(c) = candidates.iter().find(|c| {
                c.file_path
                    .components()
                    .next()
                    .map(|comp| comp.as_os_str() == top)
                    .unwrap_or(false)
            }) {
                return Some(c.id);
            }
        }
    } else if !import_hints.is_empty() {
        if let Some(id) = best_import_match(candidates, name, import_hints) {
            return Some(id);
        }
    }

    Some(candidates[0].id)
}

/// Pick the candidate with the strongest import path score, if any scores > 0.
fn best_import_match(
    candidates: &[ResolveCandidate],
    resolved_name: &str,
    import_hints: &[String],
) -> Option<u64> {
    let mut best: Option<(u64, i32)> = None;
    for c in candidates {
        let fp = c.file_path.to_string_lossy().to_lowercase();
        let score = import_hints
            .iter()
            .map(|hint| import_match_score(&fp, hint, resolved_name))
            .max()
            .unwrap_or(0);
        if score <= 0 {
            continue;
        }
        match best {
            None => best = Some((c.id, score)),
            Some((_, best_score)) if score > best_score => best = Some((c.id, score)),
            _ => {}
        }
    }
    best.map(|(id, _)| id)
}

/// Build import hints from import symbol names in a file.
///
/// Accepts names like `crate::mod::foo`, `std::path::Path`, `./utils`, `utils.helper`.
/// Also emits intermediate module segments (e.g. `pipeline` from `crate::pipeline::process`).
pub fn import_hints_from_names(
    import_names: impl IntoIterator<Item = impl AsRef<str>>,
) -> Vec<String> {
    let mut hints = Vec::new();
    for name in import_names {
        let n = name.as_ref();
        if n.is_empty() {
            continue;
        }
        hints.push(n.to_string());
        let segments: Vec<&str> = n
            .split(&[':', '/', '.', '\\'][..])
            .filter(|s| {
                !s.is_empty()
                    && *s != "crate"
                    && *s != "super"
                    && *s != "self"
                    && *s != "std"
            })
            .collect();
        for seg in &segments {
            hints.push((*seg).to_string());
        }
        // Full module path without final symbol, if multi-segment
        if segments.len() >= 2 {
            let module_path = segments[..segments.len() - 1].join("::");
            hints.push(module_path);
            hints.push(segments[..segments.len() - 1].join("/"));
        }
    }
    hints
}

/// Score how well a file path matches an import hint for resolving `resolved_name`.
///
/// Higher is better. Module-path matches beat bare symbol-stem matches so that
/// `crate::pipeline::process` prefers `pipeline.rs` over `vendor/process.rs`.
pub fn import_match_score(file_path_lower: &str, hint: &str, resolved_name: &str) -> i32 {
    let hint_lower = hint.to_lowercase();
    let resolved_lower = resolved_name.to_lowercase();

    let segments: Vec<&str> = hint_lower
        .split(&[':', '/', '.', '\\'][..])
        .filter(|s| {
            !s.is_empty()
                && *s != "crate"
                && *s != "super"
                && *s != "self"
                && *s != "std"
        })
        .collect();

    if segments.is_empty() {
        return if file_path_lower.contains(&hint_lower) {
            10
        } else {
            0
        };
    }

    // Module segments: drop trailing segment when it is the symbol being resolved.
    let module_segments: &[&str] =
        if segments.len() >= 2 && segments[segments.len() - 1] == resolved_lower.as_str() {
            &segments[..segments.len() - 1]
        } else if segments.len() == 1 && segments[0] == resolved_lower.as_str() {
            // Hint is only the symbol name — weak signal
            &[]
        } else {
            &segments
        };

    let mut score = 0i32;

    if !module_segments.is_empty() {
        let joined = module_segments.join("/");
        let last_mod = module_segments[module_segments.len() - 1];

        // Strong: file is the module file (pipeline.rs, pipeline/mod.rs, pipeline/process.rs)
        if file_stem_equals(file_path_lower, last_mod)
            || file_path_lower.contains(&format!("/{joined}.rs"))
            || file_path_lower.contains(&format!("/{joined}.ts"))
            || file_path_lower.contains(&format!("/{joined}.py"))
            || file_path_lower.contains(&format!("/{joined}.go"))
            || file_path_lower.ends_with(&format!("{joined}.rs"))
            || file_path_lower.ends_with(&format!("{joined}/mod.rs"))
            || file_path_lower.contains(&format!("/{joined}/"))
        {
            score = score.max(100);
        } else if file_path_lower.contains(&joined) {
            score = score.max(80);
        } else if file_path_lower.contains(last_mod)
            && !file_stem_equals(file_path_lower, &resolved_lower)
        {
            // Module name appears but not as a weak process.rs collision
            score = score.max(60);
        }
    }

    // Weak: file stem equals the resolved symbol name only (process.rs).
    // Do not let this beat a module match.
    if file_stem_equals(file_path_lower, &resolved_lower) {
        score = score.max(10);
    }

    score
}

fn file_stem_equals(file_path_lower: &str, stem: &str) -> bool {
    // Match .../stem.rs, stem.rs, .../stem/mod.rs
    let with_slash = format!("/{stem}.");
    let at_start = format!("{stem}.");
    let mod_rs = format!("/{stem}/mod.");
    file_path_lower.contains(&with_slash)
        || file_path_lower.starts_with(&at_start)
        || file_path_lower.contains(&mod_rs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(entries: Vec<(&str, u64, &str)>) -> HashMap<String, Vec<ResolveCandidate>> {
        let mut m: HashMap<String, Vec<ResolveCandidate>> = HashMap::new();
        for (name, id, path) in entries {
            m.entry(name.to_string()).or_default().push(ResolveCandidate {
                id,
                file_path: PathBuf::from(path),
            });
        }
        m
    }

    #[test]
    fn prefers_same_file() {
        let m = map(vec![
            ("helper", 1, "src/a.rs"),
            ("helper", 2, "src/b.rs"),
        ]);
        let id = resolve_name(&m, "helper", Some(Path::new("src/b.rs")), &[]).unwrap();
        assert_eq!(id, 2);
    }

    #[test]
    fn prefers_same_parent_dir_when_no_import() {
        let m = map(vec![
            ("helper", 1, "other/helper.rs"),
            ("helper", 2, "src/util.rs"),
        ]);
        let id = resolve_name(&m, "helper", Some(Path::new("src/main.rs")), &[]).unwrap();
        assert_eq!(id, 2);
    }

    /// Skeptic fixture: edge in apps/, candidates in vendor/ and src/ — only import can pick.
    #[test]
    fn prefers_import_hint_over_vendor_process_stem() {
        let m = map(vec![
            ("process", 1, "vendor/process.rs"),
            ("process", 2, "src/pipeline.rs"),
        ]);
        let hints = import_hints_from_names(["crate::pipeline::process"]);
        let id = resolve_name(
            &m,
            "process",
            Some(Path::new("apps/main.rs")),
            &hints,
        )
        .unwrap();
        assert_eq!(
            id, 2,
            "crate::pipeline::process must resolve to pipeline.rs not vendor/process.rs"
        );
    }

    #[test]
    fn import_beats_same_parent_when_hints_point_elsewhere() {
        // Same-parent would pick vendor/util.rs (same dir as edge); import says pipeline.
        let m = map(vec![
            ("process", 1, "apps/util.rs"),
            ("process", 2, "libs/pipeline.rs"),
        ]);
        let hints = import_hints_from_names(["crate::pipeline::process"]);
        let id = resolve_name(
            &m,
            "process",
            Some(Path::new("apps/main.rs")),
            &hints,
        )
        .unwrap();
        assert_eq!(id, 2);
    }

    #[test]
    fn module_score_prefers_pipeline_over_process_stem() {
        let s_vendor = import_match_score(
            "vendor/process.rs",
            "crate::pipeline::process",
            "process",
        );
        let s_pipe = import_match_score(
            "src/pipeline.rs",
            "crate::pipeline::process",
            "process",
        );
        assert!(
            s_pipe > s_vendor,
            "pipeline score {} must beat vendor process stem {}",
            s_pipe,
            s_vendor
        );
        assert!(s_pipe >= 60);
    }

    #[test]
    fn single_candidate() {
        let m = map(vec![("only", 9, "a.rs")]);
        assert_eq!(
            resolve_name(&m, "only", Some(Path::new("b.rs")), &[]),
            Some(9)
        );
    }
}
