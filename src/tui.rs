use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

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
use ratatui::widgets::{
    Block, Borders, Cell, Clear, List, ListItem, ListState, Paragraph, Row, Table, TableState, Wrap,
};
use ratatui::{Frame, Terminal};

use crate::human;
use crate::logo::Logo;
use crate::scanner::{self, ScanEvent};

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

struct RootEntry {
    label: String,
    path: PathBuf,
}

struct ScanState {
    rx: Receiver<ScanEvent>,
    cancel: Arc<AtomicBool>,
    files: u64,
    dirs: u64,
    bytes: u64,
    done: u64,
    total: u64,
    current: PathBuf,
    started: Instant,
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
    history: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    roots: Vec<RootEntry>,
    roots_selected: usize,
    roots_state: ListState,
    show_roots: bool,
    sizes: HashMap<PathBuf, u64>,
    scan: Option<ScanState>,
    show_welcome: bool,
}

impl App {
    fn new() -> io::Result<Self> {
        let dir = env::current_dir()?;
        let threads = crate::num_threads();
        let unicode = env::var("DISKPEEK_ASCII").ok().as_deref() != Some("1")
            && !matches!(env::var("TERM").as_deref(), Ok("dumb"));
        let show_welcome = !welcome_seen();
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
            history: Vec::new(),
            forward: Vec::new(),
            roots: build_roots(),
            roots_selected: 0,
            roots_state: ListState::default(),
            show_roots: false,
            sizes: HashMap::new(),
            scan: None,
            show_welcome,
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
                    let size = if is_dir {
                        self.sizes.get(&path).copied()
                    } else {
                        Some(metadata.len())
                    };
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

    fn navigate_to(&mut self, target: PathBuf) {
        if target == self.dir {
            return;
        }
        self.history.push(self.dir.clone());
        self.forward.clear();
        self.dir = target;
        self.selected = 0;
        self.filter.clear();
        self.refresh();
    }

    fn open_selected(&mut self) {
        if let Some(entry) = self.entries.get(self.selected) {
            if entry.is_dir {
                self.navigate_to(entry.path.clone());
            }
        }
    }

    fn go_up(&mut self) {
        if let Some(parent) = self.dir.parent() {
            if parent != self.dir {
                let parent = parent.to_path_buf();
                self.navigate_to(parent);
            }
        }
    }

    fn back(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.forward.push(self.dir.clone());
            self.dir = previous;
            self.selected = 0;
            self.filter.clear();
            self.refresh();
        }
    }

    fn forward(&mut self) {
        if let Some(next) = self.forward.pop() {
            self.history.push(self.dir.clone());
            self.dir = next;
            self.selected = 0;
            self.filter.clear();
            self.refresh();
        }
    }

    fn go_home(&mut self) {
        if let Ok(home) = env::var("USERPROFILE").or_else(|_| env::var("HOME")) {
            self.navigate_to(PathBuf::from(home));
        }
    }

    fn open_roots(&mut self) {
        self.show_help = false;
        self.roots = build_roots();
        self.roots_selected = 0;
        self.roots_state.select(Some(0));
        self.show_roots = true;
    }

    fn dismiss_welcome(&mut self) {
        self.show_welcome = false;
        mark_welcome_seen();
    }

    fn move_roots(&mut self, delta: i32) {
        if self.roots.is_empty() {
            return;
        }
        let last = self.roots.len() as i32 - 1;
        let next = (self.roots_selected as i32 + delta).clamp(0, last);
        self.roots_selected = next as usize;
        self.roots_state.select(Some(self.roots_selected));
    }

    fn choose_root(&mut self) {
        if let Some(root) = self.roots.get(self.roots_selected) {
            let path = root.path.clone();
            self.show_roots = false;
            self.navigate_to(path);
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

    fn start_scan(&mut self) {
        if self.scan.is_some() {
            self.note = Some("a scan is already running".to_string());
            return;
        }

        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        scanner::spawn(self.dir.clone(), self.threads, Arc::clone(&cancel), tx);

        self.scan = Some(ScanState {
            rx,
            cancel,
            files: 0,
            dirs: 0,
            bytes: 0,
            done: 0,
            total: 0,
            current: self.dir.clone(),
            started: Instant::now(),
        });
        self.note = Some("scanning…".to_string());
    }

    fn cancel_scan(&mut self) {
        let cancel = self.scan.as_ref().map(|state| Arc::clone(&state.cancel));
        if let Some(cancel) = cancel {
            cancel.store(true, Ordering::Relaxed);
            self.note = Some("cancelling…".to_string());
        }
    }

    fn poll_scan(&mut self) {
        let Some(mut state) = self.scan.take() else {
            return;
        };
        let mut finished = false;
        let mut new_sizes = None;
        let mut note = None;

        loop {
            match state.rx.try_recv() {
                Ok(ScanEvent::Progress {
                    files,
                    dirs,
                    bytes,
                    done,
                    total,
                    current,
                }) => {
                    state.files = files;
                    state.dirs = dirs;
                    state.bytes = bytes;
                    state.done = done;
                    state.total = total;
                    state.current = current;
                }
                Ok(ScanEvent::Done {
                    sizes,
                    files,
                    dirs,
                    bytes,
                    elapsed,
                }) => {
                    state.files = files;
                    state.dirs = dirs;
                    state.bytes = bytes;
                    state.done = state.total;
                    new_sizes = Some(sizes);
                    note = Some(format!(
                        "scan complete in {elapsed:.2?}: {} files, {} folders, {}",
                        state.files,
                        state.dirs,
                        human(state.bytes)
                    ));
                    finished = true;
                }
                Ok(ScanEvent::Cancelled) => {
                    note = Some("scan cancelled".to_string());
                    finished = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    finished = true;
                    break;
                }
            }
        }

        if let Some(sizes) = new_sizes {
            self.sizes.extend(sizes);
        }
        if let Some(note) = note {
            self.note = Some(note);
        }
        if finished {
            self.apply_sizes();
        } else {
            self.scan = Some(state);
        }
    }

    fn apply_sizes(&mut self) {
        for entry in &mut self.entries {
            if entry.is_dir {
                if let Some(size) = self.sizes.get(&entry.path) {
                    entry.size = Some(*size);
                }
            }
        }
        self.apply_filter_sort();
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
        app.poll_scan();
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

    if app.show_welcome {
        app.dismiss_welcome();
        return false;
    }

    if app.show_roots {
        match code {
            KeyCode::Esc | KeyCode::Char('q') => app.show_roots = false,
            KeyCode::Up | KeyCode::Char('k') => app.move_roots(-1),
            KeyCode::Down | KeyCode::Char('j') => app.move_roots(1),
            KeyCode::Enter | KeyCode::Char(' ') => app.choose_root(),
            _ => {}
        }
        return false;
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

    if modifiers.contains(KeyModifiers::ALT) {
        match code {
            KeyCode::Left => {
                app.back();
                return false;
            }
            KeyCode::Right => {
                app.forward();
                return false;
            }
            _ => {}
        }
    }

    match code {
        KeyCode::Char('q') => {
            if let Some(state) = &app.scan {
                state.cancel.store(true, Ordering::Relaxed);
            }
            return true;
        }
        KeyCode::Esc => app.cancel_scan(),
        KeyCode::Char('?') => {
            app.show_roots = false;
            app.show_help = true;
        }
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
        KeyCode::Char('[') => app.back(),
        KeyCode::Char(']') => app.forward(),
        KeyCode::Char('~') => app.go_home(),
        KeyCode::Char('D') => app.open_roots(),
        KeyCode::Char('R') => app.refresh(),
        KeyCode::Char('s') => app.start_scan(),
        _ => {}
    }
    false
}

fn handle_mouse(app: &mut App, mouse: MouseEvent) {
    if app.show_help || app.show_roots {
        return;
    }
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
    if app.show_roots {
        render_roots(frame, app, &theme);
    }
    if app.show_welcome {
        render_welcome(frame, &theme);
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
                "Folder sizes appear after scanning with `s`.",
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
    } else if app.scan.is_some() {
        Line::from(vec![
            Span::styled("scanning…", Style::default().fg(theme.accent2)),
            Span::styled("  esc cancel  ·  q quit", Style::default().fg(theme.muted)),
        ])
    } else {
        Line::from(vec![
            Span::styled("↑↓/jk", Style::default().fg(theme.accent)),
            Span::styled(" move  ", Style::default().fg(theme.muted)),
            Span::styled("⏎", Style::default().fg(theme.accent)),
            Span::styled(" open  ", Style::default().fg(theme.muted)),
            Span::styled("⌫", Style::default().fg(theme.accent)),
            Span::styled(" up  ", Style::default().fg(theme.muted)),
            Span::styled("[/]", Style::default().fg(theme.accent)),
            Span::styled(" history  ", Style::default().fg(theme.muted)),
            Span::styled("h", Style::default().fg(theme.accent)),
            Span::styled(" hidden  ", Style::default().fg(theme.muted)),
            Span::styled("o", Style::default().fg(theme.accent)),
            Span::styled(" sort  ", Style::default().fg(theme.muted)),
            Span::styled("/", Style::default().fg(theme.accent)),
            Span::styled(" filter  ", Style::default().fg(theme.muted)),
            Span::styled("~", Style::default().fg(theme.accent)),
            Span::styled(" home  ", Style::default().fg(theme.muted)),
            Span::styled("D", Style::default().fg(theme.accent)),
            Span::styled(" roots  ", Style::default().fg(theme.muted)),
            Span::styled("?", Style::default().fg(theme.accent)),
            Span::styled(" help  ", Style::default().fg(theme.muted)),
            Span::styled("q", Style::default().fg(theme.accent)),
            Span::styled(" quit", Style::default().fg(theme.muted)),
        ])
    };
    frame.render_widget(Paragraph::new(line).style(theme.base()), area);
}

fn render_status(frame: &mut Frame, app: &App, theme: &Theme, area: Rect) {
    let line = if let Some(scan) = &app.scan {
        let ratio = if scan.total == 0 {
            0.0
        } else {
            scan.done as f64 / scan.total as f64
        };
        let bar = progress_bar(ratio, 16, app.unicode);
        let icon = spinner(scan.started.elapsed(), app.unicode);
        let text = format!(
            "scanning {icon} {} · {} files · {} folders · {} · {}/{} items · {:.1?}  {bar}",
            scan.current.display(),
            fmt_num(scan.files),
            fmt_num(scan.dirs),
            human(scan.bytes),
            scan.done.min(scan.total),
            scan.total,
            scan.started.elapsed(),
        );
        Line::from(vec![
            Span::styled("● ", Style::default().fg(theme.accent2)),
            Span::styled(text, Style::default().fg(theme.fg)),
        ])
    } else {
        let text = if let Some(note) = &app.note {
            note.clone()
        } else {
            format!(
                "ready · {} items · {}",
                app.entries.len(),
                app.dir.display()
            )
        };
        Line::from(vec![
            Span::styled("● ", Style::default().fg(theme.accent2)),
            Span::styled(text, Style::default().fg(theme.muted)),
        ])
    };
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
            "diskpeek — interactive (M4 scanning)",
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
        ("[ / ]  or Alt+←/→", "history back / forward"),
        ("~", "jump to home"),
        ("D", "open location (drives, home, WSL)"),
        ("R", "reload the current folder"),
        ("h", "show or hide hidden items"),
        ("o", "cycle sort (size, name, modified)"),
        ("/", "fuzzy filter"),
        ("t", "toggle light/dark override"),
        ("s", "scan the current folder"),
        ("Esc", "cancel a running scan"),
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

fn render_roots(frame: &mut Frame, app: &mut App, theme: &Theme) {
    let area = centered_rect(62, 64, frame.area());
    frame.render_widget(Clear, area);
    let items: Vec<ListItem> = app
        .roots
        .iter()
        .map(|root| {
            ListItem::new(Line::from(vec![
                Span::styled(
                    format!("{:<6}", root.label),
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    root.path.display().to_string(),
                    Style::default().fg(theme.fg),
                ),
            ]))
        })
        .collect();
    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.accent))
                .title(" Open location ")
                .style(theme.base()),
        )
        .highlight_style(
            Style::default()
                .bg(theme.selection)
                .fg(theme.fg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("› ");
    frame.render_stateful_widget(list, area, &mut app.roots_state);
}

fn fmt_num(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().rev().enumerate() {
        if index > 0 && index % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn progress_bar(ratio: f64, width: usize, unicode: bool) -> String {
    let ratio = ratio.clamp(0.0, 1.0);
    let filled = (ratio * width as f64).round() as usize;
    let (full, empty) = if unicode { ('█', '░') } else { ('#', '-') };
    let mut out = String::with_capacity(width + 2);
    out.push('[');
    for index in 0..width {
        out.push(if index < filled { full } else { empty });
    }
    out.push(']');
    out
}

fn spinner(elapsed: Duration, unicode: bool) -> char {
    let index = (elapsed.as_millis() / 120) as usize;
    if unicode {
        const FRAMES: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
        FRAMES[index % FRAMES.len()]
    } else {
        const FRAMES: [char; 4] = ['|', '/', '-', '\\'];
        FRAMES[index % FRAMES.len()]
    }
}

fn render_welcome(frame: &mut Frame, theme: &Theme) {
    let area = centered_rect(68, 72, frame.area());
    frame.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.accent2))
        .title(" Welcome ")
        .style(theme.base());
    let lines = vec![
        Line::from(Span::styled(
            "diskpeek",
            Style::default()
                .fg(theme.accent2)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            "Interactive disk browser · read-only",
            Style::default().fg(theme.muted),
        )),
        Line::raw(""),
        Line::from(Span::styled(
            "Move with ↑/↓ or j/k. Enter opens a folder, Backspace goes up.",
            Style::default().fg(theme.fg),
        )),
        Line::from(Span::styled(
            "Press s to scan the current folder (Esc cancels).",
            Style::default().fg(theme.fg),
        )),
        Line::from(Span::styled(
            "Use / to filter, D for drives and WSL, ? for help, q to quit.",
            Style::default().fg(theme.fg),
        )),
        Line::raw(""),
        Line::from(Span::styled(
            "The animated logo in the header turns like a product on a turntable.",
            Style::default().fg(theme.muted),
        )),
        Line::raw(""),
        Line::from(Span::styled(
            "Press any key to start.",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )),
    ];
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

fn welcome_marker() -> Option<PathBuf> {
    let base = env::var("LOCALAPPDATA")
        .ok()
        .map(PathBuf::from)
        .or_else(|| env::var("XDG_STATE_HOME").ok().map(PathBuf::from))
        .or_else(|| {
            env::var("HOME")
                .ok()
                .map(|home| PathBuf::from(home).join(".local").join("state"))
        })?;
    Some(base.join("diskpeek").join("welcome-seen"))
}

fn welcome_seen() -> bool {
    welcome_marker().map(|path| path.exists()).unwrap_or(true)
}

fn mark_welcome_seen() {
    if let Some(path) = welcome_marker() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, b"1");
    }
}

fn build_roots() -> Vec<RootEntry> {
    let mut roots = Vec::new();

    #[cfg(windows)]
    {
        for letter in b'A'..=b'Z' {
            let path = format!("{}:\\", letter as char);
            if std::path::Path::new(&path).exists() {
                roots.push(RootEntry {
                    label: format!("{}:", letter as char),
                    path: PathBuf::from(path),
                });
            }
        }
    }

    #[cfg(not(windows))]
    {
        roots.push(RootEntry {
            label: "/".to_string(),
            path: PathBuf::from("/"),
        });
    }

    if let Ok(home) = env::var("USERPROFILE").or_else(|_| env::var("HOME")) {
        roots.push(RootEntry {
            label: "home".to_string(),
            path: PathBuf::from(home),
        });
    }

    #[cfg(windows)]
    {
        let wsl = PathBuf::from(r"\\wsl$");
        if wsl.exists() {
            roots.push(RootEntry {
                label: "wsl".to_string(),
                path: wsl,
            });
        }
    }

    roots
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
