use std::path::{Path, PathBuf};

use anyhow::Result;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::codegen::graph::{Edge, Symbol, SymbolKind, Visibility};
use crate::codegen::indexer::Indexer;
use crate::codegen::store::CodeStore;

fn kind_icon(kind: &SymbolKind) -> &'static str {
    match kind {
        SymbolKind::Function => "ƒ",
        SymbolKind::Method => "m",
        SymbolKind::Class => "C",
        SymbolKind::Struct => "S",
        SymbolKind::Interface => "I",
        SymbolKind::Trait => "T",
        SymbolKind::Enum => "E",
        SymbolKind::TypeAlias => "t",
        SymbolKind::Constant => "K",
        SymbolKind::Variable => "v",
        SymbolKind::Module => "M",
        SymbolKind::Component => "⧩",
        SymbolKind::Impl => "ⓘ",
        SymbolKind::Import => "↓",
    }
}

fn kind_color(kind: &SymbolKind) -> Color {
    match kind {
        SymbolKind::Function | SymbolKind::Method => Color::Cyan,
        SymbolKind::Struct | SymbolKind::Class => Color::Green,
        SymbolKind::Trait | SymbolKind::Interface => Color::Yellow,
        SymbolKind::Enum => Color::Magenta,
        SymbolKind::Impl => Color::Blue,
        SymbolKind::TypeAlias => Color::Gray,
        SymbolKind::Import => Color::DarkGray,
        _ => Color::White,
    }
}

fn visibility_char(vis: &Visibility) -> &'static str {
    match vis {
        Visibility::Public => "+",
        Visibility::Private => "-",
        Visibility::Protected => "#",
        Visibility::Default => "~",
    }
}

pub struct CodeGraphState {
    pub db_path: PathBuf,
    pub store: Option<CodeStore>,
    pub is_initialized: bool,

    pub symbols: Vec<Symbol>,
    pub selected_index: usize,
    pub scroll_offset: u16,

    pub search_query: String,
    pub input_mode: bool,

    pub detail_symbol: Option<Symbol>,
    pub callers: Vec<(Edge, Symbol)>,
    pub callees: Vec<(Edge, Symbol)>,
    pub detail_scroll: u16,

    pub indexed_file_count: usize,
}

impl Default for CodeGraphState {
    fn default() -> Self {
        Self::new()
    }
}

impl CodeGraphState {
    pub fn new() -> Self {
        Self {
            // Resolved per project in ensure_initialized.
            db_path: PathBuf::new(),
            store: None,
            is_initialized: false,
            symbols: Vec::new(),
            selected_index: 0,
            scroll_offset: 0,
            search_query: String::new(),
            input_mode: false,
            detail_symbol: None,
            callers: Vec::new(),
            callees: Vec::new(),
            detail_scroll: 0,
            indexed_file_count: 0,
        }
    }

    pub fn ensure_initialized(&mut self, project_root: &Path) -> Result<()> {
        if self.is_initialized {
            return Ok(());
        }

        self.db_path = crate::paths::codegraph_db_path(project_root);
        if let Some(parent) = self.db_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        let store = CodeStore::open(&self.db_path)
            .map_err(|e| anyhow::anyhow!("{}", e))?;

        let existing = store.load_symbols().unwrap_or_default();
        if existing.is_empty() {
            let indexer = Indexer::new(project_root.to_path_buf());
            indexer.index(&store)
                .map_err(|e| anyhow::anyhow!("{}", e))?;
            self.symbols = store.load_symbols()
                .map_err(|e| anyhow::anyhow!("{}", e))?;
            self.indexed_file_count = count_files(&self.symbols);
        } else {
            self.symbols = existing;
            self.indexed_file_count = count_files(&self.symbols);
        }

        self.store = Some(store);
        self.is_initialized = true;
        self.selected_index = 0;
        self.scroll_offset = 0;
        Ok(())
    }

    /// Force a full re-index of the project, clearing existing data.
    pub fn force_reindex(&mut self, project_root: &Path) -> Result<()> {
        self.ensure_initialized(project_root)?;

        let store = self.store.as_ref().expect("store not initialized");
        let indexer = Indexer::new(project_root.to_path_buf());
        indexer.index(store)
            .map_err(|e| anyhow::anyhow!("{}", e))?;

        self.symbols = store.load_symbols()
            .map_err(|e| anyhow::anyhow!("{}", e))?;
        self.indexed_file_count = count_files(&self.symbols);
        self.selected_index = 0;
        self.scroll_offset = 0;
        self.detail_symbol = None;
        self.callers.clear();
        self.callees.clear();
        self.search_query.clear();
        self.input_mode = false;
        Ok(())
    }

    pub fn run_search(&mut self) -> Result<()> {
        let store = self.store.as_ref().expect("store not initialized");
        if self.search_query.is_empty() {
            self.symbols = store.load_symbols()
                .map_err(|e| anyhow::anyhow!("{}", e))?;
        } else {
            self.symbols = store.search(&self.search_query)
                .map_err(|e| anyhow::anyhow!("{}", e))?;
        }
        self.selected_index = 0;
        self.scroll_offset = 0;
        self.detail_symbol = None;
        self.callers.clear();
        self.callees.clear();
        Ok(())
    }

    pub fn select_symbol(&mut self) -> Result<()> {
        let store = self.store.as_ref().expect("store not initialized");
        if let Some(sym) = self.symbols.get(self.selected_index) {
            let id = sym.id.expect("symbol has no id");
            let detail = sym.clone();
            let callers = store.callers(id)
                .map_err(|e| anyhow::anyhow!("{}", e))?;
            let callees = store.callees(id)
                .map_err(|e| anyhow::anyhow!("{}", e))?;
            self.detail_symbol = Some(detail);
            self.callers = callers;
            self.callees = callees;
            self.detail_scroll = 0;
        }
        Ok(())
    }

    pub fn clear_detail(&mut self) {
        self.detail_symbol = None;
        self.callers.clear();
        self.callees.clear();
        self.detail_scroll = 0;
    }

    pub fn move_down(&mut self) {
        if self.symbols.is_empty() {
            return;
        }
        self.selected_index = (self.selected_index + 1).min(self.symbols.len() - 1);
    }

    pub fn move_up(&mut self) {
        self.selected_index = self.selected_index.saturating_sub(1);
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect) {
        let title = if let Some(ref sym) = self.detail_symbol {
            format!(
                " {} {} {} ",
                kind_icon(&sym.kind),
                sym.name,
                visibility_char(&sym.visibility),
            )
        } else if self.input_mode {
            format!(" Search: {}▎", self.search_query)
        } else {
            format!(
                " Code Graph — {} symbols in {} files ",
                self.symbols.len(),
                self.indexed_file_count,
            )
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .title(title);

        let inner = block.inner(area);
        frame.render_widget(block, area);

        if self.detail_symbol.is_some() {
            self.draw_detail(frame, inner);
        } else if self.symbols.is_empty() && !self.input_mode {
            let hint = Paragraph::new("No symbols indexed.\nStart typing to search, or index a project.")
                .style(Style::default().fg(Color::DarkGray));
            frame.render_widget(hint, inner);
        } else {
            self.draw_symbol_list(frame, inner);
        }
    }

    fn draw_symbol_list(&self, frame: &mut Frame, area: Rect) {
        let available_height = area.height as usize;
        let skip = self.scroll_offset as usize;
        let end = (skip + available_height).min(self.symbols.len());

        let lines: Vec<Line> = self.symbols[skip..end]
            .iter()
            .enumerate()
            .map(|(i, sym)| {
                let actual_index = skip + i;
                let is_selected = actual_index == self.selected_index;

                let icon = kind_icon(&sym.kind);
                let color = kind_color(&sym.kind);
                let vis = visibility_char(&sym.visibility);

                let file_name = sym
                    .file_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("?");

                let base_style = if is_selected {
                    Style::default().fg(Color::Black).bg(Color::Gray)
                } else {
                    Style::default()
                };

                let marker = if is_selected { "▶ " } else { "  " };

                Line::from(vec![
                    Span::styled(marker, base_style),
                    Span::styled(format!("{} ", icon), base_style.fg(color)),
                    Span::styled(
                        sym.name.to_string(),
                        base_style.add_modifier(Modifier::BOLD),
                    ),
                    Span::styled("  ", base_style),
                    Span::styled(
                        format!("{} {}", vis, file_name),
                        base_style.fg(Color::DarkGray),
                    ),
                ])
            })
            .collect();

        let paragraph = Paragraph::new(Text::from(lines));
        frame.render_widget(paragraph, area);
    }

    fn draw_detail(&self, frame: &mut Frame, area: Rect) {
        let sym = self.detail_symbol.as_ref().unwrap();
        let mut lines: Vec<Line> = Vec::new();
        let available = area.height.saturating_sub(1) as usize;
        let scroll = self.detail_scroll as usize;

        lines.push(Line::from(Span::styled(
            format!(
                " {}  {}  {}:{}",
                kind_icon(&sym.kind),
                sym.file_path.display(),
                sym.line_start + 1,
                sym.col_start + 1,
            ),
            Style::default().fg(Color::DarkGray),
        )));

        if !sym.signature.is_empty() {
            lines.push(Line::from(Span::styled(
                format!(" {}", sym.signature),
                Style::default().fg(Color::Cyan),
            )));
        }

        lines.push(Line::from(""));

        // Source snippet
        if !sym.source.is_empty() {
            lines.push(Line::from(Span::styled(
                "▸ Source",
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            )));
            for src_line in sym.source.lines().take(8) {
                lines.push(Line::from(Span::styled(
                    format!("  {}", src_line),
                    Style::default().fg(Color::White),
                )));
            }
            lines.push(Line::from(""));
        }

        // Callers
        let caller_label = format!("▸ {} callers", self.callers.len());
        lines.push(Line::from(Span::styled(
            caller_label,
            Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
        )));
        for (_, caller) in self.callers.iter().take(10) {
            let file = caller
                .file_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("?");
            lines.push(Line::from(Span::styled(
                format!("  {} {}  {}", kind_icon(&caller.kind), caller.name, file),
                Style::default().fg(Color::Green),
            )));
        }
        if self.callers.is_empty() {
            lines.push(Line::from(Span::styled("  (none)", Style::default().fg(Color::DarkGray))));
        }
        lines.push(Line::from(""));

        // Callees
        let callee_label = format!("▸ {} callees", self.callees.len());
        lines.push(Line::from(Span::styled(
            callee_label,
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        )));
        for (_, callee) in self.callees.iter().take(10) {
            let file = callee
                .file_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("?");
            lines.push(Line::from(Span::styled(
                format!("  {} {}  {}", kind_icon(&callee.kind), callee.name, file),
                Style::default().fg(Color::Red),
            )));
        }
        if self.callees.is_empty() {
            lines.push(Line::from(Span::styled("  (none)", Style::default().fg(Color::DarkGray))));
        }

        let display: Vec<Line> = lines.into_iter().skip(scroll).take(available).collect();
        let paragraph = Paragraph::new(Text::from(display));
        frame.render_widget(paragraph, area);
    }
}

fn count_files(symbols: &[Symbol]) -> usize {
    let mut files: Vec<&PathBuf> = symbols.iter().map(|s| &s.file_path).collect();
    files.sort();
    files.dedup();
    files.len()
}
