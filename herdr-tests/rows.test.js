// Run with `node --test herdr-tests` (`cargo test` does, when node is there).
import test from "node:test";
import assert from "node:assert/strict";
import { fileSections, hunkRows, statusLabel } from "../herdr/mods/shaun-diff/rows.js";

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
