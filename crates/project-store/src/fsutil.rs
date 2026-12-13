use std::path::Path;

use crate::{Error, Result};

/// Write via a temp file + rename so a crash never leaves a half-written file.
pub fn write_atomic(path: &Path, contents: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    let tmp = path.with_extension(format!("{}.tmp", path.extension().and_then(|e| e.to_str()).unwrap_or("")));
    std::fs::write(&tmp, contents).map_err(|e| Error::io(&tmp, e))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Error::io(path, e)
    })
}

pub fn read_text(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
    Ok(soap_core::loader::decode_text(&bytes))
}

pub fn read_yaml<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let text = read_text(path)?;
    serde_yaml_ng::from_str(&text).map_err(|e| Error::Yaml {
        path: path.display().to_string(),
        message: e.to_string(),
    })
}

pub fn write_yaml<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    let text = serde_yaml_ng::to_string(value).map_err(|e| Error::Yaml {
        path: path.display().to_string(),
        message: e.to_string(),
    })?;
    write_atomic(path, &text)
}

const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4",
    "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Names become file/directory names, so they must be valid on every OS.
pub fn validate_name(name: &str) -> Result<()> {
    let bad = name.trim().is_empty()
        || name != name.trim()
        || name.ends_with('.')
        || name.len() > 120
        || name.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        || RESERVED.contains(&name.split('.').next().unwrap_or("").to_ascii_uppercase().as_str())
        || name == "."
        || name == "..";
    if bad {
        Err(Error::InvalidName(name.to_string()))
    } else {
        Ok(())
    }
}

/// Replace characters that are not safe in file names.
pub fn sanitize(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._- ()".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim().trim_end_matches('.').to_string();
    if s.is_empty() || validate_name(&s).is_err() {
        format!("_{s}")
    } else {
        s
    }
}

/// `base`, or `base (2)`, `base (3)`… — the first one not in `existing` (case-insensitive).
pub fn unique_name(base: &str, existing: &[&str]) -> String {
    let taken = |n: &str| existing.iter().any(|e| e.eq_ignore_ascii_case(n));
    if !taken(base) {
        return base.to_string();
    }
    (2..).map(|i| format!("{base} ({i})")).find(|n| !taken(n)).unwrap()
}

/// Natural ordering: "Request 2" < "Request 10".
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn chunks(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in s.chars() {
            let d = c.is_ascii_digit();
            match out.last_mut() {
                Some((ld, buf)) if *ld == d => buf.push(c),
                _ => out.push((d, c.to_string())),
            }
        }
        out
    }
    let (ca, cb) = (chunks(&a.to_lowercase()), chunks(&b.to_lowercase()));
    for (x, y) in ca.iter().zip(cb.iter()) {
        let ord = match (x, y) {
            ((true, a), (true, b)) => {
                let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
                a.len().cmp(&b.len()).then_with(|| a.cmp(b))
            }
            ((_, a), (_, b)) => a.cmp(b),
        };
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    ca.len().cmp(&cb.len()).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(validate_name("Request 1").is_ok());
        assert!(validate_name("Müşteri sorgu").is_ok());
        for bad in ["", " a", "a/b", "a:b", "con", "NUL.txt", "x.", ".."] {
            assert!(validate_name(bad).is_err(), "{bad}");
        }
        assert_eq!(sanitize("Service.svc?wsdl"), "Service.svc_wsdl");
        assert_eq!(sanitize("CON"), "_CON");
        assert_eq!(unique_name("A", &["a", "A (2)"]), "A (3)");
    }

    #[test]
    fn natural() {
        let mut v = vec!["Request 10", "Request 2", "request 1", "Alpha"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["Alpha", "request 1", "Request 2", "Request 10"]);
    }
}
