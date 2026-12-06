//! Landing a finished task: putting its branch onto its parent branch as one
//! commit. The parent branch is the one checked out in the main worktree,
//! the folder that holds the repository's `.git` folder.
//!
//! shaun only checks the task can be landed and hands over: an agent,
//! briefed by the land template (see [`crate::templates`]), does the git
//! work in the task's worktree, since it can resolve conflicts and write
//! the commit message. Running `shaun land` is the client accepting the
//! work, so that agent sets the task `done` once it has landed.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use crate::git::{git, is_worktree};
use crate::jobsheet::JobSheet;
use crate::repo::TaskRepo;
use crate::task::{Status, Task};
use crate::{agent, brief, data_dir, templates};

/// What the land template needs to know besides the task.
#[derive(Debug, PartialEq, Eq)]
pub struct Landing {
    /// The task's worktree.
    pub worktree: PathBuf,
    /// The task's branch, checked out in its worktree.
    pub branch: String,
    /// The parent branch: the branch it lands on.
    pub parent: String,
    /// The main worktree, which has the parent branch checked out.
    pub main_worktree: PathBuf,
}

/// Land a task: check it can be landed, record `terminal` on it, then run
/// Claude in its worktree, in this terminal, until it ends.
///
/// The parent branch is the branch checked out in the main worktree at
/// `root`.
pub fn run<R: TaskRepo>(
    sheet: &JobSheet<R>,
    root: &Path,
    id: u64,
    terminal: Option<String>,
) -> io::Result<()> {
    let task = sheet.get(id)?;
    let landing = prepare(&task, root)?;
    let template = templates::load(&data_dir::data_dir()?, templates::LAND)?;
    let message = render(&template, &task, &landing, &brief::image_name_from_env())?;
    if let Some(terminal) = terminal {
        sheet.add_terminal(id, terminal)?;
    }
    println!(
        "Landing task {id}: {} onto {}, in {}",
        landing.branch,
        landing.parent,
        landing.worktree.display()
    );
    agent::run(
        &message,
        agent::work_model_from_env().as_deref(),
        &landing.worktree,
    )
}

/// Check a task can be landed and find its worktree, its branch and its
/// parent branch: the branch checked out in the main worktree at `root`.
/// Changes nothing.
///
/// Refused: a task that is `todo` (it has no work yet) or `done`, one with
/// no recorded worktree or whose worktree is gone, and one whose worktree,
/// or the main worktree, has no branch checked out. (git won't check out
/// one branch in two worktrees, so the two branches differ.)
pub fn prepare(task: &Task, root: &Path) -> io::Result<Landing> {
    let refuse = |why: String| io::Error::new(ErrorKind::InvalidInput, why);
    let id = task.id;

    match task.status {
        Status::Todo => return Err(refuse(format!("task {id} has not been started"))),
        Status::Done => return Err(refuse(format!("task {id} is done"))),
        Status::InProgress | Status::Blocked | Status::Review => {}
    }
    let Some(recorded) = &task.worktree else {
        return Err(refuse(format!("task {id} has no worktree")));
    };
    let Some(worktree) = task.worktree.clone().filter(|path| is_worktree(path)) else {
        return Err(refuse(format!(
            "task {id}'s worktree {} is gone",
            recorded.display()
        )));
    };

    let branch = git(&worktree, &["branch", "--show-current"])?;
    if branch.is_empty() {
        return Err(refuse(format!(
            "task {id}'s worktree {} has no branch checked out",
            worktree.display()
        )));
    }

    let parent = git(root, &["branch", "--show-current"])?;
    if parent.is_empty() {
        return Err(refuse(format!(
            "the main worktree {} has no branch checked out, so there is no branch to land on",
            root.display()
        )));
    }

    Ok(Landing {
        worktree,
        branch,
        parent,
        main_worktree: root.to_path_buf(),
    })
}

/// The landing agent's first message: the land template filled in.
///
/// Placeholders: those of [`templates::render_task`], plus `{{branch}}`,
/// `{{parent-branch}}` and `{{main-worktree}}`.
pub fn render(
    template: &str,
    task: &Task,
    landing: &Landing,
    image_name: &str,
) -> io::Result<String> {
    let main_worktree = landing.main_worktree.to_string_lossy();
    templates::render_task(
        template,
        task,
        image_name,
        &[
            ("branch", landing.branch.as_str()),
            ("parent-branch", landing.parent.as_str()),
            ("main-worktree", &main_worktree),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{add, repo, sheet};

    /// Add a worktree at `<root>/.worktree/<branch>` on a new branch, and
    /// return its path.
    fn add_worktree(root: &Path, branch: &str) -> PathBuf {
        let path = root.join(".worktree").join(branch);
        let arg = path.to_string_lossy();
        git(root, &["worktree", "add", "--quiet", "-b", branch, &arg]).unwrap();
        path
    }

    /// A repository on branch `main`, a job sheet for it, and task 1 in
    /// progress in its worktree `.worktree/t-1-fix-it`.
    struct Setup {
        _repo: tempfile::TempDir,
        _data: tempfile::TempDir,
        root: PathBuf,
        sheet: JobSheet<crate::repo::fs::FsRepo>,
        worktree: PathBuf,
    }

    fn setup() -> Setup {
        let repo = repo();
        let root = repo.path().canonicalize().unwrap();
        git(&root, &["branch", "-M", "main"]).unwrap();
        let data = tempfile::tempdir().unwrap();
        let sheet = sheet(data.path(), &root);
        let task = add(&sheet, "Fix it");
        let worktree = add_worktree(&root, "t-1-fix-it");
        sheet.start(task.id, worktree.clone(), None).unwrap();
        Setup {
            _repo: repo,
            _data: data,
            root,
            sheet,
            worktree,
        }
    }

    fn refusal(setup: &Setup) -> String {
        let task = setup.sheet.get(1).unwrap();
        let err = prepare(&task, &setup.root).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput, "{err}");
        err.to_string()
    }

    #[test]
    fn prepare_finds_worktree_branch_and_parent() {
        let s = setup();
        s.sheet.set_status(1, Status::Review).unwrap();
        let task = s.sheet.get(1).unwrap();

        let landing = prepare(&task, &s.root).unwrap();

        assert_eq!(
            landing,
            Landing {
                worktree: s.worktree.clone(),
                branch: "t-1-fix-it".to_string(),
                parent: "main".to_string(),
                main_worktree: s.root.clone(),
            }
        );
    }

    #[test]
    fn missing_task_is_refused() {
        let s = setup();
        let err = s.sheet.get(9).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn todo_task_is_refused() {
        let s = setup();
        add(&s.sheet, "Not started");
        let task = s.sheet.get(2).unwrap();
        let err = prepare(&task, &s.root).unwrap_err();
        assert!(err.to_string().contains("not been started"), "{err}");
    }

    #[test]
    fn done_task_is_refused() {
        let s = setup();
        s.sheet.set_status(1, Status::Done).unwrap();
        assert!(refusal(&s).contains("is done"));
    }

    #[test]
    fn task_without_worktree_is_refused() {
        let s = setup();
        add(&s.sheet, "No worktree");
        s.sheet.set_status(2, Status::Review).unwrap();
        let task = s.sheet.get(2).unwrap();
        let err = prepare(&task, &s.root).unwrap_err();
        assert!(err.to_string().contains("has no worktree"), "{err}");
    }

    #[test]
    fn task_whose_worktree_is_gone_is_refused() {
        let s = setup();
        let path = s.worktree.to_string_lossy().to_string();
        git(&s.root, &["worktree", "remove", &path]).unwrap();
        assert!(refusal(&s).contains("is gone"));
    }

    #[test]
    fn detached_main_worktree_is_refused() {
        let s = setup();
        git(&s.root, &["checkout", "--quiet", "--detach"]).unwrap();
        assert!(refusal(&s).contains("no branch to land on"));
    }

    #[test]
    fn detached_task_worktree_is_refused() {
        let s = setup();
        git(&s.worktree, &["checkout", "--quiet", "--detach"]).unwrap();
        assert!(refusal(&s).contains("no branch checked out"));
    }

    #[test]
    fn prepare_changes_nothing() {
        let s = setup();
        s.sheet.set_status(1, Status::Review).unwrap();
        let before = s.sheet.get(1).unwrap();
        prepare(&before, &s.root).unwrap();
        assert_eq!(s.sheet.get(1).unwrap(), before);
    }

    #[test]
    fn existing_worktree_on_other_branch_is_used_as_recorded() {
        // The branch is read from the worktree, not worked out from the title.
        let s = setup();
        add(&s.sheet, "Old");
        let old = add_worktree(&s.root, "task-2-old");
        s.sheet.start(2, old, None).unwrap();
        let task = s.sheet.get(2).unwrap();

        let landing = prepare(&task, &s.root).unwrap();

        assert_eq!(landing.branch, "task-2-old");
    }

    #[test]
    fn default_template_renders() {
        let template = include_str!("../templates/land.md");
        let task = Task {
            id: 4,
            title: "Title".to_string(),
            body: "Body".to_string(),
            status: Status::Review,
            notes: Vec::new(),
            worktree: None,
            terminals: Vec::new(),
        };
        let landing = Landing {
            worktree: PathBuf::from("/w"),
            branch: "t-4-title".to_string(),
            parent: "main".to_string(),
            main_worktree: PathBuf::from("/p"),
        };

        let message = render(template, &task, &landing, "shaun").unwrap();

        assert!(
            !message.contains("{{"),
            "unfilled placeholder in:\n{message}"
        );
        // The already-landed check, the rebase, the squash and done.
        assert!(message.contains("already landed"));
        assert!(message.contains("git rev-list --count main..t-4-title"));
        assert!(message.contains("git rebase main"));
        assert!(message.contains("git reset --soft main"));
        assert!(message.contains("git -C /p merge --ff-only t-4-title"));
        assert!(message.contains("shaun update 4 --status done"));
        assert!(message.contains("shaun update 4 --status blocked"));
    }
}
