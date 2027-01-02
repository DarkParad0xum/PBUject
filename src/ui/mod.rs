//! Oberfläche aus Frameject (`vendor/frameject`), gemeinsam für die Übersicht und die Einzel-Updater.
//!
//! Bildschirmfoto mit Beispieldaten, ohne Netz: `--screenshot <png> [--dialog ueber|theme|menue|fehler|beenden|quellen|ordner|sprache|browsersprache|einbinden|unten]
//! [--stand laden|download|aktuell|offen|sprache|neu|neu-gesperrt] [--zeile <n>] [--set "modus=Dark;theme=nord;schrift=Segoe UI;verlauf=nein;sprache=en-US"]`.

mod app;
mod editor;
mod format;
mod guest;
mod integrate;
mod model;
mod rows;
mod settings;

use crate::language;
use crate::launch::app_root;
use crate::sources::Overrides;
use crate::spec::AppSpec;
use crate::sys::{message_box, MbKind};
use frameject::i18n::{t, tf};
use frameject::placement::Place;
use frameject::shot::Shot;
use frameject::window::{self, WindowOptions};
use model::Model;
use settings::Settings;
use std::path::PathBuf;

fn arg(name: &str) -> String {
    std::env::args().skip_while(|a| a != name).nth(1).unwrap_or_default()
}

fn icon() -> egui::IconData {
    let img = image::load_from_memory(include_bytes!("../../assets/portaject.png")).map(|i| i.into_rgba8()).unwrap_or_default();
    egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() }
}

/// Absturzberichte liegen je Person auf dem PC, der Programmordner kann schreibgeschützt sein.
fn crash_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, Into::into).join("Portaject").join("abstuerze")
}

/// Mindestens so groß, wie "Downloadquellen" und "Ordner" es brauchen: kein Fenster wächst beim Öffnen
/// eines Dialogs und springt danach zurück.
const SIZE: [f32; 2] = [820.0, 500.0];
/// So hoch, dass beim ersten Öffnen alle Gruppen zu sehen sind.
const OVERVIEW_H: f32 = 688.0;
/// Rahmen und Titelleiste, die im gemerkten Platz mitzählen
const FRAME: [f32; 2] = [16.0, 39.0];

/// Bis 2.3.1 waren die Fenster kleiner. `text`: Schriftgröße in Prozent, sie vergrößert alles.
fn at_least(mut place: Place, text: u32) -> Place {
    let px = |i: usize| ((SIZE[i] * text as f32 / 100.0 + FRAME[i]) * place.dpi as f32 / 96.0).ceil() as i32;
    let (w, h) = (px(0), px(1));
    (place.rect.w, place.rect.h) = (place.rect.w.max(w), place.rect.h.max(h));
    place
}

/// Öffnet die Übersicht (`None`) oder den Updater für eine Anwendung und kehrt erst nach dem
/// Schließen zurück. Rückgabe ist der Exit-Code.
pub fn run(spec: Option<&'static AppSpec>) -> i32 {
    let shot = Shot::from_args();
    let crashes = crash_dir();
    frameject::crash::install(concat!("Portaject ", env!("CARGO_PKG_VERSION")), &crashes);
    let root = if shot.is_some() { PathBuf::from(if spec.is_some() { r"D:\Portaject\Edge" } else { r"D:\Portaject" }) } else {
        spec.map_or_else(app_root, |s| office::places::from_program(app_root(), s.folder_name))
    };
    let mut file = language::settings_file(&root, spec.is_some());
    if shot.is_none() {
        if spec.is_none() && !std::env::args().any(|a| a == "--pin") {
            crate::selfupdate::tidy(&root);
        }
        file = language::take_over(file, crate::install::renew_all_starters);
        if spec.is_none() && !std::env::args().any(|a| a == "--pin") {
            crate::moving::settle_soon(&root);
        }
    }
    let mut settings = if shot.is_some() { Settings::default() } else { Settings::load(&file, spec.map_or("uebersicht", |s| s.key)) };
    for (name, value) in arg("--set").split(';').filter_map(|p| p.split_once('=')) {
        settings.set(name, value);
    }
    // Fotos sollen auf jedem Rechner gleich aussehen
    let windows = if shot.is_some() { "de-DE".into() } else { language::windows() };
    frameject::i18n::set_lang(language::ui_language(settings.language, &windows));
    if std::env::args().any(|a| a == "--pin") {
        return integrate::run_pin(&arg("--pin"), spec, &root, settings, shot);
    }
    let title = spec.map_or(app::NAME, |s| s.app_title);
    let options = WindowOptions {
        title: title.into(),
        size: if spec.is_none() && shot.is_none() { [SIZE[0], OVERVIEW_H] } else { SIZE },
        min_size: SIZE,
        place: settings.place.map(|p| at_least(p, settings.size)),
        text_size: settings.size,
        icon: Some(icon()),
        screenshot_mode: shot.is_some(),
        dark: Some(settings.look.palette().dark),
        closing_text: t("Es läuft noch eine Installation.", "An installation is still running.").into(),
        ..Default::default()
    };
    let result = window::run(options, move |ctx, hwnd| {
        frameject::fonts::install(ctx, &settings.font);
        settings.look.apply(ctx);
        let wake = ctx.clone();
        let wake = move || wake.request_repaint();
        let mut model = match spec {
            Some(spec) => Model::single(&root, spec, wake),
            None => {
                let mut m = Model::overview(&root, &crate::apps::all().collect::<Vec<_>>(), wake);
                m.add_guests(&root, vec![std::sync::Arc::new(guest::LibreOffice)]);
                m
            }
        };
        model.set_open(&settings.open);
        model.overrides = Overrides::load(&file);
        let demo = shot.is_some();
        if demo {
            model.demo(&arg("--stand"));
        } else {
            for row in &model.guests {
                row.guest.begin(&row.root);
            }
            model.check();
            if spec.is_none() && settings.updates {
                model.check_own(false);
            }
        }
        let mut app = app::App::new(ctx, hwnd, icon(), model, settings, file, root, shot);
        if demo {
            app.open(ctx, &arg("--dialog"));
        } else if let Some(c) = frameject::crash::take(&crashes).pop() {
            app.say(tf("Beim letzten Mal ist ein Fehler aufgetreten. Bericht: {}", "An error occurred last time. Report: {}", &[&c.path.display().to_string()]));
        }
        if !demo {
            app.look_after_move(ctx);
        }
        Box::new(app)
    });
    match result {
        Ok(()) => 0,
        Err(e) => {
            message_box(title, &e, MbKind::Error);
            1
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn old_places_grow_to_the_minimum() {
        let grown = |s: &str, text| super::at_least(super::Place::parse(s).unwrap(), text).to_string();
        assert_eq!(grown("200:200:440:250:96", 100), "200:200:836:539:96");
        assert_eq!(grown("1:2:660:200:144", 100), "1:2:1254:809:144");
        assert_eq!(grown("1:2:900:400:96", 125), "1:2:1041:664:96");
        assert_eq!(grown("1:2:1200:900:96", 100), "1:2:1200:900:96");
    }

    /// Änderungen am Gerüst gehören ins Repo Frameject.
    #[test]
    fn frameject_is_untouched() {
        frameject::copy::check(concat!(env!("CARGO_MANIFEST_DIR"), "/vendor/frameject")).unwrap();
    }

    /// Neue Pakete brauchen ihren Lizenztext: `python werkzeuge/lizenzen.py`.
    #[test]
    fn licenses_match_the_packages() {
        use sha2::{Digest, Sha256};
        let lock = include_str!("../../Cargo.lock").replace("\r\n", "\n");
        let value = |line: &str| line.split('"').nth(1).unwrap_or_default().to_string();
        let mut list = String::new();
        for block in lock.split("[[package]]").skip(1) {
            let mut lines = block.trim_start().lines();
            let (name, version) = (value(lines.next().unwrap()), value(lines.next().unwrap()));
            if !["portaject", "office", "frameject"].contains(&name.as_str()) {
                list += &format!("{name} {version}\n");
            }
        }
        let stamp: String = Sha256::digest(list).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(include_str!("../../werkzeuge/lizenzen.stand").trim(), stamp, "werkzeuge/lizenzen.py aufrufen");
    }
}
