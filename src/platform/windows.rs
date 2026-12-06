use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::{mem, ptr};

use super::NativeEntry;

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

fn wide_name(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// Native enumeration of a directory. The size comes straight from the
/// directory entry (no per-file `stat`). Returns the entries and the number of
/// errors.
pub fn enumerate(dir: &Path) -> (Vec<NativeEntry>, u64) {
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
