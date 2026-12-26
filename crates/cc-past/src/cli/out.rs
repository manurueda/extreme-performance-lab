//! Where the answer goes: the standard output, or the file of a page.

use crate::problem::{Problem, why};
use anyhow::Result;
use cc_report::doc::{Doc, Style};
use serde::Serialize;
use std::io::{self, BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};

/// Each of these in JSON, on a line of its own.
pub fn json(lines: &[impl Serialize]) -> Result<()> {
    let mut out = BufWriter::new(io::stdout().lock());
    for line in lines {
        // Piece by piece: a line can have many millions of letters.
        serde_json::to_writer(&mut out, line).map_err(io::Error::from)?;
        out.write_all(b"\n")?;
    }
    Ok(out.flush()?)
}

/// This answer, for a person.
pub fn terminal(doc: &Doc) -> Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{}", doc.write(Style::Terminal))?;
    Ok(out.flush()?)
}

/// Whether whoever was reading the answer has gone.
pub fn closed(problem: &anyhow::Error) -> bool {
    problem
        .chain()
        .any(|cause| cause.downcast_ref::<io::Error>().is_some_and(|problem| problem.kind() == ErrorKind::BrokenPipe))
}

/// The whole path of a page that somebody wants there, if it can be: in a folder that exists, and outside of these ones,
/// wherever their links go.
pub fn outside(page: &Path, folders: &[PathBuf]) -> Result<PathBuf, Problem> {
    let name = page.file_name().ok_or(Problem::Page(ErrorKind::IsADirectory))?;
    let folder = page.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let folder = folder.canonicalize().map_err(|problem| Problem::NoPlace(problem.kind()))?;
    if folders.iter().filter_map(|one| one.canonicalize().ok()).any(|one| folder.starts_with(one)) {
        return Err(Problem::Inside);
    }
    let page = folder.join(name);
    if page.symlink_metadata().is_ok_and(|about| about.is_dir()) {
        return Err(Problem::Page(ErrorKind::IsADirectory));
    }
    Ok(page)
}

/// Writes a page there, whole or not at all.
pub fn page(to: &Path, page: &str) -> Result<(), Problem> {
    lab_core::jsonl::replace(to, page.as_bytes()).map_err(|problem| Problem::Page(why(&problem)))
}
