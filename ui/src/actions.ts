// User-level actions shared by the tree, tabs, toolbar and keyboard shortcuts.

import { open, save } from "@tauri-apps/plugin-dialog";
import { join } from "@tauri-apps/api/path";
import i18n from "./i18n";
import { api, copyText, serviceFileOf, testApi } from "./api";
import { attempt, bodyOf, editedVariant, findRequest, isDirty, refKey, useStore, withBody } from "./store";
import { choice, confirm, nameError, prompt } from "./dialogs";
import type { RequestRef } from "./types";
import { showImportReport } from "./components/Reports";
import { flushWorkspaceSave } from "./workspace";
import { isSuiteDirty, isSuiteKey, newCase, suiteKey, useSuites } from "./suiteStore";

const t = (k: string, o: Record<string, unknown> = {}) => i18n.t(k, o);
const st = () => useStore.getState();

function validateName(v: string) {
  return nameError(v);
}

// ---------- project ----------

export async function newProject() {
  const name = await prompt(t("project.new"), "", { label: t("project.name"), validate: validateName });
  if (!name) return;
  const parent = await open({ directory: true, title: t("project.chooseParent") });
  if (typeof parent !== "string") return;
  const dir = await join(parent, name);
  const p = await attempt(() => api.createProject(dir, name));
  if (p) await loadProject(p);
}

export async function openProject(dir?: string) {
  const chosen = dir ?? (await open({ directory: true, title: t("project.open") }));
  if (typeof chosen !== "string") return;
  if (!(await confirmDiscardAll())) return;
  const p = await attempt(() => api.openProject(chosen));
  if (p) {
    await loadProject(p);
    if (p.warnings.length) st().toast("error", p.warnings.join("\n"));
  } else if (dir) {
    // A recent project that no longer exists.
    const remove = await confirm(t("project.openFailed"), t("project.removeRecent"), t("remove"));
    if (remove) {
      const s = await attempt(() => api.removeRecent(dir));
      if (s) st().setSettings(s);
    }
  }
}

/** Activate a freshly opened project and restore its workspace (open tabs etc.). */
export async function loadProject(p: import("./types").Project) {
  st().setProject(null);
  st().setProject(p);
  const s = await attempt(() => api.getSettings());
  if (s) st().setSettings(s);
  const ws = await attempt(() => api.getWorkspaceState());
  if (ws && typeof ws === "object") {
    const envs = p.file.environments.map((e) => e.name);
    if (ws.environment && envs.includes(ws.environment)) st().setEnvironment(ws.environment);
    if (ws.expanded && typeof ws.expanded === "object") useStore.setState({ expanded: ws.expanded });
    const strings = (v: unknown) => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);
    useStore.setState({ tabOrder: strings(ws.order), pinnedTabs: strings(ws.pinnedTabs), favorites: strings(ws.favorites) });
    for (const r of (ws.tabs ?? []) as RequestRef[]) {
      if (r && findRequest(p, r)) st().openTab(r);
    }
    if (ws.closed) useStore.setState({ closed: (ws.closed as RequestRef[]).filter((r) => findRequest(p, r)) });
    for (const name of (ws.suites ?? []) as string[]) {
      if (p.test_suites.some((x) => x.name === name)) useSuites.getState().open(name);
    }
    const known = [...st().tabs.map((x) => x.key), ...useSuites.getState().tabs.map((x) => x.key)];
    if (ws.active && known.includes(ws.active)) st().activate(ws.active);
  } else {
    // First open: expand services so operations are visible.
    useStore.setState({ expanded: Object.fromEntries(p.services.map((s) => [`s:${s.name}`, true])) });
  }
  useStore.setState({ restored: true });
}

export async function closeProject() {
  if (!(await confirmDiscardAll())) return;
  await attempt(() => api.closeProject());
  st().setProject(null);
}

/**
 * Ask what to do with unsaved tabs before leaving the project (switch, close, exit).
 * Returns false if the user cancelled. Also writes any pending workspace state.
 */
export async function confirmDiscardAll(): Promise<boolean> {
  const dirty = st().tabs.filter(isDirty);
  const dirtySuites = useSuites.getState().tabs.filter(isSuiteDirty);
  if (dirty.length || dirtySuites.length) {
    const r = await choice(t("unsaved.title"), t("unsaved.many", { count: dirty.length + dirtySuites.length }), [
      { id: "cancel", label: "cancel" },
      { id: "discard", label: t("unsaved.discard"), kind: "danger" },
      { id: "save", label: t("unsaved.saveAll"), kind: "primary" },
    ]);
    if (r === "cancel") return false;
    if (r === "save") {
      for (const tab of dirty) if (!(await st().saveTab(tab.key))) return false;
      for (const s of dirtySuites) if (!(await useSuites.getState().save(s.key))) return false;
    }
  }
  await flushWorkspaceSave();
  return true;
}

export async function importSoapUi() {
  const file = await open({ title: t("import.soapui"), filters: [{ name: "SoapUI project", extensions: ["xml"] }] });
  if (typeof file !== "string") return;
  const stem = file.split(/[\\/]/).pop()!.replace(/(-soapui-project)?\.xml$/i, "");
  const name = await prompt(t("import.projectFolderName"), stem, { validate: validateName });
  if (!name) return;
  const parent = await open({ directory: true, title: t("project.chooseParent") });
  if (typeof parent !== "string") return;
  if (!(await confirmDiscardAll())) return;
  const r = await attempt(async () => api.importSoapUi(file, await join(parent, name)));
  if (!r) return;
  await loadProject(r.project);
  showImportReport(r.report);
}

export async function importProjectFile() {
  const file = await open({ title: t("import.stproj"), filters: [{ name: "ServiceTools export", extensions: ["yaml", "yml"] }] });
  if (typeof file !== "string") return;
  const stem = file.split(/[\\/]/).pop()!.replace(/(\.stproj)?\.ya?ml$/i, "");
  const name = await prompt(t("import.projectFolderName"), stem, { validate: validateName });
  if (!name) return;
  const parent = await open({ directory: true, title: t("project.chooseParent") });
  if (typeof parent !== "string") return;
  if (!(await confirmDiscardAll())) return;
  const p = await attempt(async () => api.importProjectFile(file, await join(parent, name)));
  if (p) await loadProject(p);
}

export async function exportProject() {
  const p = st().project;
  if (!p) return;
  const file = await save({ title: t("export.title"), defaultPath: `${p.file.name}.stproj.yaml`, filters: [{ name: "YAML", extensions: ["yaml"] }] });
  if (!file) return;
  const ok = await attempt(() => api.exportProject(file).then(() => true));
  if (ok) st().toast("success", t("export.done"));
}

// ---------- services ----------

export async function addWsdl(location: string) {
  const r = await attempt(() => api.addWsdl(location));
  if (!r) return false;
  st().setProject(r.project);
  for (const name of r.added) st().toggleExpanded(`s:${name}`, true);
  st().toast("success", t("wsdl.added", { names: r.added.join(", ") }));
  return true;
}

/** "Update definition" wizard (binding mapping → review changes → apply). */
export async function refreshWsdl(service: string) {
  const tabs = st().tabs.filter((x) => x.service === service && isDirty(x));
  if (tabs.length) {
    // The update reads requests from disk, so unsaved edits must be saved (or kept out) first.
    const r = await choice(t("unsaved.title"), t("refresh.unsavedFirst", { count: tabs.length }), [
      { id: "cancel", label: "cancel" },
      { id: "save", label: t("unsaved.saveAll"), kind: "primary" },
    ]);
    if (r !== "save") return;
    for (const tab of tabs) if (!(await st().saveTab(tab.key))) return;
  }
  const { showRefreshDialog } = await import("./components/RefreshDialog");
  showRefreshDialog(service);
}

/** After an update: take the new project and refresh open tabs that were not edited. */
export function applyRefreshedProject(p: import("./types").Project) {
  st().setProject(p);
  useStore.setState((s) => ({
    tabs: s.tabs.map((tab) => {
      const req = findRequest(p, tab);
      if (!req || isDirty(tab)) return tab;
      return { ...tab, draft: structuredClone(req), saved: structuredClone(req) };
    }),
  }));
  st().pruneTabs();
}

/** Copy the request as a runnable command. Secrets are included so the command works. */
export async function copySnippet(key: string, format: import("./types").SnippetFormat, environment?: string | null) {
  const tab = st().tabs.find((x) => x.key === key);
  if (!tab) return;
  const env = environment === undefined ? st().environment : environment;
  const text = await attempt(() => api.requestSnippet(tab.service, tab.operation, env, tab.draft, format));
  if (text == null) return;
  if (await attempt(() => copyText(text).then(() => true))) st().toast("success", t("snippet.copied", { format: t(`snippet.${format}`) }));
}

export async function copyLogSnippet(id: number, format: import("./types").SnippetFormat) {
  const text = await attempt(() => api.logEntrySnippet(id, format));
  if (text == null) return;
  if (await attempt(() => copyText(text).then(() => true))) st().toast("success", t("snippet.copied", { format: t(`snippet.${format}`) }));
}

export async function removeService(service: string) {
  if (!(await confirm(t("service.remove"), t("service.removeConfirm", { name: service }), t("remove"), true))) return;
  const p = await attempt(() => api.removeService(service));
  if (!p) return;
  st().setProject(p);
  st().pruneTabs();
}

export async function saveServiceFile(file: ReturnType<typeof serviceFileOf>) {
  const p = await attempt(() => api.updateService(file));
  if (p) st().setProject(p);
  return !!p;
}

// ---------- requests ----------

export async function newRequest(service: string, operation: string) {
  const r = await attempt(() => api.newRequest(service, operation));
  if (!r) return;
  st().setProject(r.project);
  st().openTab({ service, operation, name: r.name });
}

export async function cloneRequest(ref: RequestRef) {
  const tab = st().tabs.find((x) => x.key === refKey(ref));
  if (tab && isDirty(tab)) {
    // Clone what the user sees, so unsaved edits are not lost.
    if (!(await st().saveTab(tab.key))) return;
  }
  const existing = st().project?.services.find((s) => s.name === ref.service)?.operation_list.find((o) => o.name === ref.operation)?.requests ?? [];
  let suggestion = `${ref.name} (copy)`;
  for (let i = 2; existing.some((r) => r.name.toLowerCase() === suggestion.toLowerCase()); i++) suggestion = `${ref.name} (copy ${i})`;
  const name = await prompt(t("request.clone"), suggestion, {
    label: t("request.newName"),
    validate: (v) => validateName(v) ?? (existing.some((r) => r.name.toLowerCase() === v.toLowerCase()) ? "errors.nameTaken" : null),
  });
  if (!name) return;
  const r = await attempt(() => api.cloneRequest(ref.service, ref.operation, ref.name, name));
  if (!r) return;
  st().setProject(r.project);
  st().openTab({ ...ref, name: r.name });
}

export async function renameRequest(ref: RequestRef) {
  const existing = st().project?.services.find((s) => s.name === ref.service)?.operation_list.find((o) => o.name === ref.operation)?.requests ?? [];
  const name = await prompt(t("request.rename"), ref.name, {
    label: t("request.newName"),
    validate: (v) =>
      validateName(v) ??
      (v.toLowerCase() !== ref.name.toLowerCase() && existing.some((r) => r.name.toLowerCase() === v.toLowerCase()) ? "errors.nameTaken" : null),
  });
  if (!name || name === ref.name) return;
  const p = await attempt(() => api.renameRequest(ref.service, ref.operation, ref.name, name));
  if (!p) return;
  st().setProject(p);
  st().renameTabs(ref, name);
  // Open suite drafts (possibly unsaved) follow the rename too; the backend updated the saved files.
  const follow = (s: import("./types").TestSuite) => ({
    ...s,
    cases: s.cases.map((c) => (c.service === ref.service && c.operation === ref.operation && c.request === ref.name ? { ...c, request: name } : c)),
  });
  useSuites.setState((s) => ({ tabs: s.tabs.map((x) => ({ ...x, draft: follow(x.draft), saved: follow(x.saved) })) }));
}

export async function deleteRequest(ref: RequestRef) {
  if (!(await confirm(t("request.delete"), t("request.deleteConfirm", { name: ref.name }), t("delete"), true))) return;
  const p = await attempt(() => api.deleteRequest(ref.service, ref.operation, ref.name));
  if (!p) return;
  st().setProject(p);
  st().pruneTabs();
}

export async function closeTabWithPrompt(key: string) {
  if (isSuiteKey(key)) {
    const s = useSuites.getState().tabs.find((x) => x.key === key);
    if (!s) return;
    if (isSuiteDirty(s)) {
      const r = await choice(t("unsaved.title"), t("unsaved.one", { name: s.suite }), [
        { id: "cancel", label: "cancel" },
        { id: "discard", label: t("unsaved.discard"), kind: "danger" },
        { id: "save", label: t("save"), kind: "primary" },
      ]);
      if (r === "cancel") return;
      if (r === "save" && !(await useSuites.getState().save(key))) return;
    }
    useSuites.getState().close(key);
    return;
  }
  const tab = st().tabs.find((x) => x.key === key);
  if (!tab) return;
  if (isDirty(tab)) {
    const r = await choice(t("unsaved.title"), t("unsaved.one", { name: tab.name }), [
      { id: "cancel", label: "cancel" },
      { id: "discard", label: t("unsaved.discard"), kind: "danger" },
      { id: "save", label: t("save"), kind: "primary" },
    ]);
    if (r === "cancel") return;
    if (r === "save" && !(await st().saveTab(key))) return;
  }
  st().closeTab(key);
}

export async function regenerateSample(key: string) {
  const tab = st().tabs.find((x) => x.key === key);
  if (!tab) return;
  if (!(await confirm(t("request.regenerate"), t("request.regenerateConfirm"), t("request.regenerate")))) return;
  const variant = editedVariant(tab, st().environment);
  const body = await attempt(() => api.sampleRequest(tab.service, tab.operation));
  if (body != null) st().updateDraft(key, (r) => withBody(r, variant, body));
}

/** Format the body variant currently shown in the editor. */
export async function formatXml(key: string) {
  const tab = st().tabs.find((x) => x.key === key);
  if (!tab) return;
  const variant = editedVariant(tab, st().environment);
  const current = bodyOf(tab.draft, variant);
  const body = await attempt(() => api.prettyXml(current));
  if (body != null && body !== current) st().updateDraft(key, (r) => withBody(r, variant, body));
}

// ---------- environment-specific bodies ----------

/** Start an override for `env` from the current default body and show it. */
export function createOverride(key: string, env: string) {
  st().updateDraft(key, (r) => ({ ...r, env_bodies: { ...r.env_bodies, [env]: r.body } }));
  st().setViewEnv(key, env);
}

export async function removeOverride(key: string, env: string) {
  if (!(await confirm(t("variant.remove", { env }), t("variant.removeConfirm", { env }), t("remove"), true))) return;
  st().updateDraft(key, (r) => {
    const { [env]: _gone, ...rest } = r.env_bodies;
    void _gone;
    return { ...r, env_bodies: rest };
  });
  st().setViewEnv(key, undefined);
}

export async function compareWithDefault(key: string, env: string) {
  const tab = st().tabs.find((x) => x.key === key);
  if (!tab) return;
  const { showDiff } = await import("./components/DiffDialog");
  showDiff(t("variant.compareTitle", { env }), t("variant.default"), tab.draft.body, env, tab.draft.env_bodies[env] ?? "");
}

// ---------- test suites ----------

function suiteNameCheck(current?: string) {
  const names = st().project?.test_suites.map((s) => s.name) ?? [];
  return (v: string) =>
    validateName(v) ?? (names.some((n) => n.toLowerCase() === v.toLowerCase() && n !== current) ? "errors.nameTaken" : null);
}

export async function newSuite(): Promise<string | null> {
  const name = await prompt(t("tests.newSuite"), t("tests.defaultSuiteName"), { label: t("tests.suiteName"), validate: suiteNameCheck() });
  if (!name) return null;
  const p = await attempt(() => testApi.createSuite(name));
  if (!p) return null;
  st().setProject(p);
  st().toggleExpanded("tests", true);
  useSuites.getState().open(name);
  return name;
}

export async function renameSuite(name: string) {
  const tab = useSuites.getState().tabs.find((x) => x.suite === name);
  if (tab && isSuiteDirty(tab) && !(await useSuites.getState().save(tab.key))) return;
  const next = await prompt(t("tests.renameSuite"), name, { validate: suiteNameCheck(name) });
  if (!next || next === name) return;
  const p = await attempt(() => testApi.renameSuite(name, next));
  if (!p) return;
  const wasActive = st().activeKey === suiteKey(name);
  useSuites.getState().renamed(name, next);
  st().rekey(suiteKey(name), suiteKey(next));
  st().setProject(p);
  if (wasActive) st().activate(suiteKey(next));
}

export async function deleteSuite(name: string) {
  if (!(await confirm(t("tests.deleteSuite"), t("tests.deleteSuiteConfirm", { name }), t("delete"), true))) return;
  const p = await attempt(() => testApi.deleteSuite(name));
  if (!p) return;
  useSuites.getState().close(suiteKey(name));
  st().setProject(p);
}

export function runSuite(name: string) {
  useSuites.getState().open(name);
  void useSuites.getState().run(suiteKey(name));
}

/** Add a request as a new test case (choose or create the suite). */
export async function addRequestToSuite(ref: RequestRef) {
  const suites = st().project?.test_suites ?? [];
  let target: string | null;
  if (!suites.length) {
    target = await newSuite();
  } else {
    const NEW = "\u0000new";
    const r = await choice(t("tests.addToSuite"), t("tests.addToSuiteWhich", { name: ref.name }), [
      { id: "cancel", label: "cancel" },
      { id: NEW, label: `+ ${t("tests.newSuite")}` },
      ...suites.map((s) => ({ id: s.name, label: s.name, kind: "primary" as const })),
    ]);
    if (r === "cancel") return;
    target = r === NEW ? await newSuite() : r;
  }
  if (!target) return;
  useSuites.getState().open(target);
  const key = suiteKey(target);
  const tab = useSuites.getState().tabs.find((x) => x.key === key);
  if (!tab) return;
  useSuites.getState().update(key, (s) => ({ ...s, cases: [...s.cases, newCase(`${ref.operation} · ${ref.name}`, ref.service, ref.operation, ref.name)] }));
  useSuites.getState().patch(key, { selected: tab.draft.cases.length });
  await useSuites.getState().save(key);
}
