use std::io;

use crate::repo::TaskRepo;
use crate::task::{NewTask, Task};

/// The tasks of one project, and the rules for changing them.
#[derive(Debug)]
pub struct JobSheet<R: TaskRepo> {
    repo: R,
}

impl<R: TaskRepo> JobSheet<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    /// Add a task, checking that its parent exists.
    pub fn add(&self, new: NewTask) -> io::Result<Task> {
        todo!()
    }

    /// Every task, ordered by id.
    pub fn list(&self) -> io::Result<Vec<Task>> {
        todo!()
    }

    /// Record a progress note on a task.
    pub fn add_note(&self, id: u64, note: String) -> io::Result<Task> {
        todo!()
    }
}
