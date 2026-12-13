//! In-memory project backed by the folder format.
//!
//! ```text
//! <dir>/project.yaml
//! <dir>/project.local.yaml            (secrets, not meant for VCS)
//! <dir>/wsdl/<id>/manifest.yaml + snapshot files
//! <dir>/services/<svc>/service.yaml
//! <dir>/services/<svc>/<op>/<request>.xml   (+ optional <request>.yaml)
//! <dir>/.servicetools/workspace.json   (UI state)
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use soap_core::{Fetcher, SampleOptions, Wsdl, WsdlBundle};

use crate::fsutil::{natural_cmp, read_text, read_yaml, sanitize, unique_name, validate_name, write_atomic, write_yaml};
use crate::model::*;
use crate::{Error, Result};

pub const PROJECT_FILE: &str = "project.yaml";
pub const LOCAL_FILE: &str = "project.local.yaml";
const WORKSPACE_FILE: &str = ".servicetools/workspace.json";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Request {
    pub name: String,
    /// Default body, used for environments without an override.
    pub body: String,
    #[serde(default)]
    pub settings: RequestSettings,
    /// Environment name -> body override (`<request>.env/<ENV>.xml` on disk).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env_bodies: BTreeMap<String, String>,
}

impl Request {
    /// The body that is sent in `environment`.
    pub fn body_for(&self, environment: Option<&str>) -> &str {
        environment
            .and_then(|e| self.env_bodies.get(e))
            .map(String::as_str)
            .unwrap_or(&self.body)
    }
}

/// `<dir>/<request>.xml` -> `<dir>/<request>.env`
fn env_dir(xml: &Path) -> PathBuf {
    xml.with_extension("env")
}

fn rename_path(from: &Path, to: &Path) -> Result<()> {
    if from.exists() {
        std::fs::rename(from, to).map_err(|e| Error::io(from, e))?;
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Operation {
    pub name: String,
    pub soap_action: String,
    pub requests: Vec<Request>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Service {
    #[serde(flatten)]
    pub file: ServiceFile,
    #[serde(rename = "operation_list")]
    pub operations: Vec<Operation>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Definition {
    pub id: String,
    pub manifest: DefinitionManifest,
    /// Original location -> document text.
    #[serde(skip)]
    pub documents: BTreeMap<String, String>,
}

impl Definition {
    pub fn bundle(&self) -> WsdlBundle {
        WsdlBundle {
            root: self.manifest.root.clone(),
            documents: self.documents.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Project {
    pub dir: PathBuf,
    pub file: ProjectFile,
    pub local: LocalFile,
    pub definitions: BTreeMap<String, Definition>,
    pub services: Vec<Service>,
    /// Non-fatal problems found while opening.
    pub warnings: Vec<String>,
    /// `tests/<name>.yaml`
    pub test_suites: Vec<crate::testing::TestSuite>,
    /// Values taken from responses, per environment ("" = no environment). Never written to disk.
    pub session: BTreeMap<String, BTreeMap<String, crate::extract::SessionValue>>,
}

impl Project {
    // ---------- create / open / save ----------

    pub fn create(dir: &Path, name: &str) -> Result<Project> {
        if dir.join(PROJECT_FILE).exists() {
            return Err(Error::Exists(dir.join(PROJECT_FILE).display().to_string()));
        }
        let p = Project {
            dir: dir.to_path_buf(),
            file: ProjectFile::new(name),
            local: LocalFile::default(),
            definitions: BTreeMap::new(),
            services: Vec::new(),
            warnings: Vec::new(),
            test_suites: Vec::new(),
            session: BTreeMap::new(),
        };
        p.save_project_file()?;
        write_atomic(&dir.join(".gitignore"), &format!("{LOCAL_FILE}\n.servicetools/\n"))?;
        Ok(p)
    }

    pub fn open(dir: &Path) -> Result<Project> {
        let file: ProjectFile = read_yaml(&dir.join(PROJECT_FILE))?;
        if file.format > FORMAT_VERSION {
            return Err(Error::Other(format!(
                "project format {} is newer than supported ({FORMAT_VERSION})",
                file.format
            )));
        }
        let local_path = dir.join(LOCAL_FILE);
        let local = if local_path.exists() {
            read_yaml(&local_path)?
        } else {
            LocalFile::default()
        };
        let mut p = Project {
            dir: dir.to_path_buf(),
            file,
            local,
            definitions: BTreeMap::new(),
            services: Vec::new(),
            warnings: Vec::new(),
            test_suites: Vec::new(),
            session: BTreeMap::new(),
        };
        for name in p.file.services.clone() {
            match p.load_service(&name) {
                Ok(s) => {
                    if !s.file.definition.is_empty() && !p.definitions.contains_key(&s.file.definition) {
                        match p.load_definition(&s.file.definition) {
                            Ok(d) => {
                                p.definitions.insert(d.id.clone(), d);
                            }
                            Err(e) => p.warnings.push(e.to_string()),
                        }
                    }
                    p.services.push(s);
                }
                Err(e) => p.warnings.push(e.to_string()),
            }
        }
        match crate::suites::load_suites(&p.dir) {
            Ok((suites, warnings)) => {
                p.test_suites = suites;
                p.warnings.extend(warnings);
            }
            Err(e) => p.warnings.push(e.to_string()),
        }
        Ok(p)
    }

    fn load_definition(&self, id: &str) -> Result<Definition> {
        let dir = self.dir.join("wsdl").join(id);
        let manifest: DefinitionManifest = read_yaml(&dir.join("manifest.yaml"))?;
        let mut documents = BTreeMap::new();
        for (location, file) in &manifest.files {
            documents.insert(location.clone(), read_text(&dir.join(file))?);
        }
        Ok(Definition {
            id: id.to_string(),
            manifest,
            documents,
        })
    }

    fn load_service(&self, name: &str) -> Result<Service> {
        let dir = self.service_dir(name);
        let file: ServiceFile = read_yaml(&dir.join("service.yaml"))?;
        let mut operations: Vec<Operation> = file
            .operations
            .iter()
            .map(|o| Operation {
                name: o.name.clone(),
                soap_action: o.soap_action.clone(),
                requests: Vec::new(),
            })
            .collect();
        for op in &mut operations {
            op.requests = load_requests(&dir.join(&op.name))?;
        }
        Ok(Service { file, operations })
    }

    pub fn save_project_file(&self) -> Result<()> {
        write_yaml(&self.dir.join(PROJECT_FILE), &self.file)
    }

    pub fn save_local(&self) -> Result<()> {
        write_yaml(&self.dir.join(LOCAL_FILE), &self.local)
    }

    pub fn save_service_file(&self, service: &str) -> Result<()> {
        let s = self.service(service)?;
        write_yaml(&self.service_dir(service).join("service.yaml"), &s.file)
    }

    /// Write everything (used after import).
    pub fn save_all(&self) -> Result<()> {
        self.save_project_file()?;
        if self.local != LocalFile::default() {
            self.save_local()?;
        }
        for d in self.definitions.values() {
            self.write_definition(d)?;
        }
        for s in &self.services {
            self.save_service_file(&s.file.name)?;
            for op in &s.operations {
                for r in &op.requests {
                    self.write_request(&s.file.name, &op.name, r)?;
                }
            }
        }
        Ok(())
    }

    // ---------- paths & lookup ----------

    pub(crate) fn service_dir(&self, service: &str) -> PathBuf {
        self.dir.join("services").join(service)
    }

    pub fn request_path(&self, service: &str, op: &str, request: &str) -> PathBuf {
        self.service_dir(service).join(op).join(format!("{request}.xml"))
    }

    pub fn service(&self, name: &str) -> Result<&Service> {
        self.services
            .iter()
            .find(|s| s.file.name == name)
            .ok_or_else(|| Error::NotFound(format!("service '{name}'")))
    }

    pub(crate) fn service_mut(&mut self, name: &str) -> Result<&mut Service> {
        self.services
            .iter_mut()
            .find(|s| s.file.name == name)
            .ok_or_else(|| Error::NotFound(format!("service '{name}'")))
    }

    pub fn operation(&self, service: &str, op: &str) -> Result<&Operation> {
        self.service(service)?
            .operations
            .iter()
            .find(|o| o.name == op)
            .ok_or_else(|| Error::NotFound(format!("operation '{op}'")))
    }

    fn operation_mut(&mut self, service: &str, op: &str) -> Result<&mut Operation> {
        self.service_mut(service)?
            .operations
            .iter_mut()
            .find(|o| o.name == op)
            .ok_or_else(|| Error::NotFound(format!("operation '{op}'")))
    }

    pub fn request(&self, service: &str, op: &str, name: &str) -> Result<&Request> {
        self.operation(service, op)?
            .requests
            .iter()
            .find(|r| r.name == name)
            .ok_or_else(|| Error::NotFound(format!("request '{name}'")))
    }

    // ---------- WSDL ----------

    pub fn wsdl(&self, service: &str) -> Result<Wsdl> {
        let s = self.service(service)?;
        let d = self
            .definitions
            .get(&s.file.definition)
            .ok_or_else(|| Error::NotFound(format!("WSDL for service '{service}'")))?;
        Ok(Wsdl::parse(&d.bundle())?)
    }

    pub fn sample_request(&self, service: &str, op: &str, opts: &SampleOptions) -> Result<String> {
        let s = self.service(service)?;
        Ok(self.wsdl(service)?.sample_request(&s.file.binding, op, opts)?)
    }

    /// Import a WSDL: snapshot all documents, add one service per SOAP binding and
    /// a sample request per operation. Returns the new service names.
    pub fn add_wsdl(&mut self, location: &str, fetcher: &dyn Fetcher) -> Result<Vec<String>> {
        let bundle = soap_core::load_bundle(location, fetcher)?;
        self.add_bundle(bundle)
    }

    pub fn add_bundle(&mut self, bundle: WsdlBundle) -> Result<Vec<String>> {
        let wsdl = Wsdl::parse(&bundle)?;
        let interfaces = wsdl.interfaces();
        if interfaces.is_empty() {
            return Err(Error::Other("the WSDL contains no SOAP bindings".into()));
        }
        let def = self.make_definition(bundle);
        self.write_definition(&def)?;
        let def_id = def.id.clone();
        self.definitions.insert(def_id.clone(), def);

        let mut added = Vec::new();
        for iface in interfaces {
            let existing: Vec<&str> = self.services.iter().map(|s| s.file.name.as_str()).collect();
            let name = unique_name(&sanitize(&iface.name), &existing);
            let file = ServiceFile {
                name: name.clone(),
                namespace: iface.namespace.clone(),
                binding: iface.name.clone(),
                soap_version: iface.soap_version,
                definition: def_id.clone(),
                endpoints: iface.endpoints.clone(),
                operations: iface
                    .operations
                    .iter()
                    .map(|o| OperationMeta {
                        name: o.name.clone(),
                        soap_action: o.soap_action.clone(),
                    })
                    .collect(),
                auth: AuthSetting::Inherit,
                headers: Vec::new(),
            };
            let mut operations = Vec::new();
            for o in &iface.operations {
                let body = wsdl.sample_request(&iface.name, &o.name, &SampleOptions::default())?;
                let req = Request {
                    name: "Request 1".into(),
                    body,
                    settings: RequestSettings::default(),
                    env_bodies: BTreeMap::new(),
                };
                write_atomic(
                    &self.dir.join("services").join(&name).join(&o.name).join("Request 1.xml"),
                    &req.body,
                )?;
                operations.push(Operation {
                    name: o.name.clone(),
                    soap_action: o.soap_action.clone(),
                    requests: vec![req],
                });
            }
            write_yaml(&self.service_dir(&name).join("service.yaml"), &file)?;
            self.services.push(Service { file, operations });
            self.file.services.push(name.clone());
            added.push(name);
        }
        self.save_project_file()?;
        Ok(added)
    }

    /// Re-fetch a service's WSDL and update operations / snapshot. Existing requests are kept;
    /// operations that appear get a sample request. Returns names of removed operations
    /// (kept on disk, but no longer listed).
    pub fn refresh_definition(&mut self, service: &str, fetcher: &dyn Fetcher) -> Result<Vec<String>> {
        let bundle = soap_core::load_bundle(&self.definition_root(service)?, fetcher)?;
        let binding = self.service(service)?.file.binding.clone();
        let opts = SampleOptions::default();
        let result = self.apply_refresh(service, bundle, &binding, &BTreeMap::new(), &opts)?;
        Ok(result.removed_operations)
    }

    /// Original location of the service's WSDL (used to re-fetch it).
    pub fn definition_root(&self, service: &str) -> Result<String> {
        let s = self.service(service)?;
        self.definitions
            .get(&s.file.definition)
            .map(|d| d.manifest.root.clone())
            .ok_or_else(|| Error::NotFound(format!("WSDL for service '{service}'")))
    }

    pub(crate) fn make_definition(&self, bundle: WsdlBundle) -> Definition {
        let root_stem = file_name_from_location(&bundle.root);
        let root_stem = root_stem.split('.').next().unwrap_or("wsdl").to_string();
        let existing: Vec<&str> = self.definitions.keys().map(|s| s.as_str()).collect();
        let id = unique_name(&sanitize(&root_stem), &existing).replace([' ', '(', ')'], "");
        let mut files = BTreeMap::new();
        let mut used: Vec<String> = Vec::new();
        for (location, text) in &bundle.documents {
            let mut name = sanitize(&file_name_from_location(location));
            let ext = if root_is_schema(text) { ".xsd" } else { ".wsdl" };
            if !name.to_ascii_lowercase().ends_with(ext) {
                name.push_str(ext);
            }
            let refs: Vec<&str> = used.iter().map(|s| s.as_str()).collect();
            let name = unique_name(&name, &refs);
            used.push(name.clone());
            files.insert(location.clone(), name);
        }
        Definition {
            id,
            manifest: DefinitionManifest {
                root: bundle.root.clone(),
                files,
            },
            documents: bundle.documents,
        }
    }

    pub(crate) fn write_definition(&self, d: &Definition) -> Result<()> {
        let dir = self.dir.join("wsdl").join(&d.id);
        for (location, file) in &d.manifest.files {
            if let Some(text) = d.documents.get(location) {
                write_atomic(&dir.join(file), text)?;
            }
        }
        write_yaml(&dir.join("manifest.yaml"), &d.manifest)
    }

    // ---------- services ----------

    pub fn remove_service(&mut self, service: &str) -> Result<()> {
        let idx = self
            .services
            .iter()
            .position(|s| s.file.name == service)
            .ok_or_else(|| Error::NotFound(format!("service '{service}'")))?;
        let removed = self.services.remove(idx);
        self.file.services.retain(|s| s != service);
        self.save_project_file()?;
        let dir = self.service_dir(service);
        std::fs::remove_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
        let def = removed.file.definition;
        if !def.is_empty() && !self.services.iter().any(|s| s.file.definition == def) {
            self.definitions.remove(&def);
            let _ = std::fs::remove_dir_all(self.dir.join("wsdl").join(&def));
        }
        Ok(())
    }

    pub fn update_service(&mut self, file: ServiceFile) -> Result<()> {
        let name = file.name.clone();
        let svc = self.service_mut(&name)?;
        svc.file = ServiceFile {
            operations: svc.file.operations.clone(),
            ..file
        };
        self.save_service_file(&name)
    }

    // ---------- requests ----------

    pub(crate) fn write_request(&self, service: &str, op: &str, r: &Request) -> Result<()> {
        let xml = self.request_path(service, op, &r.name);
        write_atomic(&xml, &r.body)?;
        let meta = xml.with_extension("yaml");
        if r.settings.is_empty() {
            if meta.exists() {
                std::fs::remove_file(&meta).map_err(|e| Error::io(&meta, e))?;
            }
        } else {
            write_yaml(&meta, &r.settings)?;
        }
        // Environment overrides: write current ones, remove stale files.
        let dir = env_dir(&xml);
        for (env, body) in &r.env_bodies {
            validate_name(env)?;
            write_atomic(&dir.join(format!("{env}.xml")), body)?;
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let stale = path.extension().and_then(|e| e.to_str()) == Some("xml")
                    && path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|env| !r.env_bodies.contains_key(env));
                if stale {
                    std::fs::remove_file(&path).map_err(|e| Error::io(&path, e))?;
                }
            }
            if std::fs::read_dir(&dir).map(|mut d| d.next().is_none()).unwrap_or(false) {
                std::fs::remove_dir(&dir).map_err(|e| Error::io(&dir, e))?;
            }
        }
        Ok(())
    }

    /// Move environment overrides of every request from `old` to `new` (after an environment rename).
    pub fn rename_environment(&mut self, old: &str, new: &str) -> Result<()> {
        if old == new {
            return Ok(());
        }
        validate_name(new)?;
        let mut touched = Vec::new();
        for s in &mut self.services {
            for o in &mut s.operations {
                for r in &mut o.requests {
                    if let Some(body) = r.env_bodies.remove(old) {
                        r.env_bodies.insert(new.to_string(), body);
                        touched.push((s.file.name.clone(), o.name.clone(), r.clone()));
                    }
                }
            }
        }
        for (s, o, r) in touched {
            self.write_request(&s, &o, &r)?;
        }
        // Test cases pinned to the renamed environment follow it.
        self.update_test_cases(|c| {
            if c.environment.as_deref() == Some(old) {
                c.environment = Some(new.to_string());
                true
            } else {
                false
            }
        })?;
        // Keep machine-local secrets attached to the renamed environment.
        if let Some(v) = self.local.environments.remove(old) {
            self.local.environments.insert(new.to_string(), v);
            self.save_local()?;
        }
        Ok(())
    }

    /// Create or overwrite a request.
    pub fn save_request(&mut self, service: &str, op: &str, request: Request) -> Result<()> {
        validate_name(&request.name)?;
        self.write_request(service, op, &request)?;
        let o = self.operation_mut(service, op)?;
        match o.requests.iter_mut().find(|r| r.name == request.name) {
            Some(r) => *r = request,
            None => {
                o.requests.push(request);
                o.requests.sort_by(|a, b| natural_cmp(&a.name, &b.name));
            }
        }
        Ok(())
    }

    /// Suggest a free request name in an operation.
    pub fn free_request_name(&self, service: &str, op: &str, base: &str) -> Result<String> {
        let o = self.operation(service, op)?;
        let names: Vec<&str> = o.requests.iter().map(|r| r.name.as_str()).collect();
        Ok(unique_name(base, &names))
    }

    /// New request with a freshly generated sample body.
    pub fn new_request(&mut self, service: &str, op: &str, name: Option<&str>) -> Result<Request> {
        let body = self.sample_request(service, op, &SampleOptions::default()).unwrap_or_default();
        let name = match name {
            Some(n) => n.to_string(),
            None => {
                let count = self.operation(service, op)?.requests.len();
                self.free_request_name(service, op, &format!("Request {}", count + 1))?
            }
        };
        self.ensure_absent(service, op, &name)?;
        let req = Request {
            name,
            body,
            settings: RequestSettings::default(),
            env_bodies: BTreeMap::new(),
        };
        self.save_request(service, op, req.clone())?;
        Ok(req)
    }

    fn ensure_absent(&self, service: &str, op: &str, name: &str) -> Result<()> {
        let o = self.operation(service, op)?;
        if o.requests.iter().any(|r| r.name.eq_ignore_ascii_case(name)) {
            return Err(Error::Exists(format!("request '{name}'")));
        }
        Ok(())
    }

    /// Copy a request (within its operation). `new_name` defaults to "<name> (copy)".
    pub fn clone_request(&mut self, service: &str, op: &str, name: &str, new_name: Option<&str>) -> Result<Request> {
        let src = self.request(service, op, name)?.clone();
        let new_name = match new_name {
            Some(n) => n.to_string(),
            None => self.free_request_name(service, op, &format!("{name} (copy)"))?,
        };
        validate_name(&new_name)?;
        self.ensure_absent(service, op, &new_name)?;
        let copy = Request { name: new_name, ..src };
        self.save_request(service, op, copy.clone())?;
        Ok(copy)
    }

    pub fn rename_request(&mut self, service: &str, op: &str, name: &str, new_name: &str) -> Result<()> {
        validate_name(new_name)?;
        if name == new_name {
            return Ok(());
        }
        // Allow pure case changes ("request 1" -> "Request 1").
        if !name.eq_ignore_ascii_case(new_name) {
            self.ensure_absent(service, op, new_name)?;
        }
        let old_xml = self.request_path(service, op, name);
        let new_xml = self.request_path(service, op, new_name);
        if !old_xml.exists() {
            return Err(Error::NotFound(format!("request '{name}'")));
        }
        std::fs::rename(&old_xml, &new_xml).map_err(|e| Error::io(&old_xml, e))?;
        rename_path(&old_xml.with_extension("yaml"), &new_xml.with_extension("yaml"))?;
        rename_path(&env_dir(&old_xml), &env_dir(&new_xml))?;
        let o = self.operation_mut(service, op)?;
        if let Some(r) = o.requests.iter_mut().find(|r| r.name == name) {
            r.name = new_name.to_string();
        }
        o.requests.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        // Test cases calling this request keep working.
        self.update_test_cases(|c| {
            if c.service == service && c.operation == op && c.request == name {
                c.request = new_name.to_string();
                true
            } else {
                false
            }
        })?;
        Ok(())
    }

    pub fn delete_request(&mut self, service: &str, op: &str, name: &str) -> Result<()> {
        let xml = self.request_path(service, op, name);
        if xml.exists() {
            std::fs::remove_file(&xml).map_err(|e| Error::io(&xml, e))?;
        }
        let meta = xml.with_extension("yaml");
        if meta.exists() {
            std::fs::remove_file(&meta).map_err(|e| Error::io(&meta, e))?;
        }
        let envs = env_dir(&xml);
        if envs.exists() {
            std::fs::remove_dir_all(&envs).map_err(|e| Error::io(&envs, e))?;
        }
        let o = self.operation_mut(service, op)?;
        let before = o.requests.len();
        o.requests.retain(|r| r.name != name);
        if o.requests.len() == before {
            return Err(Error::NotFound(format!("request '{name}'")));
        }
        Ok(())
    }

    // ---------- UI workspace state ----------

    pub fn read_workspace_state(&self) -> Option<serde_json::Value> {
        let text = std::fs::read_to_string(self.dir.join(WORKSPACE_FILE)).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn write_workspace_state(&self, state: &serde_json::Value) -> Result<()> {
        let text = serde_json::to_string_pretty(state).map_err(|e| Error::Other(e.to_string()))?;
        write_atomic(&self.dir.join(WORKSPACE_FILE), &text)
    }
}

fn load_requests(op_dir: &Path) -> Result<Vec<Request>> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(op_dir) else { return Ok(out) };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("xml") {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let body = read_text(&path)?;
        let meta = path.with_extension("yaml");
        let settings = if meta.exists() {
            read_yaml(&meta)?
        } else {
            RequestSettings::default()
        };
        let mut env_bodies = BTreeMap::new();
        if let Ok(envs) = std::fs::read_dir(env_dir(&path)) {
            for e in envs.flatten() {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) != Some("xml") {
                    continue;
                }
                if let Some(env) = p.file_stem().and_then(|s| s.to_str()) {
                    env_bodies.insert(env.to_string(), read_text(&p)?);
                }
            }
        }
        out.push(Request {
            name: name.to_string(),
            body,
            settings,
            env_bodies,
        });
    }
    out.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    Ok(out)
}

fn root_is_schema(text: &str) -> bool {
    roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )
    .map(|d| d.root_element().tag_name().name() == "schema")
    .unwrap_or(false)
}

/// Last path segment of a URL (plus query, which matters for `?xsd=1` style links).
fn file_name_from_location(location: &str) -> String {
    let (path, query) = match location.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (location, None),
    };
    let last = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let last = if last.is_empty() || last.contains(':') { "service" } else { last };
    let decoded = percent_decode(last);
    match query {
        Some(q) if !q.eq_ignore_ascii_case("wsdl") && !q.is_empty() => format!("{decoded}_{q}"),
        _ => decoded,
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(b) = u8::from_str_radix(hex, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names() {
        assert_eq!(file_name_from_location("http://h/Service.svc?wsdl"), "Service.svc");
        assert_eq!(file_name_from_location("http://h/Service.svc?xsd=xsd0"), "Service.svc_xsd=xsd0");
        assert_eq!(file_name_from_location("file:///c:/a/My%20Types.xsd"), "My Types.xsd");
        assert_eq!(file_name_from_location("http://h/"), "h");
    }
}
