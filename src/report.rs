use crate::probe::{Counts, Mode};
use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

#[derive(Default)]
pub struct Summary {
    pub files: u64,
    pub directories: u64,
    pub symlinks: u64,
    pub duplicates: u64,
    pub special: u64,
    pub errors: u64,
    pub counts: Counts,
}

fn percent(counts: &Counts) -> Option<f64> {
    if counts.pages == 0 {
        return None;
    }
    Some(100.0 * counts.resident_pages as f64 / counts.pages as f64)
}

fn label(counts: &Counts) -> String {
    percent(counts).map_or_else(|| "n/a".into(), |p| format!("{p:.2}%"))
}

impl Summary {
    pub fn error(&mut self, path: &Path, err: io::Error) {
        self.errors += 1;
        let _ = writeln!(io::stderr().lock(), "pageglint: {path:?}: {err}");
    }

    pub fn add(&mut self, file: &Counts) {
        self.files += 1;
        self.counts.bytes += file.bytes;
        self.counts.resident_bytes += file.resident_bytes;
        self.counts.pages += file.pages;
        self.counts.resident_pages += file.resident_pages;
    }

    pub fn print(
        &self,
        out: &mut impl Write,
        page_size: usize,
        elapsed: Duration,
        json: bool,
        mode: Mode,
    ) -> io::Result<()> {
        let c = &self.counts;
        let ms = elapsed.as_secs_f64() * 1000.0;
        if json {
            // Mode is a static enum name. Other fields are numeric or null. Paths never enter JSON.
            return writeln!(
                out,
                concat!(
                    r#"{{"mode":"{}","files":{},"directories":{},"skipped_symlinks":{},"skipped_duplicates":{},"#,
                    r#""skipped_special":{},"errors":{},"page_size":{},"total_pages":{},"#,
                    r#""resident_pages":{},"total_bytes":{},"resident_bytes":{},"#,
                    r#""resident_percent":{},"elapsed_ms":{:.3}}}"#
                ),
                mode.name(),
                self.files,
                self.directories,
                self.symlinks,
                self.duplicates,
                self.special,
                self.errors,
                page_size,
                c.pages,
                c.resident_pages,
                c.bytes,
                c.resident_bytes,
                percent(c).map_or_else(|| "null".into(), |n| format!("{n:.6}")),
                ms
            );
        }
        if mode != Mode::Inspect {
            writeln!(
                out,
                "Mode: {} (residency measured after request)",
                mode.name()
            )?;
        }
        writeln!(
            out,
            "Files: {}   Directories: {}   Errors: {}",
            self.files, self.directories, self.errors
        )?;
        writeln!(
            out,
            "Skipped: {} symlinks, {} duplicates, {} special",
            self.symlinks, self.duplicates, self.special
        )?;
        writeln!(
            out,
            "Resident pages: {} / {} ({})",
            c.resident_pages,
            c.pages,
            label(c)
        )?;
        writeln!(
            out,
            "Resident file bytes: {} / {}",
            c.resident_bytes, c.bytes
        )?;
        writeln!(out, "Page size: {page_size} B   Elapsed: {ms:.3} ms")
    }
}

pub fn file(out: &mut impl Write, path: &Path, c: &Counts) -> io::Result<()> {
    writeln!(
        out,
        "{:>7}  {}/{} pages  {}/{} B  {path:?}",
        label(c),
        c.resident_pages,
        c.pages,
        c.resident_bytes,
        c.bytes
    )
}
