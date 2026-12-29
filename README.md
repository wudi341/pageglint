# Pageglint

[简体中文](README.zh-CN.md) · [Measurements](docs/benchmarks.md) · [Design and vmtouch comparison](docs/research.md)

How much of a file is already in the OS page cache? Pageglint answers for
one file or an entire tree on 64-bit Linux and macOS. The default scan
opens regular files read-only and queries `mmap` + `mincore` without
reading their contents. One Cargo dependency, `libc`. No daemon or locks.

## Get started

With Rust 1.80 or later, run these commands in the source directory.

```sh
cargo install --locked --path .
pageglint ./src
pageglint -v Cargo.toml README.md
pageglint --json ./src ./tests
```

To run without installing, use `cargo build --release --locked` and
`./target/release/pageglint`. A native binary archive can also be unpacked
and run directly. Use a build for your own OS and architecture.

For example, take a 4,109-byte file on a 4 KiB system with only the
last page in cache. A verbose row for this snapshot would look like this.

```text
 50.00%  1/2 pages  13/4109 B  "example.dat"
```

The percentage is a **page ratio**. The byte count includes only the
file's bytes on resident pages. It excludes padding past EOF. Neither
value measures private process memory or guarantees that the next read
will avoid I/O.

## Command line

```text
pageglint [OPTIONS] [--] PATH...
```

| Option | Effect |
| --- | --- |
| no options | Scan one or more files and directories recursively and print a summary |
| `-v`, `--verbose` | Add a row per measured file. Paths are quoted and escaped |
| `--json` | Write one aggregate JSON object. Incompatible with `-v` |
| `-f`, `--follow` | Follow symlink entries, including directory links. May leave the input tree |
| `-t`, `--warm` | Read one file in 128 KiB chunks, then measure residency |
| `-e`, `--evict` | Request single-file cache eviction, then measure remaining residency |
| `-h`, `--help` or `-V`, `--version` | Print usage or version |
| `--` | End options, e.g. `pageglint -- -report` |

**Exit codes** are 0 for a completed scan, 1 for an error or partial
result, and 2 for invalid arguments. A failed path goes to stderr. Other
inputs can still contribute to the summary. Always check the exit code.
Skips alone are successful. Output order follows traversal and may vary.

JSON keys are `mode` (`inspect`, `warm`, `evict`), `files`, `directories`,
`skipped_symlinks`, `skipped_duplicates`, `skipped_special`, `errors`,
`page_size` in bytes, `total_pages`, `resident_pages`, `total_bytes`,
`resident_bytes`, `resident_percent` and `elapsed_ms`. An empty file counts
as one file and zero pages. With no measured pages the percentage is
`null` in JSON and `n/a` in text.

### Explicit cache actions

Choose **one** of `--warm` or `--evict` and exactly one regular file with
one hard link. Directories, final symlinks, special files, multiple paths
and `--follow` are rejected. Use a trusted parent directory. Reads can
cause substantial I/O on large or sparse files. Advice can affect other
readers of the same inode and can trigger writeback. No file data is
written by Pageglint.

Try this only on a new, disposable fixture.

```sh
(
  set -eu
  d=$(mktemp -d)
  trap 'rm -f "$d/sample"; rmdir "$d"' EXIT
  dd if=/dev/zero of="$d/sample" bs=65536 count=16 2>/dev/null
  pageglint --evict "$d/sample"
  pageglint --warm "$d/sample"
)
```

Linux uses `posix_fadvise(POSIX_FADV_DONTNEED)`. Dirty, partial or busy
pages can remain. macOS uses `msync(MS_INVALIDATE)` on read-only shared
windows and may synchronously write back dirty pages. A successful call
does not guarantee eviction or continued residency. A later failure does
not undo earlier reads or advice. No system-wide cache controls are used.

## Semantics and limits

- Each device/inode pair is counted once, including aliases, overlapping
  roots and directory cycles. Symlinks encountered as entries or final
  arguments are skipped by default. Explicit ancestor components follow
  OS path resolution rules. This tool is not a filesystem sandbox.
  Broken or cyclic links that fail to resolve with `-f` are errors.
- Regular files only. Size comes from the opened descriptor. Virtual
  filesystems with synthetic lengths can give meaningless results.
  Sparse holes are included in logical length. Scanning costs time
  proportional to the page count, including holes.
- At most one 16 MiB file window is mapped at a time. The flag buffer
  needs 4 KiB on 4 KiB systems. Traversal retains unique identities and
  pending directory paths. Descriptor use is independent of tree depth.
- Mappings are never dereferenced. Warming uses positional reads to handle
  truncation as an I/O error. Detected size, timestamp, identity or link
  count changes exclude the file. Cache state can change at any moment.
  Metadata checks cannot detect every concurrent write or rename.
- Linux may mask residency of non-owned files. If a descriptor-based
  effective write-access check cannot confirm visibility, Pageglint
  reports an error and excludes that file. This is conservative on old
  kernels, read-only mounts and some capability setups. Linux requests
  `O_NOATIME` where permitted. Scans can still update access times.
- On Darwin the reporting unit is the smaller of the Mach user and
  kernel page sizes. Platform code is in [src/probe](src/probe).
  [Validation status](HANDOFF.md) distinguishes native execution from
  cross-target checks. Only Linux is represented in the benchmark data.

## Development

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
python3 tests/cli.py target/release/pageglint
# Linux x86-64 with strace and procfs
python3 tests/linux.py target/release/pageglint
```

Use Python 3.10+ for black-box checks. They create private, temporary
fixtures. The Linux suite also injects faults into traced child processes.
See the [review record](docs/review.md), [CI workflow](.github/workflows/ci.yml)
and [benchmark instructions](docs/benchmarks.md). The C file under `bench/`
is a test instrument. The application is written in Rust.

## License and credit

[BSD-3-Clause](LICENSE). Inspired by [vmtouch](https://github.com/hoytech/vmtouch)
by Doug Hoyte and contributors. Pageglint is independently implemented
and has a smaller CLI with different error and action semantics.
See [third-party notices](THIRD-PARTY.md) and the
[original BSD notice](licenses/vmtouch-BSD-3-Clause.txt).
