use serde::{Deserialize, Serialize};

pub const SOAP11_ENV_NS: &str = "http://schemas.xmlsoap.org/soap/envelope/";
pub const SOAP12_ENV_NS: &str = "http://www.w3.org/2003/05/soap-envelope";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SoapVersion {
    #[default]
    #[serde(rename = "1.1")]
    Soap11,
    #[serde(rename = "1.2")]
    Soap12,
}

impl SoapVersion {
    pub fn envelope_ns(self) -> &'static str {
        match self {
            SoapVersion::Soap11 => SOAP11_ENV_NS,
            SoapVersion::Soap12 => SOAP12_ENV_NS,
        }
    }

    /// HTTP headers required to send a request with the given SOAPAction.
    pub fn http_headers(self, soap_action: &str) -> Vec<(String, String)> {
        match self {
            SoapVersion::Soap11 => vec![
                ("Content-Type".into(), "text/xml;charset=UTF-8".into()),
                ("SOAPAction".into(), format!("\"{soap_action}\"")),
            ],
            SoapVersion::Soap12 => {
                let mut ct = String::from("application/soap+xml;charset=UTF-8");
                if !soap_action.is_empty() {
                    ct.push_str(&format!(";action=\"{soap_action}\""));
                }
                vec![("Content-Type".into(), ct)]
            }
        }
    }
}
