//! Starting an agent on a task, in the task's own git worktree.
//!
//! The work template (see [`crate::templates`]) tells the agent what the
//! task is and how to report on it: notes while it works, `blocked` when
//! it has a question for the client, and `review` when it has finished.
//! Only the client sets `done`, once they accept the work.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use crate::git::{git, is_worktree};
use crate::jobsheet::{self, JobSheet};
use crate::repo::TaskRepo;
use crate::task::Task;
use crate::{agent, brief, data_dir, templates};

/// The folder, under the project root, that holds the task worktrees.
pub const WORKTREE_DIR: &str = ".worktree";

/// Longest title part of a worktree name, in characters.
pub const MAX_SLUG_LEN: usize = 40;

/// Start an agent on a task: get its worktree ready, then run Claude there
/// in this terminal until it ends.
///
/// `worktree` overrides where the worktree goes, and should be absolute.
pub fn run<R: TaskRepo>(
    sheet: &JobSheet<R>,
    root: &Path,
    id: u64,
    worktree: Option<PathBuf>,
    terminal: Option<String>,
) -> io::Result<()> {
    let (task, path) = prepare(sheet, root, id, worktree, terminal)?;
    let template = templates::load(&data_dir::data_dir()?, templates::WORK)?;
    let message = templates::render_task(&template, &task, &brief::image_name_from_env(), &[])?;
    println!("Starting task {id} in {}", path.display());
    agent::run(&message, agent::work_model_from_env().as_deref(), &path)
}

/// Get a task ready for an agent: make (or reuse) its worktree, then record
/// the worktree on the task and mark it in progress. Returns the updated
/// task and the worktree's canonical path.
///
/// A task that is done is refused before git is touched, so it never gets
/// a worktree. `worktree` overrides where the worktree goes, and should be
/// absolute. Without it, the worktree already recorded on the task is
/// reused if it is still a git worktree (so a task started under an older
/// naming scheme keeps its work), else [`default_worktree`] is used.
/// `terminal` is the herdr terminal the agent will run in, if any.
pub fn prepare<R: TaskRepo>(
    sheet: &JobSheet<R>,
    root: &Path,
    id: u64,
    worktree: Option<PathBuf>,
    terminal: Option<String>,
) -> io::Result<(Task, PathBuf)> {
    let task = sheet.get(id)?;
    jobsheet::check_startable(&task)?;

    let path = worktree
        .or_else(|| recorded_worktree(&task))
        .unwrap_or_else(|| default_worktree(root, &task));
    ensure_worktree(root, &path, &worktree_name(&task))?;
    // It exists now, so this tidies away any `..` in the path.
    let path = path.canonicalize()?;
    let task = sheet.start(id, path.clone(), terminal)?;
    Ok((task, path))
}

/// The worktree recorded on a task, if it is still a git worktree.
pub fn recorded_worktree(task: &Task) -> Option<PathBuf> {
    task.worktree.clone().filter(|path| is_worktree(path))
}

/// The worktree and branch name for a task: `t-<id>-<slug>`,
/// e.g. `t-11-fix-the-login-bug`, or just `t-<id>` if the title
/// has nothing usable in it.
pub fn worktree_name(task: &Task) -> String {
    let slug = slug(&task.title);
    if slug.is_empty() {
        format!("t-{}", task.id)
    } else {
        format!("t-{}-{slug}", task.id)
    }
}

/// The title made safe for a folder and branch name: lowercase ASCII
/// letters and digits, with runs of anything else turned into one `-`,
/// at most [`MAX_SLUG_LEN`] characters. May be empty.
fn slug(title: &str) -> String {
    let mut slug = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.truncate(MAX_SLUG_LEN); // safe: the string is all ASCII
    slug.trim_end_matches('-').to_string()
}

/// Where a task's worktree goes when `--worktree` is not given:
/// `<root>/.worktree/t-<id>-<slug>`.
pub fn default_worktree(root: &Path, task: &Task) -> PathBuf {
    root.join(WORKTREE_DIR).join(worktree_name(task))
}

/// Make sure a worktree exists at `path`, on the branch `branch`.
///
/// - If `path` is already a git worktree, it is reused as it is, so a
///   blocked or interrupted task can be started again.
/// - If `path` exists but is not one, that is an error.
/// - Otherwise a worktree is added there. The branch is made from the
///   current `HEAD`, unless it already exists (say the old worktree was
///   removed), in which case the worktree checks it out.
///
/// `path` should be absolute: git would read a relative one from `root`.
pub fn ensure_worktree(root: &Path, path: &Path, branch: &str) -> io::Result<()> {
    if path.exists() {
        if is_worktree(path) {
            return Ok(());
        }
        return Err(io::Error::new(
            ErrorKind::AlreadyExists,
            format!("{} exists but is not a git worktree", path.display()),
        ));
    }

    let branch_ref = format!("refs/heads/{branch}");
    let branch_exists = git(root, &["rev-parse", "--verify", "--quiet", &branch_ref]).is_ok();

    let path = path.to_string_lossy();
    if branch_exists {
        git(root, &["worktree", "add", "--quiet", &path, branch])?;
    } else {
        git(root, &["worktree", "add", "--quiet", "-b", branch, &path])?;
    }
    Ok(())
}

/// The branch checked out in `dir`, or `None` if its `HEAD` is detached.
pub fn current_branch(dir: &Path) -> io::Result<Option<String>> {
    let branch = git(dir, &["branch", "--show-current"])?;
    Ok((!branch.is_empty()).then_some(branch))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::task::Status;
    use crate::testing::{add, repo, sheet};

    fn task(id: u64, title: &str) -> Task {
        Task {
            id,
            title: title.to_string(),
            body: String::new(),
            status: Status::Todo,
            notes: Vec::new(),
            worktree: None,
            terminals: Vec::new(),
        }
    }

    #[test]
    fn slug_is_made_safe() {
        assert_eq!(slug("Fix the login bug!"), "fix-the-login-bug");
        assert_eq!(slug("  --Odd__spacing--  "), "odd-spacing");
        assert_eq!(slug("café au lait"), "caf-au-lait");
        assert_eq!(slug("日本"), "");
    }

    #[test]
    fn slug_is_truncated_without_trailing_dash() {
        let title = format!("{} b", "a".repeat(MAX_SLUG_LEN - 1));
        let slug = slug(&title);
        assert_eq!(slug, "a".repeat(MAX_SLUG_LEN - 1));
        assert!(slug.len() <= MAX_SLUG_LEN);
    }

    #[test]
    fn worktree_name_has_id_and_slug() {
        assert_eq!(
            worktree_name(&task(11, "Fix the login bug")),
            "t-11-fix-the-login-bug"
        );
        assert_eq!(worktree_name(&task(3, "日本")), "t-3");
    }

    #[test]
    fn default_worktree_is_under_project_root() {
        assert_eq!(
            default_worktree(Path::new("/p"), &task(11, "Fix it")),
            Path::new("/p/.worktree/t-11-fix-it")
        );
    }

    #[test]
    fn default_template_renders() {
        let template = include_str!("../templates/work.md");
        let message = templates::render_task(template, &task(4, "Title"), "shaun", &[]).unwrap();
        assert!(message.contains("shaun update 4 --status review"));
        assert!(!message.contains("--status done"));
        assert!(!message.contains("{{"));
    }

    fn current_branch(dir: &Path) -> String {
        super::current_branch(dir).unwrap().unwrap_or_default()
    }

    #[test]
    fn ensure_worktree_adds_worktree_on_new_branch() {
        let repo = repo();
        let path = repo.path().join(".worktree/t-1-x");

        ensure_worktree(repo.path(), &path, "t-1-x").unwrap();

        assert!(path.join(".git").is_file());
        assert_eq!(current_branch(&path), "t-1-x");
    }

    #[test]
    fn ensure_worktree_reuses_existing_worktree() {
        let repo = repo();
        let path = repo.path().join(".worktree/t-1-x");
        ensure_worktree(repo.path(), &path, "t-1-x").unwrap();
        fs::write(path.join("work.txt"), "in progress").unwrap();

        ensure_worktree(repo.path(), &path, "t-1-x").unwrap();

        assert_eq!(
            fs::read_to_string(path.join("work.txt")).unwrap(),
            "in progress"
        );
    }

    #[test]
    fn ensure_worktree_reuses_existing_branch() {
        let repo = repo();
        git(repo.path(), &["branch", "t-1-x"]).unwrap();
        let path = repo.path().join(".worktree/t-1-x");

        ensure_worktree(repo.path(), &path, "t-1-x").unwrap();

        assert_eq!(current_branch(&path), "t-1-x");
    }

    #[test]
    fn prepare_makes_default_worktree_and_records_it() {
        let repo = repo();
        let root = repo.path().canonicalize().unwrap();
        let data = tempfile::tempdir().unwrap();
        let sheet = sheet(data.path(), &root);
        let task = add(&sheet, "Fix it");

        let (task, path) = prepare(&sheet, &root, task.id, None, None).unwrap();

        assert_eq!(path, root.join(".worktree/t-1-fix-it"));
        assert_eq!(current_branch(&path), "t-1-fix-it");
        assert_eq!(task.status, Status::InProgress);
        assert_eq!(sheet.get(task.id).unwrap().worktree, Some(path));
    }

    #[test]
    fn prepare_again_reuses_worktree_and_records_no_terminal() {
        // What `shaun start --prepare` does: the herdr mod runs it before it
        // opens the agent's tab, then `shaun start` runs it again there.
        let repo = repo();
        let root = repo.path().canonicalize().unwrap();
        let data = tempfile::tempdir().unwrap();
        let sheet = sheet(data.path(), &root);
        let task = add(&sheet, "Fix it");

        let (_, first) = prepare(&sheet, &root, task.id, None, None).unwrap();
        let (task, again) = prepare(&sheet, &root, task.id, None, Some("t7".into())).unwrap();

        assert_eq!(again, first);
        assert_eq!(task.status, Status::InProgress);
        assert_eq!(task.terminals, vec!["t7".to_string()]);
    }

    #[test]
    fn prepare_uses_given_worktree_and_tidies_its_path() {
        let repo = repo();
        let root = repo.path().canonicalize().unwrap();
        let data = tempfile::tempdir().unwrap();
        let sheet = sheet(data.path(), &root);
        let task = add(&sheet, "Fix it");

        let given = root.join("sub/../elsewhere");
        let (_, path) = prepare(&sheet, &root, task.id, Some(given), None).unwrap();

        assert_eq!(path, root.join("elsewhere"));
        assert_eq!(current_branch(&path), "t-1-fix-it");
    }

    #[test]
    fn prepare_reuses_recorded_worktree_with_old_name() {
        let repo = repo();
        let root = repo.path().canonicalize().unwrap();
        let data = tempfile::tempdir().unwrap();
        let sheet = sheet(data.path(), &root);
        let task = add(&sheet, "Fix it");
        // A task started before worktrees were named `t-...`.
        let old = root.join(".worktree/task-1-fix-it");
        ensure_worktree(&root, &old, "task-1-fix-it").unwrap();
        fs::write(old.join("work.txt"), "in progress").unwrap();
        sheet.start(task.id, old.clone(), None).unwrap();
        sheet.set_status(task.id, Status::Blocked).unwrap();

        let (task, path) = prepare(&sheet, &root, task.id, None, None).unwrap();

        assert_eq!(path, old);
        assert_eq!(current_branch(&path), "task-1-fix-it");
        assert!(path.join("work.txt").is_file());
        assert!(!root.join(".worktree/t-1-fix-it").exists());
        assert_eq!(task.status, Status::InProgress);
    }

    #[test]
    fn prepare_falls_back_to_default_when_recorded_worktree_is_gone() {
        let repo = repo();
        let root = repo.path().canonicalize().unwrap();
        let data = tempfile::tempdir().unwrap();
        let sheet = sheet(data.path(), &root);
        let task = add(&sheet, "Fix it");
        sheet
            .start(task.id, root.join(".worktree/task-1-fix-it"), None)
            .unwrap();
        sheet.set_status(task.id, Status::Blocked).unwrap();

        let (_, path) = prepare(&sheet, &root, task.id, None, None).unwrap();

        assert_eq!(path, root.join(".worktree/t-1-fix-it"));
        assert_eq!(current_branch(&path), "t-1-fix-it");
    }

    #[test]
    fn prepare_refuses_done_task_without_touching_git() {
        let repo = repo();
        let root = repo.path().canonicalize().unwrap();
        let data = tempfile::tempdir().unwrap();
        let sheet = sheet(data.path(), &root);
        let task = add(&sheet, "Fix it");
        sheet.set_status(task.id, Status::Done).unwrap();

        let err = prepare(&sheet, &root, task.id, None, None).unwrap_err();

        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert!(!root.join(WORKTREE_DIR).exists());
    }

    #[test]
    fn ensure_worktree_rejects_plain_folder() {
        let repo = repo();
        let path = repo.path().join("plain");
        fs::create_dir(&path).unwrap();

        let err = ensure_worktree(repo.path(), &path, "t-1-x").unwrap_err();
        assert_eq!(err.kind(), ErrorKind::AlreadyExists);
    }
}
