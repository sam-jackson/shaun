mod brief;
mod data_dir;
mod jobsheet;
mod repo;
mod task;
mod templates;

use std::env;
use std::io;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::jobsheet::JobSheet;
use crate::repo::fs::FsRepo;
use crate::task::NewTask;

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

        /// Make this a sub-task of an existing task
        #[arg(long)]
        parent: Option<u64>,
    },

    /// List the tasks on the job sheet
    List,

    /// Brief shaun on a new task for analysis and breakdown by an agent
    Brief {
        /// What the task is and what it should achieve
        description: String,
    },

    /// Update a task as work progresses
    Update {
        /// The task to update
        id: u64,

        /// A progress note to record on the task
        #[arg(long)]
        note: Option<String>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli.command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("shaun: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: Command) -> io::Result<()> {
    let sheet = JobSheet::new(FsRepo::open(&env::current_dir()?)?);

    match command {
        Command::Add {
            title,
            body,
            parent,
        } => {
            let task = sheet.add(NewTask {
                title,
                body,
                parent,
            })?;
            println!("Added task {}", task.id);
        }
        Command::List => {
            for task in sheet.list()? {
                print!("{:>4}  {:<11}  {}", task.id, task.status, task.title);
                if let Some(parent) = task.parent {
                    print!("  (sub-task of {parent})");
                }
                println!();
            }
        }
        Command::Brief { description } => {
            let template = templates::load(&data_dir::data_dir()?, templates::BRIEF)?;
            let model = brief::model_from_env();
            let brief = brief::render(&template, &description, &brief::image_name_from_env())?;
            brief::start_agent(&brief, model.as_deref())?;
        }
        Command::Update { id, note } => {
            let Some(note) = note else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "nothing to update: pass --note",
                ));
            };
            sheet.add_note(id, note)?;
            println!("Updated task {id}");
        }
    }
    Ok(())
}
