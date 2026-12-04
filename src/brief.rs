//! Briefing an agent: turning the user's description into its first message.
//!
//! The brief template (see [`crate::templates`]) says what the agent should
//! do with the description, such as how to write the specification and how
//! to add it to the job sheet. shaun only fills in the description.

use std::io::{self, ErrorKind};
use std::process::Command;

/// Marks where the user's description goes in the template.
const PLACEHOLDER: &str = "{{description}}";

/// Marks where shaun's executable name goes, so the agent knows what to run.
const IMAGE_NAME_PLACEHOLDER: &str = "{{image-name}}";

/// Optionally overrides the executable name given to the agent.
const IMAGE_NAME_ENV: &str = "SHAUN_IMAGE_NAME";

/// The executable name given to the agent when `$SHAUN_IMAGE_NAME` is not set.
const DEFAULT_IMAGE_NAME: &str = "shaun";

/// Optionally names the model Claude runs as, e.g. `opus` or `sonnet`.
const MODEL_ENV: &str = "CLAUDE_BRIEF_AGENT";

/// The agent's first message: the template with the description and
/// executable name filled in.
pub fn render(template: &str, description: &str, image_name: &str) -> io::Result<String> {
    if !template.contains(PLACEHOLDER) {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("the brief template does not contain {PLACEHOLDER}"),
        ));
    }
    // Fill in the image name first, so a description that happens to
    // contain `{{image-name}}` is left as written.
    Ok(template
        .replace(IMAGE_NAME_PLACEHOLDER, image_name)
        .replace(PLACEHOLDER, description))
}

/// The executable name the agent should run: `$SHAUN_IMAGE_NAME` if it is
/// set and not empty, else `shaun`.
pub fn image_name_from_env() -> String {
    std::env::var(IMAGE_NAME_ENV)
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| DEFAULT_IMAGE_NAME.to_string())
}

/// The model named by `$CLAUDE_BRIEF_AGENT`, if it is set and not empty.
pub fn model_from_env() -> Option<String> {
    std::env::var(MODEL_ENV)
        .ok()
        .filter(|model| !model.is_empty())
}

/// Start Claude in a new herdr terminal, in the background, with this brief.
pub fn start_agent(brief: &str, model: Option<&str>) -> io::Result<()> {
    let status = Command::new("hc")
        .args(hc_args(brief, model))
        .status()
        .map_err(|e| io::Error::new(e.kind(), format!("could not run hc: {e}")))?;
    if !status.success() {
        return Err(io::Error::other(format!("hc run failed ({status})")));
    }
    Ok(())
}

/// The arguments to `hc` that start Claude with this brief and model.
fn hc_args<'a>(brief: &'a str, model: Option<&'a str>) -> Vec<&'a str> {
    let mut args = vec!["run", "--bg", "claude"];
    if let Some(model) = model {
        args.extend(["--model", model]);
    }
    args.push(brief);
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_fills_in_description() {
        let brief = render("Task:\n{{description}}\nGo.", "fix the login bug", "shaun").unwrap();
        assert_eq!(brief, "Task:\nfix the login bug\nGo.");
    }

    #[test]
    fn render_fills_in_every_placeholder() {
        let brief = render("{{description}} / {{description}}", "x", "shaun").unwrap();
        assert_eq!(brief, "x / x");
    }

    #[test]
    fn render_rejects_template_without_placeholder() {
        let err = render("no placeholder here", "x", "shaun").unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn render_fills_in_image_name() {
        let brief = render(
            "{{description}}: run `{{image-name}} add`",
            "x",
            "shaun-dev",
        )
        .unwrap();
        assert_eq!(brief, "x: run `shaun-dev add`");
    }

    #[test]
    fn render_leaves_image_name_in_description_alone() {
        let brief = render("{{description}}", "about {{image-name}}", "shaun").unwrap();
        assert_eq!(brief, "about {{image-name}}");
    }

    #[test]
    fn hc_args_without_model() {
        assert_eq!(hc_args("brief", None), ["run", "--bg", "claude", "brief"]);
    }

    #[test]
    fn hc_args_with_model() {
        assert_eq!(
            hc_args("brief", Some("opus")),
            ["run", "--bg", "claude", "--model", "opus", "brief"]
        );
    }
}
