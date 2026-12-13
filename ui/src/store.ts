import { create } from "zustand";
import { api, errorText, extractApi } from "./api";
import type { AppSettings, Project, Request, RequestRef, SendResult } from "./types";

export const refKey = (r: RequestRef) => `${r.service}\u0000${r.operation}\u0000${r.name}`;

export interface Tab extends RequestRef {
  key: string;
  draft: Request;
  saved: Request;
  response: SendResult | null;
  /** When the shown response's request was sent (ms since epoch). */
  sentAt?: number;
  sendingId: string | null;
  /** Body variant shown in the editor: undefined = follow the global environment, null = default body. */
  viewEnv?: string | null;
}

/**
 * Which body variant the editor shows: an environment name when that environment
 * has an override, otherwise null (the default body).
 */
export function editedVariant(tab: Tab, environment: string | null): string | null {
  const target = tab.viewEnv === undefined ? environment : tab.viewEnv;
  return target && target in tab.draft.env_bodies ? target : null;
}

export function bodyOf(r: Request, variant: string | null): string {
  return variant ? (r.env_bodies[variant] ?? r.body) : r.body;
}

export function withBody(r: Request, variant: string | null, body: string): Request {
  return variant ? { ...r, env_bodies: { ...r.env_bodies, [variant]: body } } : { ...r, body };
}

export interface Toast {
  id: number;
  kind: "info" | "error" | "success";
  text: string;
  /** Runs when the toast is clicked (it is dismissed either way). */
  onClick?: () => void;
}

export function isDirty(t: Tab): boolean {
  return JSON.stringify(t.draft) !== JSON.stringify(t.saved);
}

export function findRequest(p: Project | null, r: RequestRef): Request | undefined {
  return p?.services
    .find((s) => s.name === r.service)
    ?.operation_list.find((o) => o.name === r.operation)
    ?.requests.find((q) => q.name === r.name);
}

export type FavoriteTarget = { kind: "request"; ref: RequestRef } | { kind: "suite"; name: string };

/** What a favorite key (refKey or suite key) points at, or null if it no longer exists. */
export function favoriteTarget(p: Project | null, key: string): FavoriteTarget | null {
  if (!p) return null;
  // Same prefix as suiteStore's SUITE_PREFIX (not imported: suiteStore depends on this module).
  if (key.startsWith("suite\u0000") && key.split("\u0000").length === 2) {
    const name = key.slice(6);
    return p.test_suites.some((s) => s.name === name) ? { kind: "suite", name } : null;
  }
  const [service, operation, name] = key.split("\u0000");
  const ref = { service, operation, name };
  return name !== undefined && findRequest(p, ref) ? { kind: "request", ref } : null;
}

interface State {
  settings: AppSettings | null;
  project: Project | null;
  tabs: Tab[];
  activeKey: string | null;
  closed: RequestRef[];
  environment: string | null;
  expanded: Record<string, boolean>;
  /** Visual order of open tab keys (request and suite tabs); unknown keys go last. */
  tabOrder: string[];
  /** Pinned tab keys; they stay at the left of the tab bar. */
  pinnedTabs: string[];
  /** Tree "Pinned" section: request keys (refKey) and suite keys (suiteKey), in display order. */
  favorites: string[];
  toasts: Toast[];
  /** Set once the workspace state of the open project has been restored. */
  restored: boolean;

  setSettings: (s: AppSettings) => void;
  setProject: (p: Project | null) => void;
  toast: (kind: Toast["kind"], text: string, onClick?: () => void) => void;
  dismissToast: (id: number) => void;
  setEnvironment: (env: string | null) => void;
  toggleExpanded: (key: string, value?: boolean) => void;
  setExpanded: (patch: Record<string, boolean>) => void;
  setTabOrder: (order: string[]) => void;
  togglePinTab: (key: string) => void;
  toggleFavorite: (key: string) => void;
  setFavorites: (keys: string[]) => void;
  /** Follow a rename in tab order, pins and favorites. */
  rekey: (from: string, to: string) => void;

  openTab: (r: RequestRef) => void;
  closeTab: (key: string) => void;
  reopenClosed: () => void;
  activate: (key: string) => void;
  updateDraft: (key: string, f: (r: Request) => Request) => void;
  setViewEnv: (key: string, viewEnv: string | null | undefined) => void;
  saveTab: (key: string) => Promise<boolean>;
  sendTab: (key: string) => Promise<void>;
  cancelTab: (key: string) => Promise<void>;
  /** Re-point tabs after a rename. */
  renameTabs: (from: RequestRef, to: string) => void;
  /** Drop tabs whose request no longer exists in the project. */
  pruneTabs: () => void;
}

let toastSeq = 0;

export const useStore = create<State>((set, get) => ({
  settings: null,
  project: null,
  tabs: [],
  activeKey: null,
  closed: [],
  environment: null,
  expanded: {},
  tabOrder: [],
  pinnedTabs: [],
  favorites: [],
  toasts: [],
  restored: false,

  setSettings: (settings) => set({ settings }),

  setProject: (project) => {
    if (!project) {
      set({ project: null, tabs: [], activeKey: null, closed: [], environment: null, expanded: {}, tabOrder: [], pinnedTabs: [], favorites: [], restored: false });
      return;
    }
    const prev = get().project;
    if (prev && prev.dir !== project.dir) {
      set({ tabs: [], activeKey: null, closed: [], environment: null, expanded: {}, tabOrder: [], pinnedTabs: [], favorites: [], restored: false });
    }
    set({ project });
  },

  toast: (kind, text, onClick) => {
    const id = ++toastSeq;
    set((s) => ({ toasts: [...s.toasts, { id, kind, text, onClick }] }));
    // Clickable toasts stay longer so there is time to use them.
    setTimeout(() => get().dismissToast(id), kind === "error" || onClick ? 8000 : 3500);
  },
  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

  // Switching the global environment makes every tab follow it again.
  setEnvironment: (environment) => set((s) => ({ environment, tabs: s.tabs.map((t) => ({ ...t, viewEnv: undefined })) })),
  toggleExpanded: (key, value) => set((s) => ({ expanded: { ...s.expanded, [key]: value ?? !s.expanded[key] } })),
  setExpanded: (patch) => set((s) => ({ expanded: { ...s.expanded, ...patch } })),
  setTabOrder: (tabOrder) => set({ tabOrder }),
  togglePinTab: (key) => set((s) => ({ pinnedTabs: s.pinnedTabs.includes(key) ? s.pinnedTabs.filter((k) => k !== key) : [...s.pinnedTabs, key] })),
  toggleFavorite: (key) => set((s) => ({ favorites: s.favorites.includes(key) ? s.favorites.filter((k) => k !== key) : [...s.favorites, key] })),
  setFavorites: (favorites) => set({ favorites }),
  rekey: (from, to) =>
    set((s) => {
      const f = (list: string[]) => list.map((k) => (k === from ? to : k));
      return { tabOrder: f(s.tabOrder), pinnedTabs: f(s.pinnedTabs), favorites: f(s.favorites) };
    }),

  openTab: (r) => {
    const key = refKey(r);
    const s = get();
    if (s.tabs.some((t) => t.key === key)) {
      set({ activeKey: key });
      return;
    }
    const req = findRequest(s.project, r);
    if (!req) return;
    const tab: Tab = { ...r, key, draft: structuredClone(req), saved: structuredClone(req), response: null, sendingId: null };
    set({
      tabs: [...s.tabs, tab],
      activeKey: key,
      closed: s.closed.filter((c) => refKey(c) !== key),
      expanded: { ...s.expanded, [`s:${r.service}`]: true, [`o:${r.service}/${r.operation}`]: true },
    });
  },

  closeTab: (key) => {
    const s = get();
    const idx = s.tabs.findIndex((t) => t.key === key);
    if (idx < 0) return;
    const tab = s.tabs[idx];
    const tabs = s.tabs.filter((t) => t.key !== key);
    let activeKey = s.activeKey;
    if (activeKey === key) activeKey = tabs[Math.min(idx, tabs.length - 1)]?.key ?? null;
    const ref = { service: tab.service, operation: tab.operation, name: tab.name };
    set({
      tabs,
      activeKey,
      closed: [ref, ...s.closed.filter((c) => refKey(c) !== key)].slice(0, 30),
      pinnedTabs: s.pinnedTabs.filter((k) => k !== key),
    });
  },

  reopenClosed: () => {
    const s = get();
    const next = s.closed.find((c) => findRequest(s.project, c));
    if (next) get().openTab(next);
  },

  activate: (key) => set({ activeKey: key }),

  updateDraft: (key, f) =>
    set((s) => ({ tabs: s.tabs.map((t) => (t.key === key ? { ...t, draft: f(t.draft) } : t)) })),

  setViewEnv: (key, viewEnv) => set((s) => ({ tabs: s.tabs.map((t) => (t.key === key ? { ...t, viewEnv } : t)) })),

  saveTab: async (key) => {
    const tab = get().tabs.find((t) => t.key === key);
    if (!tab) return false;
    try {
      const project = await api.saveRequest(tab.service, tab.operation, tab.draft);
      set((s) => ({
        project,
        tabs: s.tabs.map((t) => (t.key === key ? { ...t, saved: structuredClone(t.draft) } : t)),
      }));
      return true;
    } catch (e) {
      get().toast("error", errorText(e));
      return false;
    }
  },

  sendTab: async (key) => {
    const tab = get().tabs.find((t) => t.key === key);
    if (!tab || tab.sendingId) return;
    const id = `${Date.now()}-${Math.random().toString(36).slice(2)}`;
    set((s) => ({ tabs: s.tabs.map((t) => (t.key === key ? { ...t, sendingId: id } : t)) }));
    let response: SendResult | null = null;
    const sentAt = Date.now();
    try {
      response = await api.sendRequest(id, tab.service, tab.operation, get().environment, tab.draft);
    } catch (e) {
      get().toast("error", errorText(e));
    }
    set((s) => ({
      tabs: s.tabs.map((t) =>
        t.key === key && t.sendingId === id
          ? { ...t, sendingId: null, response: response ?? t.response, sentAt: response ? sentAt : t.sentAt }
          : t,
      ),
    }));
    if (response?.extracted?.length) await refreshSession();
  },

  cancelTab: async (key) => {
    const tab = get().tabs.find((t) => t.key === key);
    if (tab?.sendingId) await api.cancelRequest(tab.sendingId);
  },

  renameTabs: (from, to) =>
    set((s) => {
      const fromKey = refKey(from);
      const toRef = { ...from, name: to };
      const toKey = refKey(toRef);
      return {
        tabOrder: s.tabOrder.map((k) => (k === fromKey ? toKey : k)),
        pinnedTabs: s.pinnedTabs.map((k) => (k === fromKey ? toKey : k)),
        favorites: s.favorites.map((k) => (k === fromKey ? toKey : k)),
        tabs: s.tabs.map((t) =>
          t.key === fromKey
            ? { ...t, name: to, key: toKey, draft: { ...t.draft, name: to }, saved: { ...t.saved, name: to } }
            : t,
        ),
        activeKey: s.activeKey === fromKey ? toKey : s.activeKey,
        closed: s.closed.map((c) => (refKey(c) === fromKey ? toRef : c)),
      };
    }),

  pruneTabs: () =>
    set((s) => {
      const tabs = s.tabs.filter((t) => findRequest(s.project, t));
      // Suite tabs live in suiteStore; never steal focus from them here.
      const keep = tabs.some((t) => t.key === s.activeKey) || !!s.activeKey?.startsWith("suite\u0000");
      const activeKey = keep ? s.activeKey : (tabs[0]?.key ?? null);
      return { tabs, activeKey };
    }),
}));

/** Run an async action, reporting failures as a toast. */
export async function attempt<T>(f: () => Promise<T>): Promise<T | undefined> {
  try {
    return await f();
  } catch (e) {
    useStore.getState().toast("error", errorText(e));
    return undefined;
  }
}

/** Pull session variables (values taken from responses) from the backend. */
export async function refreshSession() {
  try {
    const session = await extractApi.session();
    const p = useStore.getState().project;
    if (p) useStore.setState({ project: { ...p, session } });
  } catch {
    /* project closed meanwhile */
  }
}
