//! Running git.

use std::io;
use std::path::Path;
use std::process::Command;

/// Run git in `dir` and return what it printed, trimmed, failing with
/// git's own message if it fails.
pub fn git(dir: &Path, args: &[&str]) -> io::Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| io::Error::new(e.kind(), format!("could not run git: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(format!(
            "git {} failed: {}",
            args.join(" "),
            stderr.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Whether `path` is a git worktree. A linked worktree has a `.git` file
/// (the main checkout, a folder).
pub fn is_worktree(path: &Path) -> bool {
    path.join(".git").exists()
}

/// Run git in `dir` and return what it printed exactly, failing with
/// git's own message if it fails. For output where whitespace matters, such
/// as a diff.
pub fn git_raw(dir: &Path, args: &[&str]) -> io::Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| io::Error::new(e.kind(), format!("could not run git: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(format!(
            "git {} failed: {}",
            args.join(" "),
            stderr.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
