//! Diff sessions: saved snapshots of a task's changes, for shaun's own
//! diff viewer (a mod tab in herdr).
//!
//! A session is made by `shaun diff new <id>`: the diff of the task's
//! worktree against its merge base with the main checkout's branch, as
//! `git diff --merge-base` gives it (the `git-diff` tool's diff), frozen
//! when the session is made. Later steps will hang review comments on a
//! session, so what they anchor to never changes. The diff is stored as
//! git's own text; [`parse`] reads it into files and hunks when it is shown.

mod comment;
mod parse;
mod review;
mod store;

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub use comment::{
    Author, Comment, NewComment, Side, add as add_comment, is_unanswered, remove as remove_comment,
    render_threads, reply as reply_to_comment, threads,
};
pub use parse::{FileDiff, parse};
pub use review::review;
pub use store::FsDiffStore;

use crate::git::{git, git_raw};
use crate::jobsheet::JobSheet;
use crate::repo::TaskRepo;
use crate::{start, tools};

/// A snapshot of a task's changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// Random lowercase letters and digits, unique within the project
    pub id: String,
    pub task: u64,

    /// When it was made, in milliseconds since the Unix epoch
    pub made_at: u64,

    /// The branch checked out in the main checkout when it was made
    pub parent_branch: String,

    /// The commit the diff is against: the fork point from the parent branch
    pub merge_base: String,

    /// The worktree's HEAD commit when it was made
    pub head: String,
    pub worktree: PathBuf,

    /// The diff, as `git diff` printed it
    pub diff: String,

    /// Line comments, in the order they were made. A session saved before
    /// comments existed has none.
    #[serde(default)]
    pub comments: Vec<Comment>,
}

/// A session as the diff mod reads it: the diff parsed into files.
#[derive(Debug, Serialize)]
pub struct View {
    pub id: String,
    pub task: u64,

    /// The task's title now, if the task is still on the job sheet
    pub task_title: Option<String>,
    pub made_at: u64,
    pub parent_branch: String,
    pub merge_base: String,
    pub head: String,
    pub worktree: PathBuf,
    pub files: Vec<FileDiff>,
    pub comments: Vec<Comment>,
}

/// Make a session of task `id`'s changes and store it.
///
/// Refuses a task with no worktree, or whose worktree has gone, and a main
/// checkout with no branch checked out. Leaves the task alone.
pub fn create<R: TaskRepo>(
    sheet: &JobSheet<R>,
    store: &FsDiffStore,
    root: &Path,
    id: u64,
) -> io::Result<Session> {
    let task = sheet.get(id)?;
    let worktree = tools::task_worktree(&task)?;
    let parent = start::current_branch(root)?.ok_or_else(|| {
        io::Error::new(
            ErrorKind::NotFound,
            format!(
                "the main checkout {} has no branch checked out",
                root.display()
            ),
        )
    })?;

    let merge_base = git(&worktree, &["merge-base", &parent, "HEAD"])?;
    let head = git(&worktree, &["rev-parse", "HEAD"])?;
    // Plain text, whatever the user's git config says about colour, prefixes
    // and external diff tools. Untracked files aren't in a diff.
    let diff = git_raw(
        &worktree,
        &[
            "-c",
            "core.quotepath=off",
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-prefix",
            "--find-renames",
            "--merge-base",
            &parent,
            "--",
        ],
    )?;
    // Fail now, not when it is shown, if the diff can't be read.
    parse(&diff)?;

    let session = Session {
        id: store.new_id()?,
        task: id,
        made_at: now_ms(),
        parent_branch: parent,
        merge_base,
        head,
        worktree,
        diff,
        comments: Vec::new(),
    };
    store.save(&session)?;
    Ok(session)
}

/// The session in the form the diff mod reads.
pub fn view<R: TaskRepo>(sheet: &JobSheet<R>, session: Session) -> io::Result<View> {
    let files = parse(&session.diff)?;
    Ok(View {
        task_title: sheet.get(session.task).ok().map(|task| task.title),
        id: session.id,
        task: session.task,
        made_at: session.made_at,
        parent_branch: session.parent_branch,
        merge_base: session.merge_base,
        head: session.head,
        worktree: session.worktree,
        files,
        comments: session.comments,
    })
}

/// A line of `shaun diff list` for a session: id, when made, files changed.
pub fn list_line(session: &Session) -> io::Result<String> {
    let files = parse(&session.diff)?.len();
    Ok(format!(
        "{}  {}  {} file{}",
        session.id,
        format_time(session.made_at),
        files,
        if files == 1 { "" } else { "s" }
    ))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `2026-12-09 14:03 UTC` for a time in milliseconds since the Unix epoch.
fn format_time(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, rest) = ((secs / 86400) as i64, secs % 86400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        rest / 3600,
        rest % 3600 / 60
    )
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::task::Task;
    use crate::testing::{add, repo, sheet};

    /// A project on branch `base` with task 1 started in a worktree, and
    /// the folders that hold them.
    struct Project {
        _repo: tempfile::TempDir,
        data: tempfile::TempDir,
        root: PathBuf,
        worktree: PathBuf,
        task: Task,
    }

    impl Project {
        fn new() -> Self {
            let repo = repo();
            let root = repo.path().canonicalize().unwrap();
            git(&root, &["checkout", "--quiet", "-b", "base"]).unwrap();
            fs::write(root.join("keep.txt"), "one\ntwo\nthree\n").unwrap();
            fs::write(root.join("old.txt"), "to be renamed\nsecond line\n").unwrap();
            fs::write(root.join("gone.txt"), "bye\n").unwrap();
            commit(&root, "base files");
            let data = tempfile::tempdir().unwrap();
            let sheet = sheet(data.path(), &root);
            let task = add(&sheet, "Fix it");
            let worktree = root.join(".worktree/t-1-fix-it");
            git(
                &root,
                &[
                    "worktree",
                    "add",
                    "--quiet",
                    "-b",
                    "t-1",
                    worktree.to_str().unwrap(),
                ],
            )
            .unwrap();
            let task = sheet.start(task.id, worktree.clone(), None).unwrap();
            Self {
                _repo: repo,
                data,
                root,
                worktree,
                task,
            }
        }

        fn sheet(&self) -> JobSheet<crate::repo::fs::FsRepo> {
            sheet(self.data.path(), &self.root)
        }

        fn store(&self) -> FsDiffStore {
            FsDiffStore::new(self.data.path().to_path_buf())
        }

        fn create(&self) -> io::Result<Session> {
            create(&self.sheet(), &self.store(), &self.root, self.task.id)
        }
    }

    fn commit(dir: &Path, message: &str) {
        git(dir, &["add", "-A"]).unwrap();
        git(
            dir,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "-m",
                message,
            ],
        )
        .unwrap();
    }

    #[test]
    fn refuses_a_task_with_no_worktree() {
        let repo = repo();
        let root = repo.path().canonicalize().unwrap();
        let data = tempfile::tempdir().unwrap();
        let sheet = sheet(data.path(), &root);
        let task = add(&sheet, "No tree");
        let store = FsDiffStore::new(data.path().to_path_buf());

        let e = create(&sheet, &store, &root, task.id).unwrap_err();

        assert!(e.to_string().contains("has no worktree"), "{e}");
        assert!(store.list(task.id).unwrap().is_empty());
    }

    #[test]
    fn refuses_a_task_whose_worktree_is_gone() {
        let project = Project::new();
        git(
            &project.root,
            &[
                "worktree",
                "remove",
                "--force",
                project.worktree.to_str().unwrap(),
            ],
        )
        .unwrap();

        let e = project.create().unwrap_err();

        assert!(e.to_string().contains("not a git worktree any more"), "{e}");
    }

    #[test]
    fn snapshots_committed_and_uncommitted_changes_against_the_merge_base() {
        let project = Project::new();
        let tree = &project.worktree;
        // Committed in the worktree, and then changed again uncommitted.
        fs::write(tree.join("keep.txt"), "one\nTWO\nthree\n").unwrap();
        fs::write(tree.join("added.txt"), "new\n").unwrap();
        commit(tree, "task work");
        fs::write(tree.join("keep.txt"), "one\nTWO\nthree\nfour\n").unwrap();
        // Changed only on the parent since: not in the diff.
        fs::write(project.root.join("parent.txt"), "parent only\n").unwrap();
        commit(&project.root, "parent moves on");
        // Untracked: left out.
        fs::write(tree.join("untracked.txt"), "x\n").unwrap();

        let session = project.create().unwrap();

        assert_eq!(session.task, 1);
        assert_eq!(session.parent_branch, "base");
        assert_eq!(session.worktree, *tree);
        assert_eq!(session.head, git(tree, &["rev-parse", "HEAD"]).unwrap());
        assert_eq!(
            session.merge_base,
            git(&project.root, &["rev-parse", "HEAD~1"]).unwrap()
        );
        let files = parse(&session.diff).unwrap();
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["added.txt", "keep.txt"]);
        let keep = &files[1];
        assert_eq!((keep.added, keep.removed), (2, 1));
        assert_eq!(project.store().list(1).unwrap(), [session]);
        // The task is left as it was.
        assert_eq!(project.sheet().get(1).unwrap(), project.task);
    }

    #[test]
    fn leaves_untracked_files_out() {
        let project = Project::new();
        fs::write(project.worktree.join("untracked.txt"), "x\n").unwrap();

        let session = project.create().unwrap();

        assert_eq!(session.diff, "");
        assert!(parse(&session.diff).unwrap().is_empty());
    }

    #[test]
    fn a_session_is_a_snapshot() {
        let project = Project::new();
        fs::write(project.worktree.join("keep.txt"), "changed\n").unwrap();
        let first = project.create().unwrap();

        fs::write(project.worktree.join("keep.txt"), "changed again\n").unwrap();
        let second = project.create().unwrap();

        assert_ne!(first.id, second.id);
        let stored = project.store().find(&first.id).unwrap().unwrap();
        assert!(stored.diff.contains("+changed\n"));
        assert!(!stored.diff.contains("again"));
        assert!(second.diff.contains("+changed again"));
    }

    #[test]
    fn shows_renamed_deleted_and_binary_files() {
        let project = Project::new();
        let tree = &project.worktree;
        git(tree, &["mv", "old.txt", "renamed.txt"]).unwrap();
        fs::remove_file(tree.join("gone.txt")).unwrap();
        fs::write(tree.join("img.bin"), [0u8, 159, 146, 150, 0]).unwrap();
        git(tree, &["add", "-A"]).unwrap();

        let session = project.create().unwrap();
        let view = view(&project.sheet(), session).unwrap();

        assert_eq!(view.task_title.as_deref(), Some("Fix it"));
        let by_path = |p: &str| view.files.iter().find(|f| f.path == p).unwrap();
        let renamed = by_path("renamed.txt");
        assert_eq!(renamed.old_path.as_deref(), Some("old.txt"));
        assert_eq!(renamed.status, parse::FileStatus::Renamed);
        assert_eq!(by_path("gone.txt").status, parse::FileStatus::Deleted);
        let bin = by_path("img.bin");
        assert!(bin.binary && bin.hunks.is_empty());
        assert_eq!(bin.status, parse::FileStatus::Added);
    }

    #[test]
    fn refuses_a_main_checkout_with_no_branch() {
        let project = Project::new();
        git(&project.root, &["checkout", "--quiet", "--detach"]).unwrap();

        let e = project.create().unwrap_err();

        assert!(e.to_string().contains("no branch checked out"), "{e}");
    }

    #[test]
    fn the_view_has_the_comments_in_order() {
        let project = Project::new();
        fs::write(project.worktree.join("keep.txt"), "one\nTWO\nthree\n").unwrap();
        let session = project.create().unwrap();
        let store = project.store();
        let new = |text: &str| NewComment {
            author: Author::User,
            file: "keep.txt".into(),
            side: Side::New,
            start: 2,
            end: 2,
            text: text.into(),
        };
        let first = add_comment(&store, &session.id, new("first")).unwrap();
        let second = add_comment(&store, &session.id, new("second")).unwrap();

        let stored = store.find(&session.id).unwrap().unwrap();
        let json = serde_json::to_value(view(&project.sheet(), stored).unwrap()).unwrap();

        let ids: Vec<&str> = json["comments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, [first.id, second.id]);
        assert_eq!(json["comments"][0]["author"], "user");
    }

    #[test]
    fn formats_times() {
        assert_eq!(format_time(0), "1970-01-01 00:00 UTC");
        assert_eq!(format_time(1_796_825_000_000), "2026-12-09 14:03 UTC");
    }

    #[test]
    fn list_line_counts_files() {
        let mut session = Session {
            id: "abc12345".into(),
            task: 1,
            made_at: 0,
            parent_branch: "main".into(),
            merge_base: String::new(),
            head: String::new(),
            worktree: PathBuf::new(),
            diff: String::new(),
            comments: Vec::new(),
        };
        assert_eq!(
            list_line(&session).unwrap(),
            "abc12345  1970-01-01 00:00 UTC  0 files"
        );
        session.diff = "diff --git a a\n".into();
        assert!(list_line(&session).unwrap().ends_with("1 file"));
    }
}
