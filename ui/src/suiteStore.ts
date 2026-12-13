// Open test-suite tabs. They share the tab bar and `activeKey` with request tabs.

import { create } from "zustand";
import { testApi, withIds } from "./api";
import { attempt, refreshSession, useStore } from "./store";
import type { CaseResult, GroupAssertion, TestCase, TestSuite } from "./types";

export const SUITE_PREFIX = "suite\u0000";
export const suiteKey = (name: string) => `${SUITE_PREFIX}${name}`;
export const isSuiteKey = (key: string | null) => !!key && key.startsWith(SUITE_PREFIX);

export interface SuiteTab {
  key: string;
  suite: string;
  draft: TestSuite;
  saved: TestSuite;
  /** Selected case index. */
  selected: number;
  /** Last result per case index. */
  results: Record<number, CaseResult>;
  runId: string | null;
  /** Environment for runs: undefined = follow the global environment. */
  environment?: string | null;
  lastRun: { ms: number; passed: number; failed: number; skipped: number } | null;
}

export function isSuiteDirty(t: SuiteTab): boolean {
  return JSON.stringify(t.draft) !== JSON.stringify(t.saved);
}

export function newCase(name: string, service: string, operation: string, request: string): TestCase {
  return {
    name,
    service,
    operation,
    request,
    environment: null,
    disabled: false,
    extract: [],
    body: null,
    copied_from: null,
    assert: withIds({
      type: "all",
      items: [
        { type: "status", op: "eq", value: "200" },
        { type: "fault", expected: false },
      ],
    }) as GroupAssertion,
  };
}

interface SuiteState {
  tabs: SuiteTab[];
  open: (name: string, select?: number) => void;
  close: (key: string) => void;
  update: (key: string, f: (s: TestSuite) => TestSuite) => void;
  patch: (key: string, p: Partial<SuiteTab>) => void;
  save: (key: string) => Promise<boolean>;
  run: (key: string, only?: number[]) => Promise<void>;
  cancel: (key: string) => Promise<void>;
  progress: (runId: string, result: CaseResult) => void;
  renamed: (from: string, to: string) => void;
  /** Re-sync after the project changed (drop deleted suites, refresh untouched ones). */
  sync: () => void;
}

export const useSuites = create<SuiteState>((set, get) => ({
  tabs: [],

  open: (name, select) => {
    const key = suiteKey(name);
    const existing = get().tabs.find((t) => t.key === key);
    if (existing) {
      if (select !== undefined) get().patch(key, { selected: select });
      useStore.getState().activate(key);
      return;
    }
    const suite = useStore.getState().project?.test_suites.find((s) => s.name === name);
    if (!suite) return;
    const tab: SuiteTab = {
      key,
      suite: name,
      draft: structuredClone(suite),
      saved: structuredClone(suite),
      selected: select ?? 0,
      results: {},
      runId: null,
      lastRun: null,
    };
    set((s) => ({ tabs: [...s.tabs, tab] }));
    useStore.getState().activate(key);
  },

  close: (key) => {
    set((s) => ({ tabs: s.tabs.filter((t) => t.key !== key) }));
    const st = useStore.getState();
    if (st.pinnedTabs.includes(key)) useStore.setState({ pinnedTabs: st.pinnedTabs.filter((k) => k !== key) });
    if (st.activeKey === key) {
      const next = get().tabs[get().tabs.length - 1]?.key ?? st.tabs[st.tabs.length - 1]?.key ?? null;
      useStore.setState({ activeKey: next });
    }
  },

  update: (key, f) => set((s) => ({ tabs: s.tabs.map((t) => (t.key === key ? { ...t, draft: f(t.draft) } : t)) })),
  patch: (key, p) => set((s) => ({ tabs: s.tabs.map((t) => (t.key === key ? { ...t, ...p } : t)) })),

  save: async (key) => {
    const tab = get().tabs.find((t) => t.key === key);
    if (!tab) return false;
    const project = await attempt(() => testApi.saveSuite(tab.draft));
    if (!project) return false;
    useStore.getState().setProject(project);
    get().patch(key, { saved: structuredClone(tab.draft) });
    return true;
  },

  run: async (key, only) => {
    const tab = get().tabs.find((t) => t.key === key);
    if (!tab || tab.runId) return;
    const runId = `${Date.now()}-${Math.random().toString(36).slice(2)}`;
    const results = { ...tab.results };
    const indices = only ?? tab.draft.cases.map((_, i) => i);
    for (const i of indices) delete results[i];
    get().patch(key, { runId, results });
    const env = tab.environment === undefined ? useStore.getState().environment : tab.environment;
    const started = performance.now();
    const final = await attempt(() => testApi.run(runId, tab.draft, env, only ?? null));
    const current = get().tabs.find((t) => t.key === key);
    if (!current) return;
    const merged = { ...current.results };
    for (const r of final ?? []) merged[r.index] = r;
    const done = Object.values(merged);
    get().patch(key, {
      runId: null,
      results: merged,
      lastRun: {
        ms: Math.round(performance.now() - started),
        passed: done.filter((r) => r.passed).length,
        failed: done.filter((r) => !r.passed && !r.skipped).length,
        skipped: done.filter((r) => r.skipped).length,
      },
    });
    if ((final ?? []).some((r) => r.extracted?.length)) await refreshSession();
  },

  cancel: async (key) => {
    const tab = get().tabs.find((t) => t.key === key);
    if (tab?.runId) await attempt(() => testApi.cancel(tab.runId!));
  },

  progress: (runId, result) =>
    set((s) => ({ tabs: s.tabs.map((t) => (t.runId === runId ? { ...t, results: { ...t.results, [result.index]: result } } : t)) })),

  renamed: (from, to) =>
    set((s) => ({
      tabs: s.tabs.map((t) =>
        t.suite === from
          ? { ...t, suite: to, key: suiteKey(to), draft: { ...t.draft, name: to }, saved: { ...t.saved, name: to } }
          : t,
      ),
    })),

  sync: () => {
    const project = useStore.getState().project;
    set((s) => ({
      tabs: s.tabs
        .filter((t) => project?.test_suites.some((x) => x.name === t.suite))
        .map((t) => {
          if (isSuiteDirty(t)) return t;
          const fresh = project!.test_suites.find((x) => x.name === t.suite)!;
          // Keep UI ids stable when nothing changed on disk.
          return JSON.stringify(stripIds(fresh)) === JSON.stringify(stripIds(t.saved))
            ? t
            : { ...t, draft: structuredClone(fresh), saved: structuredClone(fresh) };
        }),
    }));
  },
}));

function stripIds(s: TestSuite): unknown {
  return JSON.parse(JSON.stringify(s, (k, v) => (k === "_id" ? undefined : v)));
}

// Opening another project closes its suite tabs; other project changes re-sync them.
let lastDir: string | null = null;
let lastProject: unknown = null;
useStore.subscribe((s) => {
  const dir = s.project?.dir ?? null;
  if (dir !== lastDir) {
    lastDir = dir;
    lastProject = s.project;
    useSuites.setState({ tabs: [] });
  } else if (s.project !== lastProject) {
    lastProject = s.project;
    useSuites.getState().sync();
  }
});
