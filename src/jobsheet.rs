use std::io::{self, ErrorKind};
use std::path::PathBuf;

use crate::repo::TaskRepo;
use crate::task::{NewTask, Status, Task};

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
        if let Some(parent) = new.parent
            && self.repo.get(parent)?.is_none()
        {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                format!("parent task {parent} does not exist"),
            ));
        }
        self.repo.add(new)
    }

    /// Every task, ordered by id.
    pub fn list(&self) -> io::Result<Vec<Task>> {
        self.repo.list()
    }

    /// Record a progress note on a task.
    pub fn add_note(&self, id: u64, note: String) -> io::Result<Task> {
        let mut task = self
            .repo
            .get(id)?
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, format!("no task {id}")))?;
        task.notes.push(note);
        self.repo.save(&task)?;
        Ok(task)
    }

    /// Set a task's status.
    pub fn set_status(&self, id: u64, status: Status) -> io::Result<Task> {
        let _ = (id, status);
        todo!()
    }

    /// Mark a task as started in `worktree`: record the worktree and set
    /// the status to in progress. Fails if the task is done.
    pub fn start(&self, id: u64, worktree: PathBuf) -> io::Result<Task> {
        let _ = (id, worktree);
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A repository that keeps tasks in memory.
    ///
    /// `TaskRepo` methods take `&self`, so the list sits in a `RefCell`,
    /// which allows changing it through a shared reference.
    #[derive(Debug, Default)]
    struct MemRepo {
        tasks: RefCell<Vec<Task>>,
    }

    impl TaskRepo for MemRepo {
        fn list(&self) -> io::Result<Vec<Task>> {
            Ok(self.tasks.borrow().clone())
        }

        fn get(&self, id: u64) -> io::Result<Option<Task>> {
            Ok(self.tasks.borrow().iter().find(|t| t.id == id).cloned())
        }

        fn add(&self, new: NewTask) -> io::Result<Task> {
            let mut tasks = self.tasks.borrow_mut();
            let task = Task {
                id: tasks.len() as u64 + 1,
                title: new.title,
                body: new.body,
                status: Default::default(),
                parent: new.parent,
                notes: Vec::new(),
                worktree: None,
            };
            tasks.push(task.clone());
            Ok(task)
        }

        fn save(&self, task: &Task) -> io::Result<()> {
            let mut tasks = self.tasks.borrow_mut();
            let slot = tasks.iter_mut().find(|t| t.id == task.id).unwrap();
            *slot = task.clone();
            Ok(())
        }
    }

    fn new_task(title: &str, parent: Option<u64>) -> NewTask {
        NewTask {
            title: title.to_string(),
            body: String::new(),
            parent,
        }
    }

    #[test]
    fn add_and_list() {
        let sheet = JobSheet::new(MemRepo::default());
        sheet.add(new_task("first", None)).unwrap();
        sheet.add(new_task("second", None)).unwrap();

        let titles: Vec<String> = sheet.list().unwrap().into_iter().map(|t| t.title).collect();
        assert_eq!(titles, ["first", "second"]);
    }

    #[test]
    fn add_sub_task_of_existing_task() {
        let sheet = JobSheet::new(MemRepo::default());
        let parent = sheet.add(new_task("parent", None)).unwrap();

        let child = sheet.add(new_task("child", Some(parent.id))).unwrap();
        assert_eq!(child.parent, Some(parent.id));
    }

    #[test]
    fn add_rejects_missing_parent() {
        let sheet = JobSheet::new(MemRepo::default());

        let err = sheet.add(new_task("orphan", Some(7))).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert!(sheet.list().unwrap().is_empty());
    }

    #[test]
    fn add_note_appends_and_saves() {
        let sheet = JobSheet::new(MemRepo::default());
        let task = sheet.add(new_task("first", None)).unwrap();

        sheet.add_note(task.id, "one".to_string()).unwrap();
        let updated = sheet.add_note(task.id, "two".to_string()).unwrap();

        assert_eq!(updated.notes, ["one", "two"]);
        assert_eq!(sheet.list().unwrap()[0].notes, ["one", "two"]);
    }

    #[test]
    fn add_note_to_missing_task_fails() {
        let sheet = JobSheet::new(MemRepo::default());

        let err = sheet.add_note(1, "note".to_string()).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NotFound);
    }
}
