import { useEffect, useRef, useState } from "react";
// Small form editors shared by requests, services and project settings.

import { useTranslation } from "react-i18next";
import type { AuthConfig, AuthSetting, Header, SessionValue, WsSecurity } from "../types";

export function HeadersEditor({ value, onChange }: { value: Header[]; onChange: (h: Header[]) => void }) {
  const { t } = useTranslation();
  const set = (i: number, patch: Partial<Header>) => onChange(value.map((h, j) => (j === i ? { ...h, ...patch } : h)));
  return (
    <div className="kv">
      <table>
        <thead>
          <tr>
            <th className="check" />
            <th>{t("name")}</th>
            <th>{t("value")}</th>
            <th className="action" />
          </tr>
        </thead>
        <tbody>
          {value.map((h, i) => (
            <tr key={i}>
              <td className="check">
                <input type="checkbox" checked={h.enabled} onChange={(e) => set(i, { enabled: e.target.checked })} />
              </td>
              <td>
                <input value={h.name} onChange={(e) => set(i, { name: e.target.value })} placeholder="X-Header" />
              </td>
              <td>
                <input value={h.value} onChange={(e) => set(i, { value: e.target.value })} placeholder="${variable}" />
              </td>
              <td className="action">
                <button className="icon" title={t("remove")} onClick={() => onChange(value.filter((_, j) => j !== i))}>
                  ✕
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <button className="link" onClick={() => onChange([...value, { name: "", value: "", enabled: true }])}>
        + {t("addHeader")}
      </button>
    </div>
  );
}

/**
 * Edits a string map. Rows are kept as a list while editing, so two rows that
 * temporarily share a name (or an empty name) are never merged or lost; the map
 * passed to `onChange` uses the last row for a duplicated name, which is flagged.
 */
export function VariablesEditor(props: {
  value: Record<string, string>;
  onChange: (v: Record<string, string>) => void;
  secret?: boolean;
  keyPlaceholder?: string;
  /** Values taken from responses that currently override these definitions. */
  current?: Record<string, SessionValue>;
}) {
  const { t } = useTranslation();
  const [rows, setRows] = useState<[string, string][]>(() => Object.entries(props.value));
  const emitted = useRef(JSON.stringify(props.value));
  // Follow outside changes (e.g. "make permanent"), but not our own echoes.
  useEffect(() => {
    const json = JSON.stringify(props.value);
    if (json !== emitted.current) {
      emitted.current = json;
      setRows(Object.entries(props.value));
    }
  }, [props.value]);

  const write = (next: [string, string][]) => {
    setRows(next);
    const obj: Record<string, string> = {};
    for (const [k, v] of next) if (k.trim()) obj[k.trim()] = v;
    emitted.current = JSON.stringify(obj);
    props.onChange(obj);
  };
  const names = rows.map(([k]) => k.trim());
  return (
    <div className="kv">
      <table>
        <thead>
          <tr>
            <th>{t("name")}</th>
            <th>{t("value")}</th>
            <th className="action" />
          </tr>
        </thead>
        <tbody>
          {rows.map(([k, v], i) => {
            const dup = !!k.trim() && names.indexOf(k.trim()) !== i;
            const cur = props.current?.[k.trim()];
            return (
              <tr key={i}>
                <td>
                  <input
                    className={dup ? "invalid" : ""}
                    value={k}
                    placeholder={props.keyPlaceholder ?? "name"}
                    onChange={(e) => write(rows.map((r, j) => (j === i ? [e.target.value, r[1]] : r)))}
                  />
                  {dup && <div className="field-error">{t("vars.duplicate")}</div>}
                </td>
                <td>
                  <input
                    value={v}
                    type={props.secret ? "password" : "text"}
                    onChange={(e) => write(rows.map((r, j) => (j === i ? [r[0], e.target.value] : r)))}
                  />
                  {cur && (
                    <div className="current-note" title={`${cur.origin} · ${cur.at}`}>
                      ⟳ {t("current.overriddenBy")} <code>{cur.value.length > 40 ? `${cur.value.slice(0, 40)}…` : cur.value}</code>
                    </div>
                  )}
                </td>
                <td className="action">
                  <button className="icon" title={t("remove")} onClick={() => write(rows.filter((_, j) => j !== i))}>
                    ✕
                  </button>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <button
        className="link"
        onClick={() => {
          let n = 1;
          while (names.includes(`var${n}`)) n++;
          write([...rows, [`var${n}`, ""]]);
        }}
      >
        + {t("addVariable")}
      </button>
    </div>
  );
}

const emptyWss = (): WsSecurity => ({
  username: "",
  password: "",
  password_type: "text",
  add_nonce: true,
  add_created: true,
  timestamp_ttl: null,
  must_understand: true,
});

export function AuthConfigEditor({ value, onChange }: { value: AuthConfig; onChange: (v: AuthConfig) => void }) {
  const { t } = useTranslation();
  const wss = value.ws_security;
  const setWss = (patch: Partial<WsSecurity>) => onChange({ ...value, ws_security: { ...(wss ?? emptyWss()), ...patch } });
  return (
    <div className="auth-config">
      <fieldset>
        <legend>
          <label>
            <input
              type="checkbox"
              checked={!!value.basic}
              onChange={(e) => onChange({ ...value, basic: e.target.checked ? { username: "", password: "" } : null })}
            />
            {t("auth.basic")}
          </label>
        </legend>
        {value.basic && (
          <div className="grid2">
            <label>{t("auth.username")}</label>
            <input value={value.basic.username} onChange={(e) => onChange({ ...value, basic: { ...value.basic!, username: e.target.value } })} />
            <label>{t("auth.password")}</label>
            <input
              type="password"
              value={value.basic.password}
              placeholder="${password}"
              onChange={(e) => onChange({ ...value, basic: { ...value.basic!, password: e.target.value } })}
            />
          </div>
        )}
      </fieldset>

      <fieldset>
        <legend>
          <label>
            <input type="checkbox" checked={value.bearer != null} onChange={(e) => onChange({ ...value, bearer: e.target.checked ? "" : null })} />
            {t("auth.bearer")}
          </label>
        </legend>
        {value.bearer != null && (
          <div className="grid2">
            <label>{t("auth.token")}</label>
            <input value={value.bearer} placeholder="${token}" onChange={(e) => onChange({ ...value, bearer: e.target.value })} />
          </div>
        )}
      </fieldset>

      <fieldset>
        <legend>
          <label>
            <input type="checkbox" checked={!!wss} onChange={(e) => onChange({ ...value, ws_security: e.target.checked ? emptyWss() : null })} />
            {t("auth.wss")}
          </label>
        </legend>
        {wss && (
          <div className="grid2">
            <label>{t("auth.username")}</label>
            <input value={wss.username ?? ""} onChange={(e) => setWss({ username: e.target.value })} />
            <label>{t("auth.password")}</label>
            <input type="password" value={wss.password ?? ""} placeholder="${password}" onChange={(e) => setWss({ password: e.target.value })} />
            <label>{t("auth.passwordType")}</label>
            <select value={wss.password_type} onChange={(e) => setWss({ password_type: e.target.value as WsSecurity["password_type"] })}>
              <option value="text">PasswordText</option>
              <option value="digest">PasswordDigest</option>
            </select>
            <label>{t("auth.timestamp")}</label>
            <input
              type="number"
              min={0}
              placeholder={t("auth.noTimestamp")}
              value={wss.timestamp_ttl ?? ""}
              onChange={(e) => setWss({ timestamp_ttl: e.target.value === "" ? null : Number(e.target.value) })}
            />
            <span />
            <div className="checks">
              <label>
                <input type="checkbox" checked={wss.add_nonce} onChange={(e) => setWss({ add_nonce: e.target.checked })} /> Nonce
              </label>
              <label>
                <input type="checkbox" checked={wss.add_created} onChange={(e) => setWss({ add_created: e.target.checked })} /> Created
              </label>
              <label>
                <input type="checkbox" checked={wss.must_understand} onChange={(e) => setWss({ must_understand: e.target.checked })} /> mustUnderstand
              </label>
            </div>
          </div>
        )}
      </fieldset>
    </div>
  );
}

export function AuthSettingEditor(props: {
  value: AuthSetting;
  onChange: (v: AuthSetting) => void;
  profiles: string[];
  allowInherit: boolean;
}) {
  const { t } = useTranslation();
  const { value, onChange } = props;
  return (
    <div className="auth-setting">
      <div className="row">
        <select
          value={value.mode}
          onChange={(e) => {
            const mode = e.target.value as AuthSetting["mode"];
            if (mode === "profile") onChange({ mode, name: props.profiles[0] ?? "" });
            else if (mode === "custom") onChange({ mode });
            else onChange({ mode });
          }}
        >
          {props.allowInherit && <option value="inherit">{t("auth.inherit")}</option>}
          <option value="none">{t("auth.none")}</option>
          <option value="profile" disabled={props.profiles.length === 0}>
            {t("auth.profile")}
          </option>
          <option value="custom">{t("auth.custom")}</option>
        </select>
        {value.mode === "profile" && (
          <select value={value.name} onChange={(e) => onChange({ mode: "profile", name: e.target.value })}>
            {props.profiles.map((p) => (
              <option key={p}>{p}</option>
            ))}
          </select>
        )}
      </div>
      {value.mode === "custom" && (
        <AuthConfigEditor
          value={value}
          onChange={(c) => onChange({ mode: "custom", basic: c.basic, bearer: c.bearer, ws_security: c.ws_security })}
        />
      )}
      <p className="hint">{t("auth.hint")}</p>
    </div>
  );
}
