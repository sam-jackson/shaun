import { View, div } from "gpui-kit";
import { h_flex, v_flex, ScrollHandle } from "gpui-base";
import { checking, exec, props, settings, theme } from "herdr";
import { fileSections, statusLabel } from "./rows.js";

// A diff session shown side by side, in a tab of its own. Opened by the
// shaun mod's Diff button as `tab.new {mod: "shaun-diff", props}`, with props
// `{ session, project, command }`: the session's id, the `{ folder, machine }`
// to run shaun in and the `{ command, args }` that runs it. It runs
// `shaun diff show <session> --json` once: a session is a snapshot, so
// there is nothing to refresh. Read only.
//
// The view is a header (the task, the parent branch, the commits and when
// the session was made) with a Files button, a pane under it listing the
// changed files (the button shows or hides it; a click on a file opens its
// section and goes to it), then a section for each file, collapsed until it
// is opened. An open file shows its hunks: the parent (old) on the left, the
// worktree (new) on the right, changed lines paired row by row (rows.js).

const NUMBER_WIDTH = 48;

export default class ShaunDiff extends View {
  init(_props, cx) {
    this.session = null; // null until read
    this.error = null;
    this.scroll = ScrollHandle.new();
    this.open = new Set(); // the indexes of the files shown open
    this.listOpen = true; // whether the file list pane is shown
    // `herdr-app check` runs init for real: don't run shaun there.
    if (checking()) return;
    cx.spawn(async (cx) => {
      const result = await loadSession(props());
      this.session = result.session ?? null;
      this.error = result.error ?? null;
      cx.notify();
    });
  }

  render(cx) {
    const t = theme();
    const root = v_flex().id("shaun-diff").size_full().min_h(0).overflow_hidden()
      .bg(t.background).text_color(t.foreground).text_size(13);
    if (this.error !== null) {
      return root.child(div().p(16).text_color(t.blocked).child(this.error));
    }
    if (this.session === null) {
      return root.child(div().p(16).text_color(t.dim).child("Loading…"));
    }
    const files = this.session.files;
    return root
      .child(this.header(t, files, cx))
      .when(this.listOpen && files.length > 0, (el) => el.child(this.fileList(t, files, cx)))
      .child(
        v_flex().id("shaun-diff-scroll").flex_1().min_h(0).overflow_y_scrollbar().track_scroll(this.scroll)
          .children(files.map((file, i) => this.fileSection(t, file, i))));
  }

  header(t, files, cx) {
    const s = this.session;
    const added = files.reduce((n, f) => n + f.added, 0);
    const removed = files.reduce((n, f) => n + f.removed, 0);
    const facts = [
      `${s.parent_branch} @ ${s.merge_base.slice(0, 7)}`,
      `HEAD ${s.head.slice(0, 7)}`,
      madeAt(s.made_at),
    ];
    return v_flex().flex_none().px(16).pt(14).pb(10).gap(8).border_b_1().border_color(t.border)
      .child(h_flex().gap(10).items_baseline()
        .child(div().text_size(15).text_color(t.dim).child(String(s.task)))
        .child(div().flex_1().min_w(0).text_size(15).font_semibold().child(s.task_title ?? "(task not found)")))
      .child(h_flex().gap(14).flex_wrap().text_size(11.5).text_color(t.dim)
        .children(facts.map((fact) => div().child(fact)))
        .child(div().text_color(t.ansi2).child(`+${added}`))
        .child(div().text_color(t.ansi1).child(`−${removed}`)))
      .child(files.length === 0
        ? div().py(2).text_color(t.dim).child("No changes")
        : h_flex().id("diff-files-toggle").h(24).gap(6).items_center().cursor_pointer()
          .text_size(12).text_color(t.muted).hover((el) => el.text_color(t.foreground))
          .on_click((_e, cx) => { this.listOpen = !this.listOpen; cx.notify(); })
          .child(div().w(10).child(this.listOpen ? "▾" : "▸"))
          .child(div().child(`${files.length} changed file${files.length === 1 ? "" : "s"}`)));
  }

  // The pane of changed files under the header, scrolling if there are many.
  fileList(t, files, cx) {
    const all = (open) => (_e, cx) => {
      this.open = open ? new Set(files.map((_f, i) => i)) : new Set();
      cx.notify();
    };
    const link = (id, label, open) => div().id(id).px(6).py(2).rounded(4).cursor_pointer()
      .text_size(11).text_color(t.dim).hover((el) => el.bg(t.hover).text_color(t.foreground))
      .on_click(all(open)).child(label);
    return v_flex().flex_none().max_h(220).border_b_1().border_color(t.border)
      .child(h_flex().flex_none().px(16).py(4).gap(4)
        .child(link("diff-expand-all", "Expand all", true))
        .child(link("diff-collapse-all", "Collapse all", false)))
      .child(v_flex().id("shaun-diff-files").min_h(0).px(10).pb(6).gap(1).overflow_y_scrollbar()
        .children(files.map((file, i) => this.fileLink(t, file, i))));
  }

  fileLink(t, file, i) {
    return h_flex().id(`diff-link-${i}`).h(24).px(6).gap(8).items_center().rounded(5)
      .cursor_pointer().hover((el) => el.bg(t.hover))
      .on_click((_e, cx) => {
        this.open.add(i);
        cx.notify();
        this.scroll.scroll_to_item(i);
      })
      .child(div().flex_1().min_w(0).truncate().text_size(12).child(file.path))
      .when(file.binary, (el) => el.child(div().text_size(11).text_color(t.dim).child("binary")))
      .when(file.added > 0, (el) => el.child(div().text_size(11).text_color(t.ansi2).child(`+${file.added}`)))
      .when(file.removed > 0, (el) => el.child(div().text_size(11).text_color(t.ansi1).child(`−${file.removed}`)));
  }

  fileSection(t, file, i) {
    const open = this.open.has(i);
    const label = statusLabel(file);
    const sections = file.sections;
    const family = settings().font_family ?? "JetBrains Mono";
    const size = settings().font_size;
    return v_flex().id(`diff-file-${i}`).flex_none()
      .child(h_flex().id(`diff-head-${i}`).h(30).px(16).gap(8).items_center().bg(t.raised)
        .border_t_1().border_b_1().border_color(t.border).cursor_pointer()
        .on_click((_e, cx) => {
          if (this.open.has(i)) this.open.delete(i); else this.open.add(i);
          cx.notify();
        })
        .child(div().w(10).flex_none().text_color(t.dim).child(open ? "▾" : "▸"))
        .child(div().min_w(0).truncate().font_semibold().text_size(12.5).child(file.path))
        .when(label !== "", (el) => el.child(div().text_size(11).text_color(t.dim).child(label)))
        .child(div().flex_1())
        .when(file.added > 0, (el) => el.child(div().text_size(11).text_color(t.ansi2).child(`+${file.added}`)))
        .when(file.removed > 0, (el) => el.child(div().text_size(11).text_color(t.ansi1).child(`−${file.removed}`))))
      .when(open && file.binary, (el) => el.child(div().px(16).py(8).text_size(12).text_color(t.dim).child("Binary file")))
      .when(open && !file.binary && sections.length === 0, (el) => el.child(
        div().px(16).py(8).text_size(12).text_color(t.dim).child("No content changes")))
      .when(open, (el) => el.child(v_flex().font_family(family).text_size(size)
        .children(sections.flatMap((section, h) => [
          div().h(Math.ceil(size * 1.8)).px(16).flex().items_center().text_size(size - 1)
            .text_color(t.dim).bg(t.raised).truncate().child(section.header),
          ...section.rows.map((row, r) => h_flex().id(`diff-row-${i}-${h}-${r}`).h(Math.ceil(size * 1.8))
            .child(cell(t, row.left, "left")).child(cell(t, row.right, "right"))),
        ]))));
  }
}

// One side of a row: its line number and its text, tinted when changed. A
// blank cell is padding, opposite a line that has no counterpart.
function cell(t, line, side) {
  const changed = line !== null && line.kind !== "context";
  const colour = line?.kind === "added" ? t.ansi2 : t.ansi1;
  return h_flex().flex_1().min_w(0).h_full().items_center()
    .when(side === "right", (el) => el.border_l_1().border_color(t.border))
    .when(line === null, (el) => el.bg(t.raised))
    .when(changed, (el) => el.bg(tint(colour, 0.16)))
    .child(div().flex_none().w(NUMBER_WIDTH).pr(8).flex().justify_end().text_color(t.dim)
      .child(line?.number == null ? "" : String(line.number)))
    .child(div().flex_1().min_w(0).truncate().text_color(t.foreground)
      .child(line === null ? "" : line.text));
}

// A theme colour with some opacity, for a changed line's background. Only
// `#rrggbb` can be given an alpha; other colours are used as they are.
function tint(colour, alpha) {
  if (typeof colour !== "string" || !/^#[0-9a-f]{6}$/i.test(colour)) return colour;
  return colour + Math.round(alpha * 255).toString(16).padStart(2, "0");
}

// Longest line drawn, in characters: a longer one is cut, so a minified file
// can't make a row costly to lay out.
const MAX_LINE = 1000;

// What to draw for a line of text. Text draws a tab as nothing, so each tab
// is padded to the next 4-column stop. One pass, so a long line is cheap.
function shown(text) {
  let out = text;
  if (text.includes("\t")) {
    out = "";
    let column = 0;
    for (const ch of text) {
      if (ch === "\t") {
        const n = 4 - (column % 4);
        out += " ".repeat(n);
        column += n;
      } else {
        out += ch;
        column++;
      }
    }
  }
  if (out.length > MAX_LINE) out = `${out.slice(0, MAX_LINE)}…`;
  return out || " ";
}

// Lay the files out side by side, once, when the session is read, so a
// redraw only draws rows.
function prepare(session) {
  for (const file of session.files) {
    file.sections = fileSections(file);
    for (const section of file.sections) {
      for (const row of section.rows) {
        for (const line of [row.left, row.right]) {
          if (line !== null) line.text = shown(line.text);
        }
      }
    }
  }
  return session;
}

// When the session was made, as UTC.
function madeAt(ms) {
  return `${new Date(ms).toISOString().slice(0, 16).replace("T", " ")} UTC`;
}

/**
 * Runs `<command> <args...> diff show <session> --json` in the project.
 * Resolves with `{ session }` or `{ error }`: a message to show instead.
 * Never rejects.
 */
async function loadSession({ session, project, command }) {
  if (typeof session !== "string" || !project || !command) {
    return { error: "This tab needs a session, a project and a command to run shaun." };
  }
  let result;
  try {
    result = await exec(command.command, [...command.args, "diff", "show", session, "--json"], {
      cwd: project.folder,
      on: project.machine,
      timeout: 30000,
    });
  } catch (e) {
    return { error: `Couldn't run ${command.command}: ${e?.message ?? e}` };
  }
  if (result.code !== 0) {
    return { error: result.stderr.trim() || `shaun diff show failed (exit code ${result.code})` };
  }
  try {
    const parsed = JSON.parse(result.stdout);
    if (!Array.isArray(parsed.files)) throw new Error("no files");
    return { session: prepare(parsed) };
  } catch (e) {
    return { error: `Couldn't read the session: ${e.message}` };
  }
}
