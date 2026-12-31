//! Verknüpfungen auf dem Desktop und im Startmenü.

use super::{former_status, status, Status, FORMER, NAME};
use crate::error::{PortableError, Result};
use crate::programs::Program;
use std::path::{Path, PathBuf};
use windows::core::{Interface, HSTRING};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Desktop,
    StartMenu,
}

pub(super) fn win_err(e: windows::core::Error) -> PortableError {
    PortableError(format!("{} (0x{:08X})", e.message(), e.code().0))
}

/// Wo die Verknüpfungen liegen und wie sie heißen.
struct Spot {
    dir: PathBuf,
    name: &'static str,
}

impl Spot {
    fn link(&self, p: Program) -> PathBuf {
        self.dir.join(format!("{} ({}).lnk", p.title(), self.name))
    }

    fn status(&self, p: Program, root: &Path) -> Status {
        let compare = if self.name == FORMER { former_status } else { status };
        compare(read_link(&self.link(p)).as_deref(), &p.exe(root))
    }
}

/// Der Desktop kann nach OneDrive umgeleitet sein, deshalb fragt das Windows.
fn base(place: Place) -> Result<PathBuf> {
    let id = match place {
        Place::Desktop => &FOLDERID_Desktop,
        Place::StartMenu => &FOLDERID_Programs,
    };
    // SAFETY: bekannte Kennung, der Text wird kopiert und danach freigegeben.
    unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map_err(win_err)?;
        let text = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(PathBuf::from(text.map_err(|e| PortableError(e.to_string()))?))
    }
}

/// Der heutige Ort und der von Liboject. Im Startmenü hat jeder seinen Ordner.
fn spots(place: Place, base: &Path) -> [Spot; 2] {
    [NAME, FORMER].map(|name| Spot { name, dir: if place == Place::StartMenu { base.join(name) } else { base.into() } })
}

fn start_com() {
    // SAFETY: mehrfach erlaubt, "schon in anderer Betriebsart" stört hier nicht.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

fn write_link(file: &Path, p: Program, root: &Path) -> Result<()> {
    let exe = p.exe(root);
    let write = || -> windows::core::Result<()> {
        // SAFETY: COM läuft in diesem Faden, alle Texte leben über die Aufrufe hinaus.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            link.SetWorkingDirectory(&HSTRING::from(root.as_os_str()))?;
            // Mit der Kennung hängt das Fenster später am selben Symbol
            let store: IPropertyStore = link.cast()?;
            store.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(p.app_id().as_str()))?;
            store.Commit()?;
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(file.as_os_str()), true)
        }
    };
    start_com();
    write().map_err(win_err)
}

/// Ziel einer vorhandenen Verknüpfung.
fn read_link(file: &Path) -> Option<PathBuf> {
    if !file.is_file() {
        return None;
    }
    start_com();
    let read = || -> windows::core::Result<PathBuf> {
        // SAFETY: wie oben, der Puffer hat Platz für einen langen Pfad.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.cast::<IPersistFile>()?.Load(&HSTRING::from(file.as_os_str()), STGM_READ)?;
            let mut buf = [0u16; 1024];
            link.GetPath(&mut buf, std::ptr::null_mut(), 0)?;
            let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
            Ok(PathBuf::from(String::from_utf16_lossy(&buf[..end])))
        }
    };
    read().ok()
}

fn state_in([now, former]: &[Spot; 2], root: &Path) -> Status {
    let all = Program::MAIN.map(|p| now.status(p, root));
    if all.contains(&Status::Moved) || Program::MAIN.iter().any(|p| former.status(*p, root) == Status::Moved) {
        Status::Moved
    } else if all.iter().all(|s| *s == Status::On) {
        Status::On
    } else {
        // Einzelne legt auch das Anheften an, das ist noch kein gesetzter Haken
        Status::Off
    }
}

/// Entfernt, was von Liboject ins Leere zeigt. Ein Liboject, das es noch gibt, behält seine Verknüpfungen.
fn drop_former(former: &Spot, p: Program, root: &Path) -> Result<bool> {
    let dead = former.status(p, root) == Status::Moved;
    if dead {
        std::fs::remove_file(former.link(p))?;
    }
    Ok(dead)
}

/// Zieht nur vorhandene Verknüpfungen nach.
fn repair_in([now, former]: &[Spot; 2], root: &Path) -> Result<()> {
    for p in Program::MAIN {
        if former.status(p, root) == Status::Moved || now.status(p, root) == Status::Moved {
            std::fs::create_dir_all(&now.dir)?;
            write_link(&now.link(p), p, root)?;
            drop_former(former, p, root)?;
        }
    }
    Ok(())
}

fn set_in([now, former]: &[Spot; 2], root: &Path, on: bool) -> Result<()> {
    if on {
        std::fs::create_dir_all(&now.dir)?;
    }
    for p in Program::MAIN {
        if on {
            write_link(&now.link(p), p, root)?;
        } else if now.status(p, root) != Status::Off {
            // Verknüpfungen einer anderen Kopie bleiben
            std::fs::remove_file(now.link(p))?;
        }
        drop_former(former, p, root)?;
    }
    Ok(())
}

/// Leere Ordner im Startmenü bleiben nicht zurück.
fn tidy(place: Place, spots: &[Spot; 2]) {
    if place == Place::StartMenu {
        for s in spots {
            let _ = std::fs::remove_dir(&s.dir);
        }
    }
}

pub fn state(place: Place, root: &Path) -> Status {
    base(place).map_or(Status::Off, |b| state_in(&spots(place, &b), root))
}

pub fn set(place: Place, root: &Path, on: bool) -> Result<()> {
    let spots = spots(place, &base(place)?);
    let result = set_in(&spots, root, on);
    tidy(place, &spots);
    result
}

pub fn repair(place: Place, root: &Path) -> Result<()> {
    let spots = spots(place, &base(place)?);
    let result = repair_in(&spots, root);
    tidy(place, &spots);
    result
}

/// Zum Anheften verlangt Windows einen Eintrag im Startmenü.
pub fn ensure_in_start_menu(p: Program, root: &Path) -> Result<()> {
    let [now, _] = spots(Place::StartMenu, &base(Place::StartMenu)?);
    std::fs::create_dir_all(&now.dir)?;
    write_link(&now.link(p), p, root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;

    fn root(base: &Path, name: &str) -> PathBuf {
        let root = base.join(name);
        std::fs::create_dir_all(root.join("App/program")).unwrap();
        for p in Program::MAIN {
            std::fs::write(p.exe(&root), "x").unwrap();
        }
        root
    }

    #[test]
    fn anlegen_nachziehen_entfernen() {
        let base = testdir("verknuepfungen");
        let (dir, first) = (base.join("Desktop"), root(&base, "Größe ä"));
        let desk = spots(Place::Desktop, &dir);
        assert_eq!(state_in(&desk, &first), Status::Off);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Writer.lnk"), "fremd").unwrap();
        set_in(&desk, &first, true).unwrap();
        assert_eq!((state_in(&desk, &first), std::fs::read_dir(&dir).unwrap().count()), (Status::On, 5));
        assert_eq!(read_link(&dir.join("Calc (Portaject).lnk")).unwrap(), Program::Calc.exe(&first));
        // Eine zweite Kopie sieht fremde Verknüpfungen und lässt sie in Ruhe
        let second = root(&base, "zweite");
        assert_eq!(state_in(&desk, &second), Status::Off);
        set_in(&desk, &second, false).unwrap();
        assert_eq!(state_in(&desk, &first), Status::On);
        // Verschoben
        let moved = base.join("woanders");
        std::fs::rename(&first, &moved).unwrap();
        assert_eq!(state_in(&desk, &moved), Status::Moved);
        set_in(&desk, &moved, true).unwrap();
        assert_eq!((state_in(&desk, &moved), read_link(&dir.join("Draw (Portaject).lnk")).unwrap()), (Status::On, Program::Draw.exe(&moved)));
        set_in(&desk, &moved, false).unwrap();
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, ["Writer.lnk"]);
    }

    #[test]
    fn ein_einzelner_eintrag_ist_noch_kein_haken() {
        let base = testdir("verknuepfung_einzeln");
        let (dir, old) = (base.join("Start"), root(&base, "alt"));
        let desk = spots(Place::Desktop, &dir);
        std::fs::create_dir_all(&dir).unwrap();
        // So bleibt es nach dem Anheften von Writer zurück
        write_link(&desk[0].link(Program::Writer), Program::Writer, &old).unwrap();
        assert_eq!(state_in(&desk, &old), Status::Off);
        let new = base.join("neu");
        std::fs::rename(&old, &new).unwrap();
        assert_eq!(state_in(&desk, &new), Status::Moved);
        repair_in(&desk, &new).unwrap();
        assert_eq!(read_link(&desk[0].link(Program::Writer)).unwrap(), Program::Writer.exe(&new));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nichts Neues dazu");
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut all: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        all.sort();
        all
    }

    /// Von Liboject umgezogen: der alte Ordner ist weg, seine Verknüpfungen zeigen ins Leere.
    #[test]
    fn former_entries_move_over() {
        let base = testdir("verknuepfung_umzug");
        for (n, place) in [Place::Desktop, Place::StartMenu].into_iter().enumerate() {
            let old = root(&base, &format!("Liboject {n}"));
            let all = spots(place, &base.join(format!("Ort {n}")));
            std::fs::create_dir_all(&all[1].dir).unwrap();
            for p in [Program::Writer, Program::Draw] {
                write_link(&all[1].link(p), p, &old).unwrap();
            }
            let new = base.join(format!("LibreOffice {n}"));
            std::fs::rename(&old, &new).unwrap();
            assert_eq!(state_in(&all, &new), Status::Moved);
            repair_in(&all, &new).unwrap();
            assert_eq!(names(&all[0].dir), ["Draw (Portaject).lnk", "Writer (Portaject).lnk"], "nur was es gab");
            assert_eq!(read_link(&all[0].link(Program::Draw)).unwrap(), Program::Draw.exe(&new));
            tidy(place, &all);
            assert_eq!((state_in(&all, &new), all[1].dir.exists()), (Status::Off, place == Place::Desktop));
        }
    }

    #[test]
    fn a_living_liboject_is_left_alone() {
        let base = testdir("verknuepfung_daneben");
        let (old, new) = (root(&base, "Liboject"), root(&base, "LibreOffice"));
        let all = spots(Place::Desktop, &base.join("Desktop"));
        std::fs::create_dir_all(&all[1].dir).unwrap();
        write_link(&all[1].link(Program::Calc), Program::Calc, &old).unwrap();
        assert_eq!(state_in(&all, &new), Status::Off);
        repair_in(&all, &new).unwrap();
        set_in(&all, &new, true).unwrap();
        assert_eq!((state_in(&all, &new), names(&all[0].dir).len()), (Status::On, 5));
        set_in(&all, &new, false).unwrap();
        assert_eq!(names(&all[0].dir), ["Calc (Liboject).lnk"]);
    }

    #[test]
    fn kennung_steht_in_der_verknuepfung() {
        let base = testdir("verknuepfung_kennung");
        let root = root(&base, "x");
        let file = base.join("w.lnk");
        write_link(&file, Program::Writer, &root).unwrap();
        let bytes: Vec<u16> = std::fs::read(&file).unwrap().windows(2).map(|w| u16::from_le_bytes([w[0], w[1]])).collect();
        let id: Vec<u16> = "TheDocumentFoundation.LibreOffice.Writer".encode_utf16().collect();
        assert!(bytes.iter().step_by(1).enumerate().any(|(i, _)| id.iter().enumerate().all(|(k, c)| bytes.get(i + 2 * k) == Some(c))));
    }
}
