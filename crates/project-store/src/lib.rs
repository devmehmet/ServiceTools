//! Project persistence: the folder format, single-file export/import, request
//! preparation (environments, variables, auth) and SoapUI project import.

pub mod export;
pub mod extract;
pub mod fsutil;
pub mod model;
pub mod prepare;
pub mod project;
pub mod refresh;
pub mod snippet;
pub mod soapui;
pub mod soapui_export;
pub mod suites;
pub mod testing;

pub use model::*;
pub use prepare::{PreparedRequest, ResolvedVariable, VariableSource};
pub use project::{Definition, Operation, Project, Request, Service};
pub use refresh::{OperationChange, OperationStatus, RefreshAnalysis, RefreshResult, Request1Action, RequestImpact};
pub use soapui::{import_soapui, ImportReport};
pub use soapui_export::{SoapUiExportOptions, SoapUiExportReport};

use std::path::Path;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {message}")]
    Io { path: String, message: String },
    #[error("invalid YAML in {path}: {message}")]
    Yaml { path: String, message: String },
    #[error("invalid name '{0}' (not allowed: empty, leading/trailing spaces, < > : \" / \\ | ? *)")]
    InvalidName(String),
    #[error("{0} not found")]
    NotFound(String),
    #[error("{0} already exists")]
    Exists(String),
    #[error(transparent)]
    Soap(#[from] soap_core::Error),
    #[error("{0}")]
    Other(String),
}

impl Error {
    pub(crate) fn io(path: &Path, e: std::io::Error) -> Error {
        Error::Io {
            path: path.display().to_string(),
            message: e.to_string(),
        }
    }
}
