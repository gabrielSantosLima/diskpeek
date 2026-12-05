use clap::{Parser, Subcommand};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::ffi::{c_void, OsString};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use std::{mem, ptr};

mod logo;
mod scanner;
mod tui;

// ===================== Win32 FFI =====================

const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const FIND_EX_INFO_BASIC: u32 = 1;
const SEARCH_NAME_MATCH: u32 = 0;
const LARGE_FETCH: u32 = 0x2;

#[allow(non_snake_case, clippy::upper_case_acronyms)]
#[repr(C)]
struct FILETIME {
    dwLowDateTime: u32,
    dwHighDateTime: u32,
}

#[allow(non_snake_case)]
#[repr(C)]
struct WIN32_FIND_DATAW {
    dwFileAttributes: u32,
    ftCreationTime: FILETIME,
    ftLastAccessTime: FILETIME,
    ftLastWriteTime: FILETIME,
    nFileSizeHigh: u32,
    nFileSizeLow: u32,
    dwReserved0: u32,
    dwReserved1: u32,
    cFileName: [u16; 260],
    cAlternateFileName: [u16; 14],
}

#[link(name = "kernel32")]
extern "system" {
    fn FindFirstFileExW(
        lpFileName: *const u16,
        fInfoLevelId: u32,
        lpFindFileData: *mut WIN32_FIND_DATAW,
        fSearchOp: u32,
        lpSearchFilter: *const c_void,
        dwAdditionalFlags: u32,
    ) -> isize;
    fn FindNextFileW(hFindFile: isize, lpFindFileData: *mut WIN32_FIND_DATAW) -> i32;
    fn FindClose(hFindFile: isize) -> i32;
}

struct NativeEntry {
    name: String,
    size: u64,
    is_dir: bool,
    reparse: bool,
}

fn wide_name(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// Native enumeration of a directory. The size comes straight from the
/// directory entry (no per-file `stat`). Returns the entries and the number of
/// errors.
fn enumerate(dir: &Path) -> (Vec<NativeEntry>, u64) {
    let mut wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
    if wide.last().is_none_or(|&c| c != b'\\' as u16) {
        wide.push(b'\\' as u16);
    }
    wide.push(b'*' as u16);
    wide.push(0);

    let mut data: WIN32_FIND_DATAW = unsafe { mem::zeroed() };
    let handle = unsafe {
        FindFirstFileExW(
            wide.as_ptr(),
            FIND_EX_INFO_BASIC,
            &mut data,
            SEARCH_NAME_MATCH,
            ptr::null(),
            LARGE_FETCH,
        )
    };
    let mut entries = Vec::new();
    if handle == -1 {
        return (entries, 1);
    }

    loop {
        let name = wide_name(&data.cFileName);
        if name != "." && name != ".." {
            let attrs = data.dwFileAttributes;
            entries.push(NativeEntry {
                name,
                size: ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64),
                is_dir: attrs & FILE_ATTRIBUTE_DIRECTORY != 0,
                reparse: attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0,
            });
        }
        if unsafe { FindNextFileW(handle, &mut data) } == 0 {
            break;
        }
    }
    unsafe { FindClose(handle) };
    (entries, 0)
}

// ===================== CLI =====================

#[derive(Parser)]
#[command(
    name = "diskpeek",
    version,
    about = "Native multithreaded disk usage scanner",
    long_about = "Native multithreaded disk usage scanner.\n\nRun `diskpeek` with no arguments to open the interactive browser, or use a subcommand for a one-shot report."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Worker threads for scanning (0 = one per available core)
    #[arg(long, global = true, default_value_t = 0)]
    threads: usize,
}

#[derive(Subcommand)]
enum Commands {
    /// Total size, largest top-level items and largest files
    Scan {
        path: PathBuf,
        #[arg(short, long, default_value_t = 20)]
        top: usize,
    },
    /// Largest files under a path
    Big {
        path: PathBuf,
        /// Minimum size (for example 200MB, 1GB)
        #[arg(short = 'm', long, default_value = "200MB")]
        min: String,
        #[arg(short, long, default_value_t = 40)]
        top: usize,
    },
    /// Find folders by name (node_modules, venv, ...) and report their size
    Dirs {
        path: PathBuf,
        /// Comma-separated names
        #[arg(short, long, value_delimiter = ',')]
        names: Option<Vec<String>>,
        /// Minimum size (for example 100MB)
        #[arg(short = 'M', long, default_value = "100MB")]
        min: String,
        /// Match names case-sensitively
        #[arg(long)]
        case_sensitive: bool,
    },
}

#[derive(Clone)]
enum Mode {
    Scan {
        top: usize,
    },
    Big {
        min: u64,
        top: usize,
    },
    Dirs {
        names: Arc<HashSet<String>>,
        case_sensitive: bool,
    },
}

struct Config {
    root: PathBuf,
    mode: Mode,
}

struct Agg {
    bytes: u64,
    files: u64,
    dirs: u64,
    errors: u64,
    child: HashMap<OsString, u64>,
    heap: BinaryHeap<Reverse<(u64, PathBuf)>>,
    matched: Vec<PathBuf>,
    top_cap: usize,
    big_hits: u64,
}

struct Merged {
    bytes: u64,
    files: u64,
    dirs: u64,
    errors: u64,
    child: HashMap<OsString, u64>,
    heap: BinaryHeap<Reverse<(u64, PathBuf)>>,
    matched: Vec<PathBuf>,
    big_hits: u64,
}

// ===================== Helpers =====================

static THREADS: AtomicUsize = AtomicUsize::new(0);

fn num_threads() -> usize {
    let configured = THREADS.load(Ordering::Relaxed);
    if configured > 0 {
        return configured;
    }
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
}

fn human(bytes: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, units[unit])
    } else {
        format!("{:.2} {}", value, units[unit])
    }
}

fn parse_size(input: &str) -> Option<u64> {
    let s = input.trim().to_uppercase();
    let (number, multiplier): (&str, u64) = if let Some(x) = s.strip_suffix("TB") {
        (x, 1u64 << 40)
    } else if let Some(x) = s.strip_suffix("GB") {
        (x, 1u64 << 30)
    } else if let Some(x) = s.strip_suffix("MB") {
        (x, 1u64 << 20)
    } else if let Some(x) = s.strip_suffix("KB") {
        (x, 1u64 << 10)
    } else if let Some(x) = s.strip_suffix('T') {
        (x, 1u64 << 40)
    } else if let Some(x) = s.strip_suffix('G') {
        (x, 1u64 << 30)
    } else if let Some(x) = s.strip_suffix('M') {
        (x, 1u64 << 20)
    } else if let Some(x) = s.strip_suffix('K') {
        (x, 1u64 << 10)
    } else if let Some(x) = s.strip_suffix('B') {
        (x, 1)
    } else {
        (s.as_str(), 1)
    };
    let n: f64 = number.trim().parse().ok()?;
    Some((n * multiplier as f64) as u64)
}

fn ensure_dir(path: &Path) {
    if !path.is_dir() {
        eprintln!("Error: '{}' is not a valid directory.", path.display());
        std::process::exit(1);
    }
}

fn push_top(heap: &mut BinaryHeap<Reverse<(u64, PathBuf)>>, cap: usize, size: u64, path: PathBuf) {
    if cap == 0 {
        return;
    }
    if heap.len() < cap {
        heap.push(Reverse((size, path)));
    } else if let Some(Reverse((smallest, _))) = heap.peek() {
        if size > *smallest {
            heap.pop();
            heap.push(Reverse((size, path)));
        }
    }
}

fn print_top_files(heap: BinaryHeap<Reverse<(u64, PathBuf)>>) {
    let mut files: Vec<(u64, PathBuf)> = heap.into_iter().map(|Reverse(x)| x).collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (size, path) in files {
        println!("{:>10}  {}", human(size), path.display());
    }
}

// ===================== Parallel walker =====================

fn process_dir(dir: &Path, cfg: &Config, agg: &mut Agg) -> Vec<PathBuf> {
    let (entries, errors) = enumerate(dir);
    agg.errors += errors;

    if let Mode::Dirs {
        names,
        case_sensitive,
    } = &cfg.mode
    {
        if let Some(nm) = dir.file_name() {
            let raw = nm.to_string_lossy();
            let key = if *case_sensitive {
                raw.to_string()
            } else {
                raw.to_lowercase()
            };
            if names.contains(&key) {
                agg.matched.push(dir.to_path_buf());
            }
        }
    }

    let is_scan = matches!(&cfg.mode, Mode::Scan { .. });
    let big_min = match &cfg.mode {
        Mode::Big { min, .. } => Some(*min),
        _ => None,
    };

    let mut subdirs: Vec<PathBuf> = Vec::new();
    for e in entries {
        if e.is_dir {
            agg.dirs += 1;
            if !e.reparse {
                subdirs.push(dir.join(&e.name));
            }
        } else {
            agg.files += 1;
            agg.bytes += e.size;
            let path = dir.join(&e.name);
            match big_min {
                Some(minimum) => {
                    if e.size >= minimum {
                        agg.big_hits += 1;
                        push_top(&mut agg.heap, agg.top_cap, e.size, path.clone());
                    }
                }
                None => {
                    if is_scan {
                        push_top(&mut agg.heap, agg.top_cap, e.size, path.clone());
                    }
                }
            }
            if is_scan {
                if let Ok(rel) = path.strip_prefix(&cfg.root) {
                    if let Some(first) = rel.components().next() {
                        *agg.child.entry(first.as_os_str().to_owned()).or_insert(0) += e.size;
                    }
                }
            }
        }
    }
    subdirs
}

fn run(root: PathBuf, mode: Mode) -> Merged {
    let top_cap = match &mode {
        Mode::Scan { top } => *top,
        Mode::Big { top, .. } => *top,
        Mode::Dirs { .. } => 0,
    };
    let threads = num_threads().max(1);
    let cfg = Arc::new(Config { root, mode });
    let stack: Mutex<Vec<PathBuf>> = Mutex::new(vec![cfg.root.clone()]);
    let pending = AtomicUsize::new(1);
    let aggs: Mutex<Vec<Agg>> = Mutex::new(Vec::with_capacity(threads));

    std::thread::scope(|s| {
        for _ in 0..threads {
            let cfg = &cfg;
            let stack = &stack;
            let pending = &pending;
            let aggs = &aggs;
            s.spawn(move || {
                let mut agg = Agg {
                    bytes: 0,
                    files: 0,
                    dirs: 0,
                    errors: 0,
                    child: HashMap::new(),
                    heap: BinaryHeap::new(),
                    matched: Vec::new(),
                    top_cap,
                    big_hits: 0,
                };
                loop {
                    let next = { stack.lock().unwrap().pop() };
                    match next {
                        Some(dir) => {
                            let subdirs = process_dir(&dir, cfg, &mut agg);
                            if !subdirs.is_empty() {
                                pending.fetch_add(subdirs.len(), Ordering::SeqCst);
                                stack.lock().unwrap().extend(subdirs);
                            }
                            pending.fetch_sub(1, Ordering::SeqCst);
                            if pending.load(Ordering::SeqCst) == 0 {
                                break;
                            }
                        }
                        None => {
                            if pending.load(Ordering::SeqCst) == 0 {
                                break;
                            }
                            std::thread::yield_now();
                        }
                    }
                }
                aggs.lock().unwrap().push(agg);
            });
        }
    });

    let mut m = Merged {
        bytes: 0,
        files: 0,
        dirs: 0,
        errors: 0,
        child: HashMap::new(),
        heap: BinaryHeap::new(),
        matched: Vec::new(),
        big_hits: 0,
    };
    for a in aggs.into_inner().unwrap() {
        m.bytes += a.bytes;
        m.files += a.files;
        m.dirs += a.dirs;
        m.errors += a.errors;
        for (k, v) in a.child {
            *m.child.entry(k).or_insert(0) += v;
        }
        for Reverse((size, path)) in a.heap {
            push_top(&mut m.heap, top_cap, size, path);
        }
        m.matched.extend(a.matched);
        m.big_hits += a.big_hits;
    }
    m
}

fn dir_size(dir: &Path) -> u64 {
    let (entries, _) = enumerate(dir);
    let mut total = 0u64;
    let mut subs = Vec::new();
    for e in entries {
        if e.is_dir {
            if !e.reparse {
                subs.push(dir.join(&e.name));
            }
        } else {
            total += e.size;
        }
    }
    for s in subs {
        total += dir_size(&s);
    }
    total
}

// ===================== Commands =====================

fn run_scan(root: &Path, top: usize) {
    let start = Instant::now();
    let m = run(root.to_path_buf(), Mode::Scan { top });

    println!("Path    : {}", root.display());
    println!("Total   : {} ({} bytes)", human(m.bytes), m.bytes);
    println!("Files   : {}", m.files);
    println!("Folders : {}", m.dirs);
    println!("Errors  : {} (access denied etc.)", m.errors);
    println!("Time    : {:.2?}", start.elapsed());
    println!("Threads : {}", num_threads());

    let mut children: Vec<(OsString, u64)> = m.child.into_iter().collect();
    children.sort_by(|a, b| b.1.cmp(&a.1));
    println!(
        "\n== Largest top-level items ({} of {}) ==",
        top.min(children.len()),
        children.len()
    );
    for (name, size) in children.into_iter().take(top) {
        println!("{:>10}  {}", human(size), name.to_string_lossy());
    }

    println!("\n== Largest files (top {}) ==", top);
    print_top_files(m.heap);
}

fn run_big(root: &Path, min: &str, top: usize) {
    let min_bytes = match parse_size(min) {
        Some(v) => v,
        None => {
            eprintln!("Error: invalid minimum size '{}'.", min);
            std::process::exit(1);
        }
    };
    let start = Instant::now();
    let m = run(
        root.to_path_buf(),
        Mode::Big {
            min: min_bytes,
            top,
        },
    );

    println!("Path    : {}", root.display());
    println!("Minimum : {}", human(min_bytes));
    println!("Matches : {} (showing top {})", m.big_hits, top);
    println!("Errors  : {} (access denied etc.)", m.errors);
    println!("Time    : {:.2?}\n", start.elapsed());
    print_top_files(m.heap);
}

fn run_dirs(root: &Path, names: Option<Vec<String>>, min: &str, case_sensitive: bool) {
    let min_bytes = match parse_size(min) {
        Some(v) => v,
        None => {
            eprintln!("Error: invalid minimum size '{}'.", min);
            std::process::exit(1);
        }
    };
    let names = names.unwrap_or_else(|| {
        vec![
            "node_modules".to_string(),
            "venv".to_string(),
            ".venv".to_string(),
            "envs".to_string(),
        ]
    });
    let set: HashSet<String> = names
        .iter()
        .map(|n| {
            if case_sensitive {
                n.clone()
            } else {
                n.to_lowercase()
            }
        })
        .collect();

    let start = Instant::now();
    let m = run(
        root.to_path_buf(),
        Mode::Dirs {
            names: Arc::new(set),
            case_sensitive,
        },
    );

    let matched = &m.matched;
    let cursor = AtomicUsize::new(0);
    let results_mutex: Mutex<Vec<(PathBuf, u64)>> = Mutex::new(Vec::new());
    let workers = num_threads().min(matched.len().max(1));
    std::thread::scope(|s| {
        for _ in 0..workers {
            let cursor = &cursor;
            let results_mutex = &results_mutex;
            s.spawn(move || loop {
                let i = cursor.fetch_add(1, Ordering::SeqCst);
                if i >= matched.len() {
                    break;
                }
                let d = &matched[i];
                let size = dir_size(d);
                if size >= min_bytes {
                    results_mutex.lock().unwrap().push((d.clone(), size));
                }
            });
        }
    });
    let mut results = results_mutex.into_inner().unwrap();
    results.sort_by(|a, b| b.1.cmp(&a.1));

    println!("Path    : {}", root.display());
    println!("Names   : {}", names.join(", "));
    println!("Minimum : {}", human(min_bytes));
    println!("Matches : {} folders (above minimum)\n", results.len());
    for (path, size) in &results {
        println!("{:>10}  {}", human(*size), path.display());
    }
    println!("\nTime    : {:.2?}", start.elapsed());
}

fn main() {
    let cli = Cli::parse();
    if cli.threads > 0 {
        THREADS.store(cli.threads, Ordering::Relaxed);
    }
    match cli.command {
        None => {
            if let Err(err) = tui::run() {
                eprintln!("Error: {err}");
                std::process::exit(1);
            }
        }
        Some(Commands::Scan { path, top }) => {
            ensure_dir(&path);
            run_scan(&path, top);
        }
        Some(Commands::Big { path, min, top }) => {
            ensure_dir(&path);
            run_big(&path, &min, top);
        }
        Some(Commands::Dirs {
            path,
            names,
            min,
            case_sensitive,
        }) => {
            ensure_dir(&path);
            run_dirs(&path, names, &min, case_sensitive);
        }
    }
}
