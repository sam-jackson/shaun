import { div, svg } from "gpui-kit";
import { h_flex, v_flex, TextareaState, Textarea } from "gpui-base";
import { checking, closeOverlay, exec, openOverlay, props, run } from "herdr";
import { GIT_BRANCH, GIT_DIRS, buttonLabel, defaultText, parseBranch, parseCheckout, warningText } from "./checkout.js";

// The brief dialog: a text box for a new brief, opened from the Tasks panel's
// header. Submitting it opens a new herdr tab in the background, in the
// project's folder, running `shaun brief <text>`. The brief is one argv
// element with no shell, so quotes, `$`, backticks and newlines reach shaun
// unchanged.
//
// When the dialog's folder is in a linked git worktree (found with git, once,
// when the dialog opens: until it is known, or if git fails, the dialog is
// plain), it shows a warning above the text box (⚠️ at its left) that the
// agent will read that worktree's code rather than the parent branch's, with
// a "Switch to <parent branch>" button inside it, which only changes the
// dialog's scope: the "Runs shaun brief in" line and Brief (or Ctrl+Enter)
// then use the main checkout as the tab's folder, and a "Back to the
// worktree" button undoes it. In a worktree the text box starts with
// "Based on the <branch> branch. " (defaultText), cleared by the switch if
// untouched and put back when switching back to an empty box. Brief runs in the worktree until switched. See checkout.js.

const DIALOG_HEIGHT = 340;

/**
 * The header's "New brief" button. Disabled, and so no dialog, without a
 * project folder or a shaun command to run.
 */
export function briefButton(t, command, project) {
  const enabled = Boolean(command && project?.folder);
  return h_flex().id("brief-new").size(24).flex_none().justify_center().items_center().rounded(6)
    .accessibility_label("New brief").tooltip("New brief")
    .disabled(!enabled)
    .text_color(enabled ? t.muted : t.dim)
    .when(enabled, (el) => el.cursor_pointer().hover((s) => s.bg(t.hover).text_color(t.foreground))
      .on_click(() => openBrief(command, project)))
    .child(svg("mods/shaun/brief.svg").size(14));
}

// Show the brief dialog: this mod again, given the command and project.
function openBrief(command, project) {
  openOverlay({ mod: "shaun", kind: "dialog", width: 640, height: DIALOG_HEIGHT, props: { brief: true, command, project } });
}

/**
 * The brief dialog's text state. It's created in `init` on the view that
 * shows the dialog, and redraws the view as the text changes. Ctrl+Enter
 * (Cmd+Enter on macOS, the event's `secondary`) submits; plain Enter adds a
 * new line.
 */
export function newBriefState() {
  const state = TextareaState.new({ placeholder: "Describe the work for the agent…", rows: 8 });
  state.folder = null; // the main checkout once "Switch to" is clicked
  state.on("change", (_e, cx) => cx.notify());
  state.on("submit", (e) => { if (e.secondary) submit(state, props() ?? {}); });
  return state;
}

/**
 * Finds out whether the project's folder is in a linked worktree, on the
 * project's machine. Resolves with `{ main, branch, mainBranch }` (a branch
 * is "" when detached, null when git didn't say) for a linked worktree, else
 * null: also when git fails. Never rejects.
 */
export async function findCheckout(project) {
  const git = async (args, cwd) => {
    try {
      return await exec("git", args, { cwd, on: project.machine, timeout: 5000 });
    } catch {
      return null;
    }
  };
  try {
    const found = parseCheckout(await git(GIT_DIRS, project.folder));
    if (found === null || !found.linked) return null;
    const branch = parseBranch(await git(GIT_BRANCH, project.folder));
    const mainBranch = parseBranch(await git(GIT_BRANCH, found.main));
    return { main: found.main, branch, mainBranch };
  } catch {
    return null;
  }
}

/** Starts `findCheckout` unless herdr is only checking the mod. */
export function checkFolder(project, done) {
  if (checking() || !project?.folder) return;
  findCheckout(project).then(done);
}

/**
 * The dialog for a brief: a multi-line text box, a Brief button that is
 * disabled while the text is empty or only whitespace, and Cancel. Esc or
 * the close button closes it too. `checkout` is what `findCheckout` gave. `handle` is the focus handle the root tracks.
 */
export function briefDialog(t, state, handle, checkout = null) {
  const p = props() ?? {};
  const text = state.value();
  const ready = text.trim() !== "";
  const warn = t.warning ?? "#d19a00";
  const button = (id, label, primary, enabled, action) => h_flex().id(id).h(32).px(14).items_center().rounded(8)
    .border_1().border_color(primary ? t.solid : t.input)
    .bg(primary ? t.solid : t.raised).text_color(primary ? t.solid_foreground : t.foreground)
    .text_size(12.5).font_medium().disabled(!enabled)
    .when(enabled, (el) => el.cursor_pointer().hover((s) => s.opacity(0.88)).on_click(action))
    .when(!enabled, (el) => el.opacity(0.5))
    .child(label);

  return v_flex().id("brief-dialog").track_focus(handle)
    .on_key_down((e, cx) => { if (e.key === "escape") { closeOverlay(p.overlay); cx.stop_propagation(); } })
    .size_full().min_h(0).p(18).bg(t.popover).text_color(t.foreground).text_size(13).gap(12)
    .child(h_flex().items_center()
      .child(div().flex_1().text_size(15).font_semibold().child("New brief"))
      .child(div().id("brief-close").flex_none().p(4).rounded(6).cursor_pointer()
        .text_color(t.dim).hover((s) => s.bg(t.hover).text_color(t.foreground))
        .on_click(() => closeOverlay(p.overlay))
        .child(svg("mods/pane/close.svg").size(14))))
    .child(div().text_size(11.5).text_color(t.dim).child(`Runs shaun brief in ${state.folder ?? p.project?.folder ?? "this project"}`))
    .when(checkout !== null, (el) => el.child(h_flex().gap(10).p(10).items_center().rounded(8).border_1().border_color(warn)
      .child(div().flex_none().text_size(16).child("⚠️"))
      .child(div().flex_1().min_w(0).text_size(12).text_color(warn).child(state.folder === null
        ? warningText(checkout)
        : `Briefing in the main checkout (${checkout.mainBranch || "detached HEAD"}), not the worktree.`))
      .child(state.folder === null
        ? button("brief-main", buttonLabel(checkout), false, true, (_e, cx) => { if (state.value() === defaultText(checkout, p.project.folder)) state.set_value("");
          state.folder = checkout.main; state.focus(); cx.notify(); })
        : button("brief-worktree", "Back to the worktree", false, true, (_e, cx) => { if (state.value().trim() === "") state.set_value(defaultText(checkout, p.project.folder));
          state.folder = null; state.focus(); cx.notify(); }))))
    .child(Textarea.new(state).flex_1().min_h(0).p(10).rounded(9).border_1().border_color(t.input)
      .bg(t.background).text_size(12.8).text_color(t.foreground))
    .child(h_flex().gap(8).justify_end()
      .child(button("brief-cancel", "Cancel", false, true, () => closeOverlay(p.overlay)))
      .child(button("brief-submit", "Brief", true, ready, () => submit(state, p))));
}

// Close the dialog and start shaun brief with the text as written.
function submit(state, p) {
  const text = state.value();
  if (text.trim() === "") return;
  closeOverlay(p.overlay);
  runBrief(p.command, p.project, text, state.folder ?? p.project.folder);
}

/**
 * Opens a new herdr tab, in the background, in the project's folder, running
 * `<command> <args> brief <text>`. `argv` is the program and its arguments,
 * so the text is one argument and no shell reads it. The tab goes in the
 * focused space, which is the project's, so its machine is the project's.
 * `folder` is the tab's folder: the project's unless given.
 */
export function runBrief(command, project, text, folder = project.folder) {
  run("tab.new", {
    name: briefTabName(text),
    folder,
    argv: [command.command, ...command.args, "brief", text],
    focus: false,
  });
}

/**
 * The brief tab's name: "Brief: " and the brief's first 40 characters, its
 * whitespace collapsed to single spaces, with "…" when it was cut. Counts
 * code points, so an emoji or accented letter is never split.
 */
export function briefTabName(text) {
  const chars = Array.from(String(text).replace(/\s+/g, " ").trim());
  const shown = chars.slice(0, 40).join("");
  return `Brief: ${shown}${chars.length > 40 ? "…" : ""}`;
}
