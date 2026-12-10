//! qudit-tui — the Ratatui surface over qudit-core.
//!
//! State split: the session (the build document) lives in
//! qudit-core; this file owns only view state (pane focus, cursors,
//! status line). Every number on screen — totals, draw, verdict —
//! is rendered from the core session, so the TUI cannot drift from
//! the GUI. `--script` mode runs the shared core entry point and
//! never touches the terminal.

#![forbid(unsafe_code)]

use std::io::stdout;
use std::path::PathBuf;
use std::process::ExitCode;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use qudit_core::cli;
use qudit_core::model::Category;
use qudit_core::session::money;
use qudit_core::{Catalog, Session};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::{Frame, Terminal, backend::CrosstermBackend};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pane {
    Categories,
    Items,
    Build,
}

/// What the items pane is listing: a part category, or the laptop
/// selector (the pseudo-category after the last real one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Listing {
    Category(Category),
    Laptops,
}

/// One removable line of the build pane.
#[derive(Debug, Clone, PartialEq, Eq)]
enum BuildEntry {
    Part(String),
    Laptop(String),
    Module(String),
}

impl BuildEntry {
    fn id(&self) -> &str {
        match self {
            BuildEntry::Part(id) | BuildEntry::Laptop(id) | BuildEntry::Module(id) => id,
        }
    }
}

struct App<'a> {
    catalog: &'a Catalog,
    session: Session<'a>,
    pane: Pane,
    category_cursor: usize,
    item_cursor: usize,
    build_cursor: usize,
    status: String,
    should_quit: bool,
}

impl<'a> App<'a> {
    fn new(catalog: &'a Catalog) -> App<'a> {
        App {
            catalog,
            session: Session::new(catalog),
            pane: Pane::Categories,
            category_cursor: 0,
            item_cursor: 0,
            build_cursor: 0,
            status: "Tab: switch pane  Enter: choose/select  d: remove  e: export  q: quit"
                .to_string(),
            should_quit: false,
        }
    }

    fn listing(&self) -> Listing {
        if self.category_cursor < Category::ALL.len() {
            Listing::Category(Category::ALL[self.category_cursor])
        } else {
            Listing::Laptops
        }
    }

    /// Ids currently listed in the items pane, in display order.
    fn item_ids(&self) -> Vec<String> {
        match self.listing() {
            Listing::Category(cat) => self
                .catalog
                .parts_in(cat)
                .iter()
                .map(|p| p.id.clone())
                .collect(),
            Listing::Laptops => self
                .catalog
                .all_laptops()
                .iter()
                .map(|l| l.id.clone())
                .collect(),
        }
    }

    /// Removable build entries in render order: desktop parts
    /// (each instance), the laptop, then modules.
    fn build_entries(&self) -> Vec<BuildEntry> {
        let mut entries: Vec<BuildEntry> = self
            .session
            .selected_parts()
            .iter()
            .map(|p| BuildEntry::Part(p.id.clone()))
            .collect();
        if let Some(id) = self.session.laptop_id() {
            entries.push(BuildEntry::Laptop(id.to_string()));
        }
        entries.extend(
            self.session
                .module_parts()
                .iter()
                .map(|p| BuildEntry::Module(p.id.clone())),
        );
        entries
    }

    fn on_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
            KeyCode::Tab => {
                self.pane = match self.pane {
                    Pane::Categories => Pane::Items,
                    Pane::Items => Pane::Build,
                    Pane::Build => Pane::Categories,
                };
            }
            KeyCode::BackTab => {
                self.pane = match self.pane {
                    Pane::Categories => Pane::Build,
                    Pane::Items => Pane::Categories,
                    Pane::Build => Pane::Items,
                };
            }
            KeyCode::Up | KeyCode::Char('k') => self.move_cursor(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_cursor(1),
            KeyCode::Enter => self.activate(),
            KeyCode::Char('d') => self.remove_highlighted(),
            KeyCode::Char('e') => self.export(),
            _ => {}
        }
    }

    fn move_cursor(&mut self, delta: i32) {
        let len = match self.pane {
            Pane::Categories => Category::ALL.len() + 1,
            Pane::Items => self.item_ids().len(),
            Pane::Build => self.build_entries().len(),
        };
        let cursor = match self.pane {
            Pane::Categories => &mut self.category_cursor,
            Pane::Items => &mut self.item_cursor,
            Pane::Build => &mut self.build_cursor,
        };
        if len == 0 {
            *cursor = 0;
            return;
        }
        let max = len - 1;
        *cursor = if delta < 0 {
            cursor
                .saturating_sub(delta.unsigned_abs() as usize)
                .min(max)
        } else {
            cursor
                .saturating_add(usize::try_from(delta).unwrap_or(0))
                .min(max)
        };
        if self.pane == Pane::Categories {
            self.item_cursor = 0;
        }
    }

    fn activate(&mut self) {
        match self.pane {
            Pane::Categories => self.pane = Pane::Items,
            Pane::Items => {
                let ids = self.item_ids();
                let Some(id) = ids.get(self.item_cursor) else {
                    return;
                };
                let id = id.clone();
                let result = match self.listing() {
                    Listing::Category(_) => self.session.select(&id),
                    Listing::Laptops => self.session.select_laptop(&id),
                };
                match result {
                    Ok(()) => self.status = format!("selected {id}"),
                    Err(e) => self.status = format!("refused: {e}"),
                }
            }
            Pane::Build => {}
        }
    }

    fn remove_highlighted(&mut self) {
        if self.pane == Pane::Items {
            let ids = self.item_ids();
            if let Some(id) = ids.get(self.item_cursor).cloned() {
                self.session.deselect(&id);
                self.status = format!("removed one {id}");
            }
            return;
        }
        if self.pane == Pane::Build {
            let entries = self.build_entries();
            if let Some(entry) = entries.get(self.build_cursor).cloned() {
                match &entry {
                    BuildEntry::Laptop(_) => self.session.clear_laptop(),
                    BuildEntry::Part(id) | BuildEntry::Module(id) => self.session.deselect(id),
                }
                self.status = format!("removed one {}", entry.id());
                if self.build_cursor > 0 && self.build_cursor >= self.build_entries().len() {
                    self.build_cursor -= 1;
                }
            }
        }
    }

    fn export(&mut self) {
        let text = self.session.quote_text();
        let json = self.session.quote_json();
        let text_ok = std::fs::write("quote.txt", &text);
        let json_ok = std::fs::write("quote.json", &json);
        self.status = match (text_ok, json_ok) {
            (Ok(()), Ok(())) => "exported quote.txt + quote.json".to_string(),
            (Err(e), _) | (_, Err(e)) => format!("export failed: {e}"),
        };
    }

    fn draw(&mut self, frame: &mut Frame) {
        let rows =
            Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).split(frame.area());
        let cols = Layout::horizontal([
            Constraint::Percentage(22),
            Constraint::Percentage(38),
            Constraint::Percentage(40),
        ])
        .split(rows[0]);
        self.draw_categories(frame, cols[0]);
        self.draw_items(frame, cols[1]);
        self.draw_build(frame, cols[2]);
        let status = Paragraph::new(self.status.clone());
        frame.render_widget(status, rows[1]);
    }

    fn draw_categories(&mut self, frame: &mut Frame, area: ratatui::layout::Rect) {
        let mut labels: Vec<String> = Category::ALL
            .iter()
            .map(|c| c.label().to_string())
            .collect();
        labels.push("Laptop Selector".to_string());
        let items: Vec<ListItem> = labels.into_iter().map(ListItem::new).collect();
        let mut state = ListState::default();
        state.select(Some(self.category_cursor));
        let list = List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title("qudit — categories"),
            )
            .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
        frame.render_stateful_widget(list, area, &mut state);
    }

    fn draw_items(&mut self, frame: &mut Frame, area: ratatui::layout::Rect) {
        let title = match self.listing() {
            Listing::Category(cat) => cat.label().to_string(),
            Listing::Laptops => "Laptops".to_string(),
        };
        let mut lines: Vec<ListItem> = Vec::new();
        match self.listing() {
            Listing::Category(cat) => {
                for part in self.catalog.parts_in(cat) {
                    lines.push(ListItem::new(format!(
                        "{} {} — {}",
                        part.maker,
                        part.name,
                        money(part.price_cents)
                    )));
                }
            }
            Listing::Laptops => {
                for laptop in self.catalog.all_laptops() {
                    lines.push(ListItem::new(format!(
                        "{} {} — {} (RAM {}, storage {})",
                        laptop.maker,
                        laptop.name,
                        money(laptop.price_cents),
                        laptop.ram.value.label(),
                        laptop.storage.value.label()
                    )));
                }
            }
        }
        let mut state = ListState::default();
        if !lines.is_empty() {
            state.select(Some(self.item_cursor.min(lines.len() - 1)));
        }
        let list = List::new(lines)
            .block(Block::default().borders(Borders::ALL).title(title))
            .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
        frame.render_stateful_widget(list, area, &mut state);
    }

    fn draw_build(&mut self, frame: &mut Frame, area: ratatui::layout::Rect) {
        let quote = self.session.quote_text();
        let mut lines: Vec<Line> = quote.lines().map(Line::from).collect();
        lines.push(Line::from(Span::styled(
            format!("pane: {:?}", self.pane),
            Style::default().add_modifier(Modifier::DIM),
        )));
        let para = Paragraph::new(lines)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title("build + verdict"),
            )
            .wrap(Wrap { trim: false });
        frame.render_widget(para, area);
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if let Some(script) = cli::parse_script_args(&args) {
        return match script.and_then(|a| cli::run_script(&a)) {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("qudit-tui: {message}");
                ExitCode::from(2)
            }
        };
    }
    let catalog_dir = catalog_dir_from_args(&args);
    let catalog = match Catalog::load_dir(&catalog_dir) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("qudit-tui: catalog: {e}");
            return ExitCode::from(2);
        }
    };
    match run_interactive(&catalog) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("qudit-tui: {message}");
            ExitCode::from(2)
        }
    }
}

fn catalog_dir_from_args(args: &[String]) -> PathBuf {
    let mut iter = args.iter().skip(1);
    while let Some(arg) = iter.next() {
        if arg == "--catalog"
            && let Some(value) = iter.next()
        {
            return PathBuf::from(value);
        }
    }
    PathBuf::from("catalog")
}

fn run_interactive(catalog: &Catalog) -> Result<(), String> {
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout()))
        .map_err(|e| format!("terminal init: {e}"))?;
    ratatui::init();
    let mut app = App::new(catalog);
    let result = event_loop(&mut terminal, &mut app);
    ratatui::restore();
    result
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    app: &mut App,
) -> Result<(), String> {
    loop {
        terminal
            .draw(|frame| app.draw(frame))
            .map_err(|e| format!("draw: {e}"))?;
        if app.should_quit {
            return Ok(());
        }
        let ev = event::read().map_err(|e| format!("event read: {e}"))?;
        if let Event::Key(key) = ev
            && key.kind == KeyEventKind::Press
        {
            app.on_key(key.code);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal as TTerm;
    use ratatui::backend::TestBackend;

    fn test_catalog() -> Catalog {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
        Catalog::load_dir(&dir).expect("seed catalog loads")
    }

    #[test]
    fn keystrokes_drive_the_core_session() {
        let catalog = test_catalog();
        let mut app = App::new(&catalog);
        // Categories pane starts on CPU; move to Motherboard, enter
        // items, select the first board.
        app.on_key(KeyCode::Down);
        assert_eq!(app.listing(), Listing::Category(Category::Motherboard));
        app.on_key(KeyCode::Enter);
        app.on_key(KeyCode::Enter);
        let parts = app.session.selected_parts();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].category, Category::Motherboard);
    }

    #[test]
    fn render_shows_categories_and_verdict() {
        let catalog = test_catalog();
        let mut app = App::new(&catalog);
        let backend = TestBackend::new(120, 32);
        let mut terminal = TTerm::new(backend).expect("test terminal");
        terminal.draw(|frame| app.draw(frame)).expect("draw");
        let buffer = terminal.backend().buffer().clone();
        let text: String = buffer
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect();
        assert!(text.contains("Motherboard"), "categories rendered");
        assert!(text.contains("Laptop Selector"), "selector rendered");
        assert!(text.contains("Verdict"), "verdict rendered");
    }
}
