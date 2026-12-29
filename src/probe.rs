//! A mapping is an address range for the kernel. It is never a Rust slice.
//! In particular a concurrent truncate cannot cause a load past the new EOF.

use std::fs::{File, Metadata};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::ptr;

#[cfg_attr(target_os = "linux", path = "probe/linux.rs")]
#[cfg_attr(target_os = "macos", path = "probe/macos.rs")]
mod platform;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Mode {
    #[default]
    Inspect,
    Warm,
    Evict,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Inspect => "inspect",
            Self::Warm => "warm",
            Self::Evict => "evict",
        }
    }
}

const WINDOW: usize = 16 * 1024 * 1024;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub pages: u128,
    pub resident_pages: u128,
    pub bytes: u128,
    pub resident_bytes: u128,
}

impl Counts {
    fn record(&mut self, flags: &[u8], bytes: usize, page_size: usize) {
        debug_assert_eq!(flags.len(), bytes.div_ceil(page_size));
        let hot: usize = flags.iter().map(|v| (v & 1) as usize).sum();
        let padding = if flags.last().is_some_and(|v| v & 1 != 0) {
            flags.len() * page_size - bytes
        } else {
            0
        };
        self.pages += flags.len() as u128;
        self.resident_pages += hot as u128;
        self.bytes += bytes as u128;
        self.resident_bytes += (hot * page_size - padding) as u128;
    }
}

pub struct Probe {
    page_size: usize,
    flags: Vec<u8>,
}

impl Probe {
    pub fn new() -> io::Result<Self> {
        // SAFETY: sysconf takes a defined, scalar configuration key.
        let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        if size <= 0 || WINDOW % size as usize != 0 {
            return Err(io::Error::other(format!("unsupported page size {size}")));
        }
        let page_size = size as usize;
        Ok(Self {
            page_size,
            flags: vec![0; WINDOW / page_size],
        })
    }

    pub fn page_size(&self) -> usize {
        self.page_size
    }

    pub fn measure(&mut self, file: &File, before: &Metadata, mode: Mode) -> io::Result<Counts> {
        if !before.is_file() {
            return Err(io::Error::other("expected a regular file"));
        }
        if mode != Mode::Inspect && before.nlink() != 1 {
            return Err(io::Error::other("cache actions require a single-link file"));
        }
        if before.len() != 0 {
            platform::check_visibility(file, before)?;
            match mode {
                Mode::Inspect => {}
                Mode::Warm => warm(file, before)?,
                Mode::Evict => platform::evict(file, before)?,
            }
        }

        let mut counts = Counts::default();
        for_windows(file, before, |offset, len| {
            let flags = &mut self.flags[..len.div_ceil(self.page_size)];
            let map = Mapping::open(file, offset, len)?;
            // SAFETY: mmap returned a live, aligned range. The private page
            // size comes from sysconf. flags has one byte per page including
            // the partial tail. Darwin takes char*, Linux unsigned char*.
            let result = unsafe { libc::mincore(map.addr, len, flags.as_mut_ptr().cast()) };
            if result != 0 {
                return Err(sys_error("mincore"));
            }
            map.close()?;
            counts.record(flags, len, self.page_size);
            Ok(())
        })?;
        Ok(counts)
    }
}

// Positional reads turn a concurrent truncation into an I/O result.
// Reading through mmap here could instead terminate the process with SIGBUS.
fn warm(file: &File, before: &Metadata) -> io::Result<()> {
    let mut buffer = vec![0; 128 * 1024];
    for_windows(file, before, |mut offset, mut remaining| {
        while remaining != 0 {
            let len = remaining.min(buffer.len());
            file.read_exact_at(&mut buffer[..len], offset)?;
            offset += len as u64;
            remaining -= len;
        }
        Ok(())
    })
}

fn for_windows(
    file: &File,
    before: &Metadata,
    mut visit: impl FnMut(u64, usize) -> io::Result<()>,
) -> io::Result<()> {
    let mut offset = 0;
    while offset < before.len() {
        if offset != 0 {
            verify_unchanged(before, &file.metadata()?)?;
        }
        let len = (before.len() - offset).min(WINDOW as u64) as usize;
        visit(offset, len)?;
        offset += len as u64;
    }
    // Includes files that were empty at open.
    verify_unchanged(before, &file.metadata()?)
}

fn verify_unchanged(a: &Metadata, b: &Metadata) -> io::Result<()> {
    if a.dev() != b.dev()
        || a.ino() != b.ino()
        || a.nlink() != b.nlink()
        || a.len() != b.len()
        || a.mtime() != b.mtime()
        || a.mtime_nsec() != b.mtime_nsec()
        || a.ctime() != b.ctime()
        || a.ctime_nsec() != b.ctime_nsec()
    {
        return Err(io::Error::other("file changed during scan"));
    }
    Ok(())
}

fn sys_error(call: &str) -> io::Error {
    let cause = io::Error::last_os_error();
    io::Error::new(cause.kind(), format!("{call}: {cause}"))
}

struct Mapping {
    addr: *mut libc::c_void,
    len: usize,
}

impl Mapping {
    fn open(file: &File, offset: u64, len: usize) -> io::Result<Self> {
        let offset = libc::off_t::try_from(offset)
            .map_err(|_| io::Error::other("file offset exceeds off_t"))?;
        // SAFETY: the OS selects an unused address. The fd is live and
        // read-only. This module never dereferences the returned pointer.
        let addr = unsafe {
            libc::mmap(
                ptr::null_mut(),
                len,
                libc::PROT_READ,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                offset,
            )
        };
        if addr == libc::MAP_FAILED {
            return Err(sys_error("mmap"));
        }
        Ok(Self { addr, len })
    }

    fn close(mut self) -> io::Result<()> {
        self.unmap()
    }

    fn unmap(&mut self) -> io::Result<()> {
        if self.len != 0 {
            // SAFETY: this is the original mapping. Setting len to zero
            // disarms Drop after a successful unmap.
            if unsafe { libc::munmap(self.addr, self.len) } != 0 {
                return Err(sys_error("munmap"));
            }
            self.len = 0;
        }
        Ok(())
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        let _ = self.unmap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_bits_are_not_residency() {
        let mut result = Counts::default();
        result.record(&[0x80, 0x02, 0xff, 0x01], 3 * 16384 + 5, 16384);
        assert_eq!(
            result,
            Counts {
                pages: 4,
                resident_pages: 2,
                bytes: 3 * 16384 + 5,
                resident_bytes: 16384 + 5,
            }
        );
    }

    #[test]
    fn account_for_a_cold_partial_tail_once() {
        let mut result = Counts::default();
        result.record(&[1, 1], 8192, 4096);
        result.record(&[1, 0], 4097, 4096);
        assert_eq!(result.pages, 4);
        assert_eq!(result.bytes, 12289);
        assert_eq!(result.resident_pages, 3);
        assert_eq!(result.resident_bytes, 12288);
    }
}
