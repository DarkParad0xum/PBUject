//! Mit englischer Oberfläche: Meldungen aus allen Teilen, wie sie wirklich entstehen. Ein eigener Prozess und nur ein
//! Test, weil die Sprache für den ganzen Prozess gilt.

use office::config::Wish;
use office::download::RemoteFile;
use office::package::Package;
use office::parts::{Part, Preset};
use office::source::{self, Release, Track};
use office::{install, net};
use std::path::PathBuf;

#[test]
fn messages_are_english() {
    let base = PathBuf::from(std::env::var("OFFICE_TESTDIR").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), r"\..\target\tests\office").into())).join("englisch");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    frameject::i18n::set_lang(frameject::i18n::Lang::En);

    let mut seen: Vec<String> = Vec::new();
    seen.extend(["http://x", "https://a b"].map(|u| source::normal_url(u).unwrap_err().0));
    seen.push(source::parse_sum("x", "y").unwrap_err().0);
    seen.push(source::fetch("https://127.0.0.1:9/", &Track::Newest).unwrap_err().0);
    seen.push(net::get("nichts", &net::Request { user_agent: "x", headers: &[], timeout_ms: 100 }).err().unwrap().0);
    std::fs::write(base.join("leer.msi"), b"x").unwrap();
    seen.push(Package::open(&base.join("leer.msi")).err().unwrap().0);
    seen.push(install::self_test(&base.join("App"), &base).unwrap_err().0);
    let release = |size| Release { version: "1.2.3".into(), preview: false, file: RemoteFile { url: "https://127.0.0.1:9/x.msi".into(), size, sha256: "0".repeat(64) } };
    for size in [1, u64::MAX / 8] {
        seen.push(install::install(&base, &release(size), &Wish::default(), "en-US", &mut |_| {}).unwrap_err().0);
    }
    seen.extend(Part::ALL.iter().flat_map(|p| [p.title().to_string(), p.missing().to_string()]));
    seen.extend(Preset::ALL.iter().map(|p| p.title().to_string()));
    for text in &seen {
        println!("{text}\n---");
        let german = ["nicht", "der", "das", "ist", "wird", "und", "kein", "keine", "wurde", "von", "mit", "muss", "fehlt", "Fehler", "Bitte"];
        // Eigene Texte von Windows stehen in dessen Sprache, sie folgen auf einen Zeilenumbruch
        let first = text.lines().next().unwrap();
        assert!(!first.chars().any(|c| "äöüßÄÖÜ".contains(c)) && !first.split(|c: char| !c.is_alphanumeric()).any(|w| german.contains(&w)), "{text}");
    }
    assert!(seen.len() > 40, "{}", seen.len());
}
