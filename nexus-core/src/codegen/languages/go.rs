use tree_sitter::Parser;

use crate::codegen::graph::{Edge, Symbol};
use crate::error::Result;

pub struct GoParser;

impl GoParser {
    pub fn parse_with(
        &self,
        _parser: &mut Parser,
        _source: &str,
        _file_path: &std::path::Path,
    ) -> Result<(Vec<Symbol>, Vec<Edge>)> {
        Ok((vec![], vec![]))
    }
}
