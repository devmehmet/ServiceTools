//! Tauri commands invoked from the UI. All errors are returned as strings.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;

use base64::Engine;
use project_store::extract::{extract_all, ExtractResult, Extractor, Response};
use project_store::snippet::{self, SnippetFormat};
use project_store::testing::TestSuite;
use project_store::{
    import_soapui, ImportReport, LocalFile, PreparedRequest, Project, ProjectFile, RefreshAnalysis, RefreshResult, Request, Request1Action,
    ResolvedVariable, ServiceFile, SoapUiExportOptions, SoapUiExportReport,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::oneshot;

use crate::http::{self, HttpFetcher, SendResult};
use crate::settings::AppSettings;
use crate::traffic::{self, LogEntry, TrafficLog};

pub struct AppState {
    pub project: Mutex<Option<Project>>,
    pub settings: Mutex<AppSettings>,
    pub settings_path: PathBuf,
    pub client: Mutex<Option<reqwest::Client>>,
    pub inflight: Mutex<HashMap<String, oneshot::Sender<()>>>,
    pub traffic: Mutex<TrafficLog>,
    pub pending_refresh: Mutex<HashMap<String, soap_core::WsdlBundle>>,
    pub test_runs: Mutex<HashMap<String, std::sync::Arc<std::sync::atomic::AtomicBool>>>,
}

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn with_project<T>(state: &State<AppState>, f: impl FnOnce(&mut Project) -> project_store::Result<T>) -> CmdResult<T> {
    let mut guard = state.project.lock().map_err(err)?;
    let p = guard.as_mut().ok_or("no project is open")?;
    f(p).map_err(err)
}

fn snapshot(state: &State<AppState>) -> CmdResult<Project> {
    let guard = state.project.lock().map_err(err)?;
    guard.clone().ok_or_else(|| "no project is open".to_string())
}

fn set_project(state: &State<AppState>, p: Project) -> CmdResult<Project> {
    {
        let mut s = state.settings.lock().map_err(err)?;
        s.push_recent(&p.dir);
        let _ = s.save(&state.settings_path);
    }
    *state.project.lock().map_err(err)? = Some(p.clone());
    Ok(p)
}

// ---------- settings ----------

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> CmdResult<AppSettings> {
    Ok(state.settings.lock().map_err(err)?.clone())
}

#[tauri::command]
pub fn save_settings(state: State<AppState>, settings: AppSettings) -> CmdResult<()> {
    settings.save(&state.settings_path)?;
    *state.settings.lock().map_err(err)? = settings;
    *state.client.lock().map_err(err)? = None; // rebuilt with new proxy/TLS options
    Ok(())
}

#[tauri::command]
pub fn remove_recent(state: State<AppState>, dir: String) -> CmdResult<AppSettings> {
    let mut s = state.settings.lock().map_err(err)?;
    s.recent_projects.retain(|p| p != &dir);
    s.save(&state.settings_path)?;
    Ok(s.clone())
}

// ---------- project lifecycle ----------

#[tauri::command]
pub fn create_project(state: State<AppState>, dir: String, name: String) -> CmdResult<Project> {
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).map_err(err)?;
    let p = Project::create(&dir, &name).map_err(err)?;
    set_project(&state, p)
}

#[tauri::command]
pub fn open_project(state: State<AppState>, dir: String) -> CmdResult<Project> {
    let p = Project::open(&PathBuf::from(dir)).map_err(err)?;
    set_project(&state, p)
}

#[tauri::command]
pub fn close_project(state: State<AppState>) -> CmdResult<()> {
    *state.project.lock().map_err(err)? = None;
    Ok(())
}

#[tauri::command]
pub fn reload_project(state: State<AppState>) -> CmdResult<Project> {
    let dir = snapshot(&state)?.dir;
    let p = Project::open(&dir).map_err(err)?;
    *state.project.lock().map_err(err)? = Some(p.clone());
    Ok(p)
}

#[tauri::command]
pub fn export_project(state: State<AppState>, file: String) -> CmdResult<()> {
    let p = snapshot(&state)?;
    let text = p.export_single_file().map_err(err)?;
    std::fs::write(file, text).map_err(err)
}

#[tauri::command]
pub fn import_project_file(state: State<AppState>, file: String, dir: String) -> CmdResult<Project> {
    let text = std::fs::read_to_string(&file).map_err(err)?;
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).map_err(err)?;
    let p = Project::import_single_file(&text, &dir).map_err(err)?;
    set_project(&state, p)
}

#[tauri::command]
pub fn export_soapui_project(
    state: State<AppState>,
    file: String,
    include_tests: bool,
    test_environment: Option<String>,
) -> CmdResult<SoapUiExportReport> {
    let p = snapshot(&state)?;
    let (xml, report) = p
        .export_soapui(&SoapUiExportOptions {
            include_tests,
            test_environment,
        })
        .map_err(err)?;
    std::fs::write(file, xml).map_err(err)?;
    Ok(report)
}

#[derive(Serialize)]
pub struct SoapUiImport {
    project: Project,
    report: ImportReport,
}

#[tauri::command]
pub fn import_soapui_project(state: State<AppState>, file: String, dir: String) -> CmdResult<SoapUiImport> {
    let bytes = std::fs::read(&file).map_err(err)?;
    let text = soap_core::loader::decode_text(&bytes);
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).map_err(err)?;
    let (p, report) = import_soapui(&text, &dir).map_err(err)?;
    let project = set_project(&state, p)?;
    Ok(SoapUiImport { project, report })
}

#[tauri::command]
pub fn save_project_file(state: State<AppState>, file: ProjectFile, renames: Option<Vec<(String, String)>>) -> CmdResult<Project> {
    with_project(&state, |p| {
        // Environment renames carry request body overrides and local secrets along.
        for (old, new) in renames.unwrap_or_default() {
            p.rename_environment(&old, &new)?;
        }
        // The service list is managed by the backend.
        p.file = ProjectFile {
            services: p.file.services.clone(),
            ..file
        };
        p.save_project_file()?;
        Ok(p.clone())
    })
}

/// Exactly what would be sent for `request` in `environment` (secrets masked unless `reveal`).
#[tauri::command]
pub fn preview_request(
    state: State<AppState>,
    service: String,
    operation: String,
    environment: Option<String>,
    request: Request,
    reveal: bool,
) -> CmdResult<PreparedRequest> {
    let mut prepared = with_project(&state, |p| p.prepare(&service, &operation, environment.as_deref(), &request))?;
    if !reveal {
        prepared.headers = traffic::mask_secrets_in_headers(&prepared.headers);
        prepared.body = traffic::mask_passwords_in_body(&prepared.body);
    }
    Ok(prepared)
}

/// A runnable command line for the request (real secrets included, so it actually works).
#[tauri::command]
pub fn request_snippet(
    state: State<AppState>,
    service: String,
    operation: String,
    environment: Option<String>,
    request: Request,
    format: SnippetFormat,
) -> CmdResult<String> {
    let prepared = with_project(&state, |p| p.prepare(&service, &operation, environment.as_deref(), &request))?;
    Ok(snippet::render(&prepared, format))
}

/// Same as `request_snippet`, for a request recorded in the traffic log.
#[tauri::command]
pub fn log_entry_snippet(state: State<AppState>, id: u64, format: SnippetFormat) -> CmdResult<String> {
    let log = state.traffic.lock().map_err(err)?;
    let e = log.get(id).ok_or("log entry not found")?;
    let prepared = PreparedRequest {
        url: e.url.clone(),
        headers: e.request_headers.clone(),
        body: e.request_body.clone(),
        timeout_ms: None,
        warnings: vec![],
    };
    Ok(snippet::render(&prepared, format))
}

#[tauri::command]
pub fn resolve_variables(
    state: State<AppState>,
    environment: Option<String>,
    request: Option<Request>,
) -> CmdResult<Vec<ResolvedVariable>> {
    with_project(&state, |p| {
        Ok(p.variables_with_source(environment.as_deref(), request.as_ref())
            .into_values()
            .collect())
    })
}

#[tauri::command]
pub fn save_local(state: State<AppState>, local: LocalFile) -> CmdResult<Project> {
    with_project(&state, |p| {
        p.local = local;
        p.save_local()?;
        Ok(p.clone())
    })
}

#[tauri::command]
pub fn get_workspace_state(state: State<AppState>) -> CmdResult<Option<serde_json::Value>> {
    with_project(&state, |p| Ok(p.read_workspace_state()))
}

#[tauri::command]
pub fn save_workspace_state(state: State<AppState>, value: serde_json::Value) -> CmdResult<()> {
    with_project(&state, |p| p.write_workspace_state(&value))
}

// ---------- services / WSDL ----------

#[tauri::command]
pub async fn add_wsdl(app: AppHandle, state: State<'_, AppState>, location: String) -> CmdResult<(Project, Vec<String>)> {
    let settings = state.settings.lock().map_err(err)?.clone();
    let (bundle, records) = tauri::async_runtime::spawn_blocking(move || {
        let fetcher = HttpFetcher::new(&settings)?;
        let bundle = soap_core::load_bundle(&location, &fetcher).map_err(err);
        Ok::<_, String>((bundle, fetcher.take_records()))
    })
    .await
    .map_err(err)??;
    for r in records {
        log_traffic(&app, &state, r);
    }
    let bundle = bundle?;
    with_project(&state, |p| {
        let added = p.add_bundle(bundle)?;
        Ok((p.clone(), added))
    })
}

#[derive(Serialize)]
pub struct RefreshPrepared {
    /// Key of the downloaded WSDL kept until `refresh_apply`.
    token: String,
    current_binding: String,
    /// Bindings in the new WSDL.
    bindings: Vec<String>,
    /// Whether the service's binding still exists (otherwise the user maps it).
    found: bool,
}

/// Step 1 of "Update definition": download the WSDL again and list its bindings.
#[tauri::command]
pub async fn refresh_prepare(app: AppHandle, state: State<'_, AppState>, service: String) -> CmdResult<RefreshPrepared> {
    let settings = state.settings.lock().map_err(err)?.clone();
    let (root, current_binding) = with_project(&state, |p| {
        Ok((p.definition_root(&service)?, p.service(&service)?.file.binding.clone()))
    })?;
    let (bundle, records) = tauri::async_runtime::spawn_blocking(move || {
        let fetcher = HttpFetcher::new(&settings)?;
        let bundle = soap_core::load_bundle(&root, &fetcher).map_err(err);
        Ok::<_, String>((bundle, fetcher.take_records()))
    })
    .await
    .map_err(err)??;
    for r in records {
        log_traffic(&app, &state, r);
    }
    let bundle = bundle?;
    let bindings = project_store::refresh::binding_names(&bundle).map_err(err)?;
    let token = format!(
        "{service}:{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    {
        let mut pending = state.pending_refresh.lock().map_err(err)?;
        pending.retain(|k, _| !k.starts_with(&format!("{service}:")));
        pending.insert(token.clone(), bundle);
    }
    let found = bindings.contains(&current_binding);
    Ok(RefreshPrepared {
        token,
        current_binding,
        bindings,
        found,
    })
}

fn pending_bundle(state: &State<AppState>, token: &str) -> CmdResult<soap_core::WsdlBundle> {
    state
        .pending_refresh
        .lock()
        .map_err(err)?
        .get(token)
        .cloned()
        .ok_or_else(|| "the downloaded WSDL expired; start the update again".to_string())
}

/// Step 2: per-operation changes when the service is mapped to `binding`.
#[tauri::command]
pub fn refresh_analyze(state: State<AppState>, token: String, service: String, binding: String) -> CmdResult<RefreshAnalysis> {
    let bundle = pending_bundle(&state, &token)?;
    let opts = state.settings.lock().map_err(err)?.sample_options();
    with_project(&state, |p| p.analyze_refresh(&service, &bundle, &binding, &opts))
}

/// Step 3: apply with the user's decisions for modified "Request 1"s.
#[tauri::command]
pub fn refresh_apply(
    state: State<AppState>,
    token: String,
    service: String,
    binding: String,
    actions: BTreeMap<String, Request1Action>,
) -> CmdResult<(Project, RefreshResult)> {
    let bundle = pending_bundle(&state, &token)?;
    let opts = state.settings.lock().map_err(err)?.sample_options();
    let result = with_project(&state, |p| {
        let r = p.apply_refresh(&service, bundle, &binding, &actions, &opts)?;
        Ok((p.clone(), r))
    })?;
    state.pending_refresh.lock().map_err(err)?.remove(&token);
    Ok(result)
}

// ---------- traffic log ----------

/// Store a traffic entry and push it to the UI.
/// The shared HTTP client, (re)built from the current settings when needed.
pub fn http_client(state: &State<AppState>) -> CmdResult<reqwest::Client> {
    let mut c = state.client.lock().map_err(err)?;
    if c.is_none() {
        let settings = state.settings.lock().map_err(err)?.clone();
        *c = Some(http::async_client(&settings)?);
    }
    Ok(c.clone().unwrap())
}

// ---------- test suites ----------

#[tauri::command]
pub fn create_suite(state: State<AppState>, name: String) -> CmdResult<Project> {
    with_project(&state, |p| {
        p.create_suite(&name)?;
        Ok(p.clone())
    })
}

#[tauri::command]
pub fn save_suite(state: State<AppState>, suite: TestSuite) -> CmdResult<Project> {
    with_project(&state, |p| {
        p.save_suite(suite)?;
        Ok(p.clone())
    })
}

#[tauri::command]
pub fn rename_suite(state: State<AppState>, name: String, new_name: String) -> CmdResult<Project> {
    with_project(&state, |p| {
        p.rename_suite(&name, &new_name)?;
        Ok(p.clone())
    })
}

#[tauri::command]
pub fn delete_suite(state: State<AppState>, name: String) -> CmdResult<Project> {
    with_project(&state, |p| {
        p.delete_suite(&name)?;
        Ok(p.clone())
    })
}

/// Element paths of the operation's expected response (from the WSDL), for condition suggestions.
#[tauri::command]
pub fn response_paths(state: State<AppState>, service: String, operation: String) -> CmdResult<Vec<String>> {
    with_project(&state, |p| {
        let binding = p.service(&service)?.file.binding.clone();
        let opts = soap_core::SampleOptions {
            comments: false,
            ..Default::default()
        };
        let sample = p.wsdl(&service)?.sample_response(&binding, &operation, &opts)?;
        Ok(project_store::testing::body_paths(&sample))
    })
}

pub fn log_traffic(app: &AppHandle, state: &State<AppState>, entry: LogEntry) {
    let to_file = state.settings.lock().map(|s| s.log_to_file).unwrap_or(false);
    if let Ok(mut log) = state.traffic.lock() {
        let stored = log.push(entry, to_file);
        let _ = app.emit("traffic", &stored);
    }
}

#[tauri::command]
pub fn get_traffic_log(state: State<AppState>) -> CmdResult<Vec<LogEntry>> {
    Ok(state.traffic.lock().map_err(err)?.list())
}

#[tauri::command]
pub fn clear_traffic_log(state: State<AppState>) -> CmdResult<()> {
    state.traffic.lock().map_err(err)?.clear();
    Ok(())
}

/// Today's log file (created if missing, so it can be revealed in the file manager).
#[tauri::command]
pub fn log_file_path(state: State<AppState>) -> CmdResult<String> {
    let log = state.traffic.lock().map_err(err)?;
    let path = log.file_for_today();
    std::fs::create_dir_all(&log.dir).map_err(err)?;
    if !path.exists() {
        std::fs::write(&path, "").map_err(err)?;
    }
    Ok(path.display().to_string())
}

#[tauri::command]
pub fn remove_service(state: State<AppState>, service: String) -> CmdResult<Project> {
    with_project(&state, |p| {
        p.remove_service(&service)?;
        Ok(p.clone())
    })
}

#[tauri::command]
pub fn update_service(state: State<AppState>, file: ServiceFile) -> CmdResult<Project> {
    with_project(&state, |p| {
        p.update_service(file)?;
        Ok(p.clone())
    })
}

#[tauri::command]
pub fn sample_request(state: State<AppState>, service: String, operation: String) -> CmdResult<String> {
    let opts = state.settings.lock().map_err(err)?.sample_options();
    with_project(&state, |p| p.sample_request(&service, &operation, &opts))
}

// ---------- requests ----------

#[tauri::command]
pub fn save_request(state: State<AppState>, service: String, operation: String, request: Request) -> CmdResult<Project> {
    with_project(&state, |p| {
        p.save_request(&service, &operation, request)?;
        Ok(p.clone())
    })
}

#[tauri::command]
pub fn new_request(state: State<AppState>, service: String, operation: String, name: Option<String>) -> CmdResult<(Project, String)> {
    let opts = state.settings.lock().map_err(err)?.sample_options();
    with_project(&state, |p| {
        let mut req = p.new_request(&service, &operation, name.as_deref())?;
        // Respect the user's sample options.
        if let Ok(body) = p.sample_request(&service, &operation, &opts) {
            req.body = body;
            p.save_request(&service, &operation, req.clone())?;
        }
        Ok((p.clone(), req.name))
    })
}

#[tauri::command]
pub fn clone_request(
    state: State<AppState>,
    service: String,
    operation: String,
    name: String,
    new_name: Option<String>,
) -> CmdResult<(Project, String)> {
    with_project(&state, |p| {
        let r = p.clone_request(&service, &operation, &name, new_name.as_deref())?;
        Ok((p.clone(), r.name))
    })
}

#[tauri::command]
pub fn rename_request(state: State<AppState>, service: String, operation: String, name: String, new_name: String) -> CmdResult<Project> {
    with_project(&state, |p| {
        p.rename_request(&service, &operation, &name, &new_name)?;
        Ok(p.clone())
    })
}

#[tauri::command]
pub fn delete_request(state: State<AppState>, service: String, operation: String, name: String) -> CmdResult<Project> {
    with_project(&state, |p| {
        p.delete_request(&service, &operation, &name)?;
        Ok(p.clone())
    })
}

#[tauri::command]
pub fn pretty_xml(xml: String) -> String {
    soap_core::pretty::pretty_print(&xml, "   ")
}

/// Contents of a file the user picked, for "Insert file as Base64" in the editor.
#[tauri::command]
pub async fn read_file_base64(file: String) -> CmdResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = std::fs::read(&file).map_err(err)?;
        Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
    })
    .await
    .map_err(err)?
}

/// Write bytes (Base64) to a file the user picked, e.g. a request screenshot.
#[tauri::command]
pub async fn write_file_base64(file: String, data: String) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(err)?;
        std::fs::write(&file, bytes).map_err(err)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub fn effective_endpoint(state: State<AppState>, service: String, environment: Option<String>, request: Request) -> CmdResult<String> {
    with_project(&state, |p| p.effective_endpoint(&service, environment.as_deref(), &request))
}

/// Send a request (with possibly unsaved edits). `id` allows cancelling via `cancel_request`.
#[tauri::command]
pub async fn send_request(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    service: String,
    operation: String,
    environment: Option<String>,
    request: Request,
) -> CmdResult<SendResult> {
    let prepared = with_project(&state, |p| p.prepare(&service, &operation, environment.as_deref(), &request))?;
    let timeout = state.settings.lock().map_err(err)?.timeout_ms;
    let client = http_client(&state)?;
    let (tx, rx) = oneshot::channel();
    state.inflight.lock().map_err(err)?.insert(id.clone(), tx);
    let preview = SendResult {
        url: prepared.url.clone(),
        request_headers: prepared.headers.clone(),
        request_body: prepared.body.clone(),
        warnings: prepared.warnings.clone(),
        cancelled: true,
        ..Default::default()
    };
    let result = tokio::select! {
        r = http::send(&client, prepared, timeout) => r,
        _ = rx => preview,
    };
    state.inflight.lock().map_err(err)?.remove(&id);
    let mut result = result;
    if result.error.is_none() && !result.cancelled && !request.settings.extract.is_empty() {
        let response = Response {
            status: result.status,
            headers: &result.headers,
            body: &result.body,
        };
        let extracted = extract_all(&request.settings.extract, &response);
        with_project(&state, |p| {
            p.apply_extracted(
                environment.as_deref(),
                &extracted,
                &format!("{service} › {operation} › {}", request.name),
            );
            Ok(())
        })?;
        result.extracted = extracted;
    }
    log_traffic(
        &app,
        &state,
        LogEntry {
            kind: "soap".into(),
            service: Some(service),
            operation: Some(operation),
            request: Some(request.name),
            environment,
            method: "POST".into(),
            url: result.url.clone(),
            request_headers: result.request_headers.clone(),
            request_body: result.request_body.clone(),
            status: result.status,
            status_text: result.status_text.clone(),
            response_headers: result.headers.clone(),
            response_body: result.body.clone(),
            elapsed_ms: result.elapsed_ms,
            size: result.size,
            error: result.error.clone(),
            cancelled: result.cancelled,
            soap_fault: result.soap_fault,
            ..Default::default()
        },
    );
    Ok(result)
}

#[tauri::command]
pub fn cancel_request(state: State<AppState>, id: String) -> CmdResult<()> {
    if let Some(tx) = state.inflight.lock().map_err(err)?.remove(&id) {
        let _ = tx.send(());
    }
    Ok(())
}

// ---------- response extraction ----------

/// Preview extractors against a response (live feedback while editing rules).
#[tauri::command]
pub fn test_extractors(extract: Vec<Extractor>, status: u16, headers: Vec<(String, String)>, body: String) -> Vec<ExtractResult> {
    // Unlike a real send, show every rule (also unnamed / disabled ones) so the editor can label them.
    extract
        .iter()
        .map(|e| {
            project_store::extract::extract(
                e,
                &Response {
                    status,
                    headers: &headers,
                    body: &body,
                },
            )
        })
        .collect()
}

/// Forget values taken from responses: one environment (`all = false`) or all.
#[tauri::command]
pub fn clear_session_vars(state: State<AppState>, environment: Option<String>, all: bool) -> CmdResult<Project> {
    with_project(&state, |p| {
        if all {
            p.clear_session(None);
        } else {
            p.clear_session(Some(environment.as_deref()));
        }
        Ok(p.clone())
    })
}

/// Current session variables (to refresh the UI after sends).
#[tauri::command]
pub fn session_vars(
    state: State<AppState>,
) -> CmdResult<std::collections::BTreeMap<String, std::collections::BTreeMap<String, project_store::extract::SessionValue>>> {
    with_project(&state, |p| Ok(p.session.clone()))
}

/// "Reset": drop one value taken from a response so the defined value applies again.
#[tauri::command]
pub fn clear_session_value(state: State<AppState>, environment: Option<String>, name: String) -> CmdResult<Project> {
    with_project(&state, |p| {
        p.clear_session_value(environment.as_deref(), &name);
        Ok(p.clone())
    })
}

/// "Make permanent": write a value taken from a response as the defined value.
#[tauri::command]
pub fn persist_session_value(
    state: State<AppState>,
    environment: Option<String>,
    name: String,
    target: project_store::extract::PersistTarget,
) -> CmdResult<Project> {
    with_project(&state, |p| {
        p.persist_session_value(environment.as_deref(), &name, target)?;
        Ok(p.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_binary_files_as_base64() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ğ file.bin");
        std::fs::write(&file, [0u8, 0xff, 0xfe, 0x0d, 0x0a]).unwrap();
        let path = file.to_string_lossy().into_owned();
        assert_eq!(tauri::async_runtime::block_on(read_file_base64(path)).unwrap(), "AP/+DQo=");

        let missing = dir.path().join("missing").to_string_lossy().into_owned();
        assert!(tauri::async_runtime::block_on(read_file_base64(missing)).is_err());

        let out = dir.path().join("shot.png").to_string_lossy().into_owned();
        tauri::async_runtime::block_on(write_file_base64(out.clone(), "AP/+DQo=".into())).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), [0u8, 0xff, 0xfe, 0x0d, 0x0a]);
        assert!(tauri::async_runtime::block_on(write_file_base64(out, "not base64!".into())).is_err());
    }
}
