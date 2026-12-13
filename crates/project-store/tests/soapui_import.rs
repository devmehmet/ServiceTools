use std::path::PathBuf;

use project_store::*;
use soap_core::wssec::PasswordType;

fn fixture() -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/Calc-soapui-project.xml");
    std::fs::read_to_string(p).unwrap()
}

#[test]
fn imports_soapui_project() {
    let dir = tempfile::tempdir().unwrap();
    let (p, report) = import_soapui(&fixture(), dir.path()).unwrap();

    assert_eq!(p.file.name, "Calc");
    assert_eq!(report.services, 1, "{:?}", report.warnings);
    assert_eq!(report.requests, 2);
    assert_eq!(report.variables, 2);
    assert_eq!(p.file.variables.get("tenant").map(String::as_str), Some("acme"));

    let svc = p.service("CalculatorSoap").unwrap();
    assert_eq!(svc.file.binding, "CalculatorSoap");
    assert_eq!(svc.file.namespace, "http://tempuri.org/");
    assert_eq!(svc.file.endpoints, vec!["http://www.dneonline.com/calculator.asmx"]);
    let ops: Vec<_> = svc.operations.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(ops, vec!["Add", "Subtract"]);
    assert_eq!(svc.operations[0].soap_action, "http://tempuri.org/Add");

    // Request 1: headers, Basic auth, property expansion converted.
    let r1 = p.request("CalculatorSoap", "Add", "Request 1").unwrap();
    assert!(r1.body.contains("<tem:intA>${a}</tem:intA>"), "{}", r1.body);
    assert_eq!(r1.settings.endpoint, None, "same as the interface endpoint");
    let headers: Vec<_> = r1.settings.headers.iter().map(|h| (h.name.as_str(), h.value.as_str())).collect();
    assert_eq!(headers, vec![("X-Client", "soapui"), ("X-Tenant", "${tenant}")]);
    match &r1.settings.auth {
        AuthSetting::Custom(c) => {
            assert_eq!(c.basic.as_ref().unwrap().username, "alice");
            assert!(c.ws_security.is_none());
        }
        other => panic!("unexpected auth {other:?}"),
    }

    // "Secure/Add" is renamed (slash), has its own endpoint and WS-Security digest.
    let r2 = p.request("CalculatorSoap", "Add", "Secure_Add").unwrap();
    assert_eq!(r2.settings.endpoint.as_deref(), Some("https://staging.example.com/calculator.asmx"));
    match &r2.settings.auth {
        AuthSetting::Custom(c) => {
            let ws = c.ws_security.as_ref().unwrap();
            assert_eq!(ws.username.as_deref(), Some("bob"));
            assert_eq!(ws.password_type, PasswordType::Digest);
            assert!(c.basic.is_none());
        }
        other => panic!("unexpected auth {other:?}"),
    }

    let joined = report.warnings.join("\n");
    assert!(joined.contains("renamed to 'Secure_Add'"), "{joined}");
    assert!(joined.contains("1 test suite(s) skipped"), "{joined}");
    assert!(joined.contains("SoapUI-specific property expansions"), "{joined}");

    // The embedded WSDL is usable for sample generation, and everything survives a reopen.
    let sample = p.sample_request("CalculatorSoap", "Subtract", &Default::default()).unwrap();
    assert!(sample.contains("<tem:Subtract>"));
    let reopened = Project::open(dir.path()).unwrap();
    assert!(reopened.warnings.is_empty(), "{:?}", reopened.warnings);
    assert_eq!(reopened.services, p.services);
    assert_eq!(reopened.file, p.file);
}

#[test]
fn rejects_non_soapui_xml() {
    let dir = tempfile::tempdir().unwrap();
    assert!(import_soapui("<a/>", dir.path()).is_err());
    assert!(import_soapui("not xml", dir.path()).is_err());
}
