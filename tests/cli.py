"""Black-box tests. Run after cargo build with the path to the binary."""
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile
import unittest

BIN = Path(sys.argv.pop(1)).resolve() if len(sys.argv) > 1 else Path("target/debug/pageglint").resolve()
PAGE = os.sysconf("SC_PAGE_SIZE")
if sys.platform == "darwin":
    import ctypes
    kernel = ctypes.c_size_t.in_dll(ctypes.CDLL(None), "vm_kernel_page_size").value
    PAGE = min(PAGE, kernel)


class Cli(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="pageglint-")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def run_cli(self, *args, status=0, **kwargs):
        run = subprocess.run(
            [BIN, *args], capture_output=True, cwd=self.root, timeout=15, **kwargs
        )
        self.assertEqual(run.returncode, status, (run.stdout, run.stderr))
        if status == 0:
            self.assertEqual(run.stderr, b"")
        else:
            self.assertTrue(run.stderr)
        return run

    def query(self, *args, **kwargs):
        run = self.run_cli("--json", *args, **kwargs)
        result = json.loads(run.stdout)
        self.assertEqual(result["page_size"], PAGE)
        self.assertLessEqual(result["resident_bytes"], result["total_bytes"])
        self.assertLessEqual(result["resident_pages"], result["total_pages"])
        if result["total_pages"]:
            ratio = 100 * result["resident_pages"] / result["total_pages"]
            self.assertAlmostEqual(result["resident_percent"], ratio, places=5)
        else:
            self.assertIsNone(result["resident_percent"])
        return result

    def test_arguments(self):
        self.assertIn(b"Usage:", self.run_cli("--help").stdout)
        self.assertTrue(self.run_cli("-V").stdout.startswith(b"pageglint "))
        for args in ((), ("--wut",), ("--verbose", "--json", "."), ("--",)):
            self.assertEqual(self.run_cli(*args, status=2).stdout, b"")

    def test_empty_and_partial(self):
        (self.root / "-empty").touch()
        empty = self.query("--", "-empty")
        self.assertEqual((empty["files"], empty["total_pages"]), (1, 0))
        self.assertIn(b"n/a", self.run_cli(".", "-v").stdout)
        (self.root / "partial").write_bytes(b"x" * (PAGE + 1))
        (self.root / "one").write_bytes(b"x")
        stats = self.query(".")
        self.assertEqual((stats["files"], stats["directories"]), (3, 1))
        self.assertEqual((stats["total_pages"], stats["total_bytes"]), (3, PAGE + 2))

    def test_aliases_and_directory_cycle(self):
        tree = self.root / "tree"
        tree.mkdir()
        (tree / "original").write_bytes(b"this is one inode")
        os.link(tree / "original", self.root / "hard")
        (tree / "back").symlink_to("..")
        (self.root / "alias").symlink_to("tree")
        (self.root / "pointer").symlink_to("tree/original")
        self.assertEqual(self.query("alias///")["skipped_symlinks"], 1)
        stats = self.query(".", "tree", "hard")
        self.assertEqual((stats["files"], stats["directories"]), (1, 2))
        self.assertEqual((stats["skipped_symlinks"], stats["skipped_duplicates"]), (3, 3))
        stats = self.query("-f", ".", "tree/original")
        self.assertEqual((stats["files"], stats["directories"]), (1, 2))
        self.assertEqual((stats["skipped_symlinks"], stats["skipped_duplicates"]), (0, 5))
        outside = self.root / "outside"
        outside.mkdir()
        (outside / "only").symlink_to("../hard")
        self.assertEqual(self.query("outside")["files"], 0)
        self.assertEqual(self.query("--follow", "outside")["files"], 1)

    def test_errors_are_local(self):
        (self.root / "kept").write_bytes(b"abc")
        (self.root / "broken").symlink_to("missing")
        (self.root / "cycle").symlink_to("cycle")
        os.mkfifo(self.root / "pipe")
        stats = self.query("-f", "missing", "kept/", ".", status=1)
        self.assertEqual((stats["errors"], stats["files"], stats["skipped_special"]), (4, 1, 1))
        self.assertEqual(stats["total_bytes"], 3)

    @unittest.skipIf(os.geteuid() == 0, "root can bypass mode restrictions")
    def test_no_access(self):
        locked = self.root / "denied"
        locked.write_bytes(b"private")
        closed = self.root / "closed"
        closed.mkdir()
        (self.root / "ok").touch()
        self.addCleanup(closed.chmod, 0o700)
        locked.chmod(0)
        closed.chmod(0)
        stats = self.query(".", status=1)
        self.assertEqual((stats["errors"], stats["files"], stats["directories"]), (2, 1, 1))

    def test_names_are_escaped(self):
        name = "two lines\n\x1b[31m-你好"
        (self.root / name).touch()
        output = self.run_cli("-v", ".").stdout
        self.assertNotIn(b"\x1b", output)
        self.assertIn(b"two lines\\n", output)
        if sys.platform == "linux":
            invalid = b"bad-\xff"
            (self.root / os.fsdecode(invalid)).touch()
            self.assertEqual(self.query(invalid)["files"], 1)

    def test_cache_action_guards(self):
        original = self.root / "data"
        original.write_bytes(b"private")
        (self.root / "symbolic").symlink_to("data")
        os.link(original, self.root / "hard")
        os.mkfifo(self.root / "pipe")
        self.run_cli("-e", "-t", "data", status=2)
        for action in ("--warm", "--evict"):
            self.run_cli(action, "data", "other", status=2)
            self.run_cli(action, "--follow", "symbolic", status=2)
            for path in (".", "symbolic", "hard", "pipe"):
                stats = self.query(action, path, status=1)
                self.assertEqual((stats["errors"], stats["files"]), (1, 0))

    def test_isolated_cache_actions(self):
        payload = bytes(range(256)) * 2048 + b"tail"
        target = self.root / "target"
        with target.open("xb") as f:
            f.write(payload)
            f.flush()
            os.fsync(f.fileno())
        control = self.root / "control"
        control.write_bytes(b"other inode")
        before = self.query(control)
        advised = self.query("--evict", target)
        self.assertEqual(advised["mode"], "evict")
        self.assertEqual(advised["total_bytes"], len(payload))
        self.assertEqual(before["resident_pages"], self.query(control)["resident_pages"])
        heated = self.query("-t", target)
        self.assertEqual(heated["mode"], "warm")
        self.assertEqual(heated["total_bytes"], len(payload))
        if sys.platform == "linux":
            self.assertEqual(heated["resident_bytes"], len(payload))
        self.assertEqual(target.read_bytes(), payload)
        self.assertEqual(control.read_bytes(), b"other inode")
        (self.root / "empty").touch()
        for action in ("-e", "--warm"):
            self.assertEqual(self.query(action, "empty")["total_pages"], 0)

    def test_depth_and_width_with_few_fds(self):
        nested = self.root
        for _ in range(48):
            nested = nested / "d"
            nested.mkdir()
        for index in range(80):
            (nested / str(index)).write_bytes(b"x")

        def restrict_child():
            _, hard = resource.getrlimit(resource.RLIMIT_NOFILE)
            resource.setrlimit(resource.RLIMIT_NOFILE, (12, hard))

        stats = self.query(".", preexec_fn=restrict_child)
        self.assertEqual((stats["files"], stats["directories"]), (80, 49))


if __name__ == "__main__":
    unittest.main(verbosity=2)
