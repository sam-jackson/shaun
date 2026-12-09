import { run, spaces } from "herdr";

// Opening a tab in a task's worktree, for Start, Land and the tools.

// Open a tab running `argv`, named `name` (by default after the task; null
// for no name, so herdr names the tab after its program's live title), in
// the space whose folder is `worktree`, or in a new space for it, named
// after the worktree's folder, if there is none. The tab stays open after
// its program exits, as herdr's agent tabs do, and takes focus unless
// `focus` is false, which opens it in the background.
export function openInWorktree(task, worktree, argv, name = tabName(task), focus = true) {
  const space = worktreeSpace(spaces(), worktree);
  if (space) {
    run("tab.new", { space: space.id, ...named(name), folder: worktree, argv, focus });
  } else {
    run("space.new", { name: baseName(worktree), folder: worktree, ...named(name, "tab"), argv, focus });
  }
}

// `{ [key]: name }`, or nothing for an absent name: an unnamed tab.
function named(name, key = "name") {
  return name == null ? {} : { [key]: name };
}

/**
 * The space on this computer whose folder is `worktree`, or null. The
 * first one wins if there are several.
 */
export function worktreeSpace(list, worktree) {
  const want = trimSlash(worktree);
  return list.find((s) => s.machine === null && trimSlash(s.folder ?? "") === want) ?? null;
}

function trimSlash(path) {
  return path.length > 1 ? path.replace(/\/+$/, "") : path;
}

// The last part of a path: a worktree's folder name, `t-<id>-<slug>`.
function baseName(path) {
  return trimSlash(path).split("/").pop();
}

// A short name for the task's tab: its id and title, cut to fit a tab.
function tabName(task) {
  return shortName(`${task.id} ${task.title}`);
}

// A name cut to fit a tab.
export function shortName(name) {
  return name.length > 32 ? `${name.slice(0, 31)}…` : name;
}

// Open a tab showing the mod `mod` with `props`, named `name`, in the space
// whose folder is `worktree`. As openInWorktree does, make the space for it
// if there is none; `space.new` can't show a mod, so the new space, which
// herdr shows at once, gets the mod's tab beside its first terminal.
export function openModInWorktree(worktree, mod, props, name) {
  const space = worktreeSpace(spaces(), worktree);
  if (space) {
    run("tab.new", { space: space.id, name, mod, props });
  } else {
    run("space.new", { name: baseName(worktree), folder: worktree });
    run("tab.new", { name, mod, props });
  }
}
