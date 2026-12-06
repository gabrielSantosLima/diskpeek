//! Platform-specific directory enumeration.
//!
//! Windows uses `FindFirstFileExW` and reads sizes from the directory entry.
//! Unix uses `std::fs`, which is the baseline for the Linux backend.

use std::path::Path;

/// One directory entry as returned by the platform enumerator.
pub struct NativeEntry {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
    pub reparse: bool,
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::enumerate;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::enumerate;

#[cfg(windows)]
pub fn same_filesystem(_root: &Path, _candidate: &Path) -> bool {
    true
}

#[cfg(unix)]
pub fn same_filesystem(root: &Path, candidate: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let root_dev = match std::fs::metadata(root) {
        Ok(metadata) => metadata.dev(),
        Err(_) => return true,
    };
    let candidate_dev = match std::fs::metadata(candidate) {
        Ok(metadata) => metadata.dev(),
        Err(_) => return false,
    };
    root_dev == candidate_dev
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn same_filesystem_for_the_temp_dir() {
        let dir = std::env::temp_dir();
        assert!(same_filesystem(&dir, &dir));
    }
}

#[cfg(not(any(windows, unix)))]
compile_error!("diskpeek supports Windows and Unix only");
