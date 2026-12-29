#[cfg(not(all(
    target_pointer_width = "64",
    any(target_os = "linux", target_os = "macos")
)))]
compile_error!("pageglint requires 64-bit Linux or macOS");

mod cli;
mod entry;
mod probe;
mod report;
mod scan;

use std::io::{self, BufWriter, Write};
use std::process::ExitCode;
use std::time::Instant;

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(err) => {
            if err.kind() != io::ErrorKind::BrokenPipe {
                let _ = writeln!(io::stderr().lock(), "pageglint: {err}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run() -> io::Result<ExitCode> {
    let mut out = BufWriter::new(io::stdout().lock());
    let mut code = ExitCode::SUCCESS;
    match cli::parse(std::env::args_os().skip(1)) {
        Err(message) => {
            let _ = writeln!(
                io::stderr().lock(),
                "pageglint: {message}\nTry 'pageglint --help'."
            );
            return Ok(ExitCode::from(2));
        }
        Ok(cli::Command::Help) => write!(out, "{}", cli::HELP)?,
        Ok(cli::Command::Version) => writeln!(out, "pageglint {}", env!("CARGO_PKG_VERSION"))?,
        Ok(cli::Command::Run(opts)) => {
            let start = Instant::now();
            let mut probe = probe::Probe::new()?;
            let summary = scan::run(&opts, &mut probe, &mut out)?;
            summary.print(
                &mut out,
                probe.page_size(),
                start.elapsed(),
                opts.json,
                opts.mode,
            )?;
            if summary.errors != 0 {
                code = ExitCode::FAILURE;
            }
        }
    }
    out.flush()?;
    Ok(code)
}
