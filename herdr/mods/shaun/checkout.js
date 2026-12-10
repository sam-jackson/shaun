// Is a folder in a linked git worktree? Pure functions over the results of
// `exec` (`{ code, stdout }`), for the brief dialog. No imports, so
// `node --test herdr-tests` runs them.
//
// The dialog runs, in the project's folder:
//   git rev-parse --path-format=absolute --git-dir --git-common-dir
//   git branch --show-current
// and the second again in the main checkout, once the first has found it.

/** The arguments of the first git call. */
export const GIT_DIRS = ["rev-parse", "--path-format=absolute", "--git-dir", "--git-common-dir"];
/** The arguments of the branch calls. */
export const GIT_BRANCH = ["branch", "--show-current"];

const trimSlash = (path) => (path.length > 1 ? path.replace(/\/+$/, "") : path);

/**
 * What `GIT_DIRS` says: `{ linked, main }`, where `linked` is true when the
 * folder is in a linked worktree (its git dir differs from the common one;
 * a subfolder counts as its worktree) and `main` is the main checkout's
 * folder, the parent of the common `.git` dir. Null when git failed or its
 * output isn't understood (not a repository, a bare one, ...).
 */
export function parseCheckout(result) {
  if (!result || result.code !== 0 || typeof result.stdout !== "string") return null;
  const lines = result.stdout.split(/\r?\n/).filter((line) => line !== "");
  if (lines.length !== 2) return null;
  const [gitDir, commonDir] = lines.map(trimSlash);
  if (!gitDir.startsWith("/") || !commonDir.startsWith("/")) return null;
  const cut = commonDir.lastIndexOf("/");
  if (commonDir.slice(cut + 1) !== ".git") return null;
  return { linked: gitDir !== commonDir, main: cut === 0 ? "/" : commonDir.slice(0, cut) };
}

/**
 * What `GIT_BRANCH` says: the branch's name, "" for a detached HEAD, or
 * null when git failed.
 */
export function parseBranch(result) {
  if (!result || result.code !== 0 || typeof result.stdout !== "string") return null;
  return result.stdout.trim();
}

/** The last part of a folder's path. */
export function baseName(path) {
  const trimmed = trimSlash(path);
  return trimmed.slice(trimmed.lastIndexOf("/") + 1) || trimmed;
}

/**
 * The dialog's warning for a linked worktree, `info` being
 * `{ main, branch, mainBranch }` (a branch is "" when detached, null when
 * git didn't say).
 */
export function warningText({ branch, mainBranch }) {
  const here = branch ? `on branch ${branch}` : branch === "" ? "on a detached HEAD" : null;
  const parent = mainBranch ? `the parent branch, ${mainBranch}` : mainBranch === "" ? "the main checkout (a detached HEAD)" : "the main checkout";
  return `This folder is a git worktree${here ? `, ${here}` : ""}. The agent will read this worktree's code, not ${parent}.`;
}

/** The label of the button that briefs in the main checkout. */
export function buttonLabel({ main, mainBranch }) {
  return `Switch to ${mainBranch || baseName(main)}`;
}

/**
 * The text the dialog starts with in a linked worktree, for the agent to
 * know what the brief is based on: the worktree's branch, else (detached or
 * unknown) the worktree's folder.
 */
export function defaultText({ branch }, folder) {
  return branch ? `Based on the ${branch} branch. ` : `Based on the ${baseName(folder)} worktree. `;
}
