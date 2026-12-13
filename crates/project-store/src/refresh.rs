//! "Update definition": re-read a service's WSDL, show what changed per operation,
//! and apply it without destroying user work.
//!
//! Rules:
//! - Only the generated sample request ("Request 1") is ever rewritten. If the user
//!   modified it, the caller chooses: overwrite, back it up first, or keep it.
//! - Other requests are never modified; instead the analysis lists elements that
//!   are new in the WSDL but missing from them, and elements they still use that
//!   were removed.
//! - When the service's binding no longer exists, the caller picks which binding
//!   of the new WSDL it maps to.

use std::collections::{BTreeMap, BTreeSet};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use soap_core::{SampleOptions, Wsdl, WsdlBundle};

use crate::fsutil::unique_name;
use crate::model::{OperationMeta, RequestSettings};
use crate::project::{Operation, Project, Request};
use crate::{Error, Result};

pub const SAMPLE_REQUEST: &str = "Request 1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Request1Action {
    /// Replace the body with the new sample.
    Overwrite,
    /// Save the current one as "Request 1 (backup …)", then overwrite.
    Backup,
    /// Leave it as it is.
    Keep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OperationStatus {
    Unchanged,
    Changed,
    Added,
    Removed,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RequestImpact {
    pub name: String,
    /// Elements that are new in the WSDL and not present in this request.
    pub missing: Vec<String>,
    /// Elements that were removed from the WSDL but are still in this request.
    pub obsolete: Vec<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct OperationChange {
    pub name: String,
    pub status: OperationStatus,
    /// Element paths (below soap:Body / soap:Header) added / removed in the sample.
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub old_sample: Option<String>,
    pub new_sample: Option<String>,
    pub has_request1: bool,
    /// "Request 1" exists and differs from the sample of the old definition.
    pub request1_modified: bool,
    /// Requests other than "Request 1" that may need manual updates.
    pub requests: Vec<RequestImpact>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RefreshAnalysis {
    pub service: String,
    pub old_binding: String,
    pub binding: String,
    pub operations: Vec<OperationChange>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct RefreshResult {
    pub overwritten: Vec<String>,
    /// (operation, backup request name)
    pub backups: Vec<(String, String)>,
    pub kept: Vec<String>,
    pub added_operations: Vec<String>,
    /// No longer in the WSDL: removed from the tree, files kept on disk.
    pub removed_operations: Vec<String>,
}

/// Bindings (interfaces) offered by a freshly loaded WSDL.
pub fn binding_names(bundle: &WsdlBundle) -> Result<Vec<String>> {
    Ok(Wsdl::parse(bundle)?.interfaces().into_iter().map(|i| i.name).collect())
}

/// Element paths such as `Add/intA` below SOAP Header/Body. Empty if `xml` does not parse.
pub fn element_paths(xml: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Ok(doc) = roxmltree::Document::parse(xml) else { return out };
    let root = doc.root_element();
    for section in root
        .children()
        .filter(|c| c.is_element() && matches!(c.tag_name().name(), "Body" | "Header"))
    {
        fn walk(node: roxmltree::Node, prefix: &str, out: &mut BTreeSet<String>) {
            for c in node.children().filter(|c| c.is_element()) {
                let path = if prefix.is_empty() {
                    c.tag_name().name().to_string()
                } else {
                    format!("{prefix}/{}", c.tag_name().name())
                };
                walk(c, &path, out);
                out.insert(path);
            }
        }
        walk(section, "", &mut out);
    }
    out
}

fn sample(wsdl: Option<&Wsdl>, binding: &str, op: &str, opts: &SampleOptions) -> Option<String> {
    wsdl.and_then(|w| w.sample_request(binding, op, opts).ok())
}

impl Project {
    /// Compare the service's current definition with `bundle` (using `binding` of the new WSDL).
    pub fn analyze_refresh(&self, service: &str, bundle: &WsdlBundle, binding: &str, opts: &SampleOptions) -> Result<RefreshAnalysis> {
        let svc = self.service(service)?;
        let old = self.wsdl(service).ok();
        let new = Wsdl::parse(bundle)?;
        let iface = new
            .interfaces()
            .into_iter()
            .find(|i| i.name == binding)
            .ok_or_else(|| Error::NotFound(format!("binding '{binding}' in the new WSDL")))?;
        let defaults = SampleOptions::default();

        let mut names: Vec<String> = svc.operations.iter().map(|o| o.name.clone()).collect();
        for o in &iface.operations {
            if !names.contains(&o.name) {
                names.push(o.name.clone());
            }
        }

        let mut operations = Vec::new();
        for name in names {
            let existing = svc.operations.iter().find(|o| o.name == name);
            let in_new = iface.operations.iter().any(|o| o.name == name);
            // Compare with default options so the user's sample settings don't cause false changes.
            let old_default = sample(old.as_ref(), &svc.file.binding, &name, &defaults);
            let new_default = sample(Some(&new), binding, &name, &defaults);
            let status = match (existing.is_some(), in_new) {
                (false, _) => OperationStatus::Added,
                (true, false) => OperationStatus::Removed,
                _ if old_default != new_default => OperationStatus::Changed,
                _ => OperationStatus::Unchanged,
            };
            let old_paths = old_default.as_deref().map(element_paths).unwrap_or_default();
            let new_paths = new_default.as_deref().map(element_paths).unwrap_or_default();
            let added: Vec<String> = new_paths.difference(&old_paths).cloned().collect();
            let removed: Vec<String> = old_paths.difference(&new_paths).cloned().collect();

            let mut has_request1 = false;
            let mut request1_modified = false;
            let mut requests = Vec::new();
            if let Some(op) = existing {
                for r in &op.requests {
                    if r.name == SAMPLE_REQUEST {
                        has_request1 = true;
                        let old_user = sample(old.as_ref(), &svc.file.binding, &name, opts);
                        let pristine = [old_default.as_deref(), old_user.as_deref()].contains(&Some(r.body.as_str()));
                        // Without the old definition we cannot tell: assume it was edited.
                        request1_modified = !pristine || old_default.is_none();
                        continue;
                    }
                    let mut paths = element_paths(&r.body);
                    for b in r.env_bodies.values() {
                        paths.extend(element_paths(b));
                    }
                    let missing: Vec<String> = added.iter().filter(|p| !paths.contains(*p)).cloned().collect();
                    let obsolete: Vec<String> = removed.iter().filter(|p| paths.contains(*p)).cloned().collect();
                    if !missing.is_empty() || !obsolete.is_empty() {
                        requests.push(RequestImpact {
                            name: r.name.clone(),
                            missing,
                            obsolete,
                        });
                    }
                }
            }
            operations.push(OperationChange {
                name,
                status,
                added,
                removed,
                old_sample: old_default,
                new_sample: new_default,
                has_request1,
                request1_modified,
                requests,
            });
        }
        Ok(RefreshAnalysis {
            service: service.to_string(),
            old_binding: svc.file.binding.clone(),
            binding: binding.to_string(),
            operations,
        })
    }

    /// Apply a refresh. `actions` decides what happens to a *modified* "Request 1" per
    /// operation (default: keep). Unmodified sample requests are always regenerated.
    pub fn apply_refresh(
        &mut self,
        service: &str,
        bundle: WsdlBundle,
        binding: &str,
        actions: &BTreeMap<String, Request1Action>,
        opts: &SampleOptions,
    ) -> Result<RefreshResult> {
        let analysis = self.analyze_refresh(service, &bundle, binding, opts)?;
        let new = Wsdl::parse(&bundle)?;
        let iface = new
            .interfaces()
            .into_iter()
            .find(|i| i.name == binding)
            .expect("checked by analyze_refresh");
        let svc = self.service(service)?.clone();

        // Replace the WSDL snapshot (keeping the definition id).
        let mut def = self.make_definition(bundle);
        def.id = if svc.file.definition.is_empty() {
            def.id
        } else {
            svc.file.definition.clone()
        };
        let _ = std::fs::remove_dir_all(self.dir.join("wsdl").join(&def.id));
        self.write_definition(&def)?;
        let def_id = def.id.clone();
        self.definitions.insert(def_id.clone(), def);

        let mut result = RefreshResult::default();
        let today = soap_core::wssec::format_utc(SystemTime::now())[..10].to_string();
        let mut operations = Vec::new();
        for o in &iface.operations {
            let change = analysis.operations.iter().find(|c| c.name == o.name);
            match svc.operations.iter().find(|x| x.name == o.name) {
                None => {
                    let body = new.sample_request(binding, &o.name, opts)?;
                    let req = Request {
                        name: SAMPLE_REQUEST.into(),
                        body,
                        settings: RequestSettings::default(),
                        env_bodies: BTreeMap::new(),
                    };
                    self.write_request(service, &o.name, &req)?;
                    operations.push(Operation {
                        name: o.name.clone(),
                        soap_action: o.soap_action.clone(),
                        requests: vec![req],
                    });
                    result.added_operations.push(o.name.clone());
                }
                Some(existing) => {
                    let mut op = Operation {
                        soap_action: o.soap_action.clone(),
                        ..existing.clone()
                    };
                    let changed = change.is_some_and(|c| c.status == OperationStatus::Changed);
                    if changed && change.is_some_and(|c| c.has_request1) {
                        let modified = change.is_some_and(|c| c.request1_modified);
                        let action = if modified {
                            actions.get(&o.name).copied().unwrap_or(Request1Action::Keep)
                        } else {
                            Request1Action::Overwrite
                        };
                        if action == Request1Action::Keep {
                            result.kept.push(o.name.clone());
                        } else {
                            let idx = op.requests.iter().position(|r| r.name == SAMPLE_REQUEST).expect("has_request1");
                            if action == Request1Action::Backup {
                                let names: Vec<&str> = op.requests.iter().map(|r| r.name.as_str()).collect();
                                let backup_name = unique_name(&format!("{SAMPLE_REQUEST} (backup {today})"), &names);
                                let backup = Request {
                                    name: backup_name.clone(),
                                    ..op.requests[idx].clone()
                                };
                                self.write_request(service, &o.name, &backup)?;
                                op.requests.push(backup);
                                result.backups.push((o.name.clone(), backup_name));
                            }
                            let body = new.sample_request(binding, &o.name, opts)?;
                            op.requests[idx].body = body;
                            let r = op.requests[idx].clone();
                            self.write_request(service, &o.name, &r)?;
                            result.overwritten.push(o.name.clone());
                        }
                        op.requests.sort_by(|a, b| crate::fsutil::natural_cmp(&a.name, &b.name));
                    }
                    operations.push(op);
                }
            }
        }
        result.removed_operations = svc
            .operations
            .iter()
            .filter(|o| !iface.operations.iter().any(|n| n.name == o.name))
            .map(|o| o.name.clone())
            .collect();

        let s = self.service_mut(service)?;
        s.file.binding = iface.name.clone();
        s.file.namespace = iface.namespace.clone();
        s.file.soap_version = iface.soap_version;
        s.file.definition = def_id;
        s.file.operations = operations
            .iter()
            .map(|o| OperationMeta {
                name: o.name.clone(),
                soap_action: o.soap_action.clone(),
            })
            .collect();
        for e in iface.endpoints {
            if !s.file.endpoints.contains(&e) {
                s.file.endpoints.push(e);
            }
        }
        s.operations = operations;
        self.save_service_file(service)?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::element_paths;

    #[test]
    fn paths_below_body_and_header() {
        let xml = r#"<s:Envelope xmlns:s="x"><s:Header><h:Auth xmlns:h="h"><h:t>1</h:t></h:Auth></s:Header><s:Body><a:Add xmlns:a="a"><a:x>1</a:x><a:y><a:z/></a:y></a:Add></s:Body></s:Envelope>"#;
        let p: Vec<_> = element_paths(xml).into_iter().collect();
        assert_eq!(p, vec!["Add", "Add/x", "Add/y", "Add/y/z", "Auth", "Auth/t"]);
        assert!(element_paths("not xml").is_empty());
    }
}
