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

- `src/main.rs`: the clap CLI (`add`, `list`, `show`, `brief`, `start`, `land`, `update`, `tools`, `tool`, `install [herdr|claude]`) and its dispatch. `install` with no target installs both. `update <id>` takes any of `--title`, `--body`, `--note` and `--status`.
- `src/show.rs`: `shaun show <id>`, which prints one task in full: id, title and status; worktree and terminals when set; the body verbatim; then the notes, numbered oldest first. `show <id> --json` prints the task as one JSON object (`JobSheet::get_json`), the same shape as an element of `list --json`. It only reads: it records no terminal.
- `src/task.rs`: `Task`, `NewTask` and `Status`, which are serialised to JSON.
- `src/jobsheet.rs`: `JobSheet<R: TaskRepo>`, which holds the rules for changing tasks (a done task can't be started, and so on). A task's life is `todo` -> `in_progress` <-> `blocked` -> `review` -> `done`, with `review` -> `in_progress` when the client sends the work back. The agent sets `review` when it finishes. `done` is set by the client, or by the landing agent that `shaun land` runs, since running it is the client accepting the work.
- `src/repo/`: the `TaskRepo` trait for storage. `repo/fs` stores tasks as JSON files at `<data dir>/projects/<name>-<hash>/tasks/<id>.json`.
- `src/brief.rs`: `shaun brief`, which adds a `todo` task whose body is the description verbatim (title: its first line, shortened), records the herdr terminal on it, then renders the brief template (`{{id}}`, `{{description}}`, `{{image-name}}`) and runs `claude` in this terminal. The agent writes the specification with `shaun update <id> --title ... --body ...`. A template without `{{id}}` or `{{description}}` is rejected before the task is added.
- `src/start.rs`: `shaun start`, which makes a git worktree under `.worktree/t-<id>-<slug>` (or reuses the one recorded on the task), marks the task in progress, and runs `claude` there. `start <id> --prepare` does all but run `claude`, records no terminal, and prints the worktree's path: the herdr mod's Start button runs it first, then opens the `shaun start` tab in the herdr space whose folder is that worktree, making the space if there is none.
- `src/land.rs`: `shaun land <id>`, which lands a finished task. It refuses a task that is `todo` or `done`, has no recorded worktree, or whose worktree is gone, and refuses when the main worktree has no branch checked out, then records the herdr terminal and runs `claude` in the task's worktree with `templates/land.md` (`{{branch}}`, `{{parent-branch}}` and `{{main-worktree}}` on top of `work.md`'s placeholders). shaun changes nothing else: the agent checks whether the task is already landed (then it only sets `done`), rebases onto the parent branch, runs the checks, squashes the branch into one commit with `reset --soft` and fast-forwards the parent branch to it, notes the commit and sets `done`. It never pushes or removes the worktree or branch. The parent branch is the one checked out in the main worktree (the folder with the repository's `.git` folder). The herdr mod's Land button, shown for a `review` task with a worktree, opens a tab running it in the herdr space for the task's worktree, as Start does.
- `src/tools.rs`: the tools, commands the client runs on a task's work, kept in the hardcoded `TOOLS` list (`git-diff`, a `git diff --merge-base` against the main checkout's current branch, `git-difftool`, the same diff in the configured `git difftool`, `idealite`, `idea`, `bash` and `claude`, each run in the task's worktree, so `.` is the worktree). Adding a tool means adding an entry there: `shaun tools [--json]` lists them, the herdr task dialog's Tools drop-down offers them (opening a tab in the herdr space for the task's worktree, as Start does), and `shaun tool <id> <name>` runs one in the task's worktree, records its herdr terminal on the task (status unchanged), then `exec`s the tool, so the tool replaces shaun (it gets Ctrl-C itself, and its exit is shaun's). A command is an argv list, never a shell line, with the placeholders `{{id}}`, `{{worktree}}`, `{{branch}}`, `{{root}}` and `{{root-branch}}` (the main checkout's current branch).
- `src/diff/`: diff sessions, saved snapshots of a task's changes for shaun's own diff viewer. `mod.rs` has `Session` (id, task, `made_at` in ms, parent branch, merge-base, HEAD, worktree, and the diff as git's own text), `create` and `view` (the session with its diff parsed). `store.rs` is `FsDiffStore`, one JSON file per session at `<data dir>/projects/<name>-<hash>/diffs/<task id>/<session id>.json` next to `tasks/`; ids are 8 random lowercase alphanumerics, regenerated while any session of the project has them (kept simple like `FsRepo`: no locking). `parse.rs` reads `git diff --no-prefix` into files (path, old path, status, +/- counts, binary) and hunks of tagged lines (context, added, removed, with old and new numbers). `shaun diff new <id> [--json]` runs `git diff --merge-base <parent>` in the task's worktree (the `git-diff` tool's diff: committed and uncommitted changes, no untracked files; `<parent>` is the main checkout's branch), refusing like `tool` a task with no or a gone worktree, and a main checkout with no branch; it records no terminal and leaves the status alone. `diff list <id> [--json]` lists newest first. `diff show <session> [--json]` prints the stored text, or the parsed JSON (`id`, `task`, `task_title`, `made_at`, `parent_branch`, `merge_base`, `head`, `worktree`, `files`) the mod reads. A session is a snapshot: a newer view is a new session.
- `src/templates.rs` and `templates/*.md`: the agent prompts. They are built into the binary and copied to `<data dir>/templates/` when missing. A file that is already there is never overwritten. `render_task` fills in a task's placeholders, for `start` and `land`.
- `src/agent.rs`: runs `claude` in a folder, with the model from `$CLAUDE_WORK_AGENT`.
- `src/git.rs`: runs git, returning its output (`git` trimmed, `git_raw` exactly, for diffs).
- `src/testing.rs`: helpers for tests (a temporary repository, a job sheet).
- `src/herdr.rs`: reads `$HC_TERMINAL_ID`, the herdr terminal shaun runs in. `add`, `brief`, `start`, `land` and `tool` record it on the task's `terminals` list. It also holds `shaun install herdr`, which copies the mods and layout in `herdr/` (built into the binary) into herdr-app's home, writing over any already there (files of the user's own in a mod folder are left). A new file under `herdr/` must be added to `PIECES`, and a test checks that it is.
- `herdr/mods/shaun-diff/`: the diff viewer mod, opened as a tab with `tab.new {space, name, mod: "shaun-diff", props: { session, project, command }}`. It runs `shaun diff show <session> --json` once and draws a header with a Files button (shows or hides a pane listing the changed files; a click opens that file and scrolls to it, with Expand all and Collapse all), then a section per file, collapsed by default (click its header to toggle), whose hunks are side by side (old left, new right). `rows.js` is the pure pairing of unified lines into rows (removed and added lines of a run pair row by row, the shorter side padded), tested by `herdr-tests/rows.test.js` with `node --test`; a Rust test in `herdr.rs` runs it when node is installed. The task dialog's **Diff** button (`herdr/mods/shaun/diff.js`, shown like Tools) runs `shaun diff new <id> --json`, opens the tab named `diff <id>` in the worktree's space (`openModInWorktree`: a new space gets the tab beside its first terminal, since `space.new` can't show a mod), and closes the dialog; a failure shows in the dialog and opens nothing. The Tools list is unchanged.
- `src/install.rs`: what `shaun install <target>` did (`Installed`: added or replaced), printing it, and writing a file with its folders.
- `src/claude.rs` and `skill/SKILL.md`: `shaun install claude`, which writes the shaun skill (built into the binary) to `$CLAUDE_CONFIG_DIR/skills/shaun/SKILL.md`, else `~/.claude/skills/shaun/SKILL.md`, replacing any already there. The skill teaches a Claude session to use shaun, with the literal name `shaun` (it isn't rendered like the templates). A test checks it mentions every subcommand clap defines as `` `shaun <name> ``, so a new or renamed subcommand must be added to it.
- `src/data_dir.rs`: the data folder, which is `$SHAUN_DATA_DIR`, else `$XDG_DATA_HOME/shaun`, else `~/.local/share/shaun`.

The project is the root of the git repository. Linked worktrees resolve to their main repository (`git rev-parse --git-common-dir`), so an agent in `.worktree/...` uses the same job sheet.

## Environment variables

- `SHAUN_DATA_DIR`: overrides the data folder.
- `USE_BUILTIN_TEMPLATES`: when set, uses the built-in templates and leaves the data folder alone.
- `SHAUN_IMAGE_NAME`: the executable name that templates tell the agent to run (`{{image-name}}`).
- `HC_TERMINAL_ID`: set by herdr. When it is set and not empty, `add`, `brief`, `start`, `land` and `tool` record the terminal on the task.
- `HERDR_APP_HOME`: herdr-app's home folder, where `install herdr` writes (default `~/.config/herdr-app`).
- `CLAUDE_CONFIG_DIR`: Claude's config folder, where `install claude` writes (default `~/.claude`).
- `CLAUDE_BRIEF_AGENT` and `CLAUDE_WORK_AGENT`: the model for `brief`, and for `start` and `land`.

## Conventions

- **Rebase, then squash-merge.** To merge a branch into `trunk`, first rebase it onto `trunk`, then squash it into a single commit. Never make a merge commit, so that `trunk` stays linear.
