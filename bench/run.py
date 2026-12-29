"""Reproduce the Linux comparison in a new temporary directory."""
from collections import Counter
from contextlib import contextmanager
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys
import tempfile

PAGE = os.sysconf("SC_PAGE_SIZE")
WINDOW = 16 << 20
TOOLS = ("pageglint", "vmtouch", "pagers", "fincore")


def output(cmd, fds=()):
    return subprocess.check_output(cmd, text=True, timeout=90, pass_fds=fds)


def commands(bins, path, follow=False, tree=False):
    link = ["-f"] if follow else []
    return {
        "pageglint": [bins[0], "--json", *link, path],
        "vmtouch": [bins[1], "-o", "kv", *link, path],
        "pagers": [bins[2], "query", "-o", "kv", *link, path],
        "fincore": [bins[3], path / "*" if tree else path],
    }


def parse(tool, text):
    """Return file count, total pages, resident pages, logical resident bytes."""
    if tool == "pageglint":
        j = json.loads(text)
        assert j["errors"] == 0
        return j["files"], j["total_pages"], j["resident_pages"], j["resident_bytes"]
    if tool == "fincore":
        lines = [s.split("|") for s in text.splitlines() if s.startswith("|")][1:]
        return len(lines), sum(int(s[3]) for s in lines), sum(int(s[4]) for s in lines), None
    kv = dict(s.split("=") for s in text.split())
    key = "TotalResidentPages" if tool == "pagers" else "ResidentPages"
    return int(kv["Files"]), int(kv["TotalPages"]), int(kv[key]), None


@contextmanager
def fixture(root, name, memory, size, written):
    if memory:
        fd = os.memfd_create("pageglint-fixture")
        path = Path(f"/proc/self/fd/{fd}")
    else:
        path = root / name
        fd = os.open(path, os.O_RDWR | os.O_CREAT | os.O_EXCL, 0o600)
    try:
        os.ftruncate(fd, size)
        for page in written:
            assert os.pwrite(fd, b"x", page * PAGE) == 1
        yield path, (fd,) if memory else ()
    finally:
        os.close(fd)


def accuracy(root, bins, meter, memory):
    results = {}
    for name, size, written in [
        ("empty", 0, []),
        ("one_byte", 1, [0]),
        ("one_page", PAGE, [0]),
        ("hot_tail", PAGE + 13, [1]),
        ("cold_tail", PAGE + 13, [0]),
        ("holes", 513 * PAGE, []),
        ("dense", 128 * PAGE, range(128)),
        ("window", WINDOW + 17, [0, WINDOW // PAGE - 1, WINDOW // PAGE]),
        ("large", (4 << 30) + 1, [(4 << 30) // PAGE]),
    ]:
        with fixture(root, name, memory, size, written) as (path, fds):
            ref = [meter, "reference", path]
            before = output(ref, fds)
            pages, cache, cache_bytes = map(int, before.split())
            stats = {tool: parse(tool, output(cmd, fds))
                     for tool, cmd in commands(bins, path, memory).items()}
            assert output(ref, fds) == before, f"cache changed on {name}"
            assert pages == (size + PAGE - 1) // PAGE
            assert all(v[1] == pages for v in stats.values()), stats
            hot_bytes = sum(min(PAGE, size - p * PAGE) for p in written)
            assert stats["pageglint"] == (1, pages, len(written), hot_bytes), stats
            if memory:
                assert (cache, cache_bytes) == (len(written), hot_bytes)
            results[name] = {
                "size": size, "pages": pages, "written_pages": len(written),
                "cachestat": cache, "cachestat_bytes": cache_bytes,
                "resident_pages": {k: v[2] for k, v in stats.items()},
                "pageglint_bytes": stats["pageglint"][3],
            }
    return results


def timed(meter, cmds, fds=()):
    # Record the actual answers in an untimed pass before timing. Incorrect
    # answers are visible even where the associated command is fast.
    results = {}
    for tool, cmd in cmds.items():
        files, pages, hot, _ = parse(tool, output(cmd, fds))
        results[tool] = {"files": files, "pages": pages, "resident_pages": hot,
                         "ms": [], "peak_kib": []}
    for i in range(8):
        k = i % len(TOOLS)
        for tool in TOOLS[k:] + TOOLS[:k]:
            ms, rss = output([meter, *cmds[tool]], fds).split()
            results[tool]["ms"].append(float(ms))
            results[tool]["peak_kib"].append(int(rss))
    return results


def releases(root, bins):
    tree = root / "release-check"
    tree.mkdir()
    for i in range(64):
        (tree / str(i)).write_bytes(b"x" * PAGE)
    results = {}
    target = re.compile(r"<(" + re.escape(str(tree)) + r"/[0-9]+)>")
    for tool, cmd in commands(bins, tree, tree=True).items():
        prefix = root / (tool + "-trace")
        output(["strace", "-ff", "-qq", "-yy", "-o", prefix,
                "-e", "trace=openat,open,close,mmap,munmap,cachestat,mincore", *cmd])
        opens, closes, maps, unmaps = Counter(), Counter(), Counter(), Counter()
        checks = Counter()
        for part in root.glob(prefix.name + ".*"):
            for line in part.read_text().splitlines():
                m = target.search(line)
                if line.startswith("munmap(") and line.rstrip().endswith("= 0"):
                    unmaps[line.split("(", 1)[1].split(")")[0]] += 1
                if line.startswith("mincore("):
                    checks["mincore"] += 1
                if not m or " = -1 " in line:
                    continue
                if line.startswith(("openat(", "open(")):
                    opens[m[1]] += 1
                elif line.startswith("close("):
                    closes[m[1]] += 1
                elif line.startswith("mmap("):
                    addr = line.rstrip().split(" = ")[1]
                    maps[addr + ", " + line.split(", ")[1]] += 1
                elif line.startswith("cachestat("):
                    checks["cachestat"] += 1
        results[tool] = {"opened": sum(opens.values()), "closed": sum((opens & closes).values()),
                         "mapped": sum(maps.values()), "unmapped": sum((maps & unmaps).values()),
                         "mincore": checks["mincore"], "cachestat": checks["cachestat"]}
    own = results["pageglint"]
    assert [own[k] for k in ("opened", "closed", "mapped", "unmapped")] == [64] * 4, own
    return results


def main():
    if len(sys.argv) != 5 or not __debug__:
        raise SystemExit("python3 bench/run.py PAGEGLINT VMTOUCH PAGERS RUST_FINCORE")
    bins = [Path(arg).resolve(strict=True) for arg in sys.argv[1:]]
    with tempfile.TemporaryDirectory(prefix="pageglint-bench-") as tmp:
        root = Path(tmp)
        meter = root / "meter"
        subprocess.run(["cc", "-Wall", "-Wextra", "-O2", Path(__file__).with_name("meter.c"),
                        "-o", meter], check=True)
        results = {
            "kernel": platform.release(), "arch": platform.machine(),
            "filesystem": output(["stat", "-f", "-c", "%T", root]).strip(),
            "page_size": PAGE,
            "binary_bytes": {name: p.stat().st_size for name, p in zip(TOOLS, bins)},
            "disk": accuracy(root, bins, meter, False),
            "memfd": accuracy(root, bins, meter, True),
            "releases": releases(root, bins),
        }
        tree = root / "flat"
        tree.mkdir()
        for index in range(4096):
            (tree / str(index)).write_bytes(b"x" * PAGE)
        hot = root / "hot"
        with hot.open("xb") as f:
            for _ in range(64):
                f.write(b"x" * (1 << 20))
        tests = results["timings"] = {}
        tests["flat"] = timed(meter, commands(bins, tree, tree=True))
        tests["hot"] = timed(meter, commands(bins, hot))
        size = (16 << 30) + 1
        for memory in (False, True):
            name = "sparse_memfd" if memory else "sparse"
            with fixture(root, name, memory, size, [0, (size - 1) // PAGE]) as (path, fds):
                tests[name] = timed(meter, commands(bins, path, memory), fds)
        print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
