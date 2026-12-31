//! Anwendungen mit eigenem Fenster. In der Übersicht haben sie eine Zeile wie die anderen, aber keine Kanäle, sondern
//! Programme zum Aufklappen. Aktualisiert wird an Ort und Stelle, alles mit einer Entscheidung öffnet ihr Fenster.

use super::rows::{Action, Light, RowView};
use crate::apps::Category;
use crate::error::{PortableError, Result};
use frameject::i18n::{t, tf};
use office::install::Step;
pub use office::overview::{Offer, Stand};
pub use office::programs::Program;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Kennungen aller Gäste, auch für Einzel-Updater: sie reichen aufgeklappte Zeilen durch.
pub const KEYS: [&str; 1] = ["libreoffice"];

/// Wartet, bis das Fenster wieder zu ist.
pub type Closed = Box<dyn FnOnce() + Send>;

/// Was die Übersicht von einer solchen Anwendung braucht. `root` ist immer ihr eigener Ordner.
pub trait Guest: Send + Sync {
    fn key(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn category(&self) -> Category;
    /// Ordner neben der Übersicht
    fn dir(&self) -> &'static str;
    /// Einmal beim Start, bevor der Stand gelesen wird
    fn begin(&self, root: &Path);
    fn read(&self, root: &Path) -> Stand;
    fn in_use(&self, root: &Path) -> bool;
    fn fetch(&self, root: &Path) -> Result<Offer>;
    fn update(&self, root: &Path, offer: &Offer, on_step: &mut dyn FnMut(Step)) -> Result<()>;
    /// `None` öffnet die Auswahl aller Programme
    fn start(&self, root: &Path, program: Option<Program>) -> std::io::Result<()>;
    /// `choose`: gleich mit der Frage nach dem Umfang
    fn open(&self, root: &Path, choose: bool) -> Result<Closed>;
}

pub struct LibreOffice;

const WINDOW: &str = "Portable LibreOffice Updater.exe";

impl Guest for LibreOffice {
    fn key(&self) -> &'static str {
        KEYS[0]
    }

    fn name(&self) -> &'static str {
        "LibreOffice"
    }

    fn category(&self) -> Category {
        Category::Office
    }

    fn dir(&self) -> &'static str {
        crate::folders::GUESTS[0]
    }

    fn begin(&self, root: &Path) {
        office::overview::begin(root);
    }

    fn read(&self, root: &Path) -> Stand {
        office::overview::stand(root)
    }

    fn in_use(&self, root: &Path) -> bool {
        office::install::in_use(root)
    }

    fn fetch(&self, root: &Path) -> Result<Offer> {
        office::overview::fetch(root)
    }

    fn update(&self, root: &Path, offer: &Offer, on_step: &mut dyn FnMut(Step)) -> Result<()> {
        office::overview::update(root, offer, on_step)
    }

    fn start(&self, root: &Path, program: Option<Program>) -> std::io::Result<()> {
        // Ein offenes LibreOffice ließe das Einrichten kurz vor dem Ziel abbrechen
        if office::install::locked(root) {
            return Err(std::io::Error::other(t("Es wird gerade eingerichtet. Bitte warten, bis das fertig ist.", "It is being set up. Please wait until this has finished.")));
        }
        match program {
            Some(p) => p.start(root),
            None => office::programs::start_center(root),
        }
    }

    fn open(&self, root: &Path, choose: bool) -> Result<Closed> {
        let exe = root.join(WINDOW);
        if !exe.is_file() {
            return Err(PortableError(tf(
                "Im Ordner {} fehlt \"{}\".\n\nBitte das Paket noch einmal vollständig über den Ordner kopieren.",
                "The folder {} is missing \"{}\".\n\nPlease copy the complete package over the folder again.",
                &[self.dir(), WINDOW],
            )));
        }
        let mut child = std::process::Command::new(exe).args(choose.then_some("--umfang")).spawn().map_err(|e| {
            PortableError(tf("{} ließ sich nicht öffnen, vielleicht blockiert vom Virenscanner:\n\n{}", "{} could not be opened, it may be blocked by the virus scanner:\n\n{}", &[WINDOW, &e.to_string()]))
        })?;
        Ok(Box::new(move || {
            let _ = child.wait();
        }))
    }
}

/// Zeile eines Gastes.
pub struct GuestRow {
    pub guest: Arc<dyn Guest>,
    pub root: PathBuf,
    /// Durchgang der letzten Abfrage, 0 heißt noch keine
    pub run: u32,
    pub stand: Stand,
    pub offer: Option<Offer>,
    /// Spalten "installiert" und "verfügbar"
    pub installed: String,
    pub available: String,
    /// Steht beim Stand: warum eine Abfrage scheiterte oder etwas ausgelassen wurde
    pub note: Option<String>,
    pub view: RowView,
    /// Das eigene Fenster ist offen, dort kann gerade eingerichtet werden
    pub window: bool,
}

impl GuestRow {
    pub fn present(&self) -> bool {
        self.stand.version.is_some()
    }

    /// Zählt für "Alle aktualisieren".
    pub fn wants_update(&self) -> bool {
        self.view.needs_update && !self.window
    }
}

/// Bewertung eines Angebots und was dazu zu sagen ist.
pub fn guest_view(offer: &Offer) -> (RowView, Option<String>) {
    use office::overview::Action as Todo;
    let view = |light, action| RowView { light, action, action_enabled: true, needs_update: action == Action::Update, newer_than_offered: action == Action::StepBack };
    if offer.gone && offer.action != Todo::Install {
        let note = t("Der gewählte Zweig wird nicht mehr angeboten", "The chosen branch is no longer offered");
        return (view(Light::Unknown, Action::SetUp), Some(note.into()));
    }
    let view = match offer.action {
        Todo::Install => view(Light::Missing, Action::Install),
        Todo::Update => view(Light::Outdated, Action::Update),
        Todo::Rearrange => view(Light::Changed, Action::Rearrange),
        Todo::Help => view(Light::Changed, Action::SetUp),
        Todo::StepBack => view(Light::Unknown, Action::StepBack),
        Todo::None => view(Light::Current, Action::SetUp),
    };
    (view, None)
}
