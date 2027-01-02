//! Verknüpfungen auf dem Desktop und im Startmenü, für LibreOffice und über `Entry` für jede andere Anwendung.

use super::{former_status, status, Status, FORMER, NAME};
use crate::error::{PortableError, Result};
use crate::programs::Program;
use std::path::{Path, PathBuf};
use windows::core::{Interface, HSTRING};
use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ, STGM_READWRITE};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT, SLR_NOSEARCH, SLR_NOTRACK, SLR_NOUPDATE, SLR_NO_UI};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Desktop,
    StartMenu,
}

pub(super) fn win_err(e: windows::core::Error) -> PortableError {
    PortableError(format!("{} (0x{:08X})", e.message(), e.code().0))
}

/// Eine einzelne Verknüpfung.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Dateiname ohne `.lnk`, so steht sie im Startmenü
    pub name: String,
    pub exe: PathBuf,
    /// Darin startet sie, leer überlässt es Windows
    pub dir: PathBuf,
    /// Unter dieser Kennung gruppiert Windows die Fenster in der Taskleiste. Ohne sie lässt sich nichts anheften.
    pub app_id: Option<String>,
}

impl Entry {
    /// `Firefox (Portaject)`: so ist es in der Suche von Windows nicht mit einem installierten zu verwechseln.
    pub fn new(title: &str, exe: PathBuf, dir: &Path, app_id: String) -> Entry {
        Entry { name: labeled(title, NAME), exe, dir: dir.into(), app_id: Some(app_id) }
    }

    pub fn of(p: Program, root: &Path) -> Entry {
        Entry::new(p.title(), p.exe(root), root, p.app_id())
    }

    fn file(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.lnk", self.name))
    }

    fn status(&self, dir: &Path) -> Status {
        status(read_link(&self.file(dir)).as_deref(), &self.exe)
    }

    fn set(&self, dir: &Path, on: bool) -> Result<()> {
        if on {
            let file = self.file(dir);
            let have = self.status(dir);
            if have == Status::On && read(&file).is_some_and(|f| self.app_id.as_ref().is_none_or(|id| *id == f.app_id)) {
                return Ok(());
            }
            std::fs::create_dir_all(dir)?;
            write_link(&file, self, have != Status::Off)?;
        } else if self.status(dir) != Status::Off {
            // Verknüpfungen einer anderen Kopie bleiben
            std::fs::remove_file(self.file(dir))?;
        }
        Ok(())
    }
}

fn labeled(title: &str, name: &str) -> String {
    format!("{title} ({name})")
}

/// Ordner der Verknüpfungen von Portaject.
fn folder(place: Place) -> Result<PathBuf> {
    let base = base(place)?;
    Ok(if place == Place::StartMenu { base.join(NAME) } else { base })
}

pub fn entry_status(place: Place, e: &Entry) -> Status {
    folder(place).map_or(Status::Off, |dir| e.status(&dir))
}

pub fn set_entry(place: Place, e: &Entry, on: bool) -> Result<()> {
    let dir = folder(place)?;
    let result = e.set(&dir, on);
    if place == Place::StartMenu {
        let _ = std::fs::remove_dir(&dir);
    }
    result
}

/// Ziele aller Verknüpfungen, die an der Taskleiste hängen, in Kleinbuchstaben. Windows legt sie dort selbst ab.
pub fn pinned() -> std::collections::BTreeSet<String> {
    let dir = std::env::var_os("APPDATA").map(|a| Path::new(&a).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"));
    let files = dir.and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten();
    files.filter_map(|f| read_link(&f.path())).map(|p| p.to_string_lossy().to_lowercase()).collect()
}

/// Wo die Verknüpfungen liegen und wie sie heißen.
struct Spot {
    dir: PathBuf,
    name: &'static str,
}

impl Spot {
    fn link(&self, p: Program) -> PathBuf {
        self.dir.join(format!("{}.lnk", labeled(p.title(), self.name)))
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

/// `keep`: ändert nur Ziel und Kennung, Argumente, Symbol und Tastenkürzel des Benutzers bleiben.
pub(super) fn write_link(file: &Path, e: &Entry, keep: bool) -> Result<()> {
    let write = || -> windows::core::Result<()> {
        // SAFETY: COM läuft in diesem Faden, alle Texte leben über die Aufrufe hinaus.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            if keep {
                link.cast::<IPersistFile>()?.Load(&HSTRING::from(file.as_os_str()), STGM_READWRITE)?;
            }
            link.SetPath(&HSTRING::from(e.exe.as_os_str()))?;
            link.SetRelativePath(&HSTRING::from(file.as_os_str()), 0)?;
            if !e.dir.as_os_str().is_empty() {
                link.SetWorkingDirectory(&HSTRING::from(e.dir.as_os_str()))?;
            }
            // Mit der Kennung hängt das Fenster später am selben Symbol
            if let Some(id) = &e.app_id {
                let store: IPropertyStore = link.cast()?;
                store.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(id.as_str()))?;
                store.Commit()?;
            }
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(file.as_os_str()), true)
        }
    };
    start_com();
    write().map_err(win_err)
}

/// Inhalt einer vorhandenen Verknüpfung.
pub struct Found {
    pub exe: PathBuf,
    pub args: String,
    pub app_id: String,
}

fn read(file: &Path) -> Option<Found> {
    look(file, false)
}

/// Wohin ein Doppelklick führt, auch wenn das Ziel umgezogen ist.
#[cfg(test)]
pub(super) fn resolve(file: &Path) -> Option<PathBuf> {
    look(file, true).map(|f| f.exe)
}

fn look(file: &Path, search: bool) -> Option<Found> {
    if !file.is_file() {
        return None;
    }
    start_com();
    let text = |buf: &[u16]| String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(buf.len())]);
    let read = || -> windows::core::Result<Found> {
        // SAFETY: wie oben, der Puffer hat Platz für einen langen Pfad.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.cast::<IPersistFile>()?.Load(&HSTRING::from(file.as_os_str()), STGM_READ)?;
            if search {
                link.Resolve(HWND::default(), (SLR_NO_UI.0 | SLR_NOSEARCH.0 | SLR_NOTRACK.0 | SLR_NOUPDATE.0) as u32)?;
            }
            let mut buf = [0u16; 1024];
            link.GetPath(&mut buf, std::ptr::null_mut(), 0)?;
            let exe = text(&buf).into();
            link.GetArguments(&mut buf)?;
            let app_id = link.cast::<IPropertyStore>()?.GetValue(&PKEY_AppUserModel_ID)?.to_string();
            Ok(Found { exe, args: text(&buf), app_id })
        }
    };
    read().ok()
}

/// Ziel einer vorhandenen Verknüpfung.
pub(super) fn read_link(file: &Path) -> Option<PathBuf> {
    read(file).map(|f| f.exe)
}

/// Entfernt Verknüpfungen, die ein Browser von sich aus direkt ins Startmenü gelegt hat, nicht in einen Ordner darin.
pub fn remove_strays(stray: impl Fn(&Found) -> bool) {
    if let Ok(dir) = base(Place::StartMenu) {
        remove_strays_in(&dir, stray);
    }
}

fn remove_strays_in(dir: &Path, stray: impl Fn(&Found) -> bool) {
    for file in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()) {
        if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) && read(&file).is_some_and(|f| stray(&f)) {
            let _ = std::fs::remove_file(file);
        }
    }
}

fn state_in([now, former]: &[Spot; 2], root: &Path) -> Status {
    if Program::ALL.into_iter().any(|p| [now, former].iter().any(|s| s.status(p, root) == Status::Moved)) {
        Status::Moved
    } else if Program::MAIN.into_iter().all(|p| now.status(p, root) == Status::On) {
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
    for p in Program::ALL {
        if former.status(p, root) == Status::Moved || now.status(p, root) == Status::Moved {
            Entry::of(p, root).set(&now.dir, p.exe(root).is_file())?;
            drop_former(former, p, root)?;
        }
    }
    Ok(())
}

/// Ohne das Programm gibt es auch keine Verknüpfung.
fn set_one_in([now, former]: &[Spot; 2], p: Program, root: &Path, on: bool) -> Result<()> {
    Entry::of(p, root).set(&now.dir, on && p.exe(root).is_file())?;
    drop_former(former, p, root).map(drop)
}

fn set_in(spots: &[Spot; 2], root: &Path, on: bool) -> Result<()> {
    Program::ALL.into_iter().try_for_each(|p| set_one_in(spots, p, root, on))
}

fn drop_missing_in(now: &Spot, root: &Path) {
    for p in Program::ALL.into_iter().filter(|p| !p.exe(root).is_file() && now.status(*p, root) == Status::On) {
        let _ = std::fs::remove_file(now.link(p));
    }
}

pub fn drop_missing(place: Place, root: &Path) {
    if let Ok(b) = base(place) {
        let spots = spots(place, &b);
        drop_missing_in(&spots[0], root);
        tidy(place, &spots);
    }
}

fn one_in([now, former]: &[Spot; 2], p: Program, root: &Path) -> Status {
    match (now.status(p, root), former.status(p, root)) {
        (_, Status::Moved) => Status::Moved,
        (s, _) => s,
    }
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

/// Stand und Haken für ein einzelnes Programm.
pub fn program_status(place: Place, p: Program, root: &Path) -> Status {
    base(place).map_or(Status::Off, |b| one_in(&spots(place, &b), p, root))
}

pub fn set_program(place: Place, p: Program, root: &Path, on: bool) -> Result<()> {
    let spots = spots(place, &base(place)?);
    let result = set_one_in(&spots, p, root, on);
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
pub fn ensure_in_start_menu(e: &Entry) -> Result<()> {
    set_entry(Place::StartMenu, e, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;

    fn root(base: &Path, name: &str) -> PathBuf {
        let root = base.join(name);
        std::fs::create_dir_all(root.join("App/program")).unwrap();
        for p in Program::ALL {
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
        assert_eq!((state_in(&desk, &first), std::fs::read_dir(&dir).unwrap().count()), (Status::On, 7));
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

    /// Nur was installiert ist, und wer schon die vier von früher hat, behält den Haken.
    #[test]
    fn only_installed_programs() {
        let base = testdir("verknuepfung_fehlt");
        let root = root(&base, "LibreOffice");
        let desk = spots(Place::Desktop, &base.join("Desktop"));
        std::fs::remove_file(Program::Base.exe(&root)).unwrap();
        set_in(&desk, &root, true).unwrap();
        let there = || Program::ALL.into_iter().filter(|p| desk[0].link(*p).exists()).count();
        assert_eq!((there(), desk[0].link(Program::Base).exists(), state_in(&desk, &root)), (5, false, Status::On));
        std::fs::remove_file(desk[0].link(Program::Math)).unwrap();
        assert_eq!(state_in(&desk, &root), Status::On, "wie bis 2.5.3");
        // Abgewählt: beim nächsten Einrichten geht die Verknüpfung mit
        set_in(&desk, &root, true).unwrap();
        std::fs::remove_file(Program::Math.exe(&root)).unwrap();
        drop_missing_in(&desk[0], &root);
        assert_eq!((there(), desk[0].link(Program::Math).exists()), (4, false));
    }

    #[test]
    fn ein_einzelner_eintrag_ist_noch_kein_haken() {
        let base = testdir("verknuepfung_einzeln");
        let (dir, old) = (base.join("Start"), root(&base, "alt"));
        let desk = spots(Place::Desktop, &dir);
        std::fs::create_dir_all(&dir).unwrap();
        // So bleibt es nach dem Anheften von Writer zurück
        write_link(&desk[0].link(Program::Writer), &Entry::of(Program::Writer, &old), false).unwrap();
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
                write_link(&all[1].link(p), &Entry::of(p, &old), false).unwrap();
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
        write_link(&all[1].link(Program::Calc), &Entry::of(Program::Calc, &old), false).unwrap();
        assert_eq!(state_in(&all, &new), Status::Off);
        repair_in(&all, &new).unwrap();
        set_in(&all, &new, true).unwrap();
        assert_eq!((state_in(&all, &new), names(&all[0].dir).len()), (Status::On, 7));
        set_in(&all, &new, false).unwrap();
        assert_eq!(names(&all[0].dir), ["Calc (Liboject).lnk"]);
    }

    #[test]
    fn programs_one_by_one() {
        let base = testdir("verknuepfung_je_programm");
        let (root, old) = (root(&base, "LibreOffice"), root(&base, "Liboject"));
        let all = spots(Place::StartMenu, &base.join("Start"));
        set_one_in(&all, Program::Calc, &root, true).unwrap();
        assert_eq!((names(&all[0].dir), one_in(&all, Program::Calc, &root), one_in(&all, Program::Draw, &root)), (vec!["Calc (Portaject).lnk".into()], Status::On, Status::Off));
        // Ein Rest von Liboject zählt als verschoben und geht mit dem Haken weg
        std::fs::create_dir_all(&all[1].dir).unwrap();
        write_link(&all[1].link(Program::Draw), &Entry::of(Program::Draw, &old), false).unwrap();
        std::fs::remove_dir_all(&old).unwrap();
        assert_eq!(one_in(&all, Program::Draw, &root), Status::Moved);
        for p in Program::MAIN {
            set_one_in(&all, p, &root, false).unwrap();
        }
        assert_eq!((names(&all[0].dir).len(), names(&all[1].dir).len()), (0, 0));
    }

    #[test]
    fn any_application() {
        let base = testdir("verknuepfung_beliebig");
        let (dir, app) = (base.join("Start"), base.join("Größe"));
        std::fs::create_dir_all(&app).unwrap();
        let e = |dir: &Path| Entry::new("Firefox", dir.join("Firefox Portable.exe"), dir, "x.y".into());
        std::fs::write(&e(&app).exe, "x").unwrap();
        e(&app).set(&dir, true).unwrap();
        assert_eq!((names(&dir), e(&app).status(&dir)), (vec!["Firefox (Portaject).lnk".into()], Status::On));
        // Eine andere Kopie lässt sie in Ruhe
        assert_eq!(e(&base.join("zweite")).status(&dir), Status::Off);
        e(&base.join("zweite")).set(&dir, false).unwrap();
        assert_eq!(names(&dir).len(), 1);
        let moved = base.join("woanders");
        std::fs::rename(&app, &moved).unwrap();
        assert_eq!(e(&moved).status(&dir), Status::Moved);
        // Nachziehen lässt stehen, was der Benutzer daran geändert hat
        let file = e(&app).file(&dir);
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.cast::<IPersistFile>().unwrap().Load(&HSTRING::from(file.as_os_str()), STGM_READWRITE).unwrap();
            link.SetArguments(&HSTRING::from("-P arbeit")).unwrap();
            link.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(file.as_os_str()), true).unwrap();
        }
        for id in ["x.y", "x.z"] {
            Entry { app_id: Some(id.into()), ..e(&moved) }.set(&dir, true).unwrap();
            let f = read(&file).unwrap();
            assert_eq!((f.exe, f.args.as_str(), f.app_id.as_str()), (e(&moved).exe, "-P arbeit", id));
        }
        e(&moved).set(&dir, false).unwrap();
        assert_eq!(names(&dir).len(), 0);
        // Reste eines Browsers erkennt man an Ziel und Kennung
        std::fs::write(dir.join("fremd.lnk"), "x").unwrap();
        for id in ["AB12", "z"] {
            write_link(&dir.join(format!("{id}.lnk")), &Entry { app_id: Some(id.into()), ..e(&moved) }, false).unwrap();
        }
        remove_strays_in(&dir, |f| f.exe == e(&moved).exe && f.args.is_empty() && f.app_id == "AB12");
        assert_eq!(names(&dir), ["fremd.lnk", "z.lnk"]);
    }

    #[test]
    fn kennung_steht_in_der_verknuepfung() {
        let base = testdir("verknuepfung_kennung");
        let root = root(&base, "x");
        let file = base.join("w.lnk");
        write_link(&file, &Entry::of(Program::Writer, &root), false).unwrap();
        let bytes: Vec<u16> = std::fs::read(&file).unwrap().windows(2).map(|w| u16::from_le_bytes([w[0], w[1]])).collect();
        let id: Vec<u16> = "TheDocumentFoundation.LibreOffice.Writer".encode_utf16().collect();
        assert!(bytes.iter().step_by(1).enumerate().any(|(i, _)| id.iter().enumerate().all(|(k, c)| bytes.get(i + 2 * k) == Some(c))));
    }
}
