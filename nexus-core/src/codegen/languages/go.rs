use std::path::Path;

use tree_sitter::{Node, Parser};

use crate::codegen::graph::{Edge, EdgeKind, Language, Symbol, SymbolKind, Visibility};
use crate::error::{NexusError, Result};

pub struct GoParser;

impl GoParser {
    pub fn parse_with(
        &self,
        parser: &mut Parser,
        source: &str,
        file_path: &Path,
    ) -> Result<(Vec<Symbol>, Vec<Edge>)> {
        let tree = parser
            .parse(source, None)
            .ok_or_else(|| NexusError::CodeGraph("failed to parse Go".into()))?;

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
            "function_declaration" => {
                let name = self.extract_function(node, source, file_path, symbols, None);
                self.walk_children(node, source, file_path, symbols, edges, name);
            }
            "method_declaration" => {
                let name = self.extract_method(node, source, file_path, symbols);
                self.walk_children(node, source, file_path, symbols, edges, name);
            }
            "type_declaration" => {
                self.extract_type(node, source, file_path, symbols);
                self.walk_children(node, source, file_path, symbols, edges, parent_name);
            }
            "call_expression" => {
                self.extract_call(node, source, file_path, edges);
                self.walk_children(node, source, file_path, symbols, edges, parent_name);
            }
            "import_declaration" => {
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
        _parent_name: Option<String>,
    ) -> Option<String> {
        let name = node
            .child_by_field_name("name")
            .map(|n| n.utf8_text(source.as_bytes()).unwrap().to_string())
            .unwrap_or_else(|| "anonymous".to_string());

        let range = node.range();
        let fn_source = node.utf8_text(source.as_bytes()).unwrap().to_string();
        let signature = self.extract_signature(&node, source);
        let visibility = self.get_visibility(&node, source, &name);

        let result = name.clone();
        symbols.push(Symbol {
            id: None,
            name,
            kind: SymbolKind::Function,
            file_path: file_path.to_path_buf(),
            line_start: range.start_point.row,
            line_end: range.end_point.row,
            col_start: range.start_point.column,
            col_end: range.end_point.column,
            visibility,
            parent_name: None,
            signature,
            language: Language::Go,
            source: fn_source,
        });
        Some(result)
    }

    fn extract_method(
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

        // Extract receiver type name for parent_name
        let receiver = node
            .child_by_field_name("receiver")
            .and_then(|r| {
                // parameter_list → parameter_declaration → type
                for i in 0..r.named_child_count() {
                    if let Some(param) = r.named_child(i) {
                        if let Some(ptype) = param.child_by_field_name("type") {
                            let t = ptype.utf8_text(source.as_bytes()).unwrap();
                            // Strip * and package qualifiers
                            let clean = t.trim_start_matches('*').trim();
                            return Some(clean.to_string());
                        }
                    }
                }
                None
            });

        let range = node.range();
        let fn_source = node.utf8_text(source.as_bytes()).unwrap().to_string();
        let signature = self.extract_signature(&node, source);

        let result = name.clone();
        symbols.push(Symbol {
            id: None,
            name,
            kind: SymbolKind::Method,
            file_path: file_path.to_path_buf(),
            line_start: range.start_point.row,
            line_end: range.end_point.row,
            col_start: range.start_point.column,
            col_end: range.end_point.column,
            visibility: Visibility::Default,
            parent_name: receiver,
            signature,
            language: Language::Go,
            source: fn_source,
        });
        Some(result)
    }

    fn extract_type(&self, node: Node, source: &str, file_path: &Path, symbols: &mut Vec<Symbol>) {
        // type_declaration can contain multiple type specs
        for i in 0..node.named_child_count() {
            if let Some(child) = node.named_child(i) {
                if child.kind() == "type_spec" {
                    let name = child
                        .child_by_field_name("name")
                        .map(|n| n.utf8_text(source.as_bytes()).unwrap().to_string())
                        .unwrap_or_else(|| "anonymous".to_string());

                    let type_value = child.child_by_field_name("type");
                    let kind = match type_value.as_ref().map(|t| t.kind()) {
                        Some("struct_type") => SymbolKind::Struct,
                        Some("interface_type") => SymbolKind::Interface,
                        _ => SymbolKind::TypeAlias,
                    };

                    let range = child.range();
                    let type_source = child
                        .utf8_text(source.as_bytes())
                        .unwrap()
                        .to_string();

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
                        parent_name: None,
                        signature: String::new(),
                        language: Language::Go,
                        source: type_source,
                    });
                }
            }
        }
    }

    fn extract_call(&self, node: Node, source: &str, file_path: &Path, edges: &mut Vec<Edge>) {
        let caller = self.find_parent_function(node.parent(), source);

        if let Some(func_node) = node.child_by_field_name("function") {
            let callee_name = match func_node.kind() {
                "identifier" => func_node.utf8_text(source.as_bytes()).unwrap().to_string(),
                "selector_expression" => {
                    // pkg.Func() → extract the field name
                    func_node
                        .child_by_field_name("field")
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
            language: Language::Go,
            source: import_text,
        });
    }

    fn extract_signature(&self, node: &Node, source: &str) -> String {
        let full = node.utf8_text(source.as_bytes()).unwrap();
        if let Some(pos) = full.find('{') {
            full[..pos].trim().to_string()
        } else {
            full.trim().to_string()
        }
    }

    fn get_visibility(&self, _node: &Node, _source: &str, name: &str) -> Visibility {
        // In Go, exported names start with uppercase
        if name.chars().next().map(|c| c.is_uppercase()).unwrap_or(false) {
            Visibility::Public
        } else {
            Visibility::Private
        }
    }

    fn find_parent_function(&self, node: Option<Node>, source: &str) -> Option<String> {
        let mut current = node;
        while let Some(n) = current {
            if n.kind() == "function_declaration" || n.kind() == "method_declaration" {
                return n
                    .child_by_field_name("name")
                    .map(|name| name.utf8_text(source.as_bytes()).unwrap().to_string());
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

    fn parse_go(source: &str) -> (Vec<Symbol>, Vec<Edge>) {
        let mut parser = Parser::new();
        let go_lang = tree_sitter_go::LANGUAGE.into();
        parser.set_language(&go_lang).unwrap();
        let go_parser = GoParser;
        go_parser.parse_with(&mut parser, source, Path::new("test.go")).unwrap()
    }

    #[test]
    fn test_parse_function() {
        let src = "package main\n\nfunc greet(name string) string {\n    return \"Hello, \" + name\n}";
        let (symbols, _) = parse_go(src);
        let fns: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Function).collect();
        assert_eq!(fns.len(), 1);
        assert_eq!(fns[0].name, "greet");
        assert_eq!(fns[0].visibility, Visibility::Private);
        assert!(fns[0].signature.contains("name"));
    }

    #[test]
    fn test_parse_struct() {
        let src = "package main\n\ntype User struct {\n    Name string\n    Age  int\n}";
        let (symbols, _) = parse_go(src);
        let structs: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Struct).collect();
        assert_eq!(structs.len(), 1);
        assert_eq!(structs[0].name, "User");
    }

    #[test]
    fn test_parse_interface() {
        let src = "package main\n\ntype Reader interface {\n    Read(p []byte) (n int, err error)\n}";
        let (symbols, _) = parse_go(src);
        let ifaces: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Interface).collect();
        assert_eq!(ifaces.len(), 1);
        assert_eq!(ifaces[0].name, "Reader");
    }

    #[test]
    fn test_parse_method() {
        let src = r#"package main

type Counter struct { count int }

func (c *Counter) Increment() {
    c.count++
}
"#;
        let (symbols, _) = parse_go(src);
        let methods: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Method).collect();
        assert_eq!(methods.len(), 1);
        assert_eq!(methods[0].name, "Increment");
        assert_eq!(methods[0].parent_name.as_deref(), Some("Counter"));
    }

    #[test]
    fn test_parse_call_edges() {
        let src = r#"package main

func a() { b() }
func b() { c() }
func c() {}
"#;
        let (_, edges) = parse_go(src);
        let calls: Vec<&Edge> = edges.iter().filter(|e| e.kind == EdgeKind::Calls).collect();
        assert!(calls.len() >= 2, "expected >=2 calls, got {}", calls.len());
    }

    #[test]
    fn test_parse_imports() {
        let src = r#"package main

import "fmt"
import (
    "os"
    "strings"
)
"#;
        let (symbols, _) = parse_go(src);
        let imports: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Import).collect();
        assert_eq!(imports.len(), 2);
    }
}
