//! Descriptor-relative directory access. A child name is borrowed only
//! until the next readdir. The parent descriptor stays live for that time.

use std::ffi::{CStr, CString, OsStr};
use std::fs::{File, Metadata};
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::ptr::NonNull;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Id(libc::dev_t, libc::ino_t);

impl Id {
    pub fn check(self, meta: &Metadata) -> io::Result<()> {
        if self != Self(meta.dev() as _, meta.ino() as _) {
            return Err(io::Error::other("path replaced during scan"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct Entry<'a> {
    dir: RawFd,
    name: &'a CStr,
}

pub fn pathname(path: &Path) -> io::Result<CString> {
    CString::new(path.as_os_str().as_bytes()).map_err(Into::into)
}

impl<'a> Entry<'a> {
    pub fn root(name: &'a CStr) -> Self {
        Self {
            dir: libc::AT_FDCWD,
            name,
        }
    }

    pub fn name(self) -> &'a OsStr {
        OsStr::from_bytes(self.name.to_bytes())
    }

    pub fn inspect(self, follow: bool) -> io::Result<(Id, libc::mode_t)> {
        let mut stat = MaybeUninit::<libc::stat>::uninit();
        let flags = if follow { 0 } else { libc::AT_SYMLINK_NOFOLLOW };
        // SAFETY: the name and directory are live and stat is writable.
        let rc = unsafe { libc::fstatat(self.dir, self.name.as_ptr(), stat.as_mut_ptr(), flags) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: successful fstatat initialized the record.
        let stat = unsafe { stat.assume_init() };
        Ok((Id(stat.st_dev, stat.st_ino), stat.st_mode & libc::S_IFMT))
    }

    pub fn open(self, expected: Id, directory: bool, follow: bool) -> io::Result<(File, Metadata)> {
        // A FIFO substituted for a file must not block the scan.
        let mut flags = libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOCTTY | libc::O_NONBLOCK;
        if !follow {
            flags |= libc::O_NOFOLLOW;
        }
        if directory {
            flags |= libc::O_DIRECTORY;
        }
        // SAFETY: live directory, terminated name, no create or mode argument.
        let open = |flags| unsafe { libc::openat(self.dir, self.name.as_ptr(), flags) };
        #[cfg(target_os = "linux")]
        let fd = {
            let fd = open(flags | libc::O_NOATIME);
            // Non-owners may have read access but no permission to suppress atime.
            if fd < 0 && io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) {
                open(flags)
            } else {
                fd
            }
        };
        #[cfg(target_os = "macos")]
        let fd = open(flags);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: successful openat transferred a new owned descriptor.
        let file = unsafe { File::from_raw_fd(fd) };
        let meta = file.metadata()?;
        expected.check(&meta)?;
        if (directory && !meta.is_dir()) || (!directory && !meta.is_file()) {
            return Err(io::Error::other("file type changed during scan"));
        }
        Ok((file, meta))
    }
}

pub struct Directory {
    stream: NonNull<libc::DIR>,
    fd: RawFd,
}

impl Directory {
    pub fn new(file: File) -> io::Result<Self> {
        // SAFETY: file holds a fresh directory descriptor. On failure it
        // stays owned by File, on success closedir becomes its sole owner.
        let stream = NonNull::new(unsafe { libc::fdopendir(file.as_raw_fd()) })
            .ok_or_else(io::Error::last_os_error)?;
        let _ = file.into_raw_fd();
        // SAFETY: query the descriptor associated with the live stream.
        let fd = unsafe { libc::dirfd(stream.as_ptr()) };
        let dir = Self { stream, fd };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(dir)
    }

    pub fn next(&mut self) -> io::Result<Option<Entry<'_>>> {
        loop {
            // SAFETY: errno is thread-local. Clearing it distinguishes
            // end-of-directory from an error returned by readdir.
            unsafe {
                #[cfg(target_os = "linux")]
                {
                    *libc::__errno_location() = 0;
                }
                #[cfg(target_os = "macos")]
                {
                    *libc::__error() = 0;
                }
            }
            // SAFETY: exclusive access to a live directory stream.
            let item = unsafe { libc::readdir(self.stream.as_ptr()) };
            if item.is_null() {
                let e = io::Error::last_os_error();
                return if e.raw_os_error() == Some(0) {
                    Ok(None)
                } else {
                    Err(e)
                };
            }
            // SAFETY: readdir provides a terminated name, valid until the
            // next call or close. The returned borrow prevents both.
            let name = unsafe { CStr::from_ptr(std::ptr::addr_of!((*item).d_name).cast()) };
            if name != c"." && name != c".." {
                return Ok(Some(Entry { dir: self.fd, name }));
            }
        }
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        // SAFETY: the stream is uniquely owned and no names are borrowed.
        unsafe {
            libc::closedir(self.stream.as_ptr());
        }
    }
}
