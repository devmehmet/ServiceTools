// Mirrors the Rust (serde) types exchanged with the backend.

export type SoapVersion = "1.1" | "1.2";

export interface Header {
  name: string;
  value: string;
  enabled: boolean;
}

export interface BasicAuth {
  username: string;
  password: string;
}

export type PasswordType = "text" | "digest";

export interface WsSecurity {
  username: string | null;
  password: string | null;
  password_type: PasswordType;
  add_nonce: boolean;
  add_created: boolean;
  timestamp_ttl: number | null;
  must_understand: boolean;
}

export interface AuthConfig {
  basic?: BasicAuth | null;
  bearer?: string | null;
  ws_security?: WsSecurity | null;
}

export type AuthSetting =
  | { mode: "inherit" }
  | { mode: "none" }
  | { mode: "profile"; name: string }
  | ({ mode: "custom" } & AuthConfig);

export interface RequestSettings {
  endpoint: string | null;
  headers: Header[];
  auth: AuthSetting;
  variables: Record<string, string>;
  timeout_ms: number | null;
  /** Take values from the response into session variables after sending. */
  extract: Extractor[];
}

export interface Request {
  name: string;
  body: string;
  settings: RequestSettings;
  /** Environment name -> body override. */
  env_bodies: Record<string, string>;
}

export interface Operation {
  name: string;
  soap_action: string;
  requests: Request[];
}

export interface OperationMeta {
  name: string;
  soap_action: string;
}

export interface ServiceFile {
  name: string;
  namespace: string;
  binding: string;
  soap_version: SoapVersion;
  definition: string;
  endpoints: string[];
  operations: OperationMeta[];
  auth: AuthSetting;
  headers: Header[];
}

export interface Service extends ServiceFile {
  operation_list: Operation[];
}

export interface Environment {
  name: string;
  variables: Record<string, string>;
  endpoints: Record<string, string>;
}

export interface AuthProfile extends AuthConfig {
  name: string;
}

export interface ProjectFile {
  format: number;
  name: string;
  description: string;
  variables: Record<string, string>;
  environments: Environment[];
  auth_profiles: AuthProfile[];
  services: string[];
}

export interface LocalFile {
  variables: Record<string, string>;
  environments: Record<string, Record<string, string>>;
}

export interface Project {
  dir: string;
  file: ProjectFile;
  local: LocalFile;
  services: Service[];
  warnings: string[];
  test_suites: TestSuite[];
  /** Values taken from responses, per environment ("" = none). In memory only. */
  session: Record<string, Record<string, SessionValue>>;
}

export interface AppSettings {
  language: "auto" | "en" | "tr";
  theme: "system" | "light" | "dark";
  timeout_ms: number;
  proxy: string;
  accept_invalid_certs: boolean;
  sample_include_optional: boolean;
  sample_comments: boolean;
  log_to_file: boolean;
  recent_projects: string[];
  editor_font_size: number;
}

export interface SendResult {
  url: string;
  status: number;
  status_text: string;
  headers: [string, string][];
  body: string;
  pretty: string | null;
  elapsed_ms: number;
  size: number;
  request_headers: [string, string][];
  request_body: string;
  warnings: string[];
  soap_fault: boolean;
  error: string | null;
  cancelled: boolean;
  extracted: ExtractResult[];
}

export interface ImportReport {
  services: number;
  requests: number;
  variables: number;
  warnings: string[];
}

export interface SoapUiExportReport {
  services: number;
  requests: number;
  suites: number;
  cases: number;
  secret_properties: string[];
  warnings: string[];
}

/** Identifies a request in the project tree. */
export interface RequestRef {
  service: string;
  operation: string;
  name: string;
}

export interface LogEntry {
  id: number;
  time: string;
  kind: "soap" | "wsdl";
  service: string | null;
  operation: string | null;
  request: string | null;
  environment: string | null;
  method: string;
  url: string;
  request_headers: [string, string][];
  request_body: string;
  status: number;
  status_text: string;
  response_headers: [string, string][];
  response_body: string;
  elapsed_ms: number;
  size: number;
  error: string | null;
  cancelled: boolean;
  soap_fault: boolean;
  truncated: boolean;
}

export type VariableSource = "project" | "project-local" | "environment" | "environment-local" | "session" | "request";

export interface ResolvedVariable {
  name: string;
  value: string;
  source: VariableSource;
  /** The value (and layer) this one hides, e.g. the defined environment value. */
  overrides: [string, VariableSource] | null;
  /** For values taken from a response: where from and when (UTC). */
  origin: string | null;
  at: string | null;
}

export interface PreparedRequest {
  url: string;
  headers: [string, string][];
  body: string;
  timeout_ms: number | null;
  warnings: string[];
}

export interface RefreshPrepared {
  token: string;
  current_binding: string;
  bindings: string[];
  found: boolean;
}

export type OperationStatus = "unchanged" | "changed" | "added" | "removed";
export type Request1Action = "overwrite" | "backup" | "keep";

export interface RequestImpact {
  name: string;
  missing: string[];
  obsolete: string[];
}

export interface OperationChange {
  name: string;
  status: OperationStatus;
  added: string[];
  removed: string[];
  old_sample: string | null;
  new_sample: string | null;
  has_request1: boolean;
  request1_modified: boolean;
  requests: RequestImpact[];
}

export interface RefreshAnalysis {
  service: string;
  old_binding: string;
  binding: string;
  operations: OperationChange[];
}

export interface RefreshResult {
  overwritten: string[];
  backups: [string, string][];
  kept: string[];
  added_operations: string[];
  removed_operations: string[];
}

export type SnippetFormat = "curl-bash" | "power-shell";

export type Op = "eq" | "ne" | "contains" | "not-contains" | "matches" | "exists" | "not-exists" | "lt" | "le" | "gt" | "ge";

/** `_id` is UI-only (stable React keys); the backend ignores it. */
export type Assertion = (
  | { type: "all" | "any"; items: Assertion[] }
  | { type: "status"; op: Op; value: string }
  | { type: "element"; path: string; op: Op; value: string }
  | { type: "fault"; expected: boolean }
  | { type: "time"; op: Op; ms: number }
  | { type: "body"; op: Op; value: string }
  | { type: "header"; name: string; op: Op; value: string }
) & { _id?: string };

export type GroupAssertion = Extract<Assertion, { type: "all" | "any" }>;

export interface TestCase {
  name: string;
  service: string;
  operation: string;
  request: string;
  environment: string | null;
  disabled: boolean;
  assert: GroupAssertion;
  extract: Extractor[];
  /** Suite-specific copy of the request body (null = use the request live). */
  body: string | null;
  /** The request body when it was copied, to notice later changes. */
  copied_from: string | null;
}

export interface TestSuite {
  name: string;
  description: string;
  cases: TestCase[];
}

export interface AssertionResult {
  passed: boolean;
  actual: string | null;
  message: string | null;
  children: AssertionResult[];
}

export interface CaseResult {
  index: number;
  name: string;
  passed: boolean;
  skipped: boolean;
  error: string | null;
  environment: string | null;
  status: number;
  elapsed_ms: number;
  assertion: AssertionResult;
  response_headers: [string, string][];
  response_body: string;
  extracted: ExtractResult[];
}

export type ExtractSource =
  | { from: "element"; path: string }
  | { from: "xpath"; expr: string }
  | { from: "regex"; pattern: string }
  | { from: "header"; name: string }
  | { from: "status" };

export type Extractor = ExtractSource & { variable: string; disabled: boolean };

export interface ExtractResult {
  variable: string;
  value: string | null;
  error: string | null;
}

/** A value taken from a response: the "current value" overriding the defined one (this session only). */
export interface SessionValue {
  value: string;
  origin: string;
  at: string;
}
