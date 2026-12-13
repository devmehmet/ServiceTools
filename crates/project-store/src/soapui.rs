//! Import of SoapUI (`soapui-project.xml`) projects.
//!
//! Imported: WSDL interfaces (from the embedded definition cache), endpoints,
//! operations, requests (body, endpoint, HTTP headers, Basic / WS-Security
//! credentials) and project properties. Test suites, mock services and other
//! SoapUI-specific features are skipped and listed in the report.

use std::collections::BTreeMap;
use std::path::Path;

use roxmltree::Node;
use serde::Serialize;
use soap_core::wssec::{PasswordType, WsSecurity};
use soap_core::{SoapVersion, Wsdl, WsdlBundle};

use crate::fsutil::{sanitize, unique_name, validate_name, write_yaml};
use crate::model::*;
use crate::project::{Operation, Project, Request, Service};
use crate::{Error, Result};

pub const SOAPUI_NS: &str = "http://eviware.com/soapui/config";

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct ImportReport {
    pub services: usize,
    pub requests: usize,
    pub variables: usize,
    pub warnings: Vec<String>,
}

fn con<'a, 'i>(node: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children()
        .filter(move |c| c.is_element() && c.tag_name().name() == name && c.tag_name().namespace() == Some(SOAPUI_NS))
}

fn con_text(node: Node, name: &'static str) -> Option<String> {
    con(node, name).next().map(|n| n.text().unwrap_or("").to_string())
}

/// Text content including CDATA sections.
fn full_text(node: Node) -> String {
    node.children().filter(|c| c.is_text()).map(|c| c.text().unwrap_or("")).collect()
}

/// SoapUI property expansions → our `${name}` syntax.
fn convert_expansions(text: &str, warnings: &mut Vec<String>, context: &str) -> String {
    let mut out = text.to_string();
    for scope in ["#Project#", "#Global#", "#Env#"] {
        out = out.replace(&format!("${{{scope}"), "${");
    }
    if out.contains("${#") || out.contains("${=") {
        warnings.push(format!(
            "{context}: contains SoapUI-specific property expansions that were left unchanged"
        ));
    }
    out
}

fn normalize_url(u: &str) -> String {
    url::Url::parse(u.trim())
        .map(|x| x.to_string())
        .unwrap_or_else(|_| u.trim().to_string())
}

/// Request headers are stored as an escaped XML fragment inside a setting.
fn parse_headers(call: Node, warnings: &mut Vec<String>, context: &str) -> Vec<Header> {
    let Some(settings) = con(call, "settings").next() else {
        return Vec::new();
    };
    let Some(setting) = con(settings, "setting").find(|s| s.attribute("id").is_some_and(|id| id.ends_with("@request-headers"))) else {
        return Vec::new();
    };
    let fragment = full_text(setting);
    if fragment.trim().is_empty() {
        return Vec::new();
    }
    let doc = match roxmltree::Document::parse(&fragment) {
        Ok(d) => d,
        Err(_) => {
            warnings.push(format!("{context}: could not read HTTP headers"));
            return Vec::new();
        }
    };
    doc.descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "entry")
        .filter_map(|e| {
            Some(Header {
                name: e.attribute("key")?.to_string(),
                value: convert_expansions(e.attribute("value").unwrap_or(""), warnings, context),
                enabled: true,
            })
        })
        .collect()
}

fn parse_credentials(call: Node) -> AuthSetting {
    let Some(c) = con(call, "credentials").next() else {
        return AuthSetting::Inherit;
    };
    let username = con_text(c, "username").unwrap_or_default();
    let password = con_text(c, "password").unwrap_or_default();
    let auth_type = con_text(c, "authType").unwrap_or_default();
    let wss_type = con_text(c, "wssPasswordType").unwrap_or_default();
    if username.is_empty() {
        return AuthSetting::Inherit;
    }
    let mut cfg = AuthConfig::default();
    // WS-Security (UsernameToken) is configured independently of the HTTP auth type.
    if matches!(wss_type.as_str(), "PasswordText" | "PasswordDigest") {
        cfg.ws_security = Some(WsSecurity {
            username: Some(username.clone()),
            password: Some(password.clone()),
            password_type: if wss_type == "PasswordDigest" {
                PasswordType::Digest
            } else {
                PasswordType::Text
            },
            add_nonce: true,
            add_created: true,
            ..Default::default()
        });
    }
    let explicit_basic = matches!(auth_type.as_str(), "Basic" | "Preemptive");
    let implicit_basic = cfg.ws_security.is_none() && auth_type != "No Authorization" && auth_type != "NTLM";
    if explicit_basic || implicit_basic {
        cfg.basic = Some(BasicAuth { username, password });
    }
    if cfg == AuthConfig::default() {
        return AuthSetting::Inherit;
    }
    AuthSetting::Custom(cfg)
}

/// Import `soapui_xml` into a new project at `dir`.
pub fn import_soapui(soapui_xml: &str, dir: &Path) -> Result<(Project, ImportReport)> {
    let doc = roxmltree::Document::parse_with_options(
        soapui_xml,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )
    .map_err(|e| Error::Other(format!("not a valid SoapUI project: {e}")))?;
    let root = doc.root_element();
    if root.tag_name().name() != "soapui-project" || root.tag_name().namespace() != Some(SOAPUI_NS) {
        return Err(Error::Other("not a SoapUI project (expected <con:soapui-project>)".into()));
    }
    let name = root.attribute("name").unwrap_or("Imported project");
    let mut project = Project::create(dir, name)?;
    let mut report = ImportReport::default();
    let w = &mut report.warnings;

    // Project properties → variables.
    if let Some(props) = con(root, "properties").next() {
        for p in con(props, "property") {
            if let Some(n) = con_text(p, "name") {
                project.file.variables.insert(n, con_text(p, "value").unwrap_or_default());
                report.variables += 1;
            }
        }
    }

    for iface in con(root, "interface") {
        let iface_name = iface.attribute("name").unwrap_or("Interface");
        if plain_attr(iface, "type").is_some_and(|t| t != "wsdl") {
            w.push(format!(
                "interface '{iface_name}': only WSDL/SOAP interfaces are supported (REST skipped)"
            ));
            continue;
        }
        let (binding_ns, binding_local) = match iface
            .attribute("bindingName")
            .and_then(|b| b.strip_prefix('{'))
            .and_then(|b| b.split_once('}'))
        {
            Some((ns, local)) => (ns.to_string(), local.to_string()),
            None => (String::new(), iface_name.to_string()),
        };
        let soap_version = if iface.attribute("soapVersion") == Some("1_2") {
            SoapVersion::Soap12
        } else {
            SoapVersion::Soap11
        };

        // Embedded WSDL snapshot.
        let mut definition_id = String::new();
        let mut wsdl: Option<Wsdl> = None;
        if let Some(cache) = con(iface, "definitionCache").next() {
            let mut documents = BTreeMap::new();
            for part in con(cache, "part") {
                let (Some(url), Some(content)) = (con(part, "url").next(), con(part, "content").next()) else {
                    continue;
                };
                documents.insert(normalize_url(&full_text(url)), full_text(content));
            }
            let root_part = cache
                .attribute("rootPart")
                .map(normalize_url)
                .or_else(|| documents.keys().next().cloned())
                .unwrap_or_default();
            let bundle = WsdlBundle {
                root: root_part,
                documents,
            };
            match Wsdl::parse(&bundle) {
                Ok(parsed) => {
                    // Reuse a definition already created for another binding of the same WSDL.
                    let existing = project
                        .definitions
                        .values()
                        .find(|d| d.manifest.root == bundle.root)
                        .map(|d| d.id.clone());
                    definition_id = match existing {
                        Some(id) => id,
                        None => {
                            let def = project.make_definition(bundle);
                            project.write_definition(&def)?;
                            let id = def.id.clone();
                            project.definitions.insert(id.clone(), def);
                            id
                        }
                    };
                    wsdl = Some(parsed);
                }
                Err(e) => w.push(format!(
                    "interface '{iface_name}': embedded WSDL could not be parsed ({e}); requests imported without WSDL"
                )),
            }
        } else {
            w.push(format!(
                "interface '{iface_name}': no cached WSDL in project; sample generation will be unavailable"
            ));
        }

        let mut endpoints: Vec<String> = con(iface, "endpoints")
            .flat_map(|e| con(e, "endpoint"))
            .map(|e| e.text().unwrap_or("").trim().to_string())
            .filter(|e| !e.is_empty())
            .collect();
        if endpoints.is_empty() {
            if let Some(i) = wsdl
                .as_ref()
                .and_then(|x| x.interfaces().into_iter().find(|i| i.name == binding_local))
            {
                endpoints = i.endpoints;
            }
        }

        let existing: Vec<&str> = project.services.iter().map(|s| s.file.name.as_str()).collect();
        let service_name = unique_name(&sanitize(iface_name), &existing);
        let mut operations = Vec::new();
        for op in con(iface, "operation") {
            let op_name = op.attribute("name").unwrap_or("operation").to_string();
            if validate_name(&op_name).is_err() {
                w.push(format!("operation '{op_name}' has a name that cannot be used as a folder; skipped"));
                continue;
            }
            let mut requests: Vec<Request> = Vec::new();
            for call in con(op, "call") {
                let raw_name = call.attribute("name").unwrap_or("Request");
                let ctx = format!("{service_name}/{op_name}/{raw_name}");
                let names: Vec<&str> = requests.iter().map(|r| r.name.as_str()).collect();
                let req_name = unique_name(&sanitize(raw_name), &names);
                if req_name != raw_name {
                    w.push(format!("{ctx}: renamed to '{req_name}'"));
                }
                let body = con(call, "request").next().map(full_text).unwrap_or_default();
                let body = convert_expansions(&body, w, &ctx);
                let endpoint = con_text(call, "endpoint")
                    .map(|e| convert_expansions(e.trim(), w, &ctx))
                    .filter(|e| !e.is_empty() && !endpoints.first().is_some_and(|f| f == e));
                let settings = RequestSettings {
                    endpoint,
                    headers: parse_headers(call, w, &ctx),
                    auth: parse_credentials(call),
                    ..Default::default()
                };
                requests.push(Request {
                    name: req_name,
                    body,
                    settings,
                    env_bodies: Default::default(),
                });
            }
            report.requests += requests.len();
            operations.push(Operation {
                name: op_name,
                soap_action: op.attribute("action").unwrap_or("").to_string(),
                requests,
            });
        }

        let file = ServiceFile {
            name: service_name.clone(),
            namespace: binding_ns,
            binding: binding_local,
            soap_version,
            definition: definition_id,
            endpoints,
            operations: operations
                .iter()
                .map(|o| OperationMeta {
                    name: o.name.clone(),
                    soap_action: o.soap_action.clone(),
                })
                .collect(),
            auth: AuthSetting::Inherit,
            headers: Vec::new(),
        };
        write_yaml(&project.service_dir(&service_name).join("service.yaml"), &file)?;
        for o in &operations {
            std::fs::create_dir_all(project.service_dir(&service_name).join(&o.name)).map_err(|e| Error::io(dir, e))?;
            for r in &o.requests {
                project.write_request(&service_name, &o.name, r)?;
            }
        }
        project.services.push(Service { file, operations });
        project.file.services.push(service_name);
        report.services += 1;
    }

    let skipped = |name: &'static str| con(root, name).count();
    for (tag, label) in [
        ("testSuite", "test suite(s)"),
        ("mockService", "mock service(s)"),
        ("restMockService", "REST mock service(s)"),
    ] {
        let n = skipped(tag);
        if n > 0 {
            w.push(format!("{n} {label} skipped (not supported)"));
        }
    }
    if con(root, "wssContainer")
        .next()
        .is_some_and(|c| c.children().any(|x| x.is_element()))
    {
        w.push(
            "project-level WS-Security configurations (outgoing/incoming wss) were not imported; configure an auth profile instead".into(),
        );
    }

    project.save_project_file()?;
    Ok((project, report))
}

/// Attribute without a namespace (`type`, as opposed to `xsi:type`).
fn plain_attr<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.namespace().is_none() && a.name() == name)
        .map(|a| a.value())
}
