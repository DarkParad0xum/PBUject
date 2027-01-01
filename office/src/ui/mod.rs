//! Oberfläche aus Frameject (`vendor/frameject`).
//!
//! Bildschirmfoto mit Beispieldaten, ohne Netz: `--screenshot <png> [--dialog <name>] [--stand <name>] [--umfang reduziert|minimal]
//! [--windows en-US] [--pin writer]
//! [--set "modus=Dark;theme=nord;schrift=Segoe UI;verlauf=nein;sprache=en-US"]`. Namen: `App::open` und `Model::demo`.

mod app;
pub mod integrate;
mod model;
mod parts;
mod settings;
mod source;
pub mod tiles;

use crate::language;
use crate::parts::{Dropped, Preset};
use crate::sys::{message_box, MbKind};
use frameject::i18n::{t, tf};
use frameject::shot::Shot;
use frameject::window::{self, WindowOptions};
use settings::Settings;
use std::path::PathBuf;

fn arg(name: &str) -> String {
    std::env::args().skip_while(|a| a != name).nth(1).unwrap_or_default()
}

pub fn icon() -> egui::IconData {
    let img = image::load_from_memory(include_bytes!("../../assets/libreoffice.png")).map(|i| i.into_rgba8()).unwrap_or_default();
    egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() }
}

/// Absturzberichte liegen je Person auf dem PC, der Programmordner kann schreibgeschützt sein.
fn crash_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, Into::into).join("Portaject").join("abstuerze")
}

const SIZE: [f32; 2] = [820.0, 500.0];

/// Ordner der exe, dort liegen auch LibreOffice und das Profil.
fn app_root() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Into::into)).unwrap_or_else(|| PathBuf::from("."))
}

/// Öffnet das Fenster und kehrt erst nach dem Schließen zurück. Rückgabe ist der Exit-Code.
pub fn run() -> i32 {
    let shot = Shot::from_args();
    let crashes = crash_dir();
    frameject::crash::install(concat!("Portaject ", env!("CARGO_PKG_VERSION")), &crashes);
    let root = if shot.is_some() { PathBuf::from(r"D:\Portaject\LibreOffice") } else { crate::places::from_program(app_root(), "LibreOffice") };
    if shot.is_none() {
        crate::config::take_over(&root);
    }
    let file = settings::file(&root);
    let mut settings = if shot.is_some() { Settings::default() } else { Settings::load(&file) };
    for (name, value) in arg("--set").split(';').filter_map(|p| p.split_once('=')) {
        settings.set(name, value);
    }
    // Fotos sollen auf jedem Rechner gleich aussehen
    let windows = match arg("--windows") {
        _ if shot.is_none() => language::windows(),
        w if w.is_empty() => "de-DE".into(),
        w => w,
    };
    frameject::i18n::set_lang(language::ui_language(settings.language, &windows));
    if std::env::args().any(|a| a == "--pin") {
        return integrate::pin_program(&arg("--pin"), &root, settings, shot);
    }
    let options = WindowOptions {
        title: app::NAME.into(),
        size: SIZE,
        min_size: SIZE,
        place: settings.place,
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
        let demo = shot.is_some();
        let wake = ctx.clone();
        let mut model = model::Model::new(&root, windows, move || wake.request_repaint());
        if demo {
            let own = if arg("--windows").starts_with("en") { "en-US" } else { "de" };
            match arg("--umfang").as_str() {
                "reduziert" => model.wish.dropped = Dropped::preset(Preset::Reduced, own),
                "minimal" => model.wish.dropped = Dropped::preset(Preset::Minimal, own),
                _ => {}
            }
            model.demo(&arg("--stand"));
        } else {
            model.begin();
        }
        let mut app = app::App::new(hwnd, icon(), model, settings, file, root, shot);
        if demo {
            app.open(ctx, &arg("--dialog"));
        } else if let Some(c) = frameject::crash::take(&crashes).pop() {
            app.say(tf("Beim letzten Mal ist ein Fehler aufgetreten. Bericht: {}", "An error occurred last time. Report: {}", &[&c.path.display().to_string()]));
        }
        if !demo {
            app.look_after_move();
            // Aus der Übersicht über "Installieren" geöffnet
            app.ask_scope = std::env::args().any(|a| a == "--umfang");
        }
        Box::new(app)
    });
    match result {
        Ok(()) => 0,
        Err(e) => {
            message_box(app::NAME, &e, MbKind::Error);
            1
        }
    }
}
