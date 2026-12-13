//! Export to a SoapUI 5 project (`<name>-soapui-project.xml`), the reverse of [`crate::soapui`].
//!
//! - One interface per service, with the WSDL snapshot embedded (definition cache), so
//!   SoapUI needs no network access to open it.
//! - Requests: when the project has environments, one copy per environment named
//!   `<request>-<ENVIRONMENT>` with that environment's endpoint, body and variable values
//!   (the free SoapUI has no environments); otherwise one copy with the request's name.
//! - Variables: project variables become project properties (`${#Project#name}`);
//!   environment variables are written as values into each environment's copy;
//!   machine-local values (`project.local.yaml`, i.e. secrets) are never written: they
//!   become empty project properties to fill in. Variables only known at run time
//!   (taken from responses) are project properties too, set by the exported extractors.
//! - Test suites (optional): suite → TestSuite, case → TestCase with one request step.
//!   Simple conditions become native SoapUI assertions; the rest (OR groups, headers,
//!   comparisons SoapUI has no assertion for) a Groovy Script Assertion that evaluates
//!   them the way ServiceTools does. Extractors become a Script Assertion that sets the
//!   project properties later requests use.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::extract::{ExtractSource, Extractor};
use crate::model::{AuthConfig, Header};
use crate::project::{Project, Request, Service};
use crate::soapui::SOAPUI_NS;
use crate::testing::{Assertion, Op, TestCase};
use crate::{Error, Result};

const XSI_NS: &str = "http://www.w3.org/2001/XMLSchema-instance";

#[derive(Clone, Debug, Default)]
pub struct SoapUiExportOptions {
    pub include_tests: bool,
    /// Environment the test suites run in (a case's own environment wins).
    pub test_environment: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct SoapUiExportReport {
    pub services: usize,
    pub requests: usize,
    pub suites: usize,
    pub cases: usize,
    /// Project properties left empty because their value is machine-local (secret).
    pub secret_properties: Vec<String>,
    pub warnings: Vec<String>,
}

// ---------- XML helpers ----------

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn cdata(s: &str) -> String {
    format!("<![CDATA[{}]]>", s.replace("]]>", "]]]]><![CDATA[>"))
}

struct Ids(u32);

impl Ids {
    fn next(&mut self) -> String {
        self.0 += 1;
        format!("5e7c0000-0000-4000-8000-{:012x}", self.0)
    }
}

// ---------- variables ----------

#[derive(Default)]
struct Props {
    /// Project variable values.
    values: BTreeMap<String, String>,
    /// Machine-local (secret): written empty.
    secret: BTreeSet<String>,
    /// Not defined anywhere (taken from responses at run time): written empty.
    runtime: BTreeSet<String>,
}

fn prop(name: &str) -> String {
    format!("${{#Project#{name}}}")
}

/// Rewrites `${name}` for one environment (see the module docs).
struct VarMap<'a> {
    project: &'a Project,
    env: Option<&'a str>,
    request: Option<&'a Request>,
    props: &'a RefCell<Props>,
}

impl VarMap<'_> {
    fn value(&self, name: &str) -> String {
        let p = self.project;
        let mut props = self.props.borrow_mut();
        if let Some(v) = self.request.and_then(|r| r.settings.variables.get(name)) {
            return v.clone();
        }
        if self
            .env
            .and_then(|e| p.local.environments.get(e))
            .is_some_and(|m| m.contains_key(name))
        {
            props.secret.insert(name.to_string());
            return prop(name);
        }
        let env = self.env.and_then(|e| p.file.environments.iter().find(|x| x.name == e));
        if let Some(v) = env.and_then(|e| e.variables.get(name)) {
            return v.clone();
        }
        if p.local.variables.contains_key(name) {
            props.secret.insert(name.to_string());
            return prop(name);
        }
        if let Some(v) = p.file.variables.get(name) {
            props.values.insert(name.to_string(), v.clone());
            return prop(name);
        }
        props.runtime.insert(name.to_string());
        prop(name)
    }

    fn map(&self, text: &str) -> String {
        soap_core::vars::substitute(text, |n| Some(self.value(n))).0
    }
}

// ---------- requests ----------

struct Call {
    endpoint: String,
    body: String,
    headers: Vec<(String, String)>,
    auth: Option<AuthConfig>,
}

impl Project {
    fn soapui_call(
        &self,
        svc: &Service,
        request: &Request,
        env: Option<&str>,
        props: &RefCell<Props>,
        w: &mut Vec<String>,
        ctx: &str,
    ) -> Call {
        let vars = VarMap {
            project: self,
            env,
            request: Some(request),
            props,
        };
        let endpoint = self.effective_endpoint(&svc.file.name, env, request).unwrap_or_default();
        let mut headers: Vec<(String, String)> = Vec::new();
        let add = |list: &[Header], headers: &mut Vec<(String, String)>| {
            for h in list.iter().filter(|h| h.enabled && !h.name.trim().is_empty()) {
                headers.retain(|(n, _)| !n.eq_ignore_ascii_case(h.name.trim()));
                headers.push((h.name.trim().to_string(), vars.map(&h.value)));
            }
        };
        add(&svc.file.headers, &mut headers);
        add(&request.settings.headers, &mut headers);
        let auth = match self.resolve_auth(&svc.file.name, request) {
            Ok(a) => a,
            Err(e) => {
                w.push(format!("{ctx}: authentication not exported ({e})"));
                None
            }
        };
        let auth = auth.map(|a| {
            let mut a = a.clone();
            if let Some(b) = a.basic.as_mut() {
                b.username = vars.map(&b.username);
                b.password = vars.map(&b.password);
            }
            if let Some(t) = a.bearer.take() {
                headers.retain(|(n, _)| !n.eq_ignore_ascii_case("Authorization"));
                headers.push(("Authorization".into(), format!("Bearer {}", vars.map(&t))));
            }
            if let Some(ws) = a.ws_security.as_mut() {
                ws.username = ws.username.as_ref().map(|u| vars.map(u));
                ws.password = ws.password.as_ref().map(|p| vars.map(p));
                if ws.timestamp_ttl.is_some() {
                    w.push(format!(
                        "{ctx}: the WS-Security timestamp is not exported; add it in SoapUI (Outgoing WS-Security)"
                    ));
                }
            }
            if a.basic.is_some() && a.ws_security.as_ref().is_some_and(|ws| ws.is_enabled()) {
                let same = a.basic.as_ref().map(|b| (b.username.clone(), b.password.clone()))
                    == a.ws_security
                        .as_ref()
                        .map(|ws| (ws.username.clone().unwrap_or_default(), ws.password.clone().unwrap_or_default()));
                if !same {
                    w.push(format!(
                        "{ctx}: SoapUI uses one user name for Basic and WS-Security; the Basic user was exported"
                    ));
                }
            }
            a
        });
        Call {
            endpoint: vars.map(&endpoint),
            body: vars.map(request.body_for(env)),
            headers,
            auth,
        }
    }
}

fn write_call_content(out: &mut String, c: &Call, assertions: &str) {
    if c.headers.is_empty() {
        out.push_str("<con:settings/>");
    } else {
        let mut frag = format!("<xml-fragment xmlns:con=\"{SOAPUI_NS}\">");
        for (k, v) in &c.headers {
            frag.push_str(&format!("<con:entry key=\"{}\" value=\"{}\"/>", esc(k), esc(v)));
        }
        frag.push_str("</xml-fragment>");
        out.push_str(&format!(
            "<con:settings><con:setting id=\"com.eviware.soapui.impl.wsdl.WsdlRequest@request-headers\">{}</con:setting></con:settings>",
            esc(&frag)
        ));
    }
    out.push_str("<con:encoding>UTF-8</con:encoding>");
    out.push_str(&format!("<con:endpoint>{}</con:endpoint>", esc(&c.endpoint)));
    out.push_str(&format!("<con:request>{}</con:request>", cdata(&c.body)));
    out.push_str(assertions);
    out.push_str("<con:credentials>");
    let basic = c.auth.as_ref().and_then(|a| a.basic.as_ref());
    let wss = c.auth.as_ref().and_then(|a| a.ws_security.as_ref()).filter(|ws| ws.is_enabled());
    let user = basic.map(|b| b.username.clone()).or_else(|| wss.and_then(|w| w.username.clone()));
    let pass = basic.map(|b| b.password.clone()).or_else(|| wss.and_then(|w| w.password.clone()));
    if let Some(u) = user {
        out.push_str(&format!("<con:username>{}</con:username>", esc(&u)));
        out.push_str(&format!("<con:password>{}</con:password>", esc(&pass.unwrap_or_default())));
    }
    out.push_str(&format!(
        "<con:authType>{}</con:authType>",
        if basic.is_some() { "Preemptive" } else { "No Authorization" }
    ));
    if let Some(ws) = wss {
        let t = if matches!(ws.password_type, soap_core::wssec::PasswordType::Digest) {
            "PasswordDigest"
        } else {
            "PasswordText"
        };
        out.push_str(&format!("<con:wssPasswordType>{t}</con:wssPasswordType>"));
    }
    out.push_str("</con:credentials>");
    out.push_str("<con:jmsConfig JMSDeliveryMode=\"PERSISTENT\"/><con:jmsPropertyConfig/><con:wsaConfig mustUnderstand=\"NONE\" version=\"200508\"/><con:wsrmConfig version=\"1.2\"/>");
}

// ---------- conditions ----------

/// A path of test conditions (`AddResponse/AddResult`, `//Code`, `Header/Token`) as
/// namespace-agnostic XPath 2.0 (`*:name`), selecting the same element.
fn element_xpath(path: &str) -> Option<String> {
    let raw = path.trim();
    let anywhere = raw.starts_with("//");
    let mut steps: Vec<(String, usize)> = Vec::new();
    for s in raw
        .split(['/', '>'])
        .map(|s| s.trim_matches(|c: char| c == '-' || c.is_whitespace()))
        .filter(|s| !s.is_empty())
    {
        let local = s.rsplit(':').next().unwrap_or(s);
        let (name, idx) = match local.split_once('[') {
            Some((n, i)) => (n.trim(), i.trim_end_matches(']').trim().parse().unwrap_or(1).max(1)),
            None => (local, 1),
        };
        if name != "*" && !name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.')) {
            return None;
        }
        steps.push((name.to_string(), idx));
    }
    if steps.first().is_some_and(|(n, _)| n == "Envelope") {
        steps.remove(0);
    }
    let step = |(n, i): &(String, usize)| if n == "*" { format!("*[{i}]") } else { format!("*:{n}[{i}]") };
    if anywhere {
        let (first, rest) = steps.split_first()?;
        let mut p = format!("//*:{}", first.0);
        for s in rest {
            p.push('/');
            p.push_str(&step(s));
        }
        return Some(format!("({p})[1]"));
    }
    let section = match steps.first().map(|(n, _)| n.as_str()) {
        Some("Body") => {
            steps.remove(0);
            "Body"
        }
        Some("Header") => {
            steps.remove(0);
            "Header"
        }
        _ => "Body",
    };
    if steps.is_empty() {
        return None;
    }
    Some(format!(
        "/*:Envelope/*:{section}/{}",
        steps.iter().map(step).collect::<Vec<_>>().join("/")
    ))
}

fn assertion_xml(ids: &mut Ids, kind: &str, name: &str, config: Option<&str>) -> String {
    let id = ids.next();
    match config {
        Some(c) => format!(
            "<con:assertion type=\"{kind}\" id=\"{id}\" name=\"{}\"><con:configuration>{c}</con:configuration></con:assertion>",
            esc(name)
        ),
        None => format!("<con:assertion type=\"{kind}\" id=\"{id}\" name=\"{}\"/>", esc(name)),
    }
}

fn is_number(s: &str) -> bool {
    !s.trim().is_empty() && s.trim().parse::<f64>().is_ok()
}

/// A native SoapUI assertion for `a`, when there is one that behaves the same.
/// `value` is the expected value with variables already rewritten.
fn native_assertion(a: &Assertion, vars: &VarMap, ids: &mut Ids) -> Option<String> {
    let literal = |v: &str| {
        let m = vars.map(v);
        // Property expansions are only reliable in the Groovy script.
        (!m.contains("${")).then_some(m)
    };
    match a {
        Assertion::Status { op: Op::Eq, value } => {
            let v = literal(value)?;
            is_number(&v).then(|| {
                assertion_xml(
                    ids,
                    "Valid HTTP Status Codes",
                    &format!("HTTP status {v}"),
                    Some(&format!("<codes>{}</codes>", esc(v.trim()))),
                )
            })
        }
        Assertion::Status { op: Op::Ne, value } => {
            let v = literal(value)?;
            is_number(&v).then(|| {
                assertion_xml(
                    ids,
                    "Invalid HTTP Status Codes",
                    &format!("HTTP status not {v}"),
                    Some(&format!("<codes>{}</codes>", esc(v.trim()))),
                )
            })
        }
        // SoapUI's ids are swapped: "SOAP Fault Assertion" is the *Not* SOAP Fault check.
        Assertion::Fault { expected: false } => Some(assertion_xml(ids, "SOAP Fault Assertion", "Not SOAP Fault", None)),
        Assertion::Fault { expected: true } => Some(assertion_xml(ids, "Not SOAP Fault Assertion", "SOAP Fault", None)),
        Assertion::Time { op: Op::Le | Op::Lt, ms } => {
            let limit = if matches!(a, Assertion::Time { op: Op::Lt, .. }) {
                ms.saturating_sub(1)
            } else {
                *ms
            };
            Some(assertion_xml(
                ids,
                "Response SLA Assertion",
                &format!("Response time <= {limit} ms"),
                Some(&format!("<SLA>{limit}</SLA>")),
            ))
        }
        Assertion::Body {
            op: op @ (Op::Contains | Op::NotContains),
            value,
        } => {
            let v = literal(value)?;
            let v = v.trim();
            if v.is_empty() {
                return None;
            }
            let (kind, name) = if *op == Op::Contains {
                ("Simple Contains", "Contains")
            } else {
                ("Simple NotContains", "Not Contains")
            };
            Some(assertion_xml(
                ids,
                kind,
                &format!("{name}: {v}"),
                Some(&format!(
                    "<token>{}</token><ignoreCase>false</ignoreCase><useRegEx>false</useRegEx>",
                    esc(v)
                )),
            ))
        }
        Assertion::Element {
            path,
            op: op @ (Op::Eq | Op::Exists | Op::NotExists),
            value,
        } => {
            if path.contains("${") {
                return None;
            }
            let xp = element_xpath(path)?;
            let (expr, expected) = match op {
                Op::Exists => (format!("exists({xp})"), "true".to_string()),
                Op::NotExists => (format!("exists({xp})"), "false".to_string()),
                _ => {
                    let v = literal(value)?;
                    if v.trim().is_empty() {
                        return None;
                    }
                    // "36" equals "36.0" in ServiceTools; leave numbers to the script.
                    if is_number(&v) && v.trim().contains(['.', ',', 'e', 'E', '+']) {
                        return None;
                    }
                    (format!("normalize-space(string({xp}))"), v.trim().to_string())
                }
            };
            let what = match op {
                Op::Exists => format!("{path} exists"),
                Op::NotExists => format!("{path} does not exist"),
                _ => format!("{path} = {expected}"),
            };
            if *op == Op::Eq && expected.contains(char::is_whitespace) {
                // normalize-space would also collapse inner whitespace.
                return None;
            }
            Some(assertion_xml(
                ids,
                "XPath Match",
                &what,
                Some(&format!("<path>{}</path><content>{}</content><allowWildcards>false</allowWildcards><ignoreNamspaceDifferences>false</ignoreNamspaceDifferences><ignoreComments>false</ignoreComments>", esc(&expr), esc(&expected))),
            ))
        }
        _ => None,
    }
}

fn groovy_str(s: &str) -> String {
    format!(
        "'{}'",
        s.replace('\\', "\\\\")
            .replace('\'', "\\'")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
    )
}

/// A Groovy expression for a value: plain string, or expanded when it uses properties.
fn groovy_value(s: &str, vars: &VarMap) -> String {
    let m = vars.map(s);
    if m.contains("${") {
        format!("context.expand({})", groovy_str(&m))
    } else {
        groovy_str(&m)
    }
}

fn op_name(op: Op) -> &'static str {
    match op {
        Op::Eq => "eq",
        Op::Ne => "ne",
        Op::Contains => "contains",
        Op::NotContains => "not-contains",
        Op::Matches => "matches",
        Op::Exists => "exists",
        Op::NotExists => "not-exists",
        Op::Lt => "lt",
        Op::Le => "le",
        Op::Gt => "gt",
        Op::Ge => "ge",
    }
}

fn groovy_expr(a: &Assertion, vars: &VarMap) -> String {
    let check = |kind: &str, target: String, op: Op, value: String| format!("check('{kind}', {target}, '{}', {value})", op_name(op));
    match a {
        Assertion::All { items } => format!(
            "all([{}])",
            items.iter().map(|i| groovy_expr(i, vars)).collect::<Vec<_>>().join(", ")
        ),
        Assertion::Any { items } => format!(
            "any([{}])",
            items.iter().map(|i| groovy_expr(i, vars)).collect::<Vec<_>>().join(", ")
        ),
        Assertion::Status { op, value } => check("status", "null".into(), *op, groovy_value(value, vars)),
        Assertion::Element { path, op, value } => check("element", groovy_value(path, vars), *op, groovy_value(value, vars)),
        Assertion::Fault { expected } => check(
            "fault",
            "null".into(),
            if *expected { Op::Exists } else { Op::NotExists },
            "''".into(),
        ),
        Assertion::Time { op, ms } => check("time", "null".into(), *op, groovy_str(&ms.to_string())),
        Assertion::Body { op, value } => check("body", "null".into(), *op, groovy_value(value, vars)),
        Assertion::Header { name, op, value } => check("header", groovy_value(name, vars), *op, groovy_value(value, vars)),
    }
}

/// Response access and comparisons, mirroring `testing.rs` (paths, numbers, regex search).
const GROOVY_RUNTIME: &str = r#"// Generated by ServiceTools: evaluates conditions the way ServiceTools does.
def body = messageExchange.responseContent ?: ''
def doc = null
try { doc = new groovy.xml.XmlSlurper(false, true).parseText(body) } catch (e) {}
def follow = { start, steps ->
  def node = start
  for (st in steps) {
    def kids = node.children().findAll { st[0] == '*' || it.name() == st[0] }
    if (kids.size() < st[1]) return null
    node = kids[st[1] - 1]
  }
  node
}
def find = { String path ->
  if (doc == null) return null
  def raw = path.trim()
  def steps = raw.split('[/>]').collect { it.replaceAll(/^[\s-]+|[\s-]+$/, '') }.findAll { it }.collect { s ->
    def local = s.contains(':') ? s.substring(s.lastIndexOf(':') + 1) : s
    def m = local =~ /^(.*?)\[\s*(\d+)\s*\]$/
    m.matches() ? [m.group(1).trim(), Math.max(1, m.group(2) as int)] : [local, 1]
  }
  if (steps && steps[0][0] == 'Envelope') steps = steps.drop(1)
  if (!steps) return null
  def node = null
  if (raw.startsWith('//')) {
    node = doc.depthFirst().findAll { it.name() == steps[0][0] }.collect { follow(it, steps.drop(1)) }.find { it != null }
  } else if (doc.name() == 'Envelope') {
    def section = 'Body'
    if (steps[0][0] in ['Body', 'Header']) { section = steps[0][0]; steps = steps.drop(1) }
    def s = doc.children().find { it.name() == section }
    node = (s == null || s.isEmpty()) ? null : follow(s, steps)
  } else if (steps[0][0] == doc.name() || steps[0][0] == '*') {
    node = follow(doc, steps.drop(1))
  }
  (node == null || node.isEmpty()) ? null : node.text().trim()
}
def num = { s -> try { new BigDecimal(s.trim().replace(',', '.')) } catch (e) { null } }
def failures = []
def check = { String kind, target, String op, expected ->
  expected = (expected ?: '').toString().trim()
  def actual = null
  switch (kind) {
    case 'status': try { actual = messageExchange.response.statusCode as String } catch (e) {}; break
    case 'time': actual = messageExchange.timeTaken as String; break
    case 'body': actual = body; break
    case 'header': actual = messageExchange.responseHeaders?.getCaseInsensitive(target.trim(), null); break
    case 'element': actual = find(target); break
    case 'fault':
      def fault = doc != null && doc.depthFirst().any { it.name() == 'Fault' && it.parent().name() == 'Body' }
      actual = fault ? 'SOAP Fault' : null
      break
  }
  def ok
  if (op == 'exists') ok = actual != null
  else if (op == 'not-exists') ok = actual == null
  else if (actual == null) ok = false
  else {
    def a = actual.trim()
    switch (op) {
      case 'eq': case 'ne':
        def x = num(a), y = num(expected)
        def equal = (x != null && y != null) ? x.compareTo(y) == 0 : a == expected
        ok = op == 'eq' ? equal : !equal; break
      case 'contains': ok = a.contains(expected); break
      case 'not-contains': ok = !a.contains(expected); break
      case 'matches': ok = java.util.regex.Pattern.compile(expected).matcher(a).find(); break
      default:
        def p = num(a), q = num(expected)
        if (p == null || q == null) { ok = false; break }
        def c = p.compareTo(q)
        ok = op == 'lt' ? c < 0 : op == 'le' ? c <= 0 : op == 'gt' ? c > 0 : c >= 0
    }
  }
  if (!ok) failures << "${kind}${target != null ? ' ' + target : ''} ${op} '${expected}': got ${actual == null ? 'nothing' : "'" + (actual.length() > 200 ? actual.substring(0, 200) + '…' : actual) + "'"}"
  ok
}
def all = { List r -> r.every { it } }
def any = { List r -> r.isEmpty() || r.any { it } }
"#;

const GROOVY_EXTRACT: &str = r#"// Generated by ServiceTools: takes values from the response into project properties.
def body = messageExchange.responseContent ?: ''
def project = context.testCase.testSuite.project
def stripped = null
def xpath = { String expr ->
  if (stripped == null) {
    def xml = body.replaceAll(/(<\/?)[\w.\-]+:/, '$1').replaceAll(/\sxmlns(:[\w.\-]+)?\s*=\s*("[^"]*"|'[^']*')/, '')
    stripped = javax.xml.parsers.DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(new org.xml.sax.InputSource(new StringReader(xml)))
  }
  def v = javax.xml.xpath.XPathFactory.newInstance().newXPath().evaluate(expr, stripped)
  v == null || v.isEmpty() ? null : v.trim()
}
def set = { String name, value -> if (value != null) project.setPropertyValue(name, value as String) }
"#;

fn extract_groovy(list: &[Extractor], vars: &VarMap) -> Option<String> {
    let list: Vec<&Extractor> = list.iter().filter(|e| !e.disabled && !e.variable.trim().is_empty()).collect();
    if list.is_empty() {
        return None;
    }
    let mut s = String::from(GROOVY_EXTRACT);
    s.push_str(&GROOVY_RUNTIME[GROOVY_RUNTIME.find("def doc = null").unwrap()..GROOVY_RUNTIME.find("def num =").unwrap()]);
    for e in list {
        let name = groovy_str(e.variable.trim());
        let value = match &e.source {
            ExtractSource::Element { path } => format!("find({})", groovy_value(path, vars)),
            ExtractSource::Xpath { expr } => format!("xpath({})", groovy_str(&crate::extract::strip_expr_prefixes(expr))),
            ExtractSource::Regex { pattern } => format!(
                "{{ def m = java.util.regex.Pattern.compile({}).matcher(body); m.find() ? (m.groupCount() >= 1 ? (m.group(1) ?: '') : m.group()) : null }}()",
                groovy_str(pattern)
            ),
            ExtractSource::Header { name } => format!("messageExchange.responseHeaders?.getCaseInsensitive({}, null)", groovy_str(name.trim())),
            ExtractSource::Status => "(messageExchange.response.statusCode as String)".into(),
        };
        let msg = groovy_str(&format!("{} could not be taken: ", e.variable.trim()));
        s.push_str(&format!("try {{ set({name}, {value}) }} catch (e) {{ log.warn({msg} + e) }}\n"));
    }
    Some(s)
}

/// Native assertions for the simple top-level conditions, one script for the rest.
fn case_assertions(assert: &Assertion, vars: &VarMap, ids: &mut Ids) -> String {
    let items: Vec<&Assertion> = match assert {
        Assertion::All { items } => items.iter().collect(),
        Assertion::Any { items } if items.is_empty() => Vec::new(),
        other => vec![other],
    };
    let mut out = String::new();
    let mut rest: Vec<String> = Vec::new();
    for a in items {
        match native_assertion(a, vars, ids) {
            Some(x) => out.push_str(&x),
            None => rest.push(groovy_expr(a, vars)),
        }
    }
    if !rest.is_empty() {
        let script = format!(
            "{GROOVY_RUNTIME}\ndef passed = all([\n  {}\n])\nassert passed : failures.join('\\n')\n",
            rest.join(",\n  ")
        );
        out.push_str(&assertion_xml(
            ids,
            "GroovyScriptAssertion",
            "ServiceTools conditions",
            Some(&format!("<scriptText>{}</scriptText>", cdata(&script))),
        ));
    }
    out
}

// ---------- project ----------

fn part_type(content: &str) -> &'static str {
    let is_schema = roxmltree::Document::parse_with_options(
        content,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )
    .is_ok_and(|d| d.root_element().tag_name().name() == "schema");
    if is_schema {
        "http://www.w3.org/2001/XMLSchema"
    } else {
        "http://schemas.xmlsoap.org/wsdl/"
    }
}

impl Project {
    /// The project as SoapUI project XML.
    pub fn export_soapui(&self, opts: &SoapUiExportOptions) -> Result<(String, SoapUiExportReport)> {
        if let Some(e) = &opts.test_environment {
            if !self.file.environments.iter().any(|x| &x.name == e) {
                return Err(Error::NotFound(format!("environment '{e}'")));
            }
        }
        let mut report = SoapUiExportReport::default();
        let mut w: Vec<String> = Vec::new();
        let props = RefCell::new(Props::default());
        let mut ids = Ids(0);
        let envs: Vec<Option<&str>> = if self.file.environments.is_empty() {
            vec![None]
        } else {
            self.file.environments.iter().map(|e| Some(e.name.as_str())).collect()
        };

        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        out.push_str(&format!(
            "<con:soapui-project id=\"{}\" activeEnvironment=\"Default\" name=\"{}\" resourceRoot=\"\" soapui-version=\"5.7.0\" abortOnError=\"false\" runType=\"SEQUENTIAL\" xmlns:con=\"{SOAPUI_NS}\" xmlns:xsi=\"{XSI_NS}\">",
            ids.next(),
            esc(&self.file.name)
        ));
        if !self.file.description.is_empty() {
            out.push_str(&format!("<con:description>{}</con:description>", esc(&self.file.description)));
        }
        out.push_str("<con:settings/>\n");

        for svc in &self.services {
            let f = &svc.file;
            let def = self.definitions.get(&f.definition).filter(|_| !f.definition.is_empty());
            let root = def.map(|d| d.manifest.root.clone()).unwrap_or_default();
            out.push_str(&format!(
                "<con:interface xsi:type=\"con:WsdlInterface\" id=\"{}\" wsaVersion=\"NONE\" name=\"{}\" type=\"wsdl\" bindingName=\"{}\" soapVersion=\"{}\" anonymous=\"optional\" definition=\"{}\"><con:settings/>",
                ids.next(),
                esc(&f.name),
                esc(&format!("{{{}}}{}", f.namespace, f.binding)),
                if f.soap_version == soap_core::SoapVersion::Soap12 { "1_2" } else { "1_1" },
                esc(&root)
            ));
            match def {
                Some(d) => {
                    out.push_str(&format!("<con:definitionCache type=\"TEXT\" rootPart=\"{}\">", esc(&root)));
                    // Root document first.
                    let mut docs: Vec<(&String, &String)> = d.documents.iter().collect();
                    docs.sort_by_key(|(url, _)| *url != &root);
                    for (url, content) in docs {
                        out.push_str(&format!(
                            "<con:part><con:url>{}</con:url><con:content>{}</con:content><con:type>{}</con:type></con:part>",
                            esc(url),
                            cdata(content),
                            part_type(content)
                        ));
                    }
                    out.push_str("</con:definitionCache>");
                }
                None => w.push(format!(
                    "service '{}': no WSDL snapshot; SoapUI cannot generate requests for it",
                    f.name
                )),
            }
            let mut endpoints: Vec<String> = f.endpoints.clone();
            for e in &self.file.environments {
                if let Some(ep) = e.endpoints.get(&f.name).filter(|x| !x.trim().is_empty()) {
                    let ep = VarMap {
                        project: self,
                        env: Some(&e.name),
                        request: None,
                        props: &props,
                    }
                    .map(ep);
                    if !endpoints.contains(&ep) {
                        endpoints.push(ep);
                    }
                }
            }
            out.push_str("<con:endpoints>");
            for e in &endpoints {
                out.push_str(&format!("<con:endpoint>{}</con:endpoint>", esc(e)));
            }
            out.push_str("</con:endpoints>\n");
            for op in &svc.operations {
                out.push_str(&format!(
                    "<con:operation id=\"{}\" isOneWay=\"false\" action=\"{}\" name=\"{}\" bindingOperationName=\"{}\" type=\"Request-Response\" inputName=\"\" receivesAttachments=\"false\" sendsAttachments=\"false\" anonymous=\"optional\"><con:settings/>",
                    ids.next(),
                    esc(&op.soap_action),
                    esc(&op.name),
                    esc(&op.name)
                ));
                for r in &op.requests {
                    for env in &envs {
                        let name = match env {
                            Some(e) => format!("{}-{e}", r.name),
                            None => r.name.clone(),
                        };
                        let ctx = format!("{}/{}/{name}", f.name, op.name);
                        let call = self.soapui_call(svc, r, *env, &props, &mut w, &ctx);
                        out.push_str(&format!("<con:call id=\"{}\" name=\"{}\">", ids.next(), esc(&name)));
                        write_call_content(&mut out, &call, "");
                        out.push_str("</con:call>\n");
                        report.requests += 1;
                    }
                }
                out.push_str("</con:operation>\n");
            }
            out.push_str("</con:interface>\n");
            report.services += 1;
        }

        if opts.include_tests {
            for suite in &self.test_suites {
                out.push_str(&format!("<con:testSuite id=\"{}\" name=\"{}\">", ids.next(), esc(&suite.name)));
                if !suite.description.is_empty() {
                    out.push_str(&format!("<con:description>{}</con:description>", esc(&suite.description)));
                }
                out.push_str("<con:settings/><con:runType>SEQUENTIAL</con:runType>\n");
                for case in &suite.cases {
                    match self.soapui_test_case(case, opts, &props, &mut ids, &mut w, &suite.name) {
                        Some(xml) => {
                            out.push_str(&xml);
                            report.cases += 1;
                        }
                        None => continue,
                    }
                }
                out.push_str("<con:properties/></con:testSuite>\n");
                report.suites += 1;
            }
        }

        let props = props.into_inner();
        let mut all: BTreeMap<String, String> = props.values.clone();
        for n in props.runtime.iter().chain(&props.secret) {
            all.entry(n.clone()).or_default();
        }
        for n in &props.secret {
            all.insert(n.clone(), String::new());
        }
        // Unused project variables are useful in SoapUI too.
        for (k, v) in &self.file.variables {
            if !self.local.variables.contains_key(k) {
                all.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        out.push_str("<con:properties>");
        for (k, v) in &all {
            out.push_str(&format!(
                "<con:property><con:name>{}</con:name><con:value>{}</con:value></con:property>",
                esc(k),
                esc(v)
            ));
        }
        out.push_str("</con:properties>");
        out.push_str("<con:wssContainer/><con:oAuth2ProfileContainer/><con:oAuth1ProfileContainer/><con:sensitiveInformation/>");
        out.push_str("</con:soapui-project>\n");

        report.secret_properties = props.secret.into_iter().collect();
        report.warnings = w;
        Ok((out, report))
    }

    fn soapui_test_case(
        &self,
        case: &TestCase,
        opts: &SoapUiExportOptions,
        props: &RefCell<Props>,
        ids: &mut Ids,
        w: &mut Vec<String>,
        suite: &str,
    ) -> Option<String> {
        let ctx = format!("{suite}/{}", case.name);
        let (svc, request) = match (self.service(&case.service), self.case_request(case)) {
            (Ok(s), Ok(r)) => (s, r),
            _ => {
                w.push(format!(
                    "test case {ctx}: request {}/{}/{} not found; skipped",
                    case.service, case.operation, case.request
                ));
                return None;
            }
        };
        let env = case.environment.as_deref().or(opts.test_environment.as_deref());
        let vars = VarMap {
            project: self,
            env,
            request: Some(&request),
            props,
        };
        let call = self.soapui_call(svc, &request, env, props, w, &ctx);
        let mut assertions = String::new();
        if let Some(script) = extract_groovy(&request.settings.extract, &vars) {
            assertions.push_str(&assertion_xml(
                ids,
                "GroovyScriptAssertion",
                "ServiceTools: take values",
                Some(&format!("<scriptText>{}</scriptText>", cdata(&script))),
            ));
        }
        assertions.push_str(&case_assertions(&case.assert, &vars, ids));

        let mut out = format!(
            "<con:testCase id=\"{}\" failOnError=\"true\" failTestCaseOnErrors=\"true\" keepSession=\"false\" maxResults=\"0\" name=\"{}\" searchProperties=\"true\"{}><con:settings/>",
            ids.next(),
            esc(&case.name),
            if case.disabled { " disabled=\"true\"" } else { "" }
        );
        out.push_str(&format!(
            "<con:testStep type=\"request\" name=\"{}\" id=\"{}\"><con:settings/><con:config xsi:type=\"con:RequestStep\"><con:interface>{}</con:interface><con:operation>{}</con:operation><con:request name=\"{}\" id=\"{}\">",
            esc(&case.name),
            ids.next(),
            esc(&svc.file.name),
            esc(&case.operation),
            esc(&case.name),
            ids.next()
        ));
        write_call_content(&mut out, &call, &assertions);
        out.push_str("</con:request></con:config></con:testStep><con:properties/></con:testCase>\n");
        Some(out)
    }
}
