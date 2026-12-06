//! Running a Claude agent on a task.

use std::io;
use std::path::Path;
use std::process::Command;

/// Optionally names the model a working agent runs as, e.g. `opus` or
/// `sonnet`: one run by `shaun start` or `shaun land`.
const WORK_MODEL_ENV: &str = "CLAUDE_WORK_AGENT";

/// The model named by `$CLAUDE_WORK_AGENT`, if it is set and not empty.
pub fn work_model_from_env() -> Option<String> {
    std::env::var(WORK_MODEL_ENV)
        .ok()
        .filter(|model| !model.is_empty())
}

/// Run Claude in this terminal, in `dir`, with this message, and wait for
/// it to end.
pub fn run(message: &str, model: Option<&str>, dir: &Path) -> io::Result<()> {
    let status = Command::new("claude")
        .args(claude_args(message, model))
        .current_dir(dir)
        .status()
        .map_err(|e| io::Error::new(e.kind(), format!("could not run claude: {e}")))?;
    if !status.success() {
        return Err(io::Error::other(format!("claude failed ({status})")));
    }
    Ok(())
}

/// The arguments that start Claude with this message and model.
pub fn claude_args<'a>(message: &'a str, model: Option<&'a str>) -> Vec<&'a str> {
    let mut args = Vec::new();
    if let Some(model) = model {
        args.extend(["--model", model]);
    }
    args.push(message);
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_args_without_model() {
        assert_eq!(claude_args("brief", None), ["brief"]);
    }

    #[test]
    fn claude_args_with_model() {
        assert_eq!(
            claude_args("brief", Some("opus")),
            ["--model", "opus", "brief"]
        );
    }
}
