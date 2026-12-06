//! What shaun knows about running inside herdr, and installing its mods.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Set by herdr in each of its terminals to that terminal's ID, e.g. `t2q`.
const TERMINAL_ENV: &str = "HC_TERMINAL_ID";

/// Overrides herdr-app's home folder, as it does for herdr-app itself.
const APP_HOME_ENV: &str = "HERDR_APP_HOME";

/// The herdr terminal shaun is running in, from `$HC_TERMINAL_ID`, if it is
/// set and not empty. `None` outside herdr.
pub fn terminal_from_env() -> Option<String> {
    std::env::var(TERMINAL_ENV)
        .ok()
        .filter(|terminal| !terminal.is_empty())
}

/// herdr-app's home folder: `$HERDR_APP_HOME`, else `~/.config/herdr-app`.
pub fn app_home() -> io::Result<PathBuf> {
    if let Some(dir) = std::env::var_os(APP_HOME_ENV).filter(|dir| !dir.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    dirs::home_dir()
        .map(|home| home.join(".config/herdr-app"))
        .ok_or_else(|| io::Error::other("could not find the home folder"))
}

/// A thing shaun installs into herdr-app's home, either a mod folder or a
/// layout file. It is installed whole, or not at all.
struct Piece {
    /// Its path in the home, e.g. `mods/shaun` or `layouts/shaun.json`.
    path: &'static str,
    /// Its files: each one's path in the home, and its contents.
    files: &'static [(&'static str, &'static str)],
}

/// One of the repo's `herdr/` files, as its path in the home and its contents.
macro_rules! herdr_file {
    ($path:literal) => {
        ($path, include_str!(concat!("../herdr/", $path)))
    };
}

/// Everything under `herdr/` that herdr-app needs, built into the binary.
/// Left out: `jsconfig.json` and `gpui-kit.d.ts`, which herdr-app writes
/// into each mod folder itself.
const PIECES: &[Piece] = &[
    Piece {
        path: "mods/shaun",
        files: &[
            herdr_file!("mods/shaun/brief.js"),
            herdr_file!("mods/shaun/brief.svg"),
            herdr_file!("mods/shaun/icon.svg"),
            herdr_file!("mods/shaun/label.js"),
            herdr_file!("mods/shaun/main.js"),
            herdr_file!("mods/shaun/mod.json"),
            herdr_file!("mods/shaun/tasks.js"),
            herdr_file!("mods/shaun/tools.js"),
            herdr_file!("mods/shaun/worktree.js"),
        ],
    },
    Piece {
        path: "mods/shaun-tabs",
        files: &[
            herdr_file!("mods/shaun-tabs/foot-left.svg"),
            herdr_file!("mods/shaun-tabs/foot-right.svg"),
            herdr_file!("mods/shaun-tabs/main.js"),
            herdr_file!("mods/shaun-tabs/mod.json"),
            herdr_file!("mods/shaun-tabs/preview.svg"),
            herdr_file!("mods/shaun-tabs/sidebar.js"),
        ],
    },
    Piece {
        path: "layouts/shaun.json",
        files: &[herdr_file!("layouts/shaun.json")],
    },
];

/// What `install` did with one piece.
#[derive(Debug, PartialEq)]
pub enum Installed {
    /// It was not there, and now is.
    Added(&'static str),
    /// It was there, and `force` replaced its files.
    Replaced(&'static str),
    /// It was there, and was left alone.
    Kept(&'static str),
}

/// Copy shaun's mods and layout into herdr-app's home folder. A mod folder
/// or layout already there is kept, so the user's edits are not lost,
/// unless `force` is set: then shaun's files are written over it. Files of
/// the user's own in a mod folder are left either way.
pub fn install(home: &Path, force: bool) -> io::Result<Vec<Installed>> {
    let mut done = Vec::new();
    for piece in PIECES {
        // `exists` follows links, so a dangling one counts as missing.
        let there = home.join(piece.path).exists();
        if there && !force {
            done.push(Installed::Kept(piece.path));
            continue;
        }
        for (path, contents) in piece.files {
            let dest = home.join(path);
            if let Some(dir) = dest.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(&dest, contents)
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", dest.display())))?;
        }
        done.push(if there {
            Installed::Replaced(piece.path)
        } else {
            Installed::Added(piece.path)
        });
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Every embedded file's path in the home.
    fn embedded() -> BTreeSet<String> {
        PIECES
            .iter()
            .flat_map(|piece| piece.files.iter())
            .map(|(path, _)| path.to_string())
            .collect()
    }

    #[test]
    fn embeds_every_file_in_the_repo() {
        // So a file added to herdr/ can't be forgotten in PIECES.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("herdr");
        let mut found = BTreeSet::new();
        let mut dirs = vec![root.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_str().unwrap();
                if path.is_dir() {
                    dirs.push(path);
                } else if name != "jsconfig.json" && name != "gpui-kit.d.ts" {
                    let relative = path.strip_prefix(&root).unwrap();
                    found.insert(relative.to_str().unwrap().to_string());
                }
            }
        }
        assert_eq!(embedded(), found);
    }

    #[test]
    fn every_file_belongs_to_its_piece() {
        for piece in PIECES {
            for (path, _) in piece.files {
                assert!(
                    *path == piece.path || path.starts_with(&format!("{}/", piece.path)),
                    "{path} is not in {}",
                    piece.path
                );
            }
        }
    }

    #[test]
    fn installs_into_an_empty_home() {
        let home = tempfile::tempdir().unwrap();

        let done = install(home.path(), false).unwrap();

        assert!(done.iter().all(|d| matches!(d, Installed::Added(_))));
        for piece in PIECES {
            for (path, contents) in piece.files {
                assert_eq!(
                    &fs::read_to_string(home.path().join(path)).unwrap(),
                    contents
                );
            }
        }
    }

    #[test]
    fn keeps_a_piece_that_is_there() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join("mods/shaun")).unwrap();
        fs::write(home.path().join("mods/shaun/main.js"), "my edit").unwrap();

        let done = install(home.path(), false).unwrap();

        assert!(done.contains(&Installed::Kept("mods/shaun")));
        assert!(done.contains(&Installed::Added("mods/shaun-tabs")));
        let main = fs::read_to_string(home.path().join("mods/shaun/main.js")).unwrap();
        assert_eq!(main, "my edit");
        // Kept whole: no shaun file is added beside the user's.
        assert!(!home.path().join("mods/shaun/tasks.js").exists());
    }

    #[test]
    fn force_replaces_a_piece_and_leaves_other_files() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join("mods/shaun")).unwrap();
        fs::write(home.path().join("mods/shaun/main.js"), "my edit").unwrap();
        fs::write(home.path().join("mods/shaun/mine.js"), "mine").unwrap();

        let done = install(home.path(), true).unwrap();

        assert!(done.contains(&Installed::Replaced("mods/shaun")));
        let main = fs::read_to_string(home.path().join("mods/shaun/main.js")).unwrap();
        assert_eq!(main, include_str!("../herdr/mods/shaun/main.js"));
        assert!(home.path().join("mods/shaun/mine.js").exists());
    }

    /// The code between the tab-name rule's markers in a mod file.
    fn tab_name_rule(source: &str) -> &str {
        let begin = "// tab-name rule: begin\n";
        let start = source.find(begin).expect("no begin marker") + begin.len();
        let len = source[start..]
            .find("// tab-name rule: end")
            .expect("no end marker");
        &source[start..start + len]
    }

    #[test]
    fn both_mods_have_the_same_tab_name_rule() {
        // A mod can only import from its own folder, so the Tasks panel and
        // the tab bar each keep a copy of the rule.
        assert_eq!(
            tab_name_rule(include_str!("../herdr/mods/shaun/label.js")),
            tab_name_rule(include_str!("../herdr/mods/shaun-tabs/main.js")),
        );
    }
}
