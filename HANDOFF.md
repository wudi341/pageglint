# Pageglint engineering log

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
