//! Bezugsquelle einer Anwendung: wie sie ausgewertet wird und welche Angaben dafür nötig sind.
//! Die Angaben sind im Fenster "Downloadquellen" änderbar, gespeichert werden nur Abweichungen.

use super::{brave, chrome, edge, github, iron, librewolf, mozilla, nightly, opera};
use crate::error::{PortableError, Result};
use crate::json_out::{read_object, update_object};
use crate::spec::{AppSpec, Release};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// Abschnitt in `PBUject.json`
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
    pub label: &'static str,
    pub default: &'static str,
    pub rule: Rule,
    /// Platzhalter, der vorkommen muss
    pub needs: Option<&'static str>,
}

impl Field {
    /// Was an `value` nicht stimmt.
    pub fn problem(&self, value: &str) -> Option<String> {
        let value = value.trim();
        if value.is_empty() {
            return Some(format!("{} fehlt.", self.label));
        }
        if self.rule == Rule::Https && value.strip_prefix("https://").is_none_or(|rest| rest.is_empty() || rest.starts_with('/')) {
            return Some(format!("{} muss mit https:// beginnen.", self.label));
        }
        if value.chars().any(char::is_control) || (self.rule == Rule::Https && value.contains(' ')) {
            return Some(format!("{} enthält unerlaubte Zeichen.", self.label));
        }
        self.needs.filter(|n| !value.contains(n)).map(|n| format!("In {} fehlt {n}.", self.label))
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
    LibreWolf,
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

const fn url(id: &'static str, label: &'static str, default: &'static str) -> Field {
    Field { id, label, default, rule: Rule::Https, needs: None }
}

const fn text(id: &'static str, label: &'static str, default: &'static str) -> Field {
    Field { id, label, default, rule: Rule::Text, needs: None }
}

const fn with_version(field: Field) -> Field {
    Field { needs: Some("{version}"), ..field }
}

pub const fn omaha_fields(address: &'static str, app_id: &'static str, ap: &'static str) -> [Field; 3] {
    [url("adresse", "Adresse", address), text("app_id", "App-ID", app_id), text("kanal", "Kanalkennung", ap)]
}

const EDGE_API: &str = "https://msedge.api.cdp.microsoft.com/api/v1.1";

/// Ohne Versionsliste, es gilt die Version der Schnittstelle.
pub const fn edge_rollout_fields(name: &'static str) -> [Field; 2] {
    [url("adresse", "Schnittstelle", EDGE_API), text("name", "Name", name)]
}

pub const fn edge_fields(name: &'static str, product: &'static str) -> [Field; 4] {
    let [api, name] = edge_rollout_fields(name);
    [api, name, url("liste", "Versionsliste", "https://edgeupdates.microsoft.com/api/products?view=enterprise"), text("produkt", "Produkt", product)]
}

pub const fn opera_fields(dir: &'static str, file: &'static str, fallback: &'static str, product: &'static str) -> [Field; 4] {
    [url("verzeichnis", "Verzeichnis", dir), with_version(text("datei", "Dateiname", file)), url("ausweich", "Ausweichadresse", fallback), text("produkt", "Produktname", product)]
}

pub const fn mozilla_fields(address: &'static str, sums: &'static str) -> [Field; 2] {
    [url("adresse", "Adresse", address), with_version(url("pruefsummen", "Prüfsummen", sums))]
}

pub const fn nightly_fields(dir: &'static str) -> [Field; 1] {
    [url("verzeichnis", "Verzeichnis", dir)]
}

pub const fn github_fields(list: &'static str, suffix: &'static str) -> [Field; 2] {
    [url("adresse", "Ausgabenliste", list), text("endung", "Endung der Datei", suffix)]
}

pub const fn iron_fields(address: &'static str) -> [Field; 1] {
    [url("adresse", "Adresse", address)]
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

    /// Fragt die Quelle nach der neuesten Version.
    pub fn fetch(&self, changes: &Changes) -> Result<Release> {
        if let Some(problem) = self.problem(changes) {
            return Err(PortableError(problem));
        }
        let v = |id| self.value(changes, id);
        let release = match self.kind {
            Kind::Brave => brave::fetch_release(v("adresse"), v("app_id"), v("kanal")),
            Kind::Chrome => chrome::fetch_release(v("adresse"), v("app_id"), v("kanal")),
            Kind::Edge => edge::fetch_release(v("adresse"), v("name"), v("liste"), v("produkt")),
            Kind::Opera => opera::fetch_release(v("verzeichnis"), v("datei"), v("ausweich"), v("produkt")),
            Kind::Mozilla => mozilla::fetch_release(v("adresse"), v("pruefsummen")),
            Kind::MozillaNightly => nightly::fetch_release(v("verzeichnis")),
            Kind::GitHub => github::fetch_release(v("adresse"), v("endung")),
            Kind::LibreWolf => librewolf::fetch_release(v("adresse"), v("endung")),
            Kind::Iron => iron::fetch_release(v("adresse")),
        }?;
        if release.sha256.is_empty() && self.kind != Kind::Iron {
            return Err(PortableError(crate::download::NO_CHECKSUM.into()));
        }
        Ok(release)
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
        assert!(s.fetch(&one("adresse", "http://x")).is_err(), "ohne Netzzugriff abgelehnt");
    }

    #[test]
    fn nur_abweichungen_in_der_datei() {
        let path = testdir("overrides_save").join("PBUject.json");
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
    fn kaputte_datei_heisst_standard() {
        let path = testdir("overrides_bad").join("PBUject.json");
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
            let jobs: Vec<_> = crate::apps::all().map(|a| (a.key, s.spawn(|| a.source.fetch(&Changes::new())))).collect();
            jobs.into_iter().map(|(k, j)| (k, j.join().unwrap())).collect()
        });
        let mut bad = Vec::new();
        for (key, r) in results {
            match r {
                Ok(r) => {
                    println!("{key:22} {:26} {:18} {:4} MB {} {}", r.build, r.display, r.size >> 20, r.sha256.get(..8).unwrap_or("Signatur"), r.urls[0]);
                    if r.size < 50_000_000 || (r.sha256.len() != 64 && a_signer(key).is_none()) || crate::version::version_key(&r.build).is_empty() {
                        bad.push(key.to_string());
                    }
                }
                Err(e) => bad.push(format!("{key}: {e}")),
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
