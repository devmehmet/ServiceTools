import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Dialog, confirm, nameError, prompt, showDialog } from "../dialogs";
import { attempt, useStore } from "../store";
import { api } from "../api";
import { AuthConfigEditor, VariablesEditor } from "./Editors";
import { CurrentValues } from "./CurrentValues";
import type { AuthProfile, Environment, LocalFile, ProjectFile } from "../types";

type TabId = "general" | "variables" | "environments" | "auth";

function ProjectSettingsDialog({ close, initialTab, initialEnv }: { close: () => void; initialTab: TabId; initialEnv: string | null }) {
  const { t } = useTranslation();
  const project = useStore((s) => s.project)!;
  const [file, setFile] = useState<ProjectFile>(() => structuredClone(project.file));
  const [local, setLocal] = useState<LocalFile>(() => structuredClone(project.local));
  const [tab, setTab] = useState<TabId>(initialTab);
  const [envIdx, setEnvIdx] = useState(() => Math.max(0, project.file.environments.findIndex((e) => e.name === initialEnv)));
  const [profIdx, setProfIdx] = useState(0);
  // Environment renames are applied on save so request body overrides move along.
  const [renames, setRenames] = useState<[string, string][]>([]);

  const env: Environment | undefined = file.environments[envIdx];
  const prof: AuthProfile | undefined = file.auth_profiles[profIdx];

  const setEnv = (patch: Partial<Environment>) =>
    setFile({ ...file, environments: file.environments.map((e, i) => (i === envIdx ? { ...e, ...patch } : e)) });
  const setProf = (patch: Partial<AuthProfile>) =>
    setFile({ ...file, auth_profiles: file.auth_profiles.map((p, i) => (i === profIdx ? { ...p, ...patch } : p)) });

  const uniqueCheck = (names: string[], current?: string) => (v: string) =>
    nameError(v) ?? (names.some((n) => n.toLowerCase() === v.toLowerCase() && n !== current) ? "errors.nameTaken" : null);

  const addEnv = async () => {
    const name = await prompt(t("env.add"), file.environments.length ? "" : "DEV", { validate: uniqueCheck(file.environments.map((e) => e.name)) });
    if (!name) return;
    setFile({ ...file, environments: [...file.environments, { name, variables: {}, endpoints: {} }] });
    setEnvIdx(file.environments.length);
  };
  const renameEnv = async () => {
    if (!env) return;
    const name = await prompt(t("rename"), env.name, { validate: uniqueCheck(file.environments.map((e) => e.name), env.name) });
    if (!name || name === env.name) return;
    const { [env.name]: secrets, ...rest } = local.environments;
    setLocal({ ...local, environments: secrets ? { ...rest, [name]: secrets } : rest });
    setRenames([...renames, [env.name, name]]);
    setEnv({ name });
  };
  const removeEnv = async () => {
    if (!env) return;
    const using = project.services.flatMap((s) =>
      s.operation_list.flatMap((o) => o.requests.filter((r) => env.name in r.env_bodies).map((r) => `${o.name} › ${r.name}`)),
    );
    if (using.length && !(await confirm(t("env.remove"), t("env.removeWithOverrides", { env: env.name, list: using.join("\n") }), t("remove"), true)))
      return;
    const { [env.name]: _gone, ...rest } = local.environments;
    void _gone;
    setLocal({ ...local, environments: rest });
    setFile({ ...file, environments: file.environments.filter((_, i) => i !== envIdx) });
    setEnvIdx(0);
  };
  const addProfile = async () => {
    const name = await prompt(t("auth.addProfile"), "", { validate: uniqueCheck(file.auth_profiles.map((p) => p.name)) });
    if (!name) return;
    setFile({ ...file, auth_profiles: [...file.auth_profiles, { name, basic: { username: "", password: "" } }] });
    setProfIdx(file.auth_profiles.length);
  };

  const save = async () => {
    const p1 = await attempt(() => api.saveProjectFile(file, renames));
    if (!p1) return;
    const p2 = await attempt(() => api.saveLocal(local));
    useStore.getState().setProject(p2 ?? p1);
    if (renames.length) {
      // Re-key overrides of open tabs (drafts included) and the selected environment.
      const rekey = (m: Record<string, string>) => {
        let out = { ...m };
        for (const [from, to] of renames) {
          if (from in out) {
            const { [from]: v, ...rest } = out;
            out = { ...rest, [to]: v };
          }
        }
        return out;
      };
      useStore.setState((s) => ({
        tabs: s.tabs.map((tab) => ({
          ...tab,
          viewEnv: undefined,
          draft: { ...tab.draft, env_bodies: rekey(tab.draft.env_bodies) },
          saved: { ...tab.saved, env_bodies: rekey(tab.saved.env_bodies) },
        })),
      }));
      let current = useStore.getState().environment;
      for (const [from, to] of renames) if (current === from) current = to;
      useStore.getState().setEnvironment(current);
    }
    const envName = useStore.getState().environment;
    if (envName && !file.environments.some((e) => e.name === envName)) useStore.getState().setEnvironment(null);
    close();
  };

  return (
    <Dialog
      title={t("project.settings")}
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
        {(["general", "variables", "environments", "auth"] as const).map((k) => (
          <button key={k} className={tab === k ? "active" : ""} onClick={() => setTab(k)}>
            {t(`project.tab.${k}`)}
          </button>
        ))}
      </div>

      {tab === "general" && (
        <div className="grid2">
          <label>{t("project.name")}</label>
          <input value={file.name} onChange={(e) => setFile({ ...file, name: e.target.value })} />
          <label>{t("project.description")}</label>
          <textarea rows={3} value={file.description} onChange={(e) => setFile({ ...file, description: e.target.value })} />
          <label>{t("project.folder")}</label>
          <input readOnly value={project.dir} />
        </div>
      )}

      {tab === "variables" && (
        <>
          <CurrentValues
            env={null}
            defined={(n) => local.variables[n] ?? file.variables[n]}
            onPersisted={(name, value, target) => {
              if (target === "local") setLocal({ ...local, variables: { ...local.variables, [name]: value } });
              else setFile({ ...file, variables: { ...file.variables, [name]: value } });
            }}
          />
          <h4>{t("vars.project")}</h4>
          <p className="hint">{t("vars.projectHint")}</p>
          <VariablesEditor value={file.variables} onChange={(variables) => setFile({ ...file, variables })} />
          <h4>{t("vars.local")}</h4>
          <p className="hint">{t("vars.localHint")}</p>
          <VariablesEditor value={local.variables} secret onChange={(variables) => setLocal({ ...local, variables })} />
        </>
      )}

      {tab === "environments" && (
        <div className="master-detail">
          <div className="master">
            {file.environments.map((e, i) => (
              <button key={i} className={i === envIdx ? "active" : ""} onClick={() => setEnvIdx(i)}>
                {e.name}
              </button>
            ))}
            <button className="link" onClick={addEnv}>
              + {t("env.add")}
            </button>
          </div>
          <div className="detail">
            {!env && <p className="hint">{t("env.empty")}</p>}
            {env && (
              <>
                <div className="row spread">
                  <h4>{env.name}</h4>
                  <div className="row">
                    <button onClick={renameEnv}>{t("rename")}</button>
                    <button className="danger" onClick={removeEnv}>
                      {t("remove")}
                    </button>
                  </div>
                </div>
                <CurrentValues
                  env={env.name}
                  defined={(n) => local.environments[env.name]?.[n] ?? env.variables[n] ?? local.variables[n] ?? file.variables[n]}
                  onPersisted={(name, value, target) => {
                    // Keep this dialog's copy in sync so saving it does not undo the change.
                    if (target === "local") {
                      setLocal({ ...local, environments: { ...local.environments, [env.name]: { ...(local.environments[env.name] ?? {}), [name]: value } } });
                    } else {
                      setEnv({ variables: { ...env.variables, [name]: value } });
                    }
                  }}
                />
                <h4>{t("env.endpoints")}</h4>
                <p className="hint">{t("env.endpointsHint")}</p>
                <div className="grid2">
                  {project.services.map((s) => (
                    <div key={s.name} className="contents">
                      <label>{s.name}</label>
                      <input
                        value={env.endpoints[s.name] ?? ""}
                        placeholder={s.endpoints[0] ?? "https://…"}
                        onChange={(e) => {
                          const endpoints = { ...env.endpoints };
                          if (e.target.value) endpoints[s.name] = e.target.value;
                          else delete endpoints[s.name];
                          setEnv({ endpoints });
                        }}
                      />
                    </div>
                  ))}
                </div>
                <h4>{t("env.variables")}</h4>
                <VariablesEditor value={env.variables} onChange={(variables) => setEnv({ variables })} current={project.session[env.name]} />
                <h4>{t("vars.local")}</h4>
                <p className="hint">{t("vars.localHint")}</p>
                <VariablesEditor
                  value={local.environments[env.name] ?? {}}
                  secret
                  onChange={(v) => setLocal({ ...local, environments: { ...local.environments, [env.name]: v } })}
                  current={project.session[env.name]}
                />
              </>
            )}
          </div>
        </div>
      )}

      {tab === "auth" && (
        <div className="master-detail">
          <div className="master">
            {file.auth_profiles.map((p, i) => (
              <button key={i} className={i === profIdx ? "active" : ""} onClick={() => setProfIdx(i)}>
                {p.name}
              </button>
            ))}
            <button className="link" onClick={addProfile}>
              + {t("auth.addProfile")}
            </button>
          </div>
          <div className="detail">
            {!prof && <p className="hint">{t("auth.profilesEmpty")}</p>}
            {prof && (
              <>
                <div className="row spread">
                  <h4>{prof.name}</h4>
                  <button
                    className="danger"
                    onClick={() => {
                      setFile({ ...file, auth_profiles: file.auth_profiles.filter((_, i) => i !== profIdx) });
                      setProfIdx(0);
                    }}
                  >
                    {t("remove")}
                  </button>
                </div>
                <AuthConfigEditor value={prof} onChange={(c) => setProf({ basic: c.basic, bearer: c.bearer, ws_security: c.ws_security })} />
                <p className="hint">{t("auth.hint")}</p>
              </>
            )}
          </div>
        </div>
      )}
    </Dialog>
  );
}

export function showProjectSettings(initialTab: TabId = "general", initialEnv?: string | null) {
  return showDialog((close) => <ProjectSettingsDialog close={close} initialTab={initialTab} initialEnv={initialEnv ?? null} />);
}
