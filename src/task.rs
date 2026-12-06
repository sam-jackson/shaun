use std::fmt;
use std::path::PathBuf;

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

/// A task on the job sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: u64,

    /// Short summary of the task
    pub title: String,

    /// The full specification of the task
    pub body: String,

    #[serde(default)]
    pub status: Status,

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

    /// Finished by the agent, waiting for the client to accept it
    Review,

    /// Accepted by the client. Final.
    Done,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let name = match self {
            Status::Todo => "todo",
            Status::InProgress => "in_progress",
            Status::Blocked => "blocked",
            Status::Review => "review",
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
}

#[cfg(test)]
mod tests {
    use clap::ValueEnum;

    use super::*;

    #[test]
    fn review_serialises_as_review() {
        let json = serde_json::to_string(&Status::Review).unwrap();
        assert_eq!(json, "\"review\"");
    }

    #[test]
    fn review_parses_from_json() {
        let status: Status = serde_json::from_str("\"review\"").unwrap();
        assert_eq!(status, Status::Review);
    }

    #[test]
    fn review_parses_from_command_line() {
        let status = Status::from_str("review", true).unwrap();
        assert_eq!(status, Status::Review);
    }

    #[test]
    fn review_displays_as_review() {
        assert_eq!(Status::Review.to_string(), "review");
        assert_eq!(format!("{:<8}|", Status::Review), "review  |");
    }

    #[test]
    fn existing_done_task_still_loads() {
        let json = r#"{"id": 3, "title": "Old", "body": "", "status": "done"}"#;
        let task: Task = serde_json::from_str(json).unwrap();
        assert_eq!(task.status, Status::Done);
    }

    #[test]
    fn task_with_old_parent_branch_key_still_loads_and_drops_it() {
        let json = r#"{"id": 5, "title": "Old", "body": "", "parent_branch": "main"}"#;
        let task: Task = serde_json::from_str(json).unwrap();
        assert_eq!(task.id, 5);

        let saved = serde_json::to_string(&task).unwrap();
        assert!(!saved.contains("parent_branch"));
    }

    #[test]
    fn task_with_old_parent_key_still_loads_and_drops_it() {
        let json = r#"{"id": 4, "title": "Child", "body": "", "parent": 1}"#;
        let task: Task = serde_json::from_str(json).unwrap();
        assert_eq!(task.id, 4);

        let saved = serde_json::to_string(&task).unwrap();
        assert!(!saved.contains("parent"));
    }
}
