//! In-memory HTTP traffic log (SOAP calls and WSDL downloads), optionally
//! mirrored to a daily text file with secrets masked.

use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::time::SystemTime;

use serde::Serialize;

const MAX_ENTRIES: usize = 500;
/// Bodies larger than this are truncated in the log (the tab still shows the full response).
const MAX_BODY: usize = 1024 * 1024;

#[derive(Clone, Debug, Serialize, Default, PartialEq)]
pub struct LogEntry {
    pub id: u64,
    pub time: String,
    /// "soap" or "wsdl".
    pub kind: String,
    pub service: Option<String>,
    pub operation: Option<String>,
    pub request: Option<String>,
    pub environment: Option<String>,
    pub method: String,
    pub url: String,
    pub request_headers: Vec<(String, String)>,
    pub request_body: String,
    pub status: u16,
    pub status_text: String,
    pub response_headers: Vec<(String, String)>,
    pub response_body: String,
    pub elapsed_ms: u64,
    pub size: usize,
    pub error: Option<String>,
    pub cancelled: bool,
    pub soap_fault: bool,
    pub truncated: bool,
}

pub struct TrafficLog {
    entries: VecDeque<LogEntry>,
    next_id: u64,
    pub dir: PathBuf,
}

fn truncate(s: &mut String) -> bool {
    if s.len() <= MAX_BODY {
        return false;
    }
    let mut cut = MAX_BODY;
    while !s.is_char_boundary(cut) {
        cut -= 1;
    }
    s.truncate(cut);
    s.push_str("\n… [truncated]");
    true
}

impl TrafficLog {
    pub fn new(dir: PathBuf) -> TrafficLog {
        TrafficLog {
            entries: VecDeque::new(),
            next_id: 1,
            dir,
        }
    }

    /// Store an entry (assigning id/time) and return the stored copy.
    pub fn push(&mut self, mut e: LogEntry, to_file: bool) -> LogEntry {
        e.id = self.next_id;
        self.next_id += 1;
        e.time = soap_core::wssec::format_utc(SystemTime::now());
        e.truncated = truncate(&mut e.request_body) | truncate(&mut e.response_body);
        if to_file {
            // Logging must never break a request.
            let _ = self.append_to_file(&e);
        }
        self.entries.push_back(e.clone());
        while self.entries.len() > MAX_ENTRIES {
            self.entries.pop_front();
        }
        e
    }

    pub fn get(&self, id: u64) -> Option<&LogEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn list(&self) -> Vec<LogEntry> {
        self.entries.iter().cloned().collect()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn file_for_today(&self) -> PathBuf {
        let day = soap_core::wssec::format_utc(SystemTime::now())[..10].to_string();
        self.dir.join(format!("http-{day}.log"))
    }

    fn append_to_file(&self, e: &LogEntry) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(self.file_for_today())?;
        f.write_all(format_entry(e).as_bytes())
    }
}

/// Hide credentials before anything is written to disk.
pub fn mask_secrets_in_headers(headers: &[(String, String)]) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(k, v)| {
            if k.eq_ignore_ascii_case("authorization") || k.eq_ignore_ascii_case("proxy-authorization") {
                let scheme = v.split_whitespace().next().unwrap_or("");
                (k.clone(), format!("{scheme} ***"))
            } else {
                (k.clone(), v.clone())
            }
        })
        .collect()
}

/// Mask the content of `<...:Password ...>secret</...:Password>` elements.
pub fn mask_passwords_in_body(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    loop {
        // Find an opening tag whose local name is Password.
        let Some(pos) = find_password_open(rest) else {
            out.push_str(rest);
            break;
        };
        let Some(gt) = rest[pos..].find('>') else {
            out.push_str(rest);
            break;
        };
        let open_end = pos + gt + 1;
        if rest[..open_end].ends_with("/>") {
            out.push_str(&rest[..open_end]);
            rest = &rest[open_end..];
            continue;
        }
        let Some(close) = rest[open_end..].find("</") else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..open_end]);
        out.push_str("***");
        rest = &rest[open_end + close..];
    }
    out
}

fn find_password_open(s: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(i) = s[from..].find('<') {
        let start = from + i;
        let tag = &s[start + 1..];
        let name_end = tag.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(tag.len());
        let name = &tag[..name_end];
        let local = name.rsplit(':').next().unwrap_or(name);
        if !name.starts_with('/') && local == "Password" {
            return Some(start);
        }
        from = start + 1;
    }
    None
}

pub fn format_entry(e: &LogEntry) -> String {
    let mut s = String::new();
    let target = match (&e.service, &e.operation, &e.request) {
        (Some(sv), Some(op), Some(r)) => format!("{sv}/{op}/{r}"),
        _ => String::new(),
    };
    let env = e.environment.as_deref().map(|x| format!("  [env: {x}]")).unwrap_or_default();
    s.push_str(&format!(
        "==== {}  #{}  {}  {}{}\n",
        e.time,
        e.id,
        e.kind.to_uppercase(),
        target,
        env
    ));
    s.push_str(&format!("--> {} {}\n", e.method, e.url));
    for (k, v) in mask_secrets_in_headers(&e.request_headers) {
        s.push_str(&format!("{k}: {v}\n"));
    }
    if !e.request_body.is_empty() {
        s.push('\n');
        s.push_str(&mask_passwords_in_body(&e.request_body));
        s.push('\n');
    }
    if let Some(err) = &e.error {
        s.push_str(&format!("<-- ERROR after {} ms: {err}\n", e.elapsed_ms));
    } else if e.cancelled {
        s.push_str("<-- CANCELLED\n");
    } else {
        s.push_str(&format!("<-- {} {} ({} ms, {} B)\n", e.status, e.status_text, e.elapsed_ms, e.size));
        for (k, v) in &e.response_headers {
            s.push_str(&format!("{k}: {v}\n"));
        }
        if !e.response_body.is_empty() {
            s.push('\n');
            s.push_str(&e.response_body);
            s.push('\n');
        }
    }
    s.push('\n');
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_passwords_and_auth_headers() {
        let body = r#"<wsse:UsernameToken><wsse:Username>bob</wsse:Username><wsse:Password Type="x#PasswordText">s3cret</wsse:Password></wsse:UsernameToken><Password/><a:Password>p2</a:Password><PasswordHint>keep</PasswordHint>"#;
        let masked = mask_passwords_in_body(body);
        assert!(!masked.contains("s3cret") && !masked.contains("p2"), "{masked}");
        assert!(masked.contains(r#"<wsse:Password Type="x#PasswordText">***</wsse:Password>"#));
        assert!(masked.contains("<PasswordHint>keep</PasswordHint>"));
        assert!(masked.contains("<Password/>"));

        let h = mask_secrets_in_headers(&[("Authorization".into(), "Basic dTpw".into()), ("X".into(), "y".into())]);
        assert_eq!(
            h,
            vec![
                ("Authorization".to_string(), "Basic ***".to_string()),
                ("X".to_string(), "y".to_string())
            ]
        );
    }

    #[test]
    fn ring_buffer_ids_and_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = TrafficLog::new(dir.path().to_path_buf());
        for _ in 0..(MAX_ENTRIES + 5) {
            log.push(
                LogEntry {
                    kind: "soap".into(),
                    method: "POST".into(),
                    url: "http://x".into(),
                    ..Default::default()
                },
                false,
            );
        }
        let list = log.list();
        assert_eq!(list.len(), MAX_ENTRIES);
        assert_eq!(list[0].id, 6);
        assert!(!log.file_for_today().exists());

        let e = log.push(
            LogEntry {
                kind: "soap".into(),
                method: "POST".into(),
                url: "http://x".into(),
                request_headers: vec![("Authorization".into(), "Basic abc".into())],
                request_body: "<Password>pw</Password>".into(),
                status: 200,
                status_text: "OK".into(),
                response_body: "<ok/>".into(),
                ..Default::default()
            },
            true,
        );
        let text = std::fs::read_to_string(log.file_for_today()).unwrap();
        assert!(text.contains(&format!("#{}", e.id)));
        assert!(text.contains("Authorization: Basic ***"));
        assert!(text.contains("<Password>***</Password>"));
        assert!(text.contains("<-- 200 OK"));
        assert!(!text.contains("pw<") && !text.contains("abc"));
    }
}
