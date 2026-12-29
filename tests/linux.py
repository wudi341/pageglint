"""Linux x86-64 audit, requiring strace with syscall injection support."""
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile
import unittest

BIN = Path(sys.argv.pop(1)).resolve()
WINDOW = 16 << 20
TRACE = "openat,close,read,pread64,mmap,mincore,munmap,mlock,mlockall,msync,fadvise64"


class LinuxAudit(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="pageglint-audit-")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.target = self.root / "fixture"
        with self.target.open("xb") as f:
            f.truncate(WINDOW + 17)
            os.pwrite(f.fileno(), b"x", WINDOW + 16)

    def trace(self, *options, inject=None, mutate=None, trigger="mmap(", status=1):
        cmd = ["strace", "-qq", "-yy", "-e", "trace=" + TRACE]
        if inject:
            cmd += ["-e", "inject=" + inject]
        cmd += [BIN, "--json", *options, self.target]
        events = []
        with subprocess.Popen(cmd, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            for line in proc.stderr:
                events.append(line.strip())
                if mutate and str(self.target) in line and line.startswith(trigger):
                    mutate()
                    mutate = None
            proc.wait(timeout=10)
            self.assertEqual(proc.returncode, status, events[-5:])
            self.assertIsNone(mutate, "did not reach the target syscall")
            result = json.load(proc.stdout)
        if status:
            self.assertEqual((result["files"], result["total_pages"], result["errors"]), (0, 0, 1))
        self.assertTrue(any(line.startswith("close(") and str(self.target) in line
                            and line.endswith("= 0") for line in events))
        for index, line in enumerate(events):
            if line.startswith("mmap(") and str(self.target) in line:
                address = line.split(" = ")[-1]
                length = line.split(", ")[1]
                expected = f"munmap({address}, {length})"
                self.assertTrue(any(s.startswith(expected) and s.endswith("= 0")
                                    for s in events[index + 1:]), expected)
        return events, result

    def test_default_effects_and_cleanup(self):
        events, result = self.trace(status=0)
        self.assertEqual(result["total_bytes"], WINDOW + 17)
        self.assertEqual(sum(line.startswith("mincore(") for line in events), 2)
        for line in events:
            self.assertFalse(line.startswith(("mlock", "msync(", "fadvise64(")))
            if str(self.target) in line:
                self.assertFalse(line.startswith(("read(", "pread64(")))
                if line.startswith("openat("):
                    self.assertIn("O_RDONLY", line)
                if line.startswith("mmap("):
                    self.assertIn("PROT_READ, MAP_SHARED", line)

    def test_noatime_on_owned_local_inputs(self):
        for path in (self.target, self.root):
            os.utime(path, ns=(1_000_000_000, 2_000_000_000))
        subprocess.run([BIN, self.root], check=True, stdout=subprocess.DEVNULL)
        for path in (self.target, self.root):
            self.assertEqual(path.stat().st_atime_ns, 1_000_000_000)

    def test_failed_second_window_discards_first(self):
        events, _ = self.trace(inject="mincore:error=EAGAIN:when=2")
        self.assertIn("EAGAIN", " ".join(events))

    def test_advice_error_uses_return_code(self):
        events, _ = self.trace("--evict", inject="fadvise64:error=EIO:when=1")
        self.assertRegex("\n".join(events), r"pageglint: .*posix_fadvise: .*os error 5")

    def test_file_changes_abort_at_window_boundary(self):
        for event in ("truncate", "grow", "replace", "rewrite"):
            with self.subTest(event=event):
                os.truncate(self.target, WINDOW * 4)

                def change():
                    if event == "truncate":
                        os.truncate(self.target, 0)
                    elif event == "grow":
                        os.truncate(self.target, WINDOW * 4 + 1)
                    elif event == "replace":
                        replacement = self.root / "replacement"
                        replacement.write_bytes(b"new")
                        replacement.replace(self.target)
                    else:
                        with self.target.open("r+b") as f:
                            f.write(b"changed")
                        os.utime(self.target, ns=(1_000_000_000, 2_000_000_000))

                events, _ = self.trace(inject="mincore:delay_enter=50ms:when=1", mutate=change)
                self.assertEqual(sum(e.startswith("mincore(") for e in events), 1)

    def test_truncate_during_warming(self):
        events, _ = self.trace(
            "--warm", inject="pread64:delay_enter=10ms", trigger="pread64(",
            mutate=lambda: os.truncate(self.target, 0)
        )
        self.assertFalse(any(e.startswith("mincore(") for e in events))

    def test_large_sparse_under_address_limit(self):
        def limit_address_space():
            _, hard = resource.getrlimit(resource.RLIMIT_AS)
            resource.setrlimit(resource.RLIMIT_AS, (48 << 20, hard))

        size = (4 << 30) + 1
        os.truncate(self.target, size)
        with self.target.open("r+b") as f:
            os.pwrite(f.fileno(), b"x", size - 1)
        data = json.loads(subprocess.check_output(
            [BIN, "--json", self.target], preexec_fn=limit_address_space, timeout=30
        ))
        self.assertEqual(data["total_pages"], (size - 1) // data["page_size"] + 1)
        self.assertEqual(data["total_bytes"], size)
        self.assertEqual(data["resident_bytes"] % data["page_size"], 1)


if __name__ == "__main__":
    unittest.main(verbosity=2)
