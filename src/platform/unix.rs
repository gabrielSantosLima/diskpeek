use std::fs;
use std::path::Path;

use super::NativeEntry;

/// Enumerate a directory with `std::fs`. Sizes come from `metadata`, so this is
/// slower than the Windows directory-entry path; it is the baseline for Linux.
pub fn enumerate(dir: &Path) -> (Vec<NativeEntry>, u64) {
    let mut entries = Vec::new();
    let mut errors = 0u64;

    let reader = match fs::read_dir(dir) {
        Ok(reader) => reader,
        Err(_) => return (entries, 1),
    };

    for item in reader {
        let item = match item {
            Ok(item) => item,
            Err(_) => {
                errors += 1;
                continue;
            }
        };

        let name = item.file_name().to_string_lossy().to_string();
        let file_type = match item.file_type() {
            Ok(file_type) => file_type,
            Err(_) => {
                errors += 1;
                continue;
            }
        };
        let is_dir = file_type.is_dir();
        let reparse = file_type.is_symlink();
        let size = if is_dir || reparse {
            0
        } else {
            match item.metadata() {
                Ok(metadata) => metadata.len(),
                Err(_) => {
                    errors += 1;
                    continue;
                }
            }
        };

        entries.push(NativeEntry {
            name,
            size,
            is_dir,
            reparse,
        });
    }

    (entries, errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumerates_a_temp_dir() {
        let dir = std::env::temp_dir().join(format!("diskpeek-unix-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), b"hello").unwrap();
        std::fs::create_dir(dir.join("sub")).unwrap();

        let (entries, errors) = enumerate(&dir);
        assert_eq!(errors, 0);

        let file = entries.iter().find(|entry| entry.name == "a.txt");
        assert!(file.is_some(), "a.txt missing");
        assert_eq!(file.unwrap().size, 5);
        assert!(!file.unwrap().is_dir);

        let sub = entries.iter().find(|entry| entry.name == "sub");
        assert!(sub.is_some(), "sub missing");
        assert!(sub.unwrap().is_dir);

        std::fs::remove_dir_all(&dir).ok();
    }
}
