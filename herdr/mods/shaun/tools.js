import { div, svg } from "gpui-kit";
import { Popover, v_flex, h_flex } from "gpui-base";
import { closeOverlay, exec, home } from "herdr";
import { openInWorktree, shortName } from "./worktree.js";

// The tools, commands the client runs on a task's work: the task dialog's
// Tools drop-down lists `shaun tools --json`, and picking one opens a tab
// running `shaun tool <id> <name>` in the herdr space for the task's
// worktree, as Start does. shaun alone knows what a tool runs.

/**
 * Runs `<command> <args...> tools --json` on this computer. Resolves with
 * `{ tools }`, a list of `{ name, description, agent }`, or `{ error }`: a message
 * to show in place of the list. Never rejects.
 */
export async function loadTools({ command, args }) {
  let result;
  try {
    result = await exec(command, [...args, "tools", "--json"], { cwd: home(), timeout: 10000 });
  } catch (e) {
    return { error: `Couldn't run ${command}: ${e?.message ?? e}` };
  }
  if (result.code !== 0) {
    const why = result.stderr.trim() || `shaun tools --json failed (exit code ${result.code})`;
    return { error: `Couldn't list the tools. ${why}` };
  }
  try {
    const tools = JSON.parse(result.stdout);
    if (!Array.isArray(tools)) throw new Error("not a list of tools");
    return { tools: tools.filter((tool) => typeof tool?.name === "string" && tool.name !== "") };
  } catch (e) {
    return { error: `Couldn't read shaun's tool list: ${e.message}` };
  }
}

// Whether the dialog shows the Tools drop-down: for a task with a worktree,
// once the panel has read the project, the command and the tools (a
// failure to read the tools shows in the drop-down; no tools, no drop-down).
// Not for a project on another machine, for the same reason as Start.
export function canUseTools(task, project, command, tools) {
  return Boolean(task.worktree) && project != null && command != null && project.machine === null
    && tools != null && (tools.error != null || tools.tools?.length > 0);
}

// The Tools button, with a chevron, and the drop-down it opens: a row for
// each tool, its name and what it does, or the message from failing to
// list them.
export function toolsMenu(t, task, command, tools, overlay) {
  const list = tools.error != null
    ? div().p(8).max_w(320).text_size(12).text_color(t.blocked).child(tools.error)
    : v_flex().gap(2).children(tools.tools.map((tool) =>
      v_flex().id(`tool-${tool.name}`).px(8).py(6).gap(2).rounded(6)
        .cursor_pointer().hover((s) => s.bg(t.hover))
        .on_click((_e, cx) => {
          cx.stop_propagation();
          openTool(task, command, tool, overlay);
        })
        .child(div().text_size(12.5).font_medium().child(tool.name))
        .when(Boolean(tool.description), (el) => el.child(
          div().text_size(11.5).text_color(t.dim).child(tool.description)))));

  return Popover.new("task-tools").flex_none().anchor("top_right")
    .trigger(
      h_flex().id("task-tools-button").h(28).px(10).gap(6).items_center().rounded(6)
        .text_size(12.5).cursor_pointer().border_1().border_color(t.border)
        .text_color(t.foreground).hover((s) => s.bg(t.hover))
        .child(div().child("Tools"))
        .child(svg("mods/workspace-chrome/chevron-down.svg").size(12).text_color(t.muted)))
    .content(
      v_flex().mt(4).p(4).min_w(240).max_w(360).rounded(8).bg(t.popover)
        .border_1().border_color(t.border).shadow_md()
        .child(list));
}

// Open a tab running `shaun tool <id> <name>` in the herdr space for the
// task's worktree, as Start does (making the space if there is none), then
// close the dialog. The new tab gets focus, so the tool can be used
// straight away, and stays open after the tool exits. The tab is named
// `<name> <id>`, except for an agent tool (`agent` in `shaun tools --json`,
// the claude tool): its tab is left unnamed, so herdr and the tab bar show
// the agent's live topic, which a name would hide.
function openTool(task, command, tool, overlay) {
  openInWorktree(task, task.worktree,
    [command.command, ...command.args, "tool", String(task.id), tool.name],
    tool.agent === true ? null : shortName(`${tool.name} ${task.id}`));
  closeOverlay(overlay);
}
