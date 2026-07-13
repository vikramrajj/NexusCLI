use std::path::Path;

use tree_sitter::{Node, Parser};

use crate::codegen::graph::{Edge, EdgeKind, Language, Symbol, SymbolKind, Visibility};
use crate::error::{NexusError, Result};

pub struct PythonParser;

impl PythonParser {
    pub fn parse_with(
        &self,
        parser: &mut Parser,
        source: &str,
        file_path: &Path,
    ) -> Result<(Vec<Symbol>, Vec<Edge>)> {
        let tree = parser
            .parse(source, None)
            .ok_or_else(|| NexusError::CodeGraph("failed to parse Python".into()))?;

        let root = tree.root_node();
        let mut symbols = Vec::new();
        let mut edges = Vec::new();

        self.walk_node(root, source, file_path, &mut symbols, &mut edges, None);

        Ok((symbols, edges))
    }

    fn walk_node(
        &self,
        node: Node,
        source: &str,
        file_path: &Path,
        symbols: &mut Vec<Symbol>,
        edges: &mut Vec<Edge>,
        parent_name: Option<String>,
    ) {
        match node.kind() {
            "function_definition" => {
                let name = self.extract_function(node, source, file_path, symbols, parent_name.clone());
                self.walk_children(node, source, file_path, symbols, edges, name);
            }
            "class_definition" => {
                let name = self.extract_class(node, source, file_path, symbols);
                self.walk_children(node, source, file_path, symbols, edges, name);
            }
            "call" => {
                self.extract_call(node, source, file_path, edges);
                self.walk_children(node, source, file_path, symbols, edges, parent_name);
            }
            "import_statement" | "import_from_statement" => {
                self.extract_import(node, source, file_path, symbols);
            }
            _ => {
                self.walk_children(node, source, file_path, symbols, edges, parent_name);
            }
        }
    }

    fn walk_children(
        &self,
        node: Node,
        source: &str,
        file_path: &Path,
        symbols: &mut Vec<Symbol>,
        edges: &mut Vec<Edge>,
        parent_name: Option<String>,
    ) {
        for i in 0..node.child_count() {
            if let Some(child) = node.child(i) {
                self.walk_node(child, source, file_path, symbols, edges, parent_name.clone());
            }
        }
    }

    fn extract_function(
        &self,
        node: Node,
        source: &str,
        file_path: &Path,
        symbols: &mut Vec<Symbol>,
        parent_name: Option<String>,
    ) -> Option<String> {
        let name = node
            .child_by_field_name("name")
            .map(|n| n.utf8_text(source.as_bytes()).unwrap().to_string())
            .unwrap_or_else(|| "anonymous".to_string());

        let range = node.range();
        let fn_source = node.utf8_text(source.as_bytes()).unwrap().to_string();
        let signature = self.extract_signature(&node, source);

        let kind = if parent_name.is_some() {
            SymbolKind::Method
        } else {
            SymbolKind::Function
        };

        let result = name.clone();
        symbols.push(Symbol {
            id: None,
            name,
            kind,
            file_path: file_path.to_path_buf(),
            line_start: range.start_point.row,
            line_end: range.end_point.row,
            col_start: range.start_point.column,
            col_end: range.end_point.column,
            visibility: Visibility::Default,
            parent_name,
            signature,
            language: Language::Python,
            source: fn_source,
        });
        Some(result)
    }

    fn extract_class(
        &self,
        node: Node,
        source: &str,
        file_path: &Path,
        symbols: &mut Vec<Symbol>,
    ) -> Option<String> {
        let name = node
            .child_by_field_name("name")
            .map(|n| n.utf8_text(source.as_bytes()).unwrap().to_string())
            .unwrap_or_else(|| "anonymous".to_string());

        let range = node.range();
        let cls_source = node.utf8_text(source.as_bytes()).unwrap().to_string();

        // Check for superclasses (inheritance)
        if let Some(args) = node.child_by_field_name("superclasses") {
            if let Some(arg_list) = args.child_by_field_name("arguments") {
                for i in 0..arg_list.named_child_count() {
                    if let Some(arg) = arg_list.named_child(i) {
                        let parent = arg.utf8_text(source.as_bytes()).unwrap().to_string();
                        symbols.push(Symbol {
                            id: None,
                            name: parent.clone(),
                            kind: SymbolKind::Class,
                            file_path: file_path.to_path_buf(),
                            line_start: range.start_point.row,
                            line_end: range.start_point.row,
                            col_start: range.start_point.column,
                            col_end: range.end_point.column,
                            visibility: Visibility::Default,
                            parent_name: None,
                            signature: String::new(),
                            language: Language::Python,
                            source: String::new(),
                        });
                    }
                }
            }
        }

        let result = name.clone();
        symbols.push(Symbol {
            id: None,
            name,
            kind: SymbolKind::Class,
            file_path: file_path.to_path_buf(),
            line_start: range.start_point.row,
            line_end: range.end_point.row,
            col_start: range.start_point.column,
            col_end: range.end_point.column,
            visibility: Visibility::Default,
            parent_name: None,
            signature: String::new(),
            language: Language::Python,
            source: cls_source,
        });
        Some(result)
    }

    fn extract_call(&self, node: Node, source: &str, file_path: &Path, edges: &mut Vec<Edge>) {
        let caller = self.find_parent_function(node.parent(), source);

        if let Some(func_node) = node.child_by_field_name("function") {
            let callee_name = match func_node.kind() {
                "identifier" => func_node.utf8_text(source.as_bytes()).unwrap().to_string(),
                "attribute" => {
                    // obj.method() → extract the attribute name
                    func_node
                        .child_by_field_name("attribute")
                        .map(|n| n.utf8_text(source.as_bytes()).unwrap().to_string())
                        .unwrap_or_else(|| "?".to_string())
                }
                _ => return,
            };

            if let Some(caller_name) = caller {
                edges.push(Edge {
                    id: None,
                    source_id: None,
                    target_id: None,
                    source_name: caller_name,
                    target_name: callee_name,
                    kind: EdgeKind::Calls,
                    file_path: Some(file_path.to_path_buf()),
                });
            }
        }
    }

    fn extract_import(&self, node: Node, source: &str, file_path: &Path, symbols: &mut Vec<Symbol>) {
        let import_text = node.utf8_text(source.as_bytes()).unwrap().to_string();
        let range = node.range();

        symbols.push(Symbol {
            id: None,
            name: import_text.clone(),
            kind: SymbolKind::Import,
            file_path: file_path.to_path_buf(),
            line_start: range.start_point.row,
            line_end: range.end_point.row,
            col_start: range.start_point.column,
            col_end: range.end_point.column,
            visibility: Visibility::Default,
            parent_name: None,
            signature: String::new(),
            language: Language::Python,
            source: import_text,
        });
    }

    fn extract_signature(&self, node: &Node, source: &str) -> String {
        let full = node.utf8_text(source.as_bytes()).unwrap();
        if let Some(pos) = full.find(':') {
            // def foo(args) -> Type: or def foo(args):
            let colon = full[..pos].rfind(':').unwrap_or(pos);
            full[..colon].trim().to_string()
        } else {
            full.trim().to_string()
        }
    }

    fn find_parent_function(&self, node: Option<Node>, source: &str) -> Option<String> {
        let mut current = node;
        while let Some(n) = current {
            if n.kind() == "function_definition" {
                return n
                    .child_by_field_name("name")
                    .map(|name| name.utf8_text(source.as_bytes()).unwrap().to_string());
            }
            if n.kind() == "class_definition" {
                return n
                    .child_by_field_name("name")
                    .map(|t| t.utf8_text(source.as_bytes()).unwrap().to_string());
            }
            current = n.parent();
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn parse_python(source: &str) -> (Vec<Symbol>, Vec<Edge>) {
        let mut parser = Parser::new();
        let py_lang = tree_sitter_python::LANGUAGE.into();
        parser.set_language(&py_lang).unwrap();
        let py_parser = PythonParser;
        py_parser.parse_with(&mut parser, source, Path::new("test.py")).unwrap()
    }

    #[test]
    fn test_parse_function() {
        let src = "def greet(name: str) -> str:\n    return f'Hello, {name}'";
        let (symbols, _) = parse_python(src);
        let fns: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Function).collect();
        assert_eq!(fns.len(), 1);
        assert_eq!(fns[0].name, "greet");
        assert!(fns[0].signature.contains("name"));
    }

    #[test]
    fn test_parse_class_with_methods() {
        let src = r#"
class Counter:
    def __init__(self):
        self.count = 0
    def increment(self):
        self.count += 1
    def get(self):
        return self.count
"#;
        let (symbols, _) = parse_python(src);
        let classes: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Class).collect();
        let methods: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Method).collect();
        assert_eq!(classes.len(), 1);
        assert_eq!(classes[0].name, "Counter");
        assert_eq!(methods.len(), 3);
    }

    #[test]
    fn test_parse_call_edges() {
        let src = r#"
def a():
    b()

def b():
    c()

def c():
    pass
"#;
        let (_, edges) = parse_python(src);
        let calls: Vec<&Edge> = edges.iter().filter(|e| e.kind == EdgeKind::Calls).collect();
        assert!(calls.len() >= 2, "expected >=2 calls, got {}", calls.len());
    }

    #[test]
    fn test_parse_imports() {
        let src = "import os\nfrom collections import defaultdict";
        let (symbols, _) = parse_python(src);
        let imports: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Import).collect();
        assert_eq!(imports.len(), 2);
    }
}
