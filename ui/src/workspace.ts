// Debounced saving of the per-project UI state (open tabs, environment, tree).
import { api } from "./api";
import { useStore } from "./store";

let pending: { dir: string; value: unknown; timer: ReturnType<typeof setTimeout> } | null = null;

function write(dir: string, value: unknown) {
  // The backend writes into whichever project is open; never write one project's
  // tabs into another after a switch.
  if (useStore.getState().project?.dir !== dir) return Promise.resolve();
  return api.saveWorkspaceState(value).catch(() => {});
}

export function scheduleWorkspaceSave(dir: string, value: unknown) {
  if (pending) clearTimeout(pending.timer);
  pending = {
    dir,
    value,
    timer: setTimeout(() => {
      const p = pending;
      pending = null;
      if (p) void write(p.dir, p.value);
    }, 400),
  };
}

/** Write a pending save right away (call before switching or closing a project). */
export async function flushWorkspaceSave() {
  const p = pending;
  if (!p) return;
  clearTimeout(p.timer);
  pending = null;
  await write(p.dir, p.value);
}
