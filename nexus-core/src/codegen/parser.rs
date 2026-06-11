use std::path::Path;

use tree_sitter::Parser as TsParser;

use crate::codegen::graph::{Edge, Symbol};
use crate::codegen::languages::{go, python, rust, typescript};
use crate::error::NexusError;

/// Orchestrates tree-sitter parsing across supported languages.
#[derive(Default)]
pub struct CodeParser {
    parser: TsParser,
}

impl CodeParser {
    /// Create a new parser.
    pub fn new() -> Self {
        Self::default()
    }

    /// Auto-detect language from file extension and parse.
    pub fn parse_file(&mut self, file_path: &Path, source: &str) -> Result<(Vec<Symbol>, Vec<Edge>), NexusError> {
        let ext = file_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");

        match ext {
            "rs" => {
                self.parser.set_language(&tree_sitter_rust::LANGUAGE.into()).map_err(|e| {
                    NexusError::CodeGraph(format!("set language: {}", e))
                })?;
                let rust_parser = rust::RustParser;
                rust_parser.parse_with(&mut self.parser, source, file_path)
            }
            "ts" | "tsx" => {
                self.parser.set_language(&tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()).map_err(|e| {
                    NexusError::CodeGraph(format!("set language: {}", e))
                })?;
                let ts_parser = typescript::TypeScriptParser;
                ts_parser.parse_with(&mut self.parser, source, file_path)
            }
            "js" | "jsx" | "mjs" => {
                self.parser.set_language(&tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()).map_err(|e| {
                    NexusError::CodeGraph(format!("set language: {}", e))
                })?;
                let ts_parser = typescript::TypeScriptParser;
                ts_parser.parse_with(&mut self.parser, source, file_path)
            }
            "py" => {
                self.parser.set_language(&tree_sitter_python::LANGUAGE.into()).map_err(|e| {
                    NexusError::CodeGraph(format!("set language: {}", e))
                })?;
                let py_parser = python::PythonParser;
                py_parser.parse_with(&mut self.parser, source, file_path)
            }
            "go" => {
                self.parser.set_language(&tree_sitter_go::LANGUAGE.into()).map_err(|e| {
                    NexusError::CodeGraph(format!("set language: {}", e))
                })?;
                let go_parser = go::GoParser;
                go_parser.parse_with(&mut self.parser, source, file_path)
            }
            _ => Ok((vec![], vec![])),
        }
    }
}
