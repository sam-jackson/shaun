import { div, svg } from "gpui-kit";
import { v_flex, h_flex, TextView } from "gpui-base";
import { closeOverlay, exec, home, openOverlay, props } from "herdr";

// The Tasks panel's list and a task's dialog: the project's job sheet, read
// with `shaun list --json`. Read-only: shaun changes the job sheet, this
// shows it.

// How each task status shows: its label, and the theme colour of its dot.
// Where a task status matches an agent status, it uses herdr's label and
// colour for that agent status ("Needs you" for blocked).
const TASK_STATUS = {
  todo: { label: "Todo", color: "idle" },
  in_progress: { label: "Working", color: "working" },
  blocked: { label: "Needs you", color: "blocked" },
  done: { label: "Done", color: "done" },
};

/**
 * Runs `<command> <args...> list --json` in the project's folder.
 * Resolves with `{ tasks }`, or `{ error }`: a message to show in place of
 * the list. Never rejects.
 */
export async function loadTasks({ command, args }, project) {
  let result;
  try {
    result = await exec(command, [...args, "list", "--json"], {
      cwd: project.folder,
      on: project.machine,
      timeout: 10000,
    });
  } catch (e) {
    return { error: `Couldn't run ${command}: ${e?.message ?? e}` };
  }
  if (result.code !== 0) {
    const why = result.stderr.trim() || `shaun list --json failed (exit code ${result.code})`;
    return { error: `Couldn't read the job sheet. ${why}` };
  }
  try {
    const tasks = JSON.parse(result.stdout);
    if (!Array.isArray(tasks)) throw new Error("not a list of tasks");
    return { tasks };
  } catch (e) {
    return { error: `Couldn't read shaun's task list: ${e.message}` };
  }
}

// The order open tasks show in: what needs you first, then what's under
// way, then what's still to do. Any other status comes last.
const STATUS_ORDER = { blocked: 0, in_progress: 1, todo: 2 };

/**
 * The tasks the panel shows: every task that isn't done, flat, by status
 * (STATUS_ORDER), then by id. Sub-tasks list like any other task, for now.
 */
export function openTasks(tasks) {
  const rank = (task) => STATUS_ORDER[task.status] ?? Object.keys(STATUS_ORDER).length;
  return tasks
    .filter((task) => task.status !== "done")
    .sort((a, b) => rank(a) - rank(b) || a.id - b.id);
}

/**
 * The list of tasks, or a message in its place. `state` is `{ tasks, error }`:
 * `tasks` is null until the first load, and `error` is the last load's
 * message, shown above any tasks.
 */
export function taskList(t, { tasks, error }) {
  const rows = tasks ? openTasks(tasks) : [];

  return v_flex().id("task-list").flex_1().min_h(0).p(8).gap(2).overflow_y_scrollbar()
    .when(error !== null, (el) => el.child(
      div().p(8).mb(4).rounded(6).bg(t.raised).text_color(t.blocked).child(error)))
    .when(tasks === null && error === null, (el) =>
      el.child(div().p(4).text_color(t.dim).child("Loading tasks…")))
    .when(tasks !== null && rows.length === 0, (el) =>
      el.child(div().p(4).text_color(t.dim).child(tasks.length === 0 ? "No tasks yet." : "No open tasks.")))
    .children(rows.map((task) => taskRow(t, task)));
}

function statusOf(task) {
  return TASK_STATUS[task.status] ?? { label: String(task.status), color: "unknown" };
}

function statusBadge(t, task) {
  const status = statusOf(task);
  return h_flex().gap(6).items_center().flex_none()
    .child(div().size(8).rounded_full().bg(t[status.color] ?? t.dim))
    .child(div().text_size(11.5).text_color(t.muted).child(status.label));
}

function taskRow(t, task) {
  return h_flex().id(`task-${task.id}`).px(8).py(6).gap(10).items_center().rounded(6)
    .cursor_pointer().hover((s) => s.bg(t.hover))
    .on_click(() => openTask(task))
    .child(div().min_w(24).flex_none().text_color(t.dim).child(String(task.id)))
    .child(div().flex_1().min_w(0).truncate().child(task.title))
    .child(statusBadge(t, task));
}

// Show a task in a dialog: this mod again, given the task to show.
function openTask(task) {
  openOverlay({ mod: "shaun", kind: "dialog", width: 640, height: 0.8, props: { task } });
}

/**
 * The dialog for one task: its title, status, where it sits, its full text
 * and its notes. Read-only, like the rest. Esc or the close button shuts it.
 */
export function taskDetails(t, task) {
  const facts = [
    task.parent != null ? `Sub-task of ${task.parent}` : null,
    task.worktree ? `Worktree ${tilde(task.worktree)}` : null,
  ].filter(Boolean);
  const notes = task.notes ?? [];

  return v_flex().id("task-details").size_full().min_h(0).bg(t.popover).text_color(t.foreground).text_size(13)
    .child(
      h_flex().flex_none().px(18).pt(16).pb(12).gap(10).items_start()
        .border_b_1().border_color(t.border)
        .child(div().flex_none().text_size(15).text_color(t.dim).child(String(task.id)))
        .child(
          v_flex().flex_1().min_w(0).gap(6)
            .child(div().text_size(15).font_semibold().child(task.title))
            .child(h_flex().gap(12).items_center().flex_wrap()
              .child(statusBadge(t, task))
              .children(facts.map((fact) => div().text_size(11.5).text_color(t.dim).child(fact)))))
        .child(
          div().id("task-close").flex_none().p(4).rounded(6).cursor_pointer()
            .text_color(t.dim).hover((s) => s.bg(t.hover).text_color(t.foreground))
            .on_click(() => closeOverlay(props().overlay))
            .child(svg("mods/pane/close.svg").size(14))))
    .child(
      v_flex().id("task-text").flex_1().min_h(0).px(18).py(14).gap(14).overflow_y_scrollbar()
        .child(markdown(t, "task-body", task.body, "No description."))
        .when(notes.length > 0, (el) => el.child(
          v_flex().gap(8)
            .child(div().text_size(11.5).font_semibold().text_color(t.muted).child("Notes"))
            .children(notes.map((note, i) => h_flex().id(`note-${i}`).gap(8).items_start()
              .child(div().flex_none().text_color(t.dim).child("•"))
              .child(div().flex_1().min_w(0).child(markdown(t, `note-text-${i}`, note, ""))))))));
}

// Text rendered as Markdown, as task bodies and notes are written, and
// selectable for copying. HTML in it shows as text rather than rendering.
function markdown(t, id, text, empty) {
  if (!text || !text.trim()) return div().text_color(t.dim).child(empty);
  return TextView.markdown(id, text).raw_html(false).selectable(true);
}

// A path as herdr's headers show it, with the home folder as "~".
export function tilde(path) {
  if (!path) return "";
  const h = home();
  return path === h ? "~" : path.startsWith(h + "/") ? "~" + path.slice(h.length) : path;
}
