//! Aussehen und Fensterplatz. Neben `Portaject.exe` gilt deren Datei mit, sonst `LibreOffice.json` neben der exe.

use crate::json_out::{read_object as read, update_object};
use frameject::i18n::{lang_setting, Lang};
use frameject::placement::Place;
use frameject::theme::{Choice, ThemeMode};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// Datei der Übersicht, dort hat jedes Fenster seinen Platz
const OVERVIEW: &str = "Portaject.json";
/// Name dieses Fensters darin
const WINDOW: &str = "libreoffice";

/// Woher Aussehen und Platz kommen, für LibreOffice im Ordner `root`.
pub fn file(root: &Path) -> PathBuf {
    root.parent().map(|p| p.join(OVERVIEW)).filter(|f| f.is_file()).unwrap_or_else(|| root.join(crate::config::FILE))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub look: Choice,
    pub font: String,
    /// Schriftgröße in Prozent
    pub size: u32,
    pub place: Option<Place>,
    /// Im Menü gewählte Sprache, ohne Auswahl entscheidet Windows
    pub language: Option<Lang>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { look: Choice::default(), font: frameject::fonts::UI_FONTS[0].into(), size: frameject::view::STANDARD_SIZE, place: None, language: None }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Settings {
        let mut s = Settings::default();
        let all = read(path);
        for (name, value) in all.get("ansicht").and_then(Value::as_object).into_iter().flatten() {
            match value {
                Value::Bool(b) => s.set(name, if *b { "ja" } else { "nein" }),
                Value::String(v) => s.set(name, v),
                _ => {}
            }
        }
        // Liboject hatte nur ein Fenster, dort steht der Platz für sich
        s.place = all.get("fenster").and_then(|f| f.get(WINDOW).unwrap_or(f).as_str()).and_then(Place::parse);
        s
    }

    /// Eine Einstellung nach Namen, auch für `--set`.
    pub fn set(&mut self, name: &str, value: &str) {
        match name {
            "modus" => self.look.mode = ThemeMode::from_setting(value),
            "theme" => self.look.set_look(value),
            "verlauf" => self.look.gloss = value == "ja",
            "sprache" => self.language = crate::language::from_setting(value),
            "schrift" => self.font = value.into(),
            "schriftgroesse" => self.size = frameject::view::known_size(value.parse().unwrap_or_default()),
            _ => {}
        }
    }

    /// `Null`: nichts zu speichern
    fn view(&self) -> [(&'static str, Value); 6] {
        [
            ("modus", Value::from(self.look.mode.setting())),
            ("theme", Value::from(self.look.look_setting())),
            ("verlauf", Value::from(self.look.gloss)),
            ("schrift", Value::from(self.font.as_str())),
            ("schriftgroesse", Value::from(self.size.to_string())),
            ("sprache", self.language.map_or(Value::Null, |l| lang_setting(l).into())),
        ]
    }

    /// Schreibt nur, was sich gegenüber `before` geändert hat oder noch fehlt. Die Übersicht und die anderen Fenster
    /// benutzen dieselbe Datei, neben ihnen steht dort auch die Auswahl der Bestandteile.
    pub fn save(&self, path: &Path, before: &Settings) -> std::io::Result<()> {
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
                object(all, "fenster")[WINDOW] = p.to_string().into();
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;

    #[test]
    fn hin_und_zurueck() {
        let path = testdir("settings").join("LibreOffice.json");
        assert_eq!(Settings::load(&path), Settings::default(), "ohne Datei");
        std::fs::write(&path, r#"{"auswahl": {"x": 1}, "ansicht": 5}"#).unwrap();
        let mut s = Settings { place: Place::parse("10:20:600:400:96"), font: "Segoe UI".into(), size: 125, ..Default::default() };
        s.look = Choice::new(ThemeMode::Dark, "papier fjord", false);
        s.save(&path, &Settings::default()).unwrap();
        assert_eq!(Settings::load(&path), s);
        assert_eq!(read(&path)["auswahl"]["x"], 1);
        assert!(!std::fs::read_to_string(&path).unwrap().contains("sprache"), "erst nach einer Auswahl");
        let s = Settings { language: Some(Lang::En), ..s };
        s.save(&path, &Settings::default()).unwrap();
        assert_eq!(Settings::load(&path), s);
        std::fs::write(&path, "kaputt").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
    }

    #[test]
    fn shares_the_file_of_the_overview() {
        let base = testdir("settings_gemeinsam");
        let root = base.join("LibreOffice");
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(file(&root), root.join("LibreOffice.json"), "allein");
        let shared = base.join("Portaject.json");
        std::fs::write(&shared, r#"{"ansicht": {"theme": "papier fjord", "offen": "brave"}, "fenster": {"uebersicht": "1:2:900:600:96"}, "quellen": 1}"#).unwrap();
        assert_eq!(file(&root), shared);
        let before = Settings::load(&shared);
        // Die Übersicht stellt inzwischen etwas um, das hier niemand angefasst hat
        std::fs::write(&shared, std::fs::read_to_string(&shared).unwrap().replace("papier fjord", "kiesel schiefer")).unwrap();
        let now = Settings { size: 125, place: Place::parse("10:20:600:400:96"), ..before.clone() };
        now.save(&shared, &before).unwrap();
        let all = read(&shared);
        assert_eq!([&all["ansicht"]["theme"], &all["ansicht"]["offen"], &all["ansicht"]["schriftgroesse"]], ["kiesel schiefer", "brave", "125"]);
        assert_eq!([&all["fenster"]["uebersicht"], &all["fenster"]["libreoffice"]], ["1:2:900:600:96", "10:20:600:400:96"]);
        assert_eq!((all["quellen"].as_u64(), Settings::load(&shared).place), (Some(1), now.place));
    }

    #[test]
    fn reads_the_window_of_liboject() {
        let path = testdir("settings_liboject").join("LibreOffice.json");
        std::fs::write(&path, r#"{"fenster": "10:20:600:400:96", "abgewaehlt": {"bestandteile": ["base"]}}"#).unwrap();
        let s = Settings::load(&path);
        assert_eq!(s.place, Place::parse("10:20:600:400:96"));
        s.save(&path, &Settings::default()).unwrap();
        assert_eq!((Settings::load(&path).place, &read(&path)["abgewaehlt"]["bestandteile"][0]), (s.place, &"base".into()));
    }
}
