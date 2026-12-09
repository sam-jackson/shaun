//! `shaun diff review`: Claude replies to the comment conversations on a
//! session that the user has the last word in.
//!
//! shaun picks nothing out for Claude: it checks there is something to
//! answer, briefs Claude with the review template (see [`crate::templates`])
//! and runs it unattended, in the session's worktree, allowed to read and to
//! run `diff show` and `diff comment reply`, and nothing that changes files.

use std::io::{self, ErrorKind};

use super::comment::{is_unanswered, threads};
use super::{Comment, Session, store::FsDiffStore};
use crate::git::is_worktree;
use crate::jobsheet::JobSheet;
use crate::repo::TaskRepo;
use crate::task::Task;
use crate::{agent, brief, data_dir, start, templates};

/// The last comment of each conversation the user has the last word in, in
/// the order the conversations began (see [`threads`]).
pub fn unanswered(comments: &[Comment]) -> Vec<&Comment> {
    threads(comments)
        .into_iter()
        .filter(|thread| is_unanswered(thread))
        .filter_map(|thread| thread.last().copied())
        .collect()
}

/// Review session `session_id`: record `terminal` on its task, then run
/// Claude in the session's worktree, in this terminal, until it ends.
/// Says so and runs nothing if no conversation is unanswered.
pub fn review<R: TaskRepo>(
    sheet: &JobSheet<R>,
    store: &FsDiffStore,
    session_id: &str,
    terminal: Option<String>,
) -> io::Result<()> {
    let session = store.find(session_id)?.ok_or_else(|| {
        io::Error::new(ErrorKind::NotFound, format!("no diff session {session_id}"))
    })?;
    check_worktree(&session)?;
    let task = sheet.get(session.task)?;
    let count = unanswered(&session.comments).len();
    if count == 0 {
        println!(
            "Session {}: no unanswered comments.",
            super::short(&session.id)
        );
        return Ok(());
    }
    let template = templates::load(&data_dir::data_dir()?, templates::REVIEW)?;
    let image_name = brief::image_name_from_env();
    let message = render(&template, &task, &session, &image_name)?;
    if let Some(terminal) = terminal {
        sheet.add_terminal(task.id, terminal)?;
    }
    println!(
        "Replying to {count} comment conversation{} on session {} of task {}, in {}",
        if count == 1 { "" } else { "s" },
        super::short(&session.id),
        task.id,
        session.worktree.display()
    );
    let allowed = allowed_tools(&image_name);
    agent::run_unattended(
        &message,
        agent::work_model_from_env().as_deref(),
        agent::Restrictions {
            allowed: &allowed.iter().map(String::as_str).collect::<Vec<_>>(),
            disallowed: DISALLOWED,
        },
        &session.worktree,
    )
}

/// Refuse a session whose worktree is gone.
fn check_worktree(session: &Session) -> io::Result<()> {
    if is_worktree(&session.worktree) {
        return Ok(());
    }
    Err(io::Error::new(
        ErrorKind::NotFound,
        format!(
            "session {}'s worktree {} is not a git worktree any more",
            super::short(&session.id),
            session.worktree.display()
        ),
    ))
}

/// What the reviewing Claude may use without asking: it can read, run
/// shaun's `diff show` and `diff comment reply`, and read-only git.
fn allowed_tools(image_name: &str) -> Vec<String> {
    let mut tools: Vec<String> = ["Read", "Grep", "Glob"].map(String::from).into();
    for command in [
        format!("{image_name} diff show"),
        format!("{image_name} diff comment reply"),
        "git show".to_string(),
        "git diff".to_string(),
        "git log".to_string(),
    ] {
        tools.push(format!("Bash({command} *)"));
    }
    tools
}

/// What it may not use at all.
const DISALLOWED: &[&str] = &["Edit", "Write", "NotebookEdit"];

/// The review template for `session`, with the task's placeholders and
/// `{{session}}`, `{{branch}}`, `{{parent-branch}}`, `{{merge-base}}`,
/// `{{head}}` and `{{worktree}}`.
fn render(template: &str, task: &Task, session: &Session, image_name: &str) -> io::Result<String> {
    let worktree = session.worktree.display().to_string();
    // The branch now; the commit if the worktree has none checked out.
    let branch = start::current_branch(&session.worktree)
        .ok()
        .flatten()
        .unwrap_or_else(|| session.head.clone());
    templates::render_task(
        template,
        task,
        image_name,
        &[
            ("session", &session.id),
            ("branch", &branch),
            ("parent-branch", &session.parent_branch),
            ("merge-base", &session.merge_base),
            ("head", &session.head),
            ("worktree", &worktree),
        ],
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::diff::{Author, Side};
    use crate::testing::{add, repo, sheet};

    fn comment(id: &str, author: Author, made_at: u64, reply_to: Option<&str>) -> Comment {
        Comment {
            id: id.to_string(),
            author,
            made_at,
            file: "a.txt".to_string(),
            side: Side::New,
            start: 1,
            end: 1,
            text: format!("text {id}"),
            reply_to: reply_to.map(String::from),
        }
    }

    fn ids(comments: Vec<&Comment>) -> Vec<&str> {
        comments.into_iter().map(|c| c.id.as_str()).collect()
    }

    #[test]
    fn a_new_thread_is_unanswered() {
        let comments = [comment("a", Author::User, 1, None)];
        assert_eq!(ids(unanswered(&comments)), ["a"]);
    }

    #[test]
    fn a_thread_the_agent_answered_is_not() {
        let comments = [
            comment("a", Author::User, 1, None),
            comment("b", Author::Agent, 2, Some("a")),
        ];
        assert!(unanswered(&comments).is_empty());
    }

    #[test]
    fn a_follow_up_after_the_agent_reply_is_unanswered() {
        let comments = [
            comment("a", Author::User, 1, None),
            comment("b", Author::Agent, 2, Some("a")),
            comment("c", Author::User, 3, Some("a")),
            comment("d", Author::User, 1, None),
            comment("e", Author::Agent, 2, Some("d")),
        ];
        assert_eq!(ids(unanswered(&comments)), ["c"]);
    }

    #[test]
    fn a_reply_whose_parent_was_deleted_is_a_thread_of_its_own() {
        let comments = [comment("c", Author::User, 3, Some("gone"))];
        assert_eq!(ids(unanswered(&comments)), ["c"]);
        let comments = [comment("c", Author::Agent, 3, Some("gone"))];
        assert!(unanswered(&comments).is_empty());
    }

    fn session(id: &str, task: u64, worktree: PathBuf) -> Session {
        Session {
            id: format!("{id:0<40}"),
            task,
            made_at: 1,
            parent_branch: "main".to_string(),
            merge_base: "abc1234".to_string(),
            head: "def5678".to_string(),
            worktree,
            diff: String::new(),
            comments: Vec::new(),
        }
    }

    #[test]
    fn renders_the_template() {
        let data = tempfile::tempdir().unwrap();
        let repo = repo();
        let root = repo.path().canonicalize().unwrap();
        let task = add(&sheet(data.path(), &root), "Fix it");
        let session = session("5e551234", task.id, root.clone());

        let message = render(
            "{{id}} {{title}} {{session}} {{parent-branch}} {{merge-base}} {{head}} {{worktree}} `{{image-name}}`",
            &task,
            &session,
            "shaun",
        )
        .unwrap();

        assert_eq!(
            message,
            format!(
                "{} Fix it {:0<40} main abc1234 def5678 {} `shaun`",
                task.id,
                "5e551234",
                root.display()
            )
        );
        let built_in = render(
            &templates::load(data.path(), templates::REVIEW).unwrap(),
            &task,
            &session,
            "shaun",
        )
        .unwrap();
        assert!(built_in.contains(&format!("shaun diff show {:0<40} --json", "5e551234")));
        assert!(!built_in.contains("{{"), "{built_in}");
    }

    #[test]
    fn allows_reading_and_replying_only() {
        let allowed = allowed_tools("shaun");
        assert!(allowed.contains(&"Bash(shaun diff comment reply *)".to_string()));
        assert!(allowed.contains(&"Bash(git log *)".to_string()));
        assert!(!allowed.iter().any(|t| t.starts_with("Edit")));
        assert_eq!(DISALLOWED, ["Edit", "Write", "NotebookEdit"]);
    }

    #[test]
    fn refuses_a_missing_session() {
        let data = tempfile::tempdir().unwrap();
        let repo = repo();
        let root = repo.path().canonicalize().unwrap();
        let store = FsDiffStore::new(data.path().to_path_buf());

        let e = review(&sheet(data.path(), &root), &store, "dead", None).unwrap_err();

        assert_eq!(e.kind(), ErrorKind::NotFound);
        assert!(e.to_string().contains("no diff session dead"), "{e}");
    }

    #[test]
    fn refuses_a_session_whose_worktree_is_gone() {
        let data = tempfile::tempdir().unwrap();
        let repo = repo();
        let root = repo.path().canonicalize().unwrap();
        let sheet = sheet(data.path(), &root);
        let task = add(&sheet, "t");
        let store = FsDiffStore::new(data.path().to_path_buf());
        let gone = session("5e551234", task.id, root.join(".worktree/gone"));
        store.save(&gone).unwrap();

        let e = review(&sheet, &store, "5e551234", None).unwrap_err();

        assert!(e.to_string().contains("is not a git worktree"), "{e}");
    }

    #[test]
    fn says_so_and_runs_nothing_with_no_unanswered_comments() {
        let data = tempfile::tempdir().unwrap();
        let repo = repo();
        let root = repo.path().canonicalize().unwrap();
        let sheet = sheet(data.path(), &root);
        let task = add(&sheet, "t");
        let store = FsDiffStore::new(data.path().to_path_buf());
        let mut answered = session("5e551234", task.id, root.clone());
        answered.comments = vec![
            comment("a", Author::User, 1, None),
            comment("b", Author::Agent, 2, Some("a")),
        ];
        store.save(&answered).unwrap();

        // Would fail trying to run claude with a terminal to record, if it ran.
        review(&sheet, &store, "5e551234", Some("term".into())).unwrap();

        assert!(sheet.get(task.id).unwrap().terminals.is_empty());
    }
}
