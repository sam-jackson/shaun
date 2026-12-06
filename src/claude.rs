//! `shaun install claude`: installs the shaun skill (`skill/SKILL.md`, built
//! into the binary) into Claude's skills folder.

use std::io;
use std::path::{Path, PathBuf};

use crate::install::{self, Installed};

/// Overrides Claude's config folder, as it does for Claude Code itself.
const CONFIG_DIR_ENV: &str = "CLAUDE_CONFIG_DIR";

/// The skill, as installed.
pub const SKILL: &str = include_str!("../skill/SKILL.md");

/// The skill file's path in Claude's config folder.
const SKILL_PATH: &str = "skills/shaun/SKILL.md";

/// Claude's config folder: `$CLAUDE_CONFIG_DIR`, else `~/.claude`.
pub fn config_dir() -> io::Result<PathBuf> {
    if let Some(dir) = std::env::var_os(CONFIG_DIR_ENV).filter(|dir| !dir.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    dirs::home_dir()
        .map(|home| home.join(".claude"))
        .ok_or_else(|| io::Error::other("could not find the home folder"))
}

/// Write the skill into Claude's config folder `config`, replacing any
/// skill file already there.
pub fn install(config: &Path) -> io::Result<Installed> {
    let dest = config.join(SKILL_PATH);
    let there = dest.exists();
    install::write_file(&dest, SKILL)?;
    Ok(if there {
        Installed::Replaced(SKILL_PATH)
    } else {
        Installed::Added(SKILL_PATH)
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn installs_into_an_empty_folder() {
        let config = tempfile::tempdir().unwrap();

        let done = install(config.path()).unwrap();

        assert_eq!(done, Installed::Added(SKILL_PATH));
        let written = fs::read_to_string(config.path().join(SKILL_PATH)).unwrap();
        assert_eq!(written, SKILL);
    }

    #[test]
    fn replaces_a_skill_that_is_there() {
        let config = tempfile::tempdir().unwrap();
        fs::create_dir_all(config.path().join("skills/shaun")).unwrap();
        fs::write(config.path().join(SKILL_PATH), "old skill").unwrap();

        let done = install(config.path()).unwrap();

        assert_eq!(done, Installed::Replaced(SKILL_PATH));
        let written = fs::read_to_string(config.path().join(SKILL_PATH)).unwrap();
        assert_eq!(written, SKILL);
    }

    #[test]
    fn has_front_matter_naming_the_skill() {
        assert!(SKILL.starts_with("---\nname: shaun\ndescription: "));
    }
}
