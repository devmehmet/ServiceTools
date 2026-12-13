//! Prints request snippets for manual testing: `cargo run -p project-store --example snippet -- <url> <curl-bash|power-shell>`
use project_store::snippet::{render, SnippetFormat};
use project_store::PreparedRequest;

fn main() {
    let mut a = std::env::args().skip(1);
    let url = a.next().expect("url");
    let format = match a.next().as_deref() {
        Some("power-shell") => SnippetFormat::PowerShell,
        _ => SnippetFormat::CurlBash,
    };
    let req = PreparedRequest {
        url,
        headers: vec![
            ("Content-Type".into(), "text/xml;charset=UTF-8".into()),
            ("SOAPAction".into(), "\"urn:Add\"".into()),
            ("X-Name".into(), "O'Brien".into()),
        ],
        body: "<a attr=\"v\">it's ğüş</a>\nEOF\n".into(),
        timeout_ms: Some(5000),
        warnings: vec![],
    };
    print!("{}", render(&req, format));
}
