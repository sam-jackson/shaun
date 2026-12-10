import { View, div } from "gpui-kit";
import { h_flex, v_flex, ScrollHandle, TextareaState, Textarea } from "gpui-base";
import { checking, exec, props, settings, theme } from "herdr";
import {
  byConversation, commentRow, commentsByRow, covers, fileSections, flatRows, inRange, selectionRange, statusLabel, threads, unansweredThreads,
} from "./rows.js";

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
//
// Comments: pressing on a line's row and dragging up or down selects whole
// lines on that side of that file (clamped to the file, padding cells
// skipped). Releasing opens a comment box under the last row; Save runs
// `shaun diff comment add ... --json`. A comment hangs under the row of its end
// line, on its side, with a Delete button (`shaun diff comment delete`). A
// conversation's last comment has a Reply button, which opens a reply box
// under it; Save runs `shaun diff comment reply ... --author=user --json`.

const NUMBER_WIDTH = 48;

// herdr stops a view that takes too long to draw, so a big diff is drawn
// ROW_STEP rows at a time, in file order, and a button draws the next lot.
const ROW_STEP = 700;

export default class ShaunDiff extends View {
  init(_props, cx) {
    this.session = null; // null until read
    this.error = null;
    this.scroll = ScrollHandle.new();
    this.open = new Set(); // the indexes of the files shown open
    this.pending = null; // { file, comment } to scroll to when next drawn
    this.threadsOpen = false; // whether the comment conversations pane is shown
    this.listOpen = true; // whether the file list pane is shown
    this.handle = cx.focus_handle();
    this.rowLimit = ROW_STEP; // rows drawn in all, until "Show more"
    this.comments = []; // the session's comments, in the order made
    this.drag = null; // { file, side, anchor, current } while the pointer is down
    this.selection = null; // the same, once released: the comment box is open
    this.draft = null; // the comment box's TextareaState
    this.draftError = null;
    this.saving = false;
    this.refreshing = false;
    this.replying = false; // Claude is running `diff review`
    this.refreshError = null; // why the last refresh failed
    this.deleting = new Set(); // ids of comments being deleted
    this.deleteErrors = new Map(); // comment id -> why it wasn't deleted
    this.replyTo = null; // the comment whose Reply box is open (a conversation's last)
    this.replyDraft = null; // the Reply box's TextareaState
    this.replyError = null;
    this.replySaving = false;
    // `herdr-app check` runs init for real: don't run shaun there.
    if (checking()) return;
    cx.spawn(async (cx) => {
      const result = await loadSession(props());
      this.session = result.session ?? null;
      this.comments = result.session?.comments ?? [];
      this.error = result.error ?? null;
      cx.notify();
    });
  }

  render(cx) {
    const t = theme();
    const root = v_flex().id("shaun-diff").track_focus(this.handle).size_full().min_h(0).overflow_hidden()
      .bg(t.background).text_color(t.foreground).text_size(13)
      .on_key_down((e, cx) => { 
        if (e.key !== "escape") return;
        if (this.replyTo !== null) this.closeReply(cx);
        else if (this.selection !== null) this.clearSelection(cx);
        else return;
        cx.stop_propagation();
      })
      .on_window_mouse_up("left", (_e, cx) => this.endDrag(cx));
    if (this.error !== null) {
      return root.child(div().p(16).text_color(t.blocked).child(this.error));
    }
    if (this.session === null) {
      return root.child(div().p(16).text_color(t.dim).child("Loading…"));
    }
    const files = this.session.files;
    const budget = { left: this.rowLimit };
    const items = [];
    const pos = { files: [], rows: new Map(), comments: new Map() };
    files.forEach((file, i) => this.fileItems(t, file, i, budget, items, pos));
    this.goToPending(pos);
    return root
      .child(this.header(t, files, cx))
      // Each toggle is followed by its own pane.
      .child(this.filesToggle(t, files))
      .when(this.listOpen && files.length > 0, (el) => el.child(this.fileList(t, files, cx)))
      .child(this.threadsToggle(t))
      .when(this.threadsOpen && this.comments.length > 0, (el) => el.child(this.threadList(t, files)))
      .child(
        v_flex().id("shaun-diff-scroll").flex_1().min_h(0).overflow_y_scrollbar().track_scroll(this.scroll)
          .children(items));
  }

  header(t, files, cx) {
    const s = this.session;
    const added = files.reduce((n, f) => n + f.added, 0);
    const removed = files.reduce((n, f) => n + f.removed, 0);
    const facts = [
      `${s.parent_branch} @ ${s.merge_base.slice(0, 7)}`,
      `commit ${s.id.slice(0, 7)}`,
      madeAt(s.made_at),
    ];
    return v_flex().flex_none().px(16).pt(14).pb(10).gap(8).border_b_1().border_color(t.border)
      .child(h_flex().gap(10).items_baseline()
        .child(div().text_size(15).text_color(t.dim).child(String(s.task)))
        .child(div().flex_1().min_w(0).text_size(15).font_semibold().child(s.task_title ?? "(task not found)"))
        .when(this.refreshError !== null, (el) => el.child(div().text_size(11.5).text_color(t.blocked).child(this.refreshError)))
        .child(button(t, "diff-reply", this.replying ? "Claude is replying…" : "Ask Claude to reply", false,
          !this.replying && unansweredThreads(this.comments).length > 0,
          (_e, cx) => this.askClaude(cx)))
        .child(button(t, "diff-refresh", this.refreshing ? "Refreshing…" : "Refresh comments", false, !this.refreshing,
          (_e, cx) => this.refresh(cx))))
      .child(h_flex().gap(14).flex_wrap().text_size(11.5).text_color(t.dim)
        .children(facts.map((fact) => div().child(fact)))
        .child(div().text_color(t.ansi2).child(`+${added}`))
        .child(div().text_color(t.ansi1).child(`−${removed}`)));
  }

  // The toggle that shows or hides the files pane, which follows it.
  filesToggle(t, files) {
    if (files.length === 0) return div().px(16).h(28).flex().items_center().text_size(12).text_color(t.dim).child("No changes");
    return accordion(t, "diff-files-toggle", this.listOpen, `${files.length} changed file${files.length === 1 ? "" : "s"}`,
      (cx) => { this.listOpen = !this.listOpen; cx.notify(); });
  }

  threadsToggle(t) {
    const n = threads(this.comments).length;
    return accordion(t, "diff-threads-toggle", this.threadsOpen && n > 0,
      `${n} comment conversation${n === 1 ? "" : "s"}`,
      (cx) => { this.threadsOpen = !this.threadsOpen; cx.notify(); }, n > 0);
  }

  // The pane of comment conversations under the header: where, who, and the
  // start of the text. A click opens the file and goes to it.
  threadList(t, files) {
    const rows = threads(this.comments).map(({ first, replies }) => {
      const i = files.findIndex((f) => f.path === first.file);
      const lines = first.start === first.end ? `${first.start}` : `${first.start}–${first.end}`;
      const text = first.text.replace(/\s+/g, " ");
      const last = replies.length > 0 ? replies[replies.length - 1] : first;
      return h_flex().id(`diff-thread-${first.id}`).h(24).px(6).gap(8).items_center().rounded(5)
        .cursor_pointer().hover((el) => el.bg(t.hover))
        .on_click((_e, cx) => {
          if (i < 0) return;
          this.scrollTo(i, first);
          cx.notify();
        })
        .child(div().flex_none().text_size(11).text_color(t.dim).child(`${first.file}:${lines}`))
        .child(div().flex_none().text_size(11).font_semibold().child(first.author))
        .child(div().flex_1().min_w(0).truncate().text_size(12).child(text.length > 120 ? `${text.slice(0, 120)}…` : text))
        .when(replies.length > 0, (el) => el.child(div().flex_none().text_size(11).text_color(t.dim)
          .child(`${replies.length} repl${replies.length === 1 ? "y" : "ies"}, last by ${last.author}`)));
    });
    return v_flex().id("shaun-diff-threads").flex_none().max_h(220).px(10).py(4).gap(1)
      .overflow_y_scrollbar().border_b_1().border_color(t.border).children(rows);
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
        this.scrollTo(i, null);
        cx.notify();
      })
      .child(div().flex_1().min_w(0).truncate().text_size(12).child(file.path))
      .when(file.binary, (el) => el.child(div().text_size(11).text_color(t.dim).child("binary")))
      .when(file.added > 0, (el) => el.child(div().text_size(11).text_color(t.ansi2).child(`+${file.added}`)))
      .when(file.removed > 0, (el) => el.child(div().text_size(11).text_color(t.ansi1).child(`−${file.removed}`)));
  }

  // Ask to scroll to a file, or to a comment in it, when next drawn: the
  // file is opened, and enough rows are drawn to reach the comment.
  scrollTo(file, comment) {
    this.open.add(file);
    this.pending = { file, comment: comment?.id ?? null };
    if (comment) {
      const rows = this.session.files[file].flat;
      let before = 0;
      this.session.files.forEach((f, j) => { if (j < file && this.open.has(j)) before += f.flat.length; });
      this.rowLimit = Math.max(this.rowLimit, before + commentRow(rows, comment) + 1);
    }
  }

  // Scroll to what `scrollTo` asked for, now its place in the items is known.
  goToPending(pos) {
    const p = this.pending;
    if (!p) return;
    this.pending = null;
    const at = p.comment !== null && pos.comments.has(p.comment) ? pos.comments.get(p.comment) : pos.files[p.file];
    if (at !== undefined) this.scroll.scroll_to_item(at);
  }

  // A file's items for the scroll area, pushed onto `out`: its header and,
  // when open, its rows. They are direct children of the scroll area, so any
  // of them can be scrolled to (`pos` says where each went).
  fileItems(t, file, i, budget, out, pos) {
    const open = this.open.has(i);
    const label = statusLabel(file);
    const size = settings().font_size;
    pos.files[i] = out.length;
    out.push(h_flex().id(`diff-head-${i}`).flex_none().h(30).px(16).gap(8).items_center().bg(t.raised)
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
      .when(file.removed > 0, (el) => el.child(div().text_size(11).text_color(t.ansi1).child(`−${file.removed}`))));
    if (!open) return;
    if (file.binary) {
      out.push(div().px(16).py(8).text_size(12).text_color(t.dim).child("Binary file"));
    } else if (file.flat.length === 0) {
      out.push(div().px(16).py(8).text_size(12).text_color(t.dim).child("No content changes"));
    }
    this.fileRows(t, file, i, size, budget, out, pos);
  }

  // The rows of a file: hunk headers, rows, and under each row the comments
  // that hang there and, under the last selected row, the comment box.
  fileRows(t, file, i, size, budget, out, pos) {
    const family = settings().font_family ?? "JetBrains Mono";
    const rows = file.flat;
    const height = Math.ceil(size * 1.8);
    const active = this.drag?.file === i ? this.drag : this.selection?.file === i ? this.selection : null;
    const range = active === null ? null : selectionRange(rows, active.side, active.anchor, active.current);
    const { ordered: mine, lasts } = byConversation(this.comments.filter((c) => c.file === file.path));
    const byRow = commentsByRow(rows, mine, file.path);
    const commentedLines = new Set();
    for (const c of mine) {
      for (let n = c.start; n <= c.end; n++) commentedLines.add(`${c.side}:${n}`);
    }
    for (const row of rows) {
      if (budget.left <= 0) {
        const hidden = rows.length - row.index;
        out.push(h_flex().id(`diff-more-${i}`).flex_none().h(height * 1.5).px(16).items_center().cursor_pointer()
          .hover((el) => el.bg(t.hover)).text_color(t.dim)
          .on_click((_e, cx) => { this.rowLimit += ROW_STEP; cx.notify(); })
          .child(`Show more: ${hidden} more row${hidden === 1 ? "" : "s"} of this file not drawn yet`));
        break;
      }
      budget.left--;
      if (row.header !== null) {
        out.push(div().flex_none().font_family(family).h(height).px(16).flex().items_center().text_size(size - 1)
          .text_color(t.dim).bg(t.raised).truncate().child(row.header));
      }
      const mark = (line, side) => {
        if (line === null) return 0;
        if (range !== null && active.side === side && inRange(range, rows, side, row.index)) return 2;
        return commentedLines.has(`${side}:${line.number}`) ? 1 : 0;
      };
      pos.rows.set(`${i}:${row.index}`, out.length);
      let el = h_flex().id(`diff-row-${i}-${row.index}`).flex_none().font_family(family).text_size(size).min_h(height).items_stretch()
        // One press handler per row, not per cell: the side is the half pressed.
        .on_mouse_down("left", (e, cx) => {
          const side = e.local_position.x < e.bounds.width / 2 ? "old" : "new";
          if ((side === "old" ? row.left : row.right) !== null) this.beginDrag(i, side, row.index, cx);
        });
      if (this.drag !== null) el = el.on_mouse_move((_e, cx) => this.dragTo(i, row.index, cx));
      out.push(el
        .child(cell(t, row.left, "left", mark(row.left, "old"), height))
        .child(cell(t, row.right, "right", mark(row.right, "new"), height)));
      for (const comment of byRow.get(row.index) ?? []) {
        pos.comments.set(comment.id, out.length);
        out.push(this.commentBox(t, comment, lasts.has(comment.id)));
        if (comment.id === this.replyTo && this.replyDraft !== null) out.push(this.replyBox(t, comment));
      }
      if (range !== null && this.selection?.file === i && this.draft !== null && row.index === range.last) {
        out.push(this.draftBox(t, file, range));
      }
    }
  }

  // Run `shaun diff review` here and wait for it: Claude replies to the
  // unanswered conversations, then the comments are read again. Not in a
  // tab, so Claude's output isn't shown; a failure is shown in the header.
  askClaude(cx) {
    if (this.replying) return;
    this.replying = true;
    this.refreshError = null;
    cx.notify();
    cx.spawn(async (cx2) => {
      const result = await shaun(props(), ["diff", "review", this.session.id], REVIEW_TIMEOUT);
      if (result.error !== undefined) this.refreshError = `Claude couldn't reply: ${result.error}`;
      await this.reload();
      this.replying = false;
      cx2.notify();
    });
  }

  // Read the session again for its comments (replies an agent made, say). The
  // diff is a snapshot and stays as it is, and so does a selection or draft.
  refresh(cx) {
    if (this.refreshing) return;
    this.refreshing = true;
    this.refreshError = null;
    cx.notify();
    cx.spawn(async (cx2) => {
      await this.reload();
      this.refreshing = false;
      cx2.notify();
    });
  }

  // Replace the comments with the session's now; a failure goes in refreshError.
  async reload() {
    const result = await shaun(props(), ["diff", "show", this.session.id, "--json"]);
    try {
      if (result.error !== undefined) throw new Error(result.error);
      const comments = JSON.parse(result.stdout).comments;
      if (!Array.isArray(comments)) throw new Error("no comments");
      this.comments = comments;
    } catch (e) {
      this.refreshError ??= `Couldn't refresh: ${e.message}`;
    }
  }

  beginDrag(file, side, index, cx) {
    this.clearSelection(cx);
    this.drag = { file, side, anchor: index, current: index };
    cx.notify();
  }

  // The pointer moved over a row: extend the drag, in the file it began in.
  dragTo(file, index, cx) {
    if (this.drag === null || this.drag.file !== file || this.drag.current === index) return;
    this.drag.current = index;
    cx.notify();
  }

  endDrag(cx) {
    const drag = this.drag;
    if (drag === null) return;
    this.drag = null;
    const range = selectionRange(this.session.files[drag.file].flat, drag.side, drag.anchor, drag.current);
    if (range === null) {
      cx.notify();
      return;
    }
    this.selection = drag;
    this.draft = TextareaState.new({ placeholder: "Write a comment…", rows: 3 });
    this.draft.on("change", (_e, cx2) => cx2.notify());
    this.draft.on("submit", (e, cx2) => { if (e.secondary) this.save(cx2); });
    this.draftError = null;
    cx.notify();
    this.draft.focus();
  }

  clearSelection(cx) {
    this.drag = null;
    this.selection = null;
    this.draft = null;
    this.draftError = null;
    this.saving = false;
    this.handle.focus();
    cx.notify();
  }

  // Run `shaun diff comment add` for the selection. On failure the error shows in
  // the box and the text stays.
  save(cx) {
    const selection = this.selection;
    if (selection === null || this.draft === null || this.saving) return;
    const text = this.draft.value();
    if (text.trim() === "") return;
    const file = this.session.files[selection.file];
    const range = selectionRange(file.flat, selection.side, selection.anchor, selection.current);
    this.saving = true;
    this.draftError = null;
    cx.notify();
    cx.spawn(async (cx2) => {
      const args = ["diff", "comment", "add", this.session.id, `--file=${file.path}`, `--side=${selection.side}`,
        `--start=${range.start}`, `--end=${range.end}`, `--text=${text}`, "--json"];
      const result = await shaun(props(), args);
      if (this.selection === selection) {
        this.saving = false;
        if (result.error !== undefined) {
          this.draftError = result.error;
        } else {
          try {
            this.comments.push(JSON.parse(result.stdout));
            this.selection = null;
            this.draft = null;
          } catch (e) {
            this.draftError = `Saved, but couldn't read the comment: ${e.message}`;
          }
        }
      } else if (result.error === undefined) {
        // Cancelled while saving: the comment was still made.
        try { this.comments.push(JSON.parse(result.stdout)); } catch (_e) { /* shown on reload */ }
      }
      cx2.notify();
    });
  }

  remove(comment, cx) {
    if (this.deleting.has(comment.id)) return;
    this.deleting.add(comment.id);
    this.deleteErrors.delete(comment.id);
    cx.notify();
    cx.spawn(async (cx2) => {
      const result = await shaun(props(), ["diff", "comment", "delete", this.session.id, comment.id]);
      this.deleting.delete(comment.id);
      if (result.error === undefined) {
        this.comments = this.comments.filter((c) => c.id !== comment.id && c.reply_to !== comment.id);
        // The Reply box goes with the comment it hangs under.
        if (this.replyTo !== null && !this.comments.some((c) => c.id === this.replyTo)) this.closeReply(cx2);
      } else {
        this.deleteErrors.set(comment.id, result.error);
      }
      cx2.notify();
    });
  }

  // Open the Reply box under `comment`, the last of its conversation,
  // closing any other.
  openReply(comment, cx) {
    this.replyTo = comment.id;
    this.replyDraft = TextareaState.new({ placeholder: "Write a reply…", rows: 3 });
    this.replyDraft.on("change", (_e, cx2) => cx2.notify());
    this.replyDraft.on("submit", (e, cx2) => { if (e.secondary) this.saveReply(cx2); });
    this.replyError = null;
    this.replySaving = false;
    cx.notify();
    this.replyDraft.focus();
  }

  closeReply(cx) {
    this.replyTo = null;
    this.replyDraft = null;
    this.replyError = null;
    this.replySaving = false;
    this.handle.focus();
    cx.notify();
  }

  // Run `shaun diff comment reply` as the user. On failure the error shows
  // in the box and the text stays.
  saveReply(cx) {
    const replyTo = this.replyTo;
    if (replyTo === null || this.replyDraft === null || this.replySaving) return;
    const text = this.replyDraft.value();
    if (text.trim() === "") return;
    this.replySaving = true;
    this.replyError = null;
    cx.notify();
    cx.spawn(async (cx2) => {
      const result = await shaun(props(),
        ["diff", "comment", "reply", this.session.id, replyTo, "--author=user", `--text=${text}`, "--json"]);
      let reply = null;
      if (result.error === undefined) {
        try { reply = JSON.parse(result.stdout); } catch (_e) { /* shown below, or on reload */ }
        if (reply !== null) this.comments.push(reply);
      }
      if (this.replyTo === replyTo) {
        this.replySaving = false;
        if (result.error !== undefined) this.replyError = result.error;
        else if (reply === null) this.replyError = "Replied, but couldn't read the reply: refresh the comments.";
        else this.closeReply(cx2);
      }
      cx2.notify();
    });
  }

  // A box under a row, on the side it is about: the other half is empty.
  sideBox(t, side, box) {
    const half = (mine) => h_flex().flex_1().min_w(0).p(6).items_start().child(mine ? box : div());
    return h_flex().flex_none().bg(t.background).border_b_1().border_color(t.border)
      .child(half(side === "old"))
      .child(half(side === "new").border_l_1().border_color(t.border));
  }

  commentBox(t, comment, last) {
    const busy = this.deleting.has(comment.id);
    const error = this.deleteErrors.get(comment.id);
    const lines = comment.start === comment.end ? `line ${comment.start}` : `lines ${comment.start}–${comment.end}`;
    const box = v_flex().id(`comment-${comment.id}`).flex_1().min_w(0).gap(4).p(8).rounded(8)
      .border_1().border_color(t.border).bg(t.raised).text_size(12).text_color(t.foreground)
      .child(h_flex().gap(8).items_center().text_size(11).text_color(t.dim)
        .child(div().font_semibold().text_color(t.foreground).child(comment.reply_to ? `↳ ${comment.author}` : comment.author))
        .child(div().child(madeAt(comment.made_at)))
        .child(div().child(lines))
        .child(div().flex_1())
        .when(last && this.replyTo !== comment.id, (el) => el.child(button(t, `comment-reply-${comment.id}`, "Reply", false, true,
          (_e, cx) => this.openReply(comment, cx))))
        .child(button(t, `comment-delete-${comment.id}`, busy ? "Deleting…" : "Delete", false, !busy,
          (_e, cx) => this.remove(comment, cx))))
      .children(comment.text.split("\n").map((line) => div().min_h(16).child(line === "" ? " " : line)))
      .when(error !== undefined, (el) => el.child(div().text_size(11.5).text_color(t.blocked).child(error)));
    return this.sideBox(t, comment.side, box);
  }

  replyBox(t, comment) {
    const ready = this.replyDraft.value().trim() !== "" && !this.replySaving;
    const box = v_flex().id("reply-draft").flex_1().min_w(0).gap(6).p(8).rounded(8)
      .border_1().border_color(t.solid).bg(t.raised).text_size(12).text_color(t.foreground)
      .child(div().text_size(11).text_color(t.dim).child("Reply · Ctrl+Enter saves, Esc cancels"))
      .child(Textarea.new(this.replyDraft).p(8).rounded(6).border_1().border_color(t.input)
        .bg(t.background).text_size(12).text_color(t.foreground))
      .when(this.replyError !== null, (el) => el.child(div().text_size(11.5).text_color(t.blocked).child(this.replyError)))
      .child(h_flex().gap(8).justify_end()
        .child(button(t, "reply-cancel", "Cancel", false, true, (_e, cx) => this.closeReply(cx)))
        .child(button(t, "reply-save", this.replySaving ? "Saving…" : "Reply", true, ready, (_e, cx) => this.saveReply(cx))));
    return this.sideBox(t, comment.side, box);
  }

  draftBox(t, file, range) {
    const side = this.selection.side;
    const lines = range.start === range.end ? `line ${range.start}` : `lines ${range.start}–${range.end}`;
    const ready = this.draft.value().trim() !== "" && !this.saving;
    const box = v_flex().id("comment-draft").flex_1().min_w(0).gap(6).p(8).rounded(8)
      .border_1().border_color(t.solid).bg(t.raised).text_size(12).text_color(t.foreground)
      .child(div().text_size(11).text_color(t.dim).child(`Comment on ${lines} of ${file.path} (${side}) · Ctrl+Enter saves, Esc cancels`))
      .child(Textarea.new(this.draft).p(8).rounded(6).border_1().border_color(t.input)
        .bg(t.background).text_size(12).text_color(t.foreground))
      .when(this.draftError !== null, (el) => el.child(div().text_size(11.5).text_color(t.blocked).child(this.draftError)))
      .child(h_flex().gap(8).justify_end()
        .child(button(t, "comment-cancel", "Cancel", false, true, (_e, cx) => this.clearSelection(cx)))
        .child(button(t, "comment-save", this.saving ? "Saving…" : "Save", true, ready, (_e, cx) => this.save(cx))));
    return this.sideBox(t, side, box);
  }
}

// An accordion header: a row with an arrow that shows or hides the pane under it.
function accordion(t, id, open, label, toggle, enabled = true) {
  return h_flex().id(id).flex_none().h(28).px(16).gap(6).items_center().border_b_1().border_color(t.border)
    .text_size(12).text_color(enabled ? t.muted : t.dim)
    .when(enabled, (el) => el.cursor_pointer().hover((e) => e.text_color(t.foreground))
      .on_click((_e, cx) => toggle(cx)))
    .child(div().w(10).child(open ? "▾" : "▸"))
    .child(div().child(label));
}

// A small button.
function button(t, id, label, primary, enabled, action) {
  return h_flex().id(id).h(24).px(10).items_center().rounded(6).flex_none()
    .border_1().border_color(primary ? t.solid : t.input)
    .bg(primary ? t.solid : t.background).text_color(primary ? t.solid_foreground : t.foreground)
    .text_size(11.5).font_medium().disabled(!enabled)
    .when(enabled, (el) => el.cursor_pointer().hover((s) => s.opacity(0.88)).on_click(action))
    .when(!enabled, (el) => el.opacity(0.5))
    .child(label);
}

// One side of a row: its line number and its text, tinted when changed,
// selected or commented. A blank cell is padding, opposite a line that has
// no counterpart. Text wraps inside its half, so a row is as tall as its taller
// side; the cell stretches to the row, so its tint and border run the full
// height. A text line is `height` tall, so a one-line row is `height` high and
// the line number sits beside the first line of a wrapped one.
function cell(t, line, side, mark, height) {
  // One background, chosen here: each builder call costs in a long file.
  let bg = null;
  if (line === null) bg = t.raised;
  else if (line.kind !== "context") bg = tint(line.kind === "added" ? t.ansi2 : t.ansi1, 0.16);
  if (mark === 1) bg = tint(t.ansi3, 0.2);
  else if (mark === 2) bg = tint(t.ansi4, 0.35);
  let el = h_flex().flex_1().min_w(0).items_start();
  if (side === "right") el = el.border_l_1().border_color(t.border);
  if (bg !== null) el = el.bg(bg);
  return el
    .child(div().flex_none().w(NUMBER_WIDTH).pr(8).flex().justify_end().line_height(`${height}px`).text_color(t.dim)
      .child(line?.number == null ? "" : String(line.number)))
    .child(div().flex_1().min_w(0).whitespace_normal().line_height(`${height}px`).text_color(t.foreground)
      .child(line === null ? "" : line.text));
}

// A theme colour with some opacity, for a changed line's background. Only
// `#rrggbb` can be given an alpha; other colours are used as they are.
function tint(colour, alpha) {
  if (typeof colour !== "string" || !/^#[0-9a-f]{6}$/i.test(colour)) return colour;
  return colour + Math.round(alpha * 255).toString(16).padStart(2, "0");
}

// Longest line drawn, in characters: a longer one is cut, so a minified file
// can't make a row costly to wrap and lay out.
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

// Lay the files out side by side, once (as flat rows, for selecting), when the session is read, so a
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
    file.flat = flatRows(file.sections);
  }
  return session;
}

// When the session was made, as UTC.
function madeAt(ms) {
  return `${new Date(ms).toISOString().slice(0, 16).replace("T", " ")} UTC`;
}

// How long to wait for Claude to reply, in ms.
const REVIEW_TIMEOUT = 600000;

/**
 * Runs `<command> <args...> <shaunArgs>` in the project. Resolves with
 * `{ stdout }` or `{ error }`: a message to show. Never rejects.
 */
async function shaun({ project, command }, shaunArgs, timeout = 30000) {
  if (!project || !command) return { error: "This tab needs a project and a command to run shaun." };
  let result;
  try {
    result = await exec(command.command, [...command.args, ...shaunArgs], {
      cwd: project.folder,
      on: project.machine,
      timeout,
    });
  } catch (e) {
    return { error: `Couldn't run ${command.command}: ${e?.message ?? e}` };
  }
  if (result.code !== 0) {
    return { error: result.stderr.trim() || `shaun ${shaunArgs[0]} failed (exit code ${result.code})` };
  }
  return { stdout: result.stdout };
}

/**
 * Runs `shaun diff show <session> --json`. Resolves with `{ session }` or
 * `{ error }`: a message to show instead. Never rejects.
 */
async function loadSession(p) {
  if (typeof p.session !== "string" || !p.project || !p.command) {
    return { error: "This tab needs a session, a project and a command to run shaun." };
  }
  const result = await shaun(p, ["diff", "show", p.session, "--json"]);
  if (result.error !== undefined) return result;
  try {
    const parsed = JSON.parse(result.stdout);
    if (!Array.isArray(parsed.files)) throw new Error("no files");
    parsed.comments = Array.isArray(parsed.comments) ? parsed.comments : [];
    return { session: prepare(parsed) };
  } catch (e) {
    return { error: `Couldn't read the session: ${e.message}` };
  }
}
