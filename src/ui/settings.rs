//! Aussehen und Fensterplatz in `Portaject.json` neben der exe, damit alles portabel bleibt. Ein
//! Einzel-Updater nimmt die Datei der Übersicht eine Ebene höher, wenn es sie gibt.

use crate::json_out::{read_object as read, update_object};
use frameject::i18n::{lang_setting, Lang};
use frameject::placement::Place;
use frameject::theme::{Choice, ThemeMode};
use serde_json::{Map, Value};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub look: Choice,
    pub font: String,
    /// Schriftgröße in Prozent
    pub size: u32,
    pub place: Option<Place>,
    /// Im Menü gewählte Sprache, ohne Auswahl entscheidet Windows
    pub language: Option<Lang>,
    /// Aufgeklappte Zeilen der Übersicht, mit Komma getrennt
    pub open: String,
    /// Gezogene Breite des Baums in "Downloadquellen" und "Ordner"
    pub tree: Option<f32>,
    /// Beim Start nach einer neuen Ausgabe von Portaject suchen
    pub updates: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { look: Choice::default(), font: frameject::fonts::UI_FONTS[0].into(), size: frameject::view::STANDARD_SIZE, place: None, language: None, open: String::new(), tree: None, updates: true }
    }
}

impl Settings {
    /// `window` ist der Name des Fensters, jedes merkt sich seinen eigenen Platz.
    pub fn load(path: &Path, window: &str) -> Settings {
        let mut s = Settings::default();
        let all = read(path);
        for (name, value) in all.get("ansicht").and_then(Value::as_object).into_iter().flatten() {
            match value {
                Value::Bool(b) => s.set(name, if *b { "ja" } else { "nein" }),
                Value::String(v) => s.set(name, v),
                _ => {}
            }
        }
        s.place = all.get("fenster").and_then(|f| f.get(window)).and_then(Value::as_str).and_then(Place::parse);
        s
    }

    /// Eine Einstellung nach Namen, auch für `--set`.
    pub fn set(&mut self, name: &str, value: &str) {
        match name {
            "modus" => self.look.mode = ThemeMode::from_setting(value),
            "theme" => self.look.set_look(value),
            "verlauf" => self.look.gloss = value == "ja",
            "sprache" => self.language = crate::language::from_setting(value),
            "offen" => self.open = value.into(),
            "baum" => self.tree = value.parse().ok(),
            "updates" => self.updates = value != "nein",
            "schrift" => self.font = value.into(),
            "schriftgroesse" => self.size = frameject::view::known_size(value.parse().unwrap_or_default()),
            _ => {}
        }
    }

    /// `Null`: nichts zu speichern
    fn view(&self) -> [(&'static str, Value); 9] {
        [
            ("modus", Value::from(self.look.mode.setting())),
            ("theme", Value::from(self.look.look_setting())),
            ("verlauf", Value::from(self.look.gloss)),
            ("schrift", Value::from(self.font.as_str())),
            ("schriftgroesse", Value::from(self.size.to_string())),
            ("sprache", self.language.map_or(Value::Null, |l| lang_setting(l).into())),
            ("offen", Value::from(self.open.as_str())),
            ("updates", Value::from(self.updates)),
            ("baum", Value::from(self.tree.map(|w| w.to_string()).unwrap_or_default())),
        ]
    }

    /// Schreibt nur, was sich gegenüber `before` geändert hat oder noch fehlt. Übersicht und Einzel-Updater
    /// teilen sich die Datei und dürfen einander nichts zurücksetzen.
    pub fn save(&self, path: &Path, window: &str, before: &Settings) -> std::io::Result<()> {
        fn object<'a>(all: &'a mut Map<String, Value>, name: &str) -> &'a mut Value {
            let v = all.entry(name).or_insert(Value::Null);
            if !v.is_object() {
                *v = Value::Object(Map::new());
            }
            v
        }
        update_object(path, |all| {
            let view = object(all, "ansicht");
            for ((name, value), (_, old)) in self.view().into_iter().zip(before.view()) {
                if !value.is_null() && (value != old || view.get(name).is_none()) {
                    view[name] = value;
                }
            }
            if let Some(p) = self.place {
                object(all, "fenster")[window] = Value::String(p.to_string());
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;

    #[test]
    fn round_trip_keeps_other_windows() {
        let path = testdir("settings_round").join("Portaject.json");
        assert_eq!(Settings::load(&path, "brave"), Settings::default(), "ohne Datei");
        let mut s = Settings { place: Place::parse("10:20:600:400:96"), font: "Segoe UI".into(), size: 125, open: "brave,edge".into(), tree: Some(240.0), updates: false, ..Default::default() };
        s.look = Choice::new(ThemeMode::Dark, "papier fjord", false);
        s.save(&path, "uebersicht", &Settings::default()).unwrap();
        assert_eq!(Settings::load(&path, "uebersicht"), s);
        let mut b = Settings::load(&path, "brave");
        assert_eq!((b.look, b.size, b.place), (s.look, s.size, None));
        b.place = Place::parse("1:2:460:300:96");
        let before = b.clone();
        b.save(&path, "brave", &before).unwrap();
        assert_eq!(Settings::load(&path, "uebersicht"), s);
        // Die Übersicht ändert etwas, während der Einzel-Updater offen ist
        let changed = Settings { size: 150, open: "edge".into(), ..s.clone() };
        changed.save(&path, "uebersicht", &s).unwrap();
        Settings { font: "Tahoma".into(), ..b }.save(&path, "brave", &before).unwrap();
        assert_eq!(Settings::load(&path, "uebersicht"), Settings { font: "Tahoma".into(), ..changed });
        // Die Sprache steht erst nach einer Auswahl da, und ein anderes Fenster setzt sie nicht zurück
        let text = || std::fs::read_to_string(&path).unwrap();
        assert!(!text().contains("sprache"));
        let old = Settings::load(&path, "uebersicht");
        Settings { language: Some(Lang::En), ..old.clone() }.save(&path, "uebersicht", &old).unwrap();
        Settings { size: 100, ..old.clone() }.save(&path, "brave", &old).unwrap();
        assert_eq!((Settings::load(&path, "brave").language, crate::language::chosen_ui(&path)), (Some(Lang::En), Some(Lang::En)));
        std::fs::write(&path, "kaputt").unwrap();
        assert_eq!(Settings::load(&path, "brave"), Settings::default());
    }
}
