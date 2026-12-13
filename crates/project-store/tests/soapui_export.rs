use std::collections::BTreeMap;
use std::path::PathBuf;

use project_store::testing::{Assertion, Op, TestCase, TestSuite};
use project_store::*;

fn fixture() -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/Calc-soapui-project.xml");
    std::fs::read_to_string(p).unwrap()
}

fn el(path: &str, op: Op, value: &str) -> Assertion {
    Assertion::Element {
        path: path.into(),
        op,
        value: value.into(),
    }
}

/// The Calc fixture with two environments, a secret and a test suite.
fn project(dir: &std::path::Path) -> Project {
    let (mut p, _) = import_soapui(&fixture(), dir).unwrap();
    let base = std::env::var("SOAPUI_EXPORT_ENDPOINT").unwrap_or_else(|_| "http://localhost:8099".into());
    for (name, a) in [("TEST", "5"), ("PROD", "30")] {
        p.file.environments.push(Environment {
            name: name.into(),
            variables: BTreeMap::from([("a".to_string(), a.to_string())]),
            endpoints: BTreeMap::from([("CalculatorSoap".to_string(), format!("{base}/{}", name.to_lowercase()))]),
        });
    }
    p.local.variables.insert("tenant".into(), "secret-tenant".into());
    let case = |name: &str, assert: Assertion| TestCase {
        name: name.into(),
        service: "CalculatorSoap".into(),
        operation: "Add".into(),
        request: "Request 1".into(),
        environment: None,
        disabled: false,
        assert,
        extract: Vec::new(),
        body: None,
        copied_from: None,
    };
    p.test_suites.push(TestSuite {
        name: "Smoke".into(),
        description: String::new(),
        cases: vec![
            case(
                "native",
                Assertion::All {
                    items: vec![
                        Assertion::Status {
                            op: Op::Eq,
                            value: "200".into(),
                        },
                        Assertion::Fault { expected: false },
                        Assertion::Time { op: Op::Lt, ms: 5000 },
                        Assertion::Body {
                            op: Op::Contains,
                            value: "AddResult".into(),
                        },
                        el("AddResponse/AddResult", Op::Eq, "36"),
                        el("AddResponse/AddResult", Op::Exists, ""),
                    ],
                },
            ),
            case(
                "script",
                Assertion::All {
                    items: vec![
                        Assertion::Any {
                            items: vec![el("AddResponse/AddResult", Op::Eq, "1"), el("//AddResult", Op::Ge, "36.0")],
                        },
                        Assertion::Header {
                            name: "Content-Type".into(),
                            op: Op::Contains,
                            value: "xml".into(),
                        },
                        el("AddResponse/AddResult", Op::Eq, "${expected}"),
                        el("AddResponse/AddResult", Op::Eq, "${sum}"),
                        el("AddResponse/AddResult", Op::Eq, "${sum2}"),
                        Assertion::Header {
                            name: "Content-Type".into(),
                            op: Op::Eq,
                            value: "${ct}".into(),
                        },
                        Assertion::Body {
                            op: Op::Matches,
                            value: "Add(Response|Result)".into(),
                        },
                    ],
                },
            ),
            case(
                "failing",
                Assertion::All {
                    items: vec![
                        el("AddResponse/AddResult", Op::Eq, "99"),
                        Assertion::Any {
                            items: vec![el("//Nope", Op::Exists, "")],
                        },
                    ],
                },
            ),
        ],
    });
    p.file.variables.insert("expected".into(), "36".into());
    // Values taken from the "native" case, used by the "script" case.
    let r = p.services[0].operations[0]
        .requests
        .iter_mut()
        .find(|r| r.name == "Request 1")
        .unwrap();
    r.settings.extract = vec![
        extract::Extractor {
            variable: "sum".into(),
            source: extract::ExtractSource::Element {
                path: "AddResponse/AddResult".into(),
            },
            disabled: false,
        },
        extract::Extractor {
            variable: "sum2".into(),
            source: extract::ExtractSource::Xpath {
                expr: "//tem:AddResult".into(),
            },
            disabled: false,
        },
        extract::Extractor {
            variable: "ct".into(),
            source: extract::ExtractSource::Header {
                name: "content-type".into(),
            },
            disabled: false,
        },
    ];
    p
}

#[test]
fn exports_requests_per_environment() {
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    let (xml, report) = p
        .export_soapui(&SoapUiExportOptions {
            include_tests: true,
            test_environment: Some("PROD".into()),
        })
        .unwrap();
    if let Ok(out) = std::env::var("SOAPUI_EXPORT_OUT") {
        std::fs::write(out, &xml).unwrap();
    }
    assert_eq!(report.services, 1);
    assert_eq!(report.requests, 4, "2 requests × 2 environments");
    assert_eq!((report.suites, report.cases), (1, 3));
    assert_eq!(report.secret_properties, vec!["tenant".to_string()]);

    let doc = roxmltree::Document::parse(&xml).expect("well-formed XML");
    let calls: Vec<&str> = doc
        .descendants()
        .filter(|n| n.has_tag_name((soapui::SOAPUI_NS, "call")))
        .filter_map(|n| n.attribute("name"))
        .collect();
    assert_eq!(
        calls,
        ["Request 1-TEST", "Request 1-PROD", "Secure_Add-TEST", "Secure_Add-PROD"]
            .iter()
            .map(|s| s.replace("Secure_Add", &p.service("CalculatorSoap").unwrap().operations[0].requests[1].name))
            .collect::<Vec<_>>()
    );
    // Environment values are written in; secrets never are.
    assert!(xml.contains("<tem:intA>30</tem:intA>") && xml.contains("<tem:intA>5</tem:intA>"));
    assert!(!xml.contains("secret-tenant"));
    assert!(xml.contains("${#Project#tenant}"));
    assert!(xml.contains("<con:endpoint>http://localhost:8099/prod</con:endpoint>") || std::env::var("SOAPUI_EXPORT_ENDPOINT").is_ok());
    for kind in [
        "Valid HTTP Status Codes",
        "SOAP Fault Assertion",
        "Response SLA Assertion",
        "Simple Contains",
        "XPath Match",
        "GroovyScriptAssertion",
    ] {
        assert!(xml.contains(&format!("type=\"{kind}\"")), "{kind}");
    }

    // Our own importer reads it back.
    let back = tempfile::tempdir().unwrap();
    let (q, r) = import_soapui(&xml, back.path()).unwrap();
    assert_eq!(r.requests, 4, "{:?}", r.warnings);
    let names: Vec<&str> = q.service("CalculatorSoap").unwrap().operations[0]
        .requests
        .iter()
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(names, calls);
    assert_eq!(q.file.variables.get("tenant").map(String::as_str), Some(""));

    // Without tests: no suites.
    let (xml, report) = p.export_soapui(&SoapUiExportOptions::default()).unwrap();
    assert_eq!(report.suites, 0);
    assert!(!xml.contains("testSuite"));
}
