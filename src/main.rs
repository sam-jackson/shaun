mod jobsheet;
mod repo;
mod task;

use clap::{Parser, Subcommand};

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

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Command::Add {
            title,
            body,
            parent,
        } => {
            println!("add: {title:?} (parent: {parent:?}) - not implemented yet\n{body}");
        }
        Command::List => {
            println!("list - not implemented yet");
        }
        Command::Brief { description } => {
            println!("brief: {description:?} - not implemented yet");
        }
        Command::Update { id, note } => {
            println!("update: task {id} (note: {note:?}) - not implemented yet");
        }
    }
}
