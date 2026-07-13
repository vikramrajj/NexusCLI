use std::io::IsTerminal;
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::format::{format_bytes, progress_bar};
use crate::system::info::{collect_snapshot, health_color, read_cpu_temp, SystemSnapshot};
use crate::ui::with_terminal;

pub fn run_status(json: bool) -> Result<()> {
    let auto_json = !std::io::stdout().is_terminal();
    if json || auto_json {
        let snap = collect_snapshot();
        println!("{}", serde_json::to_string_pretty(&snap)?);
        return Ok(());
    }

    with_terminal(|terminal| {
        loop {
            let snap = collect_snapshot();
            let temp = read_cpu_temp();

            terminal.draw(|f| draw_status(f, &snap, temp))?;

            if event::poll(Duration::from_millis(800))? {
                if let Event::Key(key) = event::read()? {
                    if key.kind == KeyEventKind::Press
                        && matches!(key.code, KeyCode::Char('q') | KeyCode::Esc)
                    {
                        break;
                    }
                }
            }
        }
        Ok(())
    })
}

fn draw_status(f: &mut Frame, snap: &SystemSnapshot, temp: Option<f32>) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(2),
        ])
        .split(f.area());

    let health_col = health_color(snap.health_score);
    let temp_str = temp
        .map(|t| format!("{t:.0}°C"))
        .unwrap_or_else(|| "N/A".to_string());

    let title = Paragraph::new(vec![Line::from(vec![
        Span::styled("Burrow Status  ", Style::default().add_modifier(Modifier::BOLD)),
        Span::styled(
            format!("Health ● {}  ", snap.health_score),
            Style::default().fg(health_col),
        ),
        Span::raw(format!(
            "{} · {} · Uptime {}",
            snap.host, snap.distro, snap.uptime
        )),
    ])])
    .block(Block::default().borders(Borders::ALL));
    f.render_widget(title, chunks[0]);

    let body_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[1]);

    // Left: CPU + Memory
    let bar_w = 16usize;
    let cpu_lines = vec![
        Line::from(Span::styled("⚙ CPU", Style::default().fg(Color::Cyan))),
        Line::from(format!(
            "Total  {}  {:.1}%",
            progress_bar(f64::from(snap.cpu.usage), bar_w),
            snap.cpu.usage
        )),
        Line::from(format!(
            "Load   {:.2} / {:.2} / {:.2} ({} cores)",
            snap.cpu.load_avg[0],
            snap.cpu.load_avg[1],
            snap.cpu.load_avg[2],
            snap.cpu.cores
        )),
        Line::from(format!("Temp   {temp_str}")),
        Line::from(""),
        Line::from(Span::styled("▦ Memory", Style::default().fg(Color::Cyan))),
        Line::from(format!(
            "Used   {}  {:.1}%",
            progress_bar(f64::from(snap.memory.used_percent), bar_w),
            snap.memory.used_percent
        )),
        Line::from(format!(
            "Total  {} / {}",
            format_bytes(snap.memory.used),
            format_bytes(snap.memory.total)
        )),
        Line::from(format!(
            "Free   {}",
            format_bytes(snap.memory.available)
        )),
    ];
    let cpu_block = Paragraph::new(cpu_lines).block(Block::default().borders(Borders::ALL));
    f.render_widget(cpu_block, body_chunks[0]);

    // Right: Disk + Processes
    let mut disk_lines = vec![Line::from(Span::styled(
        "▤ Disk",
        Style::default().fg(Color::Cyan),
    ))];
    for disk in snap.disks.iter().take(4) {
        disk_lines.push(Line::from(format!(
            "{:<12} {} {:.0}%  free {}",
            disk.mount,
            progress_bar(f64::from(disk.used_percent), 10),
            disk.used_percent,
            format_bytes(disk.free)
        )));
    }
    disk_lines.push(Line::from(""));
    disk_lines.push(Line::from(Span::styled(
        "▶ Top processes",
        Style::default().fg(Color::Cyan),
    )));
    for proc in snap.top_processes.iter().take(5) {
        let bar = progress_bar(f64::from(proc.cpu), 8);
        disk_lines.push(Line::from(format!(
            "{:<16} {} {:.1}%",
            proc.name, bar, proc.cpu
        )));
    }

    let disk_block = Paragraph::new(disk_lines).block(Block::default().borders(Borders::ALL));
    f.render_widget(disk_block, body_chunks[1]);

    let footer = Paragraph::new("Live dashboard — refreshes every 0.8s  |  q quit")
        .style(Style::default().fg(Color::DarkGray));
    f.render_widget(footer, chunks[2]);
}
