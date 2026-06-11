use tree_sitter::Parser;

use crate::codegen::graph::{Edge, Symbol};
use crate::error::Result;

pub struct TypeScriptParser;

impl TypeScriptParser {
    pub fn parse_with(
        &self,
        _parser: &mut Parser,
        _source: &str,
        _file_path: &std::path::Path,
    ) -> Result<(Vec<Symbol>, Vec<Edge>)> {
        Ok((vec![], vec![]))
    }
}
