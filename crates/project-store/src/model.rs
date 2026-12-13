//! Serialized file formats (project.yaml, service.yaml, request sidecars, local secrets).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use soap_core::wssec::WsSecurity;
use soap_core::SoapVersion;

pub const FORMAT_VERSION: u32 = 1;

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// `project.yaml`
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ProjectFile {
    pub format: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub description: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variables: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub environments: Vec<Environment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub auth_profiles: Vec<AuthProfile>,
    /// Service (interface) directory names under `services/`, in display order.
    #[serde(default)]
    pub services: Vec<String>,
}

impl ProjectFile {
    pub fn new(name: impl Into<String>) -> Self {
        ProjectFile {
            format: FORMAT_VERSION,
            name: name.into(),
            description: String::new(),
            variables: BTreeMap::new(),
            environments: Vec::new(),
            auth_profiles: Vec::new(),
            services: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Environment {
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variables: BTreeMap<String, String>,
    /// Service name -> endpoint URL for this environment.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub endpoints: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct BasicAuth {
    pub username: String,
    #[serde(default)]
    pub password: String,
}

/// Authentication settings. Several mechanisms may be combined (e.g. Basic + WS-Security).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct AuthConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub basic: Option<BasicAuth>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bearer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ws_security: Option<WsSecurity>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct AuthProfile {
    pub name: String,
    #[serde(flatten)]
    pub config: AuthConfig,
}

/// How a request (or service) chooses its authentication.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "kebab-case", tag = "mode")]
pub enum AuthSetting {
    /// Use the service default (for requests) or nothing (for services).
    #[default]
    Inherit,
    None,
    Profile {
        name: String,
    },
    Custom(AuthConfig),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Header {
    pub name: String,
    pub value: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}
fn is_true(b: &bool) -> bool {
    *b
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct OperationMeta {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub soap_action: String,
}

/// `services/<name>/service.yaml`
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ServiceFile {
    pub name: String,
    /// Binding namespace (the local name equals `binding`).
    #[serde(default)]
    pub namespace: String,
    pub binding: String,
    pub soap_version: SoapVersion,
    /// Id of the WSDL snapshot under `wsdl/<id>/`; empty when there is no WSDL.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub definition: String,
    #[serde(default)]
    pub endpoints: Vec<String>,
    #[serde(default)]
    pub operations: Vec<OperationMeta>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub auth: AuthSetting,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<Header>,
}

/// `services/<s>/<op>/<request>.yaml` — optional per-request settings.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct RequestSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<Header>,
    #[serde(skip_serializing_if = "is_default")]
    pub auth: AuthSetting,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub variables: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    /// Values to take from the response into session variables after sending.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extract: Vec<crate::extract::Extractor>,
}

impl RequestSettings {
    pub fn is_empty(&self) -> bool {
        *self == RequestSettings::default()
    }
}

/// `wsdl/<id>/manifest.yaml`: original locations mapped to local snapshot files.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct DefinitionManifest {
    pub root: String,
    pub files: BTreeMap<String, String>,
}

/// `project.local.yaml` — machine-local values (secrets). Overrides project/environment variables.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct LocalFile {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub variables: BTreeMap<String, String>,
    /// Environment name -> variable overrides.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub environments: BTreeMap<String, BTreeMap<String, String>>,
}
