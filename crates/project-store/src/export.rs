//! Single-file export/import (`*.stproj.yaml`) for sharing a whole project.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::model::*;
use crate::project::{Definition, Operation, Project, Request, Service, PROJECT_FILE};
use crate::{Error, Result};

#[derive(Serialize, Deserialize)]
struct ExportFile {
    servicetools_export: u32,
    project: ProjectFile,
    #[serde(default)]
    definitions: Vec<ExportDefinition>,
    #[serde(default)]
    services: Vec<ExportService>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    test_suites: Vec<crate::testing::TestSuite>,
}

#[derive(Serialize, Deserialize)]
struct ExportDefinition {
    id: String,
    manifest: DefinitionManifest,
    /// File name -> content.
    documents: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize)]
struct ExportService {
    #[serde(flatten)]
    file: ServiceFile,
    #[serde(default)]
    requests: Vec<ExportRequest>,
}

#[derive(Serialize, Deserialize)]
struct ExportRequest {
    operation: String,
    name: String,
    body: String,
    #[serde(default, skip_serializing_if = "RequestSettings::is_empty")]
    settings: RequestSettings,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    env_bodies: BTreeMap<String, String>,
}

impl Project {
    /// Serialize the whole project (secrets in `project.local.yaml` are not included).
    pub fn export_single_file(&self) -> Result<String> {
        let export = ExportFile {
            servicetools_export: FORMAT_VERSION,
            project: self.file.clone(),
            definitions: self
                .definitions
                .values()
                .map(|d| ExportDefinition {
                    id: d.id.clone(),
                    manifest: d.manifest.clone(),
                    documents: d
                        .manifest
                        .files
                        .iter()
                        .filter_map(|(loc, file)| d.documents.get(loc).map(|t| (file.clone(), t.clone())))
                        .collect(),
                })
                .collect(),
            services: self
                .services
                .iter()
                .map(|s| ExportService {
                    file: s.file.clone(),
                    requests: s
                        .operations
                        .iter()
                        .flat_map(|o| {
                            o.requests.iter().map(|r| ExportRequest {
                                operation: o.name.clone(),
                                name: r.name.clone(),
                                body: r.body.clone(),
                                env_bodies: r.env_bodies.clone(),
                                settings: r.settings.clone(),
                            })
                        })
                        .collect(),
                })
                .collect(),
            test_suites: self.test_suites.clone(),
        };
        serde_yaml_ng::to_string(&export).map_err(|e| Error::Other(e.to_string()))
    }

    /// Unpack an exported project into `dir` (which must not already contain a project).
    pub fn import_single_file(text: &str, dir: &Path) -> Result<Project> {
        if dir.join(PROJECT_FILE).exists() {
            return Err(Error::Exists(dir.join(PROJECT_FILE).display().to_string()));
        }
        let export: ExportFile = serde_yaml_ng::from_str(text).map_err(|e| Error::Yaml {
            path: "export".into(),
            message: e.to_string(),
        })?;
        let mut definitions = BTreeMap::new();
        for d in export.definitions {
            crate::fsutil::validate_name(&d.id)?;
            let mut documents = BTreeMap::new();
            for (loc, file) in &d.manifest.files {
                crate::fsutil::validate_name(file)?;
                let text = d
                    .documents
                    .get(file)
                    .ok_or_else(|| Error::Other(format!("export is missing WSDL file '{file}'")))?;
                documents.insert(loc.clone(), text.clone());
            }
            definitions.insert(
                d.id.clone(),
                Definition {
                    id: d.id,
                    manifest: d.manifest,
                    documents,
                },
            );
        }
        let mut services = Vec::new();
        for s in export.services {
            crate::fsutil::validate_name(&s.file.name)?;
            let mut operations: Vec<Operation> = s
                .file
                .operations
                .iter()
                .map(|o| Operation {
                    name: o.name.clone(),
                    soap_action: o.soap_action.clone(),
                    requests: Vec::new(),
                })
                .collect();
            for r in s.requests {
                crate::fsutil::validate_name(&r.name)?;
                let op = operations
                    .iter_mut()
                    .find(|o| o.name == r.operation)
                    .ok_or_else(|| Error::Other(format!("request '{}' refers to unknown operation '{}'", r.name, r.operation)))?;
                for env in r.env_bodies.keys() {
                    crate::fsutil::validate_name(env)?;
                }
                op.requests.push(Request {
                    name: r.name,
                    body: r.body,
                    settings: r.settings,
                    env_bodies: r.env_bodies,
                });
            }
            services.push(Service { file: s.file, operations });
        }
        let mut project = Project {
            dir: dir.to_path_buf(),
            file: export.project,
            local: LocalFile::default(),
            definitions,
            services,
            warnings: Vec::new(),
            test_suites: Vec::new(),
            session: BTreeMap::new(),
        };
        project.save_all()?;
        for suite in export.test_suites {
            project.save_suite(suite)?;
        }
        crate::fsutil::write_atomic(
            &dir.join(".gitignore"),
            &format!("{}\n.servicetools/\n", crate::project::LOCAL_FILE),
        )?;
        Ok(project)
    }
}
