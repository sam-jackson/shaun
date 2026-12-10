import { View, div } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { appHome, checking, focused, home, layout, panes, props, readTextFile, spaces, theme, window } from "herdr";
import { briefButton, briefDialog, checkFolder, newBriefState } from "./brief.js";
import { defaultText } from "./checkout.js";
import { currentTask } from "./match.js";
import { loadTasks, openTasks, taskDetails, taskList, tilde } from "./tasks.js";
import { loadTools } from "./tools.js";

// shaun in herdr-app:
//
// - The Tasks panel, beside the terminals like Files and Changes: the job
//   sheet of the focused terminal's folder. The shaun layout puts it in its
//   panel stack, and the tab bar (shaun-tabs) has a Tasks button for it.
//   It lists the open tasks, then a grey-bordered Done panel of the done
//   tasks whose worktree's herdr space is still open, with a Close all
//   button at its top right and a × beside each task's status, which close
//   the spaces (see leftoverTasks and donePanel in tasks.js).
// - A dialog for one task (props `{ task, project, command, tools }`),
//   opened by clicking a task in the panel. Its Start button gets the task's
//   worktree ready (`shaun start <id> --prepare`), opens a tab running
//   `shaun start <id>` in the herdr space for that worktree (making the
//   space if there is none), then closes the dialog. See startTask.
//   For a task in review, its Land button opens a tab running
//   `shaun land <id>` in that same worktree space, then closes the dialog.
//   See landTask. For a task with a worktree, its Tools drop-down lists
//   the tools the panel read once with `shaun tools --json`; picking one
//   opens a new herdr tab in the herdr space for the task's worktree running
//   `shaun tool <id> <name>`, then closes the dialog. Its Diff button runs
//   `shaun diff new <id> --json`, opens a shaun-diff mod tab for the new
//   session in that same space, then closes the dialog (see diff.js); if
//   `diff new` fails, the dialog shows why.
// - In a task's worktree space (the active space's folder is a task's
//   `worktree`, done or not; see currentTask in match.js), that task's row
//   is highlighted (a raised background and an accent bar, its agent lines
//   included) and, if the task is open, listed first. A done one is
//   highlighted in the Done panel, where it is. The row's click opens the
//   dialog with the task's buttons, as for any row. It follows the active
//   space and each poll (within POLL_MS). See currentFirst in match.js and
//   taskRow in tasks.js.
// - Under each task, in the panel and its dialog, the herdr agents
//   dispatched to it that are still live (see liveAgents in tasks.js).
//   Each line looks like a row of herdr's Agents list: the program's icon,
//   the name, the time since the agent's state last changed and herdr's
//   status icon (see agentLine). Clicking one goes to it. The panel and
//   the dialog redraw every 30s, as herdr's list does, so the times stay
//   current.
// - A "New brief" button in the panel's header, opening a dialog (props
//   `{ brief, command, project }`) for a brief. Submitting it starts
//   `shaun brief` in a new terminal in the project's folder. When that
//   folder is in a linked git worktree, the dialog warns that the agent will
//   read the worktree's code, and a "Switch to <parent branch>" button in the warning runs
//   the dialog's scope to the main checkout instead. See brief.js and checkout.js.
//
// The panel reads tasks with `shaun list --json` in the focused terminal's
// folder when it is shown, when that folder changes and every few seconds
// after, so a change made with `shaun` shows within POLL_MS. The panel
// doesn't write the job sheet itself; shaun does, when a task's Start or a
// brief runs it.
//
// `<app home>/shaun.json` can name the command to run in place of `shaun`,
// and arguments to put before shaun's own:
// `{ "command": "env", "args": ["SHAUN_DATA_DIR=/data", "/path/to/shaun"] }`.
// scripts/herdr-dev writes one naming its checkout's build and shaun-dev's
// data dir.

const POLL_MS = 3000;
const AGENT_TIME_MS = 30000;

export default class Shaun extends View {
  init(_props, cx) {
    this.command = null; // { command, args }, read from shaun.json first
    this.project = null; // { folder, machine } the tasks below are from
    this.tasks = null; // null until the first load
    this.error = null;
    this.loading = false;
    this.lastResult = null; // to skip redrawing when nothing changed
    this.tools = null; // what loadTools gave, read once; null until then

    // A brief's dialog gets its command and project from its props, and
    // polls nothing.
    if (props()?.brief) {
      this.briefState = newBriefState();
      this.handle = cx.focus_handle();
      this.briefState.focus();
      this.checkout = null; // set when the folder is a linked worktree
      checkFolder(props().project, (found) => {
        this.checkout = found;
        // In a worktree, start the text with what it's based on, unless typing began.
        if (found !== null && this.briefState.value() === "") {
          this.briefState.set_value(defaultText(found, props().project.folder));
        }
        cx.notify();
      });
      cx.timer.after(600, () => this.briefState.focus());
      return;
    }

    // Redraw every 30s so the agent lines' times stay current, in the
    // panel and in a task's dialog.
    cx.timer.every(AGENT_TIME_MS, (cx) => {
      if (window()?.visible === false) return;
      cx.notify();
    });

    // A task's dialog keeps its Diff button's state here.
    this.diff = { busy: false, error: null };

    // `herdr-app check` runs init for real: don't run shaun there. A task's
    // dialog shows the task it was given and runs nothing.
    if (checking() || props()?.task) return;

    cx.spawn(async (cx) => {
      this.command = await readCommand();
      this.refresh(cx);
      this.tools = await loadTools(this.command);
      cx.notify();
    });
    // The panel stays alive while another panel is shown: poll only when
    // it is the one showing.
    cx.timer.every(POLL_MS, (cx) => {
      if (window()?.visible === false || !panelShown()) return;
      this.refresh(cx);
    });
  }

  // Load the tasks of the current project.
  refresh(cx) {
    if (this.command === null) return;
    const project = focusedProject();
    if (!sameProject(project, this.project)) {
      this.showProject(project);
      cx.notify();
    }
    this.load(cx);
  }

  // Forget the tasks shown, ready for another project's.
  showProject(project) {
    this.project = project;
    this.tasks = this.error = this.lastResult = null;
  }

  // Run shaun for this.project, unless a run is already under way.
  load(cx) {
    if (this.loading || this.project === null) return;
    const project = this.project;

    this.loading = true;
    cx.spawn(async (cx) => {
      const result = await loadTasks(this.command, project);
      this.loading = false;
      // The focus moved while loading: load the new project instead.
      if (!sameProject(project, this.project)) {
        this.load(cx);
        return;
      }

      const key = JSON.stringify(result);
      if (key === this.lastResult) return;
      this.lastResult = key;
      // On an error, keep showing the last tasks read, under the message.
      if (result.tasks) this.tasks = result.tasks;
      this.error = result.error ?? null;
      cx.notify();
    });
  }

  render(cx) {
    const t = theme();
    if (props()?.task) return taskDetails(t, { ...props(), diff: this.diff });
    if (props()?.brief) return briefDialog(t, this.briefState, this.handle, this.checkout ?? null);

    // Focus on a terminal in another folder loads its tasks straight away.
    // No cx.notify() here: herdr doesn't allow it while rendering, and the
    // reset state is drawn below anyway.
    const project = focusedProject();
    if (this.command !== null && !sameProject(project, this.project)) {
      this.showProject(project);
      this.load(cx);
    }

    // Headed like herdr's Changes panel: its name, how many open tasks, and
    // the folder whose job sheet it shows.
    const state = {
      tasks: this.tasks, error: this.error, project: this.project, command: this.command, tools: this.tools,
      current: currentTask(this.tasks, spaces().find((s) => s.active), this.project),
    };
    const bare = props()?.bare === true;
    return v_flex().id("shaun-tasks").size_full().min_h(0).overflow_hidden()
      .text_color(t.foreground).text_size(13)
      .when(!bare, (el) => el.rounded(10).bg(t.background).border_1().border_color(t.border))
      .child(h_flex().h(bare ? 32 : 42).flex_none().px(14).gap(8).items_center()
        .when(bare, (el) => el.text_size(12.5))
        .when(!bare, (el) => el.border_b(1).border_color(t.border))
        .child((bare ? div().font_medium() : div().font_semibold()).child("Tasks"))
        .when(state.tasks !== null, (el) => el.child(
          div().px(5).py(1).rounded(4).border_1().border_color(t.border).text_size(10).text_color(t.muted)
            .child(`${openTasks(state.tasks).length} open`)))
        .child(div().flex_1().min_w(0).truncate().text_size(11).text_color(t.dim)
          .child(tilde(this.project?.folder)))
        .child(briefButton(t, this.command, this.project)))
      .child(taskList(t, state));
  }
}

// The command to run for shaun, as `{ command, args }`: `command` and `args`
// in `<app home>/shaun.json`, else plain "shaun".
async function readCommand() {
  const plain = { command: "shaun", args: [] };
  try {
    const text = await readTextFile(`${appHome()}/shaun.json`);
    const config = text === null ? {} : JSON.parse(text);
    if (typeof config.command !== "string" || config.command === "") return plain;
    const args = Array.isArray(config.args) ? config.args.map(String) : [];
    return { command: config.command, args };
  } catch {
    return plain;
  }
}

// Where to run shaun. The panel follows focus, as herdr's Changes panel
// does: the focused pane's folder, else herdr's focused terminal's (a
// terminal shown in a layout block), else the space's folder, else home.
function focusedProject() {
  const space = spaces().find((s) => s.active);
  const f = focused();
  const pane = f?.pane ? panes().find((p) => p.pane === f.pane) : null;
  // A terminal in a layout block on another machine is named "<machine>/<id>".
  const machine = f?.pane === null
    ? (f.terminal?.includes("/") ? f.terminal.split("/")[0] : null)
    : space?.machine ?? null;
  const folder = pane?.cwd || f?.cwd || space?.folder || (machine === null ? home() : undefined);
  if (!folder && machine === null) return null;
  return { folder, machine };
}

// Whether the Tasks panel is the one showing in the layout's panel stack.
function panelShown() {
  const panel = findNode(layout(), "panel");
  const body = findNode(layout(), "panel-body");
  return Boolean(panel && !panel.hidden && body?.active === "tasks");
}

function findNode(node, id) {
  if (!node || typeof node !== "object") return null;
  if (node.id === id) return node;
  for (const child of node.children ?? []) {
    const found = findNode(child, id);
    if (found) return found;
  }
  return null;
}

function sameProject(a, b) {
  return a?.folder === b?.folder && a?.machine === b?.machine;
}
