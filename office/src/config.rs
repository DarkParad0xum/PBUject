//! Was sich das Programm merkt: der Wunsch in `LibreOffice.json` neben der exe und der Stand in `App\liboject.json`.

use crate::defaults::{Appearance, Defaults};
use crate::error::{PortableError, Result};
use frameject::i18n::tf;
use crate::language;
use crate::json_out::{read_object, to_python_json, update_object, write_file};
use crate::parts::{Dropped, Part, LANGUAGES};
use crate::source::{self, Track};
use serde_json::{json, Map, Value};
use std::path::Path;

pub const FILE: &str = "LibreOffice.json";
/// So hieß die Datei, als Liboject für sich stand
const FORMER: &str = "Liboject.json";
/// Im Programmordner. Der Name bleibt, sonst gälten vorhandene Installationen als unbekannt.
pub const STATE: &str = "liboject.json";

/// Was der Benutzer will.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Wish {
    pub dropped: Dropped,
    pub defaults: Defaults,
    /// Sprache von LibreOffice, `None` heißt wie Windows
    pub language: Option<String>,
    pub track: Track,
    /// Eigene Downloadquelle
    pub url: Option<String>,
    /// Installationspakete dieser Version nach dem Download behalten
    pub keep_package: bool,
    /// Hilfe auf der Platte statt im Netz
    pub offline_help: bool,
}

impl Wish {
    /// Sprache, in der LibreOffice laufen soll.
    pub fn target_language(&self, windows: &str) -> String {
        self.language.clone().unwrap_or_else(|| language::closest(windows, LANGUAGES).unwrap_or(language::ENGLISH).into())
    }

    /// Sprache der Hilfe, die auf der Platte liegen soll.
    pub fn help_language(&self, windows: &str) -> Option<String> {
        self.offline_help.then(|| self.target_language(windows))
    }

    /// Kommt diese Datei des großen Pakets auf die Platte? Den gemeinsamen Teil der Hilfe braucht jede Sprache.
    pub fn keeps(&self, path: &str, language: &str) -> bool {
        self.offline_help && path.starts_with("help/") || self.dropped.keeps(path, language)
    }

    /// Ungefähre Größe von LibreOffice auf der Platte.
    pub fn estimate(&self, language: &str) -> u64 {
        self.dropped.estimate(language) + self.help_size()
    }

    /// Was die Hilfe zusätzlich belegt.
    pub fn help_size(&self) -> u64 {
        match self.offline_help {
            false => 0,
            true if self.dropped.parts.contains(&Part::Extras) => crate::help::SIZE + crate::help::SHARED_SIZE,
            true => crate::help::SIZE,
        }
    }

    /// Dieselbe Auswahl in einer anderen Sprache, `None` heißt wie Windows. "Reduziert" bleibt "Reduziert".
    pub fn in_language(&self, language: Option<String>, windows: &str) -> Wish {
        let preset = self.dropped.as_preset(&self.target_language(windows));
        let mut new = Wish { language, ..self.clone() };
        if let Some(p) = preset {
            new.dropped = Dropped::preset(p, &new.target_language(windows));
        }
        new
    }
}

/// Was in `App` liegt.
#[derive(Clone, PartialEq, Debug)]
pub struct Installed {
    pub version: String,
    pub dropped: Dropped,
    /// Sprache, für die damals ausgepackt wurde
    pub language: String,
    /// Sprache, für die eine Hilfe auf der Platte liegt
    pub help: Option<String>,
}

fn list<'a>(v: Option<&'a Value>, name: &str) -> impl Iterator<Item = &'a str> {
    v.and_then(|v| v.get(name)).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str)
}

fn read_dropped(v: Option<&Value>) -> Dropped {
    Dropped {
        parts: list(v, "bestandteile").filter_map(Part::from_key).collect(),
        ui: list(v, "sprachen").map(String::from).collect(),
        dicts: list(v, "woerterbuecher").map(String::from).collect(),
    }
}

fn dropped_json(d: &Dropped) -> Value {
    json!({ "bestandteile": d.parts.iter().map(|p| p.key()).collect::<Vec<_>>(), "sprachen": d.ui, "woerterbuecher": d.dicts })
}

const DEFAULTS: &str = "voreinstellungen";
const DROPPED: &str = "abgewaehlt";
const URL: &str = "quelle";
const KEEP: &str = "paket_behalten";
const HELP: &str = "offline_hilfe";
/// Statt eines Zweigs
const PREVIEW: &str = "vorab";

/// Name in der Datei und das Feld dazu.
fn switches(d: &mut Defaults) -> [(&'static str, &mut bool); 7] {
    [
        ("ohne_updatepruefung", &mut d.no_update_check),
        ("ohne_willkommen", &mut d.no_welcome),
        ("ohne_tipps", &mut d.no_tips),
        ("ohne_spenden", &mut d.no_donate),
        ("ohne_absturzberichte", &mut d.no_crash_report),
        ("ohne_formatwarnung", &mut d.no_alien_warning),
        ("ohne_startbild", &mut d.no_splash),
    ]
}

fn read_defaults(v: Option<&Value>) -> Defaults {
    let mut d = Defaults::default();
    for (name, on) in switches(&mut d) {
        *on = v.and_then(|v| v.get(name)).and_then(Value::as_bool).unwrap_or(*on);
    }
    d.appearance = match v.and_then(|v| v.get("aussehen")).and_then(Value::as_str) {
        Some("hell") => Appearance::Light,
        Some("dunkel") => Appearance::Dark,
        _ => Appearance::Windows,
    };
    d.zoom = v.and_then(|v| v.get("zoom")).and_then(Value::as_u64).filter(|z| (20..=600).contains(z)).map(|z| z as u16);
    d
}

fn defaults_json(d: &Defaults) -> Value {
    let mut out = Map::new();
    for (name, on) in switches(&mut d.clone()) {
        out.insert(name.into(), (*on).into());
    }
    out.insert("aussehen".into(), ["windows", "hell", "dunkel"][d.appearance as usize].into());
    out.insert("zoom".into(), d.zoom.into());
    out.into()
}

/// Von Liboject umgezogen: dessen Auswahl gilt weiter, bis hier jemand etwas ausgewählt hat. Der Platz des Fensters allein steht
/// schon nach dem ersten Schließen in der Datei.
pub fn take_over(root: &Path) {
    let (now, former) = (root.join(FILE), root.join(FORMER));
    let old = read_object(&former);
    if !old.contains_key(DROPPED) || read_object(&now).contains_key(DROPPED) {
        return;
    }
    let taken = update_object(&now, |all| {
        for (name, value) in old {
            all.entry(name).or_insert(value);
        }
    });
    if taken.is_ok() {
        let _ = std::fs::remove_file(former);
    }
}

/// Ist die Auswahl da, aber nicht zu lesen? Dann gälte still die Vorgabe, und ein Update würfe sie weg.
pub fn readable(file: &Path) -> Result<()> {
    let fine = match std::fs::read(file) {
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        Ok(bytes) => matches!(serde_json::from_str(String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}')), Ok(Value::Object(_))),
    };
    if fine {
        return Ok(());
    }
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    Err(PortableError(tf("Deine Auswahl in {} lässt sich nicht lesen. Bitte unter \"Einrichten\" prüfen.", "Your selection in {} cannot be read. Please check it under \"Set up\".", &[&name])))
}

/// Fehlt etwas oder ist es unbrauchbar, gilt dafür die Vorgabe: alles behalten.
pub fn load_wish(file: &Path) -> Wish {
    let all = read_object(file);
    let text = |name: &str| all.get(name).and_then(Value::as_str);
    Wish {
        dropped: read_dropped(all.get(DROPPED)),
        defaults: read_defaults(all.get(DEFAULTS)),
        language: text("sprache").filter(|l| LANGUAGES.contains(l)).map(String::from),
        track: match text("zweig") {
            Some(PREVIEW) => Track::Preview,
            Some(b) if b.split('.').count() == 2 && b.bytes().all(|c| c.is_ascii_digit() || c == b'.') => Track::Branch(b.into()),
            _ => Track::Newest,
        },
        url: text(URL).and_then(|u| source::normal_url(u).ok()),
        keep_package: all.get(KEEP).and_then(Value::as_bool).unwrap_or_default(),
        offline_help: all.get(HELP).and_then(Value::as_bool).unwrap_or_default(),
    }
}

/// Aussehen und Fensterplatz in derselben Datei bleiben stehen.
pub fn save_wish(file: &Path, w: &Wish) -> Result<()> {
    Ok(update_object(file, |all| {
        all.insert(DROPPED.into(), dropped_json(&w.dropped));
        all.insert(DEFAULTS.into(), defaults_json(&w.defaults));
        all.insert(KEEP.into(), w.keep_package.into());
        all.insert(HELP.into(), w.offline_help.into());
        let track = match &w.track {
            Track::Newest => None,
            Track::Preview => Some(PREVIEW.to_string()),
            Track::Branch(b) => Some(b.clone()),
        };
        for (name, value) in [("sprache", &w.language), ("zweig", &track), (URL, &w.url)] {
            all.insert(name.into(), value.clone().into());
        }
    })?)
}

/// Nur die Downloadquelle, für die Übersicht. Die übrige Auswahl bleibt stehen.
pub fn save_url(root: &Path, url: Option<String>) -> Result<()> {
    let file = root.join(FILE);
    readable(&file)?;
    std::fs::create_dir_all(root)?;
    Ok(update_object(&file, |all| {
        all.insert(URL.into(), url.into());
    })?)
}

/// `None`, wenn in `app` kein LibreOffice liegt.
pub fn installed(app: &Path) -> Option<Installed> {
    if !app.join("program").join("soffice.bin").is_file() {
        return None;
    }
    let all = read_object(&app.join(STATE));
    let text = |name: &str| all.get(name).and_then(Value::as_str).unwrap_or_default().to_string();
    Some(Installed { version: text("version"), dropped: read_dropped(all.get("abgewaehlt")), language: text("sprache"), help: all.get("hilfe").and_then(Value::as_str).map(String::from) })
}

pub fn write_installed(app: &Path, i: &Installed) -> Result<()> {
    let all = json!({ "version": i.version, "sprache": i.language, "abgewaehlt": dropped_json(&i.dropped), "hilfe": i.help });
    Ok(write_file(&app.join(STATE), &to_python_json(&all))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::Preset;
    use crate::testutil::testdir;

    #[test]
    fn wunsch_hin_und_zurueck() {
        let file = testdir("wunsch").join(FILE);
        assert_eq!(load_wish(&file), Wish::default(), "ohne Datei");
        std::fs::write(&file, r#"{"ansicht": {"modus": "Dark"}}"#).unwrap();
        let mut w = Wish { dropped: Dropped::preset(Preset::Minimal, "de"), language: Some("fr".into()), track: Track::Branch("26.2".into()), url: Some("https://x.example/lo/".into()), ..Default::default() };
        w.defaults = Defaults { no_update_check: false, no_welcome: true, no_splash: true, appearance: Appearance::Dark, zoom: Some(140), ..Default::default() };
        save_wish(&file, &w).unwrap();
        assert_eq!(load_wish(&file), w);
        w.track = Track::Preview;
        save_wish(&file, &w).unwrap();
        assert_eq!(load_wish(&file), w);
        assert_eq!(read_object(&file)["ansicht"]["modus"], "Dark");
        save_wish(&file, &Wish::default()).unwrap();
        assert_eq!(load_wish(&file), Wish::default());
    }

    #[test]
    fn kaputtes_faellt_auf_vollstaendig_zurueck() {
        let file = testdir("wunsch_kaputt").join(FILE);
        for text in ["{kaputt", "[]", r#"{"abgewaehlt": 5, "voreinstellungen": [], "sprache": "../x", "zweig": "26", "quelle": "http://x/"}"#, r#"{"abgewaehlt": {"bestandteile": ["gibtsnicht", 7]}, "voreinstellungen": {"zoom": 5}, "zweig": "a.b"}"#] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(load_wish(&file), Wish::default(), "{text}");
        }
    }

    #[test]
    fn sprache_wie_windows() {
        let w = |l: Option<&str>| Wish { language: l.map(String::from), ..Default::default() };
        let reduced = Wish { dropped: Dropped::preset(Preset::Reduced, "de"), ..Default::default() };
        assert_eq!(reduced.in_language(Some("fr".into()), "de-DE").dropped, Dropped::preset(Preset::Reduced, "fr"));
        let mut own = reduced.clone();
        own.dropped.dicts.remove("fr");
        assert_eq!(own.in_language(Some("fr".into()), "de-DE").dropped, own.dropped);
        assert_eq!([w(None).target_language("de-AT"), w(None).target_language("tlh"), w(Some("fr")).target_language("de-DE")], ["de", "en-US", "fr"]);
    }

    #[test]
    fn remembers_package_and_help() {
        let file = testdir("haken").join(FILE);
        std::fs::write(&file, r#"{"fremd": 1}"#).unwrap();
        assert_eq!((load_wish(&file).keep_package, load_wish(&file).offline_help), (false, false), "ab Werk aus");
        for (keep_package, offline_help) in [(true, false), (false, true), (true, true), (false, false)] {
            let w = Wish { keep_package, offline_help, ..Default::default() };
            save_wish(&file, &w).unwrap();
            assert_eq!(load_wish(&file), w);
        }
        assert_eq!(read_object(&file)["fremd"], 1);
    }

    #[test]
    fn help_keeps_its_shared_files() {
        let reduced = Wish { dropped: Dropped::preset(Preset::Reduced, "de"), ..Default::default() };
        let with = Wish { offline_help: true, ..reduced.clone() };
        assert!(!reduced.keeps("help/index.html", "de") && with.keeps("help/index.html", "de"));
        assert!(!with.keeps("readmes/readme_de.txt", "de"), "das übrige Beiwerk fehlt weiter");
        assert_eq!((reduced.help_language("de-DE"), with.help_language("de-DE")), (None, Some("de".into())));
        assert_eq!(Wish { language: Some("fr".into()), ..with }.help_language("de-DE").as_deref(), Some("fr"));
    }

    #[test]
    fn takes_over_the_choice() {
        let root = testdir("umzug_auswahl");
        take_over(&root);
        assert!(!root.join(FILE).exists(), "nichts zu holen");
        let old = Wish { dropped: Dropped::preset(Preset::Reduced, "de"), track: Track::Branch("26.2".into()), url: Some("https://spiegel.example/lo/".into()), ..Default::default() };
        save_wish(&root.join(FORMER), &old).unwrap();
        take_over(&root);
        assert_eq!((load_wish(&root.join(FILE)), root.join(FORMER).exists()), (old.clone(), false));
        // Eine neuere Auswahl bleibt, die alte Datei auch
        save_wish(&root.join(FORMER), &Wish::default()).unwrap();
        take_over(&root);
        assert_eq!((load_wish(&root.join(FILE)), root.join(FORMER).exists()), (old, true));
    }

    /// Das Fenster war schon einmal offen, bevor die Dateien von Liboject kamen.
    #[test]
    fn a_window_place_is_no_choice() {
        let root = testdir("umzug_platz");
        let old = Wish { dropped: Dropped::preset(Preset::Reduced, "de"), track: Track::Preview, ..Default::default() };
        save_wish(&root.join(FORMER), &old).unwrap();
        std::fs::write(root.join(FILE), r#"{"fenster": {"libreoffice": "1:2:3:4:96"}, "ansicht": {"modus": "Dark"}}"#).unwrap();
        take_over(&root);
        assert_eq!((load_wish(&root.join(FILE)), root.join(FORMER).exists()), (old, false));
        let all = read_object(&root.join(FILE));
        assert_eq!((all["fenster"]["libreoffice"].as_str(), all["ansicht"]["modus"].as_str()), (Some("1:2:3:4:96"), Some("Dark")));
    }

    #[test]
    fn a_broken_choice_is_noticed() {
        let file = testdir("wunsch_unlesbar").join(FILE);
        assert!(readable(&file).is_ok(), "fehlt noch");
        std::fs::write(&file, "\u{feff}{}").unwrap();
        assert_eq!(readable(&file).map_err(|e| e.0), Ok(()));
        std::fs::write(&file, "{kaputt").unwrap();
        assert!(readable(&file).unwrap_err().0.contains("LibreOffice.json"));
    }

    #[test]
    fn stand_der_installation() {
        let app = testdir("stand").join("App");
        std::fs::create_dir_all(app.join("program")).unwrap();
        assert_eq!(installed(&app), None);
        std::fs::write(app.join("program/soffice.bin"), "x").unwrap();
        let unknown = installed(&app).unwrap();
        assert!(unknown.version.is_empty() && unknown.dropped == Dropped::default(), "von Hand hineinkopiert");
        let i = Installed { version: "26.8.4".into(), dropped: Dropped::preset(Preset::Reduced, "de"), language: "de".into(), help: Some("de".into()) };
        write_installed(&app, &i).unwrap();
        assert_eq!(installed(&app), Some(i));
    }
}
