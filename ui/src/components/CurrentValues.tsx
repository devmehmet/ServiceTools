import { useTranslation } from "react-i18next";
import { extractApi } from "../api";
import { attempt, useStore } from "../store";
import type { Project } from "../types";

export const sessionKey = (env: string | null) => env ?? "";

/** The defined (non-session) value of `name` as seen in `env`, if any. */
export function definedValue(p: Project, env: string | null, name: string): string | undefined {
  if (env) {
    const local = p.local.environments[env]?.[name];
    if (local !== undefined) return local;
    const shared = p.file.environments.find((e) => e.name === env)?.variables[name];
    if (shared !== undefined) return shared;
  }
  return p.local.variables[name] ?? p.file.variables[name];
}

export function formatTime(at: string) {
  const d = new Date(at);
  return Number.isNaN(d.getTime()) ? at : d.toLocaleTimeString();
}

const short = (v: string) => (v.length > 48 ? `${v.slice(0, 48)}…` : v);

/**
 * Values taken from responses ("current values") for one environment, next to the
 * defined values they override, with Reset / Make permanent.
 */
export function CurrentValues(props: {
  env: string | null;
  /** Called after a value was made permanent (lets an open settings dialog update its copy). */
  onPersisted?: (name: string, value: string, target: "local" | "shared") => void;
  /** Override the defined-value lookup (e.g. with unsaved dialog state). */
  defined?: (name: string) => string | undefined;
}) {
  const { t } = useTranslation();
  const project = useStore((s) => s.project)!;
  const values = project.session[sessionKey(props.env)] ?? {};
  const names = Object.keys(values).sort();
  if (!names.length) return null;

  const reset = (name: string) =>
    void attempt(() => extractApi.resetValue(props.env, name)).then((p) => p && useStore.getState().setProject(p));
  const persist = (name: string, target: "local" | "shared") => {
    const value = values[name].value;
    void attempt(() => extractApi.persist(props.env, name, target)).then((p) => {
      if (!p) return;
      useStore.getState().setProject(p);
      props.onPersisted?.(name, value, target);
      useStore.getState().toast("success", t(target === "local" ? "current.persistedLocal" : "current.persistedShared", { name }));
    });
  };

  return (
    <div className="current-values">
      <div className="row spread">
        <h4>⟳ {t("current.title")}</h4>
        <button
          className="small"
          onClick={() => void attempt(() => extractApi.clear(props.env, false)).then((p) => p && useStore.getState().setProject(p))}
        >
          {t("current.resetAll")}
        </button>
      </div>
      <p className="hint">{t("current.hint")}</p>
      <table className="current-table">
        <thead>
          <tr>
            <th>{t("name")}</th>
            <th>{t("current.current")}</th>
            <th>{t("current.defined")}</th>
            <th>{t("current.origin")}</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {names.map((name) => {
            const v = values[name];
            const def = (props.defined ?? ((n: string) => definedValue(project, props.env, n)))(name);
            return (
              <tr key={name}>
                <td className="mono">{name}</td>
                <td className="mono current" title={v.value}>
                  {short(v.value)}
                </td>
                <td className="mono defined" title={def ?? ""}>
                  {def === undefined ? <span className="hint">{t("current.notDefined")}</span> : short(def)}
                </td>
                <td className="hint" title={v.origin}>
                  {v.origin} · {formatTime(v.at)}
                </td>
                <td className="actions">
                  <button className="small" title={t("current.resetHint")} onClick={() => reset(name)}>
                    ↺ {t("current.reset")}
                  </button>
                  <button className="small" title={t("current.persistLocalHint")} onClick={() => persist(name, "local")}>
                    ⤓ {t("current.persistLocal")}
                  </button>
                  <button className="small" title={t("current.persistSharedHint")} onClick={() => persist(name, "shared")}>
                    ⤓ {t("current.persistShared")}
                  </button>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
