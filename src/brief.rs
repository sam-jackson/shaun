//! Briefing an agent: turning the user's description into its first message.
//!
//! `shaun brief` first adds a task holding the description, then briefs the
//! agent on it. The brief template (see [`crate::templates`]) says what the
//! agent should do with the description, such as how to write the
//! specification and how to record it on that task. shaun only fills in the
//! task id, the description and its own executable name.

use std::io::{self, ErrorKind};
use std::process::Command;

use crate::jobsheet::JobSheet;
use crate::repo::TaskRepo;
use crate::task::{NewTask, Task};
use crate::{data_dir, templates};

/// Marks where the user's description goes in the template.
const PLACEHOLDER: &str = "{{description}}";

/// Marks where the id of the task being briefed goes in the template.
const ID_PLACEHOLDER: &str = "{{id}}";

/// The most characters a placeholder title keeps, including the ellipsis.
const MAX_TITLE_CHARS: usize = 72;

/// Marks where shaun's executable name goes, so the agent knows what to run.
const IMAGE_NAME_PLACEHOLDER: &str = "{{image-name}}";

/// Optionally overrides the executable name given to the agent.
const IMAGE_NAME_ENV: &str = "SHAUN_IMAGE_NAME";

/// The executable name given to the agent when `$SHAUN_IMAGE_NAME` is not set.
const DEFAULT_IMAGE_NAME: &str = "shaun";

/// Optionally names the model Claude runs as, e.g. `opus` or `sonnet`.
const MODEL_ENV: &str = "CLAUDE_BRIEF_AGENT";

/// `shaun brief`: add a task for `description`, then run Claude in this
/// terminal with a brief on it, and wait for it to end. `terminal` is the
/// herdr terminal Claude will run in, if any, which is recorded on the task.
pub fn run<R: TaskRepo>(
    sheet: &JobSheet<R>,
    description: &str,
    terminal: Option<String>,
) -> io::Result<()> {
    let template = templates::load(&data_dir::data_dir()?, templates::BRIEF)?;
    let (task, brief) = prepare(
        sheet,
        &template,
        description,
        terminal,
        &image_name_from_env(),
    )?;
    println!("Briefing task {}", task.id);
    start_agent(&brief, model_from_env().as_deref())
}

/// Add a `todo` task holding `description` verbatim, under a
/// [`placeholder_title`], and render the brief for it. Returns the new task
/// and the brief.
///
/// A blank description or a template missing a placeholder is refused
/// before the task is added, so the job sheet is left alone.
pub fn prepare<R: TaskRepo>(
    sheet: &JobSheet<R>,
    template: &str,
    description: &str,
    terminal: Option<String>,
    image_name: &str,
) -> io::Result<(Task, String)> {
    check_template(template)?;
    let title = placeholder_title(description)?;
    let task = sheet.add(
        NewTask {
            title,
            body: description.to_string(),
            parent: None,
        },
        terminal,
    )?;
    let brief = render(template, description, task.id, image_name)?;
    Ok((task, brief))
}

/// Check that the template has every placeholder [`render`] needs, so a
/// stale template is caught before a task is added for it.
pub fn check_template(template: &str) -> io::Result<()> {
    for placeholder in [PLACEHOLDER, ID_PLACEHOLDER] {
        if !template.contains(placeholder) {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                format!(
                    "the brief template does not contain {placeholder}; \
                     update brief.md in shaun's templates folder, \
                     or delete it to get the built-in one"
                ),
            ));
        }
    }
    Ok(())
}

/// The agent's first message: the template with the task id, description
/// and executable name filled in.
pub fn render(template: &str, description: &str, id: u64, image_name: &str) -> io::Result<String> {
    check_template(template)?;
    // Fill in the image name and id first, so a description that happens
    // to contain `{{image-name}}` or `{{id}}` is left as written.
    Ok(template
        .replace(IMAGE_NAME_PLACEHOLDER, image_name)
        .replace(ID_PLACEHOLDER, &id.to_string())
        .replace(PLACEHOLDER, description))
}

/// A title for the task until the agent writes its own: the description's
/// first non-blank line, trimmed, and cut short with an ellipsis if it is
/// long. Fails if the description is empty or only whitespace.
pub fn placeholder_title(description: &str) -> io::Result<String> {
    let Some(line) = description.lines().map(str::trim).find(|l| !l.is_empty()) else {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "the description is empty",
        ));
    };
    if line.chars().count() <= MAX_TITLE_CHARS {
        return Ok(line.to_string());
    }
    let kept: String = line.chars().take(MAX_TITLE_CHARS - 1).collect();
    Ok(format!("{}…", kept.trim_end()))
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

/// Run Claude in this terminal with this brief, and wait for it to end.
pub fn start_agent(brief: &str, model: Option<&str>) -> io::Result<()> {
    let status = Command::new("claude")
        .args(claude_args(brief, model))
        .status()
        .map_err(|e| io::Error::new(e.kind(), format!("could not run claude: {e}")))?;
    if !status.success() {
        return Err(io::Error::other(format!("claude failed ({status})")));
    }
    Ok(())
}

/// The arguments that start Claude with this brief and model.
pub fn claude_args<'a>(brief: &'a str, model: Option<&'a str>) -> Vec<&'a str> {
    let mut args = Vec::new();
    if let Some(model) = model {
        args.extend(["--model", model]);
    }
    args.push(brief);
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::fs::FsRepo;
    use crate::task::Status;

    /// An empty job sheet kept in a temporary folder, which must outlive it.
    fn sheet(tmp: &tempfile::TempDir) -> JobSheet<FsRepo> {
        JobSheet::new(FsRepo::new(
            tmp.path().join("data"),
            tmp.path().join("project"),
        ))
    }

    const TEMPLATE: &str = "Task {{id}}: {{description}}";

    #[test]
    fn prepare_adds_task_and_renders_brief_for_it() {
        let tmp = tempfile::tempdir().unwrap();
        let sheet = sheet(&tmp);
        let description = "fix the login bug\n\n  details {{id}}  \n";

        let (task, brief) = prepare(
            &sheet,
            TEMPLATE,
            description,
            Some("t1".to_string()),
            "shaun",
        )
        .unwrap();

        assert_eq!(task.title, "fix the login bug");
        assert_eq!(task.body, description);
        assert_eq!(task.status, Status::Todo);
        assert_eq!(task.parent, None);
        assert_eq!(task.terminals, ["t1"]);
        assert_eq!(sheet.get(task.id).unwrap().body, description);
        assert_eq!(brief, format!("Task {}: {description}", task.id));
    }

    #[test]
    fn prepare_adds_nothing_for_blank_description() {
        let tmp = tempfile::tempdir().unwrap();
        let sheet = sheet(&tmp);

        let err = prepare(&sheet, TEMPLATE, "  \n ", None, "shaun").unwrap_err();

        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert!(sheet.list().unwrap().is_empty());
    }

    #[test]
    fn prepare_adds_nothing_for_template_without_id() {
        let tmp = tempfile::tempdir().unwrap();
        let sheet = sheet(&tmp);

        let err = prepare(&sheet, "{{description}}", "x", None, "shaun").unwrap_err();

        assert_eq!(err.kind(), ErrorKind::InvalidData);
        assert!(sheet.list().unwrap().is_empty());
    }

    #[test]
    fn render_fills_in_description() {
        let brief = render(
            "Task {{id}}:\n{{description}}\nGo.",
            "fix the login bug",
            5,
            "shaun",
        )
        .unwrap();
        assert_eq!(brief, "Task 5:\nfix the login bug\nGo.");
    }

    #[test]
    fn render_fills_in_every_placeholder() {
        let brief = render(
            "{{id}} {{description}} / {{description}} {{id}}",
            "x",
            5,
            "shaun",
        )
        .unwrap();
        assert_eq!(brief, "5 x / x 5");
    }

    #[test]
    fn render_rejects_template_without_placeholder() {
        let err = render("no placeholder here {{id}}", "x", 5, "shaun").unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn render_fills_in_image_name() {
        let brief = render(
            "{{description}} {{id}}: run `{{image-name}} add`",
            "x",
            5,
            "shaun-dev",
        )
        .unwrap();
        assert_eq!(brief, "x 5: run `shaun-dev add`");
    }

    #[test]
    fn render_leaves_image_name_in_description_alone() {
        let brief = render("{{description}}{{id}}", "about {{image-name}}", 5, "shaun").unwrap();
        assert_eq!(brief, "about {{image-name}}5");
    }

    #[test]
    fn render_fills_in_id() {
        let brief = render(
            "Task {{id}}: {{description}}. Run `update {{id}}`.",
            "x",
            42,
            "shaun",
        )
        .unwrap();
        assert_eq!(brief, "Task 42: x. Run `update 42`.");
    }

    #[test]
    fn render_leaves_id_in_description_alone() {
        let brief = render("{{id}}: {{description}}", "about {{id}}", 42, "shaun").unwrap();
        assert_eq!(brief, "42: about {{id}}");
    }

    #[test]
    fn render_rejects_template_without_id() {
        let err = render("old template: {{description}}", "x", 5, "shaun").unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
        assert!(err.to_string().contains("{{id}}"));
    }

    #[test]
    fn builtin_template_has_every_placeholder() {
        let template = include_str!("../templates/brief.md");
        assert!(template.contains(PLACEHOLDER));
        assert!(template.contains(ID_PLACEHOLDER));
        check_template(template).unwrap();
    }

    #[test]
    fn placeholder_title_is_short_description_as_is() {
        assert_eq!(
            placeholder_title("fix the login bug").unwrap(),
            "fix the login bug"
        );
    }

    #[test]
    fn placeholder_title_takes_first_line_trimmed() {
        assert_eq!(
            placeholder_title("\n  fix the login bug  \nmore detail\n").unwrap(),
            "fix the login bug"
        );
    }

    #[test]
    fn placeholder_title_shortens_long_line() {
        let title = placeholder_title(&"a".repeat(200)).unwrap();
        assert_eq!(title.chars().count(), MAX_TITLE_CHARS);
        assert_eq!(title, format!("{}…", "a".repeat(MAX_TITLE_CHARS - 1)));
    }

    #[test]
    fn placeholder_title_keeps_line_of_exactly_max_length() {
        let line = "b".repeat(MAX_TITLE_CHARS);
        assert_eq!(placeholder_title(&line).unwrap(), line);
    }

    #[test]
    fn placeholder_title_cuts_on_char_boundary() {
        let title = placeholder_title(&"é😀".repeat(100)).unwrap();
        assert_eq!(title.chars().count(), MAX_TITLE_CHARS);
        assert!(title.ends_with('…'));
        assert!(title.starts_with("é😀é😀"));
    }

    #[test]
    fn placeholder_title_rejects_empty_or_blank() {
        for description in ["", "   ", "\n\t\n"] {
            let err = placeholder_title(description).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::InvalidInput);
        }
    }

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
