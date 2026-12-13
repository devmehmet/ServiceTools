//! HTTP: sending prepared SOAP requests and fetching WSDL documents.

use std::time::{Duration, Instant};

use project_store::PreparedRequest;
use serde::Serialize;
use soap_core::{Error as SoapError, Fetcher, FileFetcher};

use crate::settings::AppSettings;
use crate::traffic::LogEntry;

#[derive(Clone, Debug, Serialize, Default)]
pub struct SendResult {
    pub url: String,
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    /// Pretty-printed body when it is XML.
    pub pretty: Option<String>,
    pub elapsed_ms: u64,
    pub size: usize,
    pub request_headers: Vec<(String, String)>,
    pub request_body: String,
    pub warnings: Vec<String>,
    pub soap_fault: bool,
    /// Transport error (connection refused, timeout…); status is 0 then.
    pub error: Option<String>,
    pub cancelled: bool,
    /// Values taken into session variables after this response.
    pub extracted: Vec<project_store::extract::ExtractResult>,
}

pub fn async_client(settings: &AppSettings) -> Result<reqwest::Client, String> {
    let mut b = reqwest::Client::builder()
        .danger_accept_invalid_certs(settings.accept_invalid_certs)
        .user_agent(concat!("ServiceTools/", env!("CARGO_PKG_VERSION")));
    if !settings.proxy.trim().is_empty() {
        b = b.proxy(reqwest::Proxy::all(settings.proxy.trim()).map_err(|e| e.to_string())?);
    }
    b.build().map_err(|e| e.to_string())
}

fn is_fault(body: &str) -> bool {
    roxmltree::Document::parse(body).is_ok_and(|d| {
        d.descendants()
            .any(|n| n.is_element() && n.tag_name().name() == "Fault" && n.parent_element().is_some_and(|p| p.tag_name().name() == "Body"))
    })
}

pub async fn send(client: &reqwest::Client, prepared: PreparedRequest, default_timeout_ms: u64) -> SendResult {
    let mut result = SendResult {
        url: prepared.url.clone(),
        request_headers: prepared.headers.clone(),
        request_body: prepared.body.clone(),
        warnings: prepared.warnings.clone(),
        ..Default::default()
    };
    let timeout = Duration::from_millis(prepared.timeout_ms.unwrap_or(default_timeout_ms).max(1));
    let mut req = client.post(&prepared.url).timeout(timeout).body(prepared.body.into_bytes());
    for (k, v) in &prepared.headers {
        req = req.header(k, v);
    }
    let start = Instant::now();
    let response = req.send().await;
    match response {
        Ok(resp) => {
            result.status = resp.status().as_u16();
            result.status_text = resp.status().canonical_reason().unwrap_or("").to_string();
            result.headers = resp
                .headers()
                .iter()
                .map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned()))
                .collect();
            match resp.text().await {
                Ok(body) => {
                    result.size = body.len();
                    let trimmed = body.trim_start();
                    if trimmed.starts_with('<') {
                        result.pretty = Some(soap_core::pretty::pretty_print(&body, "   "));
                        result.soap_fault = is_fault(&body);
                    }
                    result.body = body;
                }
                Err(e) => result.error = Some(describe(&e)),
            }
        }
        Err(e) => result.error = Some(describe(&e)),
    }
    result.elapsed_ms = start.elapsed().as_millis() as u64;
    result
}

fn describe(e: &reqwest::Error) -> String {
    use std::error::Error;
    let mut msg = if e.is_timeout() { "Timeout".to_string() } else { e.to_string() };
    let mut src = e.source();
    while let Some(s) = src {
        msg.push_str(": ");
        msg.push_str(&s.to_string());
        src = s.source();
    }
    msg
}

/// Fetches WSDL/XSD over HTTP(S) or from disk. Used on a blocking thread.
pub struct HttpFetcher {
    client: reqwest::blocking::Client,
    /// Every HTTP download, for the traffic log.
    pub records: std::sync::Mutex<Vec<LogEntry>>,
}

impl HttpFetcher {
    pub fn new(settings: &AppSettings) -> Result<HttpFetcher, String> {
        let mut b = reqwest::blocking::Client::builder()
            .danger_accept_invalid_certs(settings.accept_invalid_certs)
            .timeout(Duration::from_millis(settings.timeout_ms.max(1000)))
            .user_agent(concat!("ServiceTools/", env!("CARGO_PKG_VERSION")));
        if !settings.proxy.trim().is_empty() {
            b = b.proxy(reqwest::Proxy::all(settings.proxy.trim()).map_err(|e| e.to_string())?);
        }
        Ok(HttpFetcher {
            client: b.build().map_err(|e| e.to_string())?,
            records: Default::default(),
        })
    }

    pub fn take_records(&self) -> Vec<LogEntry> {
        std::mem::take(&mut *self.records.lock().unwrap_or_else(|p| p.into_inner()))
    }
}

impl Fetcher for HttpFetcher {
    fn fetch(&self, location: &str) -> soap_core::Result<String> {
        if location.starts_with("file:") {
            return FileFetcher.fetch(location);
        }
        let err = |message: String| SoapError::Fetch {
            location: location.to_string(),
            message,
        };
        let mut entry = LogEntry {
            kind: "wsdl".into(),
            method: "GET".into(),
            url: location.to_string(),
            ..Default::default()
        };
        let start = Instant::now();
        let outcome = (|| {
            let resp = self.client.get(location).send().map_err(|e| describe(&e))?;
            entry.status = resp.status().as_u16();
            entry.status_text = resp.status().canonical_reason().unwrap_or("").to_string();
            entry.response_headers = resp
                .headers()
                .iter()
                .map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned()))
                .collect();
            let ok = resp.status().is_success();
            let bytes = resp.bytes().map_err(|e| describe(&e))?;
            let text = soap_core::loader::decode_text(&bytes);
            entry.size = bytes.len();
            entry.response_body = text.clone();
            if ok {
                Ok(text)
            } else {
                Err(format!("HTTP {}", entry.status))
            }
        })();
        entry.elapsed_ms = start.elapsed().as_millis() as u64;
        if let Err(e) = &outcome {
            if entry.status == 0 {
                entry.error = Some(e.clone());
            }
        }
        self.records.lock().unwrap_or_else(|p| p.into_inner()).push(entry);
        outcome.map_err(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// Minimal HTTP server: answers one request with `status`/`body`, returns the raw request.
    async fn serve_once(status: &'static str, body: &'static str) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/ws", listener.local_addr().unwrap());
        let handle = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = sock.read(&mut chunk).await.unwrap();
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf).to_string();
                if let Some(idx) = text.find("\r\n\r\n") {
                    let len = text[..idx]
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if buf.len() >= idx + 4 + len {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: text/xml; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
            String::from_utf8_lossy(&buf).to_string()
        });
        (url, handle)
    }

    fn fixture_project() -> (tempfile::TempDir, project_store::Project) {
        let wsdl = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../crates/soap-core/tests/fixtures/calculator.wsdl");
        let dir = tempfile::tempdir().unwrap();
        let mut p = project_store::Project::create(dir.path(), "T").unwrap();
        p.add_wsdl(&wsdl.display().to_string(), &FileFetcher).unwrap();
        (dir, p)
    }

    #[tokio::test]
    async fn end_to_end_send_with_environment_and_basic_auth() {
        let (url, server) = serve_once(
            "200 OK",
            r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body><AddResponse xmlns="http://tempuri.org/"><AddResult>8</AddResult></AddResponse></soap:Body></soap:Envelope>"#,
        )
        .await;
        let (_dir, mut p) = fixture_project();
        p.file.environments.push(project_store::Environment {
            name: "LOCAL".into(),
            variables: [("a".to_string(), "5".to_string())].into(),
            endpoints: [("CalculatorSoap".to_string(), url.clone())].into(),
        });
        let mut req = p.request("CalculatorSoap", "Add", "Request 1").unwrap().clone();
        req.body = req
            .body
            .replace("<tem:intA>?</tem:intA>", "<tem:intA>${a}</tem:intA>")
            .replace("<tem:intB>?</tem:intB>", "<tem:intB>3</tem:intB>");
        req.settings.auth = project_store::AuthSetting::Custom(project_store::AuthConfig {
            basic: Some(project_store::BasicAuth {
                username: "u".into(),
                password: "p".into(),
            }),
            ..Default::default()
        });
        let prepared = p.prepare("CalculatorSoap", "Add", Some("LOCAL"), &req).unwrap();

        let client = async_client(&AppSettings::default()).unwrap();
        let result = send(&client, prepared, 5_000).await;
        let raw = server.await.unwrap();

        assert_eq!(result.error, None);
        assert_eq!(result.status, 200);
        assert!(!result.soap_fault);
        assert!(
            result.pretty.as_deref().unwrap().contains("\n         <AddResult>8</AddResult>"),
            "{:?}",
            result.pretty
        );
        let lower = raw.to_ascii_lowercase();
        assert!(raw.starts_with("POST /ws HTTP/1.1"));
        assert!(lower.contains("soapaction: \"http://tempuri.org/add\""), "{raw}");
        assert!(lower.contains("content-type: text/xml;charset=utf-8"));
        assert!(raw.contains("Basic dTpw"), "{raw}"); // base64("u:p")
        assert!(raw.contains("<tem:intA>5</tem:intA>"));
    }

    #[tokio::test]
    async fn detects_soap_fault_and_transport_errors() {
        let (url, server) = serve_once(
            "500 Internal Server Error",
            r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><s:Fault><faultcode>s:Client</faultcode><faultstring>bad</faultstring></s:Fault></s:Body></s:Envelope>"#,
        )
        .await;
        let client = async_client(&AppSettings::default()).unwrap();
        let prepared = PreparedRequest {
            url,
            headers: vec![],
            body: "<x/>".into(),
            timeout_ms: None,
            warnings: vec![],
        };
        let r = send(&client, prepared, 5_000).await;
        server.await.unwrap();
        assert_eq!(r.status, 500);
        assert!(r.soap_fault);

        // Nothing listens on this port.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = format!("http://{}/", listener.local_addr().unwrap());
        drop(listener);
        let prepared = PreparedRequest {
            url: dead,
            headers: vec![],
            body: String::new(),
            timeout_ms: Some(2_000),
            warnings: vec![],
        };
        let r = send(&client, prepared, 5_000).await;
        assert_eq!(r.status, 0);
        assert!(r.error.is_some());
    }

    #[tokio::test]
    async fn test_case_passes_and_fails_against_a_real_response() {
        use project_store::testing::{evaluate_case, Assertion, Exchange, Op};
        let assertion = Assertion::All {
            items: vec![
                Assertion::Status {
                    op: Op::Eq,
                    value: "200".into(),
                },
                Assertion::Element {
                    path: "AddResponse/AddResult".into(),
                    op: Op::Eq,
                    value: "36".into(),
                },
            ],
        };
        for (answer, expect_pass) in [("36", true), ("35", false)] {
            let body: &'static str = Box::leak(
                format!(r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body><AddResponse xmlns="http://tempuri.org/"><AddResult>{answer}</AddResult></AddResponse></soap:Body></soap:Envelope>"#)
                    .into_boxed_str(),
            );
            let (url, server) = serve_once("200 OK", body).await;
            let client = async_client(&AppSettings::default()).unwrap();
            let prepared = PreparedRequest {
                url,
                headers: vec![],
                body: "<x/>".into(),
                timeout_ms: None,
                warnings: vec![],
            };
            let r = send(&client, prepared, 5_000).await;
            server.await.unwrap();
            let ex = Exchange {
                status: r.status,
                headers: &r.headers,
                body: &r.body,
                elapsed_ms: r.elapsed_ms,
                transport_error: r.error.as_deref(),
            };
            let result = evaluate_case(&assertion, &ex);
            assert_eq!(result.passed, expect_pass, "answer {answer}");
            assert_eq!(result.children[1].actual.as_deref(), Some(answer));
        }
    }
}
