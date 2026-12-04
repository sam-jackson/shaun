//! Where tasks are stored.

pub mod fs;

use std::io;

use crate::task::{NewTask, Task};

/// Stores and loads the tasks of one project.
pub trait TaskRepo {
    /// Every task, ordered by id.
    fn list(&self) -> io::Result<Vec<Task>>;

    /// The task with this id, if there is one.
    fn get(&self, id: u64) -> io::Result<Option<Task>>;

    /// Store a new task under the next free id, and return it.
    fn add(&self, new: NewTask) -> io::Result<Task>;

    /// Replace the stored copy of an existing task.
    fn save(&self, task: &Task) -> io::Result<()>;
}
