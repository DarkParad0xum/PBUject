//! Beschreibung einer Anwendung und einer herunterladbaren Version.

use crate::apps::Category;
use crate::sources::Source;
use std::path::{Path, PathBuf};

/// Eine herunterladbare Version.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    /// Eindeutige Kennung für den Versionsvergleich.
    pub build: String,
    /// Was der Benutzer sehen soll.
    pub display: String,
    /// Dateiname für den Download.
    pub filename: String,
    pub size: u64,
    /// SHA-256 oder SHA-512 als Hexzahl, die Länge entscheidet. Leer, wenn die Quelle nichts nennt.
    pub checksum: String,
    /// Vollständige Download-Adressen.
    pub urls: Vec<String>,
    /// Sprache des Pakets, nur wo es je Sprache ein eigenes gibt.
    pub lang: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileStyle {
    Chromium,
    Mozilla,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallKind {
    Installer,
    Zip,
    /// Selbstentpackendes RAR, wird nur gelesen und nie ausgeführt
    Rar,
}

/// Alles, was eine Anwendung oder einen Kanal von den anderen unterscheidet.
#[derive(Debug)]
pub struct AppSpec {
    pub key: &'static str,
    /// Überschrift, unter der sie in der Übersicht steht
    pub category: Category,
    /// Unterordner im Programmordner, ein Kanal teilt ihn mit seiner Hauptzeile.
    pub folder_name: &'static str,
    /// Name des Kanals, `None` bei einer Hauptzeile.
    pub channel: Option<&'static str>,
    /// Fenstertitel des eigenen Updaters.
    pub app_title: &'static str,
    /// Kopfzeile im Fenster.
    pub heading: &'static str,
    /// Für Statusmeldungen, z. B. "Brave".
    pub app_name: &'static str,
    /// Kurze Form für die Übersichtsliste.
    pub short_name: &'static str,
    /// Unterordner der Installation, solange kein eigener gewählt ist.
    pub install_dirname: &'static str,
    /// Arbeitsordner während der Installation, je Kanal ein eigener.
    pub temp_dirname: &'static str,
    /// Programmdatei darin.
    pub exe_name: &'static str,
    pub state_filename: &'static str,
    /// Zustandsdatei einer anderen Anwendung, die früher in diesem Ordner lag. Ihr Programmordner
    /// wird nie überschrieben.
    pub foreign_state: Option<&'static str>,
    pub config_filename: &'static str,
    pub default_profile: &'static str,
    pub source: Source,
    pub install_kind: InstallKind,
    /// Unterzeichner aller Programmdateien, wenn die Quelle keine Prüfsumme nennt.
    pub signer: Option<&'static str>,
    pub profile_style: ProfileStyle,
    pub default_extra_args: &'static [&'static str],
    /// Pfade relativ zu `install_dirname`, die nach Installation und Update
    /// entfernt werden. Fehlt eine davon, ist das kein Fehler.
    pub remove_after_install: &'static [&'static str],
    /// Programme aus `Bin\Starter`, die mit der Installation in den Ordner kommen.
    pub starters: &'static [&'static str],
}

impl AppSpec {
    /// Programmordner, auch ein selbst gewählter.
    pub fn install_dir(&self, root: &Path) -> PathBuf {
        crate::folders::app_dir(self, root)
    }

    pub fn exe_path(&self, root: &Path) -> PathBuf {
        self.install_dir(root).join(self.exe_name)
    }

    /// Hauptordner dieser Anwendung, ohne eigenen Eintrag unterhalb von `base`.
    pub fn app_dir(&self, base: &Path) -> PathBuf {
        office::places::root(base, self.folder_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pfadmethoden() {
        let (spec, beta) = (&crate::apps::BRAVE, &crate::apps::BRAVE_BETA);
        let root = Path::new(r"D:\Tools\Browser Für Alle");
        assert_eq!(spec.install_dir(root), root.join("App"));
        assert_eq!(spec.exe_path(root), root.join("App").join("brave.exe"));
        assert_eq!(spec.app_dir(root), root.join("Brave"));
        assert_eq!((beta.app_dir(root), beta.exe_path(root)), (root.join("Brave"), root.join("Beta").join("brave.exe")));
    }
}
