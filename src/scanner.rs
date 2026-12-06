//! Background size scanner for the interactive mode.
//!
//! The scanner walks the current folder on worker threads and reports progress
//! over a channel, so the UI never blocks. It computes the recursive size of
//! every directory it visits and returns them in one map, which the UI caches.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type ScanResult = (PathBuf, u64, HashMap<PathBuf, u64>);

pub enum ScanEvent {
    Progress {
        files: u64,
        dirs: u64,
        bytes: u64,
        done: u64,
        total: u64,
        current: PathBuf,
    },
    Done {
        sizes: HashMap<PathBuf, u64>,
        files: u64,
        dirs: u64,
        bytes: u64,
        elapsed: Duration,
    },
    Cancelled,
}

pub fn spawn(root: PathBuf, threads: usize, cancel: Arc<AtomicBool>, tx: Sender<ScanEvent>) {
    std::thread::spawn(move || run(root, threads, cancel, tx));
}

fn run(root: PathBuf, threads: usize, cancel: Arc<AtomicBool>, tx: Sender<ScanEvent>) {
    let started = Instant::now();
    let (entries, _) = crate::platform::enumerate(&root);

    let mut files = 0u64;
    let mut dirs = 0u64;
    let mut bytes = 0u64;
    let mut done = 0u64;
    let mut sizes: HashMap<PathBuf, u64> = HashMap::new();
    let mut tasks: Vec<PathBuf> = Vec::new();

    for entry in entries {
        let path = root.join(&entry.name);
        if entry.is_dir {
            dirs += 1;
            if entry.reparse || !crate::platform::same_filesystem(&root, &path) {
                done += 1;
            } else {
                tasks.push(path);
            }
        } else {
            files += 1;
            bytes += entry.size;
            done += 1;
            sizes.insert(path, entry.size);
        }
    }

    let total = (done + tasks.len() as u64).max(1);
    let files_atomic = Arc::new(AtomicU64::new(files));
    let dirs_atomic = Arc::new(AtomicU64::new(dirs));
    let bytes_atomic = Arc::new(AtomicU64::new(bytes));
    let done_atomic = Arc::new(AtomicU64::new(done));
    let queue = Arc::new(Mutex::new(tasks));
    let results: Arc<Mutex<Vec<ScanResult>>> = Arc::new(Mutex::new(Vec::new()));
    let scan_root = Arc::new(root.clone());

    let workers = threads.max(1).min(queue.lock().unwrap().len().max(1));

    std::thread::scope(|scope| {
        for _ in 0..workers {
            let queue = Arc::clone(&queue);
            let cancel = Arc::clone(&cancel);
            let files = Arc::clone(&files_atomic);
            let dirs = Arc::clone(&dirs_atomic);
            let bytes = Arc::clone(&bytes_atomic);
            let done = Arc::clone(&done_atomic);
            let results = Arc::clone(&results);
            let scan_root = Arc::clone(&scan_root);
            let tx = tx.clone();

            scope.spawn(move || loop {
                let task = { queue.lock().unwrap().pop() };
                let Some(dir) = task else { break };
                if cancel.load(Ordering::Relaxed) {
                    break;
                }

                let mut local_sizes = HashMap::new();
                let mut last_emit = Instant::now();
                let size = scan_tree(
                    scan_root.as_path(),
                    &dir,
                    &cancel,
                    &files,
                    &dirs,
                    &bytes,
                    &done,
                    total,
                    &mut local_sizes,
                    &mut last_emit,
                    &tx,
                );
                local_sizes.insert(dir.clone(), size);
                results
                    .lock()
                    .unwrap()
                    .push((dir.clone(), size, local_sizes));
                done.fetch_add(1, Ordering::Relaxed);

                let _ = tx.send(ScanEvent::Progress {
                    files: files.load(Ordering::Relaxed),
                    dirs: dirs.load(Ordering::Relaxed),
                    bytes: bytes.load(Ordering::Relaxed),
                    done: done.load(Ordering::Relaxed),
                    total,
                    current: dir,
                });
            });
        }
    });

    if cancel.load(Ordering::Relaxed) {
        let _ = tx.send(ScanEvent::Cancelled);
        return;
    }

    let collected: Vec<_> = results.lock().unwrap().drain(..).collect();
    for (child, size, local) in collected {
        sizes.insert(child, size);
        sizes.extend(local);
    }
    sizes.insert(root.clone(), bytes_atomic.load(Ordering::Relaxed));

    let _ = tx.send(ScanEvent::Done {
        sizes,
        files: files_atomic.load(Ordering::Relaxed),
        dirs: dirs_atomic.load(Ordering::Relaxed),
        bytes: bytes_atomic.load(Ordering::Relaxed),
        elapsed: started.elapsed(),
    });
}

#[allow(clippy::too_many_arguments)]
fn scan_tree(
    root: &Path,
    dir: &Path,
    cancel: &AtomicBool,
    files: &AtomicU64,
    dirs: &AtomicU64,
    bytes: &AtomicU64,
    done: &AtomicU64,
    total: u64,
    sizes: &mut HashMap<PathBuf, u64>,
    last_emit: &mut Instant,
    tx: &Sender<ScanEvent>,
) -> u64 {
    if cancel.load(Ordering::Relaxed) {
        return 0;
    }

    let (entries, _) = crate::platform::enumerate(dir);
    let mut total_bytes = 0u64;
    let mut subdirs = Vec::new();

    for entry in entries {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let path = dir.join(&entry.name);
        if entry.is_dir {
            dirs.fetch_add(1, Ordering::Relaxed);
            if !entry.reparse {
                subdirs.push(path);
            }
        } else {
            files.fetch_add(1, Ordering::Relaxed);
            bytes.fetch_add(entry.size, Ordering::Relaxed);
            total_bytes += entry.size;
        }
    }

    if last_emit.elapsed() >= Duration::from_millis(120) {
        let _ = tx.send(ScanEvent::Progress {
            files: files.load(Ordering::Relaxed),
            dirs: dirs.load(Ordering::Relaxed),
            bytes: bytes.load(Ordering::Relaxed),
            done: done.load(Ordering::Relaxed),
            total,
            current: dir.to_path_buf(),
        });
        *last_emit = Instant::now();
    }

    for sub in subdirs {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if !crate::platform::same_filesystem(root, &sub) {
            continue;
        }
        let size = scan_tree(
            root, &sub, cancel, files, dirs, bytes, done, total, sizes, last_emit, tx,
        );
        sizes.insert(sub, size);
        total_bytes += size;
    }

    total_bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_a_temp_tree() {
        let dir = std::env::temp_dir().join(format!("diskpeek-scan-test-{}", std::process::id()));
        let sub = dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(dir.join("a.txt"), b"hello").unwrap();
        std::fs::write(sub.join("b.txt"), b"world!").unwrap();

        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        spawn(dir.clone(), 2, cancel, tx);

        let mut result = None;
        for _ in 0..100 {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(ScanEvent::Done { sizes, .. }) => {
                    result = Some(sizes);
                    break;
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }

        let sizes = result.expect("scan should finish");
        assert_eq!(sizes.get(&dir).copied(), Some(11));
        assert_eq!(sizes.get(&sub).copied(), Some(6));
        assert_eq!(sizes.get(&dir.join("a.txt")).copied(), Some(5));

        std::fs::remove_dir_all(&dir).ok();
    }
}
