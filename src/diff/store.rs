//! Diff sessions kept as JSON files, one per session, in a project's
//! `diffs/<task id>` folder. Kept simple, like `FsRepo`: no locking.

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::BuildHasher;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::Session;

/// Length of a session id.
pub const ID_LEN: usize = 8;

const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

/// The sessions of a project, stored in its folder in shaun's data folder.
pub struct FsDiffStore {
    /// The project's folder in shaun's data folder, next to `tasks/`
    dir: PathBuf,
}

impl FsDiffStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn diffs_dir(&self) -> PathBuf {
        self.dir.join("diffs")
    }

    /// Where session `id` of task `task` is kept.
    pub fn session_path(&self, task: u64, id: &str) -> PathBuf {
        self.diffs_dir()
            .join(task.to_string())
            .join(format!("{id}.json"))
    }

    /// An id no session of the project has, from `generate`, which is
    /// asked again for each one taken.
    pub fn new_id_with(&self, mut generate: impl FnMut() -> String) -> io::Result<String> {
        loop {
            let id = generate();
            if self.find(&id)?.is_none() {
                return Ok(id);
            }
        }
    }

    /// An unused random id.
    pub fn new_id(&self) -> io::Result<String> {
        self.new_id_with(random_id)
    }

    /// Store a session, replacing any with its id.
    pub fn save(&self, session: &Session) -> io::Result<()> {
        let path = self.session_path(session.task, &session.id);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(session).map_err(io::Error::other)?;
        fs::write(path, json)
    }

    /// The session with `id`, whichever task it is of, or `None`.
    pub fn find(&self, id: &str) -> io::Result<Option<Session>> {
        // An id is a file name: don't let one name another folder.
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Ok(None);
        }
        for task_dir in read_dir(&self.diffs_dir())? {
            let path = task_dir.join(format!("{id}.json"));
            if path.is_file() {
                return read_session(&path).map(Some);
            }
        }
        Ok(None)
    }

    /// The sessions of a task, newest first.
    pub fn list(&self, task: u64) -> io::Result<Vec<Session>> {
        let mut sessions = Vec::new();
        for path in read_dir(&self.diffs_dir().join(task.to_string()))? {
            if path.extension().is_some_and(|ext| ext == "json") {
                sessions.push(read_session(&path)?);
            }
        }
        sessions.sort_by(|a, b| b.made_at.cmp(&a.made_at).then_with(|| a.id.cmp(&b.id)));
        Ok(sessions)
    }
}

/// The entries of `dir`, or none if it isn't there.
fn read_dir(dir: &Path) -> io::Result<Vec<PathBuf>> {
    match fs::read_dir(dir) {
        Ok(entries) => entries.map(|e| e.map(|e| e.path())).collect(),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

fn read_session(path: &Path) -> io::Result<Session> {
    let text = fs::read_to_string(path)?;
    serde_json::from_str(&text).map_err(|e| {
        io::Error::new(
            ErrorKind::InvalidData,
            format!("{} is not a diff session: {e}", path.display()),
        )
    })
}

/// A random id of lowercase letters and digits.
pub fn random_id() -> String {
    // std's RandomState is seeded randomly by the OS: no crate needed.
    let state = RandomState::new();
    (0..ID_LEN as u64)
        .map(|i| ALPHABET[(state.hash_one(i) % ALPHABET.len() as u64) as usize] as char)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(task: u64, id: &str, made_at: u64) -> Session {
        Session {
            id: id.to_string(),
            task,
            made_at,
            parent_branch: "main".to_string(),
            merge_base: "a".repeat(40),
            head: "b".repeat(40),
            worktree: PathBuf::from("/w"),
            diff: String::new(),
            comments: Vec::new(),
        }
    }

    #[test]
    fn ids_are_lowercase_alphanumeric() {
        for _ in 0..50 {
            let id = random_id();
            assert_eq!(id.len(), ID_LEN);
            assert!(
                id.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            );
        }
        assert_ne!(random_id(), random_id());
    }

    #[test]
    fn path_is_under_diffs_and_the_task() {
        let store = FsDiffStore::new(PathBuf::from("/data/projects/p-1"));
        assert_eq!(
            store.session_path(14, "abc123xy"),
            PathBuf::from("/data/projects/p-1/diffs/14/abc123xy.json")
        );
    }

    #[test]
    fn a_taken_id_is_regenerated() {
        let data = tempfile::tempdir().unwrap();
        let store = FsDiffStore::new(data.path().to_path_buf());
        // Taken by a session of another task: unique in the whole project.
        store.save(&session(2, "taken000", 1)).unwrap();
        let mut ids = vec!["fresh000", "taken000"];
        let id = store
            .new_id_with(|| ids.pop().unwrap().to_string())
            .unwrap();
        assert_eq!(id, "fresh000");
    }

    #[test]
    fn saved_sessions_are_found_by_id() {
        let data = tempfile::tempdir().unwrap();
        let store = FsDiffStore::new(data.path().to_path_buf());
        let saved = session(3, "abc12345", 5);
        store.save(&saved).unwrap();
        assert!(store.session_path(3, "abc12345").is_file());
        assert_eq!(store.find("abc12345").unwrap(), Some(saved));
        assert_eq!(store.find("nope0000").unwrap(), None);
        assert_eq!(store.find("../tasks").unwrap(), None);
    }

    #[test]
    fn lists_newest_first() {
        let data = tempfile::tempdir().unwrap();
        let store = FsDiffStore::new(data.path().to_path_buf());
        assert!(store.list(1).unwrap().is_empty());
        store.save(&session(1, "middle00", 20)).unwrap();
        store.save(&session(1, "oldest00", 10)).unwrap();
        store.save(&session(1, "newest00", 30)).unwrap();
        store.save(&session(2, "other000", 40)).unwrap();
        let ids: Vec<String> = store.list(1).unwrap().into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["newest00", "middle00", "oldest00"]);
    }
}
