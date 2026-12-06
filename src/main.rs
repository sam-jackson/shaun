mod agent;
mod brief;
mod data_dir;
mod git;
mod herdr;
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

    /// Set up shaun's herdr-app integration
    Herdr {
        #[command(subcommand)]
        command: HerdrCommand,
    },
}

#[derive(Subcommand)]
enum HerdrCommand {
    /// Install shaun's mods and layout into herdr-app's home folder
    /// ($HERDR_APP_HOME, else ~/.config/herdr-app)
    Install {
        /// Write over a shaun mod or layout already there, losing any edits
        #[arg(long)]
        force: bool,
    },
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
        Command::Herdr { command } => {
            run_herdr(command)?;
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
        Command::Herdr { .. } | Command::Tools { .. } => {
            unreachable!("handled before the project is opened")
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn run_herdr(command: HerdrCommand) -> io::Result<()> {
    match command {
        HerdrCommand::Install { force } => {
            let home = herdr::app_home()?;
            let done = herdr::install(&home, force)?;
            println!("herdr-app home: {}", home.display());
            for installed in &done {
                match installed {
                    herdr::Installed::Added(path) => println!("  added     {path}"),
                    herdr::Installed::Replaced(path) => println!("  replaced  {path}"),
                    herdr::Installed::Kept(path) => {
                        println!("  kept      {path} (already there; --force replaces it)")
                    }
                }
            }
            println!("Switch herdr-app to the shaun layout to see the Tasks panel.");
        }
    }
    Ok(())
}
