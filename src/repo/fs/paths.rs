//! Working out where a project's tasks live on disk.
//!
//! Layout:
//!
//! ```text
//! <data dir>/projects/<readable>-<hash>/tasks/1.json
//! ```

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

/// Longest readable part of a project key, in characters.
const MAX_READABLE_LEN: usize = 32;

/// Number of hex characters of the hash kept in a project key.
const HASH_LEN: usize = 12;

/// The project that `cwd` belongs to: the root of its git repository, or
/// `cwd` itself if it is not in one (or git is not installed).
///
/// We ask git for the shared `.git` folder and take its parent, so a linked
/// worktree (e.g. `.worktree/task-11-...`) belongs to its main repository
/// rather than being a project of its own. Needs git 2.31 or later.
///
/// The result is canonical (absolute, symlinks resolved), so every way of
/// reaching a project gives the same path.
pub fn project_root(cwd: &Path) -> io::Result<PathBuf> {
    let cwd = cwd.canonicalize()?;
    match git_common_dir(&cwd) {
        Some(git_dir) => match git_dir.parent() {
            Some(root) => root.canonicalize(),
            None => Ok(cwd),
        },
        None => Ok(cwd),
    }
}

/// The main `.git` folder of the repository holding `dir`, as git reports it,
/// or `None` if `dir` is not in a repository or git can't be run.
fn git_common_dir(dir: &Path) -> Option<PathBuf> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    Some(PathBuf::from(text.trim_end_matches(['\r', '\n'])))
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

    /// Runs git with `args` in `dir` and fails the test if it fails.
    fn git(dir: &Path, args: &[&str]) {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .expect("could not run git");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn root_is_nearest_git_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        let deep = repo.join("src/inner");
        fs::create_dir_all(&deep).unwrap();
        git(&repo, &["init", "--quiet"]);

        let expected = repo.canonicalize().unwrap();
        assert_eq!(project_root(&deep).unwrap(), expected);
        assert_eq!(project_root(&repo).unwrap(), expected);
    }

    #[test]
    fn worktree_resolves_to_main_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "--quiet"]);
        git(
            &repo,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "--quiet",
                "--allow-empty",
                "-m",
                "init",
            ],
        );
        let worktree = repo.join(".worktree/task-11");
        git(
            &repo,
            &["worktree", "add", "--quiet", worktree.to_str().unwrap()],
        );

        assert_eq!(
            project_root(&worktree).unwrap(),
            repo.canonicalize().unwrap()
        );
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
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "--quiet"]);
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&repo, &link).unwrap();

        assert_eq!(project_root(&link).unwrap(), project_root(&repo).unwrap());
    }
}
