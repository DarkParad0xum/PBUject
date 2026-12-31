//! Packt das LibreOffice-MSI selbst aus, ohne Installation und ohne Adminrechte: die Tabellen liest `msi.dll`, das
//! Cabinet `cabinet.dll`. So kommen nur die gewünschten Dateien auf die Platte.

use crate::download::Progress;
use crate::error::{PortableError, Result};
use frameject::i18n::tf;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::{c_void, CStr};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use windows_sys::Win32::Storage::Cabinets::*;
use windows_sys::Win32::System::ApplicationInstallationAndServicing::*;

/// Eine Datei des Pakets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Name im Cabinet
    pub key: String,
    /// Ziel unter dem Programmordner, mit `/`
    pub path: String,
    pub size: u64,
}

/// Ein Handle von `msi.dll`, das beim Verlassen geschlossen wird.
struct Handle(u32);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: Handle stammt von msi.dll und wird genau einmal geschlossen.
        unsafe { MsiCloseHandle(self.0) };
    }
}

fn damaged(what: &str) -> PortableError {
    PortableError(tf("Das LibreOffice-Paket lässt sich nicht lesen:\n{}", "The LibreOffice package cannot be read:\n{}", &[what]))
}

fn check(code: u32) -> Result<()> {
    if code == 0 { Ok(()) } else { Err(damaged(&io::Error::from_raw_os_error(code as i32).to_string())) }
}

/// Spalten als Text, ein Eintrag je Zeile.
fn query(db: &Handle, sql: &str, columns: u32) -> Result<Vec<Vec<String>>> {
    let view = open_view(db, sql)?;
    let mut out = Vec::new();
    while let Some(row) = fetch(&view)? {
        out.push((1..=columns).map(|i| field(&row, i)).collect::<Result<_>>()?);
    }
    Ok(out)
}

fn open_view(db: &Handle, sql: &str) -> Result<Handle> {
    let mut view = 0;
    // SAFETY: gültiges Handle, der Text endet mit null.
    check(unsafe { MsiDatabaseOpenViewW(db.0, crate::sys::wide(sql).as_ptr(), &mut view) })?;
    let view = Handle(view);
    // SAFETY: gültiges Handle, 0 heißt ohne Parameter.
    check(unsafe { MsiViewExecute(view.0, 0) })?;
    Ok(view)
}

fn fetch(view: &Handle) -> Result<Option<Handle>> {
    const NO_MORE_ITEMS: u32 = 259;
    let mut row = 0;
    // SAFETY: gültiges Handle und Ausgabezeiger.
    match unsafe { MsiViewFetch(view.0, &mut row) } {
        NO_MORE_ITEMS => Ok(None),
        code => check(code).map(|()| Some(Handle(row))),
    }
}

fn field(row: &Handle, i: u32) -> Result<String> {
    const MORE_DATA: u32 = 234;
    let mut buf = vec![0u16; 512];
    loop {
        let mut len = buf.len() as u32;
        // SAFETY: `len` ist die Länge des Puffers samt Platz für die Null.
        match unsafe { MsiRecordGetStringW(row.0, i, buf.as_mut_ptr(), &mut len) } {
            MORE_DATA => buf.resize(len as usize + 1, 0),
            code => return check(code).map(|()| String::from_utf16_lossy(&buf[..len as usize])),
        }
    }
}

/// `kurz|lang`, davor bei Ordnern noch `Ziel:Quelle`.
fn long_name(name: &str) -> &str {
    let name = name.rsplit(':').next().unwrap_or(name);
    name.rsplit('|').next().unwrap_or(name)
}

/// Pfad eines Ordners aus der Tabelle `Directory`. Die Wurzel hat keine Eltern und zählt nicht mit.
fn join_dir(dirs: &HashMap<String, (String, String)>, id: &str) -> Option<String> {
    let (mut parts, mut id) = (Vec::new(), id);
    for _ in 0..64 {
        let (parent, name) = dirs.get(id)?;
        if parent.is_empty() || parent == id {
            parts.reverse();
            return Some(parts.join("/"));
        }
        let name = long_name(name);
        if name != "." {
            parts.push(name);
        }
        id = parent;
    }
    None
}

/// Bleibt der Pfad sicher unter dem Zielordner?
fn safe(path: &str) -> bool {
    !path.contains([':', '\\']) && path.split('/').all(|p| !p.is_empty() && p != "." && p != "..")
}

/// Die Laufzeit in `System64` liegt für x64 und ARM64 am selben Ziel. Alles andere bleibt, auch wenn es nach ARM klingt.
fn one_per_target(all: Vec<Entry>) -> Vec<Entry> {
    let x64: HashSet<String> = all.iter().filter(|e| e.key.contains("_amd64")).map(|e| e.path.to_lowercase()).collect();
    let mut seen = HashSet::new();
    all.into_iter().filter(|e| (e.key.contains("_amd64") || !x64.contains(&e.path.to_lowercase())) && seen.insert(e.path.to_lowercase())).collect()
}

/// Ein geöffnetes Paket. Handles von `msi.dll` gehören zu dem Faden, der sie geöffnet hat.
pub struct Package {
    db: Handle,
    entries: Vec<Entry>,
    empty_dirs: Vec<String>,
    cabinets: Vec<String>,
}

impl Package {
    pub fn open(msi: &Path) -> Result<Package> {
        let mut db = 0;
        let path = crate::sys::wide(&msi.to_string_lossy());
        // SAFETY: Pfad endet mit null, der zweite Zeiger ist MSIDBOPEN_READONLY.
        check(unsafe { MsiOpenDatabaseW(path.as_ptr(), std::ptr::null(), &mut db) })?;
        let db = Handle(db);
        let two = |mut r: Vec<String>| (std::mem::take(&mut r[0]), std::mem::take(&mut r[1]));
        let dirs: HashMap<_, _> = query(&db, "SELECT `Directory`,`Directory_Parent`,`DefaultDir` FROM `Directory`", 3)?.into_iter().map(|mut r| (r.remove(0), two(r))).collect();
        let components: HashMap<_, _> = query(&db, "SELECT `Component`,`Directory_` FROM `Component`", 2)?.into_iter().map(two).collect();
        let mut paths: HashMap<&str, String> = HashMap::new();
        for (id, _) in dirs.iter() {
            paths.insert(id, join_dir(&dirs, id).ok_or_else(|| damaged(id))?);
        }
        let mut entries = Vec::new();
        for r in query(&db, "SELECT `File`,`Component_`,`FileName`,`FileSize` FROM `File`", 4)? {
            let dir = components.get(&r[1]).and_then(|d| paths.get(d.as_str())).ok_or_else(|| damaged(&r[0]))?;
            let name = long_name(&r[2]);
            let path = if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") };
            if !safe(&path) {
                return Err(damaged(&path));
            }
            entries.push(Entry { key: r[0].clone(), path, size: r[3].parse().map_err(|_| damaged(&r[0]))? });
        }
        let mut empty_dirs: Vec<String> = query(&db, "SELECT `Directory_` FROM `CreateFolder`", 1)?.iter().filter_map(|r| paths.get(r[0].as_str()).cloned()).filter(|p| safe(p)).collect();
        empty_dirs.sort();
        empty_dirs.dedup();
        // Eingebettete Cabinets beginnen mit '#', lose Dateien neben dem MSI gibt es bei LibreOffice nicht
        let cabinets = query(&db, "SELECT `Cabinet` FROM `Media`", 1)?.into_iter().filter(|r| !r[0].is_empty()).map(|r| r[0].strip_prefix('#').map(String::from).ok_or_else(|| damaged(&r[0]))).collect::<Result<_>>()?;
        Ok(Package { db, entries: one_per_target(entries), empty_dirs, cabinets })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Ordner, die LibreOffice auch leer erwartet.
    pub fn empty_dirs(&self) -> &[String] {
        &self.empty_dirs
    }

    /// Schreibt alle Dateien und leeren Ordner, die `keep` behalten will, nach `dest`. Ordner enden dabei auf `/`. Der Ordner muss leer sein oder fehlen.
    pub fn unpack(&self, dest: &Path, keep: &dyn Fn(&str) -> bool, on_progress: Progress) -> Result<()> {
        let wanted: Vec<&Entry> = self.entries.iter().filter(|e| keep(&e.path)).collect();
        let mut dirs: HashSet<PathBuf> = self.empty_dirs.iter().filter(|d| keep(&format!("{d}/"))).map(|d| dest.join(d)).collect();
        dirs.extend(wanted.iter().filter_map(|e| Some(dest.join(&e.path).parent()?.to_path_buf())));
        for d in &dirs {
            std::fs::create_dir_all(d)?;
        }
        let mut job = Job { open: HashMap::new(), total: wanted.iter().map(|e| e.size).sum(), done: 0, on_progress };
        for e in wanted {
            job.open.insert(e.key.to_lowercase(), (dest.join(&e.path), e.size));
        }
        for name in &self.cabinets {
            let cab = dest.join("liboject.cab");
            let result = self.copy_stream(name, &cab).and_then(|()| expand(&cab, &mut job));
            let _ = std::fs::remove_file(&cab);
            result?;
        }
        match job.open.values().next() {
            Some((path, _)) => Err(damaged(&tf("{} fehlt im Paket", "{} is missing in the package", &[&path.display().to_string()]))),
            None => Ok(()),
        }
    }

    fn copy_stream(&self, name: &str, to: &Path) -> Result<()> {
        let view = open_view(&self.db, &format!("SELECT `Data` FROM `_Streams` WHERE `Name`='{}'", name.replace('\'', "")))?;
        let row = fetch(&view)?.ok_or_else(|| damaged(name))?;
        let mut out = File::create(to)?;
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let mut n = buf.len() as u32;
            // SAFETY: `n` ist die Länge des Puffers.
            check(unsafe { MsiRecordReadStream(row.0, 1, buf.as_mut_ptr().cast(), &mut n) })?;
            if n == 0 {
                return Ok(out.flush()?);
            }
            out.write_all(&buf[..n as usize])?;
        }
    }
}

// -- Cabinet

struct Job<'a> {
    /// Name im Cabinet, klein geschrieben, zu Ziel und Größe. Was geschrieben ist, fällt heraus.
    open: HashMap<String, (PathBuf, u64)>,
    total: u64,
    done: u64,
    on_progress: Progress<'a>,
}

thread_local! {
    /// Das Cabinet. FDI reicht nur kurze Pfade in der alten Zeichentabelle durch, deshalb steht der echte hier.
    static CAB: RefCell<PathBuf> = const { RefCell::new(PathBuf::new()) };
    /// Der eigentliche Grund, FDI selbst meldet nur "Abbruch"
    static CAUSE: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn note<T>(result: io::Result<T>, path: Option<&Path>) -> Option<T> {
    result.map_err(|e| CAUSE.with(|c| *c.borrow_mut() = Some(path.map_or_else(|| e.to_string(), |p| format!("{}\n{e}", p.display()))))).ok()
}

fn handle(file: Option<File>) -> isize {
    file.map_or(-1, |f| Box::into_raw(Box::new(f)) as isize)
}

const HEAD: usize = 16;

unsafe extern "system" fn alloc(n: u32) -> *mut c_void {
    let size = n as usize + HEAD;
    let Ok(layout) = std::alloc::Layout::from_size_align(size, HEAD) else { return std::ptr::null_mut() };
    let p = std::alloc::alloc(layout);
    if p.is_null() {
        return p.cast();
    }
    p.cast::<usize>().write(size);
    p.add(HEAD).cast()
}

unsafe extern "system" fn free(p: *const c_void) {
    if !p.is_null() {
        let p = p.cast::<u8>().cast_mut().sub(HEAD);
        std::alloc::dealloc(p, std::alloc::Layout::from_size_align_unchecked(p.cast::<usize>().read(), HEAD));
    }
}

unsafe extern "system" fn open(_: windows_sys::core::PCSTR, _: i32, _: i32) -> isize {
    let path = CAB.with(|c| c.borrow().clone());
    handle(note(File::open(&path), Some(&path)))
}

unsafe extern "system" fn read(h: isize, p: *mut c_void, n: u32) -> u32 {
    note((*(h as *mut File)).read(std::slice::from_raw_parts_mut(p.cast(), n as usize)), None).map_or(u32::MAX, |n| n as u32)
}

unsafe extern "system" fn write(h: isize, p: *const c_void, n: u32) -> u32 {
    note((*(h as *mut File)).write_all(std::slice::from_raw_parts(p.cast(), n as usize)), None).map_or(u32::MAX, |()| n)
}

unsafe extern "system" fn close(h: isize) -> i32 {
    drop(Box::from_raw(h as *mut File));
    0
}

unsafe extern "system" fn seek(h: isize, by: i32, from: i32) -> i32 {
    let to = match from {
        0 => SeekFrom::Start(by as u32 as u64),
        1 => SeekFrom::Current(by as i64),
        _ => SeekFrom::End(by as i64),
    };
    note((*(h as *mut File)).seek(to), None).map_or(-1, |p| p as i32)
}

#[allow(non_upper_case_globals)]
unsafe extern "system" fn notify(kind: FDINOTIFICATIONTYPE, info: *mut FDINOTIFICATION) -> isize {
    let info = &*info;
    let job = &mut *info.pv.cast::<Job>();
    match kind {
        // 0 überspringt die Datei
        fdintCOPY_FILE => {
            let name = CStr::from_ptr(info.psz1.cast()).to_string_lossy().to_lowercase();
            let Some((path, size)) = job.open.remove(&name) else { return 0 };
            job.done += size;
            (job.on_progress)(job.done, job.total);
            handle(note(File::create(&path), Some(&path)))
        }
        fdintCLOSE_FILE_INFO => {
            close(info.hf);
            1
        }
        fdintNEXT_CABINET => -1,
        _ => 0,
    }
}

fn expand(cab: &Path, job: &mut Job) -> Result<()> {
    CAB.with(|c| *c.borrow_mut() = cab.to_path_buf());
    CAUSE.with(|c| *c.borrow_mut() = None);
    // SAFETY: reine C-Struktur, Nullen sind ein gültiger Anfang.
    let mut error: ERF = unsafe { std::mem::zeroed() };
    // SAFETY: die Rückrufe halten sich an die Verträge von FDI, `error` lebt bis nach FDIDestroy.
    let fdi = unsafe { FDICreate(Some(alloc), Some(free), Some(open), Some(read), Some(write), Some(close), Some(seek), cpuUNKNOWN, &mut error) };
    if fdi.is_null() {
        return Err(damaged("cabinet.dll"));
    }
    // SAFETY: Texte enden mit null, `job` lebt über den Aufruf hinaus und wird nur in `notify` benutzt.
    let ok = unsafe {
        let ok = FDICopy(fdi, c"x.cab".as_ptr().cast(), c"".as_ptr().cast(), 0, Some(notify), None, (job as *mut Job).cast());
        FDIDestroy(fdi);
        ok
    };
    if ok != 0 {
        return Ok(());
    }
    Err(match CAUSE.with(|c| c.borrow_mut().take()) {
        Some(cause) => PortableError(tf("LibreOffice lässt sich nicht auspacken:\n{}", "LibreOffice cannot be unpacked:\n{}", &[&cause])),
        None => damaged(&tf("Das Cabinet ist beschädigt (Fehler {})", "The cabinet is damaged (error {})", &[&error.erfOper.to_string()])),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn langer_name_und_ziel() {
        assert_eq!([long_name("LC_ME~83|LC_MESSAGES"), long_name("a:b|c"), long_name("x.dll"), long_name(".")], ["LC_MESSAGES", "c", "x.dll", "."]);
    }

    #[test]
    fn ordner_ueber_die_eltern() {
        let row = |a: &str, b: &str, c: &str| (a.to_string(), (b.to_string(), c.to_string()));
        let dirs = HashMap::from([row("TARGETDIR", "", "SourceDir"), row("PF", "TARGETDIR", "."), row("I", "PF", "."), row("P", "I", "PROG~1|program"), row("R", "P", "resource"), row("X", "Y", "x"), row("Y", "X", "y")]);
        assert_eq!(join_dir(&dirs, "R").as_deref(), Some("program/resource"));
        assert_eq!(join_dir(&dirs, "I").as_deref(), Some(""));
        assert_eq!((join_dir(&dirs, "fehlt"), join_dir(&dirs, "X")), (None, None), "Unbekanntes und Kreise");
    }

    #[test]
    fn gefaehrliche_pfade_fallen_auf() {
        for p in ["../x", "a/../../x", "C:/x", "/x", "a/b:c", "a//b", "", "a\\..\\b", "a/."] {
            assert!(!safe(p), "{p}");
        }
        assert!(safe("program/soffice.bin") && safe("share/uno_packages/cache"));
    }

    #[test]
    fn doppeltes_ziel_nimmt_x64() {
        let e = |k: &str, p: &str| Entry { key: k.into(), path: p.into(), size: 1 };
        let all = one_per_target(vec![e("v.dll_arm64.X", "System64/v.dll"), e("cli_arm64.exe", "program/cli-arm64.exe"), e("v.dll_amd64.X", "System64/V.dll")]);
        assert_eq!(all.iter().map(|e| e.key.as_str()).collect::<Vec<_>>(), ["cli_arm64.exe", "v.dll_amd64.X"]);
    }

    #[test]
    fn keine_msi() {
        let dir = crate::testutil::testdir("paket_kaputt");
        std::fs::write(dir.join("x.msi"), b"<html>Wartung</html>").unwrap();
        assert!(Package::open(&dir.join("x.msi")).is_err());
        assert!(Package::open(&dir.join("fehlt.msi")).is_err());
    }
}
