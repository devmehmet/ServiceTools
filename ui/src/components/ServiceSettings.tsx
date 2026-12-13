import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Dialog, showDialog } from "../dialogs";
import { useStore } from "../store";
import { serviceFileOf } from "../api";
import { saveServiceFile } from "../actions";
import { AuthSettingEditor, HeadersEditor } from "./Editors";
import type { ServiceFile } from "../types";

function ServiceSettingsDialog({ service, close }: { service: string; close: () => void }) {
  const { t } = useTranslation();
  const project = useStore((s) => s.project)!;
  const svc = project.services.find((s) => s.name === service)!;
  const [file, setFile] = useState<ServiceFile>(() => structuredClone(serviceFileOf(svc)));
  const [endpoints, setEndpoints] = useState(file.endpoints.join("\n"));
  const [tab, setTab] = useState<"general" | "headers" | "auth">("general");

  const save = async () => {
    const next = { ...file, endpoints: endpoints.split("\n").map((e) => e.trim()).filter(Boolean) };
    if (await saveServiceFile(next)) close();
  };

  return (
    <Dialog
      title={`${t("service.settings")} — ${service}`}
      onClose={close}
      wide
      footer={
        <>
          <button onClick={close}>{t("cancel")}</button>
          <button className="primary" onClick={save}>
            {t("save")}
          </button>
        </>
      }
    >
      <div className="subtabs">
        {(["general", "headers", "auth"] as const).map((k) => (
          <button key={k} className={tab === k ? "active" : ""} onClick={() => setTab(k)}>
            {t(`service.tab.${k}`)}
          </button>
        ))}
      </div>
      {tab === "general" && (
        <div className="form">
          <div className="grid2">
            <label>{t("service.binding")}</label>
            <input readOnly value={`{${file.namespace}}${file.binding}`} />
            <label>SOAP</label>
            <select value={file.soap_version} onChange={(e) => setFile({ ...file, soap_version: e.target.value as ServiceFile["soap_version"] })}>
              <option value="1.1">1.1</option>
              <option value="1.2">1.2</option>
            </select>
          </div>
          <label className="field-label">{t("service.endpoints")}</label>
          <textarea rows={5} className="full mono" value={endpoints} onChange={(e) => setEndpoints(e.target.value)} />
          <p className="hint">{t("service.endpointsHint")}</p>
        </div>
      )}
      {tab === "headers" && (
        <>
          <p className="hint">{t("service.headersHint")}</p>
          <HeadersEditor value={file.headers} onChange={(headers) => setFile({ ...file, headers })} />
        </>
      )}
      {tab === "auth" && (
        <AuthSettingEditor
          value={file.auth.mode === "inherit" ? { mode: "none" } : file.auth}
          onChange={(auth) => setFile({ ...file, auth })}
          profiles={project.file.auth_profiles.map((p) => p.name)}
          allowInherit={false}
        />
      )}
    </Dialog>
  );
}

export function showServiceSettings(service: string) {
  return showDialog((close) => <ServiceSettingsDialog service={service} close={close} />);
}
