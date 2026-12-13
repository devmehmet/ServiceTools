import i18n from "../i18n";
import { copyText } from "../api";
import { openMenu } from "./ContextMenu";

const copy = (text: string) => void copyText(text).catch(() => {});

export interface Cookie {
  name: string;
  value: string;
  domain?: string;
  path?: string;
  expires?: string;
  maxAge?: string;
  secure: boolean;
  httpOnly: boolean;
  sameSite?: string;
  /** The Set-Cookie header value as received. */
  raw: string;
}

/** Parse one Set-Cookie header value. */
export function parseSetCookie(raw: string): Cookie {
  const [pair, ...attrs] = raw.split(";");
  const eq = pair.indexOf("=");
  const cookie: Cookie = {
    name: (eq < 0 ? pair : pair.slice(0, eq)).trim(),
    value: eq < 0 ? "" : pair.slice(eq + 1).trim(),
    secure: false,
    httpOnly: false,
    raw,
  };
  for (const a of attrs) {
    const i = a.indexOf("=");
    const key = (i < 0 ? a : a.slice(0, i)).trim().toLowerCase();
    const val = i < 0 ? "" : a.slice(i + 1).trim();
    if (key === "domain") cookie.domain = val;
    else if (key === "path") cookie.path = val;
    else if (key === "expires") cookie.expires = val;
    else if (key === "max-age") cookie.maxAge = val;
    else if (key === "secure") cookie.secure = true;
    else if (key === "httponly") cookie.httpOnly = true;
    else if (key === "samesite") cookie.sameSite = val;
  }
  return cookie;
}

/** Cookies set by a response, in header order. */
export function responseCookies(headers: [string, string][]): Cookie[] {
  return headers.filter(([k]) => k.toLowerCase() === "set-cookie").map(([, v]) => parseSetCookie(v));
}

/** Read-only table of the cookies a response sets. */
export function CookieTable({ cookies }: { cookies: Cookie[] }) {
  const t = i18n.t.bind(i18n);
  if (!cookies.length) return <div className="empty-hint">{t("cookies.none")}</div>;
  const all = cookies.map((c) => `Set-Cookie: ${c.raw}`).join("\n");
  const menu = (e: React.MouseEvent, c?: Cookie) => {
    const selection = window.getSelection()?.toString() ?? "";
    openMenu(e, [
      { label: t("edit.copy"), shortcut: "Ctrl+C", disabled: !selection, action: () => copy(selection) },
      ...(c
        ? [
            { separator: true, label: "" },
            { label: t("edit.copyValue"), action: () => copy(c.value) },
            { label: t("edit.copyName"), action: () => copy(c.name) },
            { label: t("cookies.copyPair"), action: () => copy(`${c.name}=${c.value}`) },
            { label: t("cookies.copyRaw"), action: () => copy(c.raw) },
          ]
        : []),
      { separator: true, label: "" },
      { label: t("cookies.copyAll"), action: () => copy(all) },
    ]);
  };
  const flags = (c: Cookie) => [c.secure && "Secure", c.httpOnly && "HttpOnly", c.sameSite && `SameSite=${c.sameSite}`].filter(Boolean).join(" · ");
  const expiry = (c: Cookie) => (c.maxAge != null ? `Max-Age=${c.maxAge}` : (c.expires ?? t("cookies.session")));
  return (
    <div className="scroll">
      <table className="readonly-table cookie-table" onContextMenu={(e) => menu(e)}>
        <thead>
          <tr>
            <th>{t("cookies.name")}</th>
            <th>{t("cookies.value")}</th>
            <th>Domain</th>
            <th>Path</th>
            <th>{t("cookies.expires")}</th>
            <th>{t("cookies.flags")}</th>
          </tr>
        </thead>
        <tbody>
          {cookies.map((c, i) => (
            <tr key={i} onContextMenu={(e) => menu(e, c)} title={c.raw}>
              <td className="mono">{c.name}</td>
              <td className="mono">{c.value}</td>
              <td>{c.domain ?? ""}</td>
              <td>{c.path ?? ""}</td>
              <td>{expiry(c)}</td>
              <td>{flags(c)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
