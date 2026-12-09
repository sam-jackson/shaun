//! Templates that shape what shaun asks of agents.
//!
//! Defaults are built into the binary. They are copied to
//! `<data dir>/templates/` when missing, and the user may then edit them:
//! an existing file is never overwritten.
//!
//! For development, setting `$USE_BUILTIN_TEMPLATES` uses the built-in
//! templates instead, and leaves the data folder alone.

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::task::Task;

/// The brief an agent gets when the user runs `shaun brief`.
pub const BRIEF: &str = "brief.md";

/// The message an agent gets when the user runs `shaun start`.
pub const WORK: &str = "work.md";

/// The message an agent gets when the user runs `shaun land`.
pub const LAND: &str = "land.md";

/// The message an agent gets when the user runs `shaun diff review`.
pub const REVIEW: &str = "review.md";

/// When set and not empty, the built-in templates are used in place of
/// the ones in the data folder.
const BUILTIN_ENV: &str = "USE_BUILTIN_TEMPLATES";

/// The placeholder a task template must contain, so the agent knows which
/// task to report on.
const ID_PLACEHOLDER: &str = "{{id}}";

/// Shown in place of `{{notes}}` when a task has none yet.
const NO_NOTES: &str = "(none yet)";

/// Every built-in template: its file name and default contents.
const DEFAULTS: &[(&str, &str)] = &[
    (BRIEF, include_str!("../templates/brief.md")),
    (WORK, include_str!("../templates/work.md")),
    (LAND, include_str!("../templates/land.md")),
    (REVIEW, include_str!("../templates/review.md")),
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

/// Read a template: the built-in one if `$USE_BUILTIN_TEMPLATES` is set
/// and not empty, else the one in the data folder.
pub fn load(data_dir: &Path, name: &str) -> io::Result<String> {
    if builtin_from_env() {
        builtin(name)
    } else {
        load_from_data_dir(data_dir, name)
    }
}

/// Whether `$USE_BUILTIN_TEMPLATES` is set and not empty.
fn builtin_from_env() -> bool {
    std::env::var_os(BUILTIN_ENV).is_some_and(|value| !value.is_empty())
}

/// The built-in template with this name.
fn builtin(name: &str) -> io::Result<String> {
    DEFAULTS
        .iter()
        .find(|(default, _)| *default == name)
        .map(|(_, contents)| contents.to_string())
        .ok_or_else(|| io::Error::new(ErrorKind::NotFound, format!("no built-in template {name}")))
}

/// Read a template from the data folder, installing the defaults first.
fn load_from_data_dir(data_dir: &Path, name: &str) -> io::Result<String> {
    install_missing(data_dir)?;
    let path = dir(data_dir).join(name);
    fs::read_to_string(&path)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
}

/// An agent's first message about a task: `template` with the task, the
/// executable name and `extra` filled in.
///
/// Placeholders: `{{id}}` (required, so the agent knows which task to
/// report on), `{{title}}`, `{{body}}`, `{{notes}}` and `{{image-name}}`,
/// plus each `(name, value)` in `extra` as `{{name}}`. Unknown ones are
/// left as written.
pub fn render_task(
    template: &str,
    task: &Task,
    image_name: &str,
    extra: &[(&str, &str)],
) -> io::Result<String> {
    if !template.contains(ID_PLACEHOLDER) {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("the template does not contain {ID_PLACEHOLDER}"),
        ));
    }

    let id = task.id.to_string();
    let notes = format_notes(&task.notes);
    let values = [
        ("id", id.as_str()),
        ("title", task.title.as_str()),
        ("body", task.body.as_str()),
        ("notes", notes.as_str()),
        ("image-name", image_name),
    ];
    let values: Vec<_> = values.iter().chain(extra).copied().collect();
    Ok(fill(template, &values))
}

/// Replace each `{{name}}` in `template` with its value, in one pass, so a
/// value that happens to contain `{{...}}` (say a body that quotes a
/// template) is left as written.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let value = after.find("}}").and_then(|end| {
            let name = &after[..end];
            values
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value, end))
        });
        match value {
            Some((value, end)) => {
                out.push_str(value);
                rest = &after[end + 2..];
            }
            None => {
                // Not a placeholder we know: keep the `{{` and move on.
                out.push_str("{{");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The notes as a Markdown list, oldest first.
fn format_notes(notes: &[String]) -> String {
    if notes.is_empty() {
        return NO_NOTES.to_string();
    }
    notes
        .iter()
        .map(|note| format!("- {note}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_installs_default_when_missing() {
        let tmp = tempfile::tempdir().unwrap();

        let brief = load_from_data_dir(tmp.path(), BRIEF).unwrap();
        assert_eq!(brief, include_str!("../templates/brief.md"));
        assert!(tmp.path().join("templates/brief.md").is_file());
    }

    #[test]
    fn load_keeps_users_edits() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(dir(tmp.path())).unwrap();
        fs::write(dir(tmp.path()).join(BRIEF), "my own {{description}}").unwrap();

        assert_eq!(
            load_from_data_dir(tmp.path(), BRIEF).unwrap(),
            "my own {{description}}"
        );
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

    fn task(id: u64, title: &str) -> Task {
        Task {
            id,
            title: title.to_string(),
            body: String::new(),
            status: crate::task::Status::Todo,
            notes: Vec::new(),
            worktree: None,
            terminals: Vec::new(),
        }
    }

    #[test]
    fn render_fills_in_every_placeholder() {
        let mut task = task(7, "Title");
        task.body = "The body".to_string();
        task.notes = vec!["one".to_string(), "two".to_string()];

        let message = render_task(
            "{{id}} {{title}}\n{{body}}\n{{notes}}\n`{{image-name}} update {{id}}`",
            &task,
            "shaun",
            &[],
        )
        .unwrap();
        assert_eq!(message, "7 Title\nThe body\n- one\n- two\n`shaun update 7`");
    }

    #[test]
    fn render_says_when_there_are_no_notes() {
        let message = render_task("{{id}}: {{notes}}", &task(1, "t"), "shaun", &[]).unwrap();
        assert_eq!(message, format!("1: {NO_NOTES}"));
    }

    #[test]
    fn render_leaves_placeholders_in_values_alone() {
        let mut task = task(1, "about {{id}}");
        task.body = "uses {{image-name}}".to_string();

        let message = render_task("{{id}} {{title}} {{body}}", &task, "shaun", &[]).unwrap();
        assert_eq!(message, "1 about {{id}} uses {{image-name}}");
    }

    #[test]
    fn render_leaves_unknown_placeholders_alone() {
        let message =
            render_task("{{id}} {{other}} {{ {{id}}", &task(1, "t"), "shaun", &[]).unwrap();
        assert_eq!(message, "1 {{other}} {{ 1");
    }

    #[test]
    fn render_rejects_template_without_id() {
        let err = render_task("no id here", &task(1, "t"), "shaun", &[]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
    }
}
