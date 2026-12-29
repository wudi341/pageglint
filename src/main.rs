#[cfg(not(all(
    target_pointer_width = "64",
    any(target_os = "linux", target_os = "macos")
)))]
compile_error!("pageglint requires 64-bit Linux or macOS");

mod probe;

use std::{env, fs::File, io};

fn main() -> io::Result<()> {
    let path = env::args_os()
        .nth(1)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "expected a file"))?;
    let file = File::open(path)?;
    let mut probe = probe::Probe::new()?;
    let observation = probe.measure(&file, &file.metadata()?)?;
    println!(
        "{} / {} pages ({} bytes per page)",
        observation.resident_pages,
        observation.pages,
        probe.page_size()
    );
    Ok(())
}
