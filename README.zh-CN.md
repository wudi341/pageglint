# Pageglint

[English](README.md) · [基准报告](docs/benchmarks.md) · [与 vmtouch 的差异](docs/research.md)

Pageglint 用来查看文件或整个目录树有多少页已经驻留在操作系统的页缓存中。
默认只读打开普通文件，通过 `mmap` 和 `mincore` 查询，不读取文件内容。
面向 64 位 Linux 和 macOS，仅依赖 `libc`，不锁页，不启动后台服务。

## 安装与使用

在源码目录中使用 Rust 1.80 或更高版本。

```sh
cargo install --locked --path .
pageglint ./src
pageglint -v Cargo.toml README.md
pageglint --json ./src ./tests
```

也可以执行 `cargo build --release --locked`，直接运行
`./target/release/pageglint`。如果下载了适合本机的二进制包，解压后即可运行。

假设系统页大小为 4 KiB，一个 4,109 字节的文件只有尾页驻留，逐文件输出形如

```text
 50.00%  1/2 pages  13/4109 B  "example.dat"
```

百分比按**页数**计算。驻留字节数只算文件范围内的字节，因此此处只有 13 字节。
结果描述采样时刻的文件页状态，无法据此确定某个进程独占多少内存。

## 命令行

```text
pageglint [OPTIONS] [--] PATH...
```

| 参数 | 行为 |
| --- | --- |
| 默认 | 递归扫描多个文件或目录并汇总 |
| `-v`、`--verbose` | 增加逐文件行，转义路径中的特殊字符 |
| `--json` | 输出一个汇总 JSON 对象，不能与 `-v` 合用 |
| `-f`、`--follow` | 跟随符号链接，可能走出原目录树 |
| `-t`、`--warm` | 每次最多读取 128 KiB，预热单文件后重新测量 |
| `-e`、`--evict` | 请求回收单文件缓存，实测请求后仍驻留的页数 |
| `-h`、`--help` 或 `-V`、`--version` | 帮助或版本 |
| `--` | 结束选项，例如 `pageglint -- -report` |

退出码 0 表示扫描完成，1 表示有错误或只得到部分结果，2 表示参数错误。
诊断信息写入标准错误，未出错的文件仍计入汇总。单纯跳过条目不会导致失败。
自动化使用时应同时检查退出码和 `errors`。

JSON 中 `files` 和 `directories` 表示已测量文件和已打开目录数。
`skipped_symlinks`、`skipped_duplicates`、`skipped_special` 分别统计跳过的符号链接、
重复项和特殊文件。`page_size` 以字节计，`resident_pages / total_pages` 为驻留页比例，
`resident_bytes / total_bytes` 为文件逻辑字节数之比。`resident_percent` 是页百分比。
空文件计一个文件、零页。总页数为零时，百分比在文本中显示 `n/a`，在 JSON 中为
`null`。`mode` 标明操作，`elapsed_ms` 记录耗时。

## 预热与回收

两项操作互斥，只接受一个硬链接数为 1 的普通文件。禁止同时使用 `--follow`，
拒绝目录、末级符号链接和特殊文件。请使用可信的父目录。大文件或稀疏文件预热
可能带来大量 I/O。回收会影响同一个文件的其他读者。可用以下临时文件试验。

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

Linux 通过 `posix_fadvise(POSIX_FADV_DONTNEED)` 给出建议，脏页、尾页或正在使用的页
可能保留。macOS 对只读共享映射使用 `msync(MS_INVALIDATE)`，可能触发同步回写。
工具不写入文件内容，也没有清空全局缓存的功能。操作成功无法保证页一定被回收或持续驻留。
中途出错时，已经发生的读取或回收请求无法撤销。

## 如何理解结果

- 按设备号和 inode 去重，覆盖硬链接、重复根目录和目录环。默认跳过扫描遇到的符号链接
  和参数末级符号链接。显式路径中的上级组件按系统规则解析。开启 `-f` 后无法解析的链接报错。
- 每次最多映射 16 MiB。页大小为 4 KiB 时，标志缓冲区为 4 KiB。遍历需保存已见文件标识
  和待访问目录路径。稀疏文件按逻辑长度扫描，空洞也消耗扫描时间。虚拟文件系统可能给出
  不代表真实内容的长度。
- 不解引用文件映射。预热使用按偏移读取。检测到大小、时间戳、标识或链接数变化时舍弃该文件。
  结果不具有原子性，元数据复核无法捕获全部并发变化。
- Linux 可能隐藏非本人所有文件的真实驻留情况。无法通过文件描述符确认有效写权限时，
  工具保守地报错并排除该文件。部分旧内核、只读挂载和特殊权限配置也会触发此限制。
  Linux 尽量使用 `O_NOATIME`，仍无法保证所有环境的访问时间都不变。
- Darwin 使用用户页和内核页两者中较小的值作为报告粒度。
  [工程记录](HANDOFF.md)区分了本机执行、交叉检查和 CI。基准数据仅来自 Linux。

[开发与测试命令](README.md#development) · [审查与回归](docs/review.md) · [CI](.github/workflows/ci.yml)

## 许可与致谢

本项目按 [BSD-3-Clause](LICENSE) 发布。设计受 Doug Hoyte 及其他贡献者开发的
[vmtouch](https://github.com/hoytech/vmtouch) 启发，Rust 实现独立编写。
参见[原始许可全文](licenses/vmtouch-BSD-3-Clause.txt)和[第三方声明](THIRD-PARTY.md)。
