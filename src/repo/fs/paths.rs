//! Working out where a project's tasks live on disk.
//!
//! Layout:
//!
//! ```text
//! <data dir>/projects/<readable>-<hash>/tasks/1.json
//! ```

use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// Overrides the data folder, e.g. so tests never touch the real one.
const DATA_DIR_ENV: &str = "SHAUN_DATA_DIR";

/// Longest readable part of a project key, in characters.
const MAX_READABLE_LEN: usize = 32;

/// Number of hex characters of the hash kept in a project key.
const HASH_LEN: usize = 12;

/// shaun's data folder: `$SHAUN_DATA_DIR`, else `$XDG_DATA_HOME/shaun`,
/// else `~/.local/share/shaun`.
pub fn data_dir() -> io::Result<PathBuf> {
    if let Some(dir) = std::env::var_os(DATA_DIR_ENV) {
        return Ok(PathBuf::from(dir));
    }
    dirs::data_dir()
        .map(|dir| dir.join("shaun"))
        .ok_or_else(|| io::Error::other("could not find the home folder"))
}

/// The project that `cwd` belongs to: the nearest folder at or above it
/// that contains `.git`, or `cwd` itself if there is none.
///
/// The result is canonical (absolute, symlinks resolved), so every way of
/// reaching a project gives the same path.
pub fn project_root(cwd: &Path) -> io::Result<PathBuf> {
    let cwd = cwd.canonicalize()?;
    let root = cwd
        .ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(&cwd);
    Ok(root.to_path_buf())
}

/// The folder name for a project: `<readable>-<hash>`, e.g. `shaun-3f9a1c2b7d4e`.
///
/// `root` should come from [`project_root`], so that it is canonical.
pub fn project_key(root: &Path) -> String {
    format!("{}-{}", readable_name(root), path_hash(root))
}

/// The folder holding everything shaun stores for one project.
pub fn project_dir(data_dir: &Path, key: &str) -> PathBuf {
    data_dir.join("projects").join(key)
}

/// The last part of `root`, made safe for a folder name: lowercase ASCII
/// letters and digits, with runs of anything else turned into one `-`.
fn readable_name(root: &Path) -> String {
    let last = root
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();

    let mut name = String::new();
    for c in last.chars() {
        if c.is_ascii_alphanumeric() {
            name.push(c.to_ascii_lowercase());
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
    }
    name.truncate(MAX_READABLE_LEN); // safe: the string is all ASCII
    let name = name.trim_end_matches('-');

    if name.is_empty() {
        "project".to_string()
    } else {
        name.to_string()
    }
}

/// The first [`HASH_LEN`] hex characters of the SHA-256 of `root`.
///
/// SHA-256 rather than std's `DefaultHasher`, whose output may change
/// between Rust versions and would then lose every project.
fn path_hash(root: &Path) -> String {
    let digest = Sha256::digest(root.as_os_str().as_encoded_bytes());
    digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()[..HASH_LEN]
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn key_is_readable_name_then_hash() {
        let key = project_key(Path::new("/home/sam/projects/shaun"));
        let (name, hash) = key.split_once('-').unwrap();
        assert_eq!(name, "shaun");
        assert_eq!(hash.len(), HASH_LEN);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn key_is_stable() {
        let path = Path::new("/home/sam/projects/shaun");
        assert_eq!(project_key(path), project_key(path));
    }

    #[test]
    fn different_paths_give_different_keys() {
        assert_ne!(
            project_key(Path::new("/a/shaun")),
            project_key(Path::new("/b/shaun"))
        );
    }

    #[test]
    fn readable_name_is_made_safe() {
        assert_eq!(
            readable_name(Path::new("/x/My Cool_Project!")),
            "my-cool-project"
        );
        assert_eq!(readable_name(Path::new("/x/--odd--")), "odd");
        assert_eq!(readable_name(Path::new("/x/café")), "caf");
        assert_eq!(readable_name(Path::new("/x/ünï")), "n");
        assert_eq!(readable_name(Path::new("/x/日本")), "project");
        assert_eq!(readable_name(Path::new("/")), "project");
    }

    #[test]
    fn readable_name_is_truncated() {
        let long = format!("/x/{}", "a".repeat(100));
        assert_eq!(readable_name(Path::new(&long)).len(), MAX_READABLE_LEN);
    }

    #[test]
    fn root_is_nearest_git_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        let deep = repo.join("src/inner");
        fs::create_dir_all(&deep).unwrap();
        fs::create_dir(repo.join(".git")).unwrap();

        let expected = repo.canonicalize().unwrap();
        assert_eq!(project_root(&deep).unwrap(), expected);
        assert_eq!(project_root(&repo).unwrap(), expected);
    }

    #[test]
    fn git_file_counts_too() {
        // Git worktrees and submodules have a `.git` file, not a folder.
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("worktree");
        fs::create_dir(&repo).unwrap();
        fs::write(repo.join(".git"), "gitdir: elsewhere").unwrap();

        assert_eq!(project_root(&repo).unwrap(), repo.canonicalize().unwrap());
    }

    #[test]
    fn root_without_git_is_cwd() {
        // Assumes the system temp folder is not inside a git repo.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("plain");
        fs::create_dir(&dir).unwrap();

        assert_eq!(project_root(&dir).unwrap(), dir.canonicalize().unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_resolve_to_same_root() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&repo, &link).unwrap();

        assert_eq!(project_root(&link).unwrap(), project_root(&repo).unwrap());
    }
}
