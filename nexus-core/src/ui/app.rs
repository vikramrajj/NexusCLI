use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};
use ratatui::{Frame, Terminal};

use crate::engine::ranking::RankingEngine;
use crate::engine::walker::{FileEntry, FileWalker, WalkConfig};
use crate::suggest::history::PersistentHistory;
use crate::suggest::hinter::NexusHinter;
use crate::ui::input::KeyAction;
use crate::ui::widgets::code_graph::CodeGraphState;
use crate::ui::widgets::file_tree::FileTreeState;
use crate::ui::widgets::preview::PreviewState;

/// Which pane mode the right side of the TUI displays.
pub enum PaneMode {
    /// File preview (default).
    Files,
    /// Code graph symbol browser.
    CodeGraph,
}

/// Main application state for the TUI.
pub struct App {
    /// Left pane: file tree navigation.
    pub file_tree: FileTreeState,
    /// Right pane: preview / metadata.
    pub preview: PreviewState,
    /// The file walker for the current directory.
    pub walker: FileWalker,
    /// All discovered file entries (sorted).
    pub entries: Vec<FileEntry>,
    /// Currently selected index in the file list.
    pub selected_index: usize,
    /// Status message displayed at the bottom.
    pub status: String,
    /// Whether the TUI loop should exit.
    pub should_quit: bool,
    /// Text proportions for the dual-pane layout.
    pub pane_split: u16,
    /// Frecency ranking engine for hot-file surfacing.
    pub ranking: RankingEngine,
    /// The scores file path for persistence.
    pub scores_path: PathBuf,
    /// Current right-pane mode.
    pub mode: PaneMode,
    /// Code graph state (symbol browser).
    pub code_graph: CodeGraphState,
    /// The project root for code graph indexing.
    pub code_graph_root: PathBuf,
    /// Persistent command/search history.
    pub history: PersistentHistory,
    /// Whether the file filter input is active.
    pub filter_mode: bool,
    /// Current filter input string.
    pub filter_input: String,
    /// Hinter for inline suggestions from history.
    pub hinter: NexusHinter,
}

impl App {
    /// Create a new app rooted at the current working directory.
    pub fn new() -> Result<Self> {
        let root = std::env::current_dir()?;
        let config = WalkConfig {
            max_depth: 0,
            follow_symlinks: false,
            include_hidden: false,
            respect_gitignore: true,
        };
        let walker = FileWalker::new(&root).with_config(config);

        let home = dirs_home();
        let scores_dir = home.join(".nexus");
        let _ = std::fs::create_dir_all(&scores_dir);
        let scores_path = scores_dir.join("scores.json");
        let ranking = RankingEngine::load(&scores_path).unwrap_or_else(|_| RankingEngine::new(200));

        let code_graph_root = root.clone();

        let history_path = home.join(".nexus").join("history.json");
        let history = PersistentHistory::load(history_path).unwrap_or_else(|_| {
            PersistentHistory::with_path(home.join(".nexus").join("history.json"))
        });
        let hinter = NexusHinter::from_history(
            &history.entries().iter().cloned().collect::<Vec<_>>(),
        );

        Ok(Self {
            file_tree: FileTreeState::new(),
            preview: PreviewState::new(),
            walker,
            entries: Vec::new(),
            selected_index: 0,
            status: format!("Nexus — {}", root.display()),
            should_quit: false,
            pane_split: 50,
            ranking,
            scores_path,
            mode: PaneMode::Files,
            code_graph: CodeGraphState::new(),
            code_graph_root,
            history,
            filter_mode: false,
            filter_input: String::new(),
            hinter,
        })
    }

    /// Reload the file entries by walking the current root.
    pub async fn reload(&mut self) -> Result<()> {
        self.entries = self.walker.walk().await?;
        let row_count = self.display_row_count();
        if self.selected_index >= row_count && row_count > 0 {
            self.selected_index = row_count - 1;
        }
        Ok(())
    }

    /// Navigate into a subdirectory.
    pub async fn enter_dir(&mut self, entry: &FileEntry) -> Result<()> {
        if entry.metadata.is_dir {
            self.walker = FileWalker::new(&entry.absolute_path)
                .with_config(self.walker.config().clone());
            self.reload().await?;
            self.file_tree.scroll_offset = 0;
            self.status = format!("Nexus — {}", entry.absolute_path.display());
        }
        Ok(())
    }

    /// Go to the parent directory.
    pub async fn go_parent(&mut self) -> Result<()> {
        let parent = self.walker.root().parent().map(|p| p.to_path_buf());
        let config = self.walker.config().clone();

        if let Some(p) = parent {
            self.walker = FileWalker::new(&p).with_config(config);
            self.reload().await?;
            self.file_tree.scroll_offset = 0;
            self.status = format!("Nexus — {}", p.display());
        }
        Ok(())
    }

    /// Handle a key event. In Files mode, maps to KeyAction. In CodeGraph
    /// mode, interprets keys for symbol browsing and search.
    pub async fn handle_action(&mut self, key: KeyEvent) -> Result<()> {
        match self.mode {
            PaneMode::Files => self.handle_files_key(key).await,
            PaneMode::CodeGraph => self.handle_codegraph_key(key).await,
        }
    }

    async fn handle_files_key(&mut self, key: KeyEvent) -> Result<()> {
        if self.filter_mode {
            return self.handle_filter_key(key).await;
        }

        let action = KeyAction::from_key(key.code);
        match action {
            KeyAction::MoveDown => {
                self.file_tree.move_down(self.display_row_count());
            }
            KeyAction::MoveUp => {
                self.file_tree.move_up();
            }
            KeyAction::EnterDir => {
                if let Some(idx) = self.selected_entry_index() {
                    let entry = self.entries[idx].clone();
                    self.ranking.record_access(&entry.relative_path);
                    self.enter_dir(&entry).await?;
                }
            }
            KeyAction::GoParent => self.go_parent().await?,
            KeyAction::QuickLook => {
                if let Some(idx) = self.selected_entry_index() {
                    let entry = &self.entries[idx];
                    self.ranking.record_access(&entry.relative_path);
                    self.preview
                        .load_preview(&entry.absolute_path, entry.metadata.is_dir)
                        .await;
                }
            }
            KeyAction::ToggleMode => self.toggle_codegraph().await?,
            KeyAction::Quit => {
                self.ranking.save(&self.scores_path).ok();
                self.history.save().ok();
                self.should_quit = true;
            }
            KeyAction::Noop => {
                if let KeyCode::Char('/') = key.code {
                    self.filter_mode = true;
                    self.filter_input.clear();
                    self.selected_index = 0;
                }
            }
        }
        Ok(())
    }

    async fn handle_filter_key(&mut self, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Esc => {
                self.filter_mode = false;
                self.filter_input.clear();
                self.selected_index = 0;
            }
            KeyCode::Enter => {
                if !self.filter_input.is_empty() {
                    self.history.add(self.filter_input.clone());
                    self.hinter = NexusHinter::from_history(
                        &self.history.entries().iter().cloned().collect::<Vec<_>>(),
                    );
                }
                self.filter_mode = false;
                self.selected_index = 0;
            }
            KeyCode::Backspace => {
                self.filter_input.pop();
            }
            KeyCode::Char(c) => {
                self.filter_input.push(c);
            }
            _ => {}
        }
        Ok(())
    }

    async fn handle_codegraph_key(&mut self, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Tab => {
                self.mode = PaneMode::Files;
                self.status = format!("Nexus — {}", self.walker.root().display());
            }
            KeyCode::Char('q') => {
                self.ranking.save(&self.scores_path).ok();
                self.history.save().ok();
                self.should_quit = true;
            }
            KeyCode::Esc => {
                if self.code_graph.detail_symbol.is_some() {
                    self.code_graph.clear_detail();
                } else if self.code_graph.input_mode {
                    self.code_graph.input_mode = false;
                }
            }
            KeyCode::Char('r') if !self.code_graph.input_mode => {
                self.status = "Re-indexing code graph…".to_string();
                if let Err(e) = self.code_graph.force_reindex(&self.code_graph_root) {
                    self.status = format!("Reindex error: {}", e);
                } else {
                    self.status = format!(
                        "Code Graph — {} symbols in {} files  [r: reindex]  [type to search]",
                        self.code_graph.symbols.len(),
                        self.code_graph.indexed_file_count,
                    );
                }
            }
            KeyCode::Char('j') => {
                self.code_graph.move_down();
            }
            KeyCode::Char('k') => {
                self.code_graph.move_up();
            }
            KeyCode::Enter => {
                if self.code_graph.detail_symbol.is_some() {
                    // Already in detail — no-op
                } else {
                    self.code_graph.select_symbol()?;
                }
            }
            KeyCode::Char(c) => {
                if !self.code_graph.input_mode {
                    self.code_graph.input_mode = true;
                    self.code_graph.search_query.clear();
                }
                self.code_graph.search_query.push(c);
                self.code_graph.run_search()?;
            }
            KeyCode::Backspace
                if self.code_graph.input_mode =>
            {
                self.code_graph.search_query.pop();
                self.code_graph.run_search()?;
            }
            _ => {}
        }
        Ok(())
    }

    async fn toggle_codegraph(&mut self) -> Result<()> {
        self.mode = PaneMode::CodeGraph;
        self.status = "Indexing code graph…".to_string();

        if let Err(e) = self.code_graph.ensure_initialized(&self.code_graph_root) {
            self.status = format!("Index error: {}", e);
            return Ok(());
        }

        if self.code_graph.symbols.is_empty() {
            self.code_graph.run_search()?;
        }

        self.status = format!(
            "Code Graph — {} symbols in {} files  [Tab: files]  [type to search]",
            self.code_graph.symbols.len(),
            self.code_graph.indexed_file_count,
        );
        Ok(())
    }

    /// Draw the entire TUI frame.
    pub fn draw(&self, frame: &mut Frame) {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(self.pane_split),
                Constraint::Percentage(100 - self.pane_split),
            ])
            .split(frame.area());

        self.draw_file_tree(frame, chunks[0]);

        match self.mode {
            PaneMode::Files => self.draw_preview(frame, chunks[1]),
            PaneMode::CodeGraph => self.code_graph.draw(frame, chunks[1]),
        }

        self.draw_status_bar(frame);
    }

    /// Build the display row list: each element is either an entry index
    /// (Some) or a non-selectable header/separator (None).
    fn display_rows(&self) -> Vec<Option<usize>> {
        let hot_files = self.ranking.hot_files(5);
        let hot_paths: std::collections::HashSet<&PathBuf> =
            hot_files.iter().map(|e| &e.path).collect();

        // When filtering, only show entries matching the filter
        let filter_lower = self.filter_input.to_lowercase();
        let matches_filter = |entry: &FileEntry| {
            if filter_lower.is_empty() {
                return true;
            }
            entry
                .relative_path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_lowercase().contains(&filter_lower))
                .unwrap_or(false)
        };

        let mut rows: Vec<Option<usize>> = Vec::new();

        // Hot files section (hidden during filtering)
        if !hot_files.is_empty() && filter_lower.is_empty() {
            rows.push(None); // "★ Hot Files" header
            for hot in &hot_files {
                if let Some(idx) = self.entries.iter().position(|e| e.relative_path == hot.path) {
                    rows.push(Some(idx));
                } else {
                    rows.push(None);
                }
            }
            rows.push(None); // separator
        }

        for (i, entry) in self.entries.iter().enumerate() {
            if !hot_paths.contains(&entry.relative_path) && matches_filter(entry) {
                rows.push(Some(i));
            }
        }

        rows
    }

    /// Total number of display rows (including headers/separators).
    fn display_row_count(&self) -> usize {
        self.display_rows().len()
    }

    /// Map the current selected_index (display row) to an entry index.
    fn selected_entry_index(&self) -> Option<usize> {
        self.display_rows()
            .get(self.selected_index)
            .copied()
            .flatten()
    }

    fn draw_file_tree(&self, frame: &mut Frame, area: Rect) {
        let rows = self.display_rows();

        let inner_height = area.height.saturating_sub(2) as usize; // borders
        let skip = self.file_tree.compute_scroll_offset(inner_height);
        let end = (skip + inner_height).min(rows.len());

        let mut items: Vec<ListItem> = Vec::new();

        for row_idx in skip..end {
            match rows.get(row_idx) {
                Some(None) => {
                    // Could be header or separator — distinguish by position
                    if row_idx == 0 && !self.ranking.hot_files(5).is_empty() {
                        items.push(ListItem::new(Line::from(Span::styled(
                            "★ Hot Files",
                            Style::default()
                                .fg(Color::Yellow)
                                .add_modifier(Modifier::BOLD),
                        ))));
                    } else {
                        items.push(ListItem::new(Line::from(Span::raw(""))));
                    }
                }
                Some(Some(entry_idx)) => {
                    let entry = &self.entries[*entry_idx];
                    let name = entry
                        .relative_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("???");
                    let icon = if entry.metadata.is_dir { "📁 " } else { "📄 " };
                    let content = format!("{}{}", icon, name);

                    let is_hot = self
                        .ranking
                        .hot_files(5)
                        .iter()
                        .any(|h| h.path == entry.relative_path);

                    let is_selected = row_idx == self.selected_index;
                    let style = if is_selected {
                        Style::default()
                            .fg(Color::Black)
                            .bg(Color::Gray)
                            .add_modifier(Modifier::BOLD)
                    } else if is_hot {
                        Style::default().fg(Color::Yellow)
                    } else {
                        Style::default()
                    };
                    items.push(ListItem::new(Line::from(Span::styled(content, style))));
                }
                None => {}
            }
        }

        let list = List::new(items)
            .block(Block::default().borders(Borders::ALL).title(" Files "))
            .highlight_style(Style::default().fg(Color::Black).bg(Color::Gray));

        frame.render_widget(list, area);
    }

    fn draw_preview(&self, frame: &mut Frame, area: Rect) {
        let block = Block::default()
            .borders(Borders::ALL)
            .title(" Preview ");

        let inner_area = block.inner(area);
        frame.render_widget(block, area);

        if !self.preview.is_active {
            let hint = Paragraph::new("Space — quick look preview\n\nj/k — navigate\nh/l — parent/enter\n/ — filter files\nTab — code graph\nq — quit")
                .style(Style::default().fg(Color::DarkGray));
            frame.render_widget(hint, inner_area);
            return;
        }

        // Metadata header
        let meta_text = if self.preview.is_binary {
            Text::from(Span::styled(
                "[Binary file]",
                Style::default().fg(Color::Yellow),
            ))
        } else if self.preview.is_dir {
            let dir_text = format!("Directory: {} entries", self.preview.preview_lines.len());
            Text::from(Span::styled(dir_text, Style::default().fg(Color::Cyan)))
        } else {
            let lines_text = format!(
                "{}  {}  {} lines",
                self.preview.permissions, self.preview.human_size, self.preview.total_lines,
            );
            Text::from(Span::styled(lines_text, Style::default().fg(Color::Green)))
        };

        let meta_para = Paragraph::new(meta_text);
        frame.render_widget(meta_para, Rect::new(inner_area.x, inner_area.y, inner_area.width, 1));

        // Preview lines
        let preview_text: Vec<Line> = self
            .preview
            .preview_lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                let line_num = Span::styled(
                    format!("{:>3} ", i + 1),
                    Style::default().fg(Color::DarkGray),
                );
                let content = Span::raw(line);
                Line::from(vec![line_num, content])
            })
            .collect();

        let preview_para = Paragraph::new(Text::from(preview_text));
        frame.render_widget(
            preview_para,
            Rect::new(
                inner_area.x,
                inner_area.y + 1,
                inner_area.width,
                inner_area.height.saturating_sub(1),
            ),
        );
    }

    fn draw_status_bar(&self, frame: &mut Frame) {
        let area = frame.area();

        if self.filter_mode {
            // Draw filter input bar
            let filter_area = Rect::new(area.x, area.height.saturating_sub(1), area.width, 1);
            let hint = self.hinter.hint(&self.filter_input);
            let mut spans = vec![
                Span::styled("/ ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Span::raw(&self.filter_input),
            ];
            if let Some(ref h) = hint {
                let remaining = &h[self.filter_input.len()..];
                spans.push(Span::styled(remaining, Style::default().fg(Color::DarkGray)));
            }
            spans.push(Span::styled("▎", Style::default().fg(Color::Cyan)));
            let filter_bar = Paragraph::new(Line::from(spans))
                .style(Style::default().fg(Color::Black).bg(Color::DarkGray));
            frame.render_widget(filter_bar, filter_area);
            return;
        }

        let status_area = Rect::new(area.x, area.height.saturating_sub(1), area.width, 1);
        let status = Paragraph::new(Line::from(Span::styled(
            &self.status,
            Style::default().fg(Color::Black).bg(Color::Gray),
        )));
        frame.render_widget(status, status_area);
    }
}

/// Run the TUI event loop on the given terminal.
///
/// Blocks until the user quits (q or Ctrl+C). Uses crossterm's poll
/// to keep the UI at 60fps while allowing async file operations.
pub async fn run_tui(
    app: &mut App,
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
) -> Result<()> {
    loop {
        terminal.draw(|frame| app.draw(frame))?;

        if app.should_quit {
            break;
        }

        // Poll for keyboard events with a short timeout (16ms ≈ 60fps)
        if event::poll(Duration::from_millis(16))? {
            if let Event::Key(key) = event::read()? {
                // Ignore key release / repeat events to avoid double-firing
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                app.handle_action(key).await?;
            }
        }
    }

    Ok(())
}

/// Return the home directory path.
fn dirs_home() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}
