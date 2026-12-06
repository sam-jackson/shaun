import { div, svg } from "gpui-kit";
import { h_flex, v_flex, TextareaState, Textarea } from "gpui-base";
import { closeOverlay, openOverlay, props, run } from "herdr";

// The brief dialog: a text box for a new brief, opened from the Tasks panel's
// header. Submitting it opens a new herdr tab in the background, in the
// project's folder, running `shaun brief <text>`. The brief is one argv
// element with no shell, so quotes, `$`, backticks and newlines reach shaun
// unchanged.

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
  state.on("change", (_e, cx) => cx.notify());
  state.on("submit", (e) => { if (e.secondary) submit(state, props() ?? {}); });
  return state;
}

/**
 * The dialog for a brief: a multi-line text box, a Brief button that is
 * disabled while the text is empty or only whitespace, and Cancel. Esc
 * closes it too. `handle` is the focus handle the root tracks.
 */
export function briefDialog(t, state, handle) {
  const p = props() ?? {};
  const text = state.value();
  const ready = text.trim() !== "";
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
      .child(div().text_size(11).text_color(t.dim).child("Esc")))
    .child(div().text_size(11.5).text_color(t.dim).child(`Runs shaun brief in ${p.project?.folder ?? "this project"}`))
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
  runBrief(p.command, p.project, text);
}

/**
 * Opens a new herdr tab, in the background, in the project's folder, running
 * `<command> <args> brief <text>`. `argv` is the program and its arguments,
 * so the text is one argument and no shell reads it. The tab goes in the
 * focused space, which is the project's, so its machine is the project's.
 */
export function runBrief(command, project, text) {
  run("tab.new", {
    name: briefTabName(text),
    folder: project.folder,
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
