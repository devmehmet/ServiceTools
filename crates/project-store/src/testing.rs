//! Test suites: test cases that call a stored request and check the response
//! against a tree of conditions combined with AND (`all`) / OR (`any`).
//!
//! Stored as `tests/<suite>.yaml`, e.g.
//! ```yaml
//! cases:
//! - name: Add returns 36
//!   service: CalculatorSoap
//!   operation: Add
//!   request: Request 1
//!   assert:
//!     type: all
//!     items:
//!     - type: status
//!       op: eq
//!       value: '200'
//!     - type: element
//!       path: AddResponse/AddResult
//!       op: eq
//!       value: '36'
//! ```

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Op {
    Eq,
    Ne,
    Contains,
    NotContains,
    Matches,
    Exists,
    NotExists,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Assertion {
    /// Passes when every item passes (AND).
    All { items: Vec<Assertion> },
    /// Passes when at least one item passes (OR).
    Any { items: Vec<Assertion> },
    /// HTTP status code.
    Status { op: Op, value: String },
    /// Text of an element below soap:Body, e.g. `AddResponse/AddResult`.
    Element {
        path: String,
        op: Op,
        #[serde(default)]
        value: String,
    },
    /// `expected: false` = there must be no SOAP Fault.
    Fault { expected: bool },
    /// Response time in milliseconds.
    Time { op: Op, ms: u64 },
    /// The raw response body.
    Body { op: Op, value: String },
    Header {
        name: String,
        op: Op,
        #[serde(default)]
        value: String,
    },
}

impl Default for Assertion {
    fn default() -> Self {
        Assertion::All { items: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TestCase {
    pub name: String,
    pub service: String,
    pub operation: String,
    pub request: String,
    /// Run in this environment instead of the one chosen for the suite run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
    #[serde(default)]
    pub assert: Assertion,
    /// Values to take from this case's response (available to later cases).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extract: Vec<crate::extract::Extractor>,
    /// Suite-specific copy of the request body. When set, the case sends this body instead
    /// of the request's (endpoint, headers and auth still come from the request).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// The request body at the time it was copied, to notice later changes to the request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied_from: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct TestSuite {
    /// Taken from the file name when loading.
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default)]
    pub cases: Vec<TestCase>,
}

/// What a request produced, as needed for evaluation.
pub struct Exchange<'a> {
    pub status: u16,
    pub headers: &'a [(String, String)],
    pub body: &'a str,
    pub elapsed_ms: u64,
    /// Connection refused, timeout… (no response at all).
    pub transport_error: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Default)]
pub struct AssertionResult {
    pub passed: bool,
    /// The value found in the response (shown next to the condition).
    pub actual: Option<String>,
    /// Why it failed (or a note), if any.
    pub message: Option<String>,
    /// Results of group items, in order.
    pub children: Vec<AssertionResult>,
}

fn leaf(passed: bool, actual: Option<String>, message: Option<String>) -> AssertionResult {
    AssertionResult {
        passed,
        actual,
        message,
        children: Vec::new(),
    }
}

fn num(s: &str) -> Option<f64> {
    s.trim().replace(',', ".").parse().ok()
}

/// Compare `actual` (None = not present) against `expected` with `op`.
fn compare(op: Op, actual: Option<&str>, expected: &str) -> (bool, Option<String>) {
    let expected = expected.trim();
    match op {
        Op::Exists => (actual.is_some(), None),
        Op::NotExists => (actual.is_none(), None),
        _ => {
            let Some(a) = actual.map(str::trim) else {
                return (false, Some("not found".into()));
            };
            match op {
                Op::Eq | Op::Ne => {
                    // "36" equals "36.0"; otherwise compare text exactly.
                    let equal = match (num(a), num(expected)) {
                        (Some(x), Some(y)) => x == y,
                        _ => a == expected,
                    };
                    (if op == Op::Eq { equal } else { !equal }, None)
                }
                Op::Contains => (a.contains(expected), None),
                Op::NotContains => (!a.contains(expected), None),
                Op::Matches => match regex::Regex::new(expected) {
                    Ok(re) => (re.is_match(a), None),
                    Err(e) => (false, Some(format!("invalid regular expression: {e}"))),
                },
                Op::Lt | Op::Le | Op::Gt | Op::Ge => match (num(a), num(expected)) {
                    (Some(x), Some(y)) => (
                        match op {
                            Op::Lt => x < y,
                            Op::Le => x <= y,
                            Op::Gt => x > y,
                            _ => x >= y,
                        },
                        None,
                    ),
                    _ => (false, Some("not a number".into())),
                },
                Op::Exists | Op::NotExists => unreachable!(),
            }
        }
    }
}

/// Parse a path like `AddResponse/AddResult`, `soap:Body/AddResponse/AddResult`,
/// `Header/Auth/token`, `Items/Item[2]/Id` or `//AddResult` (anywhere).
struct Path {
    in_header: bool,
    anywhere: bool,
    steps: Vec<(String, usize)>,
}

fn parse_path(path: &str) -> Path {
    let raw = path.trim();
    let anywhere = raw.starts_with("//");
    let mut steps: Vec<(String, usize)> = raw
        .split(['/', '>'])
        .map(|s| s.trim_matches(|c: char| c == '-' || c.is_whitespace()))
        .filter(|s| !s.is_empty())
        .map(|s| {
            let local = s.rsplit(':').next().unwrap_or(s);
            match local.split_once('[') {
                Some((name, idx)) => (
                    name.trim().to_string(),
                    idx.trim_end_matches(']').trim().parse().unwrap_or(1).max(1),
                ),
                None => (local.to_string(), 1),
            }
        })
        .collect();
    if steps.first().is_some_and(|(n, _)| n == "Envelope") {
        steps.remove(0);
    }
    let mut in_header = false;
    if let Some((first, _)) = steps.first() {
        if first == "Body" {
            steps.remove(0);
        } else if first == "Header" {
            in_header = true;
            steps.remove(0);
        }
    }
    Path {
        in_header,
        anywhere,
        steps,
    }
}

fn follow<'a, 'i>(start: roxmltree::Node<'a, 'i>, steps: &[(String, usize)]) -> Option<roxmltree::Node<'a, 'i>> {
    let mut node = start;
    for (name, index) in steps {
        node = node
            .children()
            .filter(|c| c.is_element() && (name == "*" || c.tag_name().name() == name))
            .nth(index - 1)?;
    }
    Some(node)
}

fn text_of(node: roxmltree::Node) -> String {
    node.descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect::<String>()
        .trim()
        .to_string()
}

/// Text of the element at `path` in a SOAP envelope; `Err` if the body is not XML.
pub fn find_element(body: &str, path: &str) -> Result<Option<String>, String> {
    let doc = roxmltree::Document::parse(body).map_err(|_| "response is not XML".to_string())?;
    let root = doc.root_element();
    let p = parse_path(path);
    if p.steps.is_empty() {
        return Ok(None);
    }
    if p.anywhere {
        let (first, rest) = p.steps.split_first().unwrap();
        let found = root
            .descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == first.0)
            .find_map(|n| follow(n, rest));
        return Ok(found.map(text_of));
    }
    let section_name = if p.in_header { "Header" } else { "Body" };
    let section = if root.tag_name().name() == "Envelope" {
        root.children().find(|c| c.is_element() && c.tag_name().name() == section_name)
    } else {
        // Plain XML (not SOAP): paths start at the document element's parent.
        Some(doc.root())
    };
    Ok(section.and_then(|s| follow(s, &p.steps)).map(text_of))
}

/// Element paths below soap:Body (`AddResponse/AddResult`…) for suggestions.
pub fn body_paths(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(doc) = roxmltree::Document::parse(xml) else { return out };
    let root = doc.root_element();
    let Some(body) = root.children().find(|c| c.is_element() && c.tag_name().name() == "Body") else {
        return out;
    };
    fn walk(node: roxmltree::Node, prefix: &str, out: &mut Vec<String>) {
        for c in node.children().filter(|c| c.is_element()) {
            let path = if prefix.is_empty() {
                c.tag_name().name().to_string()
            } else {
                format!("{prefix}/{}", c.tag_name().name())
            };
            if !out.contains(&path) {
                out.push(path.clone());
            }
            walk(c, &path, out);
        }
    }
    walk(body, "", &mut out);
    out
}

pub fn is_fault(body: &str) -> bool {
    roxmltree::Document::parse(body).is_ok_and(|d| {
        d.descendants()
            .any(|n| n.is_element() && n.tag_name().name() == "Fault" && n.parent_element().is_some_and(|p| p.tag_name().name() == "Body"))
    })
}

pub fn evaluate(a: &Assertion, ex: &Exchange) -> AssertionResult {
    if let Assertion::All { items } | Assertion::Any { items } = a {
        let children: Vec<AssertionResult> = items.iter().map(|i| evaluate(i, ex)).collect();
        let passed = match a {
            Assertion::All { .. } => children.iter().all(|c| c.passed),
            _ => children.is_empty() || children.iter().any(|c| c.passed),
        };
        return AssertionResult {
            passed,
            actual: None,
            message: None,
            children,
        };
    }
    if let Some(e) = ex.transport_error {
        return leaf(false, None, Some(format!("no response: {e}")));
    }
    match a {
        Assertion::Status { op, value } => {
            let actual = ex.status.to_string();
            let (ok, msg) = compare(*op, Some(&actual), value);
            leaf(ok, Some(actual), msg)
        }
        Assertion::Element { path, op, value } => match find_element(ex.body, path) {
            Ok(found) => {
                let (ok, msg) = compare(*op, found.as_deref(), value);
                leaf(ok, found, msg)
            }
            Err(e) => leaf(false, None, Some(e)),
        },
        Assertion::Fault { expected } => {
            let fault = is_fault(ex.body);
            leaf(fault == *expected, Some(if fault { "SOAP Fault" } else { "no fault" }.into()), None)
        }
        Assertion::Time { op, ms } => {
            let actual = ex.elapsed_ms.to_string();
            let (ok, msg) = compare(*op, Some(&actual), &ms.to_string());
            leaf(ok, Some(format!("{actual} ms")), msg)
        }
        Assertion::Body { op, value } => {
            let (ok, msg) = compare(*op, Some(ex.body), value);
            leaf(ok, None, msg)
        }
        Assertion::Header { name, op, value } => {
            let found = ex
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name.trim()))
                .map(|(_, v)| v.as_str());
            let (ok, msg) = compare(*op, found, value);
            leaf(ok, found.map(String::from), msg)
        }
        Assertion::All { .. } | Assertion::Any { .. } => unreachable!(),
    }
}

/// `a` with `${name}` placeholders in values, element paths and header names replaced by
/// `vars`. Unknown variables stay as written, so the condition fails visibly.
pub fn resolve_variables(a: &Assertion, vars: &std::collections::BTreeMap<String, String>) -> Assertion {
    let s = |t: &str| soap_core::vars::substitute(t, |n| vars.get(n).cloned()).0;
    match a {
        Assertion::All { items } => Assertion::All {
            items: items.iter().map(|i| resolve_variables(i, vars)).collect(),
        },
        Assertion::Any { items } => Assertion::Any {
            items: items.iter().map(|i| resolve_variables(i, vars)).collect(),
        },
        Assertion::Status { op, value } => Assertion::Status { op: *op, value: s(value) },
        Assertion::Element { path, op, value } => Assertion::Element {
            path: s(path),
            op: *op,
            value: s(value),
        },
        Assertion::Body { op, value } => Assertion::Body { op: *op, value: s(value) },
        Assertion::Header { name, op, value } => Assertion::Header {
            name: s(name),
            op: *op,
            value: s(value),
        },
        Assertion::Fault { .. } | Assertion::Time { .. } => a.clone(),
    }
}

/// Evaluate a test case's assertion. With no conditions at all, a case passes when the
/// call got a non-error HTTP status and no SOAP Fault.
pub fn evaluate_case(a: &Assertion, ex: &Exchange) -> AssertionResult {
    if matches!(a, Assertion::All { items } | Assertion::Any { items } if items.is_empty()) {
        let fault = ex.transport_error.is_none() && is_fault(ex.body);
        let passed = ex.transport_error.is_none() && ex.status < 400 && !fault;
        let message = match ex.transport_error {
            Some(e) => format!("no response: {e}"),
            None => "no conditions: passes on HTTP status < 400 without SOAP Fault".into(),
        };
        return AssertionResult {
            passed,
            actual: Some(ex.status.to_string()),
            message: Some(message),
            children: Vec::new(),
        };
    }
    evaluate(a, ex)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESP: &str = r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Header><Trace xmlns="t">abc</Trace></soap:Header><soap:Body><AddResponse xmlns="http://tempuri.org/"><AddResult>36</AddResult><Items><Item>a</Item><Item>b</Item></Items></AddResponse></soap:Body></soap:Envelope>"#;

    fn ex(status: u16) -> Exchange<'static> {
        static HEADERS: [(String, String); 0] = [];
        Exchange {
            status,
            headers: &HEADERS,
            body: RESP,
            elapsed_ms: 120,
            transport_error: None,
        }
    }

    fn el(path: &str, op: Op, value: &str) -> Assertion {
        Assertion::Element {
            path: path.into(),
            op,
            value: value.into(),
        }
    }

    #[test]
    fn element_paths_in_various_spellings() {
        for p in [
            "AddResponse/AddResult",
            "soap:Body/AddResponse/AddResult",
            "Envelope/Body/AddResponse/AddResult",
            "Body -> AddResponse -> AddResult",
            "//AddResult",
            "tem:AddResponse/tem:AddResult",
        ] {
            assert_eq!(find_element(RESP, p).unwrap().as_deref(), Some("36"), "{p}");
        }
        assert_eq!(find_element(RESP, "AddResponse/Items/Item[2]").unwrap().as_deref(), Some("b"));
        assert_eq!(find_element(RESP, "Header/Trace").unwrap().as_deref(), Some("abc"));
        assert_eq!(find_element(RESP, "AddResponse/Nope").unwrap(), None);
        assert!(find_element("not xml", "a").is_err());
    }

    #[test]
    fn variables_in_conditions() {
        let vars: std::collections::BTreeMap<String, String> =
            [("sum".to_string(), "36".to_string()), ("p".to_string(), "AddResult".to_string())].into();
        let a = Assertion::All {
            items: vec![el("AddResponse/${p}", Op::Eq, "${sum}"), el("//AddResult", Op::Eq, "${unknown}")],
        };
        let r = resolve_variables(&a, &vars);
        assert_eq!(
            r,
            Assertion::All {
                items: vec![el("AddResponse/AddResult", Op::Eq, "36"), el("//AddResult", Op::Eq, "${unknown}")]
            }
        );
        let res = evaluate(&r, &ex(200));
        assert!(res.children[0].passed);
        assert!(!res.children[1].passed, "an unknown variable stays literal and fails");
    }

    #[test]
    fn the_example_from_the_spec() {
        // status = 200 AND AddResult = 36
        let a = Assertion::All {
            items: vec![
                Assertion::Status {
                    op: Op::Eq,
                    value: "200".into(),
                },
                el("AddResponse/AddResult", Op::Eq, "36"),
            ],
        };
        let r = evaluate(&a, &ex(200));
        assert!(r.passed);
        assert_eq!(r.children[1].actual.as_deref(), Some("36"));
        let r = evaluate(&a, &ex(500));
        assert!(!r.passed);
        assert!(!r.children[0].passed && r.children[1].passed);
    }

    #[test]
    fn and_or_nesting() {
        // AddResult = 35 OR (AddResult > 30 AND AddResult <= 36)
        let a = Assertion::Any {
            items: vec![
                el("AddResponse/AddResult", Op::Eq, "35"),
                Assertion::All {
                    items: vec![el("AddResponse/AddResult", Op::Gt, "30"), el("AddResponse/AddResult", Op::Le, "36")],
                },
            ],
        };
        let r = evaluate(&a, &ex(200));
        assert!(r.passed);
        assert!(!r.children[0].passed && r.children[1].passed);
    }

    #[test]
    fn operators() {
        let e = ex(200);
        let ok = |a: Assertion| evaluate(&a, &e).passed;
        assert!(ok(el("AddResponse/AddResult", Op::Eq, "36.0")));
        assert!(ok(el("AddResponse/AddResult", Op::Ne, "1")));
        assert!(ok(el("AddResponse/AddResult", Op::Matches, r"^\d+$")));
        assert!(ok(el("AddResponse/AddResult", Op::Exists, "")));
        assert!(ok(el("AddResponse/Missing", Op::NotExists, "")));
        assert!(!ok(el("AddResponse/Missing", Op::Eq, "")));
        assert!(!ok(el("AddResponse/Items/Item", Op::Gt, "1")), "not a number");
        assert!(ok(Assertion::Body {
            op: Op::Contains,
            value: "<AddResult>36".into()
        }));
        assert!(ok(Assertion::Fault { expected: false }));
        assert!(ok(Assertion::Time { op: Op::Lt, ms: 500 }));
        assert!(!ok(Assertion::Time { op: Op::Lt, ms: 100 }));
        let r = evaluate(&el("AddResponse/AddResult", Op::Matches, "("), &e);
        assert!(r.message.unwrap().contains("invalid regular expression"));
    }

    #[test]
    fn transport_errors_and_defaults() {
        let e = Exchange {
            status: 0,
            headers: &[],
            body: "",
            elapsed_ms: 5,
            transport_error: Some("connection refused"),
        };
        let r = evaluate_case(&Assertion::default(), &e);
        assert!(!r.passed);
        let r = evaluate(
            &Assertion::Status {
                op: Op::Eq,
                value: "200".into(),
            },
            &e,
        );
        assert!(!r.passed && r.message.unwrap().contains("connection refused"));
        assert!(evaluate_case(&Assertion::default(), &ex(200)).passed);
        assert!(!evaluate_case(&Assertion::default(), &ex(500)).passed);
    }

    #[test]
    fn yaml_round_trip_is_readable() {
        let suite = TestSuite {
            name: "Smoke".into(),
            description: String::new(),
            cases: vec![TestCase {
                name: "Add returns 36".into(),
                body: None,
                copied_from: None,
                service: "CalculatorSoap".into(),
                operation: "Add".into(),
                request: "Request 1".into(),
                environment: None,
                disabled: false,
                assert: Assertion::All {
                    items: vec![
                        Assertion::Status {
                            op: Op::Eq,
                            value: "200".into(),
                        },
                        el("AddResponse/AddResult", Op::Eq, "36"),
                    ],
                },
                extract: vec![],
            }],
        };
        let yaml = serde_yaml_ng::to_string(&suite).unwrap();
        assert!(
            yaml.contains("type: element") && yaml.contains("path: AddResponse/AddResult"),
            "{yaml}"
        );
        assert!(!yaml.contains("disabled") && !yaml.contains("environment"));
        let back: TestSuite = serde_yaml_ng::from_str(&yaml).unwrap();
        assert_eq!(back, suite);
    }

    #[test]
    fn suggestions_from_samples() {
        assert_eq!(
            body_paths(RESP),
            vec![
                "AddResponse",
                "AddResponse/AddResult",
                "AddResponse/Items",
                "AddResponse/Items/Item"
            ]
        );
    }
}
