//! Runs test cases: send the referenced request, evaluate its conditions,
//! report progress as `test-progress` events.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use project_store::extract::{extract_all, ExtractResult, Response};
use project_store::testing::{evaluate_case, resolve_variables, Assertion, AssertionResult, Exchange, TestCase, TestSuite};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::commands::{http_client, log_traffic, AppState};
use crate::http;
use crate::traffic::LogEntry;

#[derive(Clone, Debug, Serialize)]
pub struct CaseResult {
    pub index: usize,
    pub name: String,
    pub passed: bool,
    pub skipped: bool,
    /// The request could not be prepared or sent at all.
    pub error: Option<String>,
    pub environment: Option<String>,
    pub status: u16,
    pub elapsed_ms: u64,
    pub assertion: AssertionResult,
    pub response_headers: Vec<(String, String)>,
    pub response_body: String,
    pub extracted: Vec<ExtractResult>,
}

#[derive(Clone, Serialize)]
struct Progress<'a> {
    run_id: &'a str,
    result: &'a CaseResult,
}

fn skipped(index: usize, name: &str, why: Option<String>) -> CaseResult {
    CaseResult {
        index,
        name: name.to_string(),
        passed: false,
        skipped: why.is_none(),
        error: why,
        environment: None,
        status: 0,
        elapsed_ms: 0,
        assertion: AssertionResult::default(),
        response_headers: vec![],
        response_body: String::new(),
        extracted: vec![],
    }
}

#[tauri::command]
pub async fn run_tests(
    app: AppHandle,
    state: State<'_, AppState>,
    run_id: String,
    suite: TestSuite,
    environment: Option<String>,
    only: Option<Vec<usize>>,
) -> Result<Vec<CaseResult>, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    state
        .test_runs
        .lock()
        .map_err(|e| e.to_string())?
        .insert(run_id.clone(), cancel.clone());
    let only: Option<HashSet<usize>> = only.map(|v| v.into_iter().collect());
    let client = http_client(&state)?;
    let timeout = state.settings.lock().map_err(|e| e.to_string())?.timeout_ms;
    let mut results = Vec::new();

    for (index, case) in suite.cases.iter().enumerate() {
        if only.as_ref().is_some_and(|o| !o.contains(&index)) {
            continue;
        }
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let result = if case.disabled {
            skipped(index, &case.name, None)
        } else {
            let env = case.environment.clone().or_else(|| environment.clone());
            // Use the saved request from the project (with session variables from earlier cases).
            let prepared = {
                let guard = state.project.lock().map_err(|e| e.to_string())?;
                let p = guard.as_ref().ok_or("no project is open")?;
                // Uses the case's own body when it has a suite-specific copy.
                // Conditions see the variables as they are now, before this case's own extraction.
                p.prepare_case(case, env.as_deref())
                    .map(|(prepared, rules)| (prepared, rules, p.case_variables(case, env.as_deref())))
                    .map_err(|e| e.to_string())
            };
            match prepared {
                Err(e) => skipped(index, &case.name, Some(e)),
                Ok((prepared, request_rules, vars)) => {
                    let sent = http::send(&client, prepared, timeout).await;
                    log_traffic(
                        &app,
                        &state,
                        LogEntry {
                            kind: "soap".into(),
                            service: Some(case.service.clone()),
                            operation: Some(case.operation.clone()),
                            request: Some(case.request.clone()),
                            environment: env.clone(),
                            method: "POST".into(),
                            url: sent.url.clone(),
                            request_headers: sent.request_headers.clone(),
                            request_body: sent.request_body.clone(),
                            status: sent.status,
                            status_text: sent.status_text.clone(),
                            response_headers: sent.headers.clone(),
                            response_body: sent.body.clone(),
                            elapsed_ms: sent.elapsed_ms,
                            size: sent.size,
                            error: sent.error.clone(),
                            soap_fault: sent.soap_fault,
                            ..Default::default()
                        },
                    );
                    let ex = Exchange {
                        status: sent.status,
                        headers: &sent.headers,
                        body: &sent.body,
                        elapsed_ms: sent.elapsed_ms,
                        transport_error: sent.error.as_deref(),
                    };
                    let assertion = evaluate_case(&resolve_variables(&case.assert, &vars), &ex);
                    // Take values from the response: the request's own rules, then the case's.
                    let mut extracted = Vec::new();
                    if sent.error.is_none() {
                        let response = Response {
                            status: sent.status,
                            headers: &sent.headers,
                            body: &sent.body,
                        };
                        extracted = extract_all(&request_rules, &response);
                        extracted.extend(extract_all(&case.extract, &response));
                        if let Ok(mut guard) = state.project.lock() {
                            if let Some(p) = guard.as_mut() {
                                p.apply_extracted(env.as_deref(), &extracted, &format!("🧪 {} › {}", suite.name, case.name));
                            }
                        }
                    }
                    CaseResult {
                        index,
                        name: case.name.clone(),
                        passed: assertion.passed,
                        skipped: false,
                        error: sent.error.clone(),
                        environment: env,
                        status: sent.status,
                        elapsed_ms: sent.elapsed_ms,
                        assertion,
                        response_headers: sent.headers.clone(),
                        response_body: sent.pretty.clone().unwrap_or(sent.body.clone()),
                        extracted,
                    }
                }
            }
        };
        let _ = app.emit(
            "test-progress",
            Progress {
                run_id: &run_id,
                result: &result,
            },
        );
        results.push(result);
    }
    state.test_runs.lock().map_err(|e| e.to_string())?.remove(&run_id);
    Ok(results)
}

#[tauri::command]
pub fn cancel_tests(state: State<AppState>, run_id: String) -> Result<(), String> {
    if let Some(flag) = state.test_runs.lock().map_err(|e| e.to_string())?.get(&run_id) {
        flag.store(true, Ordering::SeqCst);
    }
    Ok(())
}

/// Re-evaluate conditions against an existing response (live feedback while editing).
#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "Tauri command: the parameters are the named arguments of invoke() in the UI"
)]
pub fn evaluate_assertion(
    state: State<'_, AppState>,
    assertion: Assertion,
    case: Option<serde_json::Value>,
    environment: Option<String>,
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
    elapsed_ms: u64,
    error: Option<String>,
) -> AssertionResult {
    let ex = Exchange {
        status,
        headers: &headers,
        body: &body,
        elapsed_ms,
        transport_error: error.as_deref(),
    };
    // `${var}` in conditions resolves against the variables as they are now.
    // A case that does not parse only loses variable resolution, not the evaluation.
    let vars = case
        .and_then(|c| serde_json::from_value::<TestCase>(c).ok())
        .and_then(|c| {
            let guard = state.project.lock().ok()?;
            Some(guard.as_ref()?.case_variables(&c, environment.as_deref()))
        })
        .unwrap_or_default();
    evaluate_case(&resolve_variables(&assertion, &vars), &ex)
}
