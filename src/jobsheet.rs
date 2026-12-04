use serde::{Deserialize, Serialize};

use crate::task::Task;

/// The list of all tasks, saved as JSON.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct JobSheet {
    pub tasks: Vec<Task>,
}
