//! Extractors: take a value from a response and store it in a (session) variable.
//!
//! Sources:
//! - `element`: the simple, namespace-agnostic path also used by test conditions
//!   (`AddResponse/AddResult`, `//Token`, `Items/Item[2]/Id`, `Header/…`)
//! - `xpath`: XPath 1.0, evaluated namespace-agnostically: prefixes in the response
//!   and in the expression are ignored, so `//AddResult` and `//tem:AddResult` both work
//! - `regex`: on the raw body; capture group 1 if present, else the whole match
//! - `header`, `status`

use serde::{Deserialize, Serialize};

use crate::testing::find_element;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "kebab-case")]
pub enum ExtractSource {
    Element { path: String },
    Xpath { expr: String },
    Regex { pattern: String },
    Header { name: String },
    Status,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Extractor {
    pub variable: String,
    #[serde(flatten)]
    pub source: ExtractSource,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ExtractResult {
    pub variable: String,
    /// `None` when nothing was found (the variable is left unchanged).
    pub value: Option<String>,
    pub error: Option<String>,
}

pub struct Response<'a> {
    pub status: u16,
    pub headers: &'a [(String, String)],
    pub body: &'a str,
}

pub fn extract(e: &Extractor, r: &Response) -> ExtractResult {
    let (value, error) = match &e.source {
        ExtractSource::Element { path } => match find_element(r.body, path) {
            Ok(v) => (v, None),
            Err(err) => (None, Some(err)),
        },
        ExtractSource::Xpath { expr } => match xpath_value(r.body, expr) {
            Ok(v) => (v, None),
            Err(err) => (None, Some(err)),
        },
        ExtractSource::Regex { pattern } => match regex::Regex::new(pattern) {
            Ok(re) => (
                re.captures(r.body)
                    .map(|c| c.get(1).or_else(|| c.get(0)).map(|m| m.as_str().to_string()).unwrap_or_default()),
                None,
            ),
            Err(err) => (None, Some(format!("invalid regular expression: {err}"))),
        },
        ExtractSource::Header { name } => (
            r.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name.trim()))
                .map(|(_, v)| v.clone()),
            None,
        ),
        ExtractSource::Status => (Some(r.status.to_string()), None),
    };
    ExtractResult {
        variable: e.variable.clone(),
        value,
        error,
    }
}

/// Run all enabled extractors with a non-empty variable name.
pub fn extract_all(list: &[Extractor], r: &Response) -> Vec<ExtractResult> {
    list.iter()
        .filter(|e| !e.disabled && !e.variable.trim().is_empty())
        .map(|e| extract(e, r))
        .collect()
}

/// Remove `prefix:` from qualified names outside string literals (keeps `axis::`).
pub(crate) fn strip_expr_prefixes(expr: &str) -> String {
    let chars: Vec<char> = expr.chars().collect();
    let mut out = String::with_capacity(expr.len());
    let mut quote: Option<char> = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            out.push(c);
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '\'' || c == '"' {
            quote = Some(c);
            out.push(c);
            i += 1;
            continue;
        }
        // Start of a name: read it, then drop it if it is followed by a single ':' and a name char.
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || matches!(chars[i], '_' | '-' | '.')) {
                i += 1;
            }
            let name: String = chars[start..i].iter().collect();
            let single_colon = i < chars.len() && chars[i] == ':' && chars.get(i + 1).is_some_and(|n| *n != ':');
            let next_is_name = chars.get(i + 1).is_some_and(|n| n.is_alphabetic() || *n == '_' || *n == '*');
            if single_colon && next_is_name {
                i += 1; // drop "prefix:"
            } else {
                out.push_str(&name);
            }
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Copy `xml` into an sxd document using local names only (no namespaces).
fn build_plain_doc(xml: &str) -> Result<sxd_document::Package, String> {
    let src = roxmltree::Document::parse(xml).map_err(|_| "response is not XML".to_string())?;
    let package = sxd_document::Package::new();
    {
        let doc = package.as_document();
        fn copy<'d>(doc: &sxd_document::dom::Document<'d>, node: roxmltree::Node, parent: sxd_document::dom::Element<'d>) {
            for c in node.children() {
                if c.is_element() {
                    let el = doc.create_element(c.tag_name().name());
                    for a in c.attributes() {
                        el.set_attribute_value(a.name(), a.value());
                    }
                    parent.append_child(el);
                    copy(doc, c, el);
                } else if c.is_text() {
                    parent.append_child(doc.create_text(c.text().unwrap_or("")));
                }
            }
        }
        let root = src.root_element();
        let el = doc.create_element(root.tag_name().name());
        for a in root.attributes() {
            el.set_attribute_value(a.name(), a.value());
        }
        doc.root().append_child(el);
        copy(&doc, root, el);
    }
    Ok(package)
}

fn format_number(n: f64) -> String {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        n.to_string()
    }
}

/// Evaluate XPath 1.0 against `xml`, ignoring namespaces. Node sets yield the first node's text.
pub fn xpath_value(xml: &str, expr: &str) -> Result<Option<String>, String> {
    use sxd_xpath::{Context, Factory, Value};
    let package = build_plain_doc(xml)?;
    let doc = package.as_document();
    let expr = strip_expr_prefixes(expr.trim());
    let xpath = Factory::new()
        .build(&expr)
        .map_err(|e| format!("invalid XPath: {e}"))?
        .ok_or_else(|| "empty XPath".to_string())?;
    let value = xpath
        .evaluate(&Context::new(), doc.root())
        .map_err(|e| format!("XPath error: {e}"))?;
    Ok(match value {
        Value::Nodeset(ns) => ns.document_order_first().map(|n| n.string_value().trim().to_string()),
        Value::String(s) => Some(s),
        Value::Number(n) => Some(format_number(n)),
        Value::Boolean(b) => Some(b.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESP: &str = r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body><tem:LoginResponse xmlns:tem="http://tempuri.org/"><tem:Token>abc-123</tem:Token><Items xmlns="urn:x"><Item id="1"><Price>5</Price><Id>A</Id></Item><Item id="2"><Price>15</Price><Id>B</Id></Item></Items></tem:LoginResponse></soap:Body></soap:Envelope>"#;

    fn r() -> Response<'static> {
        static H: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
        let h = H.get_or_init(|| vec![("Set-Cookie".into(), "sid=42".into())]);
        Response {
            status: 200,
            headers: h,
            body: RESP,
        }
    }

    fn ex(source: ExtractSource) -> Extractor {
        Extractor {
            variable: "v".into(),
            source,
            disabled: false,
        }
    }

    #[test]
    fn simple_paths() {
        let v = |p: &str| extract(&ex(ExtractSource::Element { path: p.into() }), &r()).value;
        assert_eq!(v("LoginResponse/Token").as_deref(), Some("abc-123"));
        assert_eq!(v("//Token").as_deref(), Some("abc-123"));
        assert_eq!(v("LoginResponse/Items/Item[2]/Id").as_deref(), Some("B"));
        assert_eq!(v("LoginResponse/Nope"), None);
    }

    #[test]
    fn xpath_ignores_namespaces() {
        let v = |e: &str| xpath_value(RESP, e).unwrap();
        assert_eq!(v("//Token").as_deref(), Some("abc-123"));
        assert_eq!(v("//tem:Token").as_deref(), Some("abc-123"));
        assert_eq!(
            v("/soap:Envelope/soap:Body/tem:LoginResponse/tem:Token").as_deref(),
            Some("abc-123")
        );
        assert_eq!(v("//Item[Price > 10]/Id").as_deref(), Some("B"));
        assert_eq!(v("//Item[@id='1']/Price").as_deref(), Some("5"));
        assert_eq!(v("count(//Item)").as_deref(), Some("2"));
        assert_eq!(v("sum(//Price)").as_deref(), Some("20"));
        assert_eq!(v("string-length(//Token)").as_deref(), Some("7"));
        assert_eq!(v("//Item[child::Id='A']/@id").as_deref(), Some("1"));
        assert_eq!(
            v("concat('x:', //Id)").as_deref(),
            Some("x:A"),
            "prefix stripping skips string literals"
        );
        assert_eq!(v("//Missing"), None);
        assert!(xpath_value(RESP, "//[").unwrap_err().contains("invalid XPath"));
        assert!(xpath_value("nope", "//a").is_err());
    }

    #[test]
    fn regex_header_status() {
        let v = |s: ExtractSource| extract(&ex(s), &r());
        assert_eq!(
            v(ExtractSource::Regex {
                pattern: r"<tem:Token>([^<]+)<".into()
            })
            .value
            .as_deref(),
            Some("abc-123")
        );
        assert_eq!(
            v(ExtractSource::Regex {
                pattern: r"abc-\d+".into()
            })
            .value
            .as_deref(),
            Some("abc-123")
        );
        assert!(v(ExtractSource::Regex { pattern: "(".into() }).error.is_some());
        assert_eq!(
            v(ExtractSource::Header { name: "set-cookie".into() }).value.as_deref(),
            Some("sid=42")
        );
        assert_eq!(v(ExtractSource::Status).value.as_deref(), Some("200"));
    }

    #[test]
    fn yaml_shape() {
        let list = vec![
            Extractor {
                variable: "token".into(),
                source: ExtractSource::Element {
                    path: "LoginResponse/Token".into(),
                },
                disabled: false,
            },
            Extractor {
                variable: "code".into(),
                source: ExtractSource::Status,
                disabled: true,
            },
        ];
        let yaml = serde_yaml_ng::to_string(&list).unwrap();
        assert!(
            yaml.contains("variable: token\n  from: element\n  path: LoginResponse/Token"),
            "{yaml}"
        );
        let back: Vec<Extractor> = serde_yaml_ng::from_str(&yaml).unwrap();
        assert_eq!(back, list);
    }
}

/// A value taken from a response: the "current value" that overrides the defined one.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SessionValue {
    pub value: String,
    /// Where it came from, e.g. "CalculatorSoap › Login › Request 1".
    pub origin: String,
    /// UTC timestamp.
    pub at: String,
}

/// Where "make permanent" writes a session value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PersistTarget {
    /// `project.local.yaml` (this machine only, not in Git) — right for tokens/secrets.
    Local,
    /// `project.yaml` (shared with the project).
    Shared,
}

impl crate::project::Project {
    /// Store extracted values as session variables of `environment`. Returns what was set.
    pub fn apply_extracted(&mut self, environment: Option<&str>, results: &[ExtractResult], origin: &str) -> usize {
        let at = soap_core::wssec::format_utc(std::time::SystemTime::now());
        let vars = self.session.entry(environment.unwrap_or("").to_string()).or_default();
        let mut n = 0;
        for r in results {
            if let Some(v) = &r.value {
                vars.insert(
                    r.variable.trim().to_string(),
                    SessionValue {
                        value: v.clone(),
                        origin: origin.to_string(),
                        at: at.clone(),
                    },
                );
                n += 1;
            }
        }
        n
    }

    /// Forget session variables of one environment, or of all when `environment` is `None`.
    pub fn clear_session(&mut self, environment: Option<Option<&str>>) {
        match environment {
            None => self.session.clear(),
            Some(env) => {
                self.session.remove(env.unwrap_or(""));
            }
        }
    }

    /// "Reset": drop one current value so the defined value applies again.
    pub fn clear_session_value(&mut self, environment: Option<&str>, name: &str) {
        let key = environment.unwrap_or("");
        if let Some(vars) = self.session.get_mut(key) {
            vars.remove(name);
            if vars.is_empty() {
                self.session.remove(key);
            }
        }
    }

    /// "Make permanent": write the current value as the defined value and drop it from the session.
    /// Without an environment it becomes a project variable.
    pub fn persist_session_value(&mut self, environment: Option<&str>, name: &str, target: PersistTarget) -> crate::Result<()> {
        let value = self
            .session
            .get(environment.unwrap_or(""))
            .and_then(|v| v.get(name))
            .map(|v| v.value.clone())
            .ok_or_else(|| crate::Error::NotFound(format!("current value of '{name}'")))?;
        match (environment, target) {
            (Some(env), PersistTarget::Local) => {
                self.local
                    .environments
                    .entry(env.to_string())
                    .or_default()
                    .insert(name.to_string(), value);
                self.save_local()?;
            }
            (None, PersistTarget::Local) => {
                self.local.variables.insert(name.to_string(), value);
                self.save_local()?;
            }
            (Some(env), PersistTarget::Shared) => {
                let e = self
                    .file
                    .environments
                    .iter_mut()
                    .find(|e| e.name == env)
                    .ok_or_else(|| crate::Error::NotFound(format!("environment '{env}'")))?;
                e.variables.insert(name.to_string(), value);
                self.save_project_file()?;
            }
            (None, PersistTarget::Shared) => {
                self.file.variables.insert(name.to_string(), value);
                self.save_project_file()?;
            }
        }
        self.clear_session_value(environment, name);
        Ok(())
    }
}
