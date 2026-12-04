# shaun

shaun is a foreman for AI agents. It briefs an agent before work starts and keeps track of the low-level tasks, so you can stay focused on the bigger picture.

shaun works with any AI agent. It is not tied to a particular model or tool.

## The foreman analogy

| On a building site | In shaun |
| --- | --- |
| The client sets the goal | You set the direction |
| The foreman briefs the crew | shaun gives the agent its context |
| The foreman keeps the job sheet | shaun holds and tracks the tasks |
| The crew does the work | The agent carries out each task |
| The crew asks the client when unsure | The agent contacts you directly |

The foreman briefs and tracks. It does not do the work itself, and it does not stand between you and the agent.

## How a job runs

1. You add tasks to the job sheet.
2. An agent fetches its brief with the shaun CLI.
3. The agent does the work and updates the task through the CLI.
4. If the agent finds more work along the way, it adds sub-tasks.
5. If the agent needs a decision, it contacts you directly.

## Working with herdr

[herdr](https://github.com/ogulcancelik/herdr) is a terminal multiplexer for AI coding agents. It runs agents in panes and shows whether each one is working, idle or blocked. If shaun is the foreman, herdr is the site: it is where the crew works.

- **herdr** runs and watches the agents.
- **shaun** decides what each agent works on and keeps the job sheet.

Together they give you one place to see who is working and one place to see what still needs doing.

## Planned

- **Task templates:** reusable specifications that set what each brief contains.
- **herdr integration:** connect shaun's tasks to the agents running in herdr.

## Open questions

- Which states can a task be in?
- How far should the herdr integration go? For example, should shaun start agents in herdr panes, or read herdr's agent states to update tasks?
