import { useTranslation } from "react-i18next";
import { useStore } from "../store";
import * as A from "../actions";
import { showAbout, showAppSettings, useAppVersion } from "./Reports";
import { showGuide } from "./Guide";

export function Welcome() {
  const { t } = useTranslation();
  const settings = useStore((s) => s.settings);
  const recent = settings?.recent_projects ?? [];
  const version = useAppVersion();
  return (
    <div className="welcome">
      <div className="welcome-card">
        <h1>
          ServiceTools{version && <span className="version">v{version}</span>}
        </h1>
        <p className="hint">{t("welcome.tagline")}</p>
        <div className="welcome-actions">
          <button className="primary" onClick={() => A.newProject()}>
            {t("project.new")}
          </button>
          <button onClick={() => A.openProject()}>{t("project.open")}</button>
          <button onClick={() => A.importSoapUi()}>{t("import.soapui")}</button>
          <button onClick={() => A.importProjectFile()}>{t("import.stproj")}</button>
        </div>
        {recent.length > 0 && (
          <>
            <h3>{t("welcome.recent")}</h3>
            <ul className="recent">
              {recent.map((r) => (
                <li key={r}>
                  <button className="link" onClick={() => A.openProject(r)} title={r}>
                    <b>{r.split(/[\\/]/).pop()}</b>
                    <span className="hint">{r}</span>
                  </button>
                </li>
              ))}
            </ul>
          </>
        )}
        <button className="link settings-link" onClick={() => showAppSettings()}>
          ⚙ {t("settings.title")}
        </button>
        <button className="link settings-link" onClick={() => showGuide()}>
          ? {t("guide.title")}
        </button>
        <button className="link settings-link" onClick={() => showAbout()}>
          ⓘ {t("about.title")}
        </button>
      </div>
    </div>
  );
}
