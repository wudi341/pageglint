use crate::cli::Options;
use crate::entry::{pathname, Directory, Entry, Id};
use crate::probe::{Counts, Mode, Probe};
use crate::report::{self, Summary};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub fn run(opts: &Options, probe: &mut Probe, out: &mut impl Write) -> io::Result<Summary> {
    let mut scan = Scan {
        opts,
        probe,
        summary: Summary::default(),
        seen: HashSet::new(),
        pending: Vec::new(),
    };
    for input in &opts.paths {
        // A trailing slash would otherwise cause lstat to follow a directory
        // link. Preserve the directory requirement for ordinary files.
        let (path, must_be_dir) = trim_slashes(input);
        let name = pathname(path)?;
        scan.visit(path, Entry::root(&name), must_be_dir, out)?;
        while let Some((id, mut path)) = scan.pending.pop() {
            let opened = scan.open_directory(&path, id);
            let mut dir = match opened {
                Ok(Some(dir)) => dir,
                Ok(None) => continue,
                Err(e) => {
                    scan.summary.error(&path, e);
                    continue;
                }
            };
            loop {
                match dir.next() {
                    Ok(Some(child)) => {
                        path.push(child.name());
                        scan.visit(&path, child, false, out)?;
                        path.pop();
                    }
                    Ok(None) => break,
                    Err(e) => {
                        scan.summary.error(&path, e);
                        break;
                    }
                }
            }
        }
    }
    Ok(scan.summary)
}

fn trim_slashes(path: &Path) -> (&Path, bool) {
    let mut bytes = path.as_os_str().as_bytes();
    let require_dir = bytes.ends_with(b"/");
    while bytes.len() > 1 && bytes.ends_with(b"/") {
        bytes = &bytes[..bytes.len() - 1];
    }
    (Path::new(OsStr::from_bytes(bytes)), require_dir)
}

struct Scan<'a> {
    opts: &'a Options,
    probe: &'a mut Probe,
    summary: Summary,
    seen: HashSet<Id>,
    pending: Vec<(Id, PathBuf)>,
}

impl Scan<'_> {
    fn open_directory(&mut self, path: &Path, id: Id) -> io::Result<Option<Directory>> {
        if self.seen.contains(&id) {
            self.summary.duplicates += 1;
            return Ok(None);
        }
        // Pending subdirectories are reopened by path. Verify their identity
        // before reading, so depth does not consume file descriptors.
        let name = pathname(path)?;
        let (file, _) = Entry::root(&name).open(id, true, self.opts.follow)?;
        let dir = Directory::new(file)?;
        self.seen.insert(id);
        self.summary.directories += 1;
        Ok(Some(dir))
    }

    fn visit(
        &mut self,
        path: &Path,
        entry: Entry<'_>,
        must_be_dir: bool,
        out: &mut impl Write,
    ) -> io::Result<()> {
        // A bad input is local to that path. An output error stops traversal.
        match self.inspect(path, entry, must_be_dir) {
            Ok(Some(counts)) => {
                self.summary.add(&counts);
                if self.opts.verbose {
                    report::file(out, path, &counts)?;
                }
            }
            Ok(None) => {}
            Err(e) => self.summary.error(path, e),
        }
        Ok(())
    }

    fn inspect(
        &mut self,
        path: &Path,
        entry: Entry<'_>,
        must_be_dir: bool,
    ) -> io::Result<Option<Counts>> {
        let (id, kind) = entry.inspect(self.opts.follow)?;
        if self.opts.mode != Mode::Inspect && kind != libc::S_IFREG {
            return Err(io::Error::other(
                "cache actions require a regular file, no links or directories",
            ));
        }
        if kind == libc::S_IFLNK {
            self.summary.symlinks += 1;
        } else if must_be_dir && kind != libc::S_IFDIR {
            return Err(io::Error::from_raw_os_error(libc::ENOTDIR));
        } else if self.seen.contains(&id) {
            self.summary.duplicates += 1;
        } else if kind == libc::S_IFDIR {
            self.pending.push((id, path.to_owned()));
        } else if kind == libc::S_IFREG {
            let (file, meta) = entry.open(id, false, self.opts.follow)?;
            let counts = self.probe.measure(&file, &meta, self.opts.mode)?;
            let (current, _) = entry.inspect(self.opts.follow)?;
            current.check(&meta)?;
            self.seen.insert(id);
            return Ok(Some(counts));
        } else {
            self.summary.special += 1;
        }
        Ok(None)
    }
}
