use std::path::PathBuf;

use project_store::testing::{Assertion, Op, TestCase, TestSuite};
use project_store::*;
use soap_core::FileFetcher;

fn project() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let wsdl = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../soap-core/tests/fixtures/calculator.wsdl");
    let mut p = Project::create(dir.path(), "T").unwrap();
    p.add_wsdl(&wsdl.display().to_string(), &FileFetcher).unwrap();
    (dir, p)
}

fn case(name: &str, request: &str, env: Option<&str>) -> TestCase {
    TestCase {
        name: name.into(),
        service: "CalculatorSoap".into(),
        operation: "Add".into(),
        request: request.into(),
        environment: env.map(String::from),
        disabled: false,
        assert: Assertion::All {
            items: vec![Assertion::Status {
                op: Op::Eq,
                value: "200".into(),
            }],
        },
        extract: vec![],
        body: None,
        copied_from: None,
    }
}

#[test]
fn suites_persist_rename_delete() {
    let (dir, mut p) = project();
    p.create_suite("Smoke").unwrap();
    assert!(p.create_suite("smoke").is_err());
    let mut s = p.suite("Smoke").unwrap().clone();
    s.cases.push(case("adds", "Request 1", None));
    p.save_suite(s.clone()).unwrap();
    assert!(dir.path().join("tests/Smoke.yaml").exists());

    let reopened = Project::open(dir.path()).unwrap();
    assert_eq!(reopened.test_suites, vec![s.clone()]);

    p.rename_suite("Smoke", "Regression").unwrap();
    assert!(!dir.path().join("tests/Smoke.yaml").exists());
    assert_eq!(Project::open(dir.path()).unwrap().suite("Regression").unwrap().cases, s.cases);
    p.delete_suite("Regression").unwrap();
    assert!(Project::open(dir.path()).unwrap().test_suites.is_empty());
}

#[test]
fn references_follow_request_and_environment_renames() {
    let (dir, mut p) = project();
    p.file.environments.push(Environment {
        name: "TEST".into(),
        ..Default::default()
    });
    let mut s = p.create_suite("S").unwrap();
    s.cases = vec![case("a", "Request 1", Some("TEST")), case("b", "Other", None)];
    p.save_suite(s).unwrap();

    p.rename_request("CalculatorSoap", "Add", "Request 1", "Sum").unwrap();
    p.rename_environment("TEST", "QA").unwrap();
    let reopened = Project::open(dir.path()).unwrap();
    let cases = &reopened.suite("S").unwrap().cases;
    assert_eq!(cases[0].request, "Sum");
    assert_eq!(cases[0].environment.as_deref(), Some("QA"));
    assert_eq!(cases[1].request, "Other", "unrelated case untouched");
}

#[test]
fn suites_are_exported() {
    let (_dir, mut p) = project();
    let mut s = TestSuite {
        name: "S".into(),
        ..Default::default()
    };
    s.cases.push(case("a", "Request 1", None));
    p.save_suite(s.clone()).unwrap();
    let text = p.export_single_file().unwrap();
    let target = tempfile::tempdir().unwrap();
    Project::import_single_file(&text, target.path()).unwrap();
    assert_eq!(Project::open(target.path()).unwrap().test_suites, vec![s]);
}

#[test]
fn suite_specific_body_replaces_the_request_body_only() {
    let (_dir, mut p) = project();
    p.file.environments.push(Environment {
        name: "TEST".into(),
        ..Default::default()
    });
    let mut r = p.request("CalculatorSoap", "Add", "Request 1").unwrap().clone();
    r.env_bodies.insert("TEST".into(), "<test-variant/>".into());
    r.settings.headers.push(Header {
        name: "X-Req".into(),
        value: "1".into(),
        enabled: true,
    });
    p.save_request("CalculatorSoap", "Add", r.clone()).unwrap();

    // Reference mode follows the request (including its environment variant).
    let mut c = case("a", "Request 1", None);
    let (prep, _) = p.prepare_case(&c, Some("TEST")).unwrap();
    assert_eq!(prep.body, "<test-variant/>");

    // Suite-specific copy: own body in every environment; headers still from the request.
    c.body = Some("<case-own/>".into());
    c.copied_from = Some(r.body.clone());
    for env in [None, Some("TEST")] {
        let (prep, _) = p.prepare_case(&c, env).unwrap();
        assert_eq!(prep.body, "<case-own/>");
        assert!(prep.headers.iter().any(|(k, _)| k == "X-Req"));
    }
    assert!(!p.case_source_changed(&c));

    // The request changes later: the case notices, but keeps its own body.
    r.body = r.body.replace("?", "1");
    p.save_request("CalculatorSoap", "Add", r).unwrap();
    assert!(p.case_source_changed(&c));
    assert_eq!(p.prepare_case(&c, None).unwrap().0.body, "<case-own/>");

    // Persisted in the suite file.
    let mut s = p.create_suite("S").unwrap();
    s.cases.push(c.clone());
    p.save_suite(s).unwrap();
    let yaml = std::fs::read_to_string(p.dir.join("tests/S.yaml")).unwrap();
    assert!(yaml.contains("body: <case-own/>") && yaml.contains("copied_from:"), "{yaml}");
    assert_eq!(Project::open(&p.dir).unwrap().suite("S").unwrap().cases[0], c);
}
