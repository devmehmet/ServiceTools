import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { attempt, favoriteTarget, useStore } from "./store";
import { api } from "./api";
import { ModalHost } from "./dialogs";
import { ContextMenuHost, openMenu } from "./components/ContextMenu";
import { Sidebar } from "./components/Sidebar";
import { TabBar, TabPanels, tabKeysInOrder } from "./components/Tabs";
import { Welcome } from "./components/Welcome";
import { TitleBar } from "./components/TitleBar";
import { MenuBar, type MainMenu } from "./components/MenuBar";
import { GearIcon, HelpIcon, LogIcon } from "./components/icons";
import { Split } from "./components/Split";
import { showProjectSettings } from "./components/ProjectSettings";
import { showAbout, showAddWsdl, showAppSettings, showShortcuts } from "./components/Reports";
import { showGuide } from "./components/Guide";
import { showSoapUiExport } from "./components/SoapUiExport";
import { applyLanguage, applyTheme } from "./theme";
import { scheduleWorkspaceSave } from "./workspace";
import { isSuiteKey, useSuites } from "./suiteStore";
import { listen } from "@tauri-apps/api/event";
import type { CaseResult } from "./types";
import { LogDock, LogPanel, isFailure, useLog, useTrafficFeed } from "./components/LogPanel";
import * as A from "./actions";
import { copyShot } from "./screenshot";

/** File / View / Help, shown by the ☰ button or Alt. */
function MainMenuBar() {
  const { t } = useTranslation();
  const hasProject = useStore((s) => !!s.project);
  const no = !hasProject;
  const menus: MainMenu[] = [
    {
      id: "file",
      label: t("menu.file"),
      items: [
        { label: t("project.new"), action: () => A.newProject() },
        { label: t("project.open"), action: () => A.openProject() },
        { label: t("import.soapui"), action: () => A.importSoapUi() },
        { label: t("import.stproj"), action: () => A.importProjectFile() },
        { separator: true, label: "" },
        { label: t("wsdl.add"), action: () => showAddWsdl(), disabled: no },
        { label: t("project.settings"), action: () => showProjectSettings(), disabled: no },
        { label: t("export.title"), action: () => A.exportProject(), disabled: no },
        { label: t("soapuiExport.title"), action: () => showSoapUiExport(), disabled: no },
        { label: t("project.reload"), action: reload, disabled: no },
        { separator: true, label: "" },
        { label: t("settings.title"), action: () => showAppSettings() },
        { separator: true, label: "" },
        { label: t("project.close"), action: () => A.closeProject(), disabled: no },
        { label: t("menu.exit"), action: () => void getCurrentWindow().close() },
      ],
    },
    {
      id: "view",
      label: t("menu.view"),
      items: [
        { label: t("log.title"), shortcut: "Ctrl+L", action: () => useLog.getState().toggle(), disabled: no },
        { label: t("keys.reopen"), shortcut: "Ctrl+Shift+T", action: () => useStore.getState().reopenClosed(), disabled: no },
      ],
    },
    {
      id: "help",
      label: t("menu.help"),
      items: [
        { label: t("guide.title"), shortcut: "F1", action: () => showGuide() },
        { label: t("keys.title"), action: () => showShortcuts() },
        { separator: true, label: "" },
        { label: t("about.title"), action: () => showAbout() },
      ],
    },
  ];
  return <MenuBar menus={menus} />;
}

function Toolbar() {
  const { t } = useTranslation();
  const project = useStore((s) => s.project)!;
  const environment = useStore((s) => s.environment);
  const setEnvironment = useStore((s) => s.setEnvironment);
  const currentCount = Object.keys(project.session[environment ?? ""] ?? {}).length;

  const recent = useStore((s) => s.settings?.recent_projects ?? []);
  const sameDir = (a: string, b: string) => a.replace(/[\\/]+$/, "").toLowerCase() === b.replace(/[\\/]+$/, "").toLowerCase();
  const shortPath = (p: string) => (p.length > 48 ? `…${p.slice(-47)}` : p);
  const projectMenu = (e: React.MouseEvent) =>
    openMenu(e, [
      { label: t("project.recent"), disabled: true },
      ...recent.slice(0, 10).map((dir) => {
        const current = sameDir(dir, project.dir);
        return {
          label: `${current ? "✓ " : "   "}${dir.split(/[\\/]/).filter(Boolean).pop() ?? dir}`,
          shortcut: shortPath(dir),
          disabled: current,
          action: () => A.openProject(dir),
        };
      }),
      { separator: true, label: "" },
      { label: t("project.settings"), action: () => showProjectSettings() },
      { label: t("export.title"), action: () => A.exportProject() },
      { label: t("soapuiExport.title"), action: () => showSoapUiExport() },
      { label: t("project.reload"), action: reload },
      { separator: true, label: "" },
      { label: t("project.new"), action: () => A.newProject() },
      { label: t("project.open"), action: () => A.openProject() },
      { label: t("import.soapui"), action: () => A.importSoapUi() },
      { label: t("import.stproj"), action: () => A.importProjectFile() },
      { separator: true, label: "" },
      { label: t("project.close"), action: () => A.closeProject() },
    ]);

  return (
    <TitleBar menu={<MainMenuBar />}>
      <button className="project-name" onClick={projectMenu} onContextMenu={projectMenu} title={project.dir}>
        {project.file.name} ▾
      </button>
      <button onClick={() => showAddWsdl()}>+ {t("wsdl.add")}</button>
      <div className="spacer" data-tauri-drag-region />
      <label className="env-select">
        <span>{t("env.label")}</span>
        <select value={environment ?? ""} onChange={(e) => setEnvironment(e.target.value || null)}>
          <option value="">{t("env.none")}</option>
          {project.file.environments.map((e) => (
            <option key={e.name} value={e.name}>
              {e.name}
            </option>
          ))}
        </select>
      </label>
      {currentCount > 0 && (
        <button
          className="current-indicator"
          title={t("current.indicatorHint", { names: Object.keys(project.session[environment ?? ""] ?? {}).join(", ") })}
          onClick={() => showProjectSettings(environment ? "environments" : "variables", environment)}
        >
          ⟳ {t("current.indicator", { count: currentCount })}
        </button>
      )}
      <button onClick={() => showProjectSettings("environments", environment)} title={t("project.settings")}>
        {t("env.manage")}
      </button>
      <LogButton />
      <button className="icon" onClick={() => showGuide()} title={`${t("guide.title")} (F1)`}>
        <HelpIcon />
      </button>
      <button className="icon" onClick={() => showAppSettings()} title={t("settings.title")}>
        <GearIcon />
      </button>
    </TitleBar>
  );
}

function LogButton() {
  const { t } = useTranslation();
  const open = useLog((s) => s.open);
  const toggle = useLog((s) => s.toggle);
  const failures = useLog((s) => s.entries.filter(isFailure).length);
  const total = useLog((s) => s.entries.length);
  return (
    <button className={`icon log-button ${open ? "active-toggle" : ""}`} onClick={() => toggle()} title={`${t("log.title")} (Ctrl+L)`}>
      <LogIcon />
      {total > 0 && <span className={`count ${failures ? "error" : ""}`}>{failures || total}</span>}
    </button>
  );
}

function Workspace() {
  return (
    <Split id="sidebar" initial={0.22} min={0.1}>
      <Sidebar />
      <div className="editor-area">
        <TabBar />
        <div className="tab-panels">
          <TabPanels />
        </div>
      </div>
    </Split>
  );
}

async function reload() {
  if (!(await A.confirmDiscardAll())) return;
  const p = await attempt(() => api.reloadProject());
  if (p) {
    useStore.getState().setProject(p);
    // Refresh saved copies; drop tabs whose requests vanished.
    useStore.setState((s) => ({
      tabs: s.tabs.map((tab) => {
        const req = p.services.find((x) => x.name === tab.service)?.operation_list.find((o) => o.name === tab.operation)?.requests.find((r) => r.name === tab.name);
        return req ? { ...tab, draft: structuredClone(req), saved: structuredClone(req) } : tab;
      }),
    }));
    useStore.getState().pruneTabs();
  }
}

function useShortcuts() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.ctrlKey || e.metaKey;
      const s = useStore.getState();
      if (e.key === "F1" && !mod) {
        e.preventDefault();
        void showGuide();
        return;
      }
      if (!s.project || document.querySelector(".modal-backdrop")) return;
      const key = s.activeKey;
      const tab = s.tabs.find((x) => x.key === key);
      const handled = () => {
        e.preventDefault();
        e.stopPropagation();
      };
      const k = e.key.toLowerCase();
      if (mod && k === "enter" && key) {
        handled();
        if (isSuiteKey(key)) void useSuites.getState().run(key);
        else void s.sendTab(key);
      } else if (mod && !e.shiftKey && k === "s" && key) {
        handled();
        if (isSuiteKey(key)) void useSuites.getState().save(key);
        else void s.saveTab(key);
      } else if (mod && !e.shiftKey && k === "w" && key) {
        handled();
        void A.closeTabWithPrompt(key);
      } else if (mod && !e.shiftKey && k === "l") {
        handled();
        useLog.getState().toggle();
      } else if (mod && e.shiftKey && k === "t") {
        handled();
        s.reopenClosed();
      } else if (mod && !e.shiftKey && k === "d" && tab) {
        handled();
        void A.cloneRequest(tab);
      } else if (mod && e.shiftKey && !e.altKey && k === "c" && tab) {
        handled();
        void copyShot(tab, tab.response ? "both" : "request");
      } else if (mod && e.shiftKey && k === "f" && key) {
        handled();
        void A.formatXml(key);
      } else if (mod && (e.key === "PageDown" || e.key === "PageUp")) {
        const keys = tabKeysInOrder();
        if (keys.length < 2) return;
        handled();
        const i = keys.indexOf(key ?? "");
        const n = keys.length;
        s.activate(keys[(i + (e.key === "PageDown" ? 1 : n - 1)) % n]);
      } else if (e.key === "F2" && tab && !(e.target instanceof HTMLInputElement)) {
        handled();
        void A.renameRequest(tab);
      }
    };
    // Capture phase so the editor does not swallow our shortcuts.
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);
}

/** Persist open tabs, active tab, environment and tree state into the project. */
function useWorkspacePersistence() {
  useEffect(() => {
    let last = "";
    const persist = () => {
      const s = useStore.getState();
      if (!s.project || !s.restored) return;
      const value = {
        tabs: s.tabs.map(({ service, operation, name }) => ({ service, operation, name })),
        suites: useSuites.getState().tabs.map((x) => x.suite),
        active: s.activeKey,
        environment: s.environment,
        expanded: s.expanded,
        closed: s.closed.slice(0, 10),
        order: tabKeysInOrder(),
        pinnedTabs: s.pinnedTabs.filter((k) => s.tabs.some((x) => x.key === k) || useSuites.getState().tabs.some((x) => x.key === k)),
        favorites: s.favorites.filter((k) => favoriteTarget(s.project, k)),
      };
      const json = JSON.stringify(value);
      if (json === last) return;
      last = json;
      scheduleWorkspaceSave(s.project.dir, value);
    };
    const a = useStore.subscribe(persist);
    const b = useSuites.subscribe(persist);
    return () => {
      a();
      b();
    };
  }, []);
}

/** Per-case results stream in while a suite runs. */
function useTestProgress() {
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    void listen<{ run_id: string; result: CaseResult }>("test-progress", (e) =>
      useSuites.getState().progress(e.payload.run_id, e.payload.result),
    ).then((u) => {
      if (disposed) u();
      else unlisten = u;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);
}

function useCloseGuard() {
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    const win = getCurrentWindow();
    void win
      .onCloseRequested(async (event) => {
        event.preventDefault();
        if (await A.confirmDiscardAll()) await win.destroy();
      })
      .then((u) => {
        // StrictMode may have cleaned up before registration finished.
        if (disposed) u();
        else unlisten = u;
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);
}

export default function App() {
  const project = useStore((s) => s.project);
  const settings = useStore((s) => s.settings);
  const toasts = useStore((s) => s.toasts);
  const dismiss = useStore((s) => s.dismissToast);
  useShortcuts();
  useWorkspacePersistence();
  useCloseGuard();
  useTrafficFeed();
  useTestProgress();
  const logOpen = useLog((s) => s.open);

  useEffect(() => {
    void attempt(async () => {
      const s = await api.getSettings();
      useStore.getState().setSettings(s);
      applyTheme(s.theme);
      applyLanguage(s.language);
    });
  }, []);

  // Middle-click paste etc. aside, disable the browser context menu everywhere except text fields.
  useEffect(() => {
    const onMenu = (e: MouseEvent) => {
      const el = e.target as HTMLElement;
      if (!el.closest("input, textarea, .cm-editor")) e.preventDefault();
    };
    window.addEventListener("contextmenu", onMenu);
    return () => window.removeEventListener("contextmenu", onMenu);
  }, []);

  if (!settings) return null;

  return (
    <div className="app">
      {project ? (
        <>
          <Toolbar />
          <div className="main">
            {/* The workspace stays mounted when the log opens/closes (keeps editor state). */}
            <div className="workspace-wrap">
              <Workspace />
            </div>
            {logOpen && (
              <LogDock>
                <LogPanel />
              </LogDock>
            )}
          </div>
        </>
      ) : (
        <>
          <TitleBar menu={<MainMenuBar />} />
          <Welcome />
        </>
      )}
      <div className="toasts">
        {toasts.map((t) => (
          <div
            key={t.id}
            className={`toast ${t.kind}${t.onClick ? " actionable" : ""}`}
            onClick={() => {
              dismiss(t.id);
              t.onClick?.();
            }}
          >
            {t.text}
          </div>
        ))}
      </div>
      <ModalHost />
      <ContextMenuHost />
    </div>
  );
}
