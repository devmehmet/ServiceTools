//! SoapUI-style sample request generation from a WSDL operation.

use crate::qname::QName;
use crate::wsdl::{Binding, BindingOperation, Message, Part, Style, Wsdl};
use crate::xsd::{AttrItem, Attribute, ComplexType, Content, Element, ElementKind, Particle, SchemaSet, SimpleType, TypeDef, XSD_NS};

#[derive(Clone, Debug)]
pub struct SampleOptions {
    /// Emit `<!--Optional:-->` style comments.
    pub comments: bool,
    /// Include optional elements (minOccurs=0).
    pub include_optional: bool,
    /// How many times the same named type may be expanded on one path.
    pub max_recursion: usize,
    pub max_depth: usize,
    pub indent: &'static str,
}

impl Default for SampleOptions {
    fn default() -> Self {
        SampleOptions {
            comments: true,
            include_optional: true,
            max_recursion: 1,
            max_depth: 32,
            indent: "   ",
        }
    }
}

/// Assigns stable prefixes to namespaces used in the generated document.
#[derive(Default)]
struct Namespaces {
    list: Vec<(String, String)>, // (prefix, uri)
}

impl Namespaces {
    fn prefix_for(&mut self, uri: &str) -> String {
        if let Some((p, _)) = self.list.iter().find(|(_, u)| u == uri) {
            return p.clone();
        }
        let base = derive_prefix(uri);
        let mut candidate = base.clone();
        let mut n = 1;
        while self.list.iter().any(|(p, _)| *p == candidate) {
            candidate = format!("{base}{n}");
            n += 1;
        }
        self.list.push((candidate.clone(), uri.to_string()));
        candidate
    }
}

fn derive_prefix(uri: &str) -> String {
    let segment = uri
        .trim_end_matches(['/', '#'])
        .rsplit(['/', ':'])
        .find(|s| {
            // Skip version-like segments such as "v2" or "1.0".
            let is_version = s.trim_start_matches(['v', 'V']).chars().all(|c| c.is_ascii_digit() || c == '.');
            !is_version && s.chars().any(|c| c.is_ascii_alphabetic())
        })
        .unwrap_or("");
    let letters: String = segment
        .chars()
        .skip_while(|c| !c.is_ascii_alphabetic())
        .take_while(|c| c.is_ascii_alphabetic())
        .take(3)
        .collect::<String>()
        .to_ascii_lowercase();
    if letters.is_empty() || letters.starts_with("xml") || letters == "soa" {
        "ns".to_string()
    } else {
        letters
    }
}

struct Gen<'a> {
    schemas: &'a SchemaSet,
    opts: &'a SampleOptions,
    ns: Namespaces,
    out: String,
    type_stack: Vec<QName>,
}

impl<'a> Gen<'a> {
    fn line(&mut self, depth: usize, text: &str) {
        for _ in 0..depth {
            self.out.push_str(self.opts.indent);
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn comment(&mut self, depth: usize, text: &str) {
        if self.opts.comments {
            self.line(depth, &format!("<!--{text}-->"));
        }
    }

    fn tag(&mut self, name: &QName) -> String {
        if name.ns.is_empty() {
            name.local.clone()
        } else {
            format!("{}:{}", self.ns.prefix_for(&name.ns), name.local)
        }
    }

    fn occurs_comment(&mut self, depth: usize, min: u32, max: Option<u32>) -> bool {
        if min == 0 && !self.opts.include_optional {
            return false;
        }
        match (min, max) {
            (0, Some(1)) => self.comment(depth, "Optional:"),
            (0, _) => self.comment(depth, "Zero or more repetitions:"),
            (1, Some(1)) => {}
            (m, _) => self.comment(depth, &format!("{m} or more repetitions:")),
        }
        true
    }

    fn element(&mut self, el: &Element, depth: usize) {
        // Resolve references to global elements.
        let resolved;
        let (name, kind, default, fixed) = match &el.kind {
            ElementKind::Ref(q) => match self.schemas.elements.get(q) {
                Some(g) => {
                    resolved = g.clone();
                    (&resolved.name, &resolved.kind, resolved.default.as_ref(), resolved.fixed.as_ref())
                }
                None => {
                    if self.occurs_comment(depth, el.occurs.min, el.occurs.max) {
                        let tag = self.tag(q);
                        self.line(depth, &format!("<{tag}>?</{tag}>"));
                    }
                    return;
                }
            },
            k => (&el.name, k, el.default.as_ref(), el.fixed.as_ref()),
        };
        if !self.occurs_comment(depth, el.occurs.min, el.occurs.max) {
            return;
        }
        let tag = self.tag(name);
        let given_value = fixed.or(default).map(|s| crate::xml_escape(s));

        match kind {
            ElementKind::Typed(q) if q.ns == XSD_NS => {
                let v = given_value.unwrap_or_else(|| "?".into());
                self.line(depth, &format!("<{tag}>{v}</{tag}>"));
            }
            ElementKind::Typed(q) => {
                let q = q.clone();
                match self.schemas.types.get(&q) {
                    Some(TypeDef::Simple(st)) => {
                        let v = given_value.unwrap_or_else(|| self.simple_value(st));
                        self.line(depth, &format!("<{tag}>{v}</{tag}>"));
                    }
                    Some(TypeDef::Complex(ct)) => {
                        let recursion = self.type_stack.iter().filter(|t| **t == q).count();
                        if recursion > self.opts.max_recursion || depth > self.opts.max_depth {
                            self.line(depth, &format!("<{tag}/>"));
                            return;
                        }
                        self.type_stack.push(q);
                        self.complex(&tag, ct, depth);
                        self.type_stack.pop();
                    }
                    None => {
                        let v = given_value.unwrap_or_else(|| "?".into());
                        self.line(depth, &format!("<{tag}>{v}</{tag}>"));
                    }
                }
            }
            ElementKind::Inline(t) => match t.as_ref() {
                TypeDef::Simple(st) => {
                    let v = given_value.unwrap_or_else(|| self.simple_value(st));
                    self.line(depth, &format!("<{tag}>{v}</{tag}>"));
                }
                TypeDef::Complex(ct) => {
                    if depth > self.opts.max_depth {
                        self.line(depth, &format!("<{tag}/>"));
                    } else {
                        self.complex(&tag, ct, depth);
                    }
                }
            },
            ElementKind::AnyType | ElementKind::Ref(_) => {
                let v = given_value.unwrap_or_else(|| "?".into());
                self.line(depth, &format!("<{tag}>{v}</{tag}>"));
            }
        }
    }

    fn simple_value(&self, st: &SimpleType) -> String {
        if let Some(first) = st.enumerations.first() {
            return crate::xml_escape(first);
        }
        if let Some(inline) = &st.inline_base {
            return self.simple_value(inline);
        }
        if let Some(TypeDef::Simple(base)) = st.base.as_ref().and_then(|b| self.schemas.types.get(b)) {
            return self.simple_value(base);
        }
        "?".into()
    }

    /// Collect the particles and attributes of a complex type including its base types.
    fn flatten<'b>(
        &self,
        ct: &'b ComplexType,
        particles: &mut Vec<&'b Particle>,
        attrs: &mut Vec<&'b AttrItem>,
        simple: &mut Option<String>,
        guard: usize,
    ) where
        'a: 'b,
    {
        let schemas: &'a SchemaSet = self.schemas;
        if guard > 16 {
            return;
        }
        match &ct.content {
            Content::Empty => {}
            Content::Particle(p) => particles.push(p),
            Content::Extension { base, particle } => {
                if let Some(TypeDef::Complex(b)) = schemas.types.get(base) {
                    self.flatten(b, particles, attrs, simple, guard + 1);
                }
                if let Some(p) = particle {
                    particles.push(p);
                }
            }
            Content::Simple { base, inline } => {
                let value = match (inline, base.as_ref().and_then(|b| schemas.types.get(b))) {
                    (Some(st), _) => self.simple_value(st),
                    (None, Some(TypeDef::Simple(st))) => self.simple_value(st),
                    (None, Some(TypeDef::Complex(b))) => {
                        let mut s = None;
                        self.flatten(b, particles, attrs, &mut s, guard + 1);
                        s.unwrap_or_else(|| "?".into())
                    }
                    _ => "?".into(),
                };
                *simple = Some(value);
            }
        }
        attrs.extend(ct.attributes.iter());
    }

    fn attributes(&mut self, items: &[&AttrItem]) -> String {
        let mut out = String::new();
        let mut list: Vec<Attribute> = Vec::new();
        fn collect(schemas: &SchemaSet, item: &AttrItem, list: &mut Vec<Attribute>, guard: usize) {
            match item {
                AttrItem::Attr(a) => list.push(a.clone()),
                AttrItem::GroupRef(q) if guard < 16 => {
                    for i in schemas.attribute_groups.get(q).into_iter().flatten() {
                        collect(schemas, i, list, guard + 1);
                    }
                }
                AttrItem::GroupRef(_) => {}
            }
        }
        for item in items {
            collect(self.schemas, item, &mut list, 0);
        }
        for a in list {
            if a.prohibited || (!a.required && !self.opts.include_optional) {
                continue;
            }
            let global = a.reference.as_ref().and_then(|r| self.schemas.attributes.get(r));
            let value = a
                .fixed
                .clone()
                .or_else(|| a.default.clone())
                .or_else(|| global.and_then(|g| g.fixed.clone().or_else(|| g.default.clone())))
                .map(|v| crate::xml_escape(&v))
                .unwrap_or_else(|| {
                    let inline = a.inline.as_ref().or_else(|| global.and_then(|g| g.inline.as_ref()));
                    let type_name = a.type_name.as_ref().or_else(|| global.and_then(|g| g.type_name.as_ref()));
                    match (inline, type_name.and_then(|t| self.schemas.types.get(t))) {
                        (Some(st), _) => self.simple_value(st),
                        (None, Some(TypeDef::Simple(st))) => self.simple_value(st),
                        _ => "?".into(),
                    }
                });
            let name = self.tag(&a.name);
            out.push_str(&format!(" {name}=\"{value}\""));
        }
        out
    }

    fn complex(&mut self, tag: &str, ct: &ComplexType, depth: usize) {
        let mut particles = Vec::new();
        let mut attr_items = Vec::new();
        let mut simple = None;
        self.flatten(ct, &mut particles, &mut attr_items, &mut simple, 0);
        let attrs = self.attributes(&attr_items);
        if let Some(v) = simple {
            self.line(depth, &format!("<{tag}{attrs}>{v}</{tag}>"));
            return;
        }
        if particles.is_empty() {
            self.line(depth, &format!("<{tag}{attrs}/>"));
            return;
        }
        self.line(depth, &format!("<{tag}{attrs}>"));
        let start = self.out.len();
        for p in particles {
            self.particle(p, depth + 1);
        }
        if self.out.len() == start {
            // Everything was optional and skipped: collapse to an empty element.
            self.out.truncate(self.out.rfind('<').unwrap_or(0));
            self.out.truncate(self.out.trim_end_matches(' ').len());
            self.line(depth, &format!("<{tag}{attrs}/>"));
            return;
        }
        self.line(depth, &format!("</{tag}>"));
    }

    fn particle(&mut self, p: &Particle, depth: usize) {
        match p {
            Particle::Element(el) => self.element(el, depth),
            Particle::Sequence(items, _) | Particle::All(items, _) => {
                for i in items {
                    self.particle(i, depth);
                }
            }
            Particle::Choice(items, _) => {
                self.comment(depth, &format!("You have a CHOICE of the next {} items at this level", items.len()));
                for i in items {
                    self.particle(i, depth);
                }
            }
            Particle::GroupRef(q, _) => {
                if let Some(g) = self.schemas.groups.get(q) {
                    if depth <= self.opts.max_depth {
                        self.particle(&g.clone(), depth);
                    }
                }
            }
            Particle::Any(_) => self.comment(depth, "You may enter ANY elements at this point"),
        }
    }

    /// An element for a message part: either a global element or an unqualified wrapper of a type.
    fn part(&mut self, part: &Part, depth: usize) {
        let el = match (&part.element, &part.type_name) {
            (Some(e), _) => Element {
                name: e.clone(),
                kind: ElementKind::Ref(e.clone()),
                occurs: crate::xsd::Occurs::ONE,
                default: None,
                fixed: None,
            },
            (None, Some(t)) => Element {
                name: QName::new("", part.name.clone()),
                kind: ElementKind::Typed(t.clone()),
                occurs: crate::xsd::Occurs::ONE,
                default: None,
                fixed: None,
            },
            (None, None) => Element {
                name: QName::new("", part.name.clone()),
                kind: ElementKind::AnyType,
                occurs: crate::xsd::Occurs::ONE,
                default: None,
                fixed: None,
            },
        };
        self.element(&el, depth);
    }
}

pub(crate) fn generate_request(
    wsdl: &Wsdl,
    binding: &Binding,
    op: &BindingOperation,
    input: Option<&Message>,
    opts: &SampleOptions,
) -> String {
    let mut g = Gen {
        schemas: &wsdl.schemas,
        opts,
        ns: Namespaces::default(),
        out: String::new(),
        type_stack: Vec::new(),
    };
    g.ns.list.push(("soapenv".into(), binding.soap_version.envelope_ns().into()));

    // Header parts.
    let mut header = String::new();
    for h in &op.input_headers {
        if let Some(part) = wsdl
            .messages
            .get(&h.message)
            .and_then(|m| m.parts.iter().find(|p| p.name == h.part))
        {
            g.part(part, 2);
        }
    }
    std::mem::swap(&mut header, &mut g.out);

    // Body parts.
    let header_parts: Vec<&str> = op
        .input_headers
        .iter()
        .filter(|h| Some(&h.message) == input.map(|m| &m.name))
        .map(|h| h.part.as_str())
        .collect();
    let parts: Vec<&Part> = input
        .map(|m| {
            m.parts
                .iter()
                .filter(|p| match &op.input.parts {
                    Some(list) => list.contains(&p.name),
                    None => !header_parts.contains(&p.name.as_str()),
                })
                .collect()
        })
        .unwrap_or_default();
    match op.style {
        Style::Document => {
            for p in parts {
                g.part(p, 2);
            }
        }
        Style::Rpc => {
            let ns = op.input.namespace.clone().unwrap_or_else(|| wsdl.target_namespace.clone());
            let wrapper = g.tag(&QName::new(ns, op.name.clone()));
            g.line(2, &format!("<{wrapper}>"));
            for p in parts {
                g.part(p, 3);
            }
            g.line(2, &format!("</{wrapper}>"));
        }
    }
    let body = std::mem::take(&mut g.out);

    let ind = opts.indent;
    let mut out = String::from("<soapenv:Envelope");
    for (prefix, uri) in &g.ns.list {
        out.push_str(&format!(" xmlns:{prefix}=\"{}\"", crate::xml_escape(uri)));
    }
    out.push_str(">\n");
    if header.is_empty() {
        out.push_str(&format!("{ind}<soapenv:Header/>\n"));
    } else {
        out.push_str(&format!("{ind}<soapenv:Header>\n{header}{ind}</soapenv:Header>\n"));
    }
    out.push_str(&format!("{ind}<soapenv:Body>\n{body}{ind}</soapenv:Body>\n</soapenv:Envelope>"));
    out
}

#[cfg(test)]
mod tests {
    use super::derive_prefix;

    #[test]
    fn prefixes() {
        assert_eq!(derive_prefix("http://tempuri.org/"), "tem");
        assert_eq!(derive_prefix("http://www.example.com/orders/v2"), "ord");
        assert_eq!(derive_prefix("urn:acme:billing"), "bil");
        assert_eq!(derive_prefix("http://x.com/2020/"), "x");
        assert_eq!(derive_prefix(""), "ns");
    }
}
