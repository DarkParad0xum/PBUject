//! Bezugsquelle einer Anwendung: wie sie ausgewertet wird und welche Angaben dafür nötig sind.
//! Die Angaben sind im Fenster "Downloadquellen" änderbar, gespeichert werden nur Abweichungen.

use frameject::i18n::{t, tf};
use super::{brave, chrome, edge, github, iron, librewolf, mozilla, nightly, opera, vivaldi, waterfox};
use crate::error::{PortableError, Result};
use crate::json_out::{read_object, update_object};
use crate::spec::{AppSpec, Release};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// Steht in Mozillas Adressen für den Code der Sprache
pub const LANG_SLOT: &str = "{lang}";

/// Abschnitt in `Portaject.json`
const SECTION: &str = "quellen";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// Adresse, nur `https://`
    Https,
    Text,
}

#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub id: &'static str,
    /// Deutsch und Englisch
    pub names: (&'static str, &'static str),
    pub default: &'static str,
    pub rule: Rule,
    /// Platzhalter, der vorkommen muss
    pub needs: Option<&'static str>,
}

impl Field {
    pub fn label(&self) -> &'static str {
        t(self.names.0, self.names.1)
    }

    /// Was an `value` nicht stimmt.
    pub fn problem(&self, value: &str) -> Option<String> {
        let value = value.trim();
        if value.is_empty() {
            return Some(tf("{} fehlt.", "{} is missing.", &[self.label()]));
        }
        if self.rule == Rule::Https && value.strip_prefix("https://").is_none_or(|rest| rest.is_empty() || rest.starts_with('/')) {
            return Some(tf("{} muss mit https:// beginnen.", "{} must start with https://.", &[self.label()]));
        }
        if value.chars().any(char::is_control) || (self.rule == Rule::Https && value.contains(' ')) {
            return Some(tf("{} enthält unerlaubte Zeichen.", "{} contains invalid characters.", &[self.label()]));
        }
        self.needs.filter(|n| !value.contains(n)).map(|n| tf("In {} fehlt {}.", "{} lacks {}.", &[self.label(), n]))
    }
}

/// Auswertung der Antwort.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Brave,
    Chrome,
    Edge,
    Opera,
    Mozilla,
    /// Nightly und Daily: Verzeichnis mit täglich überschriebenen Dateien
    MozillaNightly,
    GitHub,
    /// Auch Vorabversionen, für Floorp Daylight
    GitHubPreview,
    /// Ein festes Release mit ausgetauschter Datei
    GitHubRolling,
    LibreWolf,
    Waterfox,
    /// Nennt keine Prüfsumme, geprüft wird die Signatur des Installers, siehe `AppSpec::signer`
    Vivaldi,
    /// Nennt keine Prüfsumme, dafür prüft der Einbau die Signatur, siehe `AppSpec::signer`
    Iron,
}

#[derive(Clone, Copy, Debug)]
pub struct Source {
    pub kind: Kind,
    pub fields: &'static [Field],
}

/// Feld -> Wert, nur was vom Standard abweicht.
pub type Changes = BTreeMap<String, String>;

const fn pair(de: &'static str, en: &'static str) -> (&'static str, &'static str) {
    (de, en)
}

const fn url(id: &'static str, names: (&'static str, &'static str), default: &'static str) -> Field {
    Field { id, names, default, rule: Rule::Https, needs: None }
}

const fn text(id: &'static str, names: (&'static str, &'static str), default: &'static str) -> Field {
    Field { id, names, default, rule: Rule::Text, needs: None }
}

const fn with_version(field: Field) -> Field {
    Field { needs: Some("{version}"), ..field }
}

pub const fn omaha_fields(address: &'static str, app_id: &'static str, ap: &'static str) -> [Field; 3] {
    [url("adresse", pair("Adresse", "Address"), address), text("app_id", pair("App-ID", "App ID"), app_id), text("kanal", pair("Kanalkennung", "Channel ID"), ap)]
}

const EDGE_API: &str = "https://msedge.api.cdp.microsoft.com/api/v1.1";

/// Ohne Versionsliste, es gilt die Version der Schnittstelle.
pub const fn edge_rollout_fields(name: &'static str) -> [Field; 2] {
    [url("adresse", pair("Schnittstelle", "Update service"), EDGE_API), text("name", pair("Name", "Name"), name)]
}

pub const fn edge_fields(name: &'static str, product: &'static str) -> [Field; 4] {
    let [api, name] = edge_rollout_fields(name);
    [api, name, url("liste", pair("Versionsliste", "Version list"), "https://edgeupdates.microsoft.com/api/products?view=enterprise"), text("produkt", pair("Produkt", "Product"), product)]
}

pub const fn opera_fields(dir: &'static str, file: &'static str, fallback: &'static str, product: &'static str) -> [Field; 4] {
    [url("verzeichnis", pair("Verzeichnis", "Directory"), dir), with_version(text("datei", pair("Dateiname", "File name"), file)), url("ausweich", pair("Ausweichadresse", "Fallback address"), fallback), text("produkt", pair("Produktname", "Product name"), product)]
}

pub const fn mozilla_fields(address: &'static str, sums: &'static str) -> [Field; 2] {
    [url("adresse", pair("Adresse", "Address"), address), with_version(url("pruefsummen", pair("Prüfsummen", "Checksums"), sums))]
}

pub const fn nightly_fields(dir: &'static str) -> [Field; 1] {
    [url("verzeichnis", pair("Verzeichnis", "Directory"), dir)]
}

pub const fn github_fields(list: &'static str, suffix: &'static str) -> [Field; 2] {
    [url("adresse", pair("Ausgabenliste", "Release list"), list), text("endung", pair("Endung der Datei", "File extension"), suffix)]
}

pub const fn iron_fields(address: &'static str) -> [Field; 1] {
    [url("adresse", pair("Adresse", "Address"), address)]
}

/// Eine einzelne Adresse, die Version und Paket nennt.
pub const fn list_fields(address: &'static str) -> [Field; 1] {
    [url("adresse", pair("Versionsliste", "Version list"), address)]
}

pub const fn waterfox_fields(list: &'static str, package: &'static str) -> [Field; 2] {
    [url("adresse", pair("Ausgabenliste", "Release list"), list), with_version(url("paket", pair("Paket", "Package"), package))]
}

impl Kind {
    /// Dieselbe Adresse liefert ständig neue Dateien, Prüfsumme und Größe von vorhin gälten nicht mehr.
    pub fn overwritten(self) -> bool {
        matches!(self, Kind::MozillaNightly | Kind::GitHubRolling)
    }

    /// Ohne Prüfsumme, dafür mit Signatur
    pub fn signed(self) -> bool {
        matches!(self, Kind::Iron | Kind::Vivaldi)
    }
}

impl Source {
    /// Geltender Wert, leer, wenn die Quelle das Feld nicht hat.
    pub fn value<'a>(&self, changes: &'a Changes, id: &str) -> &'a str {
        let own = changes.get(id).map(|v| v.trim());
        own.or_else(|| self.fields.iter().find(|f| f.id == id).map(|f| f.default)).unwrap_or("")
    }

    /// Das erste ungültige Feld.
    pub fn problem(&self, changes: &Changes) -> Option<String> {
        self.fields.iter().find_map(|f| f.problem(self.value(changes, f.id)))
    }

    /// Wie `fetch`, für eine Sprache, die sich nur nach Windows richtet.
    pub fn fetch_automatic(&self, changes: &Changes, lang: &str) -> Result<Release> {
        or_english(lang, |l| self.fetch(changes, l))
    }

    /// Fragt die Quelle nach der neuesten Version. `lang` zählt nur, wo es je Sprache ein Paket gibt.
    pub fn fetch(&self, changes: &Changes, lang: &str) -> Result<Release> {
        if let Some(problem) = self.problem(changes) {
            return Err(PortableError(problem));
        }
        let v = |id| self.value(changes, id);
        let release = match self.kind {
            Kind::Brave => brave::fetch_release(v("adresse"), v("app_id"), v("kanal")),
            Kind::Chrome => chrome::fetch_release(v("adresse"), v("app_id"), v("kanal")),
            Kind::Edge => edge::fetch_release(v("adresse"), v("name"), v("liste"), v("produkt")),
            Kind::Opera => opera::fetch_release(v("verzeichnis"), v("datei"), v("ausweich"), v("produkt")),
            Kind::Mozilla => mozilla::fetch_release(v("adresse"), v("pruefsummen"), lang),
            Kind::MozillaNightly => nightly::fetch_release(v("verzeichnis"), lang),
            Kind::GitHub => github::fetch_release(v("adresse"), v("endung"), false),
            Kind::GitHubPreview => github::fetch_release(v("adresse"), v("endung"), true),
            Kind::GitHubRolling => github::fetch_rolling(v("adresse"), v("endung")),
            Kind::Waterfox => waterfox::fetch_release(v("adresse"), v("paket")),
            Kind::Vivaldi => vivaldi::fetch_release(v("adresse")),
            Kind::LibreWolf => librewolf::fetch_release(v("adresse"), v("endung")),
            Kind::Iron => iron::fetch_release(v("adresse")),
        }?;
        if release.checksum.is_empty() && !self.kind.signed() {
            return Err(PortableError(crate::download::no_checksum().into()));
        }
        Ok(release)
    }
}

/// Sprache, die jemand in seiner eigenen Adresse festgelegt hat. Dagegen kommt keine Auswahl an.
pub fn fixed_language(source: &Source, changes: &Changes) -> Option<String> {
    let url = changes.get("adresse").filter(|u| source.kind == Kind::Mozilla && !u.contains(LANG_SLOT))?;
    let code = url.split(['?', '&']).find_map(|p| p.strip_prefix("lang="))?;
    crate::language::valid(code).then(|| code.into())
}

/// `false`, wenn jemand eine eigene Adresse ohne Platz für die Sprache eingetragen hat.
pub fn takes_language(source: &Source, changes: &Changes) -> bool {
    source.kind != Kind::Mozilla || changes.get("adresse").is_none_or(|u| u.contains(LANG_SLOT))
}

/// Sprache der Pakete, die vor 2.4.2 geladen wurden: Deutsch, bei eigener Adresse die dort genannte. `None`: unbekannt.
pub fn language_before(source: &Source, changes: &Changes) -> Option<String> {
    if takes_language(source, changes) { Some("de".into()) } else { fixed_language(source, changes) }
}

/// Gibt es diese Ausgabe nicht in der Sprache, tut es Englisch.
fn or_english(lang: &str, fetch: impl Fn(&str) -> Result<Release>) -> Result<Release> {
    match fetch(lang) {
        Err(e) if e == super::no_language(lang) => fetch("en-US"),
        other => other,
    }
}

/// Alle Abweichungen, je `AppSpec::key`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overrides(BTreeMap<String, Changes>);

impl Overrides {
    /// Unbrauchbare Werte gelten als nicht gesetzt.
    pub fn load(path: &Path) -> Overrides {
        let all = read_object(path);
        let section = all.get(SECTION).and_then(Value::as_object);
        let mut out = Overrides::default();
        for spec in crate::apps::all() {
            let saved = section.and_then(|s| s.get(spec.key)).and_then(Value::as_object);
            let value = |f: &Field| saved?.get(f.id)?.as_str().filter(|v| f.problem(v).is_none()).map(|v| (f.id.to_string(), v.to_string()));
            out.set(spec, spec.source.fields.iter().filter_map(value).collect());
        }
        out
    }

    pub fn of(&self, key: &str) -> Changes {
        self.0.get(key).cloned().unwrap_or_default()
    }

    /// Merkt sich nur, was vom Standard abweicht.
    pub fn set(&mut self, spec: &AppSpec, mut changes: Changes) {
        changes.values_mut().for_each(|v| *v = v.trim().to_string());
        changes.retain(|id, v| spec.source.fields.iter().any(|f| f.id == id && f.default != v));
        if changes.is_empty() {
            self.0.remove(spec.key);
        } else {
            self.0.insert(spec.key.into(), changes);
        }
    }

    /// Ändert in der Datei nur die bekannten Felder, alles andere bleibt stehen.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        update_object(path, |all| {
            let object = |v: Option<Value>| match v {
                Some(Value::Object(m)) => m,
                _ => Map::new(),
            };
            let mut section = object(all.shift_remove(SECTION));
            for spec in crate::apps::all() {
                let mut entry = object(section.shift_remove(spec.key));
                let changes = self.of(spec.key);
                for f in spec.source.fields {
                    match changes.get(f.id) {
                        Some(v) => entry.insert(f.id.into(), Value::String(v.clone())),
                        None => entry.shift_remove(f.id),
                    };
                }
                if !entry.is_empty() {
                    section.insert(spec.key.into(), Value::Object(entry));
                }
            }
            if !section.is_empty() {
                all.insert(SECTION.into(), Value::Object(section));
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{BRAVE_BETA, FIREFOX, OPERA};
    use crate::testutil::testdir;

    fn one(id: &str, value: &str) -> Changes {
        Changes::from([(id.to_string(), value.to_string())])
    }

    #[test]
    fn english_only_when_the_language_is_missing() {
        let release = |lang: &str| Release { build: "1".into(), display: "1".into(), filename: String::new(), size: 0, checksum: String::new(), urls: Vec::new(), lang: Some(lang.into()) };
        let esr = |lang: &str| if lang == "fr" || lang == "en-US" { Ok(release(lang)) } else { Err(crate::sources::no_language(lang)) };
        assert_eq!(or_english("fr", esr).unwrap().lang.as_deref(), Some("fr"));
        assert_eq!(or_english("sat", esr).unwrap().lang.as_deref(), Some("en-US"));
        let calls = std::cell::Cell::new(0);
        let offline = |_: &str| {
            calls.set(calls.get() + 1);
            Err(PortableError("kein Netz".into()))
        };
        assert!(or_english("sat", offline).is_err() && calls.get() == 1);
    }

    #[test]
    fn language_of_older_installations() {
        let before = |url: &str| language_before(&crate::apps::FIREFOX.source, &Changes::from([("adresse".into(), url.into())]));
        assert_eq!(language_before(&crate::apps::FIREFOX.source, &Changes::new()).as_deref(), Some("de"));
        assert_eq!(before("https://x/?product=a&lang=fr").as_deref(), Some("fr"));
        assert_eq!(before("https://x/?product=a"), None, "Mozilla liefert dann Englisch, installiert ist es auch schon");
    }

    #[test]
    fn asked_again_before_the_download() {
        let keys: Vec<&str> = crate::apps::all().filter(|s| s.source.kind.overwritten()).map(|s| s.key).collect();
        assert_eq!(keys, ["firefox-nightly", "zen-twilight", "thunderbird-daily"]);
    }

    #[test]
    fn werte_und_probleme() {
        let s = &BRAVE_BETA.source;
        assert_eq!(s.value(&Changes::new(), "kanal"), "x64-be");
        assert_eq!(s.value(&one("kanal", " neu "), "kanal"), "neu");
        assert_eq!(s.value(&Changes::new(), "liste"), "");
        assert_eq!(s.problem(&one("kanal", "  ")).as_deref(), Some("Kanalkennung fehlt."));
        for bad in ["http://x/y", "https://", "https:///x", "ftp://x"] {
            assert_eq!(s.problem(&one("adresse", bad)).as_deref(), Some("Adresse muss mit https:// beginnen."), "{bad}");
        }
        assert!(s.problem(&one("adresse", "https://x/a b")).is_some());
        assert_eq!(OPERA.source.problem(&one("datei", "Opera.exe")).as_deref(), Some("In Dateiname fehlt {version}."));
        assert!(FIREFOX.source.problem(&one("pruefsummen", "https://x/SHA256SUMS")).is_some());
        assert!(s.fetch(&one("adresse", "http://x"), "de").is_err(), "ohne Netzzugriff abgelehnt");
    }

    #[test]
    fn nur_abweichungen_in_der_datei() {
        let path = testdir("overrides_save").join("Portaject.json");
        std::fs::write(&path, r#"{"ansicht":{"theme":"nord"},"quellen":{"zukunft":{"a":"b"},"brave-beta":{"fremd":1,"kanal":"alt"}}}"#).unwrap();
        let mut o = Overrides::load(&path);
        assert_eq!(o.of("brave-beta"), one("kanal", "alt"));
        o.set(&BRAVE_BETA, Changes::from([("adresse".into(), "https://neu/x".into()), ("kanal".into(), "x64-be".into())]));
        o.set(&OPERA, one("produkt", "opera"));
        o.save(&path).unwrap();
        let all = read_object(&path);
        assert_eq!(all["quellen"], serde_json::json!({"zukunft": {"a": "b"}, "brave-beta": {"fremd": 1, "adresse": "https://neu/x"}}));
        assert_eq!(all["ansicht"]["theme"], "nord");
        assert_eq!(Overrides::load(&path), o);
        Overrides::default().save(&path).unwrap();
        assert_eq!(read_object(&path)["quellen"]["brave-beta"], serde_json::json!({"fremd": 1}));
    }

    #[test]
    fn languages_in_addresses() {
        for spec in crate::apps::all().filter(|s| s.source.kind == Kind::Mozilla) {
            assert!(spec.source.value(&Changes::new(), "adresse").contains(LANG_SLOT), "{}", spec.key);
        }
        let own = |url: &str| fixed_language(&crate::apps::FIREFOX.source, &Changes::from([("adresse".into(), url.into())]));
        assert_eq!(own("https://x/?product=a&lang=fr").as_deref(), Some("fr"));
        assert_eq!(own("https://x/?lang=pt-BR&os=win64").as_deref(), Some("pt-BR"));
        for free in ["https://x/?product=a&lang={lang}", "https://x/?product=a", "https://x/?lang=../x"] {
            assert_eq!(own(free), None, "{free}");
        }
        assert_eq!(fixed_language(&crate::apps::FIREFOX.source, &Changes::new()), None);
        assert_eq!(fixed_language(&crate::apps::BRAVE.source, &Changes::from([("adresse".into(), "https://x/?lang=fr".into())])), None);
    }

    #[test]
    fn kaputte_datei_heisst_standard() {
        let path = testdir("overrides_bad").join("Portaject.json");
        assert_eq!(Overrides::load(&path), Overrides::default(), "ohne Datei");
        for bad in [r#"{"quellen":5}"#, r#"{"quellen":{"brave-beta":[]}}"#, r#"{"quellen":{"brave-beta":{"adresse":7}}}"#, r#"{"quellen":{"brave-beta":{"adresse":"http://x"}}}"#, "kaputt"] {
            std::fs::write(&path, bad).unwrap();
            assert_eq!(Overrides::load(&path), Overrides::default(), "{bad}");
        }
    }

    fn a_signer(key: &str) -> Option<&'static str> {
        crate::apps::all().find(|s| s.key == key)?.signer
    }

    /// Jede Quelle im Netz. Größe und Prüfsumme sind Pflicht für den Einbau.
    #[test]
    #[ignore]
    fn live_alle() {
        let results: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = crate::apps::all().map(|a| (a.key, s.spawn(|| a.source.fetch(&Changes::new(), "de")))).collect();
            jobs.into_iter().map(|(k, j)| (k, j.join().unwrap())).collect()
        });
        let mut bad = Vec::new();
        for (key, r) in results {
            match r {
                Ok(r) => {
                    println!("{key:22} {:26} {:18} {:4} MB {} {}", r.build, r.display, r.size >> 20, r.checksum.get(..8).unwrap_or("Signatur"), r.urls[0]);
                    if r.size < 50_000_000 || (![64, 128].contains(&r.checksum.len()) && a_signer(key).is_none()) || crate::version::version_key(&r.build).is_empty() {
                        bad.push(key.to_string());
                    }
                }
                Err(e) => bad.push(format!("{key}: {e}")),
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
