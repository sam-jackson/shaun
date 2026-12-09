//! A task repository kept as JSON files on the local filesystem.

mod paths;

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::data_dir;
use crate::repo::TaskRepo;
use crate::task::{NewTask, Task};

/// Tasks stored one per file, as `<id>.json`, in a project's `tasks` folder.
///
/// Nothing is written to disk until the first task is added.
#[derive(Debug)]
pub struct FsRepo {
    /// The project's folder in shaun's data folder
    dir: PathBuf,

    /// The project's own folder, recorded in `project.json`
    root: PathBuf,
}

/// The contents of `project.json`, saying which project a folder is for.
#[derive(Serialize)]
struct ProjectInfo<'a> {
    path: &'a Path,
}

impl FsRepo {
    /// The repository for the project that `cwd` belongs to.
    pub fn open(cwd: &Path) -> io::Result<Self> {
        let root = paths::project_root(cwd)?;
        let dir = paths::project_dir(&data_dir::data_dir()?, &paths::project_key(&root));
        Ok(Self::new(dir, root))
    }

    /// The repository kept in `dir`, for the project at `root`.
    pub fn new(dir: PathBuf, root: PathBuf) -> Self {
        Self { dir, root }
    }

    /// The project's own folder: the root of its git repository.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The project's folder in shaun's data folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn tasks_dir(&self) -> PathBuf {
        self.dir.join("tasks")
    }

    fn task_path(&self, id: u64) -> PathBuf {
        self.tasks_dir().join(format!("{id}.json"))
    }

    /// Create the project's folders and `project.json`, if not done already.
    fn create_dirs(&self) -> io::Result<()> {
        fs::create_dir_all(self.tasks_dir())?;
        let info_path = self.dir.join("project.json");
        if !info_path.exists() {
            write_json(&info_path, &ProjectInfo { path: &self.root })?;
        }
        Ok(())
    }
}

impl TaskRepo for FsRepo {
    fn list(&self) -> io::Result<Vec<Task>> {
        let entries = match fs::read_dir(self.tasks_dir()) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };

        let mut tasks = Vec::new();
        for entry in entries {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                tasks.push(read_task(&path)?);
            }
        }
        tasks.sort_by_key(|task| task.id);
        Ok(tasks)
    }

    fn get(&self, id: u64) -> io::Result<Option<Task>> {
        match read_task(&self.task_path(id)) {
            Ok(task) => Ok(Some(task)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn add(&self, new: NewTask) -> io::Result<Task> {
        self.create_dirs()?;
        let id = self.list()?.last().map_or(1, |task| task.id + 1);
        let task = Task {
            id,
            title: new.title,
            body: new.body,
            status: Default::default(),
            notes: Vec::new(),
            worktree: None,
            terminals: Vec::new(),
        };
        self.save(&task)?;
        Ok(task)
    }

    fn save(&self, task: &Task) -> io::Result<()> {
        write_json(&self.task_path(task.id), task)
    }
}

fn read_task(path: &Path) -> io::Result<Task> {
    let bytes = fs::read(path)?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// Write `value` to `path` as pretty-printed JSON with a trailing newline.
fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::Status;

    fn new_task(title: &str) -> NewTask {
        NewTask {
            title: title.to_string(),
            body: format!("{title} body"),
        }
    }

    fn repo_in(tmp: &tempfile::TempDir) -> FsRepo {
        FsRepo::new(tmp.path().join("project"), PathBuf::from("/some/project"))
    }

    #[test]
    fn empty_repo_lists_nothing_and_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_in(&tmp);

        assert!(repo.list().unwrap().is_empty());
        assert!(repo.get(1).unwrap().is_none());
        assert!(!tmp.path().join("project").exists());
    }

    #[test]
    fn add_numbers_tasks_from_one() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_in(&tmp);

        let first = repo.add(new_task("first")).unwrap();
        let second = repo.add(new_task("second")).unwrap();

        assert_eq!(first.id, 1);
        assert_eq!(second.id, 2);
        assert_eq!(first.status, Status::Todo);
        assert!(tmp.path().join("project/tasks/1.json").is_file());
        assert!(tmp.path().join("project/tasks/2.json").is_file());
    }

    #[test]
    fn add_writes_project_json() {
        let tmp = tempfile::tempdir().unwrap();
        repo_in(&tmp).add(new_task("first")).unwrap();

        let info = fs::read_to_string(tmp.path().join("project/project.json")).unwrap();
        let info: serde_json::Value = serde_json::from_str(&info).unwrap();
        assert_eq!(info["path"], "/some/project");
    }

    #[test]
    fn list_sorts_by_number_not_text() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_in(&tmp);
        for i in 1..=11 {
            repo.add(new_task(&format!("task {i}"))).unwrap();
        }

        let ids: Vec<u64> = repo.list().unwrap().iter().map(|t| t.id).collect();
        assert_eq!(ids, (1..=11).collect::<Vec<_>>());
        assert_eq!(repo.add(new_task("next")).unwrap().id, 12);
    }

    #[test]
    fn save_then_get_round_trips() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_in(&tmp);
        let mut task = repo.add(new_task("first")).unwrap();

        task.status = Status::InProgress;
        task.notes.push("started".to_string());
        repo.save(&task).unwrap();

        let loaded = repo.get(task.id).unwrap().unwrap();
        assert_eq!(loaded.status, Status::InProgress);
        assert_eq!(loaded.notes, vec!["started".to_string()]);
    }

    #[test]
    fn task_file_without_terminals_loads_and_saves_without_them() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo_in(&tmp);
        let task = repo.add(new_task("first")).unwrap();
        let path = tmp.path().join("project/tasks/1.json");
        // A task file from before terminals were recorded.
        fs::write(
            &path,
            r#"{"id":1,"title":"first","body":"b","status":"todo"}"#,
        )
        .unwrap();

        let loaded = repo.get(task.id).unwrap().unwrap();
        assert!(loaded.terminals.is_empty());

        repo.save(&loaded).unwrap();
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(saved.get("terminals").is_none());
    }
}
