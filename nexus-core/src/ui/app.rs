use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{self, Event, KeyEventKind};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};
use ratatui::{Frame, Terminal};

use crate::engine::ranking::RankingEngine;
use crate::engine::walker::{FileEntry, FileWalker, WalkConfig};
use crate::ui::input::KeyAction;
use crate::ui::widgets::file_tree::FileTreeState;
use crate::ui::widgets::preview::PreviewState;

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
        })
    }

    /// Reload the file entries by walking the current root.
    pub async fn reload(&mut self) -> Result<()> {
        self.entries = self.walker.walk().await?;
        if self.selected_index >= self.entries.len() && !self.entries.is_empty() {
            self.selected_index = self.entries.len().saturating_sub(1);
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

    /// Handle a key action.
    pub async fn handle_action(&mut self, action: KeyAction) -> Result<()> {
        match action {
            KeyAction::MoveDown => self.file_tree.move_down(self.entries.len()),
            KeyAction::MoveUp => self.file_tree.move_up(),
            KeyAction::EnterDir => {
                let entry = self.entries.get(self.selected_index).cloned();
                if let Some(ref entry) = entry {
                    self.ranking.record_access(&entry.relative_path);
                    self.enter_dir(entry).await?;
                }
            }
            KeyAction::GoParent => self.go_parent().await?,
            KeyAction::QuickLook => {
                if let Some(entry) = self.entries.get(self.selected_index) {
                    self.ranking.record_access(&entry.relative_path);
                    self.preview
                        .load_preview(&entry.absolute_path, entry.metadata.is_dir)
                        .await;
                }
            }
            KeyAction::Quit => {
                // Persist scores before exiting
                self.ranking.save(&self.scores_path).ok();
                self.should_quit = true;
            }
        }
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
        self.draw_preview(frame, chunks[1]);
        self.draw_status_bar(frame);
    }

    fn draw_file_tree(&self, frame: &mut Frame, area: Rect) {
        let hot_files = self.ranking.hot_files(5);
        let hot_paths: std::collections::HashSet<&PathBuf> =
            hot_files.iter().map(|e| &e.path).collect();

        let mut items: Vec<ListItem> = Vec::new();

        // Hot Files section header
        if !hot_files.is_empty() {
            items.push(ListItem::new(Line::from(Span::styled(
                "★ Hot Files",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ))));

            for hot in &hot_files {
                let name = hot
                    .path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("???");
                let content = format!("  📄 {}", name);
                items.push(ListItem::new(Line::from(Span::styled(
                    content,
                    Style::default().fg(Color::Yellow),
                ))));
            }

            // Separator
            items.push(ListItem::new(Line::from(Span::raw(""))));
        }

        // Regular file entries (skip those already in hot files)
        for (i, entry) in self.entries.iter().enumerate() {
            // Skip if already shown in hot files
            if hot_paths.contains(&entry.relative_path) {
                continue;
            }

            let name = entry
                .relative_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("???");
            let icon = if entry.metadata.is_dir {
                "📁 "
            } else {
                "📄 "
            };
            let content = format!("{}{}", icon, name);

            let adjusted_index = if hot_files.is_empty() {
                i
            } else {
                i + hot_files.len() + 2 // hot header + separator
            };

            let style = if adjusted_index == self.selected_index {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Gray)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            items.push(ListItem::new(Line::from(Span::styled(content, style))));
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
            let hint = Paragraph::new("Space — quick look preview\n\nj/k — navigate\nh/l — parent/enter\nq — quit")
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
                let action = KeyAction::from_key(key.code);
                app.handle_action(action).await?;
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
