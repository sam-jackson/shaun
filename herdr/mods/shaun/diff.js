import { Button } from "gpui-base";
import { div } from "gpui-kit";
import { closeOverlay, exec } from "herdr";
import { openModInWorktree, shortName } from "./worktree.js";

// The task dialog's Diff button: snapshot the task's changes as a diff
// session (`shaun diff new <id> --json`), then show it in a shaun-diff mod
// tab in the herdr space for the task's worktree, and close the dialog.
// A session is the worktree's HEAD commit, so pressing Diff again on an
// unchanged worktree opens the same session, comments and all, and a
// worktree with uncommitted changes is refused (the message shows in the
// dialog). shaun alone knows what a diff is; see
// mods/shaun-diff for how one is drawn.

// Whether the dialog shows Diff: the same as Tools. A task with a worktree,
// once the panel has read the project and the command, and not for a
// project on another machine, where a tab opened here would not run.
export function canDiff(task, project, command) {
  return Boolean(task.worktree) && project != null && command != null && project.machine === null;
}

/**
 * The Diff button. `state` is the dialog's `{ busy, error }`, which the
 * dialog shows, and which a redraw (`cx.notify()`) brings up to date.
 */
export function diffButton(t, task, project, command, overlay, state) {
  return Button.new("task-diff").flex_none().h(28).px(12).flex().items_center().justify_center()
    .rounded(6).text_size(12.5).cursor_pointer()
    .bg(t.solid).text_color(t.solid_foreground).hover((s) => s.opacity(0.88))
    .on_click((_e, cx) => {
      cx.spawn(async (cx) => diffTask(task, project, command, overlay, state, () => cx.notify()));
    })
    .child(div().child(state.busy ? "Diffing…" : "Diff"));
}

async function diffTask(task, project, command, overlay, state, notify) {
  if (state.busy) return;
  state.busy = true;
  state.error = null;
  notify();
  try {
    const { session, error } = await makeSession(task, project, command);
    if (error) {
      state.error = error;
      return;
    }
    openModInWorktree(task.worktree, "shaun-diff", { session: session.id, project, command },
      shortName(`diff ${task.id}`));
    closeOverlay(overlay);
  } finally {
    state.busy = false;
    notify();
  }
}

/**
 * Runs `<command> <args...> diff new <id> --json` in the project. Resolves
 * with `{ session }` (its JSON) or `{ error }`: a message to show. Never
 * rejects.
 */
async function makeSession(task, { folder, machine }, { command, args }) {
  let result;
  try {
    result = await exec(command, [...args, "diff", "new", String(task.id), "--json"], {
      cwd: folder,
      on: machine,
      timeout: 60000,
    });
  } catch (e) {
    return { error: `Couldn't run ${command}: ${e?.message ?? e}` };
  }
  if (result.code !== 0) {
    return { error: result.stderr.trim() || `shaun diff new failed (exit code ${result.code})` };
  }
  try {
    const session = JSON.parse(result.stdout);
    if (typeof session?.id !== "string") throw new Error("no session id");
    return { session };
  } catch (e) {
    return { error: `Couldn't read the new session: ${e.message}` };
  }
}
