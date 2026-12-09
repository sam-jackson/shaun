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

/// What an unattended Claude may and may not use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Restrictions<'a> {
    /// Tools it may use without asking, as `--allowedTools` takes them
    pub allowed: &'a [&'a str],
    /// Tools it may not use at all, as `--disallowedTools` takes them
    pub disallowed: &'a [&'a str],
}

/// Run Claude non-interactively (`claude -p`), in `dir`, with this message
/// and these restrictions, and wait for it to end. It can't ask: a tool that
/// isn't allowed is refused. Its final output goes to this terminal.
pub fn run_unattended(
    message: &str,
    model: Option<&str>,
    restrictions: Restrictions,
    dir: &Path,
) -> io::Result<()> {
    let status = Command::new("claude")
        .args(claude_unattended_args(message, model, restrictions))
        .current_dir(dir)
        .status()
        .map_err(|e| io::Error::new(e.kind(), format!("could not run claude: {e}")))?;
    if !status.success() {
        return Err(io::Error::other(format!("claude failed ({status})")));
    }
    Ok(())
}

/// The arguments that run Claude non-interactively with this message,
/// model and restrictions. Each tool list is one `--flag=a,b` argument, so
/// the flag (which takes any number of values) can't swallow the message.
pub fn claude_unattended_args(
    message: &str,
    model: Option<&str>,
    restrictions: Restrictions,
) -> Vec<String> {
    let mut args = vec!["-p".to_string()];
    if let Some(model) = model {
        args.extend(["--model".to_string(), model.to_string()]);
    }
    if !restrictions.allowed.is_empty() {
        args.push(format!("--allowedTools={}", restrictions.allowed.join(",")));
    }
    if !restrictions.disallowed.is_empty() {
        args.push(format!(
            "--disallowedTools={}",
            restrictions.disallowed.join(",")
        ));
    }
    args.push(message.to_string());
    args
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

    #[test]
    fn unattended_args_restrict_tools() {
        let restrictions = Restrictions {
            allowed: &["Read", "Bash(shaun diff show *)"],
            disallowed: &["Edit", "Write"],
        };
        assert_eq!(
            claude_unattended_args("go", Some("opus"), restrictions),
            [
                "-p",
                "--model",
                "opus",
                "--allowedTools=Read,Bash(shaun diff show *)",
                "--disallowedTools=Edit,Write",
                "go"
            ]
        );
    }

    #[test]
    fn unattended_args_without_model_or_restrictions() {
        let none = Restrictions {
            allowed: &[],
            disallowed: &[],
        };
        assert_eq!(claude_unattended_args("go", None, none), ["-p", "go"]);
    }
}
