//! Diff sessions kept as JSON files, one per session, in a project's
//! `diffs/<task id>` folder, named by the session's id: the full SHA of the
//! commit it shows. Kept simple, like `FsRepo`: no locking.

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::BuildHasher;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::Session;

/// Length of a comment id.
pub const ID_LEN: usize = 8;

/// Length of a session id, a full SHA-1.
const SHA_LEN: usize = 40;

/// The fewest characters of a session id that find it, as in git.
const MIN_PREFIX: usize = 4;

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

    /// Store a session, replacing any with its id.
    pub fn save(&self, session: &Session) -> io::Result<()> {
        let path = self.session_path(session.task, &session.id);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(session).map_err(io::Error::other)?;
        fs::write(path, json)
    }

    /// The session whose id is `prefix` or starts with it, whichever task
    /// it is of, or `None`. A prefix that isn't at least 4 hex characters,
    /// or that more than one session has, is an error; it is checked before
    /// the file system is touched.
    pub fn find(&self, prefix: &str) -> io::Result<Option<Session>> {
        let prefix = prefix.to_ascii_lowercase();
        if prefix.len() > SHA_LEN || !prefix.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid(format!("{prefix:?} is not a diff session id")));
        }
        if prefix.len() < MIN_PREFIX {
            return Err(invalid(format!(
                "{prefix:?} is too short for a diff session id: give at least {MIN_PREFIX} characters"
            )));
        }
        let mut found = Vec::new();
        for task_dir in read_dir(&self.diffs_dir())? {
            for path in read_dir(&task_dir)? {
                let matches = path.extension().is_some_and(|ext| ext == "json")
                    && path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|stem| is_sha(stem) && stem.starts_with(&prefix));
                if matches {
                    found.push(path);
                }
            }
        }
        match found.as_slice() {
            [] => Ok(None),
            [path] => read_session(path).map(Some),
            _ => {
                let mut ids: Vec<String> = found
                    .iter()
                    .filter_map(|p| p.file_stem()?.to_str().map(|s| super::short(s).to_string()))
                    .collect();
                ids.sort();
                Err(invalid(format!(
                    "{prefix} matches more than one diff session ({}): give more characters",
                    ids.join(", ")
                )))
            }
        }
    }

    /// The sessions of a task, newest first. Files whose names aren't a
    /// commit SHA (sessions made before ids were commits) are skipped.
    pub fn list(&self, task: u64) -> io::Result<Vec<Session>> {
        let mut sessions = Vec::new();
        for path in read_dir(&self.diffs_dir().join(task.to_string()))? {
            let is_session = path.extension().is_some_and(|ext| ext == "json")
                && path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(is_sha);
            if is_session {
                sessions.push(read_session(&path)?);
            }
        }
        sessions.sort_by(|a, b| b.made_at.cmp(&a.made_at).then_with(|| a.id.cmp(&b.id)));
        Ok(sessions)
    }
}

fn is_sha(s: &str) -> bool {
    s.len() == SHA_LEN && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn invalid(message: String) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, message)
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

/// A random id of lowercase letters and digits, for a comment.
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

    /// A full SHA that starts with `start`.
    fn sha(start: &str) -> String {
        format!("{start:0<40}")
    }

    fn session(task: u64, id: &str, made_at: u64) -> Session {
        Session {
            id: sha(id),
            task,
            made_at,
            parent_branch: "main".to_string(),
            merge_base: "a".repeat(40),
            head: sha(id),
            worktree: PathBuf::from("/w"),
            diff: String::new(),
            comments: Vec::new(),
        }
    }

    fn store() -> (tempfile::TempDir, FsDiffStore) {
        let data = tempfile::tempdir().unwrap();
        let store = FsDiffStore::new(data.path().to_path_buf());
        (data, store)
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
            store.session_path(14, &sha("abc")),
            PathBuf::from(format!("/data/projects/p-1/diffs/14/{}.json", sha("abc")))
        );
    }

    #[test]
    fn saved_sessions_are_found_by_id_or_prefix() {
        let (_data, store) = store();
        let saved = session(3, "abc12345", 5);
        store.save(&saved).unwrap();
        assert!(store.session_path(3, &saved.id).is_file());
        assert_eq!(store.find(&saved.id).unwrap(), Some(saved.clone()));
        assert_eq!(store.find("abc1").unwrap(), Some(saved.clone()));
        assert_eq!(store.find("ABC1234").unwrap(), Some(saved));
        assert_eq!(store.find("abc2").unwrap(), None);
    }

    #[test]
    fn an_ambiguous_prefix_lists_the_matches() {
        let (_data, store) = store();
        store.save(&session(1, "abcd1", 1)).unwrap();
        store.save(&session(2, "abcd2", 2)).unwrap();
        let e = store.find("abcd").unwrap_err();
        assert!(e.to_string().contains("abcd100"), "{e}");
        assert!(e.to_string().contains("abcd200"), "{e}");
        assert!(store.find("abcd1").unwrap().is_some());
    }

    #[test]
    fn short_or_non_hex_input_is_refused() {
        let (_data, store) = store();
        for bad in [
            "",
            "abc",
            "../tasks",
            "nope0000",
            "abcd/..",
            &"a".repeat(41),
        ] {
            let e = store.find(bad).unwrap_err();
            assert_eq!(e.kind(), ErrorKind::InvalidInput, "{bad}");
        }
    }

    #[test]
    fn lists_newest_first_and_skips_old_ids() {
        let (data, store) = store();
        assert!(store.list(1).unwrap().is_empty());
        store.save(&session(1, "bbbb", 20)).unwrap();
        store.save(&session(1, "aaaa", 10)).unwrap();
        store.save(&session(1, "cccc", 30)).unwrap();
        store.save(&session(2, "dddd", 40)).unwrap();
        // A session from before ids were commits.
        fs::write(data.path().join("diffs/1/abc12xyz.json"), "{}").unwrap();
        let ids: Vec<String> = store.list(1).unwrap().into_iter().map(|s| s.id).collect();
        assert_eq!(ids, [sha("cccc"), sha("bbbb"), sha("aaaa")]);
        // Nor does it match a prefix.
        assert_eq!(store.find("abc1").unwrap(), None);
    }
}
