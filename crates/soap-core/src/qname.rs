use std::fmt;

/// A namespace-qualified name. An empty `ns` means "no namespace".
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct QName {
    pub ns: String,
    pub local: String,
}

impl QName {
    pub fn new(ns: impl Into<String>, local: impl Into<String>) -> Self {
        QName {
            ns: ns.into(),
            local: local.into(),
        }
    }

    /// Resolve a `prefix:local` attribute value against the in-scope namespaces of `node`.
    /// `fallback_ns` is used for unprefixed names without a default namespace
    /// (needed for chameleon includes).
    pub fn resolve(node: roxmltree::Node, value: &str, fallback_ns: Option<&str>) -> QName {
        let value = value.trim();
        match value.split_once(':') {
            Some((prefix, local)) => {
                let ns = node.lookup_namespace_uri(Some(prefix)).unwrap_or("");
                QName::new(ns, local)
            }
            None => {
                let ns = node.lookup_namespace_uri(None).or(fallback_ns).unwrap_or("");
                QName::new(ns, value)
            }
        }
    }
}

impl fmt::Display for QName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.ns.is_empty() {
            write!(f, "{}", self.local)
        } else {
            write!(f, "{{{}}}{}", self.ns, self.local)
        }
    }
}
