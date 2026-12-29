//! Darwin can invalidate pages through a live shared mapping. This can
//! synchronously write back dirty pages and does not guarantee eviction.

use super::{sys_error, Mapping, WINDOW};
use std::fs::{File, Metadata};
use std::io;

pub(super) fn check_visibility(_: &File, _: &Metadata) -> io::Result<()> {
    Ok(())
}

pub(super) fn evict(file: &File, size: u64) -> io::Result<()> {
    let mut offset = 0;
    while offset < size {
        let len = (size - offset).min(WINDOW as u64) as usize;
        let map = Mapping::open(file, offset, len)?;
        // SAFETY: addr and len are the exact live mapping range.
        if unsafe { libc::msync(map.addr, len, libc::MS_INVALIDATE) } != 0 {
            return Err(sys_error("msync(MS_INVALIDATE)"));
        }
        map.close()?;
        offset += len as u64;
    }
    Ok(())
}
