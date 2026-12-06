# AGENTS.md

shaun is a Rust CLI, a "foreman for AI agents". It briefs agents on tasks and keeps a job sheet of tasks per project. See `README.md` for the idea behind it.

## Commands

```sh
cargo build
cargo test                 # unit tests live in each module's `mod tests`
cargo clippy --all-targets
cargo fmt
```

To try the CLI without touching your real data or templates:

```sh
SHAUN_DATA_DIR=/tmp/shaun-dev USE_BUILTIN_TEMPLATES=1 cargo run -- list
```

## Layout

- `src/main.rs`: the clap CLI (`add`, `list`, `show`, `brief`, `start`, `update`, `herdr install`) and its dispatch. `update <id>` takes any of `--title`, `--body`, `--note` and `--status`.
- `src/show.rs`: `shaun show <id>`, which prints one task in full: id, title and status; parent, worktree and terminals when set; the body verbatim; then the notes, numbered oldest first. `show <id> --json` prints the task as one JSON object (`JobSheet::get_json`), the same shape as an element of `list --json`. It only reads: it records no terminal.
- `src/task.rs`: `Task`, `NewTask` and `Status`, which are serialised to JSON.
- `src/jobsheet.rs`: `JobSheet<R: TaskRepo>`, which holds the rules for changing tasks (a parent must exist, a done task can't be started, and so on). A task's life is `todo` -> `in_progress` <-> `blocked` -> `review` -> `done`, with `review` -> `in_progress` when the client sends the work back. The agent sets `review` when it finishes; only the client sets `done`.
- `src/repo/`: the `TaskRepo` trait for storage. `repo/fs` stores tasks as JSON files at `<data dir>/projects/<name>-<hash>/tasks/<id>.json`.
- `src/brief.rs`: `shaun brief`, which adds a `todo` task whose body is the description verbatim (title: its first line, shortened), records the herdr terminal on it, then renders the brief template (`{{id}}`, `{{description}}`, `{{image-name}}`) and runs `claude` in this terminal. The agent writes the specification with `shaun update <id> --title ... --body ...`. A template without `{{id}}` or `{{description}}` is rejected before the task is added.
- `src/start.rs`: `shaun start`, which makes a git worktree under `.worktree/t-<id>-<slug>` (or reuses the one recorded on the task), marks the task in progress, and runs `claude` there. `start <id> --prepare` does all but run `claude`, records no terminal, and prints the worktree's path: the herdr mod's Start button runs it first, then opens the `shaun start` tab in the herdr space whose folder is that worktree, making the space if there is none.
- `src/templates.rs` and `templates/*.md`: the agent prompts. They are built into the binary and copied to `<data dir>/templates/` when missing. A file that is already there is never overwritten.
- `src/herdr.rs`: reads `$HC_TERMINAL_ID`, the herdr terminal shaun runs in. `add`, `brief` and `start` record it on the task's `terminals` list. It also holds `shaun herdr install`, which copies the mods and layout in `herdr/` (built into the binary) into herdr-app's home. A mod or layout already there is kept unless `--force` is passed. A new file under `herdr/` must be added to `PIECES`, and a test checks that it is.
- `src/data_dir.rs`: the data folder, which is `$SHAUN_DATA_DIR`, else `$XDG_DATA_HOME/shaun`, else `~/.local/share/shaun`.

The project is the root of the git repository. Linked worktrees resolve to their main repository (`git rev-parse --git-common-dir`), so an agent in `.worktree/...` uses the same job sheet.

## Environment variables

- `SHAUN_DATA_DIR`: overrides the data folder.
- `USE_BUILTIN_TEMPLATES`: when set, uses the built-in templates and leaves the data folder alone.
- `SHAUN_IMAGE_NAME`: the executable name that templates tell the agent to run (`{{image-name}}`).
- `HC_TERMINAL_ID`: set by herdr. When it is set and not empty, `add`, `brief` and `start` record the terminal on the task.
- `HERDR_APP_HOME`: herdr-app's home folder, where `herdr install` writes (default `~/.config/herdr-app`).
- `CLAUDE_BRIEF_AGENT` and `CLAUDE_WORK_AGENT`: the model for `brief` and `start`.

## Conventions

- **Rebase, then squash-merge.** To merge a branch into `trunk`, first rebase it onto `trunk`, then squash it into a single commit. Never make a merge commit, so that `trunk` stays linear.
