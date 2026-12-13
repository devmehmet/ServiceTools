//! Turn a stored request into a ready-to-send HTTP request: endpoint selection,
//! variable substitution, headers and authentication (Basic/Bearer/WS-Security).

use std::collections::BTreeMap;
use std::time::SystemTime;

use base64::Engine;
use serde::Serialize;

use crate::model::{AuthConfig, AuthSetting, Header};
use crate::project::{Project, Request};
use crate::{Error, Result};

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct PreparedRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub timeout_ms: Option<u64>,
    /// e.g. unresolved variables.
    pub warnings: Vec<String>,
}

/// Where a variable's effective value comes from (later layers win).
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum VariableSource {
    Project,
    ProjectLocal,
    Environment,
    EnvironmentLocal,
    /// Taken from a response (in memory, this session only).
    Session,
    Request,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ResolvedVariable {
    pub name: String,
    pub value: String,
    pub source: VariableSource,
    /// The value (and its layer) this one overrides, e.g. the defined environment value
    /// hidden by a value taken from a response.
    pub overrides: Option<(String, VariableSource)>,
    /// For session values: where and when they were taken from a response.
    pub origin: Option<String>,
    pub at: Option<String>,
}

impl Project {
    /// Effective variables with their source:
    /// project < local project < environment < local environment < session < request.
    pub fn variables_with_source(&self, environment: Option<&str>, request: Option<&Request>) -> BTreeMap<String, ResolvedVariable> {
        let mut vars: BTreeMap<String, ResolvedVariable> = BTreeMap::new();
        let mut put = |name: &str, value: &str, source: VariableSource, origin: Option<(&str, &str)>| {
            let overrides = vars.get(name).map(|prev| (prev.value.clone(), prev.source));
            vars.insert(
                name.to_string(),
                ResolvedVariable {
                    name: name.to_string(),
                    value: value.to_string(),
                    source,
                    overrides,
                    origin: origin.map(|o| o.0.to_string()),
                    at: origin.map(|o| o.1.to_string()),
                },
            );
        };
        for (k, v) in &self.file.variables {
            put(k, v, VariableSource::Project, None);
        }
        for (k, v) in &self.local.variables {
            put(k, v, VariableSource::ProjectLocal, None);
        }
        if let Some(env_name) = environment {
            if let Some(env) = self.file.environments.iter().find(|e| e.name == env_name) {
                for (k, v) in &env.variables {
                    put(k, v, VariableSource::Environment, None);
                }
            }
            for (k, v) in self.local.environments.get(env_name).into_iter().flatten() {
                put(k, v, VariableSource::EnvironmentLocal, None);
            }
        }
        for (k, v) in self.session.get(environment.unwrap_or("")).into_iter().flatten() {
            put(k, &v.value, VariableSource::Session, Some((&v.origin, &v.at)));
        }
        if let Some(r) = request {
            for (k, v) in &r.settings.variables {
                put(k, v, VariableSource::Request, None);
            }
        }
        vars
    }

    /// Effective variable values (see [`Project::variables_with_source`]).
    pub fn variables(&self, environment: Option<&str>, request: Option<&Request>) -> BTreeMap<String, String> {
        self.variables_with_source(environment, request)
            .into_iter()
            .map(|(k, v)| (k, v.value))
            .collect()
    }

    /// Endpoint precedence: request override > environment endpoint > first WSDL endpoint.
    pub fn effective_endpoint(&self, service: &str, environment: Option<&str>, request: &Request) -> Result<String> {
        if let Some(e) = request.settings.endpoint.as_ref().filter(|e| !e.trim().is_empty()) {
            return Ok(e.clone());
        }
        if let Some(env) = environment.and_then(|n| self.file.environments.iter().find(|e| e.name == n)) {
            if let Some(e) = env.endpoints.get(service).filter(|e| !e.trim().is_empty()) {
                return Ok(e.clone());
            }
        }
        self.service(service)?
            .file
            .endpoints
            .first()
            .cloned()
            .ok_or_else(|| Error::Other(format!("no endpoint configured for service '{service}'")))
    }

    pub(crate) fn resolve_auth(&self, service: &str, request: &Request) -> Result<Option<AuthConfig>> {
        let svc = self.service(service)?;
        let setting = match &request.settings.auth {
            AuthSetting::Inherit => &svc.file.auth,
            other => other,
        };
        Ok(match setting {
            AuthSetting::Inherit | AuthSetting::None => None,
            AuthSetting::Custom(c) => Some(c.clone()),
            AuthSetting::Profile { name } => Some(
                self.file
                    .auth_profiles
                    .iter()
                    .find(|p| &p.name == name)
                    .ok_or_else(|| Error::NotFound(format!("auth profile '{name}'")))?
                    .config
                    .clone(),
            ),
        })
    }

    /// Prepare `request` (which may contain unsaved edits) of `service`/`op` for sending.
    pub fn prepare(&self, service: &str, op: &str, environment: Option<&str>, request: &Request) -> Result<PreparedRequest> {
        self.prepare_at(service, op, environment, request, SystemTime::now())
    }

    pub fn prepare_at(
        &self,
        service: &str,
        op: &str,
        environment: Option<&str>,
        request: &Request,
        now: SystemTime,
    ) -> Result<PreparedRequest> {
        let svc = self.service(service)?;
        let operation = self.operation(service, op)?;
        let vars = self.variables(environment, Some(request));
        let mut missing: Vec<String> = Vec::new();
        let mut subst = |text: &str| -> String {
            let (out, m) = soap_core::vars::substitute(text, |n| vars.get(n).cloned());
            for v in m {
                if !missing.contains(&v) {
                    missing.push(v);
                }
            }
            out
        };

        let url = subst(&self.effective_endpoint(service, environment, request)?);
        let mut body = subst(request.body_for(environment));

        let mut headers = svc.file.soap_version.http_headers(&operation.soap_action);
        let add_headers = |list: &[Header], headers: &mut Vec<(String, String)>, subst: &mut dyn FnMut(&str) -> String| {
            for h in list.iter().filter(|h| h.enabled && !h.name.trim().is_empty()) {
                let value = subst(&h.value);
                // Later definitions override earlier ones with the same name.
                headers.retain(|(n, _)| !n.eq_ignore_ascii_case(&h.name));
                headers.push((h.name.trim().to_string(), value));
            }
        };
        add_headers(&svc.file.headers, &mut headers, &mut subst);
        add_headers(&request.settings.headers, &mut headers, &mut subst);

        if let Some(auth) = self.resolve_auth(service, request)? {
            if let Some(b) = &auth.basic {
                let creds = format!("{}:{}", subst(&b.username), subst(&b.password));
                let token = base64::engine::general_purpose::STANDARD.encode(creds);
                headers.retain(|(n, _)| !n.eq_ignore_ascii_case("Authorization"));
                headers.push(("Authorization".into(), format!("Basic {token}")));
            }
            if let Some(t) = &auth.bearer {
                headers.retain(|(n, _)| !n.eq_ignore_ascii_case("Authorization"));
                headers.push(("Authorization".into(), format!("Bearer {}", subst(t))));
            }
            if let Some(ws) = &auth.ws_security {
                let mut ws = ws.clone();
                ws.username = ws.username.map(|u| subst(&u));
                ws.password = ws.password.map(|p| subst(&p));
                if ws.is_enabled() {
                    body = soap_core::wssec::inject_header(&body, &ws.build_header(now, None))?;
                }
            }
        }

        let warnings = missing.into_iter().map(|v| format!("unresolved variable ${{{v}}}")).collect();
        Ok(PreparedRequest {
            url,
            headers,
            body,
            timeout_ms: request.settings.timeout_ms,
            warnings,
        })
    }
}
