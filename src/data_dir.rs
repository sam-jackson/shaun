//! shaun's data folder, which holds its templates and every project's tasks.

use std::io;
use std::path::PathBuf;

/// Overrides the data folder, e.g. so tests never touch the real one.
const DATA_DIR_ENV: &str = "SHAUN_DATA_DIR";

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
