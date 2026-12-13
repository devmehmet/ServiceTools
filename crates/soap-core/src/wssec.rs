//! WS-Security UsernameToken / Timestamp header generation and injection.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::error::{Error, Result};
use crate::xml_escape;

pub const WSSE_NS: &str = "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-secext-1.0.xsd";
pub const WSU_NS: &str = "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-utility-1.0.xsd";
const PW_TEXT: &str = "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-username-token-profile-1.0#PasswordText";
const PW_DIGEST: &str = "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-username-token-profile-1.0#PasswordDigest";
const B64: &str = "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-soap-message-security-1.0#Base64Binary";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PasswordType {
    #[default]
    Text,
    Digest,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WsSecurity {
    pub username: Option<String>,
    pub password: Option<String>,
    pub password_type: PasswordType,
    pub add_nonce: bool,
    pub add_created: bool,
    /// Adds a wsu:Timestamp valid for this many seconds.
    pub timestamp_ttl: Option<u32>,
    pub must_understand: bool,
}

/// Format as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
pub fn format_utc(t: SystemTime) -> String {
    let d = t.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs() as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60,
        d.subsec_millis()
    )
}

pub fn password_digest(nonce: &[u8], created: &str, password: &str) -> String {
    let mut h = Sha1::new();
    h.update(nonce);
    h.update(created.as_bytes());
    h.update(password.as_bytes());
    base64::engine::general_purpose::STANDARD.encode(h.finalize())
}

impl WsSecurity {
    pub fn is_enabled(&self) -> bool {
        self.username.as_deref().is_some_and(|u| !u.is_empty()) || self.timestamp_ttl.is_some()
    }

    /// Build the `wsse:Security` element. `nonce` is generated when `None`.
    pub fn build_header(&self, now: SystemTime, nonce: Option<[u8; 16]>) -> String {
        let created = format_utc(now);
        let mu = if self.must_understand {
            " soapenv:mustUnderstand=\"1\""
        } else {
            ""
        };
        let mut s = format!("<wsse:Security{mu} xmlns:wsse=\"{WSSE_NS}\" xmlns:wsu=\"{WSU_NS}\">");
        if let Some(ttl) = self.timestamp_ttl {
            let expires = format_utc(now + Duration::from_secs(ttl as u64));
            s.push_str(&format!(
                "<wsu:Timestamp wsu:Id=\"TS-1\"><wsu:Created>{created}</wsu:Created><wsu:Expires>{expires}</wsu:Expires></wsu:Timestamp>"
            ));
        }
        if let Some(user) = self.username.as_deref().filter(|u| !u.is_empty()) {
            let password = self.password.as_deref().unwrap_or("");
            let nonce = nonce.unwrap_or_else(|| {
                let mut b = [0u8; 16];
                let _ = getrandom::getrandom(&mut b);
                b
            });
            let digest = self.password_type == PasswordType::Digest;
            s.push_str(&format!(
                "<wsse:UsernameToken wsu:Id=\"UsernameToken-1\"><wsse:Username>{}</wsse:Username>",
                xml_escape(user)
            ));
            let pw_value = if digest {
                password_digest(&nonce, &created, password)
            } else {
                xml_escape(password)
            };
            let pw_type = if digest { PW_DIGEST } else { PW_TEXT };
            s.push_str(&format!("<wsse:Password Type=\"{pw_type}\">{pw_value}</wsse:Password>"));
            if digest || self.add_nonce {
                let n = base64::engine::general_purpose::STANDARD.encode(nonce);
                s.push_str(&format!("<wsse:Nonce EncodingType=\"{B64}\">{n}</wsse:Nonce>"));
            }
            if digest || self.add_created {
                s.push_str(&format!("<wsu:Created>{created}</wsu:Created>"));
            }
            s.push_str("</wsse:UsernameToken>");
        }
        s.push_str("</wsse:Security>");
        s
    }
}

fn raw_tag_name(text: &str, start: usize) -> &str {
    let rest = &text[start + 1..];
    let end = rest.find(|c: char| c.is_whitespace() || c == '/' || c == '>').unwrap_or(rest.len());
    &rest[..end]
}

/// Insert `xml` as the first child of the SOAP Header, creating the Header if needed.
/// The `soapenv` prefix inside `xml` is rewritten to the envelope's actual prefix.
pub fn inject_header(envelope: &str, xml: &str) -> Result<String> {
    let doc = crate::parse_xml("request", envelope)?;
    let root = doc.root_element();
    if root.tag_name().name() != "Envelope" {
        return Err(Error::Other("request is not a SOAP Envelope".into()));
    }
    let env_tag = raw_tag_name(envelope, root.range().start);
    let prefix = env_tag.split_once(':').map(|(p, _)| p);
    let xml = match prefix {
        Some(p) if p != "soapenv" => xml.replace("soapenv:", &format!("{p}:")),
        Some(_) => xml.to_string(),
        None => xml.replace(" soapenv:mustUnderstand", " mustUnderstand"),
    };
    let header_tag = match prefix {
        Some(p) => format!("{p}:Header"),
        None => "Header".to_string(),
    };
    let mut out = envelope.to_string();
    let header = root.children().find(|c| c.is_element() && c.tag_name().name() == "Header");
    match header {
        Some(h) => match h.first_child() {
            Some(first) => out.insert_str(first.range().start, &xml),
            None => {
                let tag = raw_tag_name(envelope, h.range().start).to_string();
                out.replace_range(h.range(), &format!("<{tag}>{xml}</{tag}>"));
            }
        },
        None => {
            let body = root
                .children()
                .find(|c| c.is_element())
                .ok_or_else(|| Error::Other("SOAP Envelope has no Body".into()))?;
            out.insert_str(body.range().start, &format!("<{header_tag}>{xml}</{header_tag}>"));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_format() {
        let t = UNIX_EPOCH + Duration::from_millis(1_700_000_000_123);
        assert_eq!(format_utc(t), "2023-11-14T22:13:20.123Z");
        assert_eq!(format_utc(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
    }

    #[test]
    fn digest_matches_reference() {
        // Reference value computed with: printf '%s%s%s' <nonce bytes> <created> <password> | openssl sha1 -binary | base64
        let nonce = [1u8, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        let d = password_digest(&nonce, "2023-11-14T22:13:20.123Z", "secret");
        assert_eq!(d, include_str!("../tests/fixtures/digest.txt").trim());
    }

    #[test]
    fn injects_into_existing_and_missing_header() {
        let env = r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Header/><soap:Body><a/></soap:Body></soap:Envelope>"#;
        let out = inject_header(env, "<X soapenv:mustUnderstand=\"1\"/>").unwrap();
        assert_eq!(
            out,
            r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Header><X soap:mustUnderstand="1"/></soap:Header><soap:Body><a/></soap:Body></soap:Envelope>"#
        );

        let env = r#"<s:Envelope xmlns:s="http://www.w3.org/2003/05/soap-envelope"><s:Body/></s:Envelope>"#;
        let out = inject_header(env, "<X/>").unwrap();
        assert_eq!(
            out,
            r#"<s:Envelope xmlns:s="http://www.w3.org/2003/05/soap-envelope"><s:Header><X/></s:Header><s:Body/></s:Envelope>"#
        );

        let env = "<e:Envelope xmlns:e=\"x\"><e:Header>\n<Y/></e:Header><e:Body/></e:Envelope>";
        let out = inject_header(env, "<X/>").unwrap();
        assert_eq!(
            out,
            "<e:Envelope xmlns:e=\"x\"><e:Header><X/>\n<Y/></e:Header><e:Body/></e:Envelope>"
        );
    }

    #[test]
    fn digest_header_contains_nonce_and_created() {
        let ws = WsSecurity {
            username: Some("bob".into()),
            password: Some("pw".into()),
            password_type: PasswordType::Digest,
            timestamp_ttl: Some(60),
            ..Default::default()
        };
        let h = ws.build_header(UNIX_EPOCH, Some([0; 16]));
        assert!(h.contains("<wsse:Username>bob</wsse:Username>"));
        assert!(h.contains("#PasswordDigest"));
        assert!(h.contains("<wsse:Nonce"));
        assert!(h.contains("<wsu:Expires>1970-01-01T00:01:00.000Z</wsu:Expires>"));
    }
}
