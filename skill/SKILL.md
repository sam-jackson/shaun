---
name: shaun
description: Use the shaun CLI, a foreman for AI agents that keeps a job sheet of tasks per git repository. Use when the user mentions shaun, the job sheet, or its tasks (adding, listing, showing, briefing, starting, landing or updating a task, or reporting progress on one).
---

# shaun

shaun is a foreman for AI agents. The roles:

- **The client** (the user) sets the direction and accepts the work.
- **The foreman** (shaun) briefs agents and keeps the job sheet.
- **The crew** (agents such as you) does the work, and asks the client directly when unsure.

The job sheet is a list of tasks. Tasks belong to the project, which is the
git repository shaun is run in. A linked worktree (such as a task's
`.worktree/t-<id>-<slug>`) uses its main repository's job sheet, so every
command works the same from any worktree of the repository.

## Statuses

`todo` -> `in_progress` <-> `blocked` -> `review` -> `done`, and
`review` -> `in_progress` when the client sends the work back.

- `todo`: not started yet.
- `in_progress`: an agent is working on it.
- `blocked`: waiting on a decision or another task.
- `review`: the agent has finished and committed; waiting for the client.
- `done`: accepted. Final: a done task can't be started again.

An agent sets `review` when it finishes. **Never set `done`**: only the client
does, or the landing agent that `shaun land` runs.

## Commands

Reading and changing the job sheet (safe for you to run):

- `shaun add "<title>" --body "<specification>"`: add a fully specified `todo` task.
- `shaun list [--json]`: list the tasks (id, status, title).
- `shaun show <id> [--json]`: one task in full: title, status, worktree, terminals, body, notes.
- `shaun update <id> [--title T] [--body B] [--note N] [--status S]`: change a task. At least one flag; `S` is one of `todo`, `in_progress`, `blocked`, `review`, `done`. `--note` adds a note; the others replace.
- `shaun tools [--json]`: list the tools `shaun tool` can run (e.g. `git-diff`, `bash`, `claude`).
- `shaun diff new <id> [--json]`: make a diff session of a task's committed changes against its merge base with the main checkout's branch, and print its id, which is the worktree's HEAD commit (shown abbreviated; any unique prefix of 4 or more characters works wherever a `<session>` is taken, `--json` gives the full SHA). Needs a started task whose work is committed: a worktree with uncommitted changes to tracked files, or with nothing committed yet, is refused. Running it again on the same commit returns the session already made, comments and all, and says so. `shaun diff list <id> [--json]` lists a task's sessions, newest first; `shaun diff show <session> [--json]` prints one (the diff text, or the parsed files and hunks). The client views a session in herdr, from the task dialog's Diff button, and can drag over lines to comment on them. The comment commands are under `shaun diff comment`: `shaun diff comment list <session> [--unanswered] [--json]` lists the conversations (each with its file, side and lines, the comment id to reply to, the lines with two either side, and its comments oldest first; `--unanswered` keeps those whose last comment is by the user; `--json` prints their comments as a flat array), `shaun diff comment add <session> --file <path> --side old|new --start N --end N --text <text> [--json]` adds a comment as the user (the lines must be in the file's hunks on that side), `shaun diff comment reply <session> <comment-id> --text <text> [--author user|agent] [--json]` answers one (default author `agent`; the reply is on the same lines, with `reply_to` the thread's first comment), and `shaun diff comment delete <session> <comment-id>` deletes one and its replies. `diff show --json` also lists the session's `comments`. `shaun diff review <session>` (the client's "Ask Claude to reply" button runs it) starts a read-only, unattended Claude that replies to every conversation whose last comment is by the user; it only reads and replies.
- `shaun start <id> --prepare [--worktree <path>]`: make (or reuse) the task's git worktree, mark it `in_progress`, and print the worktree's path, without running an agent.

To read tasks, use `shaun list --json` and `shaun show <id> --json` (a task is
a JSON object; `list --json` gives an array of them) rather than parsing the
text output.

Interactive commands: these run a program (`claude`, or a tool) in the
current terminal and wait for it, so **don't run them yourself**. Tell the
client the command to run instead:

- `shaun brief "<description>"`: add a `todo` task with the description as its body, then run `claude` to ask questions and write its specification.
- `shaun start <id> [--worktree <path>]`: make or reuse the task's worktree (default `.worktree/t-<id>-<slug>`), mark it `in_progress`, and run `claude` there on the task. Fails on a `done` task.
- `shaun land <id>`: run `claude` in the task's worktree to rebase its branch onto the main worktree's branch, squash it into one commit there, and mark the task `done`. Needs a task that was started and is not `todo` or `done`.
- `shaun tool <id> <name>`: run a tool (see `shaun tools`) in the task's worktree.

Setup (run once, outside any project):

- `shaun install`: run both installs below.
- `shaun install herdr`: install shaun's herdr-app mods and layout into `$HERDR_APP_HOME` (default `~/.config/herdr-app`), replacing any already there.
- `shaun install claude`: install this skill into `~/.claude/skills/shaun/` (or `$CLAUDE_CONFIG_DIR/skills/shaun/`), replacing any already there.

## Working on a task

When you are working on a task (say task 12):

- Record progress: `shaun update 12 --note "<what you did>"`.
- Need a decision: `shaun update 12 --status blocked --note "<your question>"`, then ask the client directly. Once answered: `shaun update 12 --status in_progress`, and carry on.
- Found more work: `shaun add "<title>" --body "<specification>"`.
- Finished and committed: `shaun update 12 --status review`, then stop.

## Applying diff comments

The client may ask you to apply the comments on the diff, without naming a
session. A session's id is the worktree's HEAD commit, so the session is the
one for your HEAD: `git rev-parse HEAD` gives its id (say `a1b2c3d`, of task
12), and `shaun diff list 12` shows it, newest first. If the client names a
session, use that one. Then:

- Read the conversations: `shaun diff comment list a1b2c3d` (or `--json`, or `shaun diff show a1b2c3d --json`). If there is no session for your HEAD, tell the client rather than making one. The line numbers are the snapshot's: `new` lines are in the session's commit, `old` lines in its merge base. The worktree may have moved on since, so find the code by its content.
- Apply the comments you judge relevant. You decide: a comment that is a question, or that you disagree with, needs no code change. Make the edits in the task's worktree and commit them.
- Reply to each conversation you acted on, or chose not to act on: `shaun diff comment reply a1b2c3d <comment-id> --text "<what you changed, or why not>"`.
- Record progress: `shaun update 12 --note "<what you did>"`.

`shaun diff review` only replies. It is read-only and never edits anything.

## Environment variables

- `SHAUN_DATA_DIR`: where the job sheets and templates are kept (default `$XDG_DATA_HOME/shaun`, else `~/.local/share/shaun`).
- `CLAUDE_BRIEF_AGENT`: the model `shaun brief` runs `claude` with (e.g. `opus`).
- `CLAUDE_WORK_AGENT`: the model `shaun start` and `shaun land` run `claude` with.
