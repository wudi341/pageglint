# Review and regression record

## Review target

Built commit `d14cc70` offline from a fresh Git clone. This is a separate
review pass by the implementer, with independent process-level tests.
No external reviewer or third-party audit is claimed. The release binary
was tested through its CLI and Linux system calls. Rust 1.80.0 also
compiled and ran the unit tests.

## Findings

1. **Unnecessary work after concurrent changes.** Pausing the first
   `mincore` and truncating a 4 GiB sparse file yielded exit 1 and no
   partial totals, but still made 256 calls. A 64 MiB reproduction for
   shrink, growth, replacement and same-size rewrite made four calls in
   every case. Verify descriptor metadata between windows so early
   changes stop further work.
2. **Access time side effect.** On a local Linux filesystem, both a
   directory and a regular file with deliberately old access times
   acquired new access times after a default scan. Request `O_NOATIME`
   on Linux and fall back on permission denial. No universal guarantee
   is possible for all filesystems or platforms.

## Other checks

- Read-only inspection of a non-owned, non-writable file failed explicitly
  with zero measured pages. No synthetic 100% value was reported.
- Injected `EAGAIN` in the second `mincore` and saw both mappings released,
  the descriptor closed and the entire file excluded. Injected `EIO` in
  file advice and observed the matching return code in the diagnostic.
  A one-shot injected unmap failure was retried on drop and reported.
- A sparse 4 GiB + 1 file fit within a 48 MiB address-space limit. The
  final one-byte resident tail was counted correctly.
- Reviewed FFI lifetimes, error paths, directory identity checks, output
  escaping, cache action preconditions and the single locked dependency.

The Linux regression harness is [tests/linux.py](../tests/linux.py).
It uses disposable files, a traced child and child-only resource limits.

## Resolution

The Linux backend now requests `O_NOATIME` on files and directories and
retries without it on `EPERM`. Both old timestamps were preserved on the
local fixtures. A trace also confirmed the fallback and the subsequent
visibility check for an unowned file.

The common window iterator checks size, device, inode, link count, mtime
and ctime before continuing and at the end. All four race cases stopped
after one window, returned status 1 and contributed zero counts. A separate
truncate during positional warming returned an error without a signal.
No mechanism here creates an atomic filesystem or page-cache snapshot.

## Additional Darwin review

[XNU's mincore](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/kern_mman.c)
rounds the mapped extent in user pages but reports in the smaller of
user and kernel pages. On a mixed-size configuration, sizing the flags
only from the user page could let the syscall overrun the buffer. The
Darwin backend now reads both [Mach size variables](https://github.com/apple-oss-distributions/xnu/blob/main/libsyscall/mach/mach_init.c).
It provides the full window capacity, then counts only the logical
extent. Synthetic tests check 4 and 16 KiB pages in both orders. These
are portability checks, with no claim of reproducing the issue on hardware.
