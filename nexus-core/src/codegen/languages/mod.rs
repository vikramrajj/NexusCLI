pub mod go;
pub mod python;
pub mod rust;
pub mod typescript;

use tree_sitter::Parser;

use crate::codegen::graph::{Edge, Symbol};
use crate::error::Result;

/// Trait implemented by each language parser.
pub trait LanguageParser {
    /// Parse source code into a list of symbols and edges using the given parser.
    fn parse_with(
        &self,
        parser: &mut Parser,
        source: &str,
        file_path: &std::path::Path,
    ) -> Result<(Vec<Symbol>, Vec<Edge>)>;
}
