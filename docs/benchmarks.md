# Linux comparison · 2026-12-29 UTC

Pageglint and vmtouch matched the written page counts in all 18 fixtures.
On this host Pageglint used less peak RSS on large sparse inputs, at the
cost of more mapping and metadata calls. One small-file run does not
establish a speed ranking. [Raw results and all samples](../bench/linux-x86_64.json)
are available. There are no macOS timing measurements.

## Environment and versions

Linux 6.18.64 x86-64, 4 KiB pages, OverlayFS, four CPU equivalents by
cgroup quota, 16 GiB memory limit, Debian 13, GCC 14.2.0, Rust 1.101.0,
Python 3.12 and strace 6.13. No locking, global cache operation, or cache
control flags were used in this comparison. All inputs were disposable.

| Program | Revision | Command shape | Binary bytes |
| --- | --- | --- | ---: |
| Pageglint | `51a6605` | `pageglint --json PATH` | 390,944 |
| [vmtouch](https://github.com/hoytech/vmtouch/tree/af86e27675843b3c7e4ddfee66ddbaf44eff43c4) | 1.3.1 at `af86e27` | `vmtouch -o kv PATH` | 37,984 |
| [pagers](https://github.com/LilDojd/pagers/tree/bced04321618bfee72e73995a632d0b27f7a2b81) | 0.2.3 | `pagers query -o kv PATH` | 2,840,008 |
| [Rust fincore](https://github.com/KenForever1/vmtouch-rs/tree/8dc59b303771085de82e824691419791b0e542bc) | `8dc59b3` | `fincore PATH` | 1,544,104 |

Binary sizes use each project's build settings, which differ in stripping
and linking. Rust fincore here means the executable in KenForever1's tree.
It opens its inputs read/write, so keep it on private fixtures. Its table
format adds formatting work even with stdout redirected.

## Accuracy

For each row, create both an ordinary file and a Linux `memfd` of the same
length. Truncate to size, then write one byte on each designated page.
A direct [cachestat(2)](https://man7.org/linux/man-pages/man2/cachestat.2.html)
probe runs before and after all tools. Its nonempty-file results must stay
stable. The empty case is defined as zero. The memory-file probe agreed
with the written layout including logical bytes in a partial final page.
The descriptor is passed via `/proc/self/fd`, with `-f` where necessary.

Numbers below are resident pages. A single result applies to both storage
types unless the heading specifies one. All four tools reported the same
total page counts. Pageglint also matched expected logical bytes on every
input, including 13 bytes for a resident tail and 4,096 for a resident
first page of a 4,109-byte file.

| Fixture | Total | Written | Pageglint | vmtouch | pagers on overlay | pagers on memfd | Rust fincore |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Empty | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| One byte | 1 | 1 | 1 | 1 | 0 | 1 | 1 |
| Exact page | 1 | 1 | 1 | 1 | 0 | 1 | 1 |
| Only tail hot | 2 | 1 | 1 | 1 | 0 | 1 | 0 |
| Only first hot | 2 | 1 | 1 | 1 | 0 | 1 | 1 |
| Holes only | 513 | 0 | 0 | 0 | 0 | 0 | 0 |
| Every page written | 128 | 128 | 128 | 128 | 0 | 128 | 1 |
| 16 MiB + 17 B | 4,097 | 3 | 3 | 3 | 0 | 3 | 1 |
| 4 GiB + 1 B | 1,048,577 | 1 | 1 | 1 | 0 | 1 | 0 |

On this OverlayFS/kernel combination the direct `cachestat` syscall returned
zero even for freshly written data. Tracing confirmed that pagers used
that interface. This agrees with a [kernel discussion of stacked
filesystems](https://lore-kernel.gnuweeb.org/lkml/20260623111533.2285005-4-ptikhomirov%40virtuozzo.com/T/).
It is specific to this environment. On memfd, pagers matched the layout.
The [Rust fincore call](https://github.com/KenForever1/vmtouch-rs/blob/8dc59b303771085de82e824691419791b0e542bc/fincore/src/main.rs#L130-L138)
uses a page count for a byte-length parameter, explaining missed later
pages. These are snapshot checks on stable fixtures, not a universal
ground truth for cache state under eviction pressure or large folios.

## Wall time and memory

Each cell shows **median milliseconds / median peak RSS in KiB** over
eight fresh processes after one untimed answer check. The order rotates
to give each tool each position twice. The C harness measures from before
`posix_spawn` through `wait4` with a monotonic clock. This includes CLI
startup, scanning, formatting to `/dev/null` and exit. The child's
[ru_maxrss](https://man7.org/linux/man-pages/man2/getrusage.2.html)
includes runtime and shared pages. It does not measure kernel page cache
or virtual address space. A dagger marks an **incorrect resident count**
in the untimed check, making a direct speed comparison inappropriate.

| Workload | Pageglint | vmtouch | pagers | Rust fincore |
| --- | ---: | ---: | ---: | ---: |
| 4,096 one-page files | 43.327 / 1,316 | 47.203 / 768 | 45.092 / 3,346 † | 70.984 / 6,038 |
| 64 MiB fully written | 1.841 / 1,060 | 1.598 / 576 | 4.350 / 2,564 † | 1.648 / 1,752 † |
| 16 GiB + 1 B sparse | 87.119 / 1,060 | 76.210 / 4,608 | 5.698 / 2,568 † | 9.680 / 1,752 † |
| Same sparse layout on memfd | 59.578 / 1,060 | 56.077 / 4,608 | 3.864 / 2,554 | 6.004 / 1,780 † |

The first three workloads use OverlayFS. The directory is flat. Rust
fincore receives a literal `DIR/*` and enumerates it internally. Both sparse
files have only the first and last pages written. Pageglint scanned about
94,500 files/s at the median. Its directory times ranged from 37.9 to
51.1 ms, overlapping vmtouch's 37.1–72.0 ms. On the sparse memory file
pagers' single cache query had a clear advantage over page-by-page counts.
The host was shared. No CPU pinning, cold-start simulation or claims of
statistical significance are intended.

## Resource lifetime

A separate `strace -ff -yy` pass on 64 one-page files matched successful
opens to closes by target path and maps to unmaps by address and length.
Each program showed 64 opens, 64 closes, 64 file mappings and 64 matching
unmaps. Pageglint, vmtouch and Rust fincore used 64 `mincore` calls apiece.
Pagers made 64 target `cachestat` calls. This checks the observed paths
and mappings, not every allocation. Pageglint's [fault and race
tests](review.md) separately cover early returns and a 48 MiB address cap.

## Reproduction

Use Linux x86-64 with `cachestat` support and recent Linux headers, procfs,
Python 3.10+, a C compiler, Rust, and strace. Use an executable local
temporary filesystem with sparse files and enough logical file capacity.
The script creates its own temporary directory and checks assumptions
about the written layout. Other filesystems or memory pressure can break
those assumptions. Keep the comparison tools outside this checkout.

```sh
cargo build --release --locked
git clone https://github.com/hoytech/vmtouch ../vmtouch
git -C ../vmtouch checkout --detach af86e27675843b3c7e4ddfee66ddbaf44eff43c4
cc -O3 -Wall -o ../vmtouch-ref ../vmtouch/vmtouch.c
git clone https://github.com/LilDojd/pagers ../pagers
git -C ../pagers checkout --detach bced04321618bfee72e73995a632d0b27f7a2b81
cargo build --manifest-path ../pagers/Cargo.toml --locked --release --bin pagers
git clone https://github.com/KenForever1/vmtouch-rs ../vmtouch-rs
git -C ../vmtouch-rs checkout --detach 8dc59b303771085de82e824691419791b0e542bc
cargo build --manifest-path ../vmtouch-rs/Cargo.toml --locked --release -p fincore
python3 bench/run.py target/release/pageglint ../vmtouch-ref \
  ../pagers/target/release/pagers ../vmtouch-rs/target/release/fincore > results.json
```
