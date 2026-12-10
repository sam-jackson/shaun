// Run with `node --test herdr-tests/*.test.js` (`cargo test` does, when node is there).
import test from "node:test";
import assert from "node:assert/strict";
import { currentFirst, currentTask } from "../herdr/mods/shaun/match.js";

const local = { folder: "/p", machine: null };
const space = { id: "s1", folder: "/p/.worktree/t-1-a", machine: null };
const tasks = [
  { id: 1, status: "in_progress", worktree: "/p/.worktree/t-1-a" },
  { id: 2, status: "todo", worktree: null },
];

test("no match gives no current task", () => {
  assert.equal(currentTask(tasks, { ...space, folder: "/elsewhere" }, local), null);
  assert.equal(currentTask(tasks, null, local), null);
  assert.equal(currentTask(null, space, local), null);
});

test("a match is the current task", () => {
  assert.equal(currentTask(tasks, space, local).id, 1);
});

test("trailing slashes are ignored", () => {
  assert.equal(currentTask(tasks, { ...space, folder: "/p/.worktree/t-1-a/" }, local).id, 1);
  assert.equal(currentTask([{ id: 3, worktree: "/p/.worktree/t-1-a/" }], space, local).id, 3);
});

test("a space on another machine doesn't match", () => {
  assert.equal(currentTask(tasks, { ...space, machine: "box" }, local), null);
});

test("a project on another machine has no current task", () => {
  assert.equal(currentTask(tasks, space, { folder: "/p", machine: "box" }), null);
});

test("a done task still matches", () => {
  const done = [{ id: 4, status: "done", worktree: "/p/.worktree/t-1-a" }];
  assert.equal(currentTask(done, space, local).id, 4);
});

test("the current open task goes first, the others keep their order", () => {
  const open = [{ id: 5 }, { id: 2 }, { id: 9 }];
  assert.deepEqual(currentFirst(open, { id: 9 }).map((t) => t.id), [9, 5, 2]);
  assert.deepEqual(currentFirst(open, { id: 5 }).map((t) => t.id), [5, 2, 9]);
});

test("no current task leaves the order alone", () => {
  const open = [{ id: 5 }, { id: 2 }];
  assert.deepEqual(currentFirst(open, null), open);
});

test("a current task not in the open list (done) changes nothing", () => {
  const open = [{ id: 5 }, { id: 2 }];
  assert.deepEqual(currentFirst(open, { id: 4, status: "done" }), open);
});
