//! Line comments on a session: whole lines on one side of one file's diff,
//! kept in the session's own JSON. The diff itself is never changed.

use std::collections::HashSet;
use std::fmt::Write;
use std::io::{self, ErrorKind};

use serde::{Deserialize, Serialize};

use super::parse::{FileDiff, LineKind, parse};
use super::store::{FsDiffStore, random_id};
use super::{Session, now_ms};

/// Who wrote a comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Author {
    User,
    Agent,
}

/// Which side of the diff a comment is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// The parent's version (left)
    Old,
    /// The task's version (right)
    New,
}

/// A comment on a run of lines of one side of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    /// Random lowercase letters and digits, unique within the session
    pub id: String,
    pub author: Author,

    /// When it was made, in milliseconds since the Unix epoch
    pub made_at: u64,

    /// The file's new path, or for a deleted file its old path
    pub file: String,
    pub side: Side,

    /// The first and last line commented, inclusive, on `side`
    pub start: u32,
    pub end: u32,
    pub text: String,

    /// The comment this answers (always the first of its thread), or none
    /// for a comment of its own. A reply is anchored where its parent is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
}

/// What a caller gives to make a comment.
pub struct NewComment {
    pub author: Author,
    pub file: String,
    pub side: Side,
    pub start: u32,
    pub end: u32,
    pub text: String,
}

fn invalid(message: String) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, message)
}

/// Check `new` against the session's diff.
fn check(files: &[FileDiff], new: &NewComment) -> io::Result<()> {
    if new.text.trim().is_empty() {
        return Err(invalid("a comment needs some text".into()));
    }
    if new.start > new.end {
        return Err(invalid(format!(
            "the start line {} is after the end line {}",
            new.start, new.end
        )));
    }
    let file = files.iter().find(|f| f.path == new.file).ok_or_else(|| {
        invalid(format!(
            "{} is not a file in this session (a renamed file goes by its new path)",
            new.file
        ))
    })?;
    let on_side = |n: u32| {
        file.hunks
            .iter()
            .flat_map(|h| &h.lines)
            .any(|l| match new.side {
                Side::Old => l.old == Some(n),
                Side::New => l.new == Some(n),
            })
    };
    for n in [new.start, new.end] {
        if !on_side(n) {
            return Err(invalid(format!(
                "line {n} is not in the diff of {} on the {} side",
                new.file,
                match new.side {
                    Side::Old => "old",
                    Side::New => "new",
                }
            )));
        }
    }
    Ok(())
}

/// Add a comment to session `session`, checked against its diff, and save.
pub fn add(store: &FsDiffStore, session: &str, new: NewComment) -> io::Result<Comment> {
    let mut found = find(store, session)?;
    check(&parse(&found.diff)?, &new)?;
    let id = loop {
        let id = random_id();
        if !found.comments.iter().any(|c| c.id == id) {
            break id;
        }
    };
    let comment = Comment {
        id,
        author: new.author,
        made_at: now_ms(),
        file: new.file,
        side: new.side,
        start: new.start,
        end: new.end,
        text: new.text,
        reply_to: None,
    };
    found.comments.push(comment.clone());
    store.save(&found)?;
    Ok(comment)
}

/// Reply to comment `parent` of session `session`: a comment on the same
/// lines, tied to the thread's first comment. Replying to a reply joins the
/// same thread.
pub fn reply(
    store: &FsDiffStore,
    session: &str,
    parent: &str,
    author: Author,
    text: String,
) -> io::Result<Comment> {
    let mut found = find(store, session)?;
    let parent = found
        .comments
        .iter()
        .find(|c| c.id == parent)
        .ok_or_else(|| {
            io::Error::new(
                ErrorKind::NotFound,
                format!("no comment {parent} in diff session {session}"),
            )
        })?
        .clone();
    if text.trim().is_empty() {
        return Err(invalid("a comment needs some text".into()));
    }
    let id = loop {
        let id = random_id();
        if !found.comments.iter().any(|c| c.id == id) {
            break id;
        }
    };
    let comment = Comment {
        id,
        author,
        made_at: now_ms(),
        file: parent.file,
        side: parent.side,
        start: parent.start,
        end: parent.end,
        text,
        reply_to: Some(parent.reply_to.unwrap_or(parent.id)),
    };
    found.comments.push(comment.clone());
    store.save(&found)?;
    Ok(comment)
}

/// Delete comment `comment` of session `session`.
pub fn remove(store: &FsDiffStore, session: &str, comment: &str) -> io::Result<()> {
    let mut found = find(store, session)?;
    let before = found.comments.len();
    // Its replies go with it.
    found
        .comments
        .retain(|c| c.id != comment && c.reply_to.as_deref() != Some(comment));
    if found.comments.len() == before {
        return Err(io::Error::new(
            ErrorKind::NotFound,
            format!("no comment {comment} in diff session {session}"),
        ));
    }
    store.save(&found)
}

/// The conversations among `comments`, in the order they began, each oldest
/// first: a comment with no `reply_to` and its replies. A reply whose parent
/// is gone starts a conversation of its own, as the diff viewer draws it.
pub fn threads(comments: &[Comment]) -> Vec<Vec<&Comment>> {
    let ids: HashSet<&str> = comments.iter().map(|c| c.id.as_str()).collect();
    let mut threads: Vec<Vec<&Comment>> = Vec::new();
    for comment in comments {
        let parent = comment.reply_to.as_deref().filter(|id| ids.contains(id));
        match parent {
            Some(parent) => {
                if let Some(thread) = threads.iter_mut().find(|t| t[0].id == parent) {
                    thread.push(comment);
                }
            }
            None => threads.push(vec![comment]),
        }
    }
    for thread in &mut threads {
        thread.sort_by_key(|c| c.made_at);
    }
    threads
}

/// Whether the user has the last word in `thread`, so it waits for a reply.
pub fn is_unanswered(thread: &[&Comment]) -> bool {
    thread
        .last()
        .is_some_and(|last| last.author == Author::User)
}

/// How many lines around the commented ones `render_threads` shows.
const CONTEXT: u32 = 2;

/// `threads` as text: for each, its file, side and lines, the comment id to
/// reply to, the commented lines of `files` with a few around them, then
/// each comment as `author: text`.
pub fn render_threads(files: &[FileDiff], threads: &[Vec<&Comment>]) -> String {
    let mut out = String::new();
    for (i, thread) in threads.iter().enumerate() {
        let first = thread[0];
        if i > 0 {
            out.push('\n');
        }
        let side = match first.side {
            Side::Old => "old",
            Side::New => "new",
        };
        let lines = if first.start == first.end {
            format!("line {}", first.start)
        } else {
            format!("lines {}-{}", first.start, first.end)
        };
        let _ = writeln!(
            out,
            "## {}, {side} {lines} (reply to {})",
            first.file, first.id
        );
        let from = first.start.saturating_sub(CONTEXT);
        let to = first.end + CONTEXT;
        let file_lines = files
            .iter()
            .filter(|f| f.path == first.file)
            .flat_map(|f| &f.hunks)
            .flat_map(|h| &h.lines);
        for line in file_lines {
            let number = match first.side {
                Side::Old => line.old,
                Side::New => line.new,
            };
            let Some(n) = number.filter(|n| (from..=to).contains(n)) else {
                continue;
            };
            let mark = match line.kind {
                LineKind::Added => '+',
                LineKind::Removed => '-',
                LineKind::Context => ' ',
            };
            let _ = writeln!(out, "{n:>5} {mark} {}", line.text);
        }
        for comment in thread {
            let author = match comment.author {
                Author::User => "user",
                Author::Agent => "agent",
            };
            let text = comment.text.trim_end().replace('\n', "\n  ");
            let _ = writeln!(out, "{author}: {text}");
        }
    }
    out
}

fn find(store: &FsDiffStore, session: &str) -> io::Result<Session> {
    store
        .find(session)?
        .ok_or_else(|| io::Error::new(ErrorKind::NotFound, format!("no diff session {session}")))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    const DIFF: &str = "diff --git keep.txt keep.txt\n--- keep.txt\n+++ keep.txt\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n";

    fn store_with_session() -> (tempfile::TempDir, FsDiffStore) {
        let data = tempfile::tempdir().unwrap();
        let store = FsDiffStore::new(data.path().to_path_buf());
        store
            .save(&Session {
                id: format!("{:0<40}", "abc12345"),
                task: 1,
                made_at: 0,
                parent_branch: "main".into(),
                merge_base: String::new(),
                head: String::new(),
                worktree: PathBuf::new(),
                diff: DIFF.into(),
                comments: Vec::new(),
            })
            .unwrap();
        (data, store)
    }

    fn new(file: &str, side: Side, start: u32, end: u32) -> NewComment {
        NewComment {
            author: Author::User,
            file: file.into(),
            side,
            start,
            end,
            text: "why?".into(),
        }
    }

    #[test]
    fn adds_a_comment_and_reads_it_back() {
        let (_data, store) = store_with_session();

        let comment = add(&store, "abc12345", new("keep.txt", Side::New, 1, 3)).unwrap();

        assert_eq!(comment.author, Author::User);
        assert_eq!(comment.id.len(), 8);
        let session = store.find("abc12345").unwrap().unwrap();
        assert_eq!(session.comments, [comment]);
        // The diff is untouched.
        assert_eq!(session.diff, DIFF);
        let json = std::fs::read_to_string(store.session_path(1, &format!("{:0<40}", "abc12345")))
            .unwrap();
        assert!(json.contains("\"author\": \"user\""), "{json}");
        assert!(json.contains("\"side\": \"new\""), "{json}");
    }

    #[test]
    fn deletes_a_comment() {
        let (_data, store) = store_with_session();
        let keep = add(&store, "abc12345", new("keep.txt", Side::Old, 2, 2)).unwrap();
        let gone = add(&store, "abc12345", new("keep.txt", Side::Old, 1, 2)).unwrap();

        remove(&store, "abc12345", &gone.id).unwrap();

        assert_eq!(store.find("abc12345").unwrap().unwrap().comments, [keep]);
        let e = remove(&store, "abc12345", &gone.id).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::NotFound);
        let e = remove(&store, "dead0000", "x").unwrap_err();
        assert!(e.to_string().contains("no diff session"), "{e}");
    }

    #[test]
    fn replies_join_the_thread_and_go_with_its_first_comment() {
        let (_data, store) = store_with_session();
        let first = add(&store, "abc12345", new("keep.txt", Side::New, 1, 3)).unwrap();
        let other = add(&store, "abc12345", new("keep.txt", Side::Old, 2, 2)).unwrap();

        let r1 = reply(&store, "abc12345", &first.id, Author::Agent, "done".into()).unwrap();
        let r2 = reply(&store, "abc12345", &r1.id, Author::User, "thanks".into()).unwrap();

        assert_eq!(r1.author, Author::Agent);
        assert_eq!(r1.reply_to.as_deref(), Some(first.id.as_str()));
        assert_eq!(r2.reply_to.as_deref(), Some(first.id.as_str()));
        assert_eq!(
            (r2.file.as_str(), r2.side, r2.start, r2.end),
            ("keep.txt", Side::New, 1, 3)
        );
        let e = reply(&store, "abc12345", "nope", Author::User, "x".into()).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::NotFound);
        let e = reply(&store, "abc12345", &first.id, Author::User, " ".into()).unwrap_err();
        assert!(e.to_string().contains("some text"), "{e}");

        remove(&store, "abc12345", &first.id).unwrap();
        assert_eq!(store.find("abc12345").unwrap().unwrap().comments, [other]);
    }

    #[test]
    fn a_session_saved_before_comments_loads() {
        let (_data, store) = store_with_session();
        let path = store.session_path(1, &format!("{:0<40}", "abc12345"));
        let mut json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        json.as_object_mut().unwrap().remove("comments");
        std::fs::write(&path, json.to_string()).unwrap();

        let session = store.find("abc12345").unwrap().unwrap();

        assert!(session.comments.is_empty());
    }

    #[test]
    fn refuses_a_bad_file_side_line_or_text() {
        let (_data, store) = store_with_session();
        let refused = |n: NewComment| add(&store, "abc12345", n).unwrap_err().to_string();

        assert!(refused(new("other.txt", Side::New, 1, 1)).contains("not a file"));
        // Line 2 of the new side is the added `TWO`; old line 4 doesn't exist.
        assert!(refused(new("keep.txt", Side::Old, 1, 4)).contains("line 4"));
        assert!(refused(new("keep.txt", Side::New, 0, 1)).contains("line 0"));
        assert!(refused(new("keep.txt", Side::New, 3, 2)).contains("after"));
        let mut blank = new("keep.txt", Side::New, 1, 1);
        blank.text = "  \n".into();
        assert!(refused(blank).contains("some text"));
        assert!(store.find("abc12345").unwrap().unwrap().comments.is_empty());
    }

    #[test]
    fn renders_a_conversation_with_its_lines() {
        let (_data, store) = store_with_session();
        let first = add(&store, "abc12345", new("keep.txt", Side::New, 2, 2)).unwrap();
        reply(
            &store,
            "abc12345",
            &first.id,
            Author::Agent,
            "because\nit is".into(),
        )
        .unwrap();
        let session = store.find("abc12345").unwrap().unwrap();
        let threads = threads(&session.comments);
        assert_eq!(threads.len(), 1);
        assert!(!is_unanswered(&threads[0]));
        let text = render_threads(&parse(&session.diff).unwrap(), &threads);
        assert_eq!(
            text,
            format!(
                "## keep.txt, new line 2 (reply to {})\n    1   one\n    2 + TWO\n    3   three\nuser: why?\nagent: because\n  it is\n",
                first.id
            )
        );
    }
}
