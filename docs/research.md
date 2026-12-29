# Design notes and upstream behavior

Pageglint is an independent Rust implementation inspired by **Doug Hoyte
and the vmtouch contributors**. No vmtouch implementation, tests or manual
text are incorporated. Reference programs are built in separate checkouts
and are never linked into or distributed with Pageglint.

## Reference snapshot

Reviewed [vmtouch.c](https://github.com/hoytech/vmtouch/blob/af86e27675843b3c7e4ddfee66ddbaf44eff43c4/vmtouch.c),
[manual](https://github.com/hoytech/vmtouch/blob/af86e27675843b3c7e4ddfee66ddbaf44eff43c4/vmtouch.pod)
and [license](https://github.com/hoytech/vmtouch/blob/af86e27675843b3c7e4ddfee66ddbaf44eff43c4/LICENSE)
from the same commit. The binary identifies itself as 1.3.1. The following
observations combine source review and read-only checks with the C build
on Linux. No reference lock, daemon, touch or eviction mode was run.

| Area | vmtouch at this commit | Pageglint design |
| --- | --- | --- |
| Default | Recurses, opens read-only, maps a range using shared read-only pages and queries one byte of flags per page | Query in bounded, aligned windows. Never load through a mapped pointer |
| Counters | Includes a file before open. Rounds sizes to pages. A warning can still yield exit 0 | Count only complete observations. Also sum logical bytes, clipping each partial resident tail. Return 1 on incomplete scans |
| Links | Skips symlinks unless `-f`. Records device and inode for link counts above one. `-h` disables deduplication | Track all file and directory identities including repeated roots. `-h` prints help |
| Size and selection | `-m`, `-p`, `-i`, `-I`, `-F` and batch controls. Manual says 500M by default, source initializes the limit to `SIZE_MAX` | Full regular files, including sparse files. No fixed file size cutoff or range language |
| Reporting | `-v` charts, `-q` suppression, `-o kv` summary | Per-file text or aggregate JSON. Undefined percentage for zero pages |
| Cache effects | `-t` dereferences the mapping once per page. `-e` uses platform invalidation or advice. Also supports locking and daemon operation | Explicit, single-file operations. Bounded positional reads tolerate truncation. Measure residency after advice without assuming success |
| Special files | Can handle Linux block devices | Skip special files. No locks, daemon, device I/O or global cache operation |

Local probes used 4 KiB pages. Two names for one 4097-byte sparse file
produced two pages by default and four with `-h`. A link back to its
directory terminated under `-f`. An unreadable file contributed to the
file count and a missing path returned 0 with a warning. With a skipped
symlink as the only input, `-o kv` printed a NaN percentage. The invalid
combination `-q -v` returned 1. These are observations of the pinned build,
not interface guarantees for other versions.

## Kernel contracts

* [Linux mincore(2)](https://man7.org/linux/man-pages/man2/mincore.2.html)
  and [Darwin mincore(2)](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/man/man2/mincore.2)
  take byte lengths. Only bit zero denotes residency. Mappings start on a
  runtime page boundary. The last page counts even if only one byte exists.
* [Linux mm/mincore.c](https://github.com/torvalds/linux/blob/master/mm/mincore.c)
  can synthesize an all-resident vector when disclosure is restricted.
  A readable file descriptor alone does not establish observability.
* [Linux posix_fadvise(2)](https://man7.org/linux/man-pages/man2/posix_fadvise.2.html)
  describes advisory discard and its dirty/partial-page limits.
  [Darwin msync(2)](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/man/man2/msync.2)
  and the [XNU implementation](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/kern_mman.c)
  describe invalidation and possible synchronous writeback. Neither API
  guarantees what a later residency query will see.

## Prior Rust tools

* [pagers 0.2.3](https://github.com/LilDojd/pagers/tree/bced04321618bfee72e73995a632d0b27f7a2b81)
  has parallel traversal, interactive views and more cache controls. Its
  noninteractive query path can use Linux `cachestat` or fall back to
  `mincore`. Compare the aggregate query with redirected output.
* [KenForever1/vmtouch-rs](https://github.com/KenForever1/vmtouch-rs/tree/8dc59b303771085de82e824691419791b0e542bc)
  contains two executables. At this revision the vmtouch entry point uses
  a fixed input and enables touching by default. Use the fincore executable
  only on private disposable files. It opens them read/write, takes file
  arguments and passes the page count as the byte length to `mincore`.
  Multi-page fixtures can expose this units mismatch.

## Attribution and redistribution

The [BSD 3-Clause license](https://opensource.org/license/bsd-3-clause)
covers vmtouch. Its LICENSE and C header identify 2009–2023, newer than
the dates in its README. The original notice, conditions and disclaimer
are preserved in [licenses/vmtouch-BSD-3-Clause.txt](../licenses/vmtouch-BSD-3-Clause.txt).
For a redistribution of upstream material, retain these in source and
reproduce them in binary distribution materials. Permission is required
to use the copyright holder's or contributors' names for endorsement.
This acknowledgment does not imply endorsement. Pageglint's own
[license](../LICENSE) is BSD-3-Clause as well.
