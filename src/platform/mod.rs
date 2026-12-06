//! Platform-specific directory enumeration.
//!
//! Windows uses `FindFirstFileExW` and reads sizes from the directory entry.
//! Unix uses `std::fs`, which is the baseline for the Linux backend.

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

#[cfg(not(any(windows, unix)))]
compile_error!("diskpeek supports Windows and Unix only");
