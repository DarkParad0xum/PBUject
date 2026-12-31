//! Mit englischer Oberfläche: Meldungen aus allen Teilen, wie sie wirklich entstehen. Ein eigener Prozess und nur ein
//! Test, weil die Sprache für den ganzen Prozess gilt.

use portaject::apps::{BRAVE, CHROMIUM, EDGE, FIREFOX, IRON};
use portaject::sources::Changes;
use portaject::spec::Release;
use portaject::{config, extract, folders, install, language, net, signature, state};
use std::path::PathBuf;

#[test]
fn messages_are_english() {
    let base = PathBuf::from(std::env::var("PU_TESTDIR").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), r"\target\tests").into())).join("englisch");
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Brave");
    std::fs::create_dir_all(root.join("App")).unwrap();
    std::fs::write(base.join("Portaject.json"), r#"{"ansicht": {"sprache": "en-US"}}"#).unwrap();
    language::apply(&language::settings_file(&root, true));

    let mut seen: Vec<String> = Vec::new();
    // Starter und Konfiguration
    seen.push(config::build_command(&BRAVE, &root, &[]).unwrap_err().0);
    std::fs::write(root.join("App").join("brave.exe"), b"x").unwrap();
    for text in ["[]", "{", r#"{"user_data_dir": 5}"#, r#"{"extra_args": "x"}"#] {
        std::fs::write(root.join("launcher.json"), text).unwrap();
        seen.push(config::build_command(&BRAVE, &root, &[]).unwrap_err().0);
    }
    // Adressen und Quellen
    for value in ["", "http://x", "https://a b"] {
        seen.push(FIREFOX.source.problem(&Changes::from([("adresse".to_string(), value.to_string())])).unwrap());
    }
    seen.push(FIREFOX.source.fetch(&Changes::from([("adresse".to_string(), "http://x".to_string())]), "de").unwrap_err().0);
    seen.push(net::get("nichts", &net::Request { user_agent: "x", headers: &[], timeout_ms: 100 }).err().unwrap().0);
    // Ordner
    for app in ["", "C:\\", "."] {
        let own = folders::Folders { app: app.into(), ..folders::Folders::standard(&BRAVE) };
        let all = [folders::Entry { folders: own, ..folders::Entry::new(&BRAVE, root.clone(), root.parent().unwrap()) }];
        seen.push(folders::problem(&all, 0).unwrap());
    }
    // Entpacken, Signatur, Installation
    std::fs::write(base.join("leer.exe"), b"x").unwrap();
    seen.push(extract::extract_rar(&base.join("leer.exe"), &base.join("rar")).unwrap_err().0);
    seen.push(extract::find_inner_archive(&base.join("Brave"), ".7z").unwrap_err().0);
    seen.push(signature::check_all(&root, IRON.signer.unwrap()).unwrap_err().0);
    seen.push(install::foreign_hint(&CHROMIUM));
    let release = Release { build: "1".into(), display: "1".into(), filename: "x.exe".into(), size: 1, checksum: String::new(), urls: vec!["https://127.0.0.1/x.exe".into()], lang: None };
    let mut status = Vec::new();
    seen.push(install::install_release(&EDGE, &base.join("Edge"), &release, &mut |s| status.push(s.to_string()), &mut |_, _| {}).unwrap_err().0);
    seen.extend(status);
    let _held = state::lock(&EDGE, &base.join("Edge")).unwrap();
    seen.push(state::lock(&EDGE, &base.join("Edge")).unwrap_err().0);
    for text in &seen {
        println!("{text}\n---");
        let german = ["nicht", "der", "die", "das", "ist", "wird", "und", "kein", "keine", "wurde", "von", "mit", "muss", "fehlt", "Fehler", "Bitte"];
        // Eigene Texte von Windows stehen in dessen Sprache, sie folgen auf einen Zeilenumbruch
        let first = text.lines().next().unwrap();
        assert!(!first.chars().any(|c| "äöüßÄÖÜ".contains(c)) && !first.split(|c: char| !c.is_alphanumeric()).any(|w| german.contains(&w)), "{text}");
    }
    assert!(seen.len() >= 18, "{}", seen.len());
    assert!(seen[0].starts_with("Brave is not installed."), "{}", seen[0]);
}
