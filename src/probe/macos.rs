//! Darwin can invalidate pages through a live shared mapping. This can
//! synchronously write back dirty pages and does not guarantee eviction.

use super::{for_windows, sys_error, Mapping};
use std::fs::{File, Metadata};
use std::io;

pub(super) fn page_sizes() -> (usize, usize) {
    // XNU mincore rounds the range to user pages but returns one byte per
    // min(user, kernel) page. libSystem exports both Mach size variables.
    extern "C" {
        static vm_kernel_page_size: libc::vm_size_t;
    }
    // SAFETY: Mach initializes both word-sized globals before main.
    unsafe { (libc::vm_page_size, vm_kernel_page_size) }
}

pub(super) fn check_visibility(_: &File, _: &Metadata) -> io::Result<()> {
    Ok(())
}

pub(super) fn evict(file: &File, before: &Metadata) -> io::Result<()> {
    for_windows(file, before, |offset, len| {
        let map = Mapping::open(file, offset, len)?;
        // SAFETY: addr and len are the exact live mapping range.
        if unsafe { libc::msync(map.addr, len, libc::MS_INVALIDATE) } != 0 {
            return Err(sys_error("msync(MS_INVALIDATE)"));
        }
        map.close()
    })
}
