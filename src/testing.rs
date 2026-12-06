//! Helpers shared by the tests of several modules.

use std::path::Path;

use crate::git::git;
use crate::jobsheet::JobSheet;
use crate::repo::fs::FsRepo;
use crate::task::{NewTask, Task};

/// A git repository with one commit, so worktrees can be added.
pub fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    git(root, &["init", "--quiet"]).unwrap();
    git(
        root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "init",
        ],
    )
    .unwrap();
    tmp
}

/// A job sheet kept in `data`, for the project at `root`.
pub fn sheet(data: &Path, root: &Path) -> JobSheet<FsRepo> {
    JobSheet::new(FsRepo::new(data.to_path_buf(), root.to_path_buf()))
}

pub fn add(sheet: &JobSheet<FsRepo>, title: &str) -> Task {
    sheet
        .add(
            NewTask {
                title: title.to_string(),
                body: String::new(),
            },
            None,
        )
        .unwrap()
}
