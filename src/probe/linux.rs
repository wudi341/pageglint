use std::fs::{File, Metadata};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;

pub(super) fn page_sizes() -> (usize, usize) {
    // SAFETY: sysconf takes a defined scalar configuration key.
    let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    let size = usize::try_from(size).unwrap_or_default();
    (size, size)
}

pub(super) fn check_visibility(file: &File, meta: &Metadata) -> io::Result<()> {
    // Linux can silently report all ones for a readable but non-owned file.
    // Check the actual descriptor, including ACLs, without opening for write.
    // SAFETY: geteuid has no arguments or preconditions.
    if meta.uid() == unsafe { libc::geteuid() } {
        return Ok(());
    }
    // SAFETY: fd is borrowed and the empty C string remains valid. This
    // syscall takes an int, a path pointer and two int arguments.
    let result = unsafe {
        libc::syscall(
            libc::SYS_faccessat2,
            file.as_raw_fd(),
            c"".as_ptr(),
            libc::W_OK,
            libc::AT_EMPTY_PATH | libc::AT_EACCESS,
        )
    };
    if result != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "unverified residency (Linux may mask mincore for non-owners, write access check failed: {})",
                io::Error::last_os_error()
            ),
        ));
    }
    Ok(())
}

pub(super) fn evict(file: &File, before: &Metadata) -> io::Result<()> {
    let len = libc::off_t::try_from(before.len())
        .map_err(|_| io::Error::other("file length exceeds off_t"))?;
    // SAFETY: the descriptor is live, and the advice covers only this
    // file's initial extent. posix_fadvise returns an error number directly.
    let rc = unsafe { libc::posix_fadvise(file.as_raw_fd(), 0, len, libc::POSIX_FADV_DONTNEED) };
    if rc != 0 {
        let err = io::Error::from_raw_os_error(rc);
        return Err(io::Error::new(err.kind(), format!("posix_fadvise: {err}")));
    }
    super::verify_unchanged(before, &file.metadata()?)
}
