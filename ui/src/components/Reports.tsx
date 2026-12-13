import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";
import { getTauriVersion, getVersion } from "@tauri-apps/api/app";
import { Dialog, showDialog } from "../dialogs";
import { addWsdl } from "../actions";
import { attempt, useStore } from "../store";
import { api } from "../api";
import type { AppSettings, ImportReport } from "../types";
import { applyLanguage, applyTheme } from "../theme";

export function showImportReport(report: ImportReport) {
  return showDialog((close) => <ImportReportDialog report={report} close={close} />);
}

function ImportReportDialog({ report, close }: { report: ImportReport; close: () => void }) {
  const { t } = useTranslation();
  return (
    <Dialog title={t("import.reportTitle")} onClose={close} footer={<button className="primary" onClick={close}>{t("ok")}</button>}>
      <p>{t("import.summary", { services: report.services, requests: report.requests, variables: report.variables })}</p>
      {report.warnings.length > 0 && (
        <>
          <h4>{t("import.warnings")}</h4>
          <ul className="warnings">
            {report.warnings.map((w, i) => (
              <li key={i}>{w}</li>
            ))}
          </ul>
        </>
      )}
    </Dialog>
  );
}

function AddWsdlDialog({ close }: { close: () => void }) {
  const { t } = useTranslation();
  const [location, setLocation] = useState("");
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    if (!location.trim()) return;
    setBusy(true);
    const ok = await addWsdl(location.trim());
    setBusy(false);
    if (ok) close();
  };
  const browse = async () => {
    const f = await open({ title: t("wsdl.add"), filters: [{ name: "WSDL", extensions: ["wsdl", "xml", "svc", "asmx"] }, { name: "*", extensions: ["*"] }] });
    if (typeof f === "string") setLocation(f);
  };
  return (
    <Dialog
      title={t("wsdl.add")}
      onClose={() => !busy && close()}
      footer={
        <>
          <button onClick={close} disabled={busy}>
            {t("cancel")}
          </button>
          <button className="primary" onClick={submit} disabled={busy || !location.trim()}>
            {busy ? t("wsdl.loading") : t("wsdl.import")}
          </button>
        </>
      }
    >
      <label className="field-label">{t("wsdl.location")}</label>
      <div className="row">
        <input
          className="grow mono"
          autoFocus
          placeholder="https://host/service?wsdl"
          value={location}
          onChange={(e) => setLocation(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && submit()}
        />
        <button onClick={browse}>{t("browse")}</button>
      </div>
      <p className="hint">{t("wsdl.hint")}</p>
    </Dialog>
  );
}

export function showAddWsdl() {
  return showDialog((close) => <AddWsdlDialog close={close} />);
}

function AppSettingsDialog({ close }: { close: () => void }) {
  const { t } = useTranslation();
  const current = useStore((s) => s.settings)!;
  const [s, setS] = useState<AppSettings>(() => structuredClone(current));
  const save = async () => {
    const ok = await attempt(() => api.saveSettings(s).then(() => true));
    if (!ok) return;
    useStore.getState().setSettings(s);
    applyTheme(s.theme);
    applyLanguage(s.language);
    close();
  };
  return (
    <Dialog
      title={t("settings.title")}
      onClose={close}
      footer={
        <>
          <button onClick={close}>{t("cancel")}</button>
          <button className="primary" onClick={save}>
            {t("save")}
          </button>
        </>
      }
    >
      <div className="grid2">
        <label>{t("settings.language")}</label>
        <select value={s.language} onChange={(e) => setS({ ...s, language: e.target.value as AppSettings["language"] })}>
          <option value="auto">{t("settings.auto")}</option>
          <option value="en">English</option>
          <option value="tr">Türkçe</option>
        </select>
        <label>{t("settings.theme")}</label>
        <select value={s.theme} onChange={(e) => setS({ ...s, theme: e.target.value as AppSettings["theme"] })}>
          <option value="system">{t("settings.system")}</option>
          <option value="light">{t("settings.light")}</option>
          <option value="dark">{t("settings.dark")}</option>
        </select>
        <label>{t("settings.fontSize")}</label>
        <input type="number" min={9} max={24} value={s.editor_font_size} onChange={(e) => setS({ ...s, editor_font_size: Number(e.target.value) || 13 })} />
        <label>{t("settings.timeout")}</label>
        <input type="number" min={1} value={Math.round(s.timeout_ms / 1000)} onChange={(e) => setS({ ...s, timeout_ms: Math.max(1, Number(e.target.value)) * 1000 })} />
        <label>{t("settings.proxy")}</label>
        <input placeholder="http://proxy:8080" value={s.proxy} onChange={(e) => setS({ ...s, proxy: e.target.value })} />
        <span />
        <label className="check">
          <input type="checkbox" checked={s.accept_invalid_certs} onChange={(e) => setS({ ...s, accept_invalid_certs: e.target.checked })} />
          {t("settings.insecure")}
        </label>
        <span />
        <label className="check">
          <input type="checkbox" checked={s.sample_include_optional} onChange={(e) => setS({ ...s, sample_include_optional: e.target.checked })} />
          {t("settings.sampleOptional")}
        </label>
        <span />
        <label className="check">
          <input type="checkbox" checked={s.sample_comments} onChange={(e) => setS({ ...s, sample_comments: e.target.checked })} />
          {t("settings.sampleComments")}
        </label>
        <span />
        <label className="check">
          <input type="checkbox" checked={s.log_to_file} onChange={(e) => setS({ ...s, log_to_file: e.target.checked })} />
          {t("settings.logToFile")}
        </label>
      </div>
      <p className="hint">{t("settings.logToFileHint")}</p>
    </Dialog>
  );
}

export function showAppSettings() {
  return showDialog((close) => <AppSettingsDialog close={close} />);
}

export function showShortcuts() {
  const mod = navigator.platform.toLowerCase().includes("mac") ? "⌘" : "Ctrl";
  return showDialog((close) => <ShortcutsDialog close={close} mod={mod} />);
}

function ShortcutsDialog({ close, mod }: { close: () => void; mod: string }) {
  const { t } = useTranslation();
  const rows: [string, string][] = [
    [`${mod}+Enter`, t("keys.send")],
    [`${mod}+S`, t("keys.save")],
    [`${mod}+D`, t("keys.clone")],
    [`${mod}+W`, t("keys.close")],
    [`${mod}+Shift+T`, t("keys.reopen")],
    [`${mod}+PageDown / PageUp`, t("keys.nextPrev")],
    [`${mod}+Alt+← / →`, t("keys.navBackForward")],
    [`${mod}+Shift+F`, t("keys.format")],
    [`${mod}+Shift+C`, t("keys.shot")],
    [`${mod}+L`, t("keys.log")],
    ["F2", t("keys.rename")],
    ["F1", t("keys.guide")],
    ["Alt", t("keys.menu")],
  ];
  return (
    <Dialog title={t("keys.title")} onClose={close} footer={<button className="primary" onClick={close}>{t("ok")}</button>}>
      <table className="shortcuts">
        <tbody>
          {rows.map(([k, v]) => (
            <tr key={k}>
              <td>
                <kbd>{k}</kbd>
              </td>
              <td>{v}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </Dialog>
  );
}

export function showAbout() {
  return showDialog((close) => <AboutDialog close={close} />);
}

function AboutDialog({ close }: { close: () => void }) {
  const { t } = useTranslation();
  const version = useAppVersion();
  const [tauri, setTauri] = useState("");
  useEffect(() => {
    void getTauriVersion().then(setTauri, () => {});
  }, []);
  return (
    <Dialog title={t("about.title")} onClose={close} footer={<button className="primary" onClick={close}>{t("ok")}</button>}>
      <div className="about">
        <h2>ServiceTools</h2>
        <p className="hint">{t("welcome.tagline")}</p>
        <div className="grid2">
          <label>{t("about.version")}</label>
          <b className="selectable">{version || "…"}</b>
          <label>Tauri</label>
          <span className="selectable">{tauri || "…"}</span>
          <label>{t("about.platform")}</label>
          <span className="selectable">{navigator.platform}</span>
        </div>
      </div>
    </Dialog>
  );
}

let cachedVersion = "";
/** The app version from tauri.conf.json ("" until loaded). */
export function useAppVersion() {
  const [v, setV] = useState(cachedVersion);
  useEffect(() => {
    if (cachedVersion) return;
    void getVersion().then((x) => setV((cachedVersion = x)), () => {});
  }, []);
  return v;
}
