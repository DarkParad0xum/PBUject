//! Jeder sichtbare Text steht als Paar `t("Deutsch", "English")` oder `tf(...)` im Quelltext. Dieser Test liest ihn und
//! meldet, was nur in einer Sprache da ist.

use std::path::Path;

struct Literal {
    text: String,
    line: usize,
    /// Was direkt davor steht, ohne Leerraum
    before: String,
}

/// Alle Texte einer Datei, ohne Kommentare und ohne den Testteil am Ende.
fn literals(source: &str) -> Vec<Literal> {
    let source = source.replace("\r\n", "\n");
    let source = source.split("#[cfg(test)]\nmod tests").next().unwrap();
    let c: Vec<char> = source.chars().collect();
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    let (mut out, mut i, mut line, mut code) = (Vec::new(), 0, 1, String::new());
    while i < c.len() {
        match c[i] {
            '/' if at(i + 1) == '/' => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            // Zeichen wie '"' und '\'', aber keine Lebensdauer
            '\'' if at(i + 1) == '\\' || at(i + 2) == '\'' => {
                i += if at(i + 1) == '\\' { 3 } else { 2 };
                while at(i) != '\'' && i < c.len() {
                    i += 1;
                }
                i += 1;
                code.push('\'');
            }
            'r' if (at(i + 1) == '"' || at(i + 1) == '#') && !code.ends_with(|k: char| k.is_alphanumeric() || k == '_') => {
                let hashes = c[i + 1..].iter().take_while(|k| **k == '#').count();
                if at(i + 1 + hashes) != '"' {
                    code.push('r');
                    i += 1;
                    continue;
                }
                let start = i + 2 + hashes;
                let end: Vec<char> = std::iter::once('"').chain(std::iter::repeat_n('#', hashes)).collect();
                let len = c[start..].windows(end.len()).position(|w| w == end).unwrap();
                let text: String = c[start..start + len].iter().collect();
                out.push(Literal { line, before: code.clone(), text: text.clone() });
                line += text.matches('\n').count();
                code = "\"".into();
                i = start + len + end.len();
            }
            '"' => {
                let (first, mut text) = (line, String::new());
                i += 1;
                while c[i] != '"' {
                    if c[i] == '\\' {
                        match at(i + 1) {
                            'n' => text.push('\n'),
                            // Fortsetzung in der nächsten Zeile
                            '\n' => {
                                line += 1;
                                i += 2;
                                while at(i).is_whitespace() {
                                    i += 1;
                                }
                                continue;
                            }
                            k => text.push(k),
                        }
                        i += 2;
                        continue;
                    }
                    line += usize::from(c[i] == '\n');
                    text.push(c[i]);
                    i += 1;
                }
                i += 1;
                out.push(Literal { line: first, before: code.clone(), text });
                code = "\"".into();
            }
            k => {
                line += usize::from(k == '\n');
                if !k.is_whitespace() {
                    code.push(k);
                }
                i += 1;
            }
        }
    }
    out
}

/// Endet mit einem Aufruf von `t(`, `tf(` oder `pair(`, nicht etwa `format(`.
fn opens_pair(before: &str) -> bool {
    ["t(", "tf(", "pair("].iter().any(|f| before.strip_suffix(f).is_some_and(|rest| !rest.ends_with(|c: char| c.is_alphanumeric() || c == '_')))
}

fn german(text: &str) -> bool {
    const WORDS: [&str; 34] = ["nicht", "der", "die", "das", "ist", "wird", "und", "kein", "keine", "wurde", "von", "mit", "bitte", "den", "dem", "ein", "eine", "auf", "für", "im", "zu", "zum", "oder", "fehlt", "installiert", "noch", "Fehler", "unbekannt", "ungültig", "leer", "aktuell", "fertig", "fehlgeschlagen", "abgebrochen"];
    text.chars().any(|c| "äöüßÄÖÜ".contains(c)) || text.split(|c: char| !c.is_alphanumeric()).any(|w| WORDS.iter().any(|k| k.to_lowercase() == w.to_lowercase()))
}

/// Etwas zum Lesen: mehrere Wörter oder ein großgeschriebenes. Platzhalter, Adressen, Pfade und XML zählen nicht.
fn readable(text: &str) -> bool {
    if text.contains("://") || text.contains(":\\") || text.starts_with("<?xml") {
        return false;
    }
    let text: String = text.split('{').map(|p| p.split_once('}').map_or(p, |x| x.1)).collect();
    let words: Vec<&str> = text.split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() > 2).collect();
    text.contains(' ') && words.len() > 1 || words.iter().any(|w| w.chars().next().unwrap().is_uppercase() && w.chars().skip(1).all(char::is_lowercase))
}

/// Absichtlich in beiden Sprachen gleich. Datei und Anfang des Textes.
const SAME: &[(&str, &str)] = &[
    ("config.rs", "True"),
    ("config.rs", "False"),
    ("config.rs", "None"),
    ("download.rs", "Accept-Encoding"),
    ("install.rs", "Bin"),
    ("install.rs", "Starter"),
    ("language.rs", "Portaject"),
    ("language.rs", "Thunderbird"),
    ("language.rs", "Zen"),
    ("sources/waterfox.rs", "Waterfox Setup {v}.exe"),
    ("language.rs", "Hant"),
    ("net.rs", "Content-Type"),
    ("net.rs", "Accept"),
    ("folders.rs", "Bin"),
    ("moving.rs", "Portable {name} Updater.exe"),
    ("moving.rs", "{name} Portable.exe"),
    ("policy.rs", "Preferences"),
    ("policy.rs", "Value"),
    ("policy.rs", "Status"),
    ("selfupdate.rs", "Portaject"),
    ("signature.rs", "Microsoft Corporation"),
    ("sources/brave.rs", "Google Update/"),
    ("sources/chrome.rs", "Google Update/"),
    ("sources/iron.rs", "Range"),
    ("sources/omaha.rs", "None"),
    ("sources/opera.rs", "Windows"),
    ("ui/app.rs", "their texts follow below:"),
    ("ui/app.rs", "Portaject"),
    ("ui/app.rs", "Themes"),
    ("ui/app.rs", "fehler"),
    ("ui/app.rs", "Deutsch"),
    ("ui/app.rs", "English"),
    ("ui/app.rs", "Start"),
    ("ui/guest.rs", "Portable LibreOffice Updater.exe"),
    ("ui/integrate.rs", "Portaject"),
    ("ui/integrate.rs", " Portable.exe"),
    ("ui/integrate.rs", "{title} Portable.exe"),
    ("ui/integrate.rs", "Desktop"),
    ("ui/mod.rs", "Portaject"),
    ("ui/model.rs", "Portaject"),
    ("ui/model.rs", "Ungoogled"),
    ("ui/model.rs", "Edge"),
    ("ui/model.rs", "aktuell"),
];

/// Hier stehen Eigennamen, Ordner und Schlüssel fremder Antworten: nur Deutsches fällt auf.
const NAMES: &[&str] = &["apps.rs", "extract.rs", "sources/edge.rs", "sources/nightly.rs", "taskbar.rs"];

fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let path = e.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|x| x == "rs") {
            let name = path.strip_prefix(concat!(env!("CARGO_MANIFEST_DIR"), r"\src")).unwrap().to_string_lossy().replace('\\', "/");
            out.push((name, std::fs::read_to_string(&path).unwrap()));
        }
    }
}

#[test]
fn every_text_has_both_languages() {
    let mut files = Vec::new();
    sources(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), r"\src")), &mut files);
    assert!(files.len() > 30);
    let mut bad = Vec::new();
    let mut used = vec![false; SAME.len()];
    for (file, source) in &files {
        let all = literals(source);
        let mut english = false;
        for (k, l) in all.iter().enumerate() {
            let short: String = l.text.chars().take(70).collect();
            let mut report = |what: &str| bad.push(format!("{file}:{}: {what}: {short:?}", l.line));
            if opens_pair(&l.before) {
                english = true;
                let Some(other) = all.get(k + 1).filter(|o| o.before == "\",") else {
                    report("ohne zweiten Text");
                    continue;
                };
                if l.text.matches("{}").count() != other.text.matches("{}").count() {
                    report("Platzhalter ungleich");
                }
                if other.text.trim().is_empty() && !l.text.trim().is_empty() {
                    report("englischer Text leer");
                }
                continue;
            }
            if std::mem::take(&mut english) {
                if german(&l.text) {
                    report("englischer Text klingt deutsch");
                }
                continue;
            }
            if german(&l.text) || !NAMES.contains(&file.as_str()) && readable(&l.text) {
                match SAME.iter().position(|(f, start)| f == file && l.text.starts_with(start)) {
                    Some(n) => used[n] = true,
                    None => report("nur in einer Sprache"),
                }
            }
        }
    }
    let stale: Vec<_> = SAME.iter().zip(&used).filter(|(_, u)| !**u).map(|(s, _)| s).collect();
    assert!(bad.is_empty() && stale.is_empty(), "{} Stellen:\n{}\nAusnahmen ohne Treffer: {stale:?}", bad.len(), bad.join("\n"));
}

#[test]
fn reader_understands_rust() {
    let all = literals("let a = '\"'; // \"Kommentar\"\nf(t(\n  \"Der Text\", \"The \\\"text\\\"\"), r#\"roh \"x\" \"#, format(\"zu {}\"));\nfn x<'a>(s: &'a str) {}\n#[cfg(test)]\nmod tests { \"der\" }");
    let seen: Vec<_> = all.iter().map(|l| (l.text.as_str(), l.line, opens_pair(&l.before))).collect();
    assert_eq!(seen, [("Der Text", 3, true), ("The \"text\"", 3, false), ("roh \"x\" ", 3, false), ("zu {}", 3, false)]);
}
