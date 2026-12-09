mod agent;
mod brief;
mod claude;
mod data_dir;
mod diff;
mod git;
mod herdr;
mod install;
mod jobsheet;
mod land;
mod repo;
mod show;
mod start;
mod task;
mod templates;
#[cfg(test)]
mod testing;
mod tools;

use std::env;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::jobsheet::JobSheet;
use crate::repo::fs::FsRepo;
use crate::task::{NewTask, Status};

/// A foreman for AI agents: briefs them and keeps the job sheet.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Add a fully specified task to the job sheet
    Add {
        /// Short summary of the task
        title: String,

        /// The full specification of the task
        #[arg(long)]
        body: String,
    },

    /// List the tasks on the job sheet
    List {
        /// Print the tasks as a JSON array, for other programs to read
        #[arg(long)]
        json: bool,
    },

    /// Show a task in full: every field, the whole body and every note
    Show {
        /// The task to show
        id: u64,

        /// Print the task as a JSON object, for other programs to read
        #[arg(long)]
        json: bool,
    },

    /// Add a new task from a description, then brief an agent to write its
    /// specification
    Brief {
        /// What the task is and what it should achieve (stored as the task's
        /// body until the agent replaces it)
        description: String,
    },

    /// Start an agent on a task, in its own git worktree
    Start {
        /// The task to start
        id: u64,

        /// Where to put the worktree [default: .worktree/t-<id>-<title>]
        #[arg(long)]
        worktree: Option<PathBuf>,

        /// Only get the worktree ready and mark the task in progress, then
        /// print the worktree's path instead of running the agent
        #[arg(long)]
        prepare: bool,
    },

    /// Land a finished task: an agent rebases its branch onto its parent
    /// branch (the one checked out in the main worktree) and squashes it into
    /// one commit there, then marks the task done
    Land {
        /// The task to land
        id: u64,
    },

    /// List the tools `shaun tool` can run on a task's work
    Tools {
        /// Print the tools as a JSON array, for other programs to read
        #[arg(long)]
        json: bool,
    },

    /// Run a tool on a task's work, in the task's worktree (see `shaun tools`)
    Tool {
        /// The task whose work to use
        id: u64,

        /// The tool to run
        name: String,
    },

    /// Diff sessions: saved snapshots of a task's changes, for the herdr diff
    /// viewer
    Diff {
        #[command(subcommand)]
        action: DiffAction,
    },

    /// Update a task as work progresses
    Update {
        /// The task to update
        id: u64,

        /// Replace the task's title
        #[arg(long)]
        title: Option<String>,

        /// Replace the task's full specification
        #[arg(long)]
        body: Option<String>,

        /// A progress note to record on the task
        #[arg(long)]
        note: Option<String>,

        /// The task's new status
        #[arg(long)]
        status: Option<Status>,
    },

    /// Install shaun's integrations, replacing any already there: all of
    /// them, or the one named
    Install {
        #[command(subcommand)]
        target: Option<InstallTarget>,
    },
}

#[derive(Subcommand)]
enum DiffAction {
    /// Snapshot a task's changes against its merge base with the main
    /// checkout's branch, and print its id (the worktree's HEAD commit; an existing session is returned as is)
    New {
        /// The task whose changes to snapshot
        id: u64,

        /// Print the session as JSON, for other programs to read
        #[arg(long)]
        json: bool,
    },

    /// List a task's diff sessions, newest first
    List {
        /// The task whose sessions to list
        id: u64,

        /// Print the sessions as a JSON array, for other programs to read
        #[arg(long)]
        json: bool,
    },

    /// Show a session: its stored diff text, or with --json the files and
    /// hunks the herdr diff viewer reads
    Show {
        /// The session's id: the commit's full SHA, or any unique prefix of at least 4 characters
        session: String,

        /// Print the session as a JSON object, for other programs to read
        #[arg(long)]
        json: bool,
    },

    /// A session's line comments: list, add, reply to or delete them
    Comment {
        #[command(subcommand)]
        action: CommentAction,
    },

    /// Have Claude reply, read-only and unattended, to the comment
    /// conversations on a session that the user has the last word in
    Review {
        /// The session's id: the commit's full SHA, or any unique prefix of at least 4 characters
        session: String,
    },
}

#[derive(Subcommand)]
enum CommentAction {
    /// List a session's comment conversations: each with its file, side and
    /// lines, the comment id to reply to, the lines with a few around them,
    /// and its comments oldest first
    List {
        /// The session's id: the commit's full SHA, or any unique prefix of at least 4 characters
        session: String,

        /// Only the conversations the user has the last word in, which wait
        /// for a reply
        #[arg(long)]
        unanswered: bool,

        /// Print the comments as a JSON array, for other programs to read
        #[arg(long)]
        json: bool,
    },

    /// Comment on a run of lines on one side of a file in a session, as
    /// the user, and print the comment's id
    Add {
        /// The session's id: the commit's full SHA, or any unique prefix of at least 4 characters
        session: String,

        /// The file's path (its new path; for a deleted file its old path)
        #[arg(long)]
        file: String,

        /// Which side of the diff the lines are on
        #[arg(long, value_enum)]
        side: diff::Side,

        /// The first line, a line number on that side
        #[arg(long)]
        start: u32,

        /// The last line, inclusive
        #[arg(long)]
        end: u32,

        /// The comment
        #[arg(long)]
        text: String,

        /// Print the comment as JSON, for other programs to read
        #[arg(long)]
        json: bool,
    },

    /// Reply to a comment: a comment on the same lines, in its conversation
    Reply {
        /// The session's id: the commit's full SHA, or any unique prefix of at least 4 characters
        session: String,

        /// The comment to reply to
        comment: String,

        /// The reply
        #[arg(long)]
        text: String,

        /// Who is replying
        #[arg(long, value_enum, default_value = "agent")]
        author: diff::Author,

        /// Print the reply as JSON, for other programs to read
        #[arg(long)]
        json: bool,
    },

    /// Delete a comment, and its replies, from a session
    Delete {
        /// The session's id: the commit's full SHA, or any unique prefix of at least 4 characters
        session: String,

        /// The comment's id
        comment: String,
    },
}

#[derive(Subcommand)]
enum InstallTarget {
    /// Install shaun's mods and layout into herdr-app's home folder
    /// ($HERDR_APP_HOME, else ~/.config/herdr-app)
    Herdr,

    /// Install the shaun skill into Claude's skills folder
    /// ($CLAUDE_CONFIG_DIR/skills/shaun, else ~/.claude/skills/shaun)
    Claude,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli.command) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("shaun: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: Command) -> io::Result<ExitCode> {
    // Commands that work outside a project.
    let command = match command {
        Command::Install { target } => {
            run_install(target)?;
            return Ok(ExitCode::SUCCESS);
        }
        Command::Tools { json: true } => {
            println!("{}", tools::list_json(tools::TOOLS)?);
            return Ok(ExitCode::SUCCESS);
        }
        Command::Tools { json: false } => {
            for tool in tools::TOOLS {
                println!("{:<12}  {}", tool.name, tool.description);
            }
            return Ok(ExitCode::SUCCESS);
        }
        command => command,
    };

    let repo = FsRepo::open(&env::current_dir()?)?;
    let root = repo.root().to_path_buf();
    let store = diff::FsDiffStore::new(repo.dir().to_path_buf());
    let sheet = JobSheet::new(repo);

    match command {
        Command::Add { title, body } => {
            let task = sheet.add(NewTask { title, body }, herdr::terminal_from_env())?;
            println!("Added task {}", task.id);
        }
        Command::List { json: true } => println!("{}", sheet.list_json()?),
        Command::List { json: false } => {
            for task in sheet.list()? {
                println!("{:>4}  {:<11}  {}", task.id, task.status, task.title);
            }
        }
        Command::Show { id, json: true } => println!("{}", sheet.get_json(id)?),
        Command::Show { id, json: false } => print!("{}", show::render(&sheet.get(id)?)),
        Command::Brief { description } => {
            brief::run(&sheet, &description, herdr::terminal_from_env())?
        }
        Command::Start {
            id,
            worktree,
            prepare,
        } => {
            // A path the user typed is relative to where they ran shaun.
            let worktree = match worktree {
                Some(path) => Some(env::current_dir()?.join(path)),
                None => None,
            };
            if prepare {
                // No agent runs here, so no terminal is recorded: the
                // `shaun start` that runs the agent records its own.
                let (_, path) = start::prepare(&sheet, &root, id, worktree, None)?;
                println!("{}", path.display());
            } else {
                start::run(&sheet, &root, id, worktree, herdr::terminal_from_env())?;
            }
        }
        Command::Land { id } => land::run(&sheet, &root, id, herdr::terminal_from_env())?,
        Command::Tool { id, name } => {
            // Returns only if the tool couldn't be run: it replaces shaun.
            return Err(tools::run(
                &sheet,
                &root,
                id,
                &name,
                herdr::terminal_from_env(),
            ));
        }
        Command::Diff { action } => run_diff(&sheet, &store, &root, action)?,
        Command::Update {
            id,
            title,
            body,
            note,
            status,
        } => {
            if title.is_none() && body.is_none() && note.is_none() && status.is_none() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "nothing to update: pass --title, --body, --note or --status",
                ));
            }
            if let Some(title) = title {
                sheet.set_title(id, title)?;
            }
            if let Some(body) = body {
                sheet.set_body(id, body)?;
            }
            if let Some(note) = note {
                sheet.add_note(id, note)?;
            }
            if let Some(status) = status {
                sheet.set_status(id, status)?;
            }
            println!("Updated task {id}");
        }
        Command::Install { .. } | Command::Tools { .. } => {
            unreachable!("handled before the project is opened")
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn run_diff(
    sheet: &JobSheet<FsRepo>,
    store: &diff::FsDiffStore,
    root: &std::path::Path,
    action: DiffAction,
) -> io::Result<()> {
    match action {
        DiffAction::New { id, json } => {
            let (session, existing) = diff::create(sheet, store, root, id)?;
            if json {
                println!("{}", to_json(&diff::view(sheet, session)?)?);
            } else if existing {
                println!("{} (existing session)", diff::short(&session.id));
            } else {
                println!("{}", diff::short(&session.id));
            }
        }
        DiffAction::List { id, json } => {
            // Say so if there is no such task, rather than listing nothing.
            sheet.get(id)?;
            let sessions = store.list(id)?;
            if json {
                let views = sessions
                    .into_iter()
                    .map(|session| diff::view(sheet, session))
                    .collect::<io::Result<Vec<_>>>()?;
                println!("{}", to_json(&views)?);
            } else {
                for session in &sessions {
                    println!("{}", diff::list_line(session)?);
                }
            }
        }
        DiffAction::Show { session, json } => {
            let found = store.find(&session)?.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("no diff session {session}"),
                )
            })?;
            if json {
                println!("{}", to_json(&diff::view(sheet, found)?)?);
            } else {
                print!("{}", found.diff);
            }
        }
        DiffAction::Comment { action } => run_comment(store, action)?,
        DiffAction::Review { session } => {
            diff::review(sheet, store, &session, herdr::terminal_from_env())?;
        }
    }
    Ok(())
}

fn run_comment(store: &diff::FsDiffStore, action: CommentAction) -> io::Result<()> {
    match action {
        CommentAction::List {
            session,
            unanswered,
            json,
        } => {
            let found = store.find(&session)?.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("no diff session {session}"),
                )
            })?;
            let threads: Vec<_> = diff::threads(&found.comments)
                .into_iter()
                .filter(|thread| !unanswered || diff::is_unanswered(thread))
                .collect();
            if json {
                let comments: Vec<_> = threads.iter().flatten().collect();
                println!("{}", to_json(&comments)?);
            } else {
                print!(
                    "{}",
                    diff::render_threads(&diff::parse(&found.diff)?, &threads)
                );
            }
        }
        CommentAction::Add {
            session,
            file,
            side,
            start,
            end,
            text,
            json,
        } => {
            let comment = diff::add_comment(
                store,
                &session,
                diff::NewComment {
                    author: diff::Author::User,
                    file,
                    side,
                    start,
                    end,
                    text,
                },
            )?;
            if json {
                println!("{}", to_json(&comment)?);
            } else {
                println!("{}", comment.id);
            }
        }
        CommentAction::Reply {
            session,
            comment,
            text,
            author,
            json,
        } => {
            let reply = diff::reply_to_comment(store, &session, &comment, author, text)?;
            if json {
                println!("{}", to_json(&reply)?);
            } else {
                println!("{}", reply.id);
            }
        }
        CommentAction::Delete { session, comment } => {
            diff::remove_comment(store, &session, &comment)?;
        }
    }
    Ok(())
}

fn to_json<T: serde::Serialize>(value: &T) -> io::Result<String> {
    serde_json::to_string_pretty(value).map_err(io::Error::other)
}

/// Install one integration, or every one when `target` is `None`.
fn run_install(target: Option<InstallTarget>) -> io::Result<()> {
    match target {
        Some(target) => install_one(target),
        None => {
            install_one(InstallTarget::Herdr)?;
            install_one(InstallTarget::Claude)
        }
    }
}

fn install_one(target: InstallTarget) -> io::Result<()> {
    match target {
        InstallTarget::Herdr => {
            let home = herdr::app_home()?;
            let done = herdr::install(&home)?;
            install::print(&home, &done);
            println!("Switch herdr-app to the shaun layout to see the Tasks panel.");
        }
        InstallTarget::Claude => {
            let config = claude::config_dir()?;
            let done = claude::install(&config)?;
            install::print(&config, &[done]);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn skill_mentions_every_subcommand() {
        // So the skill can't fall behind the CLI silently.
        let cli = Cli::command();
        let mut missing = Vec::new();
        for command in cli.get_subcommands() {
            let mut names = vec![format!("shaun {}", command.get_name())];
            for sub in command.get_subcommands() {
                names.push(format!("shaun {} {}", command.get_name(), sub.get_name()));
            }
            for name in names {
                if !claude::SKILL.contains(&format!("`{name}")) {
                    missing.push(name);
                }
            }
        }
        assert!(missing.is_empty(), "SKILL.md doesn't mention {missing:?}");
    }
}
