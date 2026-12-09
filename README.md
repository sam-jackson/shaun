# shaun

shaun is a foreman for AI agents. It briefs an agent before work starts and keeps track of the low-level tasks, so you can stay focused on the bigger picture.

It keeps a job sheet of tasks for each of your projects, one per git repository, and is built to work with [herdr](#working-with-herdr).

shaun currently runs Claude as its agent.

## The foreman analogy

- **The client** (you) sets the direction.
- **The foreman** (shaun) briefs the crew and keeps the job sheet.
- **The crew** (the agents) does the work, and asks you directly when unsure.
- **The site** ([herdr](#working-with-herdr)) is where the crew works.

The foreman briefs and tracks. It does not do the work itself, and it does not stand between you and the agent.

## How a job runs

A job runs in two stages, each with its own agent.

**1. Briefing (`shaun brief`).** You describe the task in your own words. shaun adds it to the job sheet and starts a briefing agent. That agent explores the codebase, may ask you a few questions, and writes a specification on the task: the goal, the acceptance criteria and any open questions. It does not do the work.

**2. Working (`shaun start <id>`).** shaun creates a git worktree and branch for the task, and starts a working agent there with the specification as its first message. The agent does the work, records progress as notes on the task, and asks you directly when it needs a decision. When the work is committed, it sets the task to `review` and stops.

You then review the work. To send it back, return the task to `in_progress`. To accept it, run `shaun land <id>`: an agent rebases the task's branch onto the branch checked out in your main checkout, squashes it into one commit, adds that commit to your branch and marks the task `done`.

## Installing

`shaun install` installs both of these; name one to install only that:

- `shaun install claude` installs a Claude skill that teaches any Claude session to use shaun and its job sheet.
- `shaun install herdr` installs shaun's mods and the shaun layout into herdr-app. The layout adds a Tasks sidebar beside the terminals, opened from the Tasks button in the tab bar. It shows the job sheet of the focused terminal's project; click a task to start it, land it, run a tool on it or review its diff.

Each replaces what an earlier install put there.

## Where shaun keeps its data

shaun keeps its data in `~/.local/share/shaun` (or `$XDG_DATA_HOME/shaun`; set `$SHAUN_DATA_DIR` to use another folder):

```
~/.local/share/shaun/
├── templates/                  the agents' prompts: brief.md, work.md, land.md, review.md
└── projects/
    └── <name>-<hash>/          one folder per project, named after its repository
        ├── project.json        the repository's path
        ├── tasks/<id>.json     one file per task
        └── diffs/<id>/<sha>.json   the diff sessions of task <id>, one per commit
```

shaun writes the templates when they are missing and never overwrites them, so you can edit them to change what the agents are told.

## Working with herdr

[herdr](https://github.com/ogulcancelik/herdr) is a terminal multiplexer for AI coding agents. It runs agents in panes and shows whether each one is working, idle or blocked.

- **herdr** runs and watches the agents.
- **shaun** decides what each agent works on and keeps the job sheet.

Together they give you one place to see who is working and one place to see what still needs doing.

### Starting a task

1. Run `shaun install herdr`, then switch herdr-app to the shaun layout.
2. Open a terminal in your project and press Tasks in the tab bar. The Tasks panel shows the project's job sheet.
3. Press New brief in the panel's header, describe the task and submit. A new tab runs the briefing agent: answer its questions there. When it is done, the task shows in the panel as Todo, with its specification.
4. Click the task to open its dialog, read the specification, and press Start. shaun makes the task's worktree, opens a herdr space for it, and runs the working agent in a tab there.
5. The panel shows each task's status (Working, Needs you, Review) and the agents working on it; click an agent to go to it. A done task whose worktree's herdr space is still open is listed at the bottom in a Done panel, with a × beside its status and a Close all button in the panel's top right that close the space. When the task is in Review, open its dialog to review the diff (below) or press Land to accept the work.

### Reviewing a diff

shaun's diff viewer is a herdr mod. When a task is in review, you can comment on its changes in a diff and have the task's agent act on them.

1. Commit the task's work, then press Diff in the task dialog (or run `shaun diff new <id>`).
2. Drag over lines in the diff to comment on them.
3. To discuss a comment first, press "Ask Claude to reply" (`shaun diff review`). Claude answers in the comments but changes no code.
4. To apply the comments, pick claude from the task dialog's Tools (or run `shaun tool <id> claude`) and ask, for example:

   > Apply the comments on the diff.

Claude makes the changes it agrees with, commits them, and replies to each comment.

## Inspiration

shaun borrows from two projects:

- From [Voro](https://github.com/ClachDev/Voro), the idea of writing a specification for an agent before it starts work.
- From [Phabricator](https://www.phacility.com/phabricator/), its task workflow.

## Planned

- **Any agent:** support AI agents other than Claude.
- **Task templates:** reusable specifications that set what each brief contains.
- **A database:** store tasks and diffs in a database instead of JSON files.

## License

shaun is licensed under the Apache License 2.0. See [LICENSE](LICENSE).
