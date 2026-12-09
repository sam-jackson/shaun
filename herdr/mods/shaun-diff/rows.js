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
