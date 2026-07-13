use std::path::Path;

use tree_sitter::{Node, Parser};

use crate::codegen::graph::{Edge, EdgeKind, Symbol, SymbolKind, Visibility};
use crate::error::{NexusError, Result};

pub struct RustParser;

impl RustParser {
    pub fn parse_with(
        &self,
        parser: &mut Parser,
        source: &str,
        file_path: &Path,
    ) -> Result<(Vec<Symbol>, Vec<Edge>)> {
        let tree = parser
            .parse(source, None)
            .ok_or_else(|| NexusError::CodeGraph("failed to parse".into()))?;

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
            "function_item" => {
                let fn_name = self.extract_function(node, source, file_path, symbols, parent_name.clone());
                self.walk_children(node, source, file_path, symbols, edges, fn_name);
            }
            "struct_item" => {
                self.extract_struct(node, source, file_path, symbols);
                self.walk_children(node, source, file_path, symbols, edges, parent_name);
            }
            "impl_item" => {
                let type_name = self.extract_impl(node, source, file_path, symbols, edges);
                self.walk_children(node, source, file_path, symbols, edges, type_name);
            }
            "trait_item" => {
                self.extract_trait(node, source, file_path, symbols);
            }
            "call_expression" => {
                self.extract_call(node, source, file_path, edges);
            }
            "use_declaration" => {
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
            .unwrap_or_else(|| "unknown".to_string());

        let visibility = self.get_visibility(&node, source);
        let range = node.range();
        let fn_source = node.utf8_text(source.as_bytes()).unwrap().to_string();
        let signature = self.extract_signature(&node, source);

        let kind = if parent_name.is_some() {
            SymbolKind::Method
        } else {
            SymbolKind::Function
        };

        let result_name = name.clone();
        symbols.push(Symbol {
            id: None,
            name,
            kind,
            file_path: file_path.to_path_buf(),
            line_start: range.start_point.row,
            line_end: range.end_point.row,
            col_start: range.start_point.column,
            col_end: range.end_point.column,
            visibility,
            parent_name,
            signature,
            language: crate::codegen::graph::Language::Rust,
            source: fn_source,
        });
        Some(result_name)
    }

    fn extract_struct(
        &self,
        node: Node,
        source: &str,
        file_path: &Path,
        symbols: &mut Vec<Symbol>,
    ) {
        let name = node
            .child_by_field_name("name")
            .map(|n| n.utf8_text(source.as_bytes()).unwrap().to_string())
            .unwrap_or_else(|| "unknown".to_string());

        let visibility = self.get_visibility(&node, source);
        let range = node.range();
        let st_source = node.utf8_text(source.as_bytes()).unwrap().to_string();

        symbols.push(Symbol {
            id: None,
            name,
            kind: SymbolKind::Struct,
            file_path: file_path.to_path_buf(),
            line_start: range.start_point.row,
            line_end: range.end_point.row,
            col_start: range.start_point.column,
            col_end: range.end_point.column,
            visibility,
            parent_name: None,
            signature: String::new(),
            language: crate::codegen::graph::Language::Rust,
            source: st_source,
        });
    }

    fn extract_impl(
        &self,
        node: Node,
        source: &str,
        file_path: &Path,
        symbols: &mut Vec<Symbol>,
        edges: &mut Vec<Edge>,
    ) -> Option<String> {
        let type_name = node
            .child_by_field_name("type")
            .map(|n| n.utf8_text(source.as_bytes()).unwrap().to_string());

        let trait_name = node
            .child_by_field_name("trait")
            .map(|n| n.utf8_text(source.as_bytes()).unwrap().to_string());

        let range = node.range();
        let impl_name = if let Some(ref t) = trait_name {
            format!("impl {} for {}", t, type_name.as_deref().unwrap_or("?"))
        } else {
            format!("impl {}", type_name.as_deref().unwrap_or("?"))
        };

        symbols.push(Symbol {
            id: None,
            name: impl_name,
            kind: SymbolKind::Impl,
            file_path: file_path.to_path_buf(),
            line_start: range.start_point.row,
            line_end: range.end_point.row,
            col_start: range.start_point.column,
            col_end: range.end_point.column,
            visibility: Visibility::Default,
            parent_name: type_name.clone(),
            signature: String::new(),
            language: crate::codegen::graph::Language::Rust,
            source: node.utf8_text(source.as_bytes()).unwrap().to_string(),
        });

        if let (Some(trait_n), Some(ref type_n)) = (&trait_name, &type_name) {
            edges.push(Edge {
                id: None,
                source_id: None,
                target_id: None,
                source_name: type_n.clone(),
                target_name: trait_n.clone(),
                kind: EdgeKind::Implements,
                file_path: Some(file_path.to_path_buf()),
            });
        }

        type_name
    }

    fn extract_trait(
        &self,
        node: Node,
        source: &str,
        file_path: &Path,
        symbols: &mut Vec<Symbol>,
    ) {
        let name = node
            .child_by_field_name("name")
            .map(|n| n.utf8_text(source.as_bytes()).unwrap().to_string())
            .unwrap_or_else(|| "unknown".to_string());

        let visibility = self.get_visibility(&node, source);
        let range = node.range();
        let tr_source = node.utf8_text(source.as_bytes()).unwrap().to_string();

        symbols.push(Symbol {
            id: None,
            name,
            kind: SymbolKind::Trait,
            file_path: file_path.to_path_buf(),
            line_start: range.start_point.row,
            line_end: range.end_point.row,
            col_start: range.start_point.column,
            col_end: range.end_point.column,
            visibility,
            parent_name: None,
            signature: String::new(),
            language: crate::codegen::graph::Language::Rust,
            source: tr_source,
        });
    }

    fn extract_call(
        &self,
        node: Node,
        source: &str,
        file_path: &Path,
        edges: &mut Vec<Edge>,
    ) {
        let caller = self.find_parent_function(node.parent(), source);

        if let Some(func_node) = node.child_by_field_name("function") {
            let callee_name = match func_node.kind() {
                "identifier" => func_node.utf8_text(source.as_bytes()).unwrap().to_string(),
                "field_expression" => {
                    // obj.method() → extract the field name
                    func_node
                        .child_by_field_name("field")
                        .map(|n| n.utf8_text(source.as_bytes()).unwrap().to_string())
                        .unwrap_or_else(|| "?".to_string())
                }
                "scoped_identifier" => {
                    // Module::function() → extract the last segment
                    func_node
                        .child_by_field_name("name")
                        .map(|n| n.utf8_text(source.as_bytes()).unwrap().to_string())
                        .unwrap_or_else(|| {
                            func_node.utf8_text(source.as_bytes()).unwrap().to_string()
                        })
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

    fn extract_import(
        &self,
        node: Node,
        source: &str,
        file_path: &Path,
        symbols: &mut Vec<Symbol>,
    ) {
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
            language: crate::codegen::graph::Language::Rust,
            source: import_text,
        });
    }

    fn get_visibility(&self, node: &Node, source: &str) -> Visibility {
        for i in 0..node.child_count() {
            if let Some(child) = node.child(i) {
                if child.kind() == "visibility_modifier" {
                    let vis = child.utf8_text(source.as_bytes()).unwrap();
                    if vis.contains("pub") {
                        return Visibility::Public;
                    }
                }
            }
        }
        Visibility::Private
    }

    fn extract_signature(&self, node: &Node, source: &str) -> String {
        let full = node.utf8_text(source.as_bytes()).unwrap();
        if let Some(pos) = full.find('{') {
            full[..pos].trim().to_string()
        } else {
            full.trim().to_string()
        }
    }

    fn find_parent_function(&self, node: Option<Node>, source: &str) -> Option<String> {
        let mut current = node;
        while let Some(n) = current {
            if n.kind() == "function_item" {
                return n
                    .child_by_field_name("name")
                    .map(|name| name.utf8_text(source.as_bytes()).unwrap().to_string());
            }
            if n.kind() == "impl_item" {
                return n
                    .child_by_field_name("type")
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
    use tree_sitter::Parser;

    fn parse_rust(source: &str) -> (Vec<Symbol>, Vec<Edge>) {
        let mut parser = Parser::new();
        let ts_lang = tree_sitter_rust::LANGUAGE.into();
        parser.set_language(&ts_lang).unwrap();
        let rp = RustParser;
        rp.parse_with(&mut parser, source, Path::new("test.rs")).unwrap()
    }

    #[test]
    fn test_parse_simple_function() {
        let src = r#"
pub fn hello(name: &str) -> String {
    format!("Hello, {}", name)
}
"#;
        let (symbols, _) = parse_rust(src);
        let fns: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Function).collect();
        assert_eq!(fns.len(), 1);
        assert_eq!(fns[0].name, "hello");
        assert_eq!(fns[0].visibility, Visibility::Public);
        assert!(fns[0].signature.contains("name: &str"));
    }

    #[test]
    fn test_parse_struct() {
        let src = r#"pub struct User { pub name: String, age: u32 }"#;
        let (symbols, _) = parse_rust(src);
        let structs: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Struct).collect();
        assert_eq!(structs.len(), 1);
        assert_eq!(structs[0].name, "User");
    }

    #[test]
    fn test_parse_impl_methods() {
        let src = r#"
struct Counter { value: i32 }
impl Counter {
    pub fn increment(&mut self) { self.value += 1; }
    fn value(&self) -> i32 { self.value }
}
"#;
        let (symbols, _) = parse_rust(src);
        let methods: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Method).collect();
        let impls: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Impl).collect();
        assert_eq!(methods.len(), 2);
        assert_eq!(impls.len(), 1);
    }

    #[test]
    fn test_parse_call_edges() {
        let src = r#"
fn a() { b(); }
fn b() { c(); }
fn c() {}
"#;
        let (_symbols, edges) = parse_rust(src);
        let calls: Vec<&Edge> = edges.iter().filter(|e| e.kind == EdgeKind::Calls).collect();
        assert!(calls.len() >= 2, "expected >=2 calls, got {}", calls.len());
    }

    #[test]
    fn test_parse_trait_impl() {
        let src = r#"
trait Display { fn fmt(&self) -> String; }
struct Point { x: i32, y: i32 }
impl Display for Point {
    fn fmt(&self) -> String { format!("({}, {})", self.x, self.y) }
}
"#;
        let (symbols, edges) = parse_rust(src);
        let traits: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Trait).collect();
        assert_eq!(traits.len(), 1);
        let impl_edges: Vec<&Edge> = edges.iter().filter(|e| e.kind == EdgeKind::Implements).collect();
        assert_eq!(impl_edges.len(), 1);
    }

    #[test]
    fn test_parse_imports() {
        let src = "use std::collections::HashMap;\nuse crate::engine::FileWalker;";
        let (symbols, _) = parse_rust(src);
        let imports: Vec<&Symbol> = symbols.iter().filter(|s| s.kind == SymbolKind::Import).collect();
        assert_eq!(imports.len(), 2);
    }
}
