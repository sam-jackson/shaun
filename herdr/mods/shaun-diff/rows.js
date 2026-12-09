// Laying a session's hunks out side by side. Pure functions, no herdr
// imports, so they can be tested on their own (see herdr-tests/).
//
// The JSON from `shaun diff show --json` is unified: a hunk is a list of
// lines tagged "context", "added" or "removed", with old and new numbers.
// Here they become rows of two columns, the parent (old) on the left and the
// worktree (new) on the right.

/**
 * The rows of one hunk. Each row is `{ left, right }`, a side being
 * `{ number, text, kind }` or null for a blank (padding) cell.
 *
 * - A context line is on both sides.
 * - In a run of changes (removed lines, then added lines) the removed lines
 *   pair row by row with the added ones, the shorter side padded with blanks.
 */
export function hunkRows(hunk) {
  const rows = [];
  let removed = [];
  let added = [];
  const flush = () => {
    const count = Math.max(removed.length, added.length);
    for (let i = 0; i < count; i++) {
      rows.push({
        left: removed[i] ? side(removed[i], removed[i].old) : null,
        right: added[i] ? side(added[i], added[i].new) : null,
      });
    }
    removed = [];
    added = [];
  };
  for (const line of hunk.lines) {
    if (line.kind === "removed") {
      // A removal after additions starts the next run of changes.
      if (added.length > 0) flush();
      removed.push(line);
    } else if (line.kind === "added") {
      added.push(line);
    } else {
      flush();
      rows.push({ left: side(line, line.old), right: side(line, line.new) });
    }
  }
  flush();
  return rows;
}

function side(line, number) {
  return { number, text: line.text, kind: line.kind };
}

/**
 * What to draw for a file: its hunks as `{ header, rows }`, in order. A
 * binary file has none, and an added or deleted file's hunk has one blank
 * side throughout, since it has only added or only removed lines.
 */
export function fileSections(file) {
  if (file.binary) return [];
  return file.hunks.map((hunk) => ({ header: hunk.header, rows: hunkRows(hunk) }));
}

/** A label for a file's status: "added", "deleted", "renamed from x" or "". */
export function statusLabel(file) {
  if (file.status === "renamed") return `renamed from ${file.old_path}`;
  return file.status === "modified" ? "" : file.status;
}

/**
 * A file's rows as one flat list, across its hunks, so a selection can cross
 * hunk boundaries. Each entry is a row of `fileSections` with its `index` in
 * the list, its `hunk` (the section's index) and `header`, the hunk's header
 * text on the hunk's first row and null elsewhere.
 */
export function flatRows(sections) {
  const rows = [];
  sections.forEach((section, hunk) => {
    section.rows.forEach((row, i) => {
      rows.push({ ...row, index: rows.length, hunk, header: i === 0 ? section.header : null });
    });
  });
  return rows;
}

/**
 * The whole lines a drag from row `anchor` to row `current` picks on `side`
 * ("old" or "new") of a file's flat rows: `{ first, last, start, end }`, the
 * rows at each end that have a line on that side and those lines' numbers
 * (inclusive, `start <= end`). Padding cells have no line on the side and are
 * skipped, so are never an end of the range. Null when no row between has one.
 * The indexes are clamped to the file.
 */
export function selectionRange(rows, side, anchor, current) {
  const key = side === "old" ? "left" : "right";
  const lo = Math.max(0, Math.min(anchor, current));
  const hi = Math.min(rows.length - 1, Math.max(anchor, current));
  let first = -1;
  let last = -1;
  for (let i = lo; i <= hi; i++) {
    if (rows[i][key] === null) continue;
    if (first < 0) first = i;
    last = i;
  }
  if (first < 0) return null;
  return { first, last, start: rows[first][key].number, end: rows[last][key].number };
}

/** Whether row `index` is inside a range from `selectionRange`. */
export function inRange(range, rows, side, index) {
  if (range === null || index < range.first || index > range.last) return false;
  return rows[index][side === "old" ? "left" : "right"] !== null;
}

/**
 * The index of the row a comment hangs under: the row of its `end` line on
 * its side. -1 when that line isn't in the rows.
 */
export function commentRow(rows, comment) {
  const key = comment.side === "old" ? "left" : "right";
  return rows.findIndex((row) => row[key] !== null && row[key].number === comment.end);
}

/** The comments of `file` by the row they hang under: a Map of index to comments, in order made. */
export function commentsByRow(rows, comments, file) {
  const byRow = new Map();
  for (const comment of comments) {
    if (comment.file !== file) continue;
    const index = commentRow(rows, comment);
    if (index < 0) continue;
    if (!byRow.has(index)) byRow.set(index, []);
    byRow.get(index).push(comment);
  }
  return byRow;
}

/** Whether a comment covers the line `number` on `side`, for tinting. */
export function covers(comment, side, number) {
  return comment.side === side && number >= comment.start && number <= comment.end;
}

/**
 * The comment conversations: one `{ first, replies }` per comment that isn't a
 * reply, in the order made, with the replies to it (`reply_to`) in the order
 * made. A reply whose first comment isn't there starts a conversation of its own.
 */
export function threads(comments) {
  const ids = new Set(comments.map((c) => c.id));
  const byFirst = new Map();
  const out = [];
  for (const comment of comments) {
    if (comment.reply_to && ids.has(comment.reply_to)) {
      byFirst.get(comment.reply_to)?.replies.push(comment);
    } else {
      const thread = { first: comment, replies: [] };
      byFirst.set(comment.id, thread);
      out.push(thread);
    }
  }
  return out;
}

/**
 * The comments conversation by conversation (as `threads` groups them): each
 * first comment followed by its replies, so a conversation's comments stay
 * together under a row even when another ends on the same line. Also the ids
 * of each conversation's last comment, where its Reply button goes.
 */
export function byConversation(comments) {
  const ordered = [];
  const lasts = new Set();
  for (const { first, replies } of threads(comments)) {
    ordered.push(first, ...replies);
    lasts.add((replies[replies.length - 1] ?? first).id);
  }
  return { ordered, lasts };
}

/**
 * The conversations the agent hasn't answered: those whose last comment, in
 * the order made, is by the user (a new comment, or a follow-up after an
 * agent reply). The same grouping as `threads`, and as `unanswered` in
 * src/diff/review.rs.
 */
export function unansweredThreads(comments) {
  return threads(comments).filter(({ first, replies }) => {
    const all = [first, ...replies].sort((a, b) => a.made_at - b.made_at);
    return all[all.length - 1].author === "user";
  });
}
