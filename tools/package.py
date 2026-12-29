"""Package the tested native release binary and its notices. Run at repo root."""
import gzip
import io
from pathlib import Path
import subprocess
import tarfile


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def main():
    binary = Path("target/release/pageglint")
    version = output(binary, "--version").split()[1]
    host = next(s[6:] for s in output("rustc", "-vV").splitlines() if s.startswith("host: "))
    prefix = f"pageglint-{version}-{host}"
    rust_docs = Path(output("rustc", "--print", "sysroot")) / "share/doc/rust"
    destination = Path("target/dist") / (prefix + ".tar.gz")
    destination.parent.mkdir(exist_ok=True)

    files = {
        "pageglint": binary.read_bytes(),
        "USAGE.txt": (output(binary, "--help") + "\n").encode(),
        "licenses/Rust-COPYRIGHT-library.html": (rust_docs / "COPYRIGHT-library.html").read_bytes(),
    }
    for name in ("LICENSE", "THIRD-PARTY.md", "Cargo.lock", "docs/research.md",
                 "licenses/libc-MIT.txt", "licenses/vmtouch-BSD-3-Clause.txt"):
        files[name] = Path(name).read_bytes()

    # Explicit regular-file entries exclude host paths, owners and timestamps.
    with gzip.GzipFile(filename=destination, mode="wb", mtime=0) as stream:
        with tarfile.open(mode="w", fileobj=stream) as bundle:
            for name, contents in sorted(files.items()):
                info = tarfile.TarInfo(f"{prefix}/{name}")
                info.mode = 0o755 if name == "pageglint" else 0o644
                info.size = len(contents)
                bundle.addfile(info, io.BytesIO(contents))
    print(destination)


if __name__ == "__main__":
    main()
