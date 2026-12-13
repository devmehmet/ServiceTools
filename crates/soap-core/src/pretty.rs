//! Lossless-ish XML pretty printer: keeps tags/attributes as written, re-indents
//! element structure, and keeps text-only elements on one line.

use xmlparser::{ElementEnd, Token, Tokenizer};

enum Item<'a> {
    Open { name: &'a str, attrs: Vec<&'a str>, empty: bool },
    Close(&'a str),
    Text(&'a str),
    Other(&'a str),
}

/// Pretty-print `xml`. On parse errors the input is returned unchanged.
pub fn pretty_print(xml: &str, indent: &str) -> String {
    match tokenize(xml) {
        Some(items) => render(&items, indent),
        None => xml.to_string(),
    }
}

fn tokenize(xml: &str) -> Option<Vec<Item<'_>>> {
    let mut items = Vec::new();
    let mut current: Option<(&str, Vec<&str>)> = None;
    for token in Tokenizer::from(xml) {
        match token.ok()? {
            Token::ElementStart { span, .. } => {
                current = Some((&span.as_str()[1..], Vec::new()));
            }
            Token::Attribute { span, .. } => {
                current.as_mut()?.1.push(span.as_str());
            }
            Token::ElementEnd { end, span } => match end {
                ElementEnd::Open => {
                    let (name, attrs) = current.take()?;
                    items.push(Item::Open { name, attrs, empty: false });
                }
                ElementEnd::Empty => {
                    let (name, attrs) = current.take()?;
                    items.push(Item::Open { name, attrs, empty: true });
                }
                ElementEnd::Close(..) => {
                    let s = span.as_str();
                    items.push(Item::Close(s[2..s.len() - 1].trim()));
                }
            },
            Token::Text { text } => items.push(Item::Text(text.as_str())),
            Token::Cdata { span, .. } => items.push(Item::Text(span.as_str())),
            Token::Declaration { span, .. }
            | Token::Comment { span, .. }
            | Token::ProcessingInstruction { span, .. }
            | Token::EmptyDtd { span, .. }
            | Token::DtdStart { span, .. }
            | Token::DtdEnd { span } => items.push(Item::Other(span.as_str())),
            Token::EntityDeclaration { .. } => {}
        }
    }
    Some(items)
}

fn render(items: &[Item], indent: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    let pad = |out: &mut String, depth: usize| {
        if !out.is_empty() {
            out.push('\n');
        }
        for _ in 0..depth {
            out.push_str(indent);
        }
    };
    let start_tag = |name: &str, attrs: &[&str], empty: bool| {
        let mut s = format!("<{name}");
        for a in attrs {
            s.push(' ');
            s.push_str(a);
        }
        s.push_str(if empty { "/>" } else { ">" });
        s
    };
    let mut i = 0;
    while i < items.len() {
        match &items[i] {
            Item::Open { name, attrs, empty } => {
                pad(&mut out, depth);
                out.push_str(&start_tag(name, attrs, *empty));
                if *empty {
                    i += 1;
                    continue;
                }
                // Text-only element (or empty open/close pair): keep on one line.
                match (items.get(i + 1), items.get(i + 2)) {
                    (Some(Item::Text(t)), Some(Item::Close(c))) => {
                        out.push_str(t);
                        out.push_str(&format!("</{c}>"));
                        i += 3;
                        continue;
                    }
                    (Some(Item::Close(c)), _) => {
                        out.push_str(&format!("</{c}>"));
                        i += 2;
                        continue;
                    }
                    _ => depth += 1,
                }
            }
            Item::Close(name) => {
                depth = depth.saturating_sub(1);
                pad(&mut out, depth);
                out.push_str(&format!("</{name}>"));
            }
            Item::Text(t) => {
                let trimmed = t.trim();
                if !trimmed.is_empty() {
                    pad(&mut out, depth);
                    out.push_str(trimmed);
                }
            }
            Item::Other(s) => {
                pad(&mut out, depth);
                out.push_str(s);
            }
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretty_prints() {
        let xml = r#"<?xml version="1.0"?><a:x xmlns:a="u"><b c="1">text</b><d/><e></e><!--c--><f><g>1</g></f></a:x>"#;
        let expected = "<?xml version=\"1.0\"?>\n<a:x xmlns:a=\"u\">\n  <b c=\"1\">text</b>\n  <d/>\n  <e></e>\n  <!--c-->\n  <f>\n    <g>1</g>\n  </f>\n</a:x>";
        assert_eq!(pretty_print(xml, "  "), expected);
    }

    #[test]
    fn returns_input_on_error() {
        assert_eq!(pretty_print("<a x=></a>", "  "), "<a x=></a>");
    }
}
