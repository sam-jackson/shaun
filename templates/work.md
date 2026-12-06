You are working on task {{id}} from the shaun job sheet. You are in the
task's own git worktree, on its own branch.

# {{title}}

{{body}}

Notes so far:

{{notes}}

Do the work described above. While you work:

- Record progress with `{{image-name}} update {{id}} --note "<what you did>"`.
- If you find more work, add it as a sub-task with
  `{{image-name}} add "<title>" --body "<specification>" --parent {{id}}`.
- If you need a decision, run
  `{{image-name}} update {{id}} --status blocked --note "<your question>"`,
  then ask the client directly. Once they answer, run
  `{{image-name}} update {{id}} --status in_progress` and carry on.

When the work is finished and committed, run
`{{image-name}} update {{id}} --status review`, then stop. Don't set `done`:
the client does that once they have accepted the work.
