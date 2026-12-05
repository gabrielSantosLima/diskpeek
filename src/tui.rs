use std::env;
use std::fs;
use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use crossterm::cursor::{Hide, Show};
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
    MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, TableState, Wrap};
use ratatui::{Frame, Terminal};

use crate::human;
use crate::logo::Logo;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortMode {
    Size,
    Name,
    Modified,
}

impl SortMode {
    fn next(self) -> Self {
        match self {
            SortMode::Size => SortMode::Name,
            SortMode::Name => SortMode::Modified,
            SortMode::Modified => SortMode::Size,
        }
    }

    fn label(self) -> &'static str {
        match self {
            SortMode::Size => "size",
            SortMode::Name => "name",
            SortMode::Modified => "modified",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeKind {
    Dark,
    Light,
}

struct Theme {
    bg: Color,
    fg: Color,
    muted: Color,
    border: Color,
    accent: Color,
    accent2: Color,
    selection: Color,
}

impl Theme {
    fn dark() -> Self {
        Self {
            bg: Color::Rgb(13, 16, 23),
            fg: Color::Rgb(238, 241, 247),
            muted: Color::Rgb(154, 162, 180),
            border: Color::Rgb(42, 49, 64),
            accent: Color::Rgb(42, 75, 215),
            accent2: Color::Rgb(34, 184, 207),
            selection: Color::Rgb(28, 42, 94),
        }
    }

    fn light() -> Self {
        Self {
            bg: Color::Rgb(246, 247, 251),
            fg: Color::Rgb(17, 19, 26),
            muted: Color::Rgb(91, 97, 114),
            border: Color::Rgb(223, 227, 236),
            accent: Color::Rgb(42, 75, 215),
            accent2: Color::Rgb(18, 112, 127),
            selection: Color::Rgb(227, 233, 255),
        }
    }

    fn base(&self) -> Style {
        Style::default().bg(self.bg).fg(self.fg)
    }
}

struct Entry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    size: Option<u64>,
    modified: Option<SystemTime>,
    hidden: bool,
}

struct App {
    dir: PathBuf,
    entries: Vec<Entry>,
    selected: usize,
    hidden: bool,
    sort: SortMode,
    filter: String,
    filter_mode: bool,
    show_help: bool,
    note: Option<String>,
    theme_kind: ThemeKind,
    tick: u64,
    unicode: bool,
    threads: usize,
    logo: Logo,
    table: TableState,
    list_chunk: Rect,
}

impl App {
    fn new() -> io::Result<Self> {
        let dir = env::current_dir()?;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let unicode = env::var("DISKPEEK_ASCII").ok().as_deref() != Some("1")
            && !matches!(env::var("TERM").as_deref(), Ok("dumb"));
        let mut app = Self {
            dir,
            entries: Vec::new(),
            selected: 0,
            hidden: false,
            sort: SortMode::Size,
            filter: String::new(),
            filter_mode: false,
            show_help: false,
            note: None,
            theme_kind: detect_theme(),
            tick: 0,
            unicode,
            threads,
            logo: Logo::new(),
            table: TableState::default(),
            list_chunk: Rect::default(),
        };
        app.refresh();
        Ok(app)
    }

    fn refresh(&mut self) {
        self.entries.clear();
        match fs::read_dir(&self.dir) {
            Ok(reader) => {
                for item in reader.flatten() {
                    let name = item.file_name().to_string_lossy().to_string();
                    let path = item.path();
                    let metadata = match item.metadata() {
                        Ok(metadata) => metadata,
                        Err(_) => continue,
                    };
                    let is_dir = metadata.is_dir();
                    let hidden = name.starts_with('.') || is_hidden(&metadata);
                    let size = if is_dir { None } else { Some(metadata.len()) };
                    self.entries.push(Entry {
                        name,
                        path,
                        is_dir,
                        size,
                        modified: metadata.modified().ok(),
                        hidden,
                    });
                }
                self.note = None;
            }
            Err(err) => {
                self.note = Some(format!("cannot read directory: {err}"));
            }
        }
        self.apply_filter_sort();
    }

    fn apply_filter_sort(&mut self) {
        let needle = self.filter.to_lowercase();
        self.entries.retain(|entry| {
            if entry.hidden && !self.hidden {
                return false;
            }
            if needle.is_empty() {
                true
            } else {
                fuzzy_match(&needle, &entry.name.to_lowercase())
            }
        });

        let sort = self.sort;
        self.entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| match sort {
                    SortMode::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    SortMode::Size => match (a.size, b.size) {
                        (Some(x), Some(y)) => y.cmp(&x),
                        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    },
                    SortMode::Modified => b.modified.cmp(&a.modified),
                })
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        if self.selected >= self.entries.len() {
            self.selected = self.entries.len().saturating_sub(1);
        }
        self.sync_table();
    }

    fn sync_table(&mut self) {
        if self.entries.is_empty() {
            self.table.select(None);
        } else {
            self.table.select(Some(self.selected));
        }
    }

    fn open_selected(&mut self) {
        if let Some(entry) = self.entries.get(self.selected) {
            if entry.is_dir {
                self.dir = entry.path.clone();
                self.selected = 0;
                self.filter.clear();
                self.refresh();
            }
        }
    }

    fn go_up(&mut self) {
        if let Some(parent) = self.dir.parent() {
            if parent != self.dir {
                self.dir = parent.to_path_buf();
                self.selected = 0;
                self.filter.clear();
                self.refresh();
            }
        }
    }

    fn move_selection(&mut self, delta: i32) {
        if self.entries.is_empty() {
            return;
        }
        let last = self.entries.len() as i32 - 1;
        let next = (self.selected as i32 + delta).clamp(0, last);
        self.selected = next as usize;
        self.sync_table();
    }
}

pub fn run() -> io::Result<()> {
    if !io::stdout().is_terminal() {
        eprintln!(
            "diskpeek: interactive mode needs a terminal. Use `diskpeek scan <path>` instead."
        );
        return Ok(());
    }

    let mut app = App::new()?;

    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            LeaveAlternateScreen,
            DisableMouseCapture,
            Show
        );
        hook(info);
    }));

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture, Hide)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let result = event_loop(&mut terminal, &mut app);

    disable_raw_mode().ok();
    let _ = execute!(
        terminal.backend_mut(),
        DisableMouseCapture,
        LeaveAlternateScreen,
        Show
    );
    terminal.show_cursor().ok();

    result
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> io::Result<()> {
    loop {
        terminal.draw(|frame| ui(frame, app))?;
        app.tick = app.tick.wrapping_add(1);

        if event::poll(Duration::from_millis(90))? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    if handle_key(app, key.code, key.modifiers) {
                        return Ok(());
                    }
                }
                Event::Mouse(mouse) => handle_mouse(app, mouse),
                _ => {}
            }
        }
    }
}

fn handle_key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) -> bool {
    if modifiers.contains(KeyModifiers::CONTROL) && code == KeyCode::Char('c') {
        return true;
    }

    if app.show_help {
        if matches!(code, KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q')) {
            app.show_help = false;
        }
        return false;
    }

    if app.filter_mode {
        match code {
            KeyCode::Esc => {
                app.filter_mode = false;
                app.filter.clear();
                app.apply_filter_sort();
            }
            KeyCode::Enter => {
                app.filter_mode = false;
            }
            KeyCode::Backspace => {
                app.filter.pop();
                app.selected = 0;
                app.apply_filter_sort();
            }
            KeyCode::Char(c) => {
                app.filter.push(c);
                app.selected = 0;
                app.apply_filter_sort();
            }
            _ => {}
        }
        return false;
    }

    match code {
        KeyCode::Char('q') => return true,
        KeyCode::Char('?') => app.show_help = true,
        KeyCode::Up | KeyCode::Char('k') => app.move_selection(-1),
        KeyCode::Down | KeyCode::Char('j') => app.move_selection(1),
        KeyCode::PageUp => app.move_selection(-10),
        KeyCode::PageDown => app.move_selection(10),
        KeyCode::Home | KeyCode::Char('g') => {
            app.selected = 0;
            app.sync_table();
        }
        KeyCode::End | KeyCode::Char('G') => {
            app.selected = app.entries.len().saturating_sub(1);
            app.sync_table();
        }
        KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => app.open_selected(),
        KeyCode::Backspace | KeyCode::Left | KeyCode::Char('u') => app.go_up(),
        KeyCode::Char('h') => {
            app.hidden = !app.hidden;
            app.apply_filter_sort();
        }
        KeyCode::Char('o') => {
            app.sort = app.sort.next();
            app.apply_filter_sort();
        }
        KeyCode::Char('t') => {
            app.theme_kind = match app.theme_kind {
                ThemeKind::Dark => ThemeKind::Light,
                ThemeKind::Light => ThemeKind::Dark,
            };
        }
        KeyCode::Char('/') => {
            app.filter_mode = true;
            app.filter.clear();
        }
        KeyCode::Char('s') => {
            app.note = Some("size scan arrives in M4".to_string());
        }
        _ => {}
    }
    false
}

fn handle_mouse(app: &mut App, mouse: MouseEvent) {
    match mouse.kind {
        MouseEventKind::ScrollDown => app.move_selection(3),
        MouseEventKind::ScrollUp => app.move_selection(-3),
        MouseEventKind::Down(MouseButton::Left) => {
            let area = app.list_chunk;
            if mouse.row >= area.y + 2 && mouse.row < area.y + area.height {
                let index = (mouse.row - area.y - 2) as usize + app.table.offset();
                if index < app.entries.len() {
                    app.selected = index;
                    app.sync_table();
                }
            }
        }
        _ => {}
    }
}

fn ui(frame: &mut Frame, app: &mut App) {
    let theme = match app.theme_kind {
        ThemeKind::Dark => Theme::dark(),
        ThemeKind::Light => Theme::light(),
    };
    frame.render_widget(Block::default().style(theme.base()), frame.area());

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(frame.area());

    render_header(frame, app, &theme, chunks[0]);
    render_main(frame, app, &theme, chunks[1]);
    render_footer(frame, app, &theme, chunks[2]);
    render_status(frame, app, &theme, chunks[3]);

    if app.show_help {
        render_help(frame, app, &theme);
    }
}

fn render_header(frame: &mut Frame, app: &App, theme: &Theme, area: Rect) {
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(14), Constraint::Min(0)])
        .split(area);

    let logo_lines: Vec<Line> = app
        .logo
        .frame(app.tick, app.unicode)
        .iter()
        .map(|row| {
            let spans: Vec<Span> = row
                .iter()
                .map(|cell| {
                    let color = if cell.ch == ' ' {
                        theme.bg
                    } else if cell.depth > 0.3 {
                        theme.accent2
                    } else if cell.depth > -0.3 {
                        theme.accent
                    } else {
                        theme.muted
                    };
                    Span::styled(cell.ch.to_string(), Style::default().fg(color))
                })
                .collect();
            Line::from(spans)
        })
        .collect();
    frame.render_widget(Paragraph::new(logo_lines).style(theme.base()), columns[0]);

    let title = Line::from(vec![
        Span::styled(
            "diskpeek",
            Style::default()
                .fg(theme.accent2)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  v{}", env!("CARGO_PKG_VERSION")),
            Style::default().fg(theme.muted),
        ),
    ]);
    let crumb = Line::from(Span::styled(
        app.dir.display().to_string(),
        Style::default().fg(theme.fg),
    ));
    let meta = Line::from(vec![
        Span::styled(
            format!("{} threads", app.threads),
            Style::default().fg(theme.muted),
        ),
        Span::styled("  ·  ", Style::default().fg(theme.border)),
        Span::styled(
            format!("sort: {}", app.sort.label()),
            Style::default().fg(theme.muted),
        ),
        Span::styled("  ·  ", Style::default().fg(theme.border)),
        Span::styled(
            format!("hidden: {}", if app.hidden { "on" } else { "off" }),
            Style::default().fg(theme.muted),
        ),
    ]);

    let info = Paragraph::new(vec![title, crumb, meta])
        .style(theme.base())
        .block(
            Block::default()
                .borders(Borders::BOTTOM)
                .border_style(Style::default().fg(theme.border)),
        );
    frame.render_widget(info, columns[1]);
}

fn render_main(frame: &mut Frame, app: &mut App, theme: &Theme, area: Rect) {
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
        .split(area);
    app.list_chunk = columns[0];

    let header = Row::new(vec![
        Cell::from("Name"),
        Cell::from(Line::from("Size").alignment(Alignment::Right)),
        Cell::from("Modified"),
    ])
    .style(
        Style::default()
            .fg(theme.muted)
            .add_modifier(Modifier::BOLD),
    );

    let rows: Vec<Row> = app
        .entries
        .iter()
        .map(|entry| {
            let icon = if entry.is_dir { "▸" } else { "•" };
            let name = format!("{} {}", icon, entry.name);
            let size = entry
                .size
                .map(human)
                .unwrap_or_else(|| "not scanned".to_string());
            let modified = entry
                .modified
                .map(fmt_time)
                .unwrap_or_else(|| "—".to_string());
            let row_style = if entry.hidden {
                Style::default().fg(theme.muted)
            } else {
                Style::default().fg(theme.fg)
            };
            Row::new(vec![
                Cell::from(name),
                Cell::from(Line::from(size).alignment(Alignment::Right))
                    .style(Style::default().fg(theme.muted)),
                Cell::from(modified).style(Style::default().fg(theme.muted)),
            ])
            .style(row_style)
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Min(20),
            Constraint::Length(12),
            Constraint::Length(17),
        ],
    )
    .header(header)
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.border))
            .title(format!(" Items ({}) ", app.entries.len())),
    )
    .row_highlight_style(
        Style::default()
            .bg(theme.selection)
            .fg(theme.fg)
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("› ")
    .style(theme.base());

    frame.render_stateful_widget(table, columns[0], &mut app.table);
    render_details(frame, app, theme, columns[1]);
}

fn render_details(frame: &mut Frame, app: &App, theme: &Theme, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border))
        .title(" Details ");

    let lines = if let Some(entry) = app.entries.get(app.selected) {
        let kind = if entry.is_dir { "Directory" } else { "File" };
        let size = entry
            .size
            .map(human)
            .unwrap_or_else(|| "not scanned yet".to_string());
        let modified = entry
            .modified
            .map(fmt_time)
            .unwrap_or_else(|| "—".to_string());
        vec![
            Line::from(Span::styled(
                entry.name.clone(),
                Style::default()
                    .fg(theme.accent2)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::raw(""),
            Line::from(vec![
                Span::styled("Type     ", Style::default().fg(theme.muted)),
                Span::styled(kind, Style::default().fg(theme.fg)),
            ]),
            Line::from(vec![
                Span::styled("Size     ", Style::default().fg(theme.muted)),
                Span::styled(size, Style::default().fg(theme.fg)),
            ]),
            Line::from(vec![
                Span::styled("Modified ", Style::default().fg(theme.muted)),
                Span::styled(modified, Style::default().fg(theme.fg)),
            ]),
            Line::raw(""),
            Line::from(Span::styled("Path", Style::default().fg(theme.muted))),
            Line::from(Span::styled(
                entry.path.display().to_string(),
                Style::default().fg(theme.fg),
            )),
            Line::raw(""),
            Line::from(Span::styled(
                "M2 scaffold: folder sizes arrive with the scanner (M4).",
                Style::default().fg(theme.muted),
            )),
        ]
    } else {
        vec![Line::from(Span::styled(
            "Nothing selected.",
            Style::default().fg(theme.muted),
        ))]
    };

    frame.render_widget(
        Paragraph::new(lines)
            .style(theme.base())
            .block(block)
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn render_footer(frame: &mut Frame, app: &App, theme: &Theme, area: Rect) {
    let line = if app.filter_mode {
        Line::from(vec![
            Span::styled("filter: ", Style::default().fg(theme.muted)),
            Span::styled(
                format!("{}█", app.filter),
                Style::default().fg(theme.accent2),
            ),
            Span::styled(
                "  (enter apply · esc cancel)",
                Style::default().fg(theme.muted),
            ),
        ])
    } else {
        Line::from(vec![
            Span::styled("↑↓/jk", Style::default().fg(theme.accent)),
            Span::styled(" move  ", Style::default().fg(theme.muted)),
            Span::styled("⏎", Style::default().fg(theme.accent)),
            Span::styled(" open  ", Style::default().fg(theme.muted)),
            Span::styled("⌫", Style::default().fg(theme.accent)),
            Span::styled(" up  ", Style::default().fg(theme.muted)),
            Span::styled("h", Style::default().fg(theme.accent)),
            Span::styled(" hidden  ", Style::default().fg(theme.muted)),
            Span::styled("o", Style::default().fg(theme.accent)),
            Span::styled(" sort  ", Style::default().fg(theme.muted)),
            Span::styled("/", Style::default().fg(theme.accent)),
            Span::styled(" filter  ", Style::default().fg(theme.muted)),
            Span::styled("?", Style::default().fg(theme.accent)),
            Span::styled(" help  ", Style::default().fg(theme.muted)),
            Span::styled("q", Style::default().fg(theme.accent)),
            Span::styled(" quit", Style::default().fg(theme.muted)),
        ])
    };
    frame.render_widget(Paragraph::new(line).style(theme.base()), area);
}

fn render_status(frame: &mut Frame, app: &App, theme: &Theme, area: Rect) {
    let text = if let Some(note) = &app.note {
        note.clone()
    } else {
        format!(
            "ready · {} items · {}",
            app.entries.len(),
            app.dir.display()
        )
    };
    let line = Line::from(vec![
        Span::styled("● ", Style::default().fg(theme.accent2)),
        Span::styled(text, Style::default().fg(theme.muted)),
    ]);
    frame.render_widget(Paragraph::new(line).style(theme.base()), area);
}

fn render_help(frame: &mut Frame, app: &App, theme: &Theme) {
    let area = centered_rect(66, 78, frame.area());
    frame.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.accent))
        .title(" Help ")
        .style(theme.base());
    let mut lines = vec![
        Line::from(Span::styled(
            "diskpeek — interactive (M2 scaffold)",
            Style::default()
                .fg(theme.accent2)
                .add_modifier(Modifier::BOLD),
        )),
        Line::raw(""),
    ];
    let keys = [
        ("↑ ↓ / j k", "move selection"),
        ("Enter / → / l", "open folder"),
        ("Backspace / ← / u", "go up"),
        ("h", "show or hide hidden items"),
        ("o", "cycle sort (size, name, modified)"),
        ("/", "fuzzy filter"),
        ("t", "toggle light/dark override"),
        ("s", "scan sizes (arrives in M4)"),
        ("?", "toggle this help"),
        ("q", "quit"),
    ];
    for (key, action) in keys {
        lines.push(Line::from(vec![
            Span::styled(format!("{key:<20}"), Style::default().fg(theme.accent)),
            Span::styled(action, Style::default().fg(theme.fg)),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        "Starts in the current working directory. Read-only.",
        Style::default().fg(theme.muted),
    )));
    if !app.unicode {
        lines.push(Line::from(Span::styled(
            "ASCII fallback active (DISKPEEK_ASCII=1).",
            Style::default().fg(theme.muted),
        )));
    }

    frame.render_widget(
        Paragraph::new(lines)
            .style(theme.base())
            .block(block)
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);
    let horizontal = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1]);
    horizontal[1]
}

fn fuzzy_match(needle: &str, haystack: &str) -> bool {
    let mut chars = haystack.chars();
    needle.chars().all(|needle| chars.any(|c| c == needle))
}

fn fmt_time(time: SystemTime) -> String {
    let datetime = time::OffsetDateTime::from(time);
    match datetime.format(&time::format_description::well_known::Rfc3339) {
        Ok(text) => text.chars().take(16).collect::<String>().replace('T', " "),
        Err(_) => "—".to_string(),
    }
}

fn detect_theme() -> ThemeKind {
    if let Ok(value) = env::var("COLORFGBG") {
        if let Some(background) = value.split(';').next_back() {
            if let Ok(code) = background.trim().parse::<u8>() {
                if code == 7 || code == 15 {
                    return ThemeKind::Light;
                }
            }
        }
    }
    ThemeKind::Dark
}

#[cfg(windows)]
fn is_hidden(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    metadata.file_attributes() & 0x2 != 0
}

#[cfg(not(windows))]
fn is_hidden(_metadata: &fs::Metadata) -> bool {
    false
}
