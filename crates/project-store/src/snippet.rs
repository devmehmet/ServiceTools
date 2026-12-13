//! Turn a prepared request into a command line that reproduces it outside the app.

use serde::Deserialize;

use crate::prepare::PreparedRequest;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SnippetFormat {
    /// `curl` for bash/zsh (Linux, macOS, Git Bash, WSL). The body is passed via heredoc.
    CurlBash,
    /// PowerShell `Invoke-WebRequest` (Windows PowerShell 5.1 and PowerShell 7).
    PowerShell,
}

/// Quote for POSIX shells: `'…'` with `'` written as `'\''`.
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Quote for PowerShell single-quoted strings: `'` is doubled.
fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// A heredoc delimiter that does not occur as a line of `body`.
fn delimiter(body: &str) -> String {
    let mut d = "EOF".to_string();
    while body.lines().any(|l| l.trim_end() == d) {
        d.push('_');
    }
    d
}

pub fn render(req: &PreparedRequest, format: SnippetFormat) -> String {
    match format {
        SnippetFormat::CurlBash => {
            let mut s = format!("curl -sS -X POST {}", sh_quote(&req.url));
            for (k, v) in &req.headers {
                s.push_str(&format!(" \\\n  -H {}", sh_quote(&format!("{k}: {v}"))));
            }
            if let Some(ms) = req.timeout_ms {
                s.push_str(&format!(" \\\n  --max-time {}", ms.div_ceil(1000)));
            }
            let d = delimiter(&req.body);
            s.push_str(&format!(
                " \\\n  --data-binary @- <<'{d}'\n{}\n{d}\n",
                req.body.trim_end_matches('\n')
            ));
            s
        }
        SnippetFormat::PowerShell => {
            // Content-Type must use -ContentType in Windows PowerShell 5.1.
            let content_type = req
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
                .map(|(_, v)| v.as_str());
            let others: Vec<&(String, String)> = req
                .headers
                .iter()
                .filter(|(k, _)| !k.eq_ignore_ascii_case("content-type"))
                .collect();
            let body = req.body.trim_end_matches('\n');
            // A single-quoted here-string ends at a line starting with '@.
            let body = body
                .lines()
                .map(|l| if l.starts_with("'@") { format!(" {l}") } else { l.to_string() })
                .collect::<Vec<_>>()
                .join("\n");
            let mut s = format!("$body = @'\n{body}\n'@\n");
            s.push_str("$headers = @{\n");
            for (k, v) in others {
                s.push_str(&format!("  {} = {}\n", ps_quote(k), ps_quote(v)));
            }
            s.push_str("}\n");
            s.push_str(&format!(
                "Invoke-WebRequest -UseBasicParsing -Method Post -Uri {} `\n",
                ps_quote(&req.url)
            ));
            if let Some(ct) = content_type {
                s.push_str(&format!("  -ContentType {} `\n", ps_quote(ct)));
            }
            if let Some(ms) = req.timeout_ms {
                s.push_str(&format!("  -TimeoutSec {} `\n", ms.div_ceil(1000)));
            }
            s.push_str(
                "  -Headers $headers -Body ([System.Text.Encoding]::UTF8.GetBytes($body)) |\n  Select-Object -ExpandProperty Content\n",
            );
            s
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> PreparedRequest {
        PreparedRequest {
            url: "https://h/ws?a=1&b='x'".into(),
            headers: vec![
                ("Content-Type".into(), "text/xml;charset=UTF-8".into()),
                ("SOAPAction".into(), "\"urn:Add\"".into()),
                ("X-Name".into(), "O'Brien".into()),
            ],
            body: "<a attr=\"v\">it's</a>\nEOF\n".into(),
            timeout_ms: Some(1500),
            warnings: vec![],
        }
    }

    #[test]
    fn curl_bash() {
        let s = render(&req(), SnippetFormat::CurlBash);
        assert_eq!(
            s,
            "curl -sS -X POST 'https://h/ws?a=1&b='\\''x'\\''' \\\n  -H 'Content-Type: text/xml;charset=UTF-8' \\\n  -H 'SOAPAction: \"urn:Add\"' \\\n  -H 'X-Name: O'\\''Brien' \\\n  --max-time 2 \\\n  --data-binary @- <<'EOF_'\n<a attr=\"v\">it's</a>\nEOF\nEOF_\n"
        );
    }

    #[test]
    fn powershell() {
        let s = render(&req(), SnippetFormat::PowerShell);
        assert!(s.starts_with("$body = @'\n<a attr=\"v\">it's</a>\nEOF\n'@\n"), "{s}");
        assert!(s.contains("  'SOAPAction' = '\"urn:Add\"'\n"));
        assert!(s.contains("  'X-Name' = 'O''Brien'\n"));
        assert!(!s.contains("'Content-Type' ="));
        assert!(s.contains("-ContentType 'text/xml;charset=UTF-8'"));
        assert!(s.contains("-Uri 'https://h/ws?a=1&b=''x'''"));
        assert!(s.contains("-TimeoutSec 2"));
    }
}
