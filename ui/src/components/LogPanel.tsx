import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api } from "../api";
import { attempt, findRequest, useStore } from "../store";
import { XmlEditor } from "./XmlEditor";
import { Split } from "./Split";
import { openMenu } from "./ContextMenu";
import { HeaderTable } from "./HeaderTable";
import { copyLogSnippet } from "../actions";
import { isDark, onThemeChange } from "../theme";
import type { LogEntry } from "../types";

const MAX = 500;

interface LogState {
  entries: LogEntry[];
  open: boolean;
  selectedId: number | null;
  add: (e: LogEntry) => void;
  setAll: (e: LogEntry[]) => void;
  clear: () => void;
  toggle: (open?: boolean) => void;
  select: (id: number | null) => void;
}

export const useLog = create<LogState>((set) => ({
  entries: [],
  open: false,
  selectedId: null,
  add: (e) => set((s) => ({ entries: [...s.entries, e].slice(-MAX) })),
  setAll: (entries) => set({ entries }),
  clear: () => set({ entries: [], selectedId: null }),
  toggle: (open) => set((s) => ({ open: open ?? !s.open })),
  select: (selectedId) => set({ selectedId }),
}));

export const isFailure = (e: LogEntry) => !!e.error || e.soap_fault || e.status >= 400 || e.cancelled;

/** Subscribe once to backend traffic events and load what was logged before the UI started. */
export function useTrafficFeed() {
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    void listen<LogEntry>("traffic", (ev) => useLog.getState().add(ev.payload)).then((u) => {
      if (disposed) u();
      else unlisten = u;
    });
    void api.getTrafficLog().then((all) => useLog.getState().setAll(all)).catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);
}

function statusLabel(e: LogEntry, t: (k: string) => string) {
  if (e.cancelled) return { text: t("response.cancelled"), cls: "warn" };
  if (e.error) return { text: t("log.error"), cls: "error" };
  return { text: `${e.status}${e.soap_fault ? " Fault" : ""}`, cls: isFailure(e) ? "error" : "ok" };
}

function Detail({ entry }: { entry: LogEntry }) {
  const { t } = useTranslation();
  const [side, setSide] = useState<"request" | "response">("response");
  const [dark, setDark] = useState(isDark());
  useEffect(() => {
    const off = onThemeChange(() => setDark(isDark()));
    return () => {
      off();
    };
  }, []);
  const fontSize = useStore((s) => s.settings?.editor_font_size ?? 13);
  const headers = side === "request" ? entry.request_headers : entry.response_headers;
  const body = side === "request" ? entry.request_body : entry.response_body;
  return (
    <div className="pane">
      <div className="pane-bar">
        <div className="subtabs">
          <button className={side === "request" ? "active" : ""} onClick={() => setSide("request")}>
            → {t("log.sent")}
          </button>
          <button className={side === "response" ? "active" : ""} onClick={() => setSide("response")}>
            ← {t("log.received")}
          </button>
        </div>
        <div className="pane-meta">
          {entry.environment && <span className="env-tag">{entry.environment}</span>}
          <span className="mono">{entry.method}</span>
          <span>{entry.elapsed_ms} ms</span>
          {entry.truncated && <span className="status warn">{t("log.truncated")}</span>}
          {entry.kind === "soap" && (
            <button
              className="small"
              disabled={entry.truncated}
              title={entry.truncated ? t("log.truncated") : t("snippet.title")}
              onClick={(e) =>
                openMenu(e, [
                  { label: t("snippet.curl-bash"), action: () => copyLogSnippet(entry.id, "curl-bash") },
                  { label: t("snippet.power-shell"), action: () => copyLogSnippet(entry.id, "power-shell") },
                ])
              }
            >
              {t("snippet.button")} ▾
            </button>
          )}
        </div>
      </div>
      <div className="sent-url mono">{entry.url}</div>
      {side === "response" && entry.error && <div className="banner error">{entry.error}</div>}
      <Split id="log-detail" vertical initial={0.3}>
        <div className="scroll">
          <HeaderTable rows={headers} scroll={false} />
        </div>
        {body ? <XmlEditor value={body} readOnly dark={dark} fontSize={fontSize} /> : <div className="empty-hint">{t("log.noBody")}</div>}
      </Split>
    </div>
  );
}

export function LogPanel() {
  const { t } = useTranslation();
  const { entries, selectedId, select, clear, toggle } = useLog();
  const logToFile = useStore((s) => s.settings?.log_to_file ?? false);
  const [text, setText] = useState("");
  const [kind, setKind] = useState<"all" | "soap" | "wsdl">("all");
  const [onlyFailed, setOnlyFailed] = useState(false);
  // "" = all, "-" = requests sent without an environment.
  const [envFilter, setEnvFilter] = useState("");
  const projectEnvs = useStore((s) => s.project?.file.environments);
  // Project environments plus any that only appear in the log (e.g. renamed since).
  const envOptions = useMemo(() => {
    const names = new Set((projectEnvs ?? []).map((e) => e.name));
    for (const e of entries) if (e.environment) names.add(e.environment);
    return [...names].sort();
  }, [entries, projectEnvs]);

  const visible = useMemo(() => {
    const q = text.trim().toLowerCase();
    return entries
      .filter((e) => kind === "all" || e.kind === kind)
      .filter((e) => !onlyFailed || isFailure(e))
      .filter((e) => envFilter === "" || (envFilter === "-" ? !e.environment : e.environment === envFilter))
      .filter(
        (e) =>
          !q ||
          e.url.toLowerCase().includes(q) ||
          [e.service, e.operation, e.request].some((x) => x?.toLowerCase().includes(q)) ||
          String(e.status).includes(q),
      )
      .reverse();
  }, [entries, text, kind, onlyFailed, envFilter]);

  const selected = entries.find((e) => e.id === selectedId) ?? visible[0];

  const openRequest = (e: LogEntry) => {
    if (!e.service || !e.operation || !e.request) return;
    const ref = { service: e.service, operation: e.operation, name: e.request };
    if (findRequest(useStore.getState().project, ref)) useStore.getState().openTab(ref);
  };

  return (
    <div className="log-panel">
      <div className="pane-bar">
        <div className="row">
          <b>{t("log.title")}</b>
          <input className="log-filter" placeholder={t("filter")} value={text} onChange={(e) => setText(e.target.value)} />
          <select value={kind} onChange={(e) => setKind(e.target.value as typeof kind)}>
            <option value="all">{t("log.all")}</option>
            <option value="soap">SOAP</option>
            <option value="wsdl">WSDL / XSD</option>
          </select>
          <select value={envFilter} onChange={(e) => setEnvFilter(e.target.value)} title={t("env.label")}>
            <option value="">{t("log.allEnvs")}</option>
            <option value="-">{t("log.noEnv")}</option>
            {envOptions.map((e) => (
              <option key={e} value={e}>
                {e}
              </option>
            ))}
          </select>
          <label className="check">
            <input type="checkbox" checked={onlyFailed} onChange={(e) => setOnlyFailed(e.target.checked)} />
            {t("log.onlyFailed")}
          </label>
        </div>
        <div className="row">
          {logToFile && <span className="hint">{t("log.fileOn")}</span>}
          <button
            className="small"
            onClick={() =>
              attempt(async () => {
                await revealItemInDir(await api.logFilePath());
              })
            }
          >
            {t("log.openFolder")}
          </button>
          <button
            className="small"
            onClick={() =>
              attempt(async () => {
                await api.clearTrafficLog();
                clear();
              })
            }
          >
            {t("log.clear")}
          </button>
          <button className="icon" title={t("tabs.close")} onClick={() => toggle(false)}>
            ✕
          </button>
        </div>
      </div>
      <Split id="log" initial={0.45}>
        <div className="scroll log-list">
          {visible.length === 0 && <div className="empty-hint">{entries.length ? t("noMatches") : t("log.empty")}</div>}
          <table>
            <tbody>
              {visible.map((e) => {
                const st = statusLabel(e, t);
                return (
                  <tr
                    key={e.id}
                    className={e.id === selected?.id ? "active" : ""}
                    onClick={() => select(e.id)}
                    onDoubleClick={() => openRequest(e)}
                    title={e.url}
                  >
                    <td className="time mono">{new Date(e.time).toLocaleTimeString()}</td>
                    <td>
                      <span className={`status ${st.cls}`}>{st.text}</span>
                    </td>
                    <td className="kind">{e.kind === "soap" ? "SOAP" : "WSDL"}</td>
                    <td className="env">{e.environment ?? ""}</td>
                    <td className="target">{e.kind === "soap" ? `${e.operation} · ${e.request}` : e.url.split(/[/\\]/).pop()}</td>
                    <td className="num">{e.elapsed_ms} ms</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
        {selected ? <Detail key={selected.id} entry={selected} /> : <div className="empty-hint">{t("log.select")}</div>}
      </Split>
    </div>
  );
}

/** Bottom dock with a draggable top edge; height is remembered. */
export function LogDock({ children }: { children: React.ReactNode }) {
  const [height, setHeight] = useState(() => {
    try {
      const v = Number(localStorage.getItem("log-dock-height"));
      if (v >= 120) return v;
    } catch {
      /* storage unavailable */
    }
    return 280;
  });
  const startDrag = (e: React.PointerEvent) => {
    e.preventDefault();
    const startY = e.clientY;
    const startH = height;
    let last = startH;
    const move = (ev: PointerEvent) => {
      last = Math.max(120, Math.min(window.innerHeight - 160, startH + (startY - ev.clientY)));
      setHeight(last);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      document.body.classList.remove("dragging-row");
      try {
        localStorage.setItem("log-dock-height", String(last));
      } catch {
        /* ignore */
      }
    };
    document.body.classList.add("dragging-row");
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };
  return (
    <div className="log-dock" style={{ height }}>
      <div className="log-dock-handle" onPointerDown={startDrag} />
      {children}
    </div>
  );
}
