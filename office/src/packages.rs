//! Die Installationspakete: frisch geladen oder aus dem Ordner `Paket`, wenn sie jemand behalten wollte. Dann muss eine andere
//! Auswahl derselben Version nichts mehr herunterladen.

use crate::download::{fits, Progress, RemoteFile};
use crate::error::Result;
use std::path::{Path, PathBuf};

pub fn dir(root: &Path) -> PathBuf {
    root.join("Paket")
}

/// So heißen die Pakete, alles andere im Ordner geht uns nichts an.
fn ours(name: &str) -> bool {
    name.starts_with("LibreOffice") && name.ends_with(".msi") && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// Platz eines Pakets, `None` bei einer Adresse mit unbrauchbarem Namen.
fn place(root: &Path, file: &RemoteFile) -> Option<PathBuf> {
    file.url.rsplit('/').next().filter(|n| ours(n)).map(|n| dir(root).join(n))
}

/// Liegt es bereit? Nur Name und Größe, geprüft wird erst beim Einrichten.
pub fn kept(root: &Path, file: &RemoteFile) -> bool {
    place(root, file).and_then(|p| p.metadata().ok()).is_some_and(|m| m.is_file() && (m.len() == file.size || file.size == 0))
}

/// Gibt den Ort des geprüften Pakets zurück. Geladen wird nach `temp`, mit `keep` zieht es danach nach `Paket`.
pub(crate) fn fetch(root: &Path, file: &RemoteFile, temp: &Path, keep: bool, download: &dyn Fn(&RemoteFile, &Path, Progress) -> Result<()>, on_progress: Progress) -> Result<PathBuf> {
    let place = place(root, file);
    if let Some(p) = place.as_ref().filter(|p| kept(root, file) && fits(p, file)) {
        return Ok(p.clone());
    }
    let fresh = temp.join("LibreOffice.msi");
    download(file, &fresh, on_progress)?;
    let Some(place) = place.filter(|_| keep) else { return Ok(fresh) };
    // Klappt das Behalten nicht, wird trotzdem eingerichtet
    let moved = std::fs::create_dir_all(dir(root)).and_then(|()| std::fs::rename(&fresh, &place));
    Ok(if moved.is_ok() { place } else { fresh })
}

/// Behält nur `keep`. Fremde Dateien bleiben, und mit ihnen der Ordner.
pub(crate) fn tidy(root: &Path, keep: &[&RemoteFile]) {
    let keep: Vec<PathBuf> = keep.iter().filter_map(|f| place(root, f)).collect();
    for e in std::fs::read_dir(dir(root)).into_iter().flatten().flatten() {
        if e.file_name().to_str().is_some_and(ours) && !keep.contains(&e.path()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let _ = std::fs::remove_dir(dir(root));
}

/// Der Haken ist weg.
pub fn clear(root: &Path) {
    tidy(root, &[]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;

    #[test]
    fn only_our_names() {
        for n in ["LibreOffice_26.8.4_Win_x86-64.msi", "LibreOffice_26.8.4_Win_x86-64_helppack_pt-BR.msi"] {
            assert!(ours(n), "{n}");
        }
        for n in ["", "x.msi", "LibreOffice.exe", "LibreOffice_..\\x.msi", "LibreOffice x.msi", "LibreOffice?a=.msi"] {
            assert!(!ours(n), "{n}");
        }
    }

    #[test]
    fn foreign_files_stay() {
        let root = testdir("paket_fremd");
        clear(&root);
        std::fs::create_dir_all(dir(&root)).unwrap();
        for n in ["LibreOffice_26.8.3_Win_x86-64.msi", "Notiz.txt"] {
            std::fs::write(dir(&root).join(n), "x").unwrap();
        }
        clear(&root);
        let left: Vec<_> = std::fs::read_dir(dir(&root)).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, ["Notiz.txt"]);
        std::fs::remove_file(dir(&root).join("Notiz.txt")).unwrap();
        clear(&root);
        assert!(!dir(&root).exists());
    }
}
