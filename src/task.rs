use std::fmt;
use std::path::PathBuf;

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

/// A task on the job sheet.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: u64,

    /// Short summary of the task
    pub title: String,

    /// The full specification of the task
    pub body: String,

    #[serde(default)]
    pub status: Status,

    /// The task this is a sub-task of, if any
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u64>,

    /// Progress notes, oldest first
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,

    /// The git worktree the task is worked in, once it has been started
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<PathBuf>,

    /// The herdr terminals dispatched to the task, oldest first, by the ID
    /// herdr set in `$HC_TERMINAL_ID`, e.g. `t2q`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terminals: Vec<String>,
}

/// Where a task is in its life.
///
/// `ValueEnum` lets clap parse it from the command line, as in
/// `--status in_progress`, using the same names as the JSON files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
#[value(rename_all = "snake_case")]
pub enum Status {
    /// Not started yet
    #[default]
    Todo,

    /// An agent is working on it
    InProgress,

    /// Waiting on a decision or another task
    Blocked,

    /// Finished
    Done,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let name = match self {
            Status::Todo => "todo",
            Status::InProgress => "in_progress",
            Status::Blocked => "blocked",
            Status::Done => "done",
        };
        // `pad` rather than `write_str`, so widths like `{:<11}` apply
        f.pad(name)
    }
}

/// A task that has not been stored yet, so has no id.
#[derive(Debug, Clone)]
pub struct NewTask {
    /// Short summary of the task
    pub title: String,

    /// The full specification of the task
    pub body: String,

    /// The task this is a sub-task of, if any
    pub parent: Option<u64>,
}
