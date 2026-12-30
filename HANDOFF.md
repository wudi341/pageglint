# Pageglint engineering log

**0.1.0 release record** — Local acceptance passed. The initial repository
creation issue in section 11 was resolved by the owner. See section 12
for the verified destination. The [CI history](https://github.com/wudi341/pageglint/actions/workflows/ci.yml)
and [release list](https://github.com/wudi341/pageglint/releases) show
the current remote status.

## 1 · Scope and reference checks

Started an independent Rust command-line tool for 64-bit Linux and macOS.
Reviewed and built vmtouch at `af86e27`, checked its read-only behavior and
license, and selected two Rust comparators. See [research](docs/research.md).
External checkouts and toolchains stay outside the repository.

Planned acceptance checks

- Verify page/byte accounting against isolated fixtures and independent OS
  observations, including empty, sparse, multi-window and partial pages.
- Test traversal, aliases, errors, changing files and process cleanup.
  Inspect default system calls for unintended data reads or cache changes.
- Exercise explicit cache operations only on private disposable files.
  No system cache clearing, device scans or memory locking.
- Check formatting, lints, tests and release build. Separate local execution,
  cross-compilation and native CI evidence by platform.
- Review a clean checkout, test findings, record reproducible performance
  and resource results, and check history, notices and packaged contents.
- Create a new public repository only after local acceptance. Never overwrite
  an existing repository. Verify the published commit, CI, tag and release.
  Stop publication on insufficient access or failed acceptance.

Next step is bounded, read-only residency sampling.

## 2 · Read-only probe

Implemented the mapping and residency engine with one reusable flag buffer.
Windows are at most 16 MiB. Only kernel calls see the mapping address.
Linux checks visibility on non-owned files. Size and change timestamps are
rechecked before accepting a sample. Recorded the single dependency and
its MIT notice.

Linux x86-64 checks passed with Rust 1.101.0. Two arithmetic tests cover
flag bits and partial pages, plus a local smoke test from 0 through 4 GiB
+ 1 on sparse temporary files. Clippy passed. Cargo checked the Apple
Silicon and Intel macOS targets without linking or executing them.

The current entry point is a development driver for one regular file.
Next replace it with safe traversal, argument handling and summaries.

## 3 · Traversal and reporting

The CLI now processes multiple roots and uses an iterative traversal.
Directory entries are inspected and opened relative to their live parent.
Queued directories must still match the observed device and inode.
Aliases are deduplicated across roots. Diagnostics use escaped paths on
stderr. Text and JSON distinguish skipped entries, errors and measured files.

Seven black-box tests passed on Linux, including a 48-level tree with a
12-descriptor soft limit, permission failures, links and cycles, FIFO,
non-UTF-8 names, empty files and command errors. Apple targets type-checked
during development. The test suite uses Python's standard library.

Next add explicit cache actions and verify they are isolated.

## 4 · Explicit actions

Both actions require one single-link regular file and reject following
links. Warming uses bounded positional reads. Linux advice and Darwin
mapped invalidation are in separate platform modules. The summary samples
the result after the request, including remaining pages.

Two added black-box tests passed on Linux. A separate strace check on a
private 1 MiB file observed 256 / 256 pages before, 0 / 256 after the
eviction request and 256 / 256 after warming. Default mode used no target
read or advice call. Warming made eight 128 KiB positional reads. No
memory was locked or system caches cleared. Apple Silicon Clippy passed,
with native behavior still untested here.

Next audit the committed implementation from a clean checkout. Prioritize
file changes, false positives, syscall failure paths and resource release.

## 5 · Independent checks against d14cc70

A separate clean-clone review and Linux syscall tests identified two
improvements. See [review](docs/review.md). The new regression tests
currently fail on access times and on extra windows after a change.
All four concurrent changes already discarded partial counts. Failure
cleanup and the address-space test passed. Minimum Rust 1.80.0 passed
checks and unit tests. Publication is on hold pending fixes and regression.

## 6 · Fixes and regression

Fixed both review findings. The previously failing cases now pass. A
second regression covers truncation during warming. Nine CLI tests, seven
Linux audit cases and two unit tests passed. Verified the Linux atime
permission fallback, MSRV check and Clippy on both macOS targets. These
Apple checks still involve no native execution.

Next run the isolated comparison and collect time, peak RSS and resource
release evidence for the release profile.

## 7 · Comparison

Measured release build `51a6605` against three pinned tools on Linux.
[Report](docs/benchmarks.md) and [raw samples](bench/linux-x86_64.json)
cover 18 accuracy fixtures, four timed workloads, peak RSS and trace-based
cleanup. The two mincore tools Pageglint and vmtouch matched all written
page layouts. Direct cachestat disagreed on this OverlayFS, so an
independent memfd series separates the filesystem effect. No results
are extrapolated to macOS.

Next finish usage documentation, CI and release materials, then run final
clean-build, license and sensitive-data checks before publication.

## 8 · Darwin page granularity

Further XNU review found a potential mixed-size mincore vector issue.
The native backend now distinguishes user and kernel page sizes and
reserves flags for the full aligned window. The new arithmetic test,
three-target Clippy and an Apple Silicon Rust 1.80 type check passed.
Linux keeps the same reporting granularity. The benchmark record stays
pinned to the build it measured.

Next validate the revised release binary and prepare CI and documentation.

## 9 · Usage, CI and distribution

Added English and Chinese guides covering interpretation, skips and errors,
an isolated action example and platform limitations. A read-only CI
workflow checks stable Rust on Linux and macOS and Rust 1.80 on Linux.
Pushes to main also package tested native binaries. The packaging helper
uses an explicit file list and includes the Rust standard library notices.
Actionlint 1.7.12 passed and local documentation links resolve.

Next validate a fresh checkout and packages, verify notices, audit the Git
history and inspect the authenticated publication destination. No public
repository or release has been created at this stage.

## 10 · Local acceptance for 0.1.0

A fresh offline clone of `7c48789` on Linux x86-64 passed formatting,
Clippy, 3 unit tests, 9 black-box tests, 7 Linux audit tests, release
compilation, installation and Cargo package verification. A second
build produced the same binary. The extracted archive ran successfully.
After the Darwin adjustment all 18 accuracy fixtures still matched the
recorded results. The benchmark timings belong to `51a6605`.

macOS arm64 and x86-64 were type-checked. No Apple executable has been
run locally. Native workflow results must be recorded separately.

Gitleaks 8.30.1 found no leaks in history or the extracted Linux archive.
Inspected Git identities and file lists, checked all Markdown targets and
verified both supplied notices byte-for-byte. The sole dependency is libc
0.2.192. Its downloaded checksum matches Cargo.lock. No libc advisory was
listed in RustSec snapshot `a55cc7f`. These checks cannot prove the absence
of all secrets or defects.

Local checks passed. Next create a new empty public repository only if
the destination is still unused, then verify pushed refs, native CI and
the GitHub release. There is no published version implied by this log.

## 11 · Publication stopped

On 2026-12-29 UTC both the connected provider and CLI identified the
intended personal account. The name `wudi341/pageglint` was absent from
the visible repository list and repository lookup returned 404.

The single request to create a new, empty public repository via
`POST /user/repos` returned HTTP 403 with
`Resource not accessible by integration`. Publication stopped at that
point. Subsequent read-only checks of the repository and the v0.1.0
release both returned 404 through the API and the public web URLs.
No existing repository was changed. No remote, tag, release, issue
or pull request was created. GitHub Actions did not run.

A future authorized publication needs [GitHub repository creation
access](https://docs.github.com/en/rest/repos/repos#create-a-repository-for-the-authenticated-user)
and the ability to push contents and workflows and create a release.
Recheck identity and availability before creating anything. Do not
reuse a repository that appeared in the meantime. Verify the pushed
commit and native CI before publishing, then verify the release tag,
assets and public links. The local bundles are untagged candidates.

## 12 · Resume with the owner-created repository

On 2026-12-30 UTC the owner authorized publishing to the newly created
public [wudi341/pageglint](https://github.com/wudi341/pageglint) repository,
ID 1517382577. The authenticated account and owner matched. Both the
remote refs and release list were empty at preflight.

Restored all 11 original commits through `87db501`. The stored bundle
and candidate archives passed checksum verification. The source, tests,
workflow and packaging helper match the clean acceptance build in
section 10. Git integrity, history secret scan, notice comparisons,
workflow lint, formatting and unit tests passed again. The package
manifest now identifies the verified public repository.

The release target must pass the native Linux and macOS jobs and the
minimum Rust check. Use the release notes and attached checksums to
identify the shipped binaries. Published benchmarks remain Linux-only.
