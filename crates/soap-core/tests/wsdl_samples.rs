use std::path::PathBuf;

use soap_core::{load_bundle, FileFetcher, MapFetcher, SampleOptions, SoapVersion, Wsdl};

fn fixture(name: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
        .display()
        .to_string()
}

fn load(name: &str) -> Wsdl {
    let bundle = load_bundle(&fixture(name), &FileFetcher).expect("load bundle");
    Wsdl::parse(&bundle).expect("parse wsdl")
}

#[test]
fn calculator_interfaces_and_sample() {
    let w = load("calculator.wsdl");
    let ifaces = w.interfaces();
    assert_eq!(ifaces.len(), 2);
    assert_eq!(ifaces[0].name, "CalculatorSoap");
    assert_eq!(ifaces[0].soap_version, SoapVersion::Soap11);
    assert_eq!(ifaces[1].soap_version, SoapVersion::Soap12);
    assert_eq!(ifaces[0].endpoints, vec!["http://www.dneonline.com/calculator.asmx"]);
    assert_eq!(ifaces[0].operations[0].soap_action, "http://tempuri.org/Add");
    assert_eq!(ifaces[0].operations[0].documentation.as_deref(), Some("Adds two integers."));

    let s = w.sample_request("CalculatorSoap", "Add", &SampleOptions::default()).unwrap();
    assert_eq!(
        s,
        r#"<soapenv:Envelope xmlns:soapenv="http://schemas.xmlsoap.org/soap/envelope/" xmlns:tem="http://tempuri.org/">
   <soapenv:Header/>
   <soapenv:Body>
      <tem:Add>
         <tem:intA>?</tem:intA>
         <tem:intB>?</tem:intB>
      </tem:Add>
   </soapenv:Body>
</soapenv:Envelope>"#
    );
}

#[test]
fn orders_resolves_imports_includes_and_complex_constructs() {
    let bundle = load_bundle(&fixture("orders/orders.wsdl"), &FileFetcher).unwrap();
    assert_eq!(bundle.documents.len(), 4, "{:?}", bundle.documents.keys());
    let w = Wsdl::parse(&bundle).unwrap();
    let s = w.sample_request("OrderBinding", "CreateOrder", &SampleOptions::default()).unwrap();
    for expected in [
        // header part goes to Header, not Body
        "<soapenv:Header>\n      <typ:AuthHeader>\n         <typ:token>?</typ:token>",
        // extension: base content + attribute, then own element with default
        "<typ:customer id=\"?\">\n            <typ:name>?</typ:name>",
        "<typ:vip>false</typ:vip>",
        // enum first value
        "<typ:priority>LOW</typ:priority>",
        // chameleon include: Currency resolved in including namespace
        "<typ:country>TRY</typ:country>",
        "<!--You have a CHOICE of the next 2 items at this level-->",
        "<!--1 or more repetitions:-->\n         <typ:item>",
        // simpleContent with defaulted attribute
        "<typ:price currency=\"EUR\">?</typ:price>",
        // recursion is cut off
        "<typ:children/>",
        "<!--Optional:-->\n         <typ:note>?</typ:note>",
        "<!--You may enter ANY elements at this point-->",
    ] {
        assert!(s.contains(expected), "missing:\n{expected}\n--- in ---\n{s}");
    }
    assert!(!s.contains("<soapenv:Body>\n      <typ:AuthHeader>"));
}

#[test]
fn orders_without_optional_or_comments() {
    let w = load("orders/orders.wsdl");
    let opts = SampleOptions {
        comments: false,
        include_optional: false,
        ..Default::default()
    };
    let s = w.sample_request("OrderBinding", "CreateOrder", &opts).unwrap();
    assert!(!s.contains("<!--"));
    assert!(!s.contains("typ:note"));
    assert!(!s.contains("typ:address"));
    assert!(!s.contains("typ:children"));
    assert!(s.contains("<typ:sku>?</typ:sku>"));
}

#[test]
fn rpc_literal_wrapper() {
    let w = load("rpc.wsdl");
    let s = w.sample_request("Hello_Binding", "sayHello", &SampleOptions::default()).unwrap();
    assert_eq!(
        s,
        r#"<soapenv:Envelope xmlns:soapenv="http://schemas.xmlsoap.org/soap/envelope/" xmlns:hel="urn:examples:helloservice">
   <soapenv:Header/>
   <soapenv:Body>
      <hel:sayHello>
         <firstName>?</firstName>
         <count>?</count>
      </hel:sayHello>
   </soapenv:Body>
</soapenv:Envelope>"#
    );
}

#[test]
fn bundle_reloads_from_snapshot() {
    let bundle = load_bundle(&fixture("orders/orders.wsdl"), &FileFetcher).unwrap();
    let snapshot = MapFetcher(bundle.documents.clone().into_iter().collect());
    let again = load_bundle(&bundle.root, &snapshot).unwrap();
    assert_eq!(again.documents, bundle.documents);
}

#[test]
fn unknown_operation_errors() {
    let w = load("calculator.wsdl");
    assert!(w.sample_request("CalculatorSoap", "Nope", &SampleOptions::default()).is_err());
    assert!(w.sample_request("Nope", "Add", &SampleOptions::default()).is_err());
}

#[test]
fn response_samples() {
    let w = load("calculator.wsdl");
    let s = w.sample_response("CalculatorSoap", "Add", &SampleOptions::default()).unwrap();
    assert!(s.contains("<tem:AddResponse>\n         <tem:AddResult>?</tem:AddResult>"), "{s}");
    let w = load("rpc.wsdl");
    let s = w.sample_response("Hello_Binding", "sayHello", &SampleOptions::default()).unwrap();
    assert!(s.contains("<hel:sayHelloResponse>\n         <greeting>?</greeting>"), "{s}");
}
