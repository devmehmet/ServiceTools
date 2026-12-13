//! `${name}` variable substitution.

/// Replace `${name}` occurrences using `lookup`. Unknown variables are left
/// untouched and reported. `$${` produces a literal `${`.
pub fn substitute(text: &str, lookup: impl Fn(&str) -> Option<String>) -> (String, Vec<String>) {
    let mut out = String::with_capacity(text.len());
    let mut missing = Vec::new();
    let mut rest = text;
    while let Some(pos) = rest.find("${") {
        if rest[..pos].ends_with('$') {
            out.push_str(&rest[..pos - 1]);
            out.push_str("${");
            rest = &rest[pos + 2..];
            continue;
        }
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 2..];
        match after.find('}') {
            Some(end) => {
                let name = after[..end].trim();
                match lookup(name) {
                    Some(v) => out.push_str(&v),
                    None => {
                        if !missing.iter().any(|m| m == name) {
                            missing.push(name.to_string());
                        }
                        out.push_str(&rest[pos..pos + 2 + end + 1]);
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[pos..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    (out, missing)
}

/// Variable names referenced in `text`.
pub fn referenced(text: &str) -> Vec<String> {
    let (_, names) = substitute(text, |_| None);
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substitutes() {
        let (out, missing) = substitute("a=${x}, b=${ y }, c=${z}, d=$${x}, e=${open", |n| match n {
            "x" => Some("1".into()),
            "y" => Some("2".into()),
            _ => None,
        });
        assert_eq!(out, "a=1, b=2, c=${z}, d=${x}, e=${open");
        assert_eq!(missing, vec!["z"]);
    }
}
