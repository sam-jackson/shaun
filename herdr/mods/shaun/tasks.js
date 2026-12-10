import { div, image, svg } from "gpui-kit";
import { Button, v_flex, h_flex, TextView } from "gpui-base";
import { agents, closeOverlay, exec, home, notify, openOverlay, panes, run, spaces, terminals } from "herdr";
import { clean, label } from "./label.js";
import { canDiff, diffButton } from "./diff.js";
import { canUseTools, toolsMenu } from "./tools.js";
import { currentFirst } from "./match.js";
import { dismiss, openInWorktree, worktreeSpace } from "./worktree.js";

// The Tasks panel's list and a task's dialog: the project's job sheet, read
// with `shaun list --json`. The mod never writes the job sheet: shaun does.
// The dialog's Start button gets the task's worktree ready with
// `shaun start <id> --prepare`, then opens a tab running `shaun start <id>`
// in the herdr space for that worktree, making the space if there is none.
// Its Land button, for a task in review, opens a tab running
// `shaun land <id>`, whose agent puts the task's branch onto its parent branch.
// Its Tools drop-down (see tools.js) runs a tool on the task's work.
//
// In a task's worktree space, that task's row is highlighted, and first in
// the list if the task is open (see currentFirst in match.js and taskRow).
// A done one is highlighted in the Done panel, where it is.
//
// Done tasks whose worktree still has an open herdr space are listed after
// the open tasks, in a Done panel with a Close all button; each also has a ×
// beside its status that closes its space (see leftoverTasks, donePanel and
// closeButton).
//
// Under each task are the herdr agents and tools dispatched to it that
// herdr can still find: shaun records the terminal of each (`terminals` on
// the task) when it adds or starts the task or runs a tool on it, and herdr
// says which of those are live.
// Their lines come from herdr's live state on each render, not the poll,
// and look like rows of herdr's Agents list: the program's icon, the name,
// how long since the agent's state last changed, and herdr's status icon.

// How each task status shows: its label, and the theme colour of its dot.
// Where a task status matches an agent status, it uses herdr's label and
// colour for that agent status ("Needs you" for blocked).
const TASK_STATUS = {
  todo: { label: "Todo", color: "idle" },
  in_progress: { label: "Working", color: "working" },
  blocked: { label: "Needs you", color: "blocked" },
  review: { label: "Review", color: "blocked" },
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

// The order open tasks show in: what needs you first (blocked, and review
// as the client's to accept), then what's under way, then what's still to
// do. Any other status comes last.
const STATUS_ORDER = { blocked: 0, review: 0, in_progress: 1, todo: 2 };

/**
 * The tasks the panel shows: every task that isn't done, flat, by status
 * (STATUS_ORDER), then by id.
 */
export function openTasks(tasks) {
  const rank = (task) => STATUS_ORDER[task.status] ?? Object.keys(STATUS_ORDER).length;
  return tasks
    .filter((task) => task.status !== "done")
    .sort((a, b) => rank(a) - rank(b) || a.id - b.id);
}

/**
 * The done tasks the panel lists after the open ones, by id: those with a
 * worktree whose space is open on this computer (so none for a project on
 * another machine). Each is `{ task, space }`. The spaces come from herdr's
 * live state, so a closed space drops its task at the next render.
 */
export function leftoverTasks(tasks, project) {
  if (project?.machine != null) return [];
  const open = spaces();
  return tasks
    .filter((task) => task.status === "done" && task.worktree)
    .sort((a, b) => a.id - b.id)
    .flatMap((task) => {
      const space = worktreeSpace(open, task.worktree);
      return space ? [{ task, space }] : [];
    });
}

/**
 * The list of tasks, or a message in its place. `state` is `{ tasks, error }`:
 * `tasks` is null until the first load, and `error` is the last load's
 * message, shown above any tasks. `current` is the panel's current task (see
 * currentTask in match.js), or null: its row is highlighted and, if open, first. `tools` is what loadTools gave, or null
 * until it has, for the dialog a task opens.
 */
export function taskList(t, { tasks, error, project, command, tools, current = null }) {
  const rows = tasks ? currentFirst(openTasks(tasks), current) : [];
  const leftovers = tasks ? leftoverTasks(tasks, project) : [];

  return v_flex().id("task-list").flex_1().min_h(0).p(8).gap(2).overflow_y_scrollbar()
    .when(error !== null, (el) => el.child(
      div().p(8).mb(4).rounded(6).bg(t.raised).text_color(t.blocked).child(error)))
    .when(tasks === null && error === null, (el) =>
      el.child(div().p(4).text_color(t.dim).child("Loading tasks…")))
    .when(tasks !== null && rows.length === 0 && leftovers.length === 0, (el) =>
      el.child(div().p(4).text_color(t.dim).child(tasks.length === 0 ? "No tasks yet." : "No open tasks.")))
    .children(rows.map((task) => taskRow(t, task, project, command, tools, null, task.id === current?.id)))
    .when(leftovers.length > 0, (el) => el.child(donePanel(t, leftovers, project, command, tools, current)));
}

// The panel of done tasks whose space is still open: a grey-bordered box,
// headed "Done" with a Close all button at its right that closes every one
// of those spaces (herdr asks first for each with programs running).
function donePanel(t, leftovers, project, command, tools, current) {
  return v_flex().id("done-panel").flex_none().mt(8).rounded(8).border_1().border_color(t.border)
    .child(h_flex().px(10).py(6).gap(8).items_center()
      .child(div().flex_1().text_size(11.5).font_semibold().text_color(t.muted).child("Done"))
      .child(Button.new("done-close-all").flex_none().h(24).px(10).flex().items_center().justify_center()
        .rounded(6).text_size(11.5).cursor_pointer().border_1().border_color(t.border)
        .bg(t.raised).text_color(t.foreground).hover((s) => s.bg(t.hover))
        .on_click(() => { for (const { space } of leftovers) run("space.close", { id: space.id }); })
        .child(div().child("Close all"))))
    .child(v_flex().p(4).gap(2)
      .children(leftovers.map(({ task, space }) => taskRow(t, task, project, command, tools, space, task.id === current?.id))));
}

// The herdr agent statuses a line shows an icon for (see agentStatusIcon).
const AGENT_STATUS = new Set(["working", "blocked", "done", "idle"]);

/**
 * The live herdr terminals recorded on a task, in recorded order, as
 * `{ address, program, name, status, since, agent, pane }`. `since` is
 * herdr's epoch ms when the agent's state last changed, or null when herdr
 * doesn't say or the terminal isn't an agent. `machine` is the
 * project's machine (null for this computer): a task there records bare
 * IDs such as "t7", which herdr names "<machine>/t7". A terminal herdr
 * doesn't list as live (it ended, or is unknown) is left out.
 */
export function liveAgents(task, machine) {
  const ids = Array.isArray(task.terminals) ? task.terminals : [];
  if (ids.length === 0) return [];
  const live = new Map(terminals().filter((t) => t.state === "live").map((t) => [t.address, t]));
  const listed = new Map(agents().map((a) => [a.address, a]));
  const paneOf = new Map(panes().filter((p) => p.terminal).map((p) => [p.terminal, p]));
  const tabs = new Map(spaces().flatMap((s) => s.tabs).map((t) => [t.id, t]));

  const seen = new Set();
  return ids.flatMap((id) => {
    const address = machine && !String(id).includes("/") ? `${machine}/${id}` : String(id);
    const term = live.get(address);
    if (!term || seen.has(address)) return [];
    seen.add(address);
    const agent = listed.get(address);
    const pane = paneOf.get(address);
    const tab = pane ? tabs.get(pane.tab) : null;
    const raw = agent?.status ?? term.status ?? null;
    // A terminal's raw "error" needs the person, as herdr's Agents list has it.
    const status = raw === "error" ? "blocked" : raw;
    return [{
      address,
      program: agent?.program ?? term.program ?? null,
      // Named as the tab bar names its tab, with this terminal as the lead.
      name: tab ? label(tab, pane)
        : clean(agent?.title) || agent?.program?.name || term.program?.name || address,
      status: AGENT_STATUS.has(status) ? status : null,
      since: typeof agent?.since === "number" ? agent.since : null,
      agent: Boolean(agent),
      pane: Boolean(agent) || Boolean(pane),
    }];
  });
}

// Go to an agent: focus it, giving it a pane first if it has none (one run
// in the background, say). A live terminal that isn't an agent (its agent
// has exited) gets its pane focused.
function focusAgent(a) {
  if (!a.pane) run("terminal.keep", { terminal: a.address });
  else if (a.agent) run("agent.focus", { terminal: a.address });
  else run("pane.focus", { terminal: a.address });
}

// One agent's line, like a row of herdr's Agents list: its program's icon,
// its name, the time since its state last changed, and herdr's status icon.
// `compact` shows a blocked agent as herdr's "!" square rather than its
// "Needs you" pill.
function agentLine(t, id, a, compact, onClick) {
  const program = a.program;
  const icon = agentStatusIcon(t, a.status, compact);
  return h_flex().id(id).px(8).py(4).gap(8).items_center().rounded(6).text_size(12.5)
    .cursor_pointer().hover((s) => s.bg(t.hover))
    .on_click((_e, cx) => { cx.stop_propagation(); onClick(); })
    .when(Boolean(program?.icon), (el) => el.child(div().flex_none().child(program.tint
      ? svg(program.icon).size(16).text_color(t.muted)
      : image(program.icon).w(16).h(16))))
    .child(div().flex_1().min_w(0).truncate().text_color(t.muted).child(a.name))
    .when(a.since !== null, (el) => el.child(
      div().flex_none().text_size(11).text_color(t.dim).child(duration(Date.now() - a.since))))
    .when(icon !== null, (el) => el.child(icon));
}

// herdr's status icon for an agent, as its Agents list draws it: a spinner
// for working, a "Needs you" pill (or, compact, a "!" square) for blocked,
// a ring for idle and a dot for done. Null for no known status.
function agentStatusIcon(t, status, compact) {
  switch (status) {
    case "working":
      return svg("mods/workspace-chrome/spinner.svg").size(12).mx(1).flex_none().text_color(t.working).spin(900);
    case "blocked":
      return compact
        ? div().size(14).flex_none().rounded(4).bg(t.blocked + "26").text_size(10.5).font_bold()
          .text_color(t.blocked).flex().items_center().justify_center().child("!")
        : div().flex_none().px(6).h(18).rounded(5).bg(t.blocked + "26").text_size(10.5).font_semibold()
          .text_color(t.blocked).flex().items_center().child("Needs you");
    case "idle":
      return div().size(7).mx(3).flex_none().rounded(4).border(1.5).border_color(t.idle ?? t.dim);
    case "done":
      return div().size(7).mx(3).flex_none().rounded(4).bg(t.done ?? t.dim);
    default:
      return null;
  }
}

// A time as herdr's Agents list shows it: "<1m", then minutes, hours, days.
function duration(ms) {
  const m = Math.floor(ms / 60000);
  if (m < 1) return "<1m";
  if (m < 60) return `${m}m`;
  const h = Math.floor(m / 60);
  return h < 24 ? `${h}h` : `${Math.floor(h / 24)}d`;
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

// A task's row, and under it a line for each of its live agents. A task
// with none is just the row. Given its open `space` (a done task), a close
// button follows the status badge. A `highlight`ed row (the current task's)
// sits on a raised background with an accent bar at its left, agent lines
// included.
function taskRow(t, task, project, command, tools, space = null, highlight = false) {
  const row = h_flex().id(`task-${task.id}`).px(8).py(6).gap(10).items_center().rounded(6)
    .cursor_pointer().hover((s) => s.bg(t.hover))
    .on_click(() => openTask(task, project, command, tools))
    .child(div().min_w(24).flex_none().text_color(t.dim).child(String(task.id)))
    .child(div().flex_1().min_w(0).truncate().child(task.title))
    .child(statusBadge(t, task))
    .when(Boolean(space), (el) => el.child(closeButton(t, task, space)));
  const live = liveAgents(task, project?.machine ?? null);
  if (live.length === 0 && !highlight) return row;
  // Indented past the id column, so the lines sit under the title.
  const group = v_flex().flex_1().min_w(0)
    .child(row)
    .when(live.length > 0, (el) => el.child(v_flex().pl(26)
      .children(live.map((a) =>
        agentLine(t, `task-${task.id}-agent-${a.address}`, a, true, () => focusAgent(a))))));
  if (!highlight) return v_flex().id(`task-${task.id}-group`).flex_none().child(group);
  return h_flex().id(`task-${task.id}-group`).flex_none().rounded(6).bg(t.raised)
    .child(div().w(3).flex_none().self_stretch().rounded(2).bg(t.solid))
    .child(group);
}

// Close a done task's space. Without `confirmed`, herdr asks first when
// programs are running in it. Only the space closes: the job sheet, the
// worktree and the branch stay.
function closeButton(t, task, space) {
  return div().id(`task-${task.id}-close-space`).flex_none().p(4).rounded(6).cursor_pointer()
    .text_color(t.dim).hover((s) => s.bg(t.hover).text_color(t.foreground))
    .on_click((_e, cx) => { cx.stop_propagation(); run("space.close", { id: space.id }); })
    .child(svg("mods/pane/close.svg").size(12));
}

// Show a task in a dialog: this mod again, given the task to show, the
// project and command its Start button and Tools drop-down need (the
// project's machine also finds its agents), and the tools to list.
function openTask(task, project, command, tools) {
  openOverlay({
    mod: "shaun",
    kind: "dialog",
    width: 640,
    height: 0.8,
    props: { task, project, command, tools },
  });
}

/**
 * The dialog for one task: its title, status, where it sits, its full text,
 * its live agents and its notes. Esc or the close button shuts it. Its Start
 * button (see canStart and startTask) runs `shaun start <id>` in a new tab
 * in the task's worktree space. Its Land button (see canLand and landTask)
 * runs `shaun land <id>` in a new tab in the same space, and its Tools
 * drop-down (see canUseTools) runs `shaun tool <id> <name>` in one. Its Diff
 * button (see diff.js) makes a diff session and shows it in a mod tab, or
 * shows why it couldn't, here. `diff` is its `{ busy, error }` state. The task is a
 * snapshot from when it was opened; its agents are looked up live, so their
 * status stays current, and the view redraws every 30s to keep their times
 * current (see main.js).
 */
export function taskDetails(t, { task, project, command, tools, overlay, diff }) {
  const facts = [
    task.worktree ? `Worktree ${tilde(task.worktree)}` : null,
  ].filter(Boolean);
  const notes = task.notes ?? [];
  const live = liveAgents(task, project?.machine ?? null);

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
              .children(facts.map((fact) => div().text_size(11.5).text_color(t.dim).child(fact))))
            .when(Boolean(diff?.error), (el) => el.child(
              div().text_size(12).text_color(t.blocked).child(diff.error))))
        .children(taskActions(t, { task, project, command, tools, overlay, diff }))
        .child(
          div().id("task-close").flex_none().p(4).rounded(6).cursor_pointer()
            .text_color(t.dim).hover((s) => s.bg(t.hover).text_color(t.foreground))
            .on_click(() => closeOverlay(overlay))
            .child(svg("mods/pane/close.svg").size(14))))
    .child(
      v_flex().id("task-text").flex_1().min_h(0).px(18).py(14).gap(14).overflow_y_scrollbar()
        .child(markdown(t, "task-body", task.body, "No description."))
        .when(live.length > 0, (el) => el.child(
          v_flex().gap(4)
            .child(div().text_size(11.5).font_semibold().text_color(t.muted).child("Agents"))
            .children(live.map((a) => agentLine(t, `agent-${a.address}`, a, false, () => {
              focusAgent(a);
              closeOverlay(overlay);
            })))))
        .when(notes.length > 0, (el) => el.child(
          v_flex().gap(8)
            .child(div().text_size(11.5).font_semibold().text_color(t.muted).child("Notes"))
            .children(notes.map((note, i) => h_flex().id(`note-${i}`).gap(8).items_start()
              .child(div().flex_none().text_color(t.dim).child("•"))
              .child(div().flex_1().min_w(0).child(markdown(t, `note-text-${i}`, note, ""))))))));
}

/**
 * The action buttons for a task in its dialog: Start (canStart), Land (canLand), Diff (canDiff,
 * given a `diff` `{ busy, error }` state) and the Tools drop-down
 * (canUseTools), each only when its condition holds. `overlay` is the
 * dialog to close after an action.
 */
export function taskActions(t, { task, project, command, tools, overlay, diff }) {
  const button = (id, text, onClick) =>
    Button.new(id).flex_none().h(28).px(12).flex().items_center().justify_center()
      .rounded(6).text_size(12.5).cursor_pointer()
      .bg(t.solid).text_color(t.solid_foreground).hover((s) => s.opacity(0.88))
      .on_click(onClick)
      .child(div().child(text));
  const actions = [];
  if (canStart(task, project, command)) {
    actions.push(button("task-start", "Start", () => { void startTask(task, project, command, overlay); }));
  }
  if (canLand(task, project, command)) {
    actions.push(button("task-land", "Land", () => landTask(task, command, overlay)));
  }
  if (canDiff(task, project, command) && diff) {
    actions.push(diffButton(t, task, project, command, overlay, diff));
  }
  if (canUseTools(task, project, command, tools)) {
    actions.push(toolsMenu(t, task, command, tools, overlay));
  }
  return actions;
}

// Whether the dialog shows Start: every task but a done one (shaun start
// refuses those; a review task resumes in its worktree), and only once the panel has read the project and the
// command. A project on another machine has no button: a tab opened here
// would not run there, so this first version doesn't offer one.
function canStart(task, project, command) {
  return task.status !== "done" && project != null && command != null && project.machine === null;
}

// Tasks whose Start is under way, so a second click doesn't start another.
const starting = new Set();

// Start an agent on a task in its worktree's own herdr space. First
// `shaun start <id> --prepare` makes or reuses the worktree, marks the task
// in progress and prints the worktree's path; shaun alone knows where a
// task's worktree goes. Then a tab running `shaun start <id>` opens in the
// space whose folder is that worktree, or in a new space for it, named
// after the worktree's folder, if there is none. That `shaun start` reuses
// the worktree, records the tab's terminal on the task and runs the agent.
// The tab stays open after the agent exits, as herdr's agent tabs do, and
// takes focus, the default. The dialog then closes. If preparing fails,
// nothing opens: the dialog stays, and a toast says why.
async function startTask(task, project, command, overlay) {
  if (starting.has(task.id)) return;
  starting.add(task.id);
  try {
    const { worktree, error } = await prepareWorktree(task, project, command);
    if (error) {
      notify({ title: `Couldn't start task ${task.id}`, body: error, level: "error" });
      return;
    }
    openInWorktree(task, worktree, [command.command, ...command.args, "start", String(task.id)]);
    dismiss(overlay);
  } finally {
    starting.delete(task.id);
  }
}

/**
 * Whether the dialog shows Land: a task in review (the agent has finished;
 * landing it is the client accepting it) that has a worktree, once the
 * panel has read the project and the command, and only for a project on
 * this computer, as for Start. It shows beside Start, which sends the work
 * back to the agent instead.
 */
export function canLand(task, project, command) {
  return task.status === "review" && Boolean(task.worktree)
    && project != null && command != null && project.machine === null;
}

// Land a task: open a tab running `shaun land <id>` in the herdr space for
// the task's worktree, as Start does (making the space if there is none),
// then close the dialog. That `shaun land` checks the task can be landed,
// records the tab's terminal on it and runs the landing agent in the
// worktree; if it refuses, its tab says why. The tab takes focus, so the
// client sees the agent at work and can answer it.
function landTask(task, command, overlay) {
  openInWorktree(task, task.worktree, [command.command, ...command.args, "land", String(task.id)]);
  dismiss(overlay);
}

/**
 * Runs `<command> <args...> start <id> --prepare` in the project's folder.
 * Resolves with `{ worktree }`, the worktree's absolute path, or `{ error }`:
 * a message to show. Never rejects.
 */
async function prepareWorktree(task, { folder, machine }, { command, args }) {
  let result;
  try {
    result = await exec(command, [...args, "start", String(task.id), "--prepare"], {
      cwd: folder,
      on: machine,
      timeout: 30000,
    });
  } catch (e) {
    return { error: `Couldn't run ${command}: ${e?.message ?? e}` };
  }
  if (result.code !== 0) {
    return { error: result.stderr.trim() || `shaun start --prepare failed (exit code ${result.code})` };
  }
  const worktree = result.stdout.trim();
  if (!worktree.startsWith("/")) {
    return { error: `shaun start --prepare printed no worktree path: ${JSON.stringify(worktree)}` };
  }
  return { worktree };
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
