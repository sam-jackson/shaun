//! `shaun show`: one task in full, as text for people and agents to read.

use std::fmt::Write;

use crate::task::Task;

/// A task in full: its id, title and status, then parent, worktree and
/// terminals if set, then the body verbatim, then the notes, oldest first.
pub fn render(task: &Task) -> String {
    // `write!` to a `String` can't fail, so its results are ignored.
    let mut out = String::new();
    let _ = writeln!(out, "Task {}: {}", task.id, task.title);
    let _ = writeln!(out, "Status:    {}", task.status);
    if let Some(parent) = task.parent {
        let _ = writeln!(out, "Parent:    {parent}");
    }
    if let Some(worktree) = &task.worktree {
        let _ = writeln!(out, "Worktree:  {}", worktree.display());
    }
    if !task.terminals.is_empty() {
        let _ = writeln!(out, "Terminals: {}", task.terminals.join(", "));
    }

    if !task.body.is_empty() {
        out.push('\n');
        out.push_str(&task.body);
        if !task.body.ends_with('\n') {
            out.push('\n');
        }
    }

    if !task.notes.is_empty() {
        out.push_str("\nNotes:\n");
        for (i, note) in task.notes.iter().enumerate() {
            let number = format!("  {}. ", i + 1);
            // Later lines of a note line up under its first line.
            let indent = " ".repeat(number.len());
            for (j, line) in note.lines().enumerate() {
                if j == 0 {
                    out.push_str(&number);
                } else if !line.is_empty() {
                    out.push_str(&indent);
                }
                out.push_str(line);
                out.push('\n');
            }
            if note.is_empty() {
                out.push_str(number.trim_end());
                out.push('\n');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::task::Status;

    fn bare_task() -> Task {
        Task {
            id: 7,
            title: "Paint the fence".to_string(),
            body: String::new(),
            status: Status::Todo,
            parent: None,
            notes: Vec::new(),
            worktree: None,
            terminals: Vec::new(),
        }
    }

    #[test]
    fn every_field_set() {
        let task = Task {
            body: "Use green paint.\n\nTwo coats.".to_string(),
            status: Status::InProgress,
            parent: Some(3),
            notes: vec!["bought paint".to_string(), "first coat done".to_string()],
            worktree: Some(PathBuf::from("/repo/.worktree/t-7-paint")),
            terminals: vec!["t2q".to_string(), "t3a".to_string()],
            ..bare_task()
        };

        assert_eq!(
            render(&task),
            "Task 7: Paint the fence\n\
             Status:    in_progress\n\
             Parent:    3\n\
             Worktree:  /repo/.worktree/t-7-paint\n\
             Terminals: t2q, t3a\n\
             \n\
             Use green paint.\n\
             \n\
             Two coats.\n\
             \n\
             Notes:\n\
             \x20 1. bought paint\n\
             \x20 2. first coat done\n"
        );
    }

    #[test]
    fn unset_fields_are_left_out() {
        let text = render(&bare_task());

        assert_eq!(text, "Task 7: Paint the fence\nStatus:    todo\n");
        for absent in ["Parent:", "Worktree:", "Terminals:", "Notes:"] {
            assert!(!text.contains(absent), "{absent} in {text:?}");
        }
    }

    #[test]
    fn body_is_verbatim() {
        let body = "# Heading\n\n- one\n  - nested\n\n```\ncode   with  spaces\n```\n";
        let task = Task {
            body: body.to_string(),
            ..bare_task()
        };

        let text = render(&task);
        assert!(text.contains(&format!("\n\n{body}")), "{text:?}");
        assert!(text.ends_with(body));
    }

    #[test]
    fn notes_in_order_with_lines_indented() {
        let task = Task {
            notes: vec![
                "first".to_string(),
                "second line one\nsecond line two".to_string(),
                "third".to_string(),
            ],
            ..bare_task()
        };

        assert!(render(&task).ends_with(
            "\nNotes:\n\
             \x20 1. first\n\
             \x20 2. second line one\n\
             \x20    second line two\n\
             \x20 3. third\n"
        ));
    }
}
