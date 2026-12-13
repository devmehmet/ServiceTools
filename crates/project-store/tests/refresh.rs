use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use project_store::refresh::{binding_names, SAMPLE_REQUEST};
use project_store::*;
use soap_core::{load_bundle, FileFetcher, SampleOptions};

const INT_B: &str = r#"<s:element minOccurs="1" maxOccurs="1" name="intB" type="s:int" />"#;

fn original_wsdl() -> String {
    std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../soap-core/tests/fixtures/calculator.wsdl")).unwrap()
}

/// Add operation gets a new `intC` element.
fn wsdl_with_new_param() -> String {
    original_wsdl().replacen(
        INT_B,
        &format!(r#"{INT_B}<s:element minOccurs="1" maxOccurs="1" name="intC" type="s:int" />"#),
        1,
    )
}

/// The SOAP 1.1 binding is renamed.
fn wsdl_with_renamed_binding() -> String {
    original_wsdl()
        .replace(
            r#"<wsdl:binding name="CalculatorSoap" type="tns:CalculatorSoap">"#,
            r#"<wsdl:binding name="CalcSoapV2" type="tns:CalculatorSoap">"#,
        )
        .replace(r#"binding="tns:CalculatorSoap">"#, r#"binding="tns:CalcSoapV2">"#)
}

/// Project whose WSDL lives in a temp file we can rewrite later.
fn setup() -> (tempfile::TempDir, PathBuf, Project) {
    let dir = tempfile::tempdir().unwrap();
    let wsdl = dir.path().join("source/calculator.wsdl");
    std::fs::create_dir_all(wsdl.parent().unwrap()).unwrap();
    std::fs::write(&wsdl, original_wsdl()).unwrap();
    let mut p = Project::create(&dir.path().join("proj"), "T").unwrap();
    p.add_wsdl(&wsdl.display().to_string(), &FileFetcher).unwrap();
    (dir, wsdl, p)
}

fn reload(p: &Project, wsdl: &Path, content: &str) -> soap_core::WsdlBundle {
    std::fs::write(wsdl, content).unwrap();
    load_bundle(&p.definition_root("CalculatorSoap").unwrap(), &FileFetcher).unwrap()
}

const S: &str = "CalculatorSoap";

#[test]
fn unmodified_sample_is_regenerated_and_other_requests_are_reported() {
    let (_dir, wsdl, mut p) = setup();
    let mut mine = p.clone_request(S, "Add", SAMPLE_REQUEST, Some("Mine")).unwrap();
    mine.body = mine.body.replace("<tem:intA>?</tem:intA>", "<tem:intA>7</tem:intA>");
    p.save_request(S, "Add", mine.clone()).unwrap();

    let bundle = reload(&p, &wsdl, &wsdl_with_new_param());
    let analysis = p.analyze_refresh(S, &bundle, S, &SampleOptions::default()).unwrap();
    let add = analysis.operations.iter().find(|o| o.name == "Add").unwrap();
    assert_eq!(add.status, OperationStatus::Changed);
    assert_eq!(add.added, vec!["Add/intC"]);
    assert!(add.removed.is_empty());
    assert!(add.has_request1 && !add.request1_modified);
    assert_eq!(
        add.requests,
        vec![RequestImpact {
            name: "Mine".into(),
            missing: vec!["Add/intC".into()],
            obsolete: vec![]
        }]
    );

    let result = p.apply_refresh(S, bundle, S, &BTreeMap::new(), &SampleOptions::default()).unwrap();
    assert_eq!(result.overwritten, vec!["Add"]);
    assert!(p.request(S, "Add", SAMPLE_REQUEST).unwrap().body.contains("<tem:intC>?</tem:intC>"));
    assert_eq!(p.request(S, "Add", "Mine").unwrap(), &mine, "other requests are never touched");
    // Persisted.
    let reopened = Project::open(&p.dir).unwrap();
    assert!(reopened.request(S, "Add", SAMPLE_REQUEST).unwrap().body.contains("intC"));
}

#[test]
fn modified_sample_respects_the_chosen_action() {
    for action in [Request1Action::Keep, Request1Action::Overwrite, Request1Action::Backup] {
        let (_dir, wsdl, mut p) = setup();
        let mut r1 = p.request(S, "Add", SAMPLE_REQUEST).unwrap().clone();
        r1.body = r1.body.replace("<tem:intA>?</tem:intA>", "<tem:intA>1</tem:intA>");
        p.save_request(S, "Add", r1.clone()).unwrap();

        let bundle = reload(&p, &wsdl, &wsdl_with_new_param());
        let analysis = p.analyze_refresh(S, &bundle, S, &SampleOptions::default()).unwrap();
        assert!(analysis.operations[0].request1_modified);

        let actions = BTreeMap::from([("Add".to_string(), action)]);
        let result = p.apply_refresh(S, bundle, S, &actions, &SampleOptions::default()).unwrap();
        let now = p.request(S, "Add", SAMPLE_REQUEST).unwrap();
        match action {
            Request1Action::Keep => {
                assert_eq!(now, &r1);
                assert_eq!(result.kept, vec!["Add"]);
            }
            Request1Action::Overwrite => {
                assert!(now.body.contains("intC") && !now.body.contains("<tem:intA>1</tem:intA>"));
                assert!(result.backups.is_empty());
            }
            Request1Action::Backup => {
                assert!(now.body.contains("intC"));
                let (op, backup) = &result.backups[0];
                assert_eq!(op, "Add");
                assert!(backup.starts_with("Request 1 (backup "), "{backup}");
                assert_eq!(p.request(S, "Add", backup).unwrap().body, r1.body);
                assert!(p.dir.join(format!("services/{S}/Add/{backup}.xml")).exists());
            }
        }
    }
}

#[test]
fn renamed_binding_can_be_mapped() {
    let (_dir, wsdl, mut p) = setup();
    let mine = p.clone_request(S, "Add", SAMPLE_REQUEST, Some("Mine")).unwrap();
    let bundle = reload(&p, &wsdl, &wsdl_with_renamed_binding());

    let names = binding_names(&bundle).unwrap();
    assert!(names.contains(&"CalcSoapV2".to_string()) && !names.contains(&S.to_string()));
    assert!(p.analyze_refresh(S, &bundle, S, &SampleOptions::default()).is_err());

    let analysis = p.analyze_refresh(S, &bundle, "CalcSoapV2", &SampleOptions::default()).unwrap();
    assert_eq!(analysis.old_binding, S);
    assert_eq!(analysis.operations[0].status, OperationStatus::Unchanged);

    p.apply_refresh(S, bundle, "CalcSoapV2", &BTreeMap::new(), &SampleOptions::default())
        .unwrap();
    let svc = p.service(S).unwrap();
    assert_eq!(svc.file.binding, "CalcSoapV2");
    assert_eq!(p.request(S, "Add", "Mine").unwrap(), &mine);
    // Samples now come from the new binding.
    assert!(p.sample_request(S, "Add", &SampleOptions::default()).is_ok());
    assert_eq!(Project::open(&p.dir).unwrap().service(S).unwrap().file.binding, "CalcSoapV2");
}
