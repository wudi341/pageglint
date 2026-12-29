# Changelog

## 0.1.0

- Inspect regular files and directory trees with bounded read-only
  mappings, page percentages and logical resident bytes.
- Show per-file text or aggregate JSON. Skip symlinks by default,
  deduplicate by device and inode, and report incomplete scans.
- Request warming or best-effort eviction explicitly for one file.
  No page locking, background process or global cache operation.
- Handle detected concurrent changes and conservative Linux visibility
  checks. Separate Linux and macOS kernel interfaces.

See [usage](README.md), [measurements](docs/benchmarks.md),
[validation](HANDOFF.md) and [notices](THIRD-PARTY.md).
