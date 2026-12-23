//! Mirrored in MIDI Evil and the engine. Check the opened file before reading any bytes.
use std::fs::File;
use std::path::{Path, PathBuf};

pub(super) fn open(path: &Path) -> Option<File> {
    let mut options = File::options();
    options.read(true);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Opening a FIFO swapped in after path validation must not block the worker.
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        const O_NOFOLLOW: i32 = 0x100;
        const O_NONBLOCK: i32 = 4;
        options.custom_flags(O_NOFOLLOW | O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x00200000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path).ok()?;
    if !file.metadata().ok()?.is_file() || opened_path(&file)? != path {
        return None;
    }
    Some(file)
}

#[cfg(target_os = "linux")]
fn opened_path(file: &File) -> Option<PathBuf> {
    use std::os::fd::AsRawFd;
    std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok()
}

#[cfg(target_os = "macos")]
fn opened_path(file: &File) -> Option<PathBuf> {
    use std::os::{fd::AsRawFd, unix::ffi::OsStrExt};
    const F_GETPATH: i32 = 50;
    const MAXPATHLEN: usize = 1024;
    unsafe extern "C" {
        fn fcntl(fd: i32, command: i32, ...) -> i32;
    }
    let mut buffer = [0u8; MAXPATHLEN];
    // SAFETY: file owns the descriptor throughout this call. F_GETPATH
    // writes a nul-terminated pathname into a MAXPATHLEN-byte buffer.
    if unsafe { fcntl(file.as_raw_fd(), F_GETPATH, buffer.as_mut_ptr()) } != 0 {
        return None;
    }
    let end = buffer.iter().position(|byte| *byte == 0)?;
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(&buffer[..end])))
}

#[cfg(windows)]
fn opened_path(file: &File) -> Option<PathBuf> {
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFinalPathNameByHandleW(
            handle: std::os::windows::io::RawHandle,
            path: *mut u16,
            size: u32,
            flags: u32,
        ) -> u32;
    }
    let mut buffer = vec![0u16; 32768];
    // SAFETY: the handle is borrowed from a live File and the buffer
    // length is passed in UTF-16 code units. Zero requests a normalized DOS path.
    let length = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            0,
        )
    } as usize;
    if length == 0 || length >= buffer.len() {
        return None;
    }
    Some(std::ffi::OsString::from_wide(&buffer[..length]).into())
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn opened_path(_: &File) -> Option<PathBuf> {
    None
}

// A replacement cannot preserve the aliases of a multiply linked file.
#[cfg(unix)]
pub(super) fn identity(file: &File) -> Option<(u64, u64, i64, i64)> {
    use std::os::unix::fs::MetadataExt;
    let metadata = file.metadata().ok()?;
    (metadata.nlink() == 1 && metadata.mode() & 0o7000 == 0).then(|| {
        (
            metadata.dev(),
            metadata.ino(),
            metadata.ctime(),
            metadata.ctime_nsec(),
        )
    })
}

#[cfg(windows)]
pub(super) fn identity(file: &File) -> Option<(u64, u64, i64, i64)> {
    use std::os::windows::io::{AsRawHandle, RawHandle};
    #[repr(C)]
    #[derive(Default)]
    struct Information {
        attributes: u32,
        creation: [u32; 2],
        access: [u32; 2],
        write: [u32; 2],
        volume: u32,
        size: [u32; 2],
        links: u32,
        index_high: u32,
        index_low: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandle(handle: RawHandle, information: *mut Information) -> i32;
    }
    let mut info = Information::default();
    // SAFETY: the live handle and writable BY_HANDLE_FILE_INFORMATION last through the call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || info.links != 1
    {
        return None;
    }
    Some((
        info.volume.into(),
        u64::from(info.index_high) << 32 | u64::from(info.index_low),
        info.write[0].into(),
        info.write[1].into(),
    ))
}

#[cfg(not(any(unix, windows)))]
pub(super) fn identity(_: &File) -> Option<(u64, u64, i64, i64)> {
    None
}
