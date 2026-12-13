use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("cannot read '{location}': {message}")]
    Fetch { location: String, message: String },
    #[error("XML parse error in '{location}': {message}")]
    Xml { location: String, message: String },
    #[error("invalid location '{0}'")]
    Location(String),
    #[error("'{0}' is not a WSDL 1.1 document")]
    NotWsdl(String),
    #[error("interface (binding) '{0}' not found")]
    BindingNotFound(String),
    #[error("operation '{0}' not found")]
    OperationNotFound(String),
    #[error("{0}")]
    Other(String),
}
