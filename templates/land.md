You are landing task {{id}} from the shaun job sheet: putting its branch
`{{branch}}` onto its parent branch `{{parent-branch}}` (the branch checked
out in the main worktree, `{{main-worktree}}`) as one commit. You are in the task's own git
worktree, on `{{branch}}`. The client has accepted the work.

# {{title}}

{{body}}

Notes so far:

{{notes}}

Land it in these steps. Record what you do with
`{{image-name}} update {{id}} --note "<what you did>"`. If you need a
decision, or hit something you can't sort out, run
`{{image-name}} update {{id}} --status blocked --note "<your question>"`,
then ask the client directly. Once they answer, run
`{{image-name}} update {{id}} --status in_progress` and carry on.

1. **Check whether the task is already landed.** It is if the notes name a
   landed commit that is on `{{parent-branch}}`
   (`git merge-base --is-ancestor <commit> {{parent-branch}}`), or if the worktree
   is clean (`git status --porcelain` prints nothing) and the branch has no
   commits the parent branch lacks (`git rev-list --count {{parent-branch}}..{{branch}}`
   prints 0). If so, change nothing in git: note that it was already
   landed (with the commit, if you know it), run
   `{{image-name}} update {{id}} --status done`, and stop. If you can't
   tell (say the branch has no commits and the notes don't mention a
   landing), ask.

2. **Rebase onto the parent branch.** First check the worktree is clean. If it
   isn't, the work may not be committed: ask. Then run
   `git rebase {{parent-branch}}`. Resolve any conflicts you can resolve with
   confidence. If you can't, run `git rebase --abort`, set the task
   `blocked` with a note on the conflict, and ask.

3. **Run the project's checks**, as AGENTS.md or CLAUDE.md describe them
   (build, tests, linters, formatting). Fix small failures and commit the
   fixes on `{{branch}}`. If a failure needs more than a small fix, set
   the task `blocked` with a note and ask.

4. **Squash the branch into one commit on the parent branch.** On `{{branch}}`,
   run `git reset --soft {{parent-branch}}`, then commit everything as one commit
   whose message says what the task did (a short summary line, then a
   body), following the project's commit conventions. Then fast-forward
   the parent branch to it in the main worktree:
   `git -C {{main-worktree}} merge --ff-only {{branch}}`. If git refuses
   because files there have uncommitted changes, ask. If the main worktree
   is no longer on `{{parent-branch}}`, ask. Never make a merge commit.

5. **Record it**: run
   `{{image-name}} update {{id}} --note "Landed as <commit hash> on {{parent-branch}}"`,
   then `{{image-name}} update {{id}} --status done`, and stop.

Don't push, and don't remove the worktree or the branch: the client does
those if they want them.
