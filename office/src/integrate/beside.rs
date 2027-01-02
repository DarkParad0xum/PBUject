//! Verknüpfungen im Hauptordner von LibreOffice, gleich neben dem Updater. Sie wandern mit ihm, deshalb zieht sie jeder Start
//! ohne Rückfrage nach, und bis dahin findet Windows das Ziel über den relativen Pfad.

use super::shortcuts::{read_link, write_link, Entry};
use super::{status, Status};
use crate::error::Result;
use crate::programs::{start_center_exe, Program};
use std::path::{Path, PathBuf};

/// Mit "LibreOffice" vorn stehen sie in der Liste beieinander.
fn links(root: &Path) -> Vec<(PathBuf, PathBuf, Option<Program>)> {
    let start = (root.join("LibreOffice.lnk"), start_center_exe(root), None);
    std::iter::once(start).chain(Program::ALL.map(|p| (root.join(format!("LibreOffice {}.lnk", p.title())), p.exe(root), Some(p)))).collect()
}

fn write(file: &Path, exe: &Path, p: Option<Program>) -> Result<()> {
    // Ohne festen Ordner zum Starten, der wäre nach einem Umzug falsch
    write_link(file, &Entry { name: String::new(), exe: exe.into(), dir: PathBuf::new(), app_id: p.map(Program::app_id) }, false)
}

/// Gesetzt, wenn für das Startcenter und alle Programme aus [`Program::MAIN`] eine daliegt.
pub fn state(root: &Path) -> Status {
    let all = links(root).into_iter().filter(|(_, _, p)| p.is_none_or(|p| Program::MAIN.contains(&p))).all(|(file, ..)| file.is_file());
    if all { Status::On } else { Status::Off }
}

/// Ohne das Programm gibt es auch keine Verknüpfung.
pub fn set(root: &Path, on: bool) -> Result<()> {
    for (file, exe, p) in links(root) {
        if on && exe.is_file() {
            write(&file, &exe, p)?;
        } else if file.is_file() {
            std::fs::remove_file(file)?;
        }
    }
    Ok(())
}

/// Nach dem Verschieben oder Kopieren des Ordners. Legt nichts Neues an.
pub fn follow(root: &Path) {
    for (file, exe, p) in links(root) {
        if exe.is_file() && read_link(&file).is_some_and(|old| status(Some(&old), &exe) != Status::On) {
            // Auf einem schreibgeschützten Stick geht es nicht, der relative Pfad hilft dort trotzdem
            let _ = write(&file, &exe, p);
        }
    }
}

/// Nach dem Einrichten: beim ersten Mal alle, später nur, wer sie behalten hat.
pub fn after_install(root: &Path, first: bool) -> Result<()> {
    if first || state(root) == Status::On {
        return set(root, true);
    }
    for (file, exe, _) in links(root) {
        if !exe.is_file() && file.is_file() {
            std::fs::remove_file(file)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::integrate::shortcuts::resolve;
    use crate::testutil::testdir;
    use std::fs;

    fn root(base: &Path, name: &str) -> PathBuf {
        let root = base.join(name);
        fs::create_dir_all(root.join("App/program")).unwrap();
        for (_, exe, _) in links(&root) {
            fs::write(exe, "x").unwrap();
        }
        root
    }

    fn there(root: &Path) -> Vec<String> {
        let mut all: Vec<String> = fs::read_dir(root).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".lnk")).collect();
        all.sort();
        all
    }

    #[test]
    fn first_install_then_as_chosen() {
        let root = root(&testdir("daneben"), "Größe ä");
        fs::remove_file(Program::Base.exe(&root)).unwrap();
        after_install(&root, true).unwrap();
        assert_eq!(there(&root), ["LibreOffice Calc.lnk", "LibreOffice Draw.lnk", "LibreOffice Impress.lnk", "LibreOffice Math.lnk", "LibreOffice Writer.lnk", "LibreOffice.lnk"]);
        assert_eq!((state(&root), read_link(&root.join("LibreOffice.lnk")).unwrap()), (Status::On, start_center_exe(&root)));
        // Base dazu, Math weg
        fs::write(Program::Base.exe(&root), "x").unwrap();
        fs::remove_file(Program::Math.exe(&root)).unwrap();
        after_install(&root, false).unwrap();
        assert!(root.join("LibreOffice Base.lnk").exists() && !root.join("LibreOffice Math.lnk").exists());
        // Abgewählt bleibt abgewählt
        set(&root, false).unwrap();
        after_install(&root, false).unwrap();
        assert_eq!((there(&root).len(), state(&root)), (0, Status::Off));
    }

    /// Einzeln gelöschte kommen nicht wieder, eigene Dateien bleiben.
    #[test]
    fn single_ones_may_be_deleted() {
        let root = root(&testdir("daneben_einzeln"), "x");
        fs::write(root.join("Brief.lnk"), "eigene").unwrap();
        set(&root, true).unwrap();
        fs::remove_file(root.join("LibreOffice Draw.lnk")).unwrap();
        fs::remove_file(Program::Math.exe(&root)).unwrap();
        after_install(&root, false).unwrap();
        follow(&root);
        assert!(!root.join("LibreOffice Draw.lnk").exists() && !root.join("LibreOffice Math.lnk").exists() && root.join("LibreOffice Calc.lnk").exists());
        set(&root, false).unwrap();
        assert_eq!(there(&root), ["Brief.lnk"]);
    }

    /// Eine Kopie des Ordners darf nicht die alte starten, auch wenn es die noch gibt.
    #[test]
    fn moves_with_the_folder() {
        let base = testdir("daneben_umzug");
        let (old, new) = (root(&base, "alt"), root(&base, "neu"));
        set(&old, true).unwrap();
        for name in there(&old) {
            fs::copy(old.join(&name), new.join(&name)).unwrap();
        }
        follow(&new);
        assert_eq!(read_link(&new.join("LibreOffice Writer.lnk")).unwrap(), Program::Writer.exe(&new));
        assert_eq!(read_link(&old.join("LibreOffice Writer.lnk")).unwrap(), Program::Writer.exe(&old));
    }

    /// Anderer Laufwerksbuchstabe und noch nichts von Portaject gestartet: Windows nimmt den relativen Pfad.
    #[test]
    fn windows_finds_the_target_without_us() {
        let base = testdir("daneben_relativ");
        let (old, new) = (root(&base, "alt"), root(&base, "neu"));
        set(&old, true).unwrap();
        fs::copy(old.join("LibreOffice Calc.lnk"), new.join("LibreOffice Calc.lnk")).unwrap();
        fs::remove_dir_all(&old).unwrap();
        assert_eq!(resolve(&new.join("LibreOffice Calc.lnk")).unwrap(), Program::Calc.exe(&new));
    }
}
