//! Hauptordner der Anwendungen. Ohne Eintrag in `Portaject.json` liegt jede in ihrem Standardordner neben der Übersicht. Mit Eintrag
//! liegt sie woanders, dort zeigt eine kleine Datei zurück.

use crate::json_out::{read_object, to_python_json, update_object, write_file};
use serde_json::{json, Map, Value};
use std::path::{Component, Path, PathBuf};

pub const OVERVIEW: &str = "Portaject.json";
/// Zeigt vom Hauptordner zur Übersicht
pub const BACK: &str = "portaject-ordner.json";
const KEY: &str = "hauptordner";
const BACK_KEY: &str = "portaject";

/// Ohne `.`, `..` und Schrägstrich am Ende.
pub fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

pub fn same(a: &Path, b: &Path) -> bool {
    let text = |p: &Path| tidy(p).to_string_lossy().to_lowercase();
    text(a) == text(b) || std::fs::canonicalize(a).is_ok_and(|a| std::fs::canonicalize(b).is_ok_and(|b| a == b))
}

/// Der wirkliche Ort in der Schreibweise des Datenträgers, ohne Junctions. Was es nicht gibt, bleibt wie angegeben.
fn real(path: &Path) -> PathBuf {
    let Ok(real) = std::fs::canonicalize(path) else { return tidy(path) };
    let text = real.to_string_lossy();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}").into(),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).into(),
    }
}

fn entries(base: &Path) -> Map<String, Value> {
    match read_object(&base.join(OVERVIEW)).remove(KEY) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// Eigener Hauptordner, wie eingetragen. `name` ist der Standardordner.
pub fn own(base: &Path, name: &str) -> Option<String> {
    entries(base).get(name).and_then(Value::as_str).map(str::trim).filter(|d| !d.is_empty()).map(String::from)
}

pub fn root(base: &Path, name: &str) -> PathBuf {
    own(base, name).map_or_else(|| base.join(name), |d| tidy(&base.join(d)))
}

/// Ordner der Übersicht, zu der ein Hauptordner gehört. Ein Rückverweis gilt nur, wenn sie ihn auch kennt.
pub fn base(root: &Path) -> PathBuf {
    let file = read_object(&root.join(BACK));
    // Der Verweis gilt ab dem wirklichen Ort, `root` kann hinter einer Junction liegen
    let mut back = file.get(BACK_KEY).and_then(Value::as_str).into_iter().flat_map(|d| [root.into(), real(root)].map(|r| tidy(&r.join(d))));
    let known = |b: &PathBuf| entries(b).values().filter_map(Value::as_str).any(|d| same(&b.join(d), root));
    back.find(known).unwrap_or_else(|| root.parent().unwrap_or(root).into())
}

/// Der Ordner, mit dem ein Programm im Ordner `here` arbeitet: liegt es noch im Standardordner, im eingetragenen.
pub fn from_program(here: PathBuf, name: &str) -> PathBuf {
    let base = base(&here);
    if own(&base, name).is_some() && same(&here, &base.join(name)) { root(&base, name) } else { here }
}

/// Wie der Hauptordner in der Datei steht: unter der Übersicht relativ, auf demselben Laufwerk ohne dessen Buchstaben. So übersteht er
/// einen Stick mit neuem Buchstaben und eine Übersicht, die auf dem Laufwerk umzieht.
fn stored(base: &Path, full: &Path) -> PathBuf {
    let (a, b): (Vec<_>, Vec<_>) = (base.components().collect(), full.components().collect());
    let common = a.iter().zip(&b).take_while(|(x, y)| x.as_os_str().eq_ignore_ascii_case(y.as_os_str())).count();
    if common == a.len() && b.len() > common {
        b[common..].iter().collect()
    } else if common >= 2 {
        b[1..].iter().collect()
    } else {
        full.into()
    }
}

/// Speichert den Hauptordner, der Standard wird nicht vermerkt.
pub fn save(base: &Path, name: &str, dir: &str) -> std::io::Result<()> {
    let dir = dir.trim();
    let standard = dir.is_empty() || same(&base.join(dir), &base.join(name));
    let (typed, real) = (tidy(&base.join(dir)), real(&base.join(dir)));
    // Firefox bildet seine Kennung aus dem Pfad, dafür zählt die Schreibweise
    let full = if real.to_string_lossy().to_lowercase() == typed.to_string_lossy().to_lowercase() { real } else { typed };
    let dir = stored(base, &full).to_string_lossy().into_owned();
    update_object(&base.join(OVERVIEW), |all| {
        let list = all.entry(KEY).or_insert_with(|| json!({}));
        if !list.is_object() {
            *list = json!({});
        }
        if let Some(list) = list.as_object_mut() {
            if standard {
                list.shift_remove(name);
            } else {
                list.insert(name.into(), dir.into());
            }
            if list.is_empty() {
                all.shift_remove(KEY);
            }
        }
    })
}

/// Auf demselben Laufwerk relativ, ein Stick wechselt gern den Buchstaben.
fn relative(from: &Path, to: &Path) -> PathBuf {
    let (a, b): (Vec<_>, Vec<_>) = (from.components().collect(), to.components().collect());
    let eq = |x: &Component, y: &Component| x.as_os_str().eq_ignore_ascii_case(y.as_os_str());
    let common = a.iter().zip(&b).take_while(|(x, y)| eq(x, y)).count();
    // Laufwerk und Wurzel müssen gleich sein
    if common < 2 {
        return to.into();
    }
    std::iter::repeat_n(Component::ParentDir, a.len() - common).chain(b[common..].iter().copied()).collect()
}

/// Schreibt den Rückverweis, wenn er fehlt oder nicht mehr stimmt.
pub fn link_back(base: &Path, root: &Path) -> std::io::Result<()> {
    let (file, want) = (root.join(BACK), relative(&real(root), &real(base)).to_string_lossy().into_owned());
    if read_object(&file).get(BACK_KEY).and_then(Value::as_str) == Some(&want) {
        return Ok(());
    }
    write_file(&file, &to_python_json(&json!({ BACK_KEY: want })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;

    #[test]
    fn there_and_back() {
        let all = testdir("places");
        let (base, far) = (all.join("Portaject"), all.join("Internet").join("Brave_portable"));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::create_dir_all(&far).unwrap();
        assert_eq!((root(&base, "Brave"), super::base(&base.join("Brave"))), (base.join("Brave"), base.clone()), "ohne Eintrag wie immer");
        std::fs::write(base.join(OVERVIEW), r#"{"ansicht": {"sprache": "en-US"}}"#).unwrap();
        save(&base, "Brave", &format!(" {} ", far.display())).unwrap();
        assert_eq!(root(&base, "Brave"), far);
        assert_eq!(super::base(&far), all.join("Internet"), "noch kein Rückverweis");
        link_back(&base, &far).unwrap();
        assert_eq!(super::base(&far), base);
        assert!(std::fs::read_to_string(far.join(BACK)).unwrap().contains(r"..\\..\\Portaject"));
        // Das Programm im Standardordner arbeitet mit dem eingetragenen, eines woanders bleibt bei sich
        assert_eq!(from_program(base.join("brave"), "Brave"), far);
        assert_eq!(from_program(far.clone(), "Brave"), far);
        assert_eq!(from_program(base.join("Brave2"), "Brave"), base.join("Brave2"));
        // Relativ, und zurück auf Standard
        save(&base, "Brave", r"..\Internet\x\..\Brave_portable\").unwrap();
        assert_eq!((root(&base, "Brave"), super::base(&far)), (far.clone(), base.clone()));
        save(&base, "Brave", "brave").unwrap();
        assert_eq!(root(&base, "Brave"), base.join("Brave"));
        assert_eq!(super::base(&far), all.join("Internet"), "nicht mehr eingetragen");
        let file = read_object(&base.join(OVERVIEW));
        assert!(file.get(KEY).is_none() && file["ansicht"]["sprache"] == "en-US");
    }

    #[test]
    fn survives_a_new_drive_letter() {
        let s = |a: &str, b: &str| stored(Path::new(a), Path::new(b)).to_string_lossy().into_owned();
        assert_eq!(s(r"E:\Portaject", r"e:\Internet\Brave"), r"\Internet\Brave");
        assert_eq!(s(r"E:\Portaject", r"E:\portaject\Internet\Brave"), r"Internet\Brave");
        assert_eq!(s(r"E:\Portaject", r"D:\Brave"), r"D:\Brave");
        assert_eq!(s(r"\\a\b\Portaject", r"\\a\b\Brave"), r"\Brave");
        assert_eq!(tidy(&Path::new(r"F:\Portaject").join(r"\Internet\Brave")), Path::new(r"F:\Internet\Brave"));
        let base = testdir("places_letter").join("Portaject");
        let far = base.with_file_name("Weit");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::create_dir_all(&far).unwrap();
        save(&base, "Brave", &far.to_string_lossy().to_uppercase()).unwrap();
        assert!(own(&base, "Brave").is_some_and(|d| d.starts_with('\\') && d.ends_with("Weit")), "ohne Buchstaben, wie auf der Platte");
        assert_eq!(root(&base, "Brave"), far);
    }

    /// Starter lösen ihren eigenen Ort auf, die Übersicht kennt den Weg durch die Junction.
    #[test]
    fn behind_a_junction() {
        let all = testdir("places_junction");
        let (base, deep, link) = (all.join("Portaject"), all.join("a").join("b").join("c"), all.join("Link"));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::create_dir_all(deep.join("Brave")).unwrap();
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&deep).output().unwrap();
        assert!(made.status.success(), "{made:?}");
        save(&base, "Brave", &link.join("Brave").to_string_lossy()).unwrap();
        link_back(&base, &link.join("Brave")).unwrap();
        assert_eq!((super::base(&link.join("Brave")), super::base(&deep.join("Brave"))), (base.clone(), base));
        std::fs::remove_dir(&link).unwrap();
    }

    #[test]
    fn relative_only_on_one_drive() {
        let r = |a: &str, b: &str| relative(Path::new(a), Path::new(b)).to_string_lossy().into_owned();
        assert_eq!(r(r"D:\Internet\Brave", r"d:\Portaject"), r"..\..\Portaject");
        assert_eq!(r(r"D:\Portaject\Mein\Brave", r"D:\Portaject"), r"..\..");
        assert_eq!(r(r"E:\Brave", r"D:\Portaject"), r"D:\Portaject");
        assert_eq!(r(r"\\a\b\Brave", r"\\a\c\Portaject"), r"\\a\c\Portaject");
    }
}
