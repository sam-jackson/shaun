//! A task repository kept as JSON files on the local filesystem.

pub mod paths;

use std::io;
use std::path::{Path, PathBuf};

use crate::repo::TaskRepo;
use crate::task::{NewTask, Task};

/// Tasks stored one per file, as `<id>.json`, in a project's `tasks` folder.
#[derive(Debug)]
pub struct FsRepo {
    /// The project's `tasks` folder
    dir: PathBuf,
}

impl FsRepo {
    /// The repository for the project that `cwd` belongs to.
    pub fn open(cwd: &Path) -> io::Result<Self> {
        todo!()
    }
}

impl TaskRepo for FsRepo {
    fn list(&self) -> io::Result<Vec<Task>> {
        todo!()
    }

    fn get(&self, id: u64) -> io::Result<Option<Task>> {
        todo!()
    }

    fn add(&self, new: NewTask) -> io::Result<Task> {
        todo!()
    }

    fn save(&self, task: &Task) -> io::Result<()> {
        todo!()
    }
}
