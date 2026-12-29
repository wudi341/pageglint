use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

pub const HELP: &str = "\
pageglint — inspect file page-cache residency

Usage: pageglint [OPTIONS] [--] PATH...

Scan regular files and directories recursively. By default, skip symbolic
links and query residency without reading file contents. Count each inode once.

  -f, --follow     Follow symbolic links, including directory links
  -v, --verbose    Show each measured file before the text summary
      --json       Print one JSON summary (incompatible with --verbose)
  -h, --help       Print this help
  -V, --version    Print version

Exit status: 0 complete, 1 incomplete or I/O error, 2 invalid arguments.
";

#[derive(Debug, Default)]
pub struct Options {
    pub follow: bool,
    pub verbose: bool,
    pub json: bool,
    pub paths: Vec<PathBuf>,
}

#[derive(Debug)]
pub enum Command {
    Run(Options),
    Help,
    Version,
}

pub fn parse(args: impl Iterator<Item = OsString>) -> Result<Command, String> {
    let mut opts = Options::default();
    let mut positional = false;
    for arg in args {
        if positional {
            opts.paths.push(arg.into());
            continue;
        }
        match arg.as_bytes() {
            b"--" => positional = true,
            b"-h" | b"--help" => return Ok(Command::Help),
            b"-V" | b"--version" => return Ok(Command::Version),
            b"-f" | b"--follow" => opts.follow = true,
            b"-v" | b"--verbose" => opts.verbose = true,
            b"--json" => opts.json = true,
            [b'-', _, ..] => return Err(format!("unknown option {arg:?}")),
            _ => opts.paths.push(arg.into()),
        }
    }
    if opts.paths.is_empty() {
        return Err("at least one path is required".into());
    }
    if opts.verbose && opts.json {
        return Err("--verbose and --json cannot be combined".into());
    }
    Ok(Command::Run(opts))
}
