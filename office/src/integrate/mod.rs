//! Einbindung in Windows, alles nur für den angemeldeten Benutzer und nur auf Wunsch.

pub mod beside;
pub mod filetypes;
pub mod pin;
pub mod shortcuts;

use crate::error::Result;
use shortcuts::Place;
use std::path::{Component, Path, PathBuf};

/// Unter diesem Namen stehen Verknüpfungen und Dateitypen in Windows.
const NAME: &str = "Portaject";
/// So hieß das Programm, als es noch für sich stand. Zeigen dessen Einträge ins Leere, ziehen sie mit um.
const FORMER: &str = "Liboject";

/// Stand einer Einbindung.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Status {
    #[default]
    Off,
    On,
    /// Zeigt auf einen Ordner, den es nicht mehr gibt: verschoben, oder von Liboject umgezogen
    Moved,
}

/// Vergleicht, worauf eine Einbindung zeigt. Eine zweite, noch vorhandene Kopie zählt nicht als unsere.
fn status(target: Option<&Path>, ours: &Path) -> Status {
    match target {
        Some(p) if p.to_string_lossy().eq_ignore_ascii_case(&ours.to_string_lossy()) => Status::On,
        // Fehlt gleich das ganze Laufwerk, steckt es wohl nur gerade nicht. Derselbe Ordner unter anderem Buchstaben ist aber umgezogen
        Some(p) if !p.exists() && (drive_there(p) || without_drive(p) == without_drive(ours)) => Status::Moved,
        _ => Status::Off,
    }
}

fn drive_there(p: &Path) -> bool {
    p.ancestors().last().is_some_and(Path::exists)
}

fn without_drive(p: &Path) -> String {
    p.components().filter(|c| !matches!(c, Component::Prefix(_))).collect::<PathBuf>().to_string_lossy().to_lowercase()
}

/// Dasselbe für Einträge von Liboject. Steckt nur sein USB-Laufwerk gerade nicht, ist es nicht umgezogen.
fn former_status(target: Option<&Path>, ours: &Path) -> Status {
    match status(target, ours) {
        Status::Moved if !target.is_some_and(drive_there) => Status::Off,
        s => s,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct State {
    pub desktop: Status,
    pub start_menu: Status,
    /// Neben dem Updater. Zieht von selbst nach, steht also nie auf `Moved`
    pub beside: Status,
    pub file_types: Status,
}

impl State {
    pub fn moved(&self) -> bool {
        [self.desktop, self.start_menu, self.file_types].contains(&Status::Moved)
    }
}

pub fn state(root: &Path) -> State {
    State { desktop: shortcuts::state(Place::Desktop, root), start_menu: shortcuts::state(Place::StartMenu, root), beside: beside::state(root), file_types: filetypes::state(root) }
}

/// Nach dem Einrichten: Verknüpfungen auf Programme, die jetzt fehlen, etwa das abgewählte Base.
pub fn drop_missing(root: &Path) {
    for place in [Place::Desktop, Place::StartMenu] {
        shortcuts::drop_missing(place, root);
    }
}

/// Zieht nach, was noch auf den alten Ordner zeigt.
pub fn repair(root: &Path) -> Result<()> {
    shortcuts::repair(Place::Desktop, root)?;
    shortcuts::repair(Place::StartMenu, root)?;
    if filetypes::state(root) == Status::Moved {
        filetypes::set(root, true)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unplugged_drive_is_not_gone() {
        let ours = Path::new(r"C:\Liboject\swriter.exe");
        let free = ('D'..='Z').rev().map(|c| format!(r"{c}:\")).find(|d| !Path::new(d).exists()).unwrap();
        let away = Path::new(&free).join("Liboject").join("swriter.exe");
        assert_eq!((status(Some(&away), ours), former_status(Some(&away), ours)), (Status::Moved, Status::Off), "der eigene Ordner darf den Buchstaben wechseln");
        let other = Path::new(&free).join("Kopie").join("swriter.exe");
        assert_eq!(status(Some(&other), ours), Status::Off, "eine zweite Kopie auf dem Stick behält ihre Verknüpfungen");
        let gone = Path::new(r"C:\gibt es nicht\swriter.exe");
        assert_eq!((former_status(Some(gone), ours), former_status(Some(ours), ours), former_status(None, ours)), (Status::Moved, Status::On, Status::Off));
    }
}
