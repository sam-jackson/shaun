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

    /// Add a task, checking that its parent exists. `terminal` is the herdr
    /// terminal adding it, if any, which is recorded on it.
    pub fn add(&self, new: NewTask, terminal: Option<String>) -> io::Result<Task> {
        if let Some(parent) = new.parent
            && self.repo.get(parent)?.is_none()
        {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                format!("parent task {parent} does not exist"),
            ));
        }
        let mut task = self.repo.add(new)?;
        if let Some(terminal) = terminal {
            record_terminal(&mut task, terminal);
            self.repo.save(&task)?;
        }
        Ok(task)
    }

    /// Every task, ordered by id.
    pub fn list(&self) -> io::Result<Vec<Task>> {
        self.repo.list()
    }

    /// Every task as a JSON array, ordered by id, for other programs to read.
    pub fn list_json(&self) -> io::Result<String> {
        serde_json::to_string_pretty(&self.list()?).map_err(io::Error::other)
    }

    /// The task with this id, or a `NotFound` error.
    pub fn get(&self, id: u64) -> io::Result<Task> {
        self.repo
            .get(id)?
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, format!("no task {id}")))
    }

    /// The task with this id as a JSON object, for other programs to read:
    /// the same shape as one element of `list_json`.
    pub fn get_json(&self, id: u64) -> io::Result<String> {
        serde_json::to_string_pretty(&self.get(id)?).map_err(io::Error::other)
    }

    /// Replace a task's title.
    pub fn set_title(&self, id: u64, title: String) -> io::Result<Task> {
        let mut task = self.get(id)?;
        task.title = title;
        self.repo.save(&task)?;
        Ok(task)
    }

    /// Replace a task's body, its full specification.
    pub fn set_body(&self, id: u64, body: String) -> io::Result<Task> {
        let mut task = self.get(id)?;
        task.body = body;
        self.repo.save(&task)?;
        Ok(task)
    }

    /// Record a progress note on a task.
    pub fn add_note(&self, id: u64, note: String) -> io::Result<Task> {
        let mut task = self.get(id)?;
        task.notes.push(note);
        self.repo.save(&task)?;
        Ok(task)
    }

    /// Set a task's status.
    pub fn set_status(&self, id: u64, status: Status) -> io::Result<Task> {
        let mut task = self.get(id)?;
        task.status = status;
        self.repo.save(&task)?;
        Ok(task)
    }

    /// Mark a task as started in `worktree`: record the worktree and set
    /// the status to in progress. `terminal` is the herdr terminal the agent
    /// will run in, if any, which is recorded on it. Fails if the task is
    /// done.
    pub fn start(&self, id: u64, worktree: PathBuf, terminal: Option<String>) -> io::Result<Task> {
        let mut task = self.get(id)?;
        check_startable(&task)?;
        task.worktree = Some(worktree);
        task.status = Status::InProgress;
        if let Some(terminal) = terminal {
            record_terminal(&mut task, terminal);
        }
        self.repo.save(&task)?;
        Ok(task)
    }
}

/// Record that `terminal` was dispatched to `task`, unless it already was:
/// each terminal is recorded once.
fn record_terminal(task: &mut Task, terminal: String) {
    if !task.terminals.contains(&terminal) {
        task.terminals.push(terminal);
    }
}

/// Fail if a task can't be started, because it is done.
///
/// Any other status can be started: a task in progress, blocked or in
/// review is resumed in its existing worktree.
pub fn check_startable(task: &Task) -> io::Result<()> {
    if task.status == Status::Done {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!("task {} is done", task.id),
        ));
    }
    Ok(())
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
                terminals: Vec::new(),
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
        sheet.add(new_task("first", None), None).unwrap();
        sheet.add(new_task("second", None), None).unwrap();

        let titles: Vec<String> = sheet.list().unwrap().into_iter().map(|t| t.title).collect();
        assert_eq!(titles, ["first", "second"]);
    }

    #[test]
    fn add_sub_task_of_existing_task() {
        let sheet = JobSheet::new(MemRepo::default());
        let parent = sheet.add(new_task("parent", None), None).unwrap();

        let child = sheet.add(new_task("child", Some(parent.id)), None).unwrap();
        assert_eq!(child.parent, Some(parent.id));
    }

    #[test]
    fn add_rejects_missing_parent() {
        let sheet = JobSheet::new(MemRepo::default());

        let err = sheet.add(new_task("orphan", Some(7)), None).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert!(sheet.list().unwrap().is_empty());
    }

    #[test]
    fn add_note_appends_and_saves() {
        let sheet = JobSheet::new(MemRepo::default());
        let task = sheet.add(new_task("first", None), None).unwrap();

        sheet.add_note(task.id, "one".to_string()).unwrap();
        let updated = sheet.add_note(task.id, "two".to_string()).unwrap();

        assert_eq!(updated.notes, ["one", "two"]);
        assert_eq!(sheet.list().unwrap()[0].notes, ["one", "two"]);
    }

    #[test]
    fn set_status_saves() {
        let sheet = JobSheet::new(MemRepo::default());
        let task = sheet.add(new_task("first", None), None).unwrap();

        sheet.set_status(task.id, Status::Blocked).unwrap();
        assert_eq!(sheet.get(task.id).unwrap().status, Status::Blocked);
    }

    #[test]
    fn set_status_of_missing_task_fails() {
        let sheet = JobSheet::new(MemRepo::default());

        let err = sheet.set_status(1, Status::Done).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn start_records_worktree_and_status() {
        let sheet = JobSheet::new(MemRepo::default());
        let task = sheet.add(new_task("first", None), None).unwrap();

        sheet.start(task.id, PathBuf::from("/wt"), None).unwrap();
        let task = sheet.get(task.id).unwrap();
        assert_eq!(task.status, Status::InProgress);
        assert_eq!(task.worktree, Some(PathBuf::from("/wt")));
    }

    #[test]
    fn start_resumes_blocked_task() {
        let sheet = JobSheet::new(MemRepo::default());
        let task = sheet.add(new_task("first", None), None).unwrap();
        sheet.set_status(task.id, Status::Blocked).unwrap();

        let task = sheet.start(task.id, PathBuf::from("/wt"), None).unwrap();
        assert_eq!(task.status, Status::InProgress);
    }

    #[test]
    fn start_resumes_task_in_review() {
        let sheet = JobSheet::new(MemRepo::default());
        let task = sheet.add(new_task("first", None), None).unwrap();
        sheet.set_status(task.id, Status::Review).unwrap();

        let task = sheet.start(task.id, PathBuf::from("/wt"), None).unwrap();
        assert_eq!(task.status, Status::InProgress);
        assert_eq!(task.worktree, Some(PathBuf::from("/wt")));
    }

    #[test]
    fn start_rejects_done_task() {
        let sheet = JobSheet::new(MemRepo::default());
        let task = sheet.add(new_task("first", None), None).unwrap();
        sheet.set_status(task.id, Status::Done).unwrap();

        let err = sheet
            .start(task.id, PathBuf::from("/wt"), None)
            .unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert_eq!(sheet.get(task.id).unwrap().worktree, None);
    }

    #[test]
    fn list_json_is_array_of_tasks_in_id_order() {
        let sheet = JobSheet::new(MemRepo::default());
        let parent = sheet.add(new_task("parent", None), None).unwrap();
        let child = sheet.add(new_task("child", Some(parent.id)), None).unwrap();
        sheet.set_status(child.id, Status::InProgress).unwrap();
        sheet.add_note(child.id, "started".to_string()).unwrap();

        let json: serde_json::Value = serde_json::from_str(&sheet.list_json().unwrap()).unwrap();
        let tasks = json.as_array().unwrap();
        assert_eq!(tasks.len(), 2);

        assert_eq!(tasks[0]["id"], 1);
        assert_eq!(tasks[0]["title"], "parent");
        assert_eq!(tasks[0]["status"], "todo");
        assert!(tasks[0].get("parent").is_none());

        assert_eq!(tasks[1]["id"], 2);
        assert_eq!(tasks[1]["status"], "in_progress");
        assert_eq!(tasks[1]["parent"], 1);
        assert_eq!(tasks[1]["notes"][0], "started");
    }

    #[test]
    fn get_json_parses_back_to_the_task() {
        let sheet = JobSheet::new(MemRepo::default());
        let parent = sheet.add(new_task("parent", None), None).unwrap();
        let child = sheet
            .add(new_task("child", Some(parent.id)), id("t2q"))
            .unwrap();
        sheet
            .set_body(child.id, "line one\nline two".to_string())
            .unwrap();
        sheet.add_note(child.id, "first".to_string()).unwrap();
        sheet.add_note(child.id, "second".to_string()).unwrap();
        sheet
            .start(child.id, PathBuf::from("/repo/.worktree/t-2"), None)
            .unwrap();

        let task: Task = serde_json::from_str(&sheet.get_json(child.id).unwrap()).unwrap();
        let stored = sheet.get(child.id).unwrap();
        assert_eq!(task.id, stored.id);
        assert_eq!(task.title, stored.title);
        assert_eq!(task.body, "line one\nline two");
        assert_eq!(task.status, Status::InProgress);
        assert_eq!(task.parent, Some(parent.id));
        assert_eq!(task.notes, ["first", "second"]);
        assert_eq!(task.worktree, stored.worktree);
        assert_eq!(task.terminals, ["t2q"]);
    }

    #[test]
    fn get_json_is_the_task_element_of_list_json() {
        let sheet = JobSheet::new(MemRepo::default());
        sheet.add(new_task("first", None), None).unwrap();
        let second = sheet.add(new_task("second", None), None).unwrap();
        sheet.add_note(second.id, "a note".to_string()).unwrap();

        let one: serde_json::Value =
            serde_json::from_str(&sheet.get_json(second.id).unwrap()).unwrap();
        let all: serde_json::Value = serde_json::from_str(&sheet.list_json().unwrap()).unwrap();
        assert_eq!(one, all[1]);
    }

    #[test]
    fn get_json_of_missing_task_fails() {
        let sheet = JobSheet::new(MemRepo::default());

        let err = sheet.get_json(9).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NotFound);
        assert_eq!(err.to_string(), "no task 9");
    }

    #[test]
    fn list_json_of_empty_sheet_is_empty_array() {
        let sheet = JobSheet::new(MemRepo::default());

        assert_eq!(sheet.list_json().unwrap(), "[]");
    }

    fn id(terminal: &str) -> Option<String> {
        Some(terminal.to_string())
    }

    #[test]
    fn add_from_terminal_records_it() {
        let sheet = JobSheet::new(MemRepo::default());
        let parent = sheet.add(new_task("parent", None), None).unwrap();

        let child = sheet
            .add(new_task("child", Some(parent.id)), id("t2p"))
            .unwrap();

        assert_eq!(child.terminals, ["t2p"]);
        assert_eq!(sheet.get(child.id).unwrap().terminals, ["t2p"]);
    }

    #[test]
    fn add_outside_herdr_records_no_terminal() {
        let sheet = JobSheet::new(MemRepo::default());

        let task = sheet.add(new_task("first", None), None).unwrap();
        assert!(sheet.get(task.id).unwrap().terminals.is_empty());
    }

    #[test]
    fn start_from_terminal_appends_it() {
        let sheet = JobSheet::new(MemRepo::default());
        let task = sheet.add(new_task("first", None), id("t2p")).unwrap();

        sheet
            .start(task.id, PathBuf::from("/wt"), id("t2q"))
            .unwrap();
        sheet
            .start(task.id, PathBuf::from("/wt"), id("t3a"))
            .unwrap();

        assert_eq!(sheet.get(task.id).unwrap().terminals, ["t2p", "t2q", "t3a"]);
    }

    #[test]
    fn same_terminal_is_recorded_once() {
        let sheet = JobSheet::new(MemRepo::default());
        let task = sheet.add(new_task("first", None), id("t2q")).unwrap();

        sheet
            .start(task.id, PathBuf::from("/wt"), id("t2q"))
            .unwrap();
        sheet.set_status(task.id, Status::Blocked).unwrap();
        sheet
            .start(task.id, PathBuf::from("/wt"), id("t2q"))
            .unwrap();

        assert_eq!(sheet.get(task.id).unwrap().terminals, ["t2q"]);
    }

    #[test]
    fn list_json_includes_terminals() {
        let sheet = JobSheet::new(MemRepo::default());
        sheet.add(new_task("first", None), id("t9")).unwrap();
        sheet.add(new_task("second", None), None).unwrap();

        let json: serde_json::Value = serde_json::from_str(&sheet.list_json().unwrap()).unwrap();
        assert_eq!(json[0]["terminals"], serde_json::json!(["t9"]));
        assert!(json[1].get("terminals").is_none());
    }

    #[test]
    fn add_note_to_missing_task_fails() {
        let sheet = JobSheet::new(MemRepo::default());

        let err = sheet.add_note(1, "note".to_string()).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn set_body_replaces_and_saves() {
        let sheet = JobSheet::new(MemRepo::default());
        let task = sheet.add(new_task("first", None), None).unwrap();
        sheet.set_body(task.id, "old spec".to_string()).unwrap();

        let updated = sheet.set_body(task.id, "new spec".to_string()).unwrap();

        assert_eq!(updated.body, "new spec");
        assert_eq!(sheet.get(task.id).unwrap().body, "new spec");
    }

    #[test]
    fn set_body_leaves_other_fields_alone() {
        let sheet = JobSheet::new(MemRepo::default());
        let parent = sheet.add(new_task("parent", None), None).unwrap();
        let task = sheet
            .add(new_task("child", Some(parent.id)), id("t2p"))
            .unwrap();
        sheet
            .start(task.id, PathBuf::from("/wt"), id("t2q"))
            .unwrap();
        sheet.set_status(task.id, Status::Blocked).unwrap();
        sheet.add_note(task.id, "a note".to_string()).unwrap();
        let before = sheet.get(task.id).unwrap();

        sheet.set_body(task.id, "new spec".to_string()).unwrap();

        let after = sheet.get(task.id).unwrap();
        assert_eq!(after.body, "new spec");
        assert_eq!(after.id, before.id);
        assert_eq!(after.title, before.title);
        assert_eq!(after.status, Status::Blocked);
        assert_eq!(after.notes, ["a note"]);
        assert_eq!(after.parent, Some(parent.id));
        assert_eq!(after.worktree, Some(PathBuf::from("/wt")));
        assert_eq!(after.terminals, ["t2p", "t2q"]);
    }

    #[test]
    fn set_body_of_missing_task_fails() {
        let sheet = JobSheet::new(MemRepo::default());

        let err = sheet.set_body(1, "spec".to_string()).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn set_title_replaces_and_saves() {
        let sheet = JobSheet::new(MemRepo::default());
        let task = sheet.add(new_task("first", None), None).unwrap();

        let updated = sheet.set_title(task.id, "renamed".to_string()).unwrap();

        assert_eq!(updated.title, "renamed");
        assert_eq!(sheet.get(task.id).unwrap().title, "renamed");
    }

    #[test]
    fn set_title_leaves_other_fields_alone() {
        let sheet = JobSheet::new(MemRepo::default());
        let parent = sheet.add(new_task("parent", None), None).unwrap();
        let task = sheet
            .add(new_task("child", Some(parent.id)), id("t2p"))
            .unwrap();
        sheet
            .start(task.id, PathBuf::from("/wt"), id("t2q"))
            .unwrap();
        sheet.set_body(task.id, "the spec".to_string()).unwrap();
        sheet.set_status(task.id, Status::Blocked).unwrap();
        sheet.add_note(task.id, "a note".to_string()).unwrap();
        let before = sheet.get(task.id).unwrap();

        sheet.set_title(task.id, "renamed".to_string()).unwrap();

        let after = sheet.get(task.id).unwrap();
        assert_eq!(after.title, "renamed");
        assert_eq!(after.id, before.id);
        assert_eq!(after.body, "the spec");
        assert_eq!(after.status, Status::Blocked);
        assert_eq!(after.notes, ["a note"]);
        assert_eq!(after.parent, Some(parent.id));
        assert_eq!(after.worktree, Some(PathBuf::from("/wt")));
        assert_eq!(after.terminals, ["t2p", "t2q"]);
    }

    #[test]
    fn set_title_of_missing_task_fails() {
        let sheet = JobSheet::new(MemRepo::default());

        let err = sheet.set_title(1, "title".to_string()).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NotFound);
    }
}
