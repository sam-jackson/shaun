// Matching a task to a herdr space by folder. Pure (no herdr import), so
// `herdr-tests/match.test.js` can run it with `node --test`.

/**
 * The space on this computer whose folder is `worktree`, or null. The
 * first one wins if there are several. A space on another machine never
 * matches, and trailing slashes are ignored.
 */
export function worktreeSpace(list, worktree) {
  const want = trimSlash(worktree);
  return list.find((s) => s.machine === null && trimSlash(s.folder ?? "") === want) ?? null;
}

/**
 * The panel's current task: the task whose `worktree` is the folder of
 * `space`, herdr's active space, matched as worktreeSpace matches. A done
 * task still matches. Null when there is no space, it isn't on this
 * computer, the project is on another machine, or no task matches.
 */
export function currentTask(tasks, space, project) {
  if (!tasks || !space || project?.machine !== null || !space.folder) return null;
  return tasks.find((task) => task.worktree && worktreeSpace([space], task.worktree)) ?? null;
}

/**
 * `open` (the open tasks, in their order) with `current` moved to the front
 * when it is one of them. A new array; the rest keep their order. Unchanged
 * when `current` is null or isn't in `open` (a done task, say).
 */
export function currentFirst(open, current) {
  const at = current ? open.findIndex((task) => task.id === current.id) : -1;
  if (at < 0) return [...open];
  return [open[at], ...open.slice(0, at), ...open.slice(at + 1)];
}

export function trimSlash(path) {
  return path.length > 1 ? path.replace(/\/+$/, "") : path;
}
