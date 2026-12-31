//! JSON-Objekte lesen und schreiben, Ausgabe im Format von Pythons `json.dumps(indent=2)` mit `ensure_ascii`.
//!
//! Zeilenenden sind `\r\n`, am Ende steht ein weiteres `\r\n`, so wie Python
//! es unter Windows im Textmodus schreibt.

use serde_json::{Map, Value};
use std::path::Path;

/// Fehlt die Datei oder steht kein Objekt darin, ist das Ergebnis leer. Ein BOM ist erlaubt.
pub fn read_object(path: &Path) -> Map<String, Value> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// Schreibt in einem Schritt: wer die Datei gerade liest, sieht den alten oder den neuen Stand, nie einen halben.
pub fn write_file(path: &Path, text: &str) -> std::io::Result<()> {
    let mut new = path.as_os_str().to_owned();
    new.push(format!(".neu{}", std::process::id()));
    std::fs::write(&new, text).and_then(|()| std::fs::rename(&new, path)).inspect_err(|_| {
        let _ = std::fs::remove_file(&new);
    })
}

/// Ändert ein JSON-Objekt auf der Platte. Eine kaputte Datei bleibt als `<Name>.defekt` erhalten, eine
/// gerade nicht lesbare wird nicht angefasst.
pub fn update_object(path: &Path, change: impl FnOnce(&mut Map<String, Value>)) -> std::io::Result<()> {
    let bytes = match std::fs::read(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => b"{}".to_vec(),
        other => other?,
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut all = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(m)) => m,
        _ => {
            let mut broken = path.as_os_str().to_owned();
            broken.push(".defekt");
            std::fs::rename(path, broken)?;
            Map::new()
        }
    };
    change(&mut all);
    write_file(path, &to_python_json(&Value::Object(all)))
}

pub fn to_python_json(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, 0, &mut out);
    out.push_str("\r\n");
    out
}

fn indent(level: usize, out: &mut String) {
    for _ in 0..level {
        out.push_str("  ");
    }
}

fn write_value(value: &Value, level: usize, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => write_string(s, out),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\r\n");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\r\n");
                }
                indent(level + 1, out);
                write_value(item, level + 1, out);
            }
            out.push_str("\r\n");
            indent(level, out);
            out.push(']');
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\r\n");
            for (i, (key, item)) in map.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\r\n");
                }
                indent(level + 1, out);
                write_string(key, out);
                out.push_str(": ");
                write_value(item, level + 1, out);
            }
            out.push_str("\r\n");
            indent(level, out);
            out.push('}');
        }
    }
}

fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 || (c as u32) >= 0x7f => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04x}", unit));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_files_are_kept() {
        let dir = crate::testutil::testdir("json_update");
        let path = dir.join("a.json");
        let set = |k: &str| update_object(&path, |m| drop(m.insert(k.into(), Value::from(1))));
        set("x").unwrap();
        set("y").unwrap();
        assert_eq!(read_object(&path).len(), 2);
        std::fs::write(&path, "{\"x\": 1,}").unwrap();
        set("z").unwrap();
        assert_eq!((read_object(&path).len(), std::fs::read_to_string(dir.join("a.json.defekt")).unwrap().as_str()), (1, "{\"x\": 1,}"));
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        assert!(set("q").is_err());
        drop(held);
        assert!(read_object(&path).contains_key("z"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "keine Reste");
    }
}
