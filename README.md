# shaun

shaun is a foreman for AI agents. It briefs an agent before work starts and keeps track of the low-level tasks, so you can stay focused on the bigger picture.

It keeps a job sheet of tasks for each of your projects, one per git repository, and is built to work with [herdr](#working-with-herdr).

shaun works with any AI agent. It is not tied to a particular model or tool.

## The foreman analogy

- **The client** (you) sets the direction.
- **The foreman** (shaun) briefs the crew and keeps the job sheet.
- **The crew** (the agents) does the work, and asks you directly when unsure.

The foreman briefs and tracks. It does not do the work itself, and it does not stand between you and the agent.

## How a job runs

1. You brief shaun on a new task.
2. An agent receives its brief in its first message.
3. The agent does the work and updates the task through the CLI.
4. If the agent needs a decision, it contacts you directly.

## Installing

`shaun install` installs both of these; name one to install only that:

- `shaun install claude` installs a Claude skill that teaches any Claude session to use shaun and its job sheet.
- `shaun install herdr` installs shaun's mods and layout into herdr-app.

Each replaces what an earlier install put there.

## Working with herdr

[herdr](https://github.com/ogulcancelik/herdr) is a terminal multiplexer for AI coding agents. It runs agents in panes and shows whether each one is working, idle or blocked. If shaun is the foreman, herdr is the site: it is where the crew works.

- **herdr** runs and watches the agents.
- **shaun** decides what each agent works on and keeps the job sheet.

Together they give you one place to see who is working and one place to see what still needs doing.

### Reviewing a diff

shaun's diff viewer is a herdr mod. When a task is in review, you can comment on its changes in a diff and have the task's agent act on them.

1. Commit the task's work, then press Diff in the task dialog (or run `shaun diff new <id>`).
2. Drag over lines in the diff to comment on them.
3. To discuss a comment first, press "Ask Claude to reply" (`shaun diff review`). Claude answers in the comments but changes no code.
4. To apply the comments, pick claude from the task dialog's Tools (or run `shaun tool <id> claude`) and ask, for example:

   > Apply the comments on the diff.

Claude makes the changes it agrees with, commits them, and replies to each comment.

## Planned

- **Task templates:** reusable specifications that set what each brief contains.
- **herdr integration:** connect shaun's tasks to the agents running in herdr.

## Open questions

- Which states can a task be in?
- How far should the herdr integration go? For example, should shaun start agents in herdr panes, or read herdr's agent states to update tasks?

## License

shaun is licensed under the Apache License 2.0. See [LICENSE](LICENSE).
