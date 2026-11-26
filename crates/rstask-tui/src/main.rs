//! rstasks-tui — kanban board with claims, expiry and progress notes.
//!
//! Four workflow columns plus a board-only expired section; refresh on `r`,
//! quit on `q`. Tree/board/wip-limit views come later.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};
use ratatui::Terminal;
use rstasks_core::{Config, Store};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cfg = Config::load(None)?;
    let store = Arc::new(Store::open(&cfg.storage.db_path).await?);

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let result = run(&mut terminal, store.clone()).await;

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    result
}

async fn run(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    store: Arc<Store>,
) -> anyhow::Result<()> {
    let mut board = store.board_details(None).await?;

    loop {
        terminal.draw(|f| {
            let width = 100 / board.len() as u16;
            let chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints((0..board.len()).map(|_| Constraint::Percentage(width)))
                .split(f.area());

            let colors = [
                Color::Gray,
                Color::Blue,
                Color::Yellow,
                Color::Green,
                Color::Red,
            ];
            for ((column, area), color) in board.iter().zip(chunks.iter()).zip(colors.iter()) {
                let items: Vec<ListItem> = column
                    .tasks
                    .iter()
                    .map(|row| {
                        let mut lines = vec![Line::from(vec![
                            Span::styled(
                                format!("{:<8} ", &row.task.id[..8.min(row.task.id.len())]),
                                Style::default().fg(Color::DarkGray),
                            ),
                            Span::raw(&row.task.title),
                        ])];
                        if let Some(holder) = &row.claim_holder {
                            lines.push(Line::from(format!(
                                "  {} · expires {}",
                                holder.name,
                                row.claim.as_ref().unwrap().expires_at.format("%m-%d %H:%M")
                            )));
                        }
                        if let Some(holder) = &row.expired_holder {
                            lines.push(Line::from(format!(
                                "  expired · {} · {}",
                                holder.name,
                                row.expired_claim
                                    .as_ref()
                                    .unwrap()
                                    .expires_at
                                    .format("%m-%d %H:%M")
                            )));
                        }
                        if let Some(note) = &row.note {
                            lines.push(Line::from(format!("  {}", note.text)));
                        }
                        ListItem::new(lines)
                    })
                    .collect();
                let widget = List::new(items)
                    .block(
                        Block::default()
                            .borders(Borders::ALL)
                            .border_style(Style::default().fg(*color))
                            .title(format!(" {} ({}) ", column.status, column.tasks.len())),
                    )
                    .highlight_style(Style::default().add_modifier(Modifier::BOLD));
                f.render_widget(widget, *area);
            }

            let hint = Paragraph::new("q quit · r refresh");
            f.render_widget(hint, f.area());
        })?;

        if event::poll(Duration::from_millis(250))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Char('r') => {
                        board = store.board_details(None).await?;
                    }
                    _ => {}
                }
            }
        }
    }
}
