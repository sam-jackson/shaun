//! Tools: commands the client runs on a task's work, in the task's
//! worktree, such as a diff against the branch the task was made from.
//!
//! The tools are the hardcoded [`TOOLS`] list. `shaun tools` lists them and
//! `shaun tool <id> <name>` runs one; the herdr mod offers the same list in
//! a task's dialog. Adding a tool means adding an entry to [`TOOLS`] and
//! nothing else.

use std::io::{self, ErrorKind, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

use crate::jobsheet::JobSheet;
use crate::repo::TaskRepo;
use crate::start;
use crate::task::Task;
use crate::templates;

/// A command to run on a task's work.
///
/// `command` is an argv list, run in the task's worktree. Each item may hold
/// [`PLACEHOLDERS`], filled in before it runs. Nothing goes through a
/// shell: an item is one argument, whatever its value holds.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Tool {
    /// The tool's name, unique among the tools, as `shaun tool` takes it
    pub name: &'static str,

    /// What the tool does, in a short line
    pub description: &'static str,

    /// The program and its arguments
    #[serde(skip)]
    pub command: &'static [&'static str],

    /// Whether the tool is an agent (Claude Code), which sets its own
    /// terminal title to its topic: the herdr mod opens its tab unnamed so
    /// that title shows, where any other tool's tab is named after it
    pub agent: bool,
}

/// The tools there are, in the order they are listed.
pub const TOOLS: &[Tool] = &[
    Tool {
        name: "git-diff",
        description: "Diff the worktree against its merge base with the main checkout's branch",
        // Against the fork point, so it shows the task's committed and
        // uncommitted changes, and nothing changed only on that branch since.
        command: &["git", "diff", "--merge-base", "{{root-branch}}"],
        agent: false,
    },
    Tool {
        name: "git-difftool",
        description: "Open the git-diff changes in your configured git difftool",
        command: &[
            "git",
            "difftool",
            "--no-prompt",
            "--merge-base",
            "{{root-branch}}",
        ],
        agent: false,
    },
    Tool {
        name: "idealite",
        description: "Open the worktree in IntelliJ IDEA Lite",
        command: &["idealite", "."],
        agent: false,
    },
    Tool {
        name: "idea",
        description: "Open the worktree in IntelliJ IDEA",
        command: &["idea", "."],
        agent: false,
    },
    Tool {
        name: "bash",
        description: "Open a bash shell in the worktree",
        command: &["bash"],
        agent: false,
    },
    Tool {
        name: "claude",
        description: "Start Claude Code in the worktree",
        command: &["claude"],
        agent: true,
    },
];

/// The placeholders a tool's command may use:
///
/// - `{{id}}`: the task's id
/// - `{{worktree}}`: the task's worktree
/// - `{{branch}}`: the branch checked out in the worktree
/// - `{{root}}`: the project root, its main checkout
/// - `{{root-branch}}`: the branch checked out in the main checkout now
pub const PLACEHOLDERS: &[&str] = &["id", "worktree", "branch", "root", "root-branch"];

/// The tool named `name`, or a `NotFound` error naming the tools there are.
pub fn find<'a>(tools: &'a [Tool], name: &str) -> io::Result<&'a Tool> {
    tools.iter().find(|tool| tool.name == name).ok_or_else(|| {
        let names: Vec<&str> = tools.iter().map(|tool| tool.name).collect();
        io::Error::new(
            ErrorKind::NotFound,
            format!("no tool named {name} (the tools are: {})", names.join(", ")),
        )
    })
}

/// The tools as a JSON array of `{ "name", "description" }`, for other
/// programs to read.
pub fn list_json(tools: &[Tool]) -> io::Result<String> {
    serde_json::to_string_pretty(tools).map_err(io::Error::other)
}

/// Run a tool for a task, in the task's worktree, in this terminal.
///
/// The tool replaces shaun (`exec`), so it gets the terminal's signals,
/// such as Ctrl-C, to itself, and whatever started shaun sees the tool end
/// as it did. So this returns only if the tool can't be run, with why.
///
/// `terminal` is the herdr terminal the tool runs in, if any. It is
/// recorded on the task, as an agent's is, so the task lists it while it
/// is live. The task's status is left alone.
///
/// Nothing runs, and nothing is recorded, if the task or the tool can't be
/// found, the task has no worktree, or a placeholder the tool uses can't be
/// filled.
pub fn run<R: TaskRepo>(
    sheet: &JobSheet<R>,
    root: &Path,
    id: u64,
    name: &str,
    terminal: Option<String>,
) -> io::Error {
    let (worktree, argv) = match prepare(sheet, root, id, name, terminal) {
        Ok(prepared) => prepared,
        Err(e) => return e,
    };
    println!("Running {} for task {id} in {}", name, worktree.display());
    // exec skips Rust's exit, which would flush stdout.
    let _ = io::stdout().flush();
    let e = Command::new(&argv[0])
        .args(&argv[1..])
        .current_dir(&worktree)
        .exec();
    io::Error::new(e.kind(), format!("could not run {}: {e}", argv[0]))
}

/// Check a tool can run for a task and record `terminal` on the task.
/// Returns where to run the tool and its argv, as [`command`] does.
fn prepare<R: TaskRepo>(
    sheet: &JobSheet<R>,
    root: &Path,
    id: u64,
    name: &str,
    terminal: Option<String>,
) -> io::Result<(PathBuf, Vec<String>)> {
    let task = sheet.get(id)?;
    let tool = find(TOOLS, name)?;
    let prepared = command(&task, root, tool)?;
    if let Some(terminal) = terminal {
        sheet.add_terminal(id, terminal)?;
    }
    Ok(prepared)
}

/// Where to run `tool` for `task`, and its argv with the placeholders
/// filled in. `root` is the project root.
pub fn command(task: &Task, root: &Path, tool: &Tool) -> io::Result<(PathBuf, Vec<String>)> {
    let worktree = task_worktree(task)?;
    if tool.command.is_empty() {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("tool {} has no command", tool.name),
        ));
    }
    let unknown = tool
        .command
        .iter()
        .flat_map(|arg| placeholders(arg))
        .find(|name| !PLACEHOLDERS.contains(name));
    if let Some(name) = unknown {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!(
                "tool {} uses an unknown placeholder {{{{{name}}}}}",
                tool.name
            ),
        ));
    }

    // Only look up what the tool uses, so a tool that doesn't need the
    // parent branch runs without one.
    let uses = |name: &str| {
        tool.command
            .iter()
            .any(|arg| placeholders(arg).contains(&name))
    };
    let mut values = vec![
        ("id", task.id.to_string()),
        ("worktree", path_str(&worktree)?.to_string()),
        ("root", path_str(root)?.to_string()),
    ];
    if uses("branch") {
        let branch = start::current_branch(&worktree)?.ok_or_else(|| {
            io::Error::new(
                ErrorKind::NotFound,
                format!("task {}'s worktree has no branch checked out", task.id),
            )
        })?;
        values.push(("branch", branch));
    }
    if uses("root-branch") {
        let branch = start::current_branch(root)?.ok_or_else(|| {
            io::Error::new(
                ErrorKind::NotFound,
                format!(
                    "the main checkout {} has no branch checked out",
                    root.display()
                ),
            )
        })?;
        values.push(("root-branch", branch));
    }

    let values: Vec<(&str, &str)> = values.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let argv = tool
        .command
        .iter()
        .map(|arg| templates::fill(arg, &values))
        .collect();
    Ok((worktree, argv))
}

/// The task's worktree, or an error if it has none or it has gone.
pub fn task_worktree(task: &Task) -> io::Result<PathBuf> {
    let Some(recorded) = &task.worktree else {
        return Err(io::Error::new(
            ErrorKind::NotFound,
            format!("task {} has no worktree: start it first", task.id),
        ));
    };
    start::recorded_worktree(task).ok_or_else(|| {
        io::Error::new(
            ErrorKind::NotFound,
            format!(
                "task {}'s worktree {} is not a git worktree any more",
                task.id,
                recorded.display()
            ),
        )
    })
}

/// The names of the `{{name}}` placeholders in `arg`.
fn placeholders(arg: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = arg;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else { break };
        names.push(&after[..end]);
        rest = &after[end + 2..];
    }
    names
}

fn path_str(path: &Path) -> io::Result<&str> {
    path.to_str().ok_or_else(|| {
        io::Error::new(
            ErrorKind::InvalidData,
            format!("{} is not valid UTF-8", path.display()),
        )
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::git::git;
    use crate::task::Status;
    use crate::testing::{add, repo, sheet};

    const ECHO: Tool = Tool {
        name: "echo",
        description: "Echo the placeholders",
        command: &[
            "echo",
            "{{id}}",
            "{{worktree}}",
            "{{branch}}",
            "{{root}}",
            "{{root-branch}}",
        ],
        agent: false,
    };

    /// A project with a `base` branch and task 1 started on it, and the
    /// folders that hold them. The task is returned as stored.
    fn started() -> (tempfile::TempDir, tempfile::TempDir, PathBuf, Task) {
        let repo = repo();
        let root = repo.path().canonicalize().unwrap();
        git(&root, &["checkout", "--quiet", "-b", "base"]).unwrap();
        let data = tempfile::tempdir().unwrap();
        let sheet = sheet(data.path(), &root);
        let task = add(&sheet, "Fix it");
        let (task, _) = start::prepare(&sheet, &root, task.id, None, None).unwrap();
        (repo, data, root, task)
    }

    #[test]
    fn every_tool_uses_known_placeholders_only() {
        for tool in TOOLS {
            assert!(!tool.command.is_empty(), "{} has no command", tool.name);
            for arg in tool.command {
                for name in placeholders(arg) {
                    assert!(
                        PLACEHOLDERS.contains(&name),
                        "{} uses unknown placeholder {{{{{name}}}}}",
                        tool.name
                    );
                }
            }
        }
    }

    #[test]
    fn tool_names_are_unique() {
        for (i, tool) in TOOLS.iter().enumerate() {
            assert!(
                TOOLS[i + 1..].iter().all(|other| other.name != tool.name),
                "two tools are named {}",
                tool.name
            );
        }
    }

    #[test]
    fn placeholders_are_found() {
        assert_eq!(placeholders("a{{id}}b{{x}}{{ c"), ["id", "x"]);
        assert!(placeholders("plain").is_empty());
    }

    #[test]
    fn list_json_has_name_description_and_agent() {
        let json: serde_json::Value = serde_json::from_str(&list_json(&[ECHO]).unwrap()).unwrap();
        assert_eq!(
            json,
            serde_json::json!([{ "name": "echo", "description": "Echo the placeholders", "agent": false }])
        );
    }

    #[test]
    fn find_names_the_tools_when_there_is_no_such_tool() {
        assert_eq!(find(&[ECHO], "echo").unwrap().name, "echo");
        let err = find(&[ECHO], "nope").unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NotFound);
        assert!(err.to_string().contains("echo"));
    }

    #[test]
    fn command_fills_every_placeholder() {
        let (_repo, _data, root, task) = started();
        let worktree = task.worktree.clone().unwrap();

        let (dir, argv) = command(&task, &root, &ECHO).unwrap();

        assert_eq!(dir, worktree);
        assert_eq!(
            argv,
            [
                "echo",
                "1",
                worktree.to_str().unwrap(),
                "t-1-fix-it",
                root.to_str().unwrap(),
                "base",
            ]
        );
    }

    #[test]
    fn values_with_spaces_and_shell_characters_stay_one_argument() {
        let (_repo, _data, root, mut task) = started();
        let tool = Tool {
            command: &["printf", "%s\\n", "{{worktree}}", "{{id}}"],
            ..ECHO
        };
        let space = root.join(".worktree/with space; $HOME");
        start::ensure_worktree(&root, &space, "spaced").unwrap();
        task.worktree = Some(space.clone());

        let (_, argv) = command(&task, &root, &tool).unwrap();

        assert_eq!(argv, ["printf", "%s\\n", space.to_str().unwrap(), "1"]);
        let output = Command::new(&argv[0]).args(&argv[1..]).output().unwrap();
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            format!("{}\n1\n", space.display())
        );
    }

    #[test]
    fn command_refuses_unknown_placeholder() {
        let (_repo, _data, root, task) = started();
        let tool = Tool {
            command: &["echo", "{{nope}}"],
            ..ECHO
        };

        let err = command(&task, &root, &tool).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
        assert!(err.to_string().contains("{{nope}}"));
    }

    #[test]
    fn command_refuses_task_without_worktree() {
        let repo = repo();
        let root = repo.path().canonicalize().unwrap();
        let data = tempfile::tempdir().unwrap();
        let task = add(&sheet(data.path(), &root), "Fix it");

        let err = command(&task, &root, &ECHO).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NotFound);
        assert!(err.to_string().contains("has no worktree"));
    }

    #[test]
    fn command_refuses_task_whose_worktree_is_gone() {
        let (_repo, _data, root, task) = started();
        fs::remove_dir_all(task.worktree.as_ref().unwrap()).unwrap();

        let err = command(&task, &root, &ECHO).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NotFound);
        assert!(err.to_string().contains("not a git worktree any more"));
    }

    #[test]
    fn run_refuses_unknown_task_and_tool() {
        let (_repo, data, root, task) = started();
        let sheet = sheet(data.path(), &root);
        assert_eq!(task.status, Status::InProgress);

        let err = run(&sheet, &root, 99, "git-diff", None);
        assert_eq!(err.kind(), ErrorKind::NotFound);
        let err = run(&sheet, &root, task.id, "nope", Some("t9".to_string()));
        assert_eq!(err.kind(), ErrorKind::NotFound);
        assert!(err.to_string().contains("no tool named nope"));
        assert!(sheet.get(task.id).unwrap().terminals.is_empty());
    }

    #[test]
    fn prepare_records_terminal_and_keeps_status() {
        let (_repo, data, root, task) = started();
        let sheet = sheet(data.path(), &root);
        sheet.set_status(task.id, Status::Review).unwrap();

        prepare(&sheet, &root, task.id, "git-diff", Some("t9".to_string())).unwrap();

        let task = sheet.get(task.id).unwrap();
        assert_eq!(task.terminals, ["t9"]);
        assert_eq!(task.status, Status::Review);
    }

    #[test]
    fn prepare_records_nothing_when_the_tool_cannot_run() {
        let (_repo, data, root, task) = started();
        let sheet = sheet(data.path(), &root);
        fs::remove_dir_all(task.worktree.as_ref().unwrap()).unwrap();

        let err = prepare(&sheet, &root, task.id, "git-diff", Some("t9".to_string()));

        assert!(err.is_err());
        assert!(sheet.get(task.id).unwrap().terminals.is_empty());
    }

    #[test]
    fn every_tool_runs_in_the_worktree() {
        let (_repo, _data, root, task) = started();
        let worktree = task.worktree.clone().unwrap();

        for tool in TOOLS {
            let (dir, _) = command(&task, &root, tool).unwrap();
            assert_eq!(dir, worktree, "{} runs elsewhere", tool.name);
        }
    }

    #[test]
    fn git_diff_compares_merge_base_with_worktree() {
        let (_repo, _data, root, task) = started();
        let worktree = task.worktree.clone().unwrap();
        let commit = |dir: &Path, file: &str| {
            fs::write(dir.join(file), file).unwrap();
            git(dir, &["add", file]).unwrap();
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
                    file,
                ],
            )
            .unwrap();
        };
        commit(&worktree, "committed.txt");
        fs::write(worktree.join("uncommitted.txt"), "x").unwrap();
        git(&worktree, &["add", "-N", "uncommitted.txt"]).unwrap();
        commit(&root, "on-parent.txt");

        let (dir, argv) = command(&task, &root, find(TOOLS, "git-diff").unwrap()).unwrap();
        assert_eq!(argv, ["git", "diff", "--merge-base", "base"]);
        let mut args: Vec<&str> = argv[1..].iter().map(String::as_str).collect();
        args.insert(2, "--name-only");
        let names = git(&dir, &args).unwrap();

        assert_eq!(names, "committed.txt\nuncommitted.txt");

        // The difftool opens the same diff.
        let (_, argv) = command(&task, &root, find(TOOLS, "git-difftool").unwrap()).unwrap();
        assert_eq!(argv[argv.len() - 2..], ["--merge-base", "base"]);
    }
}
