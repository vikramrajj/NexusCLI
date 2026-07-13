use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};
use ratatui::Frame;

use crate::format::{format_bytes, progress_bar};
use crate::safety::home_dir;
use crate::scan::disk::{find_large_files, scan_directory, DirEntry};
use crate::ui::with_terminal;

pub fn run_analyze(path: Option<PathBuf>, json: bool) -> Result<()> {
    let root = path.unwrap_or_else(|| home_dir().unwrap_or_else(|| PathBuf::from(".")));

    if json {
        let entries = scan_directory(&root, 50);
        let large = find_large_files(&root, 100 * 1024 * 1024, 20);
        let total: u64 = entries.iter().map(|e| e.size).sum();
        let output = serde_json::json!({
            "path": root,
            "entries": entries.iter().map(|e| serde_json::json!({
                "name": e.name,
                "path": e.path,
                "size": e.size,
                "is_dir": e.is_dir,
            })).collect::<Vec<_>>(),
            "large_files": large.iter().map(|f| serde_json::json!({
                "name": f.label,
                "path": f.path,
                "size": f.size,
            })).collect::<Vec<_>>(),
            "total_size": total,
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
        return Ok(());
    }

    with_terminal(|terminal| {
        let mut entries = scan_directory(&root, 30);
        let mut selected = 0usize;
        let mut current_root = root.clone();
        let mut show_large = false;
        let mut large_files = find_large_files(&current_root, 50 * 1024 * 1024, 30);

        loop {
            terminal.draw(|f| {
                draw_analyze(
                    f,
                    &current_root,
                    &entries,
                    selected,
                    show_large,
                    &large_files,
                )
            })?;

            if event::poll(Duration::from_millis(100))? {
                if let Event::Key(key) = event::read()? {
                    if key.kind != KeyEventKind::Press {
                        continue;
                    }
                    let list_len = if show_large {
                        large_files.len()
                    } else {
                        entries.len()
                    };

                    match key.code {
                        KeyCode::Char('q') | KeyCode::Esc => break,
                        KeyCode::Down | KeyCode::Char('j') => {
                            if list_len > 0 {
                                selected = (selected + 1) % list_len;
                            }
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            if list_len > 0 {
                                selected = if selected == 0 {
                                    list_len - 1
                                } else {
                                    selected - 1
                                };
                            }
                        }
                        KeyCode::Char('l') | KeyCode::Right | KeyCode::Enter => {
                            if !show_large && selected < entries.len() {
                                let entry = &entries[selected];
                                if entry.is_dir {
                                    current_root = entry.path.clone();
                                    entries = scan_directory(&current_root, 30);
                                    large_files =
                                        find_large_files(&current_root, 50 * 1024 * 1024, 30);
                                    selected = 0;
                                }
                            }
                        }
                        KeyCode::Char('h') | KeyCode::Left | KeyCode::Backspace => {
                            if let Some(parent) = current_root.parent() {
                                current_root = parent.to_path_buf();
                                entries = scan_directory(&current_root, 30);
                                large_files =
                                    find_large_files(&current_root, 50 * 1024 * 1024, 30);
                                selected = 0;
                                show_large = false;
                            }
                        }
                        KeyCode::Char('L') => {
                            show_large = !show_large;
                            selected = 0;
                        }
                        KeyCode::Char('o') => {
                            if show_large && selected < large_files.len() {
                                let path = &large_files[selected].path;
                                let _ = std::process::Command::new("xdg-open")
                                    .arg(path)
                                    .spawn();
                            } else if selected < entries.len() {
                                let path = &entries[selected].path;
                                let _ = std::process::Command::new("xdg-open")
                                    .arg(path)
                                    .spawn();
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    })
}

fn draw_analyze(
    f: &mut Frame,
    root: &std::path::Path,
    entries: &[DirEntry],
    selected: usize,
    show_large: bool,
    large_files: &[crate::scan::ScanItem],
) {
    let total: u64 = entries.iter().map(|e| e.size).sum();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(10),
            Constraint::Length(2),
        ])
        .split(f.area());

    let title = format!(
        "Analyze Disk  {}  |  Total: {}",
        root.display(),
        format_bytes(total)
    );
    let header = Paragraph::new(title)
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .block(Block::default().borders(Borders::ALL));
    f.render_widget(header, chunks[0]);

    if show_large {
        let items: Vec<ListItem> = large_files
            .iter()
            .enumerate()
            .map(|(i, file)| {
                let prefix = if i == selected { "▶ " } else { "  " };
                let style = entry_style(i == selected);
                ListItem::new(Line::from(vec![
                    Span::styled(prefix, style),
                    Span::styled(format!("{:<40}", file.label), style),
                    Span::styled(format_bytes(file.size), style),
                ]))
            })
            .collect();
        let list = List::new(items).block(
            Block::default()
                .borders(Borders::ALL)
                .title("Large files (>50 MB)"),
        );
        f.render_widget(list, chunks[1]);
    } else {
        let items: Vec<ListItem> = entries
            .iter()
            .enumerate()
            .map(|(i, entry)| {
                let pct = if total > 0 {
                    (entry.size as f64 / total as f64) * 100.0
                } else {
                    0.0
                };
                let bar = progress_bar(pct, 12);
                let icon = if entry.is_dir { "📁" } else { "📄" };
                let prefix = if i == selected { "▶" } else { " " };
                let style = entry_style(i == selected);
                ListItem::new(Line::from(vec![
                    Span::styled(format!("{prefix} "), style),
                    Span::styled(format!("{bar} {pct:5.1}%"), style),
                    Span::raw("  |  "),
                    Span::styled(format!("{icon} {:<30}", entry.name), style),
                    Span::styled(format_bytes(entry.size), style),
                ]))
            })
            .collect();
        let list = List::new(items).block(
            Block::default()
                .borders(Borders::ALL)
                .title("Directory contents (by size)"),
        );
        f.render_widget(list, chunks[1]);
    }

    let mode = if show_large { "entries" } else { "large files" };
    let footer = Paragraph::new(format!(
        "↑↓ navigate  |  h/l parent/enter  |  L toggle {mode}  |  o open  |  q quit"
    ))
    .style(Style::default().fg(Color::DarkGray));
    f.render_widget(footer, chunks[2]);
}

fn entry_style(selected: bool) -> Style {
    if selected {
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    }
}
