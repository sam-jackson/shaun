//! Starting an agent on a task, in the task's own git worktree.
//!
//! The work template (see [`crate::templates`]) tells the agent what the
//! task is and how to report on it: notes while it works, `blocked` when
//! it has a question for the client, and `review` when it has finished.
//! Only the client sets `done`, once they accept the work.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::jobsheet::{self, JobSheet};
use crate::repo::TaskRepo;
use crate::task::Task;
use crate::{brief, data_dir, templates};

/// The folder, under the project root, that holds the task worktrees.
pub const WORKTREE_DIR: &str = ".worktree";

/// Longest title part of a worktree name, in characters.
pub const MAX_SLUG_LEN: usize = 40;

/// Optionally names the model Claude runs as, e.g. `opus` or `sonnet`.
const MODEL_ENV: &str = "CLAUDE_WORK_AGENT";

/// The placeholder a work template must contain, so the agent knows which
/// task to report on.
const ID_PLACEHOLDER: &str = "{{id}}";

/// Shown in place of `{{notes}}` when a task has none yet.
const NO_NOTES: &str = "(none yet)";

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
    let message = render(&template, &task, &brief::image_name_from_env())?;
    println!("Starting task {id} in {}", path.display());
    start_agent(&message, model_from_env().as_deref(), &path)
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
fn recorded_worktree(task: &Task) -> Option<PathBuf> {
    task.worktree.clone().filter(|path| is_worktree(path))
}

/// Whether `path` is a git worktree. A linked worktree has a `.git` file
/// (the main checkout, a folder).
fn is_worktree(path: &Path) -> bool {
    path.join(".git").exists()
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
        git(root, &["worktree", "add", "--quiet", &path, branch])
    } else {
        git(root, &["worktree", "add", "--quiet", "-b", branch, &path])
    }
}

/// Run git in `dir`, failing with git's own message if it fails.
fn git(dir: &Path, args: &[&str]) -> io::Result<()> {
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
    Ok(())
}

/// The agent's first message: the work template with the task and
/// executable name filled in.
///
/// Placeholders: `{{id}}` (required), `{{title}}`, `{{body}}`, `{{notes}}`
/// and `{{image-name}}`. Unknown ones are left as written.
pub fn render(template: &str, task: &Task, image_name: &str) -> io::Result<String> {
    if !template.contains(ID_PLACEHOLDER) {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("the work template does not contain {ID_PLACEHOLDER}"),
        ));
    }

    let id = task.id.to_string();
    let notes = format_notes(&task.notes);
    let values = [
        ("id", id.as_str()),
        ("title", task.title.as_str()),
        ("body", task.body.as_str()),
        ("notes", notes.as_str()),
        ("image-name", image_name),
    ];
    Ok(fill(template, &values))
}

/// Replace each `{{name}}` in `template` with its value, in one pass, so a
/// value that happens to contain `{{...}}` (say a body that quotes a
/// template) is left as written.
fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let value = after.find("}}").and_then(|end| {
            let name = &after[..end];
            values
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value, end))
        });
        match value {
            Some((value, end)) => {
                out.push_str(value);
                rest = &after[end + 2..];
            }
            None => {
                // Not a placeholder we know: keep the `{{` and move on.
                out.push_str("{{");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The notes as a Markdown list, oldest first.
fn format_notes(notes: &[String]) -> String {
    if notes.is_empty() {
        return NO_NOTES.to_string();
    }
    notes
        .iter()
        .map(|note| format!("- {note}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The model named by `$CLAUDE_WORK_AGENT`, if it is set and not empty.
pub fn model_from_env() -> Option<String> {
    std::env::var(MODEL_ENV)
        .ok()
        .filter(|model| !model.is_empty())
}

/// Run Claude in this terminal, in `worktree`, with this message, and wait
/// for it to end.
pub fn start_agent(message: &str, model: Option<&str>, worktree: &Path) -> io::Result<()> {
    let status = Command::new("claude")
        .args(brief::claude_args(message, model))
        .current_dir(worktree)
        .status()
        .map_err(|e| io::Error::new(e.kind(), format!("could not run claude: {e}")))?;
    if !status.success() {
        return Err(io::Error::other(format!("claude failed ({status})")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::repo::fs::FsRepo;
    use crate::task::{NewTask, Status};

    fn task(id: u64, title: &str) -> Task {
        Task {
            id,
            title: title.to_string(),
            body: String::new(),
            status: Status::Todo,
            parent: None,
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
    fn render_fills_in_every_placeholder() {
        let mut task = task(7, "Title");
        task.body = "The body".to_string();
        task.notes = vec!["one".to_string(), "two".to_string()];

        let message = render(
            "{{id}} {{title}}\n{{body}}\n{{notes}}\n`{{image-name}} update {{id}}`",
            &task,
            "shaun",
        )
        .unwrap();
        assert_eq!(message, "7 Title\nThe body\n- one\n- two\n`shaun update 7`");
    }

    #[test]
    fn render_says_when_there_are_no_notes() {
        let message = render("{{id}}: {{notes}}", &task(1, "t"), "shaun").unwrap();
        assert_eq!(message, format!("1: {NO_NOTES}"));
    }

    #[test]
    fn render_leaves_placeholders_in_values_alone() {
        let mut task = task(1, "about {{id}}");
        task.body = "uses {{image-name}}".to_string();

        let message = render("{{id}} {{title}} {{body}}", &task, "shaun").unwrap();
        assert_eq!(message, "1 about {{id}} uses {{image-name}}");
    }

    #[test]
    fn render_leaves_unknown_placeholders_alone() {
        let message = render("{{id}} {{other}} {{ {{id}}", &task(1, "t"), "shaun").unwrap();
        assert_eq!(message, "1 {{other}} {{ 1");
    }

    #[test]
    fn render_rejects_template_without_id() {
        let err = render("no id here", &task(1, "t"), "shaun").unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn default_template_renders() {
        let template = include_str!("../templates/work.md");
        let message = render(template, &task(4, "Title"), "shaun").unwrap();
        assert!(message.contains("shaun update 4 --status review"));
        assert!(!message.contains("--status done"));
        assert!(!message.contains("{{"));
    }

    /// A git repository with one commit, so worktrees can be added.
    fn repo() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        git(root, &["init", "--quiet"]).unwrap();
        git(
            root,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "--allow-empty",
                "-m",
                "init",
            ],
        )
        .unwrap();
        tmp
    }

    fn current_branch(dir: &Path) -> String {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["branch", "--show-current"])
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_string()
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

    /// A job sheet kept in `data`, for the project at `root`.
    fn sheet(data: &Path, root: &Path) -> JobSheet<FsRepo> {
        JobSheet::new(FsRepo::new(data.to_path_buf(), root.to_path_buf()))
    }

    fn add(sheet: &JobSheet<FsRepo>, title: &str) -> Task {
        sheet
            .add(
                NewTask {
                    title: title.to_string(),
                    body: String::new(),
                    parent: None,
                },
                None,
            )
            .unwrap()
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
