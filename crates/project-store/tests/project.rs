use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use project_store::*;
use soap_core::wssec::{PasswordType, WsSecurity};
use soap_core::FileFetcher;

fn fixture(name: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../soap-core/tests/fixtures")
        .join(name)
        .display()
        .to_string()
}

fn new_project_with(wsdl: &str) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Project::create(dir.path(), "Test").unwrap();
    p.add_wsdl(&fixture(wsdl), &FileFetcher).unwrap();
    (dir, p)
}

#[test]
fn add_wsdl_writes_folder_layout_and_reopens() {
    let (dir, p) = new_project_with("orders/orders.wsdl");
    assert_eq!(p.file.services, vec!["OrderBinding"]);
    let root = dir.path();
    for f in [
        "project.yaml",
        ".gitignore",
        "wsdl/orders/manifest.yaml",
        "wsdl/orders/orders.wsdl",
        "wsdl/orders/messages.wsdl",
        "wsdl/orders/orders.xsd",
        "wsdl/orders/common.xsd",
        "services/OrderBinding/service.yaml",
        "services/OrderBinding/CreateOrder/Request 1.xml",
    ] {
        assert!(root.join(f).exists(), "missing {f}");
    }

    let reopened = Project::open(root).unwrap();
    assert!(reopened.warnings.is_empty(), "{:?}", reopened.warnings);
    assert_eq!(reopened.services, p.services);
    // The WSDL works offline from the snapshot.
    let sample = reopened.sample_request("OrderBinding", "CreateOrder", &Default::default()).unwrap();
    assert!(sample.contains("<typ:country>TRY</typ:country>"));
}

#[test]
fn two_bindings_become_two_services_sharing_one_definition() {
    let (_dir, p) = new_project_with("calculator.wsdl");
    assert_eq!(p.file.services, vec!["CalculatorSoap", "CalculatorSoap12"]);
    assert_eq!(p.definitions.len(), 1);
    assert_eq!(p.services[1].file.soap_version, soap_core::SoapVersion::Soap12);
}

#[test]
fn clone_rename_delete_requests() {
    let (dir, mut p) = new_project_with("calculator.wsdl");
    let (s, o) = ("CalculatorSoap", "Add");

    let mut edited = p.request(s, o, "Request 1").unwrap().clone();
    edited.body = edited.body.replace("<tem:intA>?</tem:intA>", "<tem:intA>${a}</tem:intA>");
    edited.settings.variables.insert("a".into(), "5".into());
    p.save_request(s, o, edited).unwrap();

    let copy = p.clone_request(s, o, "Request 1", None).unwrap();
    assert_eq!(copy.name, "Request 1 (copy)");
    assert!(copy.body.contains("${a}"));
    let copy2 = p.clone_request(s, o, "Request 1", None).unwrap();
    assert_eq!(copy2.name, "Request 1 (copy) (2)");
    assert!(p.clone_request(s, o, "Request 1", Some("bad/name")).is_err());
    assert!(p.clone_request(s, o, "Request 1", Some("request 1")).is_err());

    p.rename_request(s, o, "Request 1 (copy)", "Negative numbers").unwrap();
    p.delete_request(s, o, "Request 1 (copy) (2)").unwrap();
    let fresh = p.new_request(s, o, None).unwrap();
    assert_eq!(fresh.name, "Request 3");

    let reopened = Project::open(dir.path()).unwrap();
    let names: Vec<_> = reopened.operation(s, o).unwrap().requests.iter().map(|r| r.name.clone()).collect();
    assert_eq!(names, vec!["Negative numbers", "Request 1", "Request 3"]);
    let renamed = reopened.request(s, o, "Negative numbers").unwrap();
    assert_eq!(renamed.settings.variables.get("a").map(String::as_str), Some("5"));
    assert!(dir.path().join("services/CalculatorSoap/Add/Negative numbers.yaml").exists());
    assert!(!dir.path().join("services/CalculatorSoap/Add/Request 1 (copy).yaml").exists());
}

#[test]
fn prepare_resolves_endpoint_variables_and_auth() {
    let (_dir, mut p) = new_project_with("calculator.wsdl");
    p.file.variables.insert("host".into(), "default.example".into());
    p.file.environments.push(Environment {
        name: "TEST".into(),
        variables: [("host".to_string(), "test.example".to_string())].into(),
        endpoints: [("CalculatorSoap".to_string(), "https://${host}/calc".to_string())].into(),
    });
    p.local
        .environments
        .insert("TEST".into(), [("pw".to_string(), "s3cret".to_string())].into());
    p.file.auth_profiles.push(AuthProfile {
        name: "test-user".into(),
        config: AuthConfig {
            basic: Some(BasicAuth {
                username: "alice".into(),
                password: "${pw}".into(),
            }),
            ws_security: Some(WsSecurity {
                username: Some("alice".into()),
                password: Some("${pw}".into()),
                password_type: PasswordType::Text,
                ..Default::default()
            }),
            ..Default::default()
        },
    });
    p.save_project_file().unwrap();

    let mut req = p.request("CalculatorSoap", "Add", "Request 1").unwrap().clone();
    req.body = req.body.replace("<tem:intA>?</tem:intA>", "<tem:intA>${a}</tem:intA>");
    req.settings.auth = AuthSetting::Profile { name: "test-user".into() };
    req.settings.headers.push(Header {
        name: "X-Trace".into(),
        value: "${host}-1".into(),
        enabled: true,
    });
    req.settings.headers.push(Header {
        name: "X-Off".into(),
        value: "x".into(),
        enabled: false,
    });

    let prepared = p.prepare_at("CalculatorSoap", "Add", Some("TEST"), &req, UNIX_EPOCH).unwrap();
    assert_eq!(prepared.url, "https://test.example/calc");
    let h = |n: &str| prepared.headers.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
    assert_eq!(h("SOAPAction"), Some("\"http://tempuri.org/Add\""));
    assert_eq!(h("Content-Type"), Some("text/xml;charset=UTF-8"));
    assert_eq!(h("X-Trace"), Some("test.example-1"));
    assert_eq!(h("X-Off"), None);
    // base64("alice:s3cret")
    assert_eq!(h("Authorization"), Some("Basic YWxpY2U6czNjcmV0"));
    assert!(prepared.body.contains("<soapenv:Header><wsse:Security"));
    assert!(prepared.body.contains("#PasswordText\">s3cret</wsse:Password>"));
    assert_eq!(prepared.warnings, vec!["unresolved variable ${a}"]);

    // Without an environment the WSDL endpoint is used.
    let prepared = p.prepare("CalculatorSoap", "Add", None, &req).unwrap();
    assert_eq!(prepared.url, "http://www.dneonline.com/calculator.asmx");
}

#[test]
fn export_import_round_trip() {
    let (_dir, mut p) = new_project_with("orders/orders.wsdl");
    p.add_wsdl(&fixture("rpc.wsdl"), &FileFetcher).unwrap();
    p.clone_request("Hello_Binding", "sayHello", "Request 1", Some("Second")).unwrap();
    p.local.variables.insert("secret".into(), "do-not-export".into());

    let text = p.export_single_file().unwrap();
    assert!(!text.contains("do-not-export"));

    let target = tempfile::tempdir().unwrap();
    let imported = Project::import_single_file(&text, target.path()).unwrap();
    assert_eq!(imported.services, p.services);
    let reopened = Project::open(target.path()).unwrap();
    assert_eq!(reopened.services, p.services);
    assert_eq!(reopened.file, p.file);
    let a = reopened.sample_request("OrderBinding", "CreateOrder", &Default::default()).unwrap();
    let b = p.sample_request("OrderBinding", "CreateOrder", &Default::default()).unwrap();
    assert_eq!(a, b);

    // Importing over an existing project is refused.
    assert!(Project::import_single_file(&text, target.path()).is_err());
}

#[test]
fn remove_service_cleans_up_unused_definition() {
    let (dir, mut p) = new_project_with("calculator.wsdl");
    p.remove_service("CalculatorSoap").unwrap();
    assert!(dir.path().join("wsdl/calculator").exists(), "still used by CalculatorSoap12");
    p.remove_service("CalculatorSoap12").unwrap();
    assert!(!dir.path().join("wsdl/calculator").exists());
    assert!(Project::open(dir.path()).unwrap().services.is_empty());
}

#[test]
fn workspace_state_round_trip() {
    let (_dir, p) = new_project_with("rpc.wsdl");
    assert!(p.read_workspace_state().is_none());
    let state = serde_json::json!({"tabs": [["Hello_Binding", "sayHello", "Request 1"]]});
    p.write_workspace_state(&state).unwrap();
    assert_eq!(p.read_workspace_state(), Some(state));
}

fn env(name: &str) -> Environment {
    Environment {
        name: name.into(),
        ..Default::default()
    }
}

#[test]
fn environment_body_overrides_persist_and_follow_request_lifecycle() {
    let (dir, mut p) = new_project_with("calculator.wsdl");
    let (s, o) = ("CalculatorSoap", "Add");
    p.file.environments = vec![env("DEV"), env("TEST")];
    p.save_project_file().unwrap();

    let mut r = p.request(s, o, "Request 1").unwrap().clone();
    r.env_bodies.insert("TEST".into(), "<test-only/>".into());
    p.save_request(s, o, r.clone()).unwrap();
    let file = dir.path().join("services/CalculatorSoap/Add/Request 1.env/TEST.xml");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "<test-only/>");

    // Reopen keeps the override; the default body is untouched.
    let reopened = Project::open(dir.path()).unwrap();
    let rr = reopened.request(s, o, "Request 1").unwrap();
    assert_eq!(rr.env_bodies.get("TEST").map(String::as_str), Some("<test-only/>"));
    assert_eq!(rr.body, r.body);
    assert_eq!(rr.body_for(Some("TEST")), "<test-only/>");
    assert_eq!(rr.body_for(Some("DEV")), r.body);
    assert_eq!(rr.body_for(None), r.body);

    // Clone copies overrides, rename moves them, delete removes them.
    p.clone_request(s, o, "Request 1", Some("Copy")).unwrap();
    assert!(dir.path().join("services/CalculatorSoap/Add/Copy.env/TEST.xml").exists());
    p.rename_request(s, o, "Copy", "Renamed").unwrap();
    assert!(!dir.path().join("services/CalculatorSoap/Add/Copy.env").exists());
    assert!(dir.path().join("services/CalculatorSoap/Add/Renamed.env/TEST.xml").exists());
    p.delete_request(s, o, "Renamed").unwrap();
    assert!(!dir.path().join("services/CalculatorSoap/Add/Renamed.env").exists());

    // Removing the override deletes its file and the empty folder.
    r.env_bodies.clear();
    p.save_request(s, o, r).unwrap();
    assert!(!file.exists());
    assert!(!dir.path().join("services/CalculatorSoap/Add/Request 1.env").exists());
}

#[test]
fn prepare_uses_environment_body() {
    let (_dir, mut p) = new_project_with("calculator.wsdl");
    p.file.environments = vec![env("DEV"), env("TEST")];
    p.file.environments[1].variables.insert("x".into(), "42".into());
    let mut r = p.request("CalculatorSoap", "Add", "Request 1").unwrap().clone();
    r.env_bodies.insert("TEST".into(), "<e><v>${x}</v></e>".into());

    let test = p.prepare("CalculatorSoap", "Add", Some("TEST"), &r).unwrap();
    assert_eq!(test.body, "<e><v>42</v></e>");
    let dev = p.prepare("CalculatorSoap", "Add", Some("DEV"), &r).unwrap();
    assert!(dev.body.contains("<tem:Add>"));
}

#[test]
fn rename_environment_moves_overrides_and_local_values() {
    let (dir, mut p) = new_project_with("calculator.wsdl");
    p.file.environments = vec![env("TEST")];
    p.local
        .environments
        .insert("TEST".into(), [("pw".to_string(), "x".to_string())].into());
    p.save_local().unwrap();
    for svc in ["CalculatorSoap", "CalculatorSoap12"] {
        let mut r = p.request(svc, "Add", "Request 1").unwrap().clone();
        r.env_bodies.insert("TEST".into(), format!("<{svc}/>"));
        p.save_request(svc, "Add", r).unwrap();
    }
    p.rename_environment("TEST", "QA").unwrap();
    for svc in ["CalculatorSoap", "CalculatorSoap12"] {
        let base = dir.path().join(format!("services/{svc}/Add/Request 1.env"));
        assert!(!base.join("TEST.xml").exists());
        assert_eq!(std::fs::read_to_string(base.join("QA.xml")).unwrap(), format!("<{svc}/>"));
    }
    let reopened = Project::open(dir.path()).unwrap();
    assert!(reopened.local.environments.contains_key("QA"));
    assert!(!reopened.local.environments.contains_key("TEST"));
    assert!(p.rename_environment("QA", "bad/name").is_err());
}

#[test]
fn export_keeps_environment_bodies() {
    let (_dir, mut p) = new_project_with("rpc.wsdl");
    let mut r = p.request("Hello_Binding", "sayHello", "Request 1").unwrap().clone();
    r.env_bodies.insert("PROD".into(), "<prod/>".into());
    p.save_request("Hello_Binding", "sayHello", r).unwrap();
    let text = p.export_single_file().unwrap();
    let target = tempfile::tempdir().unwrap();
    let imported = Project::import_single_file(&text, target.path()).unwrap();
    assert_eq!(imported.services, p.services);
    assert!(target
        .path()
        .join("services/Hello_Binding/sayHello/Request 1.env/PROD.xml")
        .exists());
}

#[test]
fn variables_report_their_source() {
    let (_dir, mut p) = new_project_with("rpc.wsdl");
    p.file.variables.insert("a".into(), "project".into());
    p.file.variables.insert("b".into(), "project".into());
    p.local.variables.insert("b".into(), "local".into());
    let mut e = env("TEST");
    e.variables.insert("c".into(), "env".into());
    e.variables.insert("a".into(), "env".into());
    p.file.environments.push(e);
    p.local
        .environments
        .insert("TEST".into(), [("c".to_string(), "env-local".to_string())].into());
    let mut r = p.request("Hello_Binding", "sayHello", "Request 1").unwrap().clone();
    r.settings.variables.insert("d".into(), "req".into());

    let v = p.variables_with_source(Some("TEST"), Some(&r));
    let get = |k: &str| (v[k].value.as_str(), v[k].source);
    assert_eq!(get("a"), ("env", VariableSource::Environment));
    assert_eq!(get("b"), ("local", VariableSource::ProjectLocal));
    assert_eq!(get("c"), ("env-local", VariableSource::EnvironmentLocal));
    assert_eq!(get("d"), ("req", VariableSource::Request));
    let none = p.variables_with_source(None, None);
    assert_eq!(none["a"].value, "project");
    assert!(!none.contains_key("c"));
}

#[test]
fn extracted_values_feed_later_requests_per_environment() {
    use project_store::extract::{extract_all, ExtractSource, Extractor, Response};
    let (_dir, mut p) = new_project_with("calculator.wsdl");
    p.file.environments = vec![env("TEST")];
    p.file.environments[0].variables.insert("token".into(), "from-env".into());

    let response = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><LoginResponse><Token>t-1</Token></LoginResponse></s:Body></s:Envelope>"#;
    let rules = vec![Extractor {
        variable: "token".into(),
        source: ExtractSource::Element {
            path: "LoginResponse/Token".into(),
        },
        disabled: false,
    }];
    let results = extract_all(
        &rules,
        &Response {
            status: 200,
            headers: &[],
            body: response,
        },
    );
    assert_eq!(p.apply_extracted(Some("TEST"), &results, "Login"), 1);

    let mut r = p.request("CalculatorSoap", "Add", "Request 1").unwrap().clone();
    r.body = "<x>${token}</x>".into();
    // Extracted values override environment values…
    assert_eq!(p.prepare("CalculatorSoap", "Add", Some("TEST"), &r).unwrap().body, "<x>t-1</x>");
    assert_eq!(
        p.variables_with_source(Some("TEST"), Some(&r))["token"].source,
        VariableSource::Session
    );
    // …only in their environment…
    assert!(p
        .prepare("CalculatorSoap", "Add", None, &r)
        .unwrap()
        .warnings
        .iter()
        .any(|w| w.contains("token")));
    // …and an explicit request variable still wins.
    r.settings.variables.insert("token".into(), "mine".into());
    assert_eq!(p.prepare("CalculatorSoap", "Add", Some("TEST"), &r).unwrap().body, "<x>mine</x>");

    p.clear_session(Some(Some("TEST")));
    r.settings.variables.clear();
    assert_eq!(
        p.prepare("CalculatorSoap", "Add", Some("TEST"), &r).unwrap().body,
        "<x>from-env</x>"
    );
}

#[test]
fn request_extractors_are_saved_in_the_sidecar() {
    use project_store::extract::{ExtractSource, Extractor};
    let (dir, mut p) = new_project_with("calculator.wsdl");
    let mut r = p.request("CalculatorSoap", "Add", "Request 1").unwrap().clone();
    r.settings.extract.push(Extractor {
        variable: "sum".into(),
        source: ExtractSource::Xpath {
            expr: "//AddResult".into(),
        },
        disabled: false,
    });
    p.save_request("CalculatorSoap", "Add", r.clone()).unwrap();
    let yaml = std::fs::read_to_string(dir.path().join("services/CalculatorSoap/Add/Request 1.yaml")).unwrap();
    assert!(yaml.contains("from: xpath") && yaml.contains("expr: //AddResult"), "{yaml}");
    assert_eq!(
        Project::open(dir.path())
            .unwrap()
            .request("CalculatorSoap", "Add", "Request 1")
            .unwrap(),
        &r
    );
}

#[test]
fn current_values_show_what_they_override_and_can_be_reset_or_persisted() {
    use project_store::extract::{ExtractResult, PersistTarget};
    let (dir, mut p) = new_project_with("calculator.wsdl");
    p.file.environments = vec![env("TEST")];
    p.file.environments[0].variables.insert("token".into(), "defined".into());
    p.save_project_file().unwrap();
    let taken = |v: &str| {
        vec![ExtractResult {
            variable: "token".into(),
            value: Some(v.into()),
            error: None,
        }]
    };

    p.apply_extracted(Some("TEST"), &taken("current"), "Calc › Login › Request 1");
    let v = &p.variables_with_source(Some("TEST"), None)["token"];
    assert_eq!(v.value, "current");
    assert_eq!(v.source, VariableSource::Session);
    assert_eq!(v.overrides, Some(("defined".to_string(), VariableSource::Environment)));
    assert_eq!(v.origin.as_deref(), Some("Calc › Login › Request 1"));
    assert!(v.at.is_some());

    // Reset: the defined value applies again.
    p.clear_session_value(Some("TEST"), "token");
    assert_eq!(p.variables_with_source(Some("TEST"), None)["token"].value, "defined");

    // Make permanent as a local value (not in project.yaml).
    p.apply_extracted(Some("TEST"), &taken("secret-1"), "x");
    p.persist_session_value(Some("TEST"), "token", PersistTarget::Local).unwrap();
    assert!(p.session.is_empty());
    let reopened = Project::open(dir.path()).unwrap();
    assert_eq!(reopened.local.environments["TEST"]["token"], "secret-1");
    assert_eq!(reopened.file.environments[0].variables["token"], "defined");
    assert_eq!(reopened.variables_with_source(Some("TEST"), None)["token"].value, "secret-1");

    // …or into the shared environment definition.
    p.apply_extracted(Some("TEST"), &taken("shared-2"), "x");
    p.persist_session_value(Some("TEST"), "token", PersistTarget::Shared).unwrap();
    assert_eq!(
        Project::open(dir.path()).unwrap().file.environments[0].variables["token"],
        "shared-2"
    );
    assert!(p.persist_session_value(Some("TEST"), "nope", PersistTarget::Local).is_err());
}
