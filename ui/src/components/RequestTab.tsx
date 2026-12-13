import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { attempt, bodyOf, editedVariant, isDirty, useStore, withBody, type Tab } from "../store";
import { api, copyText, errorText, extractApi } from "../api";
import { XmlEditor, type PathAction, type VarLabels } from "./XmlEditor";
import { ExtractEditor, newExtractor } from "./ExtractEditor";
import { Split } from "./Split";
import { AuthSettingEditor, HeadersEditor, VariablesEditor } from "./Editors";
import { compareWithDefault, copySnippet, createOverride, formatXml, regenerateSample, removeOverride } from "../actions";
import { openMenu } from "./ContextMenu";
import { CameraIcon } from "./icons";
import { copyShot, saveShot, type ShotLayout } from "../screenshot";
import { HeaderTable } from "./HeaderTable";
import { CookieTable, responseCookies } from "./CookieTable";
import { formatTime } from "./CurrentValues";
import { isDark, onThemeChange } from "../theme";
import type { PreparedRequest, Request, ResolvedVariable, SendResult } from "../types";

function useDark() {
  const [dark, setDark] = useState(isDark());
  useEffect(() => {
    const off = onThemeChange(() => setDark(isDark()));
    return () => {
      off();
    };
  }, []);
  return dark;
}

function useVarLabels(): VarLabels {
  const { t, i18n } = useTranslation();
  return useMemo(
    () => ({
      missing: t("vars.unresolved"),
      sources: {
        project: t("vars.source.project"),
        "project-local": t("vars.source.projectLocal"),
        session: t("vars.source.session"),
        environment: t("vars.source.environment"),
        "environment-local": t("vars.source.environmentLocal"),
        request: t("vars.source.request"),
      },
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [i18n.language],
  );
}

/** Variables as seen by `request` in `environment`, refreshed when anything relevant changes. */
function useResolvedVariables(environment: string | null, request: Request) {
  const project = useStore((s) => s.project);
  const [vars, setVars] = useState<ResolvedVariable[] | null>(null);
  const reqVars = JSON.stringify(request.settings.variables);
  useEffect(() => {
    let alive = true;
    api
      .resolveVariables(environment, request)
      .then((v) => alive && setVars(v))
      .catch(() => alive && setVars(null));
    return () => {
      alive = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [environment, project, reqVars]);
  return vars;
}

/** Screenshot menu: copy to clipboard or save as PNG; request and response side by side by default. */
function shotMenu(e: React.MouseEvent, tab: Tab, t: (k: string) => string) {
  const noResponse = !tab.response;
  const layouts: [ShotLayout, string][] = [
    ["both", t("shot.both")],
    ["request", t("shot.requestOnly")],
    ["response", t("shot.responseOnly")],
  ];
  const items = (run: (tab: Tab, l: ShotLayout) => Promise<void>) =>
    layouts.map(([l, label]) => ({
      label: `   ${label}`,
      shortcut: run === copyShot && l === "both" ? "Ctrl+Shift+C" : undefined,
      disabled: noResponse && l !== "request",
      action: () => void run(useStore.getState().tabs.find((x) => x.key === tab.key) ?? tab, l),
    }));
  openMenu(e, [
    { label: t("shot.copy"), disabled: true },
    ...items(copyShot),
    { separator: true, label: "" },
    { label: t("shot.save"), disabled: true },
    ...items(saveShot),
  ]);
}

/** "Copy as curl / PowerShell" menu. `env` defaults to the global environment. */
function snippetMenu(e: React.MouseEvent, key: string, t: (k: string) => string, env?: string | null) {
  openMenu(e, [
    { label: t("snippet.curl-bash"), action: () => copySnippet(key, "curl-bash", env) },
    { label: t("snippet.power-shell"), action: () => copySnippet(key, "power-shell", env) },
    { separator: true, label: "" },
    { label: t("snippet.secretsNote"), disabled: true },
  ]);
}

function formatSize(n: number) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}


function ResponsePane({
  result,
  sending,
  dark,
  fontSize,
  pathActions,
  tabKey,
}: {
  tabKey: string;
  result: SendResult | null;
  sending: boolean;
  dark: boolean;
  fontSize: number;
  pathActions?: PathAction[];
}) {
  const { t } = useTranslation();
  const [view, setView] = useState<"pretty" | "raw" | "headers" | "cookies" | "sent">("pretty");
  const navResponse = { tab: tabKey, part: `response-${view}` };
  const cookies = useMemo(() => (result ? responseCookies(result.headers) : []), [result]);

  let status = null;
  if (sending) status = <span className="status pending">{t("response.sending")}</span>;
  else if (result?.cancelled) status = <span className="status warn">{t("response.cancelled")}</span>;
  else if (result?.error) status = <span className="status error">{t("response.failed")}</span>;
  else if (result) {
    const cls = result.soap_fault || result.status >= 400 ? "error" : "ok";
    status = (
      <span className={`status ${cls}`}>
        {result.status} {result.status_text}
        {result.soap_fault ? " · SOAP Fault" : ""}
      </span>
    );
  }

  const bodyText = result ? (view === "pretty" ? (result.pretty ?? result.body) : result.body) : "";

  return (
    <div className="pane">
      <div className="pane-bar">
        <div className="subtabs">
          {(["pretty", "raw", "headers", "cookies", "sent"] as const).map((k) => (
            <button key={k} className={view === k ? "active" : ""} onClick={() => setView(k)}>
              {t(`response.${k}`)}
              {k === "cookies" && cookies.length > 0 && <span className="count">{cookies.length}</span>}
            </button>
          ))}
        </div>
        <div className="pane-meta">
          {status}
          {result && !result.error && !result.cancelled && (
            <>
              <span>{result.elapsed_ms} ms</span>
              <span>{formatSize(result.size)}</span>
            </>
          )}
          {result && (
            <button
              className="small"
              title={t("edit.copyView")}
              onClick={() => {
                const text =
                  view === "headers"
                    ? result.headers.map(([k, v]) => `${k}: ${v}`).join("\n")
                    : view === "cookies"
                      ? cookies.map((c) => `${c.name}=${c.value}`).join("\n")
                      : view === "sent"
                      ? `POST ${result.url}\n${result.request_headers.map(([k, v]) => `${k}: ${v}`).join("\n")}\n\n${result.request_body}`
                      : bodyText;
                void attempt(() => copyText(text).then(() => true)).then((ok) => ok && useStore.getState().toast("success", t("edit.copied")));
              }}
            >
              {t("edit.copy")}
            </button>
          )}
        </div>
      </div>
      {result && result.warnings.length > 0 && <div className="banner warn">{result.warnings.join(" · ")}</div>}
      {result?.error && <div className="banner error">{result.error}</div>}
      {result && result.extracted.length > 0 && (
        <div className="banner extracted">
          {t("extract.taken")}{" "}
          {result.extracted.map((x) => (
            <span key={x.variable} className={x.value != null ? "pass" : "fail"} title={x.error ?? x.value ?? ""}>
              ${"{"}
              {x.variable}
              {"}"} {x.value != null ? `= ${x.value.length > 30 ? `${x.value.slice(0, 30)}…` : x.value}` : `✗ ${t("extract.notFound")}`}
            </span>
          ))}
        </div>
      )}
      <div className="pane-body">
        {!result && !sending && <div className="empty-hint">{t("response.empty")}</div>}
        {result && (view === "pretty" || view === "raw") && <XmlEditor value={bodyText} readOnly dark={dark} fontSize={fontSize} pathActions={pathActions} nav={navResponse} />}
        {result && view === "headers" && <HeaderTable rows={result.headers} />}
        {result && view === "cookies" && <CookieTable cookies={cookies} />}
        {result && view === "sent" && (
          <Split id="sent" vertical initial={0.3}>
            <div className="scroll">
              <div className="sent-url mono">POST {result.url}</div>
              <HeaderTable rows={result.request_headers} />
            </div>
            <XmlEditor value={result.request_body} readOnly dark={dark} fontSize={fontSize} />
          </Split>
        )}
      </div>
    </div>
  );
}

/** Exactly what would be sent, for any environment, without sending. */
function PreviewPane({ tab, initialEnv, dark, fontSize }: { tab: Tab; initialEnv: string | null; dark: boolean; fontSize: number }) {
  const { t } = useTranslation();
  const project = useStore((s) => s.project)!;
  const [env, setEnv] = useState<string | null>(initialEnv);
  const [reveal, setReveal] = useState(false);
  const [preview, setPreview] = useState<PreparedRequest | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => setEnv(initialEnv), [initialEnv]);

  useEffect(() => {
    let alive = true;
    const timer = setTimeout(() => {
      api
        .previewRequest(tab.service, tab.operation, env, tab.draft, reveal)
        .then((p) => {
          if (!alive) return;
          setPreview(p);
          setError(null);
        })
        .catch((e) => alive && setError(errorText(e)));
    }, 300);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [tab.service, tab.operation, tab.draft, env, reveal, project]);

  const usesOverride = !!env && env in tab.draft.env_bodies;
  return (
    <div className="pane">
      <div className="preview-bar">
        <label className="env-select">
          <span>{t("env.label")}</span>
          <select value={env ?? ""} onChange={(e) => setEnv(e.target.value || null)}>
            <option value="">{t("env.none")}</option>
            {project.file.environments.map((e) => (
              <option key={e.name} value={e.name}>
                {e.name}
                {e.name in tab.draft.env_bodies ? " ●" : ""}
              </option>
            ))}
          </select>
        </label>
        <span className="hint">{usesOverride ? t("preview.usesOverride", { env }) : t("preview.usesDefault")}</span>
        <label className="check push-right">
          <input type="checkbox" checked={reveal} onChange={(e) => setReveal(e.target.checked)} />
          {t("preview.reveal")}
        </label>
        <button className="small" onClick={(e) => snippetMenu(e, tab.key, t, env)}>
          {t("snippet.button")} ▾
        </button>
      </div>
      {error && <div className="banner error">{error}</div>}
      {preview && preview.warnings.length > 0 && <div className="banner warn">{preview.warnings.join(" · ")}</div>}
      {preview && (
        <Split id="preview" vertical initial={0.3}>
          <div className="scroll">
            <div className="sent-url mono">POST {preview.url}</div>
            <HeaderTable rows={preview.headers} />
            <p className="hint padded">{t("preview.note")}</p>
          </div>
          <XmlEditor value={preview.body} readOnly dark={dark} fontSize={fontSize} />
        </Split>
      )}
    </div>
  );
}

/** Variant chips + explanation of which body is edited / sent. */
function VariantBar({ tab }: { tab: Tab }) {
  const { t } = useTranslation();
  const project = useStore((s) => s.project)!;
  const environment = useStore((s) => s.environment);
  const setViewEnv = useStore((s) => s.setViewEnv);
  const envNames = project.file.environments.map((e) => e.name);
  const overrides = Object.keys(tab.draft.env_bodies);
  const orphans = overrides.filter((o) => !envNames.includes(o));
  if (envNames.length === 0 && overrides.length === 0) return null;

  const target = tab.viewEnv === undefined ? environment : tab.viewEnv;
  const edited = editedVariant(tab, environment);

  let banner;
  if (target && edited) {
    banner = (
      <>
        <span>{t("variant.editingOverride", { env: target })}</span>
        <button className="small" onClick={() => compareWithDefault(tab.key, target)}>
          {t("variant.compare")}
        </button>
        <button className="small danger" onClick={() => removeOverride(tab.key, target)}>
          {t("variant.remove", { env: target })}
        </button>
      </>
    );
  } else if (target) {
    banner = (
      <>
        <span>{t("variant.noOverride", { env: target })}</span>
        <button className="small" onClick={() => createOverride(tab.key, target)}>
          {t("variant.create", { env: target })}
        </button>
      </>
    );
  } else {
    banner = <span>{overrides.length ? t("variant.defaultWithOverrides", { envs: overrides.join(", ") }) : t("variant.defaultOnly")}</span>;
  }

  return (
    <div className="variant-bar">
      <div className="chips">
        <button className={`chip ${!target ? "active" : ""}`} onClick={() => setViewEnv(tab.key, null)}>
          {t("variant.default")}
        </button>
        {[...envNames, ...orphans].map((e) => (
          <button
            key={e}
            className={`chip ${target === e ? "active" : ""} ${orphans.includes(e) ? "orphan" : ""} ${e === environment ? "current" : ""}`}
            title={orphans.includes(e) ? t("variant.orphan") : e === environment ? t("variant.currentEnv") : ""}
            onClick={() => setViewEnv(tab.key, e)}
          >
            {e}
            {e in tab.draft.env_bodies && <span className="dot">●</span>}
          </button>
        ))}
      </div>
      <div className={`variant-info ${edited ? "override" : ""}`}>{banner}</div>
      {target !== environment && (
        <div className="variant-info variant-mismatch">
          <span>
            ⚠ {environment ? t("variant.mismatch", { view: target ?? t("variant.default"), env: environment }) : t("variant.mismatchNoEnv", { view: target })}
          </span>
          {target && !orphans.includes(target) && (
            <button className="small" onClick={() => useStore.getState().setEnvironment(target)}>
              {t("variant.selectEnv", { env: target })}
            </button>
          )}
        </div>
      )}
    </div>
  );
}

export function RequestTab({ tab }: { tab: Tab }) {
  const { t } = useTranslation();
  const dark = useDark();
  const varLabels = useVarLabels();
  const project = useStore((s) => s.project)!;
  const settings = useStore((s) => s.settings);
  const environment = useStore((s) => s.environment);
  const updateDraft = useStore((s) => s.updateDraft);
  const sendTab = useStore((s) => s.sendTab);
  const cancelTab = useStore((s) => s.cancelTab);
  const saveTab = useStore((s) => s.saveTab);
  const [sub, setSub] = useState<"body" | "headers" | "auth" | "variables" | "extract" | "options" | "preview">("body");
  const [effective, setEffective] = useState("");

  const service = project.services.find((s) => s.name === tab.service);
  const fontSize = settings?.editor_font_size ?? 13;
  const d = tab.draft;
  const sending = !!tab.sendingId;
  const variant = editedVariant(tab, environment);
  // Variables follow the environment whose body is being looked at.
  const varsEnv = typeof tab.viewEnv === "string" ? tab.viewEnv : environment;
  const variables = useResolvedVariables(varsEnv, d);

  // Show which endpoint will be used when there is no per-request override.
  useEffect(() => {
    let alive = true;
    const timer = setTimeout(() => {
      api
        .effectiveEndpoint(tab.service, environment, { ...d, settings: { ...d.settings, endpoint: null } })
        .then((e) => alive && setEffective(e))
        .catch(() => alive && setEffective(""));
    }, 150);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [tab.service, environment, project, d]);

  const setSettings = (patch: Partial<typeof d.settings>) => updateDraft(tab.key, (r) => ({ ...r, settings: { ...r.settings, ...patch } }));
  const counts = {
    headers: d.settings.headers.filter((h) => h.enabled).length,
    variables: Object.keys(d.settings.variables).length,
    auth: d.settings.auth.mode !== "inherit" ? 1 : 0,
    extract: d.settings.extract.filter((e) => !e.disabled).length,
  };
  const soapAction = service?.operation_list.find((o) => o.name === tab.operation)?.soap_action;
  const sentOverride = !!environment && environment in d.env_bodies;

  return (
    <div className="request-tab">
      <div className="request-bar">
        <span className="method">POST</span>
        <input
          className="endpoint mono"
          list={`endpoints-${tab.key}`}
          value={d.settings.endpoint ?? ""}
          placeholder={effective || t("request.endpointPlaceholder")}
          title={t("request.endpointHint")}
          onChange={(e) => setSettings({ endpoint: e.target.value || null })}
        />
        <datalist id={`endpoints-${tab.key}`}>
          {service?.endpoints.map((e) => <option key={e} value={e} />)}
        </datalist>
        {sending ? (
          <button className="danger" onClick={() => cancelTab(tab.key)}>
            {t("cancel")}
          </button>
        ) : (
          <button
            className="primary send"
            onClick={() => sendTab(tab.key)}
            title={`Ctrl+Enter · ${sentOverride ? t("variant.sendsOverride", { env: environment }) : t("variant.sendsDefault")}`}
          >
            ▶ {t("send")}
            {sentOverride && <span className="send-variant">{environment}</span>}
          </button>
        )}
        <button onClick={() => saveTab(tab.key)} disabled={!isDirty(tab)} title="Ctrl+S">
          {t("save")}
        </button>
        <button title={t("snippet.title")} onClick={(e) => snippetMenu(e, tab.key, t)}>
          {t("snippet.button")} ▾
        </button>
        <button className="shot-btn" title={t("shot.title")} onClick={(e) => shotMenu(e, tab, t)}>
          <CameraIcon /> ▾
        </button>
      </div>
      <div className="request-path">
        {tab.service} › {tab.operation} › <b>{tab.name}</b>
        {soapAction && <span className="soap-action mono">SOAPAction: {soapAction}</span>}
      </div>
      <Split id="req-resp" initial={0.5}>
        <div className="pane">
          <div className="pane-bar">
            <div className="subtabs">
              {(["body", "headers", "auth", "variables", "extract", "options", "preview"] as const).map((k) => (
                <button key={k} className={sub === k ? "active" : ""} onClick={() => setSub(k)}>
                  {t(`request.tab.${k}`)}
                  {(k === "headers" || k === "auth" || k === "variables" || k === "extract") && counts[k] > 0 && <span className="count">{counts[k]}</span>}
                </button>
              ))}
            </div>
            {sub === "body" && (
              <div className="pane-actions">
                <button className="small" onClick={() => formatXml(tab.key)} title="Ctrl+Shift+F">
                  {t("request.format")}
                </button>
                <button className="small" onClick={() => regenerateSample(tab.key)} disabled={!service?.definition}>
                  {t("request.regenerate")}
                </button>
              </div>
            )}
          </div>
          {sub === "body" && <VariantBar tab={tab} />}
          <div className="pane-body">
            {sub === "body" && (
              <XmlEditor
                value={bodyOf(d, variant)}
                onChange={(body) => updateDraft(tab.key, (r) => withBody(r, variant, body))}
                dark={dark}
                fontSize={fontSize}
                variables={variables}
                varLabels={varLabels}
                nav={{ tab: tab.key, part: "body" }}
              />
            )}
            {sub === "headers" && (
              <div className="scroll padded">
                <p className="hint">{t("request.headersHint")}</p>
                <HeadersEditor value={d.settings.headers} onChange={(headers) => setSettings({ headers })} />
              </div>
            )}
            {sub === "auth" && (
              <div className="scroll padded">
                <AuthSettingEditor
                  value={d.settings.auth}
                  onChange={(auth) => setSettings({ auth })}
                  profiles={project.file.auth_profiles.map((p) => p.name)}
                  allowInherit
                />
              </div>
            )}
            {sub === "variables" && (
              <div className="scroll padded">
                <p className="hint">{t("request.variablesHint")}</p>
                <VariablesEditor value={d.settings.variables} onChange={(variables) => setSettings({ variables })} />
                {variables && variables.length > 0 && (
                  <>
                    <div className="row spread">
                      <h4>{t("vars.effective", { env: varsEnv ?? t("env.none") })}</h4>
                      {variables.some((v) => v.source === "session") && (
                        <button
                          className="small"
                          title={t("extract.clearHint")}
                          onClick={() =>
                            void attempt(() => extractApi.clear(varsEnv, false)).then((p) => p && useStore.getState().setProject(p))
                          }
                        >
                          {t("extract.clear")}
                        </button>
                      )}
                    </div>
                    <table className="readonly-table effective-vars">
                      <tbody>
                        {variables.map((v) => (
                          <tr key={v.name} className={v.source === "session" ? "session" : ""}>
                            <th className="mono">{v.name}</th>
                            <td className="mono">
                              {v.value}
                              {v.overrides && (
                                <div className="overridden">
                                  {t("current.overrides", { source: varLabels.sources[v.overrides[1]] })} <code>{v.overrides[0]}</code>
                                </div>
                              )}
                            </td>
                            <td className="hint">
                              {v.source === "session" ? "⟳ " : ""}
                              {varLabels.sources[v.source]}
                              {v.origin && (
                                <div>
                                  {v.origin} · {v.at ? formatTime(v.at) : ""}
                                </div>
                              )}
                            </td>
                            <td className="actions">
                              {v.source === "session" && (
                                <>
                                  <button
                                    className="small"
                                    title={t("current.resetHint")}
                                    onClick={() =>
                                      void attempt(() => extractApi.resetValue(varsEnv, v.name)).then((p) => p && useStore.getState().setProject(p))
                                    }
                                  >
                                    ↺
                                  </button>
                                  <button
                                    className="small"
                                    title={t("current.persistLocalHint")}
                                    onClick={() =>
                                      void attempt(() => extractApi.persist(varsEnv, v.name, "local")).then((p) => {
                                        if (!p) return;
                                        useStore.getState().setProject(p);
                                        useStore.getState().toast("success", t("current.persistedLocal", { name: v.name }));
                                      })
                                    }
                                  >
                                    ⤓
                                  </button>
                                </>
                              )}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </>
                )}
              </div>
            )}
            {sub === "options" && (
              <div className="scroll padded">
                <div className="grid2">
                  <label>{t("request.timeout")}</label>
                  <input
                    type="number"
                    min={1}
                    placeholder={String(Math.round((settings?.timeout_ms ?? 60000) / 1000))}
                    value={d.settings.timeout_ms ? Math.round(d.settings.timeout_ms / 1000) : ""}
                    onChange={(e) => setSettings({ timeout_ms: e.target.value ? Number(e.target.value) * 1000 : null })}
                  />
                </div>
              </div>
            )}
            {sub === "preview" && <PreviewPane tab={tab} initialEnv={varsEnv} dark={dark} fontSize={fontSize} />}
            {sub === "extract" && (
              <div className="scroll padded">
                <ExtractEditor
                  value={d.settings.extract}
                  onChange={(extract) => setSettings({ extract })}
                  preview={tab.response && !tab.response.error && !tab.response.cancelled ? { status: tab.response.status, headers: tab.response.headers, body: tab.response.body } : null}
                  lastResults={tab.response?.extracted}
                />
              </div>
            )}
          </div>
        </div>
        <ResponsePane
          tabKey={tab.key}
          result={tab.response}
          sending={sending}
          dark={dark}
          fontSize={fontSize}
          pathActions={[
            {
              label: t("extract.assign"),
              run: (path) => {
                setSettings({ extract: [...d.settings.extract, newExtractor(path)] });
                setSub("extract");
              },
            },
          ]}
        />
      </Split>
    </div>
  );
}
