//! Core SOAP/WSDL functionality: loading WSDL bundles (with imports/includes),
//! building a schema model, generating sample requests, envelopes,
//! variable substitution, WS-Security headers and XML pretty printing.

pub mod envelope;
pub mod error;
pub mod loader;
pub mod pretty;
pub mod qname;
pub mod sample;
pub mod vars;
pub mod wsdl;
pub mod wssec;
pub mod xsd;

pub use envelope::SoapVersion;
pub use error::{Error, Result};
pub use loader::{load_bundle, Fetcher, FileFetcher, MapFetcher, WsdlBundle};
pub use qname::QName;
pub use sample::SampleOptions;
pub use wsdl::{Interface, OperationInfo, Wsdl};

pub(crate) fn parse_xml<'a>(location: &str, text: &'a str) -> Result<roxmltree::Document<'a>> {
    let opts = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    roxmltree::Document::parse_with_options(text, opts).map_err(|e| Error::Xml {
        location: location.to_string(),
        message: e.to_string(),
    })
}

/// Escape text for use inside XML element content or attribute values.
pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}
