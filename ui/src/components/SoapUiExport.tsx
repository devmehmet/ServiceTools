import { useState } from "react";
import { useTranslation } from "react-i18next";
import { save } from "@tauri-apps/plugin-dialog";
import { Dialog, showDialog } from "../dialogs";
import { attempt, useStore } from "../store";
import { api } from "../api";
import type { SoapUiExportReport } from "../types";

/** "Export as SoapUI project": options, file choice, then a short report. */
export function showSoapUiExport() {
  return showDialog((close) => <SoapUiExportDialog close={close} />);
}

function SoapUiExportDialog({ close }: { close: () => void }) {
  const { t } = useTranslation();
  const project = useStore((s) => s.project)!;
  const current = useStore((s) => s.environment);
  const envs = project.file.environments.map((e) => e.name);
  const suites = project.test_suites.length;
  const [includeTests, setIncludeTests] = useState(suites > 0);
  const [testEnv, setTestEnv] = useState<string>(current && envs.includes(current) ? current : envs[0] ?? "");
  const [busy, setBusy] = useState(false);

  const run = async () => {
    const file = await save({
      title: t("soapuiExport.title"),
      defaultPath: `${project.file.name}-soapui-project.xml`,
      filters: [{ name: "SoapUI", extensions: ["xml"] }],
    });
    if (!file) return;
    setBusy(true);
    const report = await attempt(() => api.exportSoapUi(file, includeTests, includeTests && testEnv ? testEnv : null));
    setBusy(false);
    if (!report) return;
    close();
    showDialog((done) => <ReportDialog report={report} close={done} />);
  };

  return (
    <Dialog
      title={t("soapuiExport.title")}
      onClose={() => !busy && close()}
      footer={
        <>
          <button onClick={close} disabled={busy}>
            {t("cancel")}
          </button>
          <button className="primary" onClick={run} disabled={busy}>
            {t("soapuiExport.export")}
          </button>
        </>
      }
    >
      <p className="hint">
        {envs.length > 0 ? t("soapuiExport.perEnv", { envs: envs.join(", "), example: `${t("soapuiExport.request")}-${envs[0]}` }) : t("soapuiExport.noEnv")}
      </p>
      <label className="check">
        <input type="checkbox" checked={includeTests} disabled={suites === 0} onChange={(e) => setIncludeTests(e.target.checked)} />
        {t("soapuiExport.includeTests", { count: suites })}
      </label>
      {includeTests && envs.length > 0 && (
        <div className="row soapui-export-env">
          <label>{t("soapuiExport.testEnv")}</label>
          <select value={testEnv} onChange={(e) => setTestEnv(e.target.value)}>
            {envs.map((e) => (
              <option key={e}>{e}</option>
            ))}
          </select>
        </div>
      )}
      {includeTests && <p className="hint">{t("soapuiExport.testsHint")}</p>}
      <p className="hint">{t("soapuiExport.varsHint")}</p>
    </Dialog>
  );
}

function ReportDialog({ report, close }: { report: SoapUiExportReport; close: () => void }) {
  const { t } = useTranslation();
  return (
    <Dialog title={t("soapuiExport.done")} onClose={close} footer={<button className="primary" onClick={close}>{t("ok")}</button>}>
      <p>{t("soapuiExport.summary", { services: report.services, requests: report.requests })}</p>
      {report.suites > 0 && <p>{t("soapuiExport.summaryTests", { suites: report.suites, cases: report.cases })}</p>}
      {report.secret_properties.length > 0 && (
        <>
          <h4>{t("soapuiExport.secrets")}</h4>
          <p className="hint">{t("soapuiExport.secretsHint")}</p>
          <ul className="warnings">
            {report.secret_properties.map((s) => (
              <li key={s} className="mono">
                {s}
              </li>
            ))}
          </ul>
        </>
      )}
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
