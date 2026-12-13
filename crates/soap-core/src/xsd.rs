//! A simplified, owned XML Schema model sufficient for generating sample instances.

use std::collections::{HashMap, HashSet};

use roxmltree::Node;

use crate::loader::{resolve_location, WsdlBundle};
use crate::qname::QName;

pub const XSD_NS: &str = "http://www.w3.org/2001/XMLSchema";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Occurs {
    pub min: u32,
    /// `None` means unbounded.
    pub max: Option<u32>,
}

impl Occurs {
    pub const ONE: Occurs = Occurs { min: 1, max: Some(1) };

    fn parse(node: Node) -> Occurs {
        let min = node.attribute("minOccurs").and_then(|v| v.trim().parse().ok()).unwrap_or(1);
        let max = match node.attribute("maxOccurs").map(str::trim) {
            Some("unbounded") => None,
            Some(v) => Some(v.parse().unwrap_or(1)),
            None => Some(1),
        };
        Occurs { min, max }
    }

    pub fn is_repeating(&self) -> bool {
        self.max != Some(1)
    }
}

#[derive(Clone, Debug)]
pub enum Particle {
    Element(Element),
    Sequence(Vec<Particle>, Occurs),
    Choice(Vec<Particle>, Occurs),
    All(Vec<Particle>, Occurs),
    GroupRef(QName, Occurs),
    Any(Occurs),
}

#[derive(Clone, Debug)]
pub struct Element {
    pub name: QName,
    pub kind: ElementKind,
    pub occurs: Occurs,
    pub default: Option<String>,
    pub fixed: Option<String>,
}

#[derive(Clone, Debug)]
pub enum ElementKind {
    /// `<element ref="..."/>`
    Ref(QName),
    /// `<element type="..."/>`
    Typed(QName),
    /// Anonymous type definition.
    Inline(Box<TypeDef>),
    /// No type given: xs:anyType.
    AnyType,
}

#[derive(Clone, Debug)]
pub enum TypeDef {
    Complex(ComplexType),
    Simple(SimpleType),
}

#[derive(Clone, Debug, Default)]
pub struct ComplexType {
    pub content: Content,
    pub attributes: Vec<AttrItem>,
    pub mixed: bool,
}

#[derive(Clone, Debug, Default)]
pub enum Content {
    #[default]
    Empty,
    Particle(Particle),
    /// complexContent/extension: base type content followed by own particle.
    Extension {
        base: QName,
        particle: Option<Particle>,
    },
    /// simpleContent: text value of the given simple (or simple-content complex) type.
    Simple {
        base: Option<QName>,
        inline: Option<SimpleType>,
    },
}

#[derive(Clone, Debug, Default)]
pub struct SimpleType {
    pub base: Option<QName>,
    pub enumerations: Vec<String>,
    pub inline_base: Option<Box<SimpleType>>,
}

#[derive(Clone, Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "short-lived per complex type while building samples; boxing would only add allocations"
)]
pub enum AttrItem {
    Attr(Attribute),
    GroupRef(QName),
}

#[derive(Clone, Debug)]
pub struct Attribute {
    pub name: QName,
    pub reference: Option<QName>,
    pub type_name: Option<QName>,
    pub inline: Option<SimpleType>,
    pub required: bool,
    pub prohibited: bool,
    pub default: Option<String>,
    pub fixed: Option<String>,
}

/// All schemas reachable from a WSDL, merged into global symbol tables.
#[derive(Clone, Debug, Default)]
pub struct SchemaSet {
    pub elements: HashMap<QName, Element>,
    pub types: HashMap<QName, TypeDef>,
    pub groups: HashMap<QName, Particle>,
    pub attribute_groups: HashMap<QName, Vec<AttrItem>>,
    pub attributes: HashMap<QName, Attribute>,
    visited: HashSet<(String, String)>,
}

struct Ctx {
    tns: String,
    /// Set for chameleon includes: unprefixed references resolve to the including tns.
    fallback_ns: Option<String>,
    elem_qualified: bool,
    attr_qualified: bool,
}

fn is_xsd(node: &Node, name: &str) -> bool {
    node.is_element() && node.tag_name().namespace() == Some(XSD_NS) && node.tag_name().name() == name
}

fn xsd_children<'a, 'i>(node: Node<'a, 'i>) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children()
        .filter(|n| n.is_element() && n.tag_name().namespace() == Some(XSD_NS))
}

fn child_named<'a, 'i>(node: Node<'a, 'i>, names: &[&str]) -> Option<Node<'a, 'i>> {
    xsd_children(node).find(|c| names.contains(&c.tag_name().name()))
}

impl SchemaSet {
    /// Add an `xsd:schema` element found at `location`. `inherited_tns` is set for includes.
    pub fn add_schema(&mut self, node: Node, location: &str, bundle: &WsdlBundle, inherited_tns: Option<&str>) {
        let own_tns = node.attribute("targetNamespace");
        let tns = own_tns.or(inherited_tns).unwrap_or("").to_string();
        // Inline schemas share the WSDL's location, so key them by position as well.
        let key = (format!("{}#{}", location, node.range().start), tns.clone());
        if !self.visited.insert(key) {
            return;
        }
        let ctx = Ctx {
            fallback_ns: if own_tns.is_none() && inherited_tns.is_some() {
                Some(tns.clone())
            } else {
                None
            },
            elem_qualified: node.attribute("elementFormDefault") == Some("qualified"),
            attr_qualified: node.attribute("attributeFormDefault") == Some("qualified"),
            tns,
        };

        for child in xsd_children(node) {
            let kind = child.tag_name().name();
            match kind {
                "include" | "redefine" | "import" => {
                    if let Some(abs) = child
                        .attribute("schemaLocation")
                        .and_then(|rel| resolve_location(location, rel).ok())
                    {
                        if let Some(text) = bundle.get(&abs) {
                            if let Ok(doc) = crate::parse_xml(&abs, text) {
                                let root = doc.root_element();
                                if is_xsd(&root, "schema") {
                                    let inherit = if kind == "import" { None } else { Some(ctx.tns.as_str()) };
                                    self.add_schema(root, &abs, bundle, inherit);
                                }
                            }
                        }
                    }
                    if kind == "redefine" {
                        // Redefinitions override the included definitions.
                        for r in xsd_children(child) {
                            self.add_global(r, &ctx);
                        }
                    }
                }
                _ => self.add_global(child, &ctx),
            }
        }
    }

    fn add_global(&mut self, node: Node, ctx: &Ctx) {
        let Some(name) = node.attribute("name") else { return };
        let qn = QName::new(ctx.tns.clone(), name);
        match node.tag_name().name() {
            "element" => {
                self.elements.insert(qn, parse_element(node, ctx, true));
            }
            "complexType" => {
                self.types.insert(qn, TypeDef::Complex(parse_complex(node, ctx)));
            }
            "simpleType" => {
                self.types.insert(qn, TypeDef::Simple(parse_simple(node, ctx)));
            }
            "group" => {
                if let Some(p) = xsd_children(node).find_map(|c| parse_particle(c, ctx)) {
                    self.groups.insert(qn, p);
                }
            }
            "attributeGroup" => {
                self.attribute_groups.insert(qn, parse_attr_items(node, ctx));
            }
            "attribute" => {
                self.attributes.insert(qn, parse_attribute(node, ctx, true));
            }
            _ => {}
        }
    }
}

fn qref(node: Node, value: &str, ctx: &Ctx) -> QName {
    QName::resolve(node, value, ctx.fallback_ns.as_deref())
}

fn parse_element(node: Node, ctx: &Ctx, global: bool) -> Element {
    let occurs = if global { Occurs::ONE } else { Occurs::parse(node) };
    let default = node.attribute("default").map(String::from);
    let fixed = node.attribute("fixed").map(String::from);
    if let Some(r) = node.attribute("ref") {
        let q = qref(node, r, ctx);
        return Element {
            name: q.clone(),
            kind: ElementKind::Ref(q),
            occurs,
            default,
            fixed,
        };
    }
    let local = node.attribute("name").unwrap_or("element");
    let qualified = global
        || match node.attribute("form") {
            Some(f) => f == "qualified",
            None => ctx.elem_qualified,
        };
    let ns = if qualified { ctx.tns.clone() } else { String::new() };
    let kind = if let Some(t) = node.attribute("type") {
        ElementKind::Typed(qref(node, t, ctx))
    } else if let Some(ct) = child_named(node, &["complexType"]) {
        ElementKind::Inline(Box::new(TypeDef::Complex(parse_complex(ct, ctx))))
    } else if let Some(st) = child_named(node, &["simpleType"]) {
        ElementKind::Inline(Box::new(TypeDef::Simple(parse_simple(st, ctx))))
    } else {
        ElementKind::AnyType
    };
    Element {
        name: QName::new(ns, local),
        kind,
        occurs,
        default,
        fixed,
    }
}

fn parse_particle(node: Node, ctx: &Ctx) -> Option<Particle> {
    let occurs = Occurs::parse(node);
    let kids = |n: Node| xsd_children(n).filter_map(|c| parse_particle(c, ctx)).collect();
    Some(match node.tag_name().name() {
        "element" => Particle::Element(parse_element(node, ctx, false)),
        "sequence" => Particle::Sequence(kids(node), occurs),
        "choice" => Particle::Choice(kids(node), occurs),
        "all" => Particle::All(kids(node), occurs),
        "group" => Particle::GroupRef(qref(node, node.attribute("ref")?, ctx), occurs),
        "any" => Particle::Any(occurs),
        _ => return None,
    })
}

fn parse_attr_items(node: Node, ctx: &Ctx) -> Vec<AttrItem> {
    xsd_children(node)
        .filter_map(|c| match c.tag_name().name() {
            "attribute" => Some(AttrItem::Attr(parse_attribute(c, ctx, false))),
            "attributeGroup" => c.attribute("ref").map(|r| AttrItem::GroupRef(qref(c, r, ctx))),
            _ => None,
        })
        .collect()
}

fn find_particle(node: Node, ctx: &Ctx) -> Option<Particle> {
    child_named(node, &["sequence", "choice", "all", "group"]).and_then(|c| parse_particle(c, ctx))
}

fn parse_complex(node: Node, ctx: &Ctx) -> ComplexType {
    let mixed = node.attribute("mixed") == Some("true");
    let mut ct = ComplexType {
        mixed,
        ..Default::default()
    };
    if let Some(sc) = child_named(node, &["simpleContent"]) {
        if let Some(d) = child_named(sc, &["extension", "restriction"]) {
            let base = d.attribute("base").map(|b| qref(d, b, ctx));
            let inline = child_named(d, &["simpleType"]).map(|s| parse_simple(s, ctx)).or_else(|| {
                // A restriction with enumeration facets directly inside.
                let st = parse_simple_facets(d, ctx);
                (!st.enumerations.is_empty()).then_some(st)
            });
            ct.content = Content::Simple { base, inline };
            ct.attributes = parse_attr_items(d, ctx);
        }
        return ct;
    }
    if let Some(cc) = child_named(node, &["complexContent"]) {
        ct.mixed |= cc.attribute("mixed") == Some("true");
        if let Some(d) = child_named(cc, &["extension", "restriction"]) {
            let particle = find_particle(d, ctx);
            ct.attributes = parse_attr_items(d, ctx);
            let base = d.attribute("base").map(|b| qref(d, b, ctx));
            ct.content = match (d.tag_name().name(), base) {
                ("extension", Some(base)) => Content::Extension { base, particle },
                _ => particle.map(Content::Particle).unwrap_or_default(),
            };
        }
        return ct;
    }
    ct.content = find_particle(node, ctx).map(Content::Particle).unwrap_or_default();
    ct.attributes = parse_attr_items(node, ctx);
    ct
}

fn parse_simple_facets(restriction: Node, ctx: &Ctx) -> SimpleType {
    SimpleType {
        base: restriction.attribute("base").map(|b| qref(restriction, b, ctx)),
        enumerations: xsd_children(restriction)
            .filter(|c| c.tag_name().name() == "enumeration")
            .filter_map(|c| c.attribute("value").map(String::from))
            .collect(),
        inline_base: child_named(restriction, &["simpleType"]).map(|s| Box::new(parse_simple(s, ctx))),
    }
}

fn parse_simple(node: Node, ctx: &Ctx) -> SimpleType {
    for child in xsd_children(node) {
        match child.tag_name().name() {
            "restriction" => return parse_simple_facets(child, ctx),
            "list" => {
                return SimpleType {
                    base: child.attribute("itemType").map(|t| qref(child, t, ctx)),
                    ..Default::default()
                }
            }
            "union" => {
                let first = child
                    .attribute("memberTypes")
                    .and_then(|m| m.split_whitespace().next())
                    .map(|t| qref(child, t, ctx));
                return SimpleType {
                    base: first,
                    inline_base: child_named(child, &["simpleType"]).map(|s| Box::new(parse_simple(s, ctx))),
                    ..Default::default()
                };
            }
            _ => {}
        }
    }
    SimpleType::default()
}

fn parse_attribute(node: Node, ctx: &Ctx, global: bool) -> Attribute {
    let reference = node.attribute("ref").map(|r| qref(node, r, ctx));
    let local = node.attribute("name").unwrap_or("attr");
    let qualified = global
        || match node.attribute("form") {
            Some(f) => f == "qualified",
            None => ctx.attr_qualified,
        };
    let use_ = node.attribute("use").unwrap_or("optional");
    Attribute {
        name: reference
            .clone()
            .unwrap_or_else(|| QName::new(if qualified { ctx.tns.clone() } else { String::new() }, local)),
        reference,
        type_name: node.attribute("type").map(|t| qref(node, t, ctx)),
        inline: child_named(node, &["simpleType"]).map(|s| parse_simple(s, ctx)),
        required: use_ == "required",
        prohibited: use_ == "prohibited",
        default: node.attribute("default").map(String::from),
        fixed: node.attribute("fixed").map(String::from),
    }
}
