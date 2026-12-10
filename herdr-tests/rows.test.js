// Run with `node --test herdr-tests/*.test.js` (`cargo test` does, when node is there).
import test from "node:test";
import assert from "node:assert/strict";
import {
  byConversation, commentRow, commentsByRow, covers, fileSections, flatRows, hunkRows, inRange, selectionRange, statusLabel, threads, unansweredThreads,
} from "../herdr/mods/shaun-diff/rows.js";

const ctx = (old, next, text) => ({ kind: "context", old, new: next, text });
const del = (old, text) => ({ kind: "removed", old, new: null, text });
const add = (next, text) => ({ kind: "added", old: null, new: next, text });

test("context lines are on both sides", () => {
  const rows = hunkRows({ lines: [ctx(1, 1, "a")] });
  assert.deepEqual(rows, [{
    left: { number: 1, text: "a", kind: "context" },
    right: { number: 1, text: "a", kind: "context" },
  }]);
});

test("removed and added lines pair row by row", () => {
  const rows = hunkRows({ lines: [del(1, "x"), del(2, "y"), add(1, "X"), add(2, "Y")] });
  assert.equal(rows.length, 2);
  assert.deepEqual(rows.map((r) => [r.left.text, r.right.text]), [["x", "X"], ["y", "Y"]]);
  assert.equal(rows[1].left.number, 2);
  assert.equal(rows[1].right.number, 2);
});

test("the shorter side is padded with blank rows", () => {
  const more = hunkRows({ lines: [del(1, "x"), add(1, "a"), add(2, "b"), add(3, "c")] });
  assert.deepEqual(more.map((r) => r.left?.text ?? null), ["x", null, null]);
  assert.deepEqual(more.map((r) => r.right.text), ["a", "b", "c"]);
  const fewer = hunkRows({ lines: [del(1, "x"), del(2, "y"), add(1, "a")] });
  assert.deepEqual(fewer.map((r) => r.right?.text ?? null), ["a", null]);
});

test("runs of changes between context stay apart", () => {
  const rows = hunkRows({
    lines: [del(1, "a"), ctx(2, 1, "mid"), add(2, "b"), del(3, "c"), add(3, "d")],
  });
  assert.deepEqual(rows.map((r) => [r.left?.text ?? null, r.right?.text ?? null]), [
    ["a", null], ["mid", "mid"], [null, "b"], ["c", "d"],
  ]);
});

test("a removal after additions starts a new run", () => {
  const rows = hunkRows({ lines: [add(1, "a"), del(1, "b")] });
  assert.deepEqual(rows.map((r) => [r.left?.text ?? null, r.right?.text ?? null]), [
    [null, "a"], ["b", null],
  ]);
});

test("an added file has an empty left side and a deleted file an empty right", () => {
  const added = fileSections({ binary: false, hunks: [{ header: "@@", lines: [add(1, "a"), add(2, "b")] }] });
  assert.ok(added[0].rows.every((r) => r.left === null && r.right !== null));
  const deleted = fileSections({ binary: false, hunks: [{ header: "@@", lines: [del(1, "a")] }] });
  assert.ok(deleted[0].rows.every((r) => r.right === null && r.left !== null));
});

test("a binary file has no sections", () => {
  assert.deepEqual(fileSections({ binary: true, hunks: [] }), []);
});

test("status labels", () => {
  assert.equal(statusLabel({ status: "modified" }), "");
  assert.equal(statusLabel({ status: "added" }), "added");
  assert.equal(statusLabel({ status: "renamed", old_path: "a" }), "renamed from a");
});

// Two hunks: ctx 1/1, a change (old 2 -> new 2,3), ctx 3/4; then ctx 20/21.
const sections = fileSections({
  binary: false,
  hunks: [
    { header: "@@ a", lines: [ctx(1, 1, "a"), del(2, "b"), add(2, "B"), add(3, "C"), ctx(3, 4, "d")] },
    { header: "@@ b", lines: [ctx(20, 21, "z")] },
  ],
});
const rows = flatRows(sections);

test("flat rows run across hunks with their headers", () => {
  assert.deepEqual(rows.map((r) => r.index), [0, 1, 2, 3, 4]);
  assert.deepEqual(rows.map((r) => r.header), ["@@ a", null, null, null, "@@ b"]);
  assert.deepEqual(rows.map((r) => r.hunk), [0, 0, 0, 0, 1]);
});

test("a drag picks the lines between press and pointer on one side", () => {
  assert.deepEqual(selectionRange(rows, "new", 0, 2), { first: 0, last: 2, start: 1, end: 3 });
  // Either direction.
  assert.deepEqual(selectionRange(rows, "new", 2, 0), { first: 0, last: 2, start: 1, end: 3 });
  assert.deepEqual(selectionRange(rows, "old", 0, 3), { first: 0, last: 3, start: 1, end: 3 });
});

test("padding cells are skipped, and a drag can cross hunks", () => {
  // Row 2 has no old line: the old range ends at the last row with one.
  assert.deepEqual(selectionRange(rows, "old", 1, 2), { first: 1, last: 1, start: 2, end: 2 });
  assert.equal(selectionRange(rows, "old", 2, 2), null);
  assert.deepEqual(selectionRange(rows, "old", 1, 4), { first: 1, last: 4, start: 2, end: 20 });
  assert.ok(!inRange(selectionRange(rows, "old", 1, 4), rows, "old", 2));
  assert.ok(inRange(selectionRange(rows, "old", 1, 4), rows, "old", 3));
});

test("a range is clamped to the file", () => {
  assert.deepEqual(selectionRange(rows, "new", -5, 99), { first: 0, last: 4, start: 1, end: 21 });
});

test("a comment hangs under the row of its end line, on its side", () => {
  const c = { file: "f", side: "new", start: 2, end: 3 };
  assert.equal(commentRow(rows, c), 2);
  assert.equal(commentRow(rows, { ...c, side: "old", start: 2, end: 2 }), 1);
  assert.equal(commentRow(rows, { ...c, end: 99 }), -1);
});

test("comments are grouped by row and file, in order made", () => {
  const a = { file: "f", side: "new", start: 1, end: 3 };
  const b = { file: "f", side: "new", start: 3, end: 3 };
  const other = { file: "g", side: "new", start: 1, end: 1 };
  const byRow = commentsByRow(rows, [a, other, b], "f");
  assert.deepEqual([...byRow.keys()], [2]);
  assert.deepEqual(byRow.get(2), [a, b]);
});

test("a comment covers its lines on its side only", () => {
  const c = { side: "new", start: 2, end: 3 };
  assert.ok(covers(c, "new", 2) && covers(c, "new", 3));
  assert.ok(!covers(c, "new", 4) && !covers(c, "old", 2));
});

test("comments group into conversations, replies after their first comment", () => {
  const a = { id: "a", file: "f" };
  const b = { id: "b", file: "g" };
  const r1 = { id: "r1", reply_to: "a" };
  const r2 = { id: "r2", reply_to: "a" };
  const orphan = { id: "o", reply_to: "gone" };
  const result = threads([a, b, r1, orphan, r2]);
  assert.deepEqual(result.map((t) => [t.first.id, t.replies.map((r) => r.id)]),
    [["a", ["r1", "r2"]], ["b", []], ["o", []]]);
});

test("unansweredThreads: those whose last comment is the user's", () => {
  const c = (id, author, made_at, reply_to) => ({ id, author, made_at, reply_to });
  const comments = [
    c("a", "user", 1), // new
    c("b", "user", 1), c("b2", "agent", 2, "b"), // answered
    c("d", "user", 1), c("d2", "agent", 2, "d"), c("d3", "user", 3, "d"), // follow-up
    c("g", "agent", 5, "deleted"), // parent deleted, agent's own
    c("h", "user", 5, "deleted"), // parent deleted, user's
  ];
  assert.deepEqual(unansweredThreads(comments).map((t) => t.first.id), ["a", "d", "h"]);
  assert.deepEqual(unansweredThreads([]), []);
});

test("byConversation keeps each conversation together, and knows its last comment", () => {
  const c = (id, reply_to) => ({ id, reply_to });
  const { ordered, lasts } = byConversation([c("a"), c("b"), c("a1", "a"), c("b1", "b"), c("a2", "a")]);
  assert.deepEqual(ordered.map((x) => x.id), ["a", "a1", "a2", "b", "b1"]);
  assert.deepEqual([...lasts], ["a2", "b1"]);
  assert.deepEqual([...byConversation([c("x")]).lasts], ["x"]);
});
