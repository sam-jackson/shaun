// Run with `node --test herdr-tests/*.test.js` (`cargo test` does, when node is there).
import test from "node:test";
import assert from "node:assert/strict";
import { buttonLabel, defaultText, parseBranch, parseCheckout, warningText } from "../herdr/mods/shaun/checkout.js";

const ok = (stdout) => ({ code: 0, stdout, stderr: "" });

test("the main checkout is not a linked worktree", () => {
  assert.deepEqual(parseCheckout(ok("/home/me/proj/.git\n/home/me/proj/.git\n")), { linked: false, main: "/home/me/proj" });
});

test("a linked worktree is found, with its main checkout", () => {
  const out = "/home/me/proj/.git/worktrees/t-1-x\n/home/me/proj/.git\n";
  assert.deepEqual(parseCheckout(ok(out)), { linked: true, main: "/home/me/proj" });
});

test("a subfolder of a worktree counts as the worktree", () => {
  // git prints the same dirs from a subfolder as from the root.
  const out = "/home/me/proj/.git/worktrees/t-1-x\n/home/me/proj/.git\n";
  assert.equal(parseCheckout(ok(out)).linked, true);
  assert.equal(parseCheckout(ok("/home/me/proj/.git\n/home/me/proj/.git\n")).linked, false);
});

test("git failures and odd output are unknown", () => {
  assert.equal(parseCheckout({ code: 128, stdout: "", stderr: "fatal: not a git repository" }), null);
  assert.equal(parseCheckout(ok("")), null);
  assert.equal(parseCheckout(ok("only-one\n")), null);
  assert.equal(parseCheckout(ok(".git\n.git\n")), null);
  assert.equal(parseCheckout(ok("/srv/bare.git\n/srv/bare.git\n")), null);
  assert.equal(parseCheckout(null), null);
});

test("branches: named, detached and failed", () => {
  assert.equal(parseBranch(ok("t-23-x\n")), "t-23-x");
  assert.equal(parseBranch(ok("\n")), "");
  assert.equal(parseBranch({ code: 1, stdout: "", stderr: "x" }), null);
});

test("the warning names both branches, or says detached", () => {
  const w = warningText({ branch: "t-23-x", mainBranch: "main" });
  assert.match(w, /worktree, on branch t-23-x/);
  assert.match(w, /parent branch, main/);
  assert.match(warningText({ branch: "", mainBranch: "main" }), /detached HEAD/);
  assert.match(warningText({ branch: "a", mainBranch: "" }), /main checkout \(a detached HEAD\)/);
  assert.match(warningText({ branch: null, mainBranch: null }), /git worktree\. The agent will read this worktree's code, not the main checkout\./);
});

test("the button names the parent branch, else the main checkout's folder", () => {
  assert.equal(buttonLabel({ main: "/home/me/proj", mainBranch: "main" }), "Switch to main");
  assert.equal(buttonLabel({ main: "/home/me/proj", mainBranch: "" }), "Switch to proj");
  assert.equal(buttonLabel({ main: "/home/me/proj", mainBranch: null }), "Switch to proj");
});

test("the default text names the worktree's branch, else its folder", () => {
  assert.equal(defaultText({ branch: "t-23-x" }, "/p/.worktree/t-23-x"), "Based on the t-23-x branch. ");
  assert.equal(defaultText({ branch: "" }, "/p/.worktree/t-23-x/"), "Based on the t-23-x worktree. ");
});
