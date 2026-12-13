//! WSDL 1.1 model (messages, port types, SOAP bindings, services).

use std::collections::{HashMap, HashSet};

use roxmltree::Node;
use serde::{Deserialize, Serialize};

use crate::envelope::SoapVersion;
use crate::error::{Error, Result};
use crate::loader::{resolve_location, WsdlBundle};
use crate::qname::QName;
use crate::sample::{self, SampleOptions};
use crate::xsd::{SchemaSet, XSD_NS};

pub const WSDL_NS: &str = "http://schemas.xmlsoap.org/wsdl/";
pub const SOAP11_BINDING_NS: &str = "http://schemas.xmlsoap.org/wsdl/soap/";
pub const SOAP12_BINDING_NS: &str = "http://schemas.xmlsoap.org/wsdl/soap12/";

#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub element: Option<QName>,
    pub type_name: Option<QName>,
}

#[derive(Clone, Debug)]
pub struct Message {
    pub name: QName,
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug)]
pub struct PortTypeOperation {
    pub name: String,
    pub input: Option<QName>,
    pub output: Option<QName>,
    pub documentation: Option<String>,
}

#[derive(Clone, Debug)]
pub struct PortType {
    pub name: QName,
    pub operations: Vec<PortTypeOperation>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    Document,
    Rpc,
}

#[derive(Clone, Debug, Default)]
pub struct BodyInfo {
    /// Restricts which message parts go into the body (`parts` attribute).
    pub parts: Option<Vec<String>>,
    /// Namespace of the RPC wrapper element.
    pub namespace: Option<String>,
}

#[derive(Clone, Debug)]
pub struct HeaderInfo {
    pub message: QName,
    pub part: String,
}

#[derive(Clone, Debug)]
pub struct BindingOperation {
    pub name: String,
    pub soap_action: String,
    pub style: Style,
    pub input: BodyInfo,
    pub output: BodyInfo,
    pub input_headers: Vec<HeaderInfo>,
}

#[derive(Clone, Debug)]
pub struct Binding {
    pub name: QName,
    pub port_type: QName,
    pub soap_version: SoapVersion,
    pub operations: Vec<BindingOperation>,
}

#[derive(Clone, Debug)]
pub struct Port {
    pub name: String,
    pub binding: QName,
    pub address: String,
}

#[derive(Clone, Debug)]
pub struct Service {
    pub name: QName,
    pub ports: Vec<Port>,
}

/// A parsed WSDL with all imports merged.
#[derive(Clone, Debug, Default)]
pub struct Wsdl {
    pub target_namespace: String,
    pub messages: HashMap<QName, Message>,
    pub port_types: HashMap<QName, PortType>,
    pub bindings: Vec<Binding>,
    pub services: Vec<Service>,
    pub schemas: SchemaSet,
}

/// What the UI needs to show for one SOAP binding ("interface" in SoapUI terms).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Interface {
    pub name: String,
    pub namespace: String,
    pub soap_version: SoapVersion,
    pub endpoints: Vec<String>,
    pub operations: Vec<OperationInfo>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct OperationInfo {
    pub name: String,
    pub soap_action: String,
    pub style: Style,
    pub documentation: Option<String>,
}

fn is(node: &Node, ns: &str, name: &str) -> bool {
    node.is_element() && node.tag_name().namespace() == Some(ns) && node.tag_name().name() == name
}

fn children_in<'a, 'i>(node: Node<'a, 'i>, ns: &'static str, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(move |c| is(c, ns, name))
}

fn soap_child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<(Node<'a, 'i>, SoapVersion)> {
    node.children().find_map(|c| {
        if is(&c, SOAP11_BINDING_NS, name) {
            Some((c, SoapVersion::Soap11))
        } else if is(&c, SOAP12_BINDING_NS, name) {
            Some((c, SoapVersion::Soap12))
        } else {
            None
        }
    })
}

impl Wsdl {
    pub fn parse(bundle: &WsdlBundle) -> Result<Wsdl> {
        let mut wsdl = Wsdl::default();
        let mut visited = HashSet::new();
        let root_text = bundle.get(&bundle.root).ok_or_else(|| Error::NotWsdl(bundle.root.clone()))?;
        let doc = crate::parse_xml(&bundle.root, root_text)?;
        if !is(&doc.root_element(), WSDL_NS, "definitions") {
            return Err(Error::NotWsdl(bundle.root.clone()));
        }
        wsdl.target_namespace = doc.root_element().attribute("targetNamespace").unwrap_or("").to_string();
        wsdl.add_document(&bundle.root, bundle, &mut visited)?;
        Ok(wsdl)
    }

    fn add_document(&mut self, location: &str, bundle: &WsdlBundle, visited: &mut HashSet<String>) -> Result<()> {
        if !visited.insert(location.to_string()) {
            return Ok(());
        }
        let Some(text) = bundle.get(location) else { return Ok(()) };
        let doc = crate::parse_xml(location, text)?;
        let root = doc.root_element();
        if is(&root, XSD_NS, "schema") {
            self.schemas.add_schema(root, location, bundle, None);
            return Ok(());
        }
        if !is(&root, WSDL_NS, "definitions") {
            return Ok(());
        }
        let tns = root.attribute("targetNamespace").unwrap_or("").to_string();
        let qn = |n: Node, v: &str| QName::resolve(n, v, None);

        for child in root
            .children()
            .filter(|c| c.is_element() && c.tag_name().namespace() == Some(WSDL_NS))
        {
            match child.tag_name().name() {
                "import" => {
                    if let Some(abs) = child.attribute("location").and_then(|l| resolve_location(location, l).ok()) {
                        self.add_document(&abs, bundle, visited)?;
                    }
                }
                "types" => {
                    for schema in child.children().filter(|c| is(c, XSD_NS, "schema")) {
                        self.schemas.add_schema(schema, location, bundle, None);
                    }
                }
                "message" => {
                    let name = QName::new(tns.clone(), child.attribute("name").unwrap_or(""));
                    let parts = children_in(child, WSDL_NS, "part")
                        .map(|p| Part {
                            name: p.attribute("name").unwrap_or("").to_string(),
                            element: p.attribute("element").map(|v| qn(p, v)),
                            type_name: p.attribute("type").map(|v| qn(p, v)),
                        })
                        .collect();
                    self.messages.insert(name.clone(), Message { name, parts });
                }
                "portType" => {
                    let name = QName::new(tns.clone(), child.attribute("name").unwrap_or(""));
                    let operations = children_in(child, WSDL_NS, "operation")
                        .map(|op| PortTypeOperation {
                            name: op.attribute("name").unwrap_or("").to_string(),
                            input: children_in(op, WSDL_NS, "input")
                                .next()
                                .and_then(|i| i.attribute("message").map(|m| qn(i, m))),
                            output: children_in(op, WSDL_NS, "output")
                                .next()
                                .and_then(|o| o.attribute("message").map(|m| qn(o, m))),
                            documentation: children_in(op, WSDL_NS, "documentation")
                                .next()
                                .and_then(|d| d.text())
                                .map(|t| t.trim().to_string())
                                .filter(|t| !t.is_empty()),
                        })
                        .collect();
                    self.port_types.insert(name.clone(), PortType { name, operations });
                }
                "binding" => {
                    if let Some(b) = parse_binding(child, &tns) {
                        self.bindings.push(b);
                    }
                }
                "service" => {
                    let name = QName::new(tns.clone(), child.attribute("name").unwrap_or(""));
                    let ports = children_in(child, WSDL_NS, "port")
                        .filter_map(|p| {
                            let (addr, _) = soap_child(p, "address")?;
                            Some(Port {
                                name: p.attribute("name").unwrap_or("").to_string(),
                                binding: qn(p, p.attribute("binding")?),
                                address: addr.attribute("location").unwrap_or("").to_string(),
                            })
                        })
                        .collect();
                    self.services.push(Service { name, ports });
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// One entry per SOAP binding, with endpoints from all ports using it.
    pub fn interfaces(&self) -> Vec<Interface> {
        self.bindings
            .iter()
            .map(|b| {
                let port_type = self.port_types.get(&b.port_type);
                let mut endpoints: Vec<String> = Vec::new();
                for p in self.services.iter().flat_map(|s| &s.ports).filter(|p| p.binding == b.name) {
                    if !endpoints.contains(&p.address) {
                        endpoints.push(p.address.clone());
                    }
                }
                Interface {
                    name: b.name.local.clone(),
                    namespace: b.name.ns.clone(),
                    soap_version: b.soap_version,
                    endpoints,
                    operations: b
                        .operations
                        .iter()
                        .map(|o| OperationInfo {
                            name: o.name.clone(),
                            soap_action: o.soap_action.clone(),
                            style: o.style,
                            documentation: port_type
                                .and_then(|pt| pt.operations.iter().find(|p| p.name == o.name))
                                .and_then(|p| p.documentation.clone()),
                        })
                        .collect(),
                }
            })
            .collect()
    }

    pub fn binding(&self, name: &str) -> Result<&Binding> {
        self.bindings
            .iter()
            .find(|b| b.name.local == name)
            .ok_or_else(|| Error::BindingNotFound(name.to_string()))
    }

    /// Generate a sample request envelope for `operation` of binding `interface`.
    pub fn sample_request(&self, interface: &str, operation: &str, opts: &SampleOptions) -> Result<String> {
        let binding = self.binding(interface)?;
        let op = binding
            .operations
            .iter()
            .find(|o| o.name == operation)
            .ok_or_else(|| Error::OperationNotFound(operation.to_string()))?;
        let pt_op = self
            .port_types
            .get(&binding.port_type)
            .and_then(|pt| pt.operations.iter().find(|o| o.name == operation));
        let input_msg = pt_op.and_then(|o| o.input.as_ref()).and_then(|m| self.messages.get(m));
        Ok(sample::generate_request(self, binding, op, input_msg, opts))
    }

    /// Generate the expected response envelope (output message) of `operation`.
    pub fn sample_response(&self, interface: &str, operation: &str, opts: &SampleOptions) -> Result<String> {
        let binding = self.binding(interface)?;
        let op = binding
            .operations
            .iter()
            .find(|o| o.name == operation)
            .ok_or_else(|| Error::OperationNotFound(operation.to_string()))?;
        let output_msg = self
            .port_types
            .get(&binding.port_type)
            .and_then(|pt| pt.operations.iter().find(|o| o.name == operation))
            .and_then(|o| o.output.as_ref())
            .and_then(|m| self.messages.get(m));
        // Reuse the request generator: body = output message, RPC wrapper = "<op>Response".
        let as_output = BindingOperation {
            name: format!("{}Response", op.name),
            input: op.output.clone(),
            input_headers: Vec::new(),
            ..op.clone()
        };
        Ok(sample::generate_request(self, binding, &as_output, output_msg, opts))
    }
}

fn parse_binding(node: Node, tns: &str) -> Option<Binding> {
    let (soap_binding, version) = soap_child(node, "binding")?;
    let default_style = match soap_binding.attribute("style") {
        Some("rpc") => Style::Rpc,
        _ => Style::Document,
    };
    let operations = children_in(node, WSDL_NS, "operation")
        .map(|op| {
            let soap_op = soap_child(op, "operation").map(|(n, _)| n);
            let style = match soap_op.and_then(|n| n.attribute("style")) {
                Some("rpc") => Style::Rpc,
                Some("document") => Style::Document,
                _ => default_style,
            };
            let input = children_in(op, WSDL_NS, "input").next();
            let body = input.and_then(|i| soap_child(i, "body")).map(|(n, _)| n);
            let input_headers = input
                .map(|i| {
                    i.children()
                        .filter(|c| is(c, SOAP11_BINDING_NS, "header") || is(c, SOAP12_BINDING_NS, "header"))
                        .filter_map(|h| {
                            Some(HeaderInfo {
                                message: QName::resolve(h, h.attribute("message")?, None),
                                part: h.attribute("part")?.to_string(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let body_info = |b: Option<Node>| BodyInfo {
                parts: b
                    .and_then(|b| b.attribute("parts"))
                    .map(|p| p.split_whitespace().map(String::from).collect()),
                namespace: b.and_then(|b| b.attribute("namespace")).map(String::from),
            };
            let output_body = children_in(op, WSDL_NS, "output")
                .next()
                .and_then(|o| soap_child(o, "body"))
                .map(|(n, _)| n);
            BindingOperation {
                name: op.attribute("name").unwrap_or("").to_string(),
                soap_action: soap_op.and_then(|n| n.attribute("soapAction")).unwrap_or("").to_string(),
                style,
                input: body_info(body),
                output: body_info(output_body),
                input_headers,
            }
        })
        .collect();
    Some(Binding {
        name: QName::new(tns, node.attribute("name").unwrap_or("")),
        port_type: QName::resolve(node, node.attribute("type")?, None),
        soap_version: version,
        operations,
    })
}
