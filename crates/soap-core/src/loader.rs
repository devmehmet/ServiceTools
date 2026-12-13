//! Loading a WSDL and every document it references (wsdl:import, xsd:import,
//! xsd:include, xsd:redefine) into an in-memory bundle.

use std::collections::{BTreeMap, HashMap, VecDeque};

use url::Url;

use crate::error::{Error, Result};
use crate::wsdl::WSDL_NS;
use crate::xsd::XSD_NS;

/// Source of documents. Locations are absolute URLs (`file://`, `http(s)://`).
pub trait Fetcher {
    fn fetch(&self, location: &str) -> Result<String>;
}

/// Reads `file://` URLs from disk.
pub struct FileFetcher;

impl Fetcher for FileFetcher {
    fn fetch(&self, location: &str) -> Result<String> {
        let url = Url::parse(location).map_err(|_| Error::Location(location.to_string()))?;
        if url.scheme() != "file" {
            return Err(Error::Fetch {
                location: location.to_string(),
                message: format!("unsupported scheme '{}'", url.scheme()),
            });
        }
        let path = url.to_file_path().map_err(|_| Error::Location(location.to_string()))?;
        let bytes = std::fs::read(&path).map_err(|e| Error::Fetch {
            location: location.to_string(),
            message: e.to_string(),
        })?;
        Ok(decode_text(&bytes))
    }
}

/// Serves documents from memory (e.g. a project's WSDL snapshot).
#[derive(Default)]
pub struct MapFetcher(pub HashMap<String, String>);

impl Fetcher for MapFetcher {
    fn fetch(&self, location: &str) -> Result<String> {
        self.0.get(location).cloned().ok_or_else(|| Error::Fetch {
            location: location.to_string(),
            message: "document not present in snapshot".into(),
        })
    }
}

/// Decode bytes as UTF-8 (stripping BOM), falling back to a lossy conversion.
pub fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// The root WSDL plus every referenced document, keyed by absolute location.
#[derive(Clone, Debug, Default)]
pub struct WsdlBundle {
    pub root: String,
    pub documents: BTreeMap<String, String>,
}

impl WsdlBundle {
    pub fn get(&self, location: &str) -> Option<&str> {
        self.documents.get(location).map(|s| s.as_str())
    }
}

/// Turn user input (URL or file path) into an absolute URL string.
pub fn normalize_location(input: &str) -> Result<String> {
    let input = input.trim();
    if let Ok(url) = Url::parse(input) {
        // A single-letter scheme is a Windows drive letter ("C:\...").
        if url.scheme().len() > 1 {
            return Ok(url.to_string());
        }
    }
    let path = std::path::absolute(input).map_err(|_| Error::Location(input.to_string()))?;
    Url::from_file_path(&path)
        .map(|u| u.to_string())
        .map_err(|_| Error::Location(input.to_string()))
}

/// Resolve `relative` against the document at `base`.
pub fn resolve_location(base: &str, relative: &str) -> Result<String> {
    let base_url = Url::parse(base).map_err(|_| Error::Location(base.to_string()))?;
    base_url
        .join(relative.trim())
        .map(|u| u.to_string())
        .map_err(|_| Error::Location(relative.to_string()))
}

/// Locations referenced from a document (imports/includes), already resolved.
pub(crate) fn referenced_locations(location: &str, doc: &roxmltree::Document) -> Vec<String> {
    let mut out = Vec::new();
    for node in doc.descendants().filter(|n| n.is_element()) {
        let tag = node.tag_name();
        let attr = match (tag.namespace(), tag.name()) {
            (Some(WSDL_NS), "import") => node.attribute("location"),
            (Some(XSD_NS), "import" | "include" | "redefine") => node.attribute("schemaLocation"),
            _ => None,
        };
        if let Some(rel) = attr.filter(|s| !s.trim().is_empty()) {
            if let Ok(abs) = resolve_location(location, rel) {
                out.push(abs);
            }
        }
    }
    out
}

/// Load a WSDL and all documents it references.
pub fn load_bundle(location: &str, fetcher: &dyn Fetcher) -> Result<WsdlBundle> {
    let root = normalize_location(location)?;
    let mut bundle = WsdlBundle {
        root: root.clone(),
        documents: BTreeMap::new(),
    };
    let mut queue = VecDeque::from([root]);
    while let Some(loc) = queue.pop_front() {
        if bundle.documents.contains_key(&loc) {
            continue;
        }
        let text = fetcher.fetch(&loc)?;
        {
            let doc = crate::parse_xml(&loc, &text)?;
            for r in referenced_locations(&loc, &doc) {
                if !bundle.documents.contains_key(&r) {
                    queue.push_back(r);
                }
            }
        }
        bundle.documents.insert(loc, text);
    }
    Ok(bundle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_locations() {
        assert_eq!(
            resolve_location("http://h/svc/a.wsdl", "xsd/b.xsd").unwrap(),
            "http://h/svc/xsd/b.xsd"
        );
        assert_eq!(resolve_location("file:///c:/w/a.wsdl", "../b.xsd").unwrap(), "file:///c:/b.xsd");
    }

    #[test]
    fn keeps_urls_and_converts_paths() {
        assert_eq!(normalize_location("http://x/y?wsdl").unwrap(), "http://x/y?wsdl");
        assert!(normalize_location("some/file.wsdl").unwrap().starts_with("file:///"));
    }
}
