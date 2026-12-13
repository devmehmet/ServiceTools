import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { extractApi } from "../api";
import type { ExtractResult, Extractor, ExtractSource } from "../types";

type From = ExtractSource["from"];

export interface PreviewResponse {
  status: number;
  headers: [string, string][];
  body: string;
}

function exprOf(e: Extractor): string {
  switch (e.from) {
    case "element":
      return e.path;
    case "xpath":
      return e.expr;
    case "regex":
      return e.pattern;
    case "header":
      return e.name;
    case "status":
      return "";
  }
}

function withExpr(e: Extractor, from: From, value: string): Extractor {
  const base = { variable: e.variable, disabled: e.disabled };
  switch (from) {
    case "element":
      return { ...base, from, path: value };
    case "xpath":
      return { ...base, from, expr: value };
    case "regex":
      return { ...base, from, pattern: value };
    case "header":
      return { ...base, from, name: value };
    case "status":
      return { ...base, from };
  }
}

const PLACEHOLDER: Record<From, string> = {
  element: "LoginResponse/Token",
  xpath: "//Item[Price > 10]/Id",
  regex: "<Token>([^<]+)</Token>",
  header: "Set-Cookie",
  status: "",
};

/** Suggest a variable name from a path: "LoginResponse/Token" -> "token". */
export function variableNameFor(path: string): string {
  const last = path.split(/[/\\>]/).map((s) => s.trim()).filter(Boolean).pop() ?? "value";
  const local = last.replace(/\[.*\]$/, "").split(":").pop() ?? "value";
  return local.charAt(0).toLowerCase() + local.slice(1);
}

export function newExtractor(path = ""): Extractor {
  return { variable: path ? variableNameFor(path) : "", from: "element", path, disabled: false };
}

/**
 * Rules that copy response values into session variables. With `preview`, each rule
 * shows the value it would take from that response.
 */
export function ExtractEditor(props: { value: Extractor[]; onChange: (v: Extractor[]) => void; preview?: PreviewResponse | null; lastResults?: ExtractResult[] }) {
  const { t } = useTranslation();
  const { value, onChange, preview } = props;
  const [live, setLive] = useState<ExtractResult[] | null>(null);

  useEffect(() => {
    setLive(null);
    if (!preview || !value.length) return;
    let alive = true;
    const timer = setTimeout(() => {
      extractApi
        .preview(value, preview.status, preview.headers, preview.body)
        .then((r) => alive && setLive(r))
        .catch(() => {});
    }, 250);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [value, preview]);

  const set = (i: number, e: Extractor) => onChange(value.map((x, j) => (j === i ? e : x)));

  return (
    <div className="extract-editor">
      <p className="hint">{t("extract.hint")}</p>
      {value.length > 0 && (
        <table className="extract-table">
          <thead>
            <tr>
              <th className="check" />
              <th>{t("extract.variable")}</th>
              <th>{t("extract.from")}</th>
              <th>{t("extract.expression")}</th>
              <th>{preview ? t("extract.preview") : ""}</th>
              <th className="action" />
            </tr>
          </thead>
          <tbody>
            {value.map((e, i) => {
              const r = live?.[i];
              const nameDup = !!e.variable && value.some((x, j) => j !== i && !x.disabled && x.variable === e.variable);
              return (
                <tr key={i} className={e.disabled ? "disabled" : ""}>
                  <td className="check">
                    <input type="checkbox" checked={!e.disabled} title={t("extract.enabled")} onChange={(ev) => set(i, { ...e, disabled: !ev.target.checked })} />
                  </td>
                  <td>
                    <div className="var-input">
                      <span className="mono">${"{"}</span>
                      <input className="mono" placeholder="token" value={e.variable} onChange={(ev) => set(i, { ...e, variable: ev.target.value.replace(/[${}\s]/g, "") })} />
                      <span className="mono">{"}"}</span>
                    </div>
                    {nameDup && <div className="field-error">{t("extract.duplicate")}</div>}
                  </td>
                  <td>
                    <select value={e.from} onChange={(ev) => set(i, withExpr(e, ev.target.value as From, exprOf(e)))}>
                      {(["element", "xpath", "regex", "header", "status"] as From[]).map((f) => (
                        <option key={f} value={f}>
                          {t(`extract.source.${f}`)}
                        </option>
                      ))}
                    </select>
                  </td>
                  <td>
                    {e.from !== "status" && (
                      <input
                        className="mono full"
                        placeholder={PLACEHOLDER[e.from]}
                        title={t(`extract.help.${e.from}`)}
                        value={exprOf(e)}
                        onChange={(ev) => set(i, withExpr(e, e.from, ev.target.value))}
                      />
                    )}
                  </td>
                  <td className="extract-preview">
                    {r &&
                      (r.error ? (
                        <span className="fail" title={r.error}>
                          ✗ {r.error}
                        </span>
                      ) : r.value != null ? (
                        <span className="pass" title={r.value}>
                          ✓ <code>{r.value.length > 40 ? `${r.value.slice(0, 40)}…` : r.value}</code>
                        </span>
                      ) : (
                        <span className="fail">✗ {t("extract.notFound")}</span>
                      ))}
                  </td>
                  <td className="action">
                    <button className="icon" title={t("remove")} onClick={() => onChange(value.filter((_, j) => j !== i))}>
                      ✕
                    </button>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      <button className="link" onClick={() => onChange([...value, newExtractor()])}>
        + {t("extract.add")}
      </button>
      {!preview && value.length > 0 && <p className="hint">{t("extract.sendToPreview")}</p>}
      {props.lastResults && props.lastResults.length > 0 && (
        <p className="hint">
          {t("extract.lastSet")}{" "}
          {props.lastResults
            .filter((r) => r.value != null)
            .map((r) => `\${${r.variable}} = ${r.value!.length > 30 ? `${r.value!.slice(0, 30)}…` : r.value}`)
            .join(" · ") || t("extract.nothingSet")}
        </p>
      )}
    </div>
  );
}
