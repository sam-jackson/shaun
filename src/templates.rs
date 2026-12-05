//! Templates that shape what shaun asks of agents.
//!
//! Defaults are built into the binary. They are copied to
//! `<data dir>/templates/` when missing, and the user may then edit them:
//! an existing file is never overwritten.

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

/// The brief an agent gets when the user runs `shaun brief`.
pub const BRIEF: &str = "brief.md";

/// The message an agent gets when the user runs `shaun start`.
pub const WORK: &str = "work.md";

/// Every built-in template: its file name and default contents.
const DEFAULTS: &[(&str, &str)] = &[
    (BRIEF, include_str!("../templates/brief.md")),
    (WORK, include_str!("../templates/work.md")),
];

/// The folder in shaun's data folder that holds the templates.
pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("templates")
}

/// Copy each built-in template into the data folder, unless it is there already.
pub fn install_missing(data_dir: &Path) -> io::Result<()> {
    let dir = dir(data_dir);
    fs::create_dir_all(&dir)?;
    for (name, contents) in DEFAULTS {
        // `create_new` fails if the file exists, so a user's edits are kept.
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(name))
        {
            Ok(mut file) => file.write_all(contents.as_bytes())?,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Read a template from the data folder, installing the defaults first.
pub fn load(data_dir: &Path, name: &str) -> io::Result<String> {
    install_missing(data_dir)?;
    let path = dir(data_dir).join(name);
    fs::read_to_string(&path)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_installs_default_when_missing() {
        let tmp = tempfile::tempdir().unwrap();

        let brief = load(tmp.path(), BRIEF).unwrap();
        assert_eq!(brief, include_str!("../templates/brief.md"));
        assert!(tmp.path().join("templates/brief.md").is_file());
    }

    #[test]
    fn load_keeps_users_edits() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(dir(tmp.path())).unwrap();
        fs::write(dir(tmp.path()).join(BRIEF), "my own {{description}}").unwrap();

        assert_eq!(load(tmp.path(), BRIEF).unwrap(), "my own {{description}}");
    }

    #[test]
    fn every_default_installs() {
        let tmp = tempfile::tempdir().unwrap();
        install_missing(tmp.path()).unwrap();

        for (name, contents) in DEFAULTS {
            let installed = fs::read_to_string(dir(tmp.path()).join(name)).unwrap();
            assert_eq!(&installed, contents);
        }
    }
}
