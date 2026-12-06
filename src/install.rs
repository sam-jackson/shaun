//! `shaun install <target>`: what installing did, shared by the targets.

use std::fs;
use std::io;
use std::path::Path;

/// What an install did with one piece, named by its path in the target
/// folder.
#[derive(Debug, PartialEq)]
pub enum Installed {
    /// It was not there, and now is.
    Added(&'static str),
    /// It was there, and its files were written over.
    Replaced(&'static str),
}

/// Print what an install into `folder` did, one line per piece.
pub fn print(folder: &Path, done: &[Installed]) {
    println!("{}", folder.display());
    for installed in done {
        match installed {
            Installed::Added(path) => println!("  added     {path}"),
            Installed::Replaced(path) => println!("  replaced  {path}"),
        }
    }
}

/// Write `contents` to `dest`, making its folders first.
pub fn write_file(dest: &Path, contents: &str) -> io::Result<()> {
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(dest, contents)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", dest.display())))
}
