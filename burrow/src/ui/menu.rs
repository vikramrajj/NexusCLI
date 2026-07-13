use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::{Alignment, Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};
use ratatui::Frame;

use crate::commands::clean::{run_clean, CleanOptions};
use crate::commands::installer::{run_installer, InstallerOptions};
use crate::commands::optimize::{run_optimize, OptimizeOptions};
use crate::commands::purge::{run_purge, PurgeOptions};
use crate::ui::analyze::run_analyze;
use crate::ui::status::run_status;

const MENU_ITEMS: &[(&str, &str)] = &[
    ("clean", "Deep clean caches, logs, and temp files"),
    ("optimize", "Refresh caches and system services"),
    ("analyze", "Visual disk space explorer"),
    ("status", "Live system health dashboard"),
    ("purge", "Remove project build artifacts"),
    ("installer", "Find and remove installer files"),
    ("quit", "Exit Burrow"),
];

pub fn run_menu() -> Result<()> {
    crate::ui::with_terminal(|terminal| {
        let mut selected = 0usize;
        loop {
            terminal.draw(|f| draw_menu(f, selected))?;

            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => break,
                    KeyCode::Down | KeyCode::Char('j') => {
                        selected = (selected + 1) % MENU_ITEMS.len();
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        selected = if selected == 0 {
                            MENU_ITEMS.len() - 1
                        } else {
                            selected - 1
                        };
                    }
                    KeyCode::Enter => {
                        let action = MENU_ITEMS[selected].0;
                        // Restore terminal before running sub-commands
                        terminal.clear()?;
                        crossterm::terminal::disable_raw_mode()?;
                        terminal.show_cursor()?;

                        match action {
                            "clean" => run_clean(CleanOptions {
                                dry_run: false,
                                debug: false,
                                yes: false,
                            })?,
                            "optimize" => run_optimize(OptimizeOptions {
                                dry_run: false,
                                yes: false,
                            })?,
                            "analyze" => run_analyze(None, false)?,
                            "status" => run_status(false)?,
                            "purge" => run_purge(PurgeOptions {
                                dry_run: false,
                                yes: false,
                            })?,
                            "installer" => run_installer(InstallerOptions {
                                dry_run: false,
                                yes: false,
                            })?,
                            "quit" => break,
                            _ => {}
                        }

                        if action != "quit" {
                            println!("\nPress Enter to return to menu...");
                            let mut _buf = String::new();
                            let _ = std::io::stdin().read_line(&mut _buf);
                            crossterm::terminal::enable_raw_mode()?;
                        } else {
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    })
}

fn draw_menu(f: &mut Frame, selected: usize) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(10),
            Constraint::Length(3),
        ])
        .split(f.area());

    let title = Paragraph::new(vec![
        Line::from(vec![
            Span::styled("🐹 ", Style::default()),
            Span::styled(
                "Burrow",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" — Linux system cleaner (Mole-inspired)"),
        ]),
    ])
    .block(Block::default().borders(Borders::ALL).title("Welcome"))
    .alignment(Alignment::Center);
    f.render_widget(title, chunks[0]);

    let items: Vec<ListItem> = MENU_ITEMS
        .iter()
        .enumerate()
        .map(|(i, (name, desc))| {
            let prefix = if i == selected { "▶ " } else { "  " };
            let style = if i == selected {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            ListItem::new(Line::from(vec![
                Span::styled(prefix, style),
                Span::styled(format!("{name:<12}"), style),
                Span::raw(desc.to_string()),
            ]))
        })
        .collect();

    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .title("Commands"),
    );
    f.render_widget(list, chunks[1]);

    let footer = Paragraph::new("↑↓/jk navigate  |  Enter select  |  q quit")
        .alignment(Alignment::Center)
        .style(Style::default().fg(Color::DarkGray));
    f.render_widget(footer, chunks[2]);
}
