//! Parsing `git diff` output into files and hunks of tagged lines.

use std::io::{self, ErrorKind};

use serde::Serialize;

/// How a file changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
}

/// What a line of a hunk is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    Context,
    Added,
    Removed,
}

/// One line of a hunk, as git gives it, with its line numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    pub kind: LineKind,

    /// The line's number in the old file; none for an added line
    pub old: Option<u32>,

    /// The line's number in the new file; none for a removed line
    pub new: Option<u32>,

    /// The line, without its `+`, `-` or space
    pub text: String,
}

/// A run of changes with its surrounding context, in unified form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hunk {
    /// The `@@ -a,b +c,d @@ ...` line
    pub header: String,
    pub lines: Vec<Line>,
}

/// One changed file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileDiff {
    pub path: String,

    /// Where a renamed file was
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub added: usize,
    pub removed: usize,

    /// A binary file is listed, without hunks
    pub binary: bool,
    pub hunks: Vec<Hunk>,
}

/// Parse the output of `git diff` (with `--no-prefix`) into its files.
pub fn parse(text: &str) -> io::Result<Vec<FileDiff>> {
    let mut files: Vec<FileDiff> = Vec::new();
    // What is left of the current hunk: old and new lines still to read.
    let (mut old_left, mut new_left) = (0u32, 0u32);
    let (mut old_no, mut new_no) = (0u32, 0u32);

    for line in text.split('\n') {
        // Not part of the diff of a line: "\ No newline at end of file".
        if line.starts_with('\\') {
            continue;
        }
        let in_hunk = old_left > 0 || new_left > 0;
        if in_hunk {
            let file = files.last_mut().expect("a hunk belongs to a file");
            let hunk = file.hunks.last_mut().expect("a hunk is open");
            let (kind, body) = match line.split_at_checked(1) {
                Some(("+", body)) => (LineKind::Added, body),
                Some(("-", body)) => (LineKind::Removed, body),
                Some((" ", body)) => (LineKind::Context, body),
                // A context line whose space was stripped.
                _ if line.is_empty() => (LineKind::Context, ""),
                _ => return Err(bad(format!("unexpected line in a hunk: {line:?}"))),
            };
            let mut entry = Line {
                kind,
                old: None,
                new: None,
                text: body.to_string(),
            };
            if kind != LineKind::Added {
                entry.old = Some(old_no);
                old_no += 1;
                old_left = old_left.saturating_sub(1);
            }
            if kind != LineKind::Removed {
                entry.new = Some(new_no);
                new_no += 1;
                new_left = new_left.saturating_sub(1);
            }
            match kind {
                LineKind::Added => file.added += 1,
                LineKind::Removed => file.removed += 1,
                LineKind::Context => {}
            }
            hunk.lines.push(entry);
        } else if let Some(rest) = line.strip_prefix("diff --git ") {
            files.push(FileDiff {
                path: header_path(rest),
                old_path: None,
                status: FileStatus::Modified,
                added: 0,
                removed: 0,
                binary: false,
                hunks: Vec::new(),
            });
        } else if let Some(file) = files.last_mut() {
            if line.starts_with("@@ ") {
                let (old_start, old_count, new_start, new_count) = hunk_header(line)?;
                (old_no, new_no) = (old_start, new_start);
                (old_left, new_left) = (old_count, new_count);
                file.hunks.push(Hunk {
                    header: line.to_string(),
                    lines: Vec::new(),
                });
            } else if line.starts_with("new file mode") {
                file.status = FileStatus::Added;
            } else if line.starts_with("deleted file mode") {
                file.status = FileStatus::Deleted;
            } else if let Some(from) = line.strip_prefix("rename from ") {
                file.status = FileStatus::Renamed;
                file.old_path = Some(unquote(from));
            } else if let Some(to) = line.strip_prefix("rename to ") {
                file.path = unquote(to);
            } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
                file.binary = true;
            }
        }
    }
    Ok(files)
}

fn bad(message: String) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message)
}

/// `(old start, old count, new start, new count)` of `@@ -a,b +c,d @@`.
fn hunk_header(line: &str) -> io::Result<(u32, u32, u32, u32)> {
    let range = |text: &str, sign: char| -> Option<(u32, u32)> {
        let text = text.strip_prefix(sign)?;
        match text.split_once(',') {
            Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
            None => Some((text.parse().ok()?, 1)),
        }
    };
    let mut parts = line.split(' ').skip(1);
    let parsed = (|| {
        let (old_start, old_count) = range(parts.next()?, '-')?;
        let (new_start, new_count) = range(parts.next()?, '+')?;
        Some((old_start, old_count, new_start, new_count))
    })();
    parsed.ok_or_else(|| bad(format!("can't read the hunk header {line:?}")))
}

/// The file's path from `diff --git <old> <new>` (no prefixes). When the
/// file wasn't renamed the two are the same, so the path is half the text.
/// For a rename, the `rename to` line corrects it.
fn header_path(rest: &str) -> String {
    if rest.len() % 2 == 1 {
        let half = rest.len() / 2;
        if let (Some(old), Some(new)) = (rest.get(..half), rest.get(half + 1..))
            && old == new
        {
            return unquote(old);
        }
    }
    // A rename (fixed by `rename to`), or a quoted path: take the last word.
    unquote(rest.rsplit(' ').next().unwrap_or(rest))
}

/// A path as git prints it: quoted, with C escapes, if it holds a control
/// character, a quote or a backslash.
fn unquote(path: &str) -> String {
    let Some(inner) = path.strip_prefix('"').and_then(|p| p.strip_suffix('"')) else {
        return path.to_string();
    };
    let mut bytes = Vec::new();
    let mut chars = inner.bytes().peekable();
    while let Some(b) = chars.next() {
        if b != b'\\' {
            bytes.push(b);
            continue;
        }
        match chars.next() {
            Some(b'n') => bytes.push(b'\n'),
            Some(b't') => bytes.push(b'\t'),
            Some(d @ b'0'..=b'7') => {
                let mut value = u32::from(d - b'0');
                for _ in 0..2 {
                    match chars.peek() {
                        Some(&o @ b'0'..=b'7') => {
                            value = value * 8 + u32::from(o - b'0');
                            chars.next();
                        }
                        _ => break,
                    }
                }
                bytes.push(value as u8);
            }
            Some(other) => bytes.push(other),
            None => {}
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_modified_file() {
        let text = "diff --git src/a.rs src/a.rs\nindex 1..2 100644\n--- src/a.rs\n+++ src/a.rs\n@@ -1,3 +1,3 @@ fn x\n one\n-two\n+TWO\n three\n";
        let files = parse(text).unwrap();
        assert_eq!(files.len(), 1);
        let file = &files[0];
        assert_eq!(file.path, "src/a.rs");
        assert_eq!(file.status, FileStatus::Modified);
        assert_eq!((file.added, file.removed), (1, 1));
        let lines = &file.hunks[0].lines;
        assert_eq!(lines.len(), 4);
        assert_eq!(
            (lines[1].kind, lines[1].old, lines[1].new),
            (LineKind::Removed, Some(2), None)
        );
        assert_eq!(
            (lines[2].kind, lines[2].old, lines[2].new),
            (LineKind::Added, None, Some(2))
        );
        assert_eq!((lines[3].old, lines[3].new), (Some(3), Some(3)));
        assert_eq!(lines[2].text, "TWO");
    }

    #[test]
    fn parses_an_added_and_a_deleted_file() {
        let text = "diff --git new.txt new.txt\nnew file mode 100644\nindex 0..1\n--- /dev/null\n+++ new.txt\n@@ -0,0 +1,2 @@\n+a\n+b\ndiff --git gone.txt gone.txt\ndeleted file mode 100644\nindex 1..0\n--- gone.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-x\n";
        let files = parse(text).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, "new.txt");
        assert_eq!(files[0].status, FileStatus::Added);
        assert_eq!((files[0].added, files[0].removed), (2, 0));
        assert_eq!(files[1].path, "gone.txt");
        assert_eq!(files[1].status, FileStatus::Deleted);
        assert_eq!((files[1].added, files[1].removed), (0, 1));
        assert_eq!(files[1].hunks[0].lines[0].old, Some(1));
    }

    #[test]
    fn parses_a_rename_with_and_without_changes() {
        let text = "diff --git old name.txt new name.txt\nsimilarity index 100%\nrename from old name.txt\nrename to new name.txt\ndiff --git b.txt c.txt\nsimilarity index 80%\nrename from b.txt\nrename to c.txt\n--- b.txt\n+++ c.txt\n@@ -1 +1 @@\n-1\n+2\n";
        let files = parse(text).unwrap();
        assert_eq!(files[0].status, FileStatus::Renamed);
        assert_eq!(files[0].path, "new name.txt");
        assert_eq!(files[0].old_path.as_deref(), Some("old name.txt"));
        assert!(files[0].hunks.is_empty());
        assert_eq!(files[1].path, "c.txt");
        assert_eq!(files[1].old_path.as_deref(), Some("b.txt"));
        assert_eq!((files[1].added, files[1].removed), (1, 1));
    }

    #[test]
    fn parses_a_binary_file() {
        let text = "diff --git img.png img.png\nnew file mode 100644\nindex 0..1\nBinary files /dev/null and img.png differ\n";
        let files = parse(text).unwrap();
        assert_eq!(files.len(), 1);
        assert!(files[0].binary);
        assert_eq!(files[0].status, FileStatus::Added);
        assert!(files[0].hunks.is_empty());
    }

    #[test]
    fn content_that_looks_like_a_header_stays_content() {
        let text = "diff --git a a\n--- a\n+++ a\n@@ -1 +1,2 @@\n x\n+diff --git fake fake\n\\ No newline at end of file\n";
        let files = parse(text).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].hunks[0].lines[1].text, "diff --git fake fake");
    }

    #[test]
    fn an_empty_diff_has_no_files() {
        assert!(parse("").unwrap().is_empty());
    }

    #[test]
    fn unquotes_paths() {
        assert_eq!(unquote("\"a\\tb\\\"c\""), "a\tb\"c");
        assert_eq!(unquote("plain"), "plain");
    }
}
