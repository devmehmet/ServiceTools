// Typed wrappers around Tauri commands. The backend omits empty/default fields,
// so everything coming back is normalized to fully populated objects.

import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  AuthSetting,
  Header,
  ImportReport,
  SoapUiExportReport,
  LogEntry,
  PreparedRequest,
  RefreshAnalysis,
  RefreshPrepared,
  RefreshResult,
  Request1Action,
  SnippetFormat,
  Assertion,
  AssertionResult,
  CaseResult,
  GroupAssertion,
  TestCase,
  TestSuite,
  ExtractResult,
  Extractor,
  SessionValue,
  ResolvedVariable,
  LocalFile,
  Project,
  ProjectFile,
  Request,
  RequestSettings,
  SendResult,
  Service,
  ServiceFile,
} from "./types";

/* eslint-disable @typescript-eslint/no-explicit-any */

function normHeaders(h: any): Header[] {
  return (h ?? []).map((x: any) => ({ name: x.name ?? "", value: x.value ?? "", enabled: x.enabled ?? true }));
}

function normAuth(a: any): AuthSetting {
  if (!a || !a.mode) return { mode: "inherit" };
  return a as AuthSetting;
}

export function normSettings(s: any): RequestSettings {
  return {
    endpoint: s?.endpoint ?? null,
    headers: normHeaders(s?.headers),
    auth: normAuth(s?.auth),
    variables: s?.variables ?? {},
    timeout_ms: s?.timeout_ms ?? null,
    extract: normExtract(s?.extract),
  };
}

function normRequest(r: any): Request {
  return { name: r.name, body: r.body ?? "", settings: normSettings(r.settings), env_bodies: r.env_bodies ?? {} };
}

function normService(s: any): Service {
  return {
    name: s.name,
    namespace: s.namespace ?? "",
    binding: s.binding,
    soap_version: s.soap_version ?? "1.1",
    definition: s.definition ?? "",
    endpoints: s.endpoints ?? [],
    operations: s.operations ?? [],
    auth: normAuth(s.auth),
    headers: normHeaders(s.headers),
    operation_list: (s.operation_list ?? []).map((o: any) => ({
      name: o.name,
      soap_action: o.soap_action ?? "",
      requests: (o.requests ?? []).map(normRequest),
    })),
  };
}

function normProject(p: any): Project {
  const f = p.file ?? {};
  return {
    dir: p.dir,
    file: {
      format: f.format ?? 1,
      name: f.name ?? "",
      description: f.description ?? "",
      variables: f.variables ?? {},
      environments: (f.environments ?? []).map((e: any) => ({
        name: e.name,
        variables: e.variables ?? {},
        endpoints: e.endpoints ?? {},
      })),
      auth_profiles: f.auth_profiles ?? [],
      services: f.services ?? [],
    },
    local: { variables: p.local?.variables ?? {}, environments: p.local?.environments ?? {} },
    services: (p.services ?? []).map(normService),
    warnings: p.warnings ?? [],
    test_suites: (p.test_suites ?? []).map(normSuite),
    session: p.session ?? {},
  };
}

export function serviceFileOf(s: Service): ServiceFile {
  const { operation_list: _ignored, ...file } = s;
  void _ignored;
  return file;
}

export const api = {
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) => invoke<void>("save_settings", { settings }),
  removeRecent: (dir: string) => invoke<AppSettings>("remove_recent", { dir }),

  createProject: async (dir: string, name: string) => normProject(await invoke("create_project", { dir, name })),
  openProject: async (dir: string) => normProject(await invoke("open_project", { dir })),
  closeProject: () => invoke<void>("close_project"),
  reloadProject: async () => normProject(await invoke("reload_project")),
  exportProject: (file: string) => invoke<void>("export_project", { file }),
  importProjectFile: async (file: string, dir: string) => normProject(await invoke("import_project_file", { file, dir })),
  exportSoapUi: (file: string, includeTests: boolean, testEnvironment: string | null) =>
    invoke<SoapUiExportReport>("export_soapui_project", { file, includeTests, testEnvironment }),
  importSoapUi: async (file: string, dir: string) => {
    const r = await invoke<{ project: any; report: ImportReport }>("import_soapui_project", { file, dir });
    return { project: normProject(r.project), report: r.report };
  },
  saveProjectFile: async (file: ProjectFile, renames: [string, string][] = []) =>
    normProject(await invoke("save_project_file", { file, renames })),
  previewRequest: (service: string, operation: string, environment: string | null, request: Request, reveal: boolean) =>
    invoke<PreparedRequest>("preview_request", { service, operation, environment, request, reveal }),
  resolveVariables: (environment: string | null, request: Request | null) =>
    invoke<ResolvedVariable[]>("resolve_variables", { environment, request }),
  saveLocal: async (local: LocalFile) => normProject(await invoke("save_local", { local })),
  getWorkspaceState: () => invoke<any | null>("get_workspace_state"),
  saveWorkspaceState: (value: unknown) => invoke<void>("save_workspace_state", { value }),

  addWsdl: async (location: string) => {
    const [p, added] = await invoke<[any, string[]]>("add_wsdl", { location });
    return { project: normProject(p), added };
  },
  refreshPrepare: (service: string) => invoke<RefreshPrepared>("refresh_prepare", { service }),
  refreshAnalyze: (token: string, service: string, binding: string) =>
    invoke<RefreshAnalysis>("refresh_analyze", { token, service, binding }),
  refreshApply: async (token: string, service: string, binding: string, actions: Record<string, Request1Action>) => {
    const [p, result] = await invoke<[any, RefreshResult]>("refresh_apply", { token, service, binding, actions });
    return { project: normProject(p), result };
  },
  requestSnippet: (service: string, operation: string, environment: string | null, request: Request, format: SnippetFormat) =>
    invoke<string>("request_snippet", { service, operation, environment, request, format }),
  logEntrySnippet: (id: number, format: SnippetFormat) => invoke<string>("log_entry_snippet", { id, format }),
  removeService: async (service: string) => normProject(await invoke("remove_service", { service })),
  updateService: async (file: ServiceFile) => normProject(await invoke("update_service", { file })),
  sampleRequest: (service: string, operation: string) => invoke<string>("sample_request", { service, operation }),

  saveRequest: async (service: string, operation: string, request: Request) =>
    normProject(await invoke("save_request", { service, operation, request })),
  newRequest: async (service: string, operation: string, name?: string) => {
    const [p, n] = await invoke<[any, string]>("new_request", { service, operation, name: name ?? null });
    return { project: normProject(p), name: n };
  },
  cloneRequest: async (service: string, operation: string, name: string, newName?: string) => {
    const [p, n] = await invoke<[any, string]>("clone_request", { service, operation, name, newName: newName ?? null });
    return { project: normProject(p), name: n };
  },
  renameRequest: async (service: string, operation: string, name: string, newName: string) =>
    normProject(await invoke("rename_request", { service, operation, name, newName })),
  deleteRequest: async (service: string, operation: string, name: string) =>
    normProject(await invoke("delete_request", { service, operation, name })),

  readFileBase64: (file: string) => invoke<string>("read_file_base64", { file }),
  writeFileBase64: (file: string, data: string) => invoke<void>("write_file_base64", { file, data }),
  prettyXml: (xml: string) => invoke<string>("pretty_xml", { xml }),
  effectiveEndpoint: (service: string, environment: string | null, request: Request) =>
    invoke<string>("effective_endpoint", { service, environment, request }),
  sendRequest: (id: string, service: string, operation: string, environment: string | null, request: Request) =>
    invoke<SendResult>("send_request", { id, service, operation, environment, request }),
  cancelRequest: (id: string) => invoke<void>("cancel_request", { id }),

  getTrafficLog: () => invoke<LogEntry[]>("get_traffic_log"),
  clearTrafficLog: () => invoke<void>("clear_traffic_log"),
  logFilePath: () => invoke<string>("log_file_path"),
};

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return JSON.stringify(e);
}

/** Copy text; falls back to a hidden textarea where the async clipboard API is unavailable. */
export async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    return;
  } catch {
    /* fall through */
  }
  const ta = document.createElement("textarea");
  ta.value = text;
  ta.style.position = "fixed";
  ta.style.opacity = "0";
  document.body.appendChild(ta);
  ta.select();
  const ok = document.execCommand("copy");
  ta.remove();
  if (!ok) throw new Error("clipboard unavailable");
}

let idSeq = 0;
/** Give every assertion node a UI-only id (stable React keys). */
export function withIds(a: any): Assertion {
  const node = { ...a, _id: a._id ?? `a${++idSeq}` };
  if (node.type === "all" || node.type === "any") node.items = (node.items ?? []).map(withIds);
  return node;
}

function normSuite(s: any): TestSuite {
  return {
    name: s.name,
    description: s.description ?? "",
    cases: (s.cases ?? []).map(
      (c: any): TestCase => ({
        name: c.name ?? "",
        service: c.service ?? "",
        operation: c.operation ?? "",
        request: c.request ?? "",
        environment: c.environment ?? null,
        disabled: c.disabled ?? false,
        extract: normExtract(c.extract),
        body: c.body ?? null,
        copied_from: c.copied_from ?? null,
        assert: withIds(c.assert && (c.assert.type === "all" || c.assert.type === "any") ? c.assert : { type: "all", items: c.assert ? [c.assert] : [] }) as GroupAssertion,
      }),
    ),
  };
}

export const testApi = {
  createSuite: async (name: string) => normProject(await invoke("create_suite", { name })),
  saveSuite: async (suite: TestSuite) => normProject(await invoke("save_suite", { suite })),
  renameSuite: async (name: string, newName: string) => normProject(await invoke("rename_suite", { name, newName })),
  deleteSuite: async (name: string) => normProject(await invoke("delete_suite", { name })),
  responsePaths: (service: string, operation: string) => invoke<string[]>("response_paths", { service, operation }),
  run: (runId: string, suite: TestSuite, environment: string | null, only: number[] | null) =>
    invoke<CaseResult[]>("run_tests", { runId, suite, environment, only }),
  cancel: (runId: string) => invoke<void>("cancel_tests", { runId }),
  /** `testCase` lets `${var}` in conditions resolve (in the run's environment). */
  evaluate: (assertion: Assertion, r: CaseResult, testCase?: TestCase) =>
    invoke<AssertionResult>("evaluate_assertion", {
      assertion,
      case: testCase ?? null,
      environment: r.environment,
      status: r.status,
      headers: r.response_headers,
      body: r.response_body,
      elapsedMs: r.elapsed_ms,
      error: r.error,
    }),
};

export function normExtract(list: any): Extractor[] {
  return (list ?? []).map((e: any) => ({ ...e, variable: e.variable ?? "", disabled: e.disabled ?? false }));
}

export const extractApi = {
  preview: (extract: Extractor[], status: number, headers: [string, string][], body: string) =>
    invoke<ExtractResult[]>("test_extractors", { extract, status, headers, body }),
  clear: async (environment: string | null, all: boolean) => normProject(await invoke("clear_session_vars", { environment, all })),
  session: () => invoke<Record<string, Record<string, SessionValue>>>("session_vars"),
  /** "Reset": the defined value applies again. */
  resetValue: async (environment: string | null, name: string) => normProject(await invoke("clear_session_value", { environment, name })),
  /** "Make permanent": local = project.local.yaml (not in Git), shared = project.yaml. */
  persist: async (environment: string | null, name: string, target: "local" | "shared") =>
    normProject(await invoke("persist_session_value", { environment, name, target })),
};
