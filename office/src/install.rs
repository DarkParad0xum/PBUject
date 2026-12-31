//! Installieren und Aktualisieren: alles entsteht fertig und geprüft in `.liboject.tmp`, erst dann wechselt der Ordner `App`.

use crate::config::{write_installed, Installed, Wish};
use crate::defaults::{arrange, write_defaults};
use crate::download::{download, Progress, RemoteFile};
use crate::error::{PortableError, Result};
use crate::package::Package;
use crate::{help, packages};
use crate::source::{help_pack, Release};
use crate::sys::wide;
use crate::version::{compare_versions, Verdict};
use frameject::i18n::{t, tf};
use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::sync::Mutex;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SHARING_VIOLATION};
use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, FILE_FLAG_DELETE_ON_CLOSE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

/// Eigene Namen: neben der exe kann schon anderes liegen. Sie stammen von Liboject und bleiben, damit sich beide nicht in die Quere kommen.
pub(crate) const TEMP: &str = ".liboject.tmp";
const BACKUP: &str = ".liboject.alt";
const LOCK: &str = ".liboject.lock";
/// Für Verwaltungsdaten des Dateisystems und das Wegwerf-Profil
const RESERVE: u64 = 300_000_000;
/// Ein Virenscanner kann den ersten Start sehr lange aufhalten
const TEST_LIMIT: Duration = Duration::from_secs(240);

/// Umgebungsvariablen, die auf ein anderes LibreOffice zeigen können. Damit liefe das falsche.
pub const INHERITED: [&str; 3] = ["URE_BOOTSTRAP", "UNO_PATH", "BRAND_BASE_DIR"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Checking,
    Downloading(u64, u64),
    /// Das kleine Paket mit der Hilfe
    Help(u64, u64),
    Unpacking(u64, u64),
    Arranging,
    Testing,
    Swapping,
}

impl Step {
    pub fn text(self) -> &'static str {
        match self {
            Step::Checking => t("Ordner wird geprüft ...", "Checking the folder ..."),
            Step::Downloading(..) => t("LibreOffice wird geladen ...", "Downloading LibreOffice ..."),
            Step::Help(..) => t("Die Offline-Hilfe wird geladen ...", "Downloading the offline help ..."),
            Step::Unpacking(..) => t("LibreOffice wird ausgepackt ...", "Unpacking LibreOffice ..."),
            Step::Arranging => t("LibreOffice wird eingerichtet ...", "Setting up LibreOffice ..."),
            Step::Testing => t("Probestart, das dauert beim ersten Mal etwas ...", "Test start, this takes a moment the first time ..."),
            Step::Swapping => t("Die neue Fassung wird eingesetzt ...", "Putting the new version in place ..."),
        }
    }

    /// Fertig und gesamt, wo es etwas zu zählen gibt.
    pub fn amount(self) -> Option<(u64, u64)> {
        match self {
            Step::Downloading(a, b) | Step::Help(a, b) | Step::Unpacking(a, b) if b > 0 => Some((a, b)),
            _ => None,
        }
    }
}

pub fn app_dir(root: &Path) -> PathBuf {
    root.join("App")
}

fn backup_dir(root: &Path) -> PathBuf {
    root.join(BACKUP)
}

pub(crate) fn fs_err(e: std::io::Error) -> PortableError {
    PortableError(tf("Dateizugriff fehlgeschlagen:\n{}", "File access failed:\n{}", &[&e.to_string()]))
}

fn sharing_violation(e: &std::io::Error) -> bool {
    e.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32)
}

/// Windows sperrt die Programmdatei eines laufenden Prozesses gegen Schreiben. Das trifft nur dieses LibreOffice, ein
/// daneben installiertes stört nicht.
pub fn in_use(root: &Path) -> bool {
    let bin = app_dir(root).join("program").join("soffice.bin");
    fs::OpenOptions::new().write(true).open(bin).is_err_and(|e| sharing_violation(&e))
}

/// Ein anderes Fenster war schneller.
pub(crate) fn changed() -> PortableError {
    PortableError(t("Der Stand hat sich inzwischen geändert, es wurde nichts eingerichtet. Bitte ansehen und noch einmal versuchen.", "The status has changed in the meantime, nothing was set up. Please check and try again.").into())
}

fn still_open() -> PortableError {
    PortableError(t("LibreOffice ist noch geöffnet.\n\nBitte alle Fenster davon schließen und noch einmal versuchen.", "LibreOffice is still open.\n\nPlease close all its windows and try again.").into())
}

/// `App` ist etwas Fremdes: weder LibreOffice noch ein leerer Ordner. Ein Austausch würde es löschen.
fn foreign(root: &Path) -> bool {
    let app = app_dir(root);
    let ours = app.join("program").join("soffice.bin").is_file() || app.join(crate::config::STATE).is_file();
    !ours && fs::read_dir(&app).map_or(app.exists(), |mut all| all.next().is_some())
}

// -- Sperre und Aufräumen

/// Das Aufräumen beim Start hält die Sperre selbst. Wer in diesem Programm danach kommt, wartet kurz.
static CLEANING: Mutex<()> = Mutex::new(());

/// Richtet gerade jemand ein? Die Sperrdatei verschwindet mit ihrem Besitzer.
pub fn locked(root: &Path) -> bool {
    root.join(LOCK).exists()
}

/// Sperrt den Ordner, bis das Ergebnis verfällt. Windows entfernt die Datei dann, auch nach einem Absturz.
pub(crate) fn lock(root: &Path) -> Result<fs::File> {
    drop(CLEANING.lock());
    lock_now(root)
}

fn lock_now(root: &Path) -> Result<fs::File> {
    let file = fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).custom_flags(FILE_FLAG_DELETE_ON_CLOSE).open(root.join(LOCK));
    file.map_err(|e| {
        if sharing_violation(&e) {
            return PortableError(t("LibreOffice wird gerade in einem anderen Fenster eingerichtet.", "LibreOffice is being set up in another window.").into());
        }
        PortableError(tf("In den Ordner lässt sich nicht schreiben:\n{}\n\n{}", "The folder cannot be written to:\n{}\n\n{}", &[&root.display().to_string(), &e.to_string()]))
    })
}

/// Ein Abbruch mitten im Austausch hinterlässt `.liboject.alt` ohne `App`. Dann kommt die alte Installation zurück.
pub fn restore(root: &Path) -> bool {
    !app_dir(root).exists() && backup_dir(root).is_dir() && lock(root).is_ok_and(|_held| restore_locked(root))
}

fn restore_locked(root: &Path) -> bool {
    !app_dir(root).exists() && fs::rename(backup_dir(root), app_dir(root)).is_ok()
}

/// Räumt weg, was eine abgebrochene Installation liegen ließ. Kann dauern, der alte Stand ist bis zu 1,6 GB groß.
pub fn clean(root: &Path) {
    if !root.join(TEMP).exists() && !backup_dir(root).exists() {
        return;
    }
    let _cleaning = CLEANING.lock();
    if let Ok(_held) = lock_now(root) {
        let _ = fs::remove_dir_all(root.join(TEMP));
        if app_dir(root).exists() {
            let _ = fs::remove_dir_all(backup_dir(root));
        }
    }
}

// -- Vorher prüfen

fn free_space(dir: &Path) -> Option<u64> {
    let mut free = 0u64;
    let path = wide(&dir.to_string_lossy());
    // SAFETY: Pfad endet mit null, die nicht gewünschten Ausgaben sind null.
    let ok = unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(free)
}

pub(crate) fn enough_space(root: &Path, need: u64) -> Result<()> {
    match free_space(root) {
        Some(free) if free < need => {
            let gb = |n: u64| format!("{:.1} GB", n as f64 / 1e9);
            Err(PortableError(tf("Auf dem Laufwerk ist zu wenig Platz.\n\nGebraucht werden {}, frei sind {}.", "There is not enough space on the drive.\n\n{} are needed, {} are free.", &[&gb(need), &gb(free)])))
        }
        _ => Ok(()),
    }
}

pub fn is_step_back(installed: &str, offered: &str) -> bool {
    compare_versions(installed, offered) == Verdict::Newer
}

// -- Probestart

/// `file:///D:/Gr%C3%B6%C3%9Fe`, wie LibreOffice Pfade in `-env:` erwartet.
fn file_url(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from(if path.starts_with("//") { "file:" } else { "file:///" });
    for b in path.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out += &format!("%{b:02X}"),
        }
    }
    out
}

/// Startet einen Prozess und wartet höchstens `limit`. Danach endet er samt allem, was er selbst gestartet hat.
fn run_limited(cmd: &mut Command, limit: Duration) -> std::io::Result<bool> {
    struct Job(windows_sys::Win32::Foundation::HANDLE);
    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: eigenes Handle, das Schließen beendet die Prozesse darin.
            unsafe { CloseHandle(self.0) };
        }
    }
    // SAFETY: ohne Namen und mit Vorgaben, die Struktur darf aus Nullen bestehen.
    let job = unsafe {
        let job = Job(CreateJobObjectW(std::ptr::null(), std::ptr::null()));
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, (&raw const limits).cast(), std::mem::size_of_val(&limits) as u32);
        job
    };
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW).spawn()?;
    // SAFETY: beide Handles sind gültig.
    unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) };
    let start = Instant::now();
    while start.elapsed() < limit {
        if child.try_wait()?.is_some() {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    child.kill()?;
    child.wait()?;
    Ok(false)
}

/// Startet das neue LibreOffice einmal unsichtbar mit Wegwerf-Profil und lässt es eine Datei umwandeln.
fn self_test_within(app: &Path, work: &Path, limit: Duration) -> Result<()> {
    let fail = |why: String| PortableError(tf("Das neu eingerichtete LibreOffice startet nicht. Die bisherige Installation bleibt unverändert.\n\n{}", "The newly set up LibreOffice does not start. The previous installation remains unchanged.\n\n{}", &[&why]));
    fs::create_dir_all(work).map_err(fs_err)?;
    let (text, result) = (work.join("probe.txt"), work.join("probe.odt"));
    fs::write(&text, "Portaject").map_err(fs_err)?;
    let mut cmd = Command::new(app.join("program").join("soffice.exe"));
    cmd.args(["--headless", "--norestore", "--nologo"]).arg(format!("-env:UserInstallation={}", file_url(&work.join("profil")))).args(["--convert-to", "odt", "--outdir"]).arg(work).arg(&text);
    for name in INHERITED {
        cmd.env_remove(name);
    }
    match run_limited(&mut cmd, limit) {
        Err(e) => Err(fail(e.to_string())),
        Ok(false) => Err(fail(tf("Nach {} Sekunden kam keine Antwort.", "There was no response after {} seconds.", &[&limit.as_secs().to_string()]))),
        Ok(true) if fs::metadata(&result).is_ok_and(|m| m.len() > 0) => Ok(()),
        Ok(true) => Err(fail(t("Die Probedatei wurde nicht umgewandelt.", "The test file was not converted.").into())),
    }
}

pub fn self_test(app: &Path, work: &Path) -> Result<()> {
    self_test_within(app, work, TEST_LIMIT)
}

// -- Austausch

/// So lange hält ein Virenscanner eine frische Datei fest
const PATIENCE: Duration = if cfg!(test) { Duration::from_millis(500) } else { Duration::from_secs(15) };

/// Benennt einen Ordner um. Solange darin noch eine Datei offen ist, verweigert Windows das.
fn rename_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    const ACCESS_DENIED: i32 = 5;
    let start = Instant::now();
    loop {
        match fs::rename(from, to) {
            Err(e) if (sharing_violation(&e) || e.raw_os_error() == Some(ACCESS_DENIED)) && start.elapsed() < PATIENCE => std::thread::sleep(Duration::from_millis(100)),
            result => return result,
        }
    }
}

/// `App` wird `.liboject.alt`, `new` wird `App`. Scheitert der zweite Schritt, geht der erste zurück.
fn swap(root: &Path, new: &Path) -> Result<()> {
    let (app, backup) = (app_dir(root), backup_dir(root));
    let had_old = app.exists();
    if had_old {
        fs::remove_dir_all(&backup).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }).map_err(fs_err)?;
        rename_dir(&app, &backup).map_err(fs_err)?;
    }
    if let Err(e) = rename_dir(new, &app) {
        if had_old {
            let _ = rename_dir(&backup, &app);
        }
        return Err(fs_err(e));
    }
    // Bleibt etwas liegen, räumt `clean` es beim nächsten Start weg
    let _ = fs::remove_dir_all(&backup);
    Ok(())
}

pub(crate) fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &target)?;
        } else {
            fs::copy(e.path(), &target)?;
        }
    }
    Ok(())
}

/// Ein älteres LibreOffice liest das neuere Profil womöglich nicht ganz, deshalb bleibt eine Kopie unter der alten Version.
fn keep_profile(root: &Path, version: &str) -> Result<()> {
    let profile = root.join("Profile");
    if !profile.is_dir() {
        return Ok(());
    }
    let name = |n: u32| root.join(if n == 1 { format!("Profile {version}") } else { format!("Profile {version} ({n})") });
    let copy = (1..).map(name).find(|p| !p.exists()).unwrap_or_else(|| name(1));
    copy_dir(&profile, &copy).map_err(|e| {
        let _ = fs::remove_dir_all(&copy);
        fs_err(e)
    })
}

/// Was nach draußen geht, in den Tests durch Attrappen ersetzt.
pub(crate) struct Tools<'a> {
    pub download: &'a dyn Fn(&RemoteFile, &Path, Progress) -> Result<()>,
    pub unpack: &'a dyn Fn(&Path, &Path, &dyn Fn(&str) -> bool, Progress) -> Result<()>,
    pub self_test: &'a dyn Fn(&Path, &Path) -> Result<()>,
    pub help_pack: &'a dyn Fn(&Release, &str) -> Result<RemoteFile>,
}

pub(crate) const REAL: Tools = Tools { download: &|file, dest, p| download(file, dest, p), unpack: &|msi, dest, keep, p| Package::open(msi)?.unpack(dest, keep, p), self_test: &self_test, help_pack: &help_pack };

/// Lädt `release` und richtet es nach `wish` ein. `windows` ist die Sprache von Windows. Schlägt etwas fehl, bleibt die
/// vorhandene Installation, wie sie war.
pub fn install(root: &Path, release: &Release, wish: &Wish, windows: &str, on_step: &mut dyn FnMut(Step)) -> Result<()> {
    install_with(root, release, wish, windows, on_step, &REAL)
}

fn install_with(root: &Path, release: &Release, wish: &Wish, windows: &str, on_step: &mut dyn FnMut(Step), tools: &Tools) -> Result<()> {
    on_step(Step::Checking);
    if in_use(root) {
        return Err(still_open());
    }
    if foreign(root) {
        let app = app_dir(root).display().to_string();
        return Err(PortableError(tf(
            "In diesem Ordner liegt schon etwas anderes als LibreOffice:\n{}\n\nBeim Einrichten ginge es verloren. Bitte erst woanders hinlegen.",
            "This folder already contains something other than LibreOffice:\n{}\n\nSetting up would delete it. Please move it elsewhere first.",
            &[&app],
        )));
    }
    fs::create_dir_all(root).map_err(fs_err)?;
    let _held = lock(root)?;
    restore_locked(root);
    let temp = root.join(TEMP);
    let _ = fs::remove_dir_all(&temp);
    let result = install_locked(root, &temp, release, wish, windows, on_step, tools);
    let _ = fs::remove_dir_all(&temp);
    result
}

fn install_locked(root: &Path, temp: &Path, release: &Release, wish: &Wish, windows: &str, on_step: &mut dyn FnMut(Step), tools: &Tools) -> Result<()> {
    let language = wish.target_language(windows);
    // Vor dem großen Download fragen, ob es die Hilfe überhaupt gibt
    let help = wish.help_language(windows);
    let help_file = help.as_ref().map(|l| (tools.help_pack)(release, l)).transpose()?;
    // Paket, das Cabinet daraus und das Ausgepackte liegen kurz nebeneinander
    let copies = if packages::kept(root, &release.file) { 1 } else { 2 };
    enough_space(root, release.file.size * copies + wish.dropped.estimate(&language) + RESERVE)?;
    fs::create_dir_all(temp).map_err(fs_err)?;
    let app = temp.join("App");
    let msi = packages::fetch(root, &release.file, temp, wish.keep_package, tools.download, &mut |a, b| on_step(Step::Downloading(a, b)))?;
    (tools.unpack)(&msi, &app, &|f| wish.keeps(f, &language), &mut |a, b| on_step(Step::Unpacking(a, b)))?;
    if msi.starts_with(temp) {
        let _ = fs::remove_file(&msi);
    }
    if let Some(file) = &help_file {
        let pack = packages::fetch(root, file, temp, wish.keep_package, tools.download, &mut |a, b| on_step(Step::Help(a, b)))?;
        help::place(&pack, &app, temp, tools, &mut |_, _| {})?;
    }
    on_step(Step::Arranging);
    arrange(&app, &wish.defaults, wish.language.as_deref())?;
    write_installed(&app, &Installed { version: release.version.clone(), dropped: wish.dropped.clone(), language, help })?;
    on_step(Step::Testing);
    (tools.self_test)(&app, &temp.join("probe"))?;
    on_step(Step::Swapping);
    if in_use(root) {
        return Err(still_open());
    }
    if let Some(old) = crate::config::installed(&app_dir(root)).filter(|i| is_step_back(&i.version, &release.version)) {
        keep_profile(root, &old.version)?;
    }
    swap(root, &app)?;
    // Erst jetzt weicht das Paket der alten Version
    let keep: Vec<&RemoteFile> = std::iter::once(&release.file).chain(&help_file).filter(|_| wish.keep_package).collect();
    packages::tidy(root, &keep);
    Ok(())
}

/// Ändert nur Sprache und Voreinstellungen, die Dateien passen schon. Startet LibreOffice damit nicht, gelten die alten.
pub fn change_defaults(root: &Path, wish: &Wish) -> Result<()> {
    change_defaults_with(root, wish, &self_test)
}

fn change_defaults_with(root: &Path, wish: &Wish, test: &dyn Fn(&Path, &Path) -> Result<()>) -> Result<()> {
    if in_use(root) {
        return Err(still_open());
    }
    let _held = lock(root)?;
    let (app, temp) = (app_dir(root), root.join(TEMP));
    let files = [app.join("program").join("soffice.ini"), app.join("share").join("registry").join("liboject.xcd")];
    let before = files.each_ref().map(|f| fs::read(f).ok());
    let result = write_defaults(&app, &wish.defaults, wish.language.as_deref()).and_then(|()| test(&app, &temp.join("probe")));
    if result.is_err() {
        for (file, old) in files.iter().zip(before) {
            let _ = match old {
                Some(text) => fs::write(file, text),
                None => fs::remove_file(file),
            };
        }
    }
    let _ = fs::remove_dir_all(&temp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::installed;
    use crate::parts::{Dropped, Preset};
    use crate::testutil::testdir;
    use std::cell::RefCell;

    fn put(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    /// Ordner mit installiertem LibreOffice `version`.
    fn root(name: &str, version: &str) -> PathBuf {
        let root = testdir(name).join("Liboject ä");
        put(&app_dir(&root).join("program/soffice.bin"), "alt");
        write_installed(&app_dir(&root), &Installed { version: version.into(), dropped: Dropped::default(), language: "de".into(), help: None }).unwrap();
        put(&root.join("Profile/user/registrymodifications.xcu"), "meins");
        root
    }

    fn release(version: &str) -> Release {
        Release { version: version.into(), preview: false, file: RemoteFile { url: String::new(), size: 1000, sha256: "x".into() } }
    }

    fn fake_unpack(dest: &Path) -> Result<()> {
        put(&dest.join("program/soffice.bin"), "neu");
        put(&dest.join("program/bootstrap.ini"), "[Bootstrap]\r\nUserInstallation=x\r\n");
        put(&dest.join("program/soffice.ini"), "[Bootstrap]\nLogo=1\n");
        fs::create_dir_all(dest.join("share/registry"))?;
        Ok(())
    }

    /// Läuft mit Attrappen, zurück kommen Ergebnis und Schritte.
    fn run(root: &Path, version: &str, test: &dyn Fn(&Path) -> Result<()>) -> (Result<()>, Vec<Step>) {
        let steps = RefCell::new(Vec::new());
        let tools = Tools {
            download: &|_, dest, progress| {
                progress(1000, 1000);
                Ok(fs::write(dest, "msi")?)
            },
            unpack: &|msi, dest, _, progress| {
                assert_eq!(read(msi), "msi");
                progress(5, 5);
                fake_unpack(dest)
            },
            self_test: &|app, _| test(app),
            help_pack: &|_, _| panic!("nicht gewünscht"),
        };
        let result = install_with(root, &release(version), &Wish::default(), "de", &mut |s| steps.borrow_mut().push(s), &tools);
        (result, steps.into_inner())
    }

    #[test]
    fn neu_und_aktualisieren() {
        let root = testdir("inst_neu").join("noch nicht da");
        let seen = |app: &Path| {
            // Beim Probestart ist alles schon eingerichtet
            assert!(read(&app.join("program/bootstrap.ini")).contains("$ORIGIN/../../Profile") && app.join("share/registry/liboject.xcd").is_file());
            Ok(())
        };
        let (r, steps) = run(&root, "26.8.3", &seen);
        r.unwrap();
        assert_eq!(steps, [Step::Checking, Step::Downloading(1000, 1000), Step::Unpacking(5, 5), Step::Arranging, Step::Testing, Step::Swapping]);
        assert_eq!(installed(&app_dir(&root)).unwrap().version, "26.8.3");
        put(&root.join("Profile/user/registrymodifications.xcu"), "meins");
        run(&root, "26.8.4", &seen).0.unwrap();
        assert_eq!(installed(&app_dir(&root)).unwrap().version, "26.8.4");
        assert_eq!(read(&root.join("Profile/user/registrymodifications.xcu")), "meins");
        let mut left: Vec<String> = fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into()).collect();
        left.sort();
        assert_eq!(left, ["App", "Profile"], "keine Reste und keine Profilkopie");
    }

    #[test]
    fn fremde_ordner_bleiben_unberuehrt() {
        // Nur die exe in einen Ordner kopiert, in dem schon anderes liegt
        let root = testdir("inst_fremd").join("Portable");
        for f in ["App/anderes.exe", ".tmp/entwurf.txt", "App.alt/wichtig.txt"] {
            put(&root.join(f), "fremd");
        }
        let all_there = || ["App/anderes.exe", ".tmp/entwurf.txt", "App.alt/wichtig.txt"].iter().all(|f| read(&root.join(f)) == "fremd");
        restore(&root);
        clean(&root);
        assert!(all_there());
        let (r, steps) = run(&root, "26.8.4", &|_| Ok(()));
        assert!(r.unwrap_err().0.contains("App"), "sagt, woran es liegt");
        assert_eq!(steps, [Step::Checking], "vor dem Download");
        assert!(all_there());
        // Ein leerer Ordner stört nicht
        fs::remove_dir_all(root.join("App")).unwrap();
        fs::create_dir(root.join("App")).unwrap();
        run(&root, "26.8.4", &|_| Ok(())).0.unwrap();
        assert_eq!(read(&root.join(".tmp/entwurf.txt")), "fremd");
        assert_eq!(read(&root.join("App.alt/wichtig.txt")), "fremd");
    }

    #[test]
    fn rueckschritt_kopiert_das_profil() {
        let root = root("inst_zurueck", "26.8.4");
        run(&root, "26.2.7", &|_| Ok(())).0.unwrap();
        assert_eq!(read(&root.join("Profile 26.8.4/user/registrymodifications.xcu")), "meins");
        assert_eq!(read(&root.join("Profile/user/registrymodifications.xcu")), "meins");
        // Beim zweiten Mal bleibt die erste Kopie
        run(&root, "26.8.4", &|_| Ok(())).0.unwrap();
        put(&root.join("Profile/user/registrymodifications.xcu"), "später");
        run(&root, "26.2.7", &|_| Ok(())).0.unwrap();
        assert_eq!(read(&root.join("Profile 26.8.4/user/registrymodifications.xcu")), "meins");
        assert_eq!(read(&root.join("Profile 26.8.4 (2)/user/registrymodifications.xcu")), "später");
        assert!(is_step_back("26.8.4", "26.2.7") && !is_step_back("26.8.3", "26.8.4") && !is_step_back("26.8.4", "26.8.4") && !is_step_back("", "26.2.7"));
    }

    #[test]
    fn scheitert_der_probestart_bleibt_alles_beim_alten() {
        let root = root("inst_probe", "26.8.3");
        let (r, steps) = run(&root, "26.2.7", &|_| Err(PortableError("startet nicht".into())));
        assert_eq!((r.unwrap_err().0.as_str(), steps.last()), ("startet nicht", Some(&Step::Testing)));
        assert_eq!(read(&app_dir(&root).join("program/soffice.bin")), "alt");
        assert!(!root.join(TEMP).exists() && !root.join("Profile 26.8.3").exists() && !backup_dir(&root).exists());
    }

    #[test]
    fn offenes_libreoffice_bricht_vor_dem_download_ab() {
        let root = root("inst_offen", "26.8.3");
        let bin = app_dir(&root).join("program/soffice.bin");
        fs::copy(r"C:\Windows\System32\PING.EXE", &bin).unwrap();
        assert!(!in_use(&root));
        let mut child = Command::new(&bin).args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).creation_flags(CREATE_NO_WINDOW).spawn().unwrap();
        let used = in_use(&root);
        let (r, steps) = run(&root, "26.8.4", &|_| Ok(()));
        let alive = child.try_wait().unwrap().is_none();
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(used && alive, "erkannt und nicht beendet");
        assert!(r.unwrap_err().0.contains("LibreOffice ist noch geöffnet") && steps == [Step::Checking]);
        // Jemand startet es, während geladen wird
        let started = RefCell::new(None);
        let (r, _) = run(&root, "26.8.4", &|_| {
            *started.borrow_mut() = Some(Command::new(&bin).args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).creation_flags(CREATE_NO_WINDOW).spawn().unwrap());
            Ok(())
        });
        let mut child = started.into_inner().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(r.unwrap_err().0.contains("LibreOffice ist noch geöffnet"));
        assert_eq!(installed(&app_dir(&root)).unwrap().version, "26.8.3");
    }

    #[test]
    fn abbruch_mitten_im_austausch() {
        let root = root("inst_abbruch", "26.8.3");
        fs::rename(app_dir(&root), backup_dir(&root)).unwrap();
        put(&root.join(TEMP).join("App/x"), "halb");
        let held = lock(&root).unwrap();
        assert!(!restore(&root), "ein anderes Fenster installiert gerade");
        assert!(lock(&root).unwrap_err().0.contains("anderen Fenster"));
        drop(held);
        assert!(restore(&root));
        assert_eq!(installed(&app_dir(&root)).unwrap().version, "26.8.3");
        // Danach verschwinden die Reste, auch ein Altstand neben dem fertigen neuen
        put(&backup_dir(&root).join("x"), "alt");
        clean(&root);
        assert!(app_dir(&root).is_dir() && !backup_dir(&root).exists() && !root.join(TEMP).exists() && !root.join(LOCK).exists());
        assert!(!restore(&root));
    }

    #[test]
    fn klemmt_der_austausch_bleibt_die_alte() {
        let root = root("inst_klemmt", "26.8.3");
        // Ohne Freigabe geöffnet, damit lässt sich App nicht umbenennen
        put(&app_dir(&root).join("license.txt"), "x");
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(app_dir(&root).join("license.txt")).unwrap();
        let r = run(&root, "26.8.4", &|_| Ok(())).0;
        drop(held);
        assert!(r.is_err());
        assert_eq!(installed(&app_dir(&root)).unwrap().version, "26.8.3");
        assert!(!backup_dir(&root).exists() && !root.join(TEMP).exists());
    }

    #[test]
    fn zu_wenig_platz() {
        let root = testdir("inst_platz");
        let e = enough_space(&root, u64::MAX / 2).unwrap_err().0;
        assert!(e.contains("GB") && e.contains("frei"), "{e}");
        enough_space(&root, 1000).unwrap();
    }

    #[test]
    fn schreibgeschuetzt() {
        let root = testdir("inst_schutz").join("Programme");
        fs::create_dir_all(&root).unwrap();
        let user = std::env::var("USERNAME").unwrap();
        let acl = |a: &[&str]| assert!(Command::new("icacls").arg(&root).args(a).stdout(Stdio::null()).creation_flags(CREATE_NO_WINDOW).status().unwrap().success());
        acl(&["/deny", &format!("{user}:(W)")]);
        let (r, steps) = run(&root, "26.8.4", &|_| Ok(()));
        acl(&["/remove:d", &user]);
        let e = r.unwrap_err().0;
        assert!(e.contains("Programme") && e.contains("nicht schreiben"), "{e}");
        assert_eq!(steps, [Step::Checking]);
    }

    #[test]
    fn auswahl_kommt_an() {
        let root = testdir("inst_auswahl");
        let wish = Wish { dropped: Dropped::preset(Preset::Reduced, "de"), ..Default::default() };
        let seen = RefCell::new((false, false));
        let tools = Tools {
            download: &|_, dest, _| Ok(fs::write(dest, "msi")?),
            unpack: &|_, dest, keep, _| {
                *seen.borrow_mut() = (keep("program/resource/de/x"), keep("program/resource/fr/x"));
                fake_unpack(dest)
            },
            self_test: &|_, _| Ok(()),
            help_pack: &|_, _| panic!("nicht gewünscht"),
        };
        install_with(&root, &release("26.8.4"), &wish, "de", &mut |_| {}, &tools).unwrap();
        assert_eq!(seen.into_inner(), (true, false));
        assert_eq!(installed(&app_dir(&root)).unwrap().dropped, wish.dropped);
    }

    /// Attrappe des Herstellers: zählt die Downloads und kennt den Inhalt jedes Pakets.
    struct Maker {
        root: PathBuf,
        loaded: RefCell<Vec<String>>,
        starts: bool,
        help: &'static str,
    }

    impl Maker {
        fn new(name: &str) -> Maker {
            Maker { root: testdir(name), loaded: Default::default(), starts: true, help: "de" }
        }

        fn file(name: &str) -> RemoteFile {
            use sha2::{Digest, Sha256};
            RemoteFile { url: format!("https://x/{name}"), size: name.len() as u64, sha256: Sha256::digest(name).iter().map(|b| format!("{b:02x}")).collect() }
        }

        fn release(version: &str) -> Release {
            Release { version: version.into(), preview: false, file: Maker::file(&format!("LibreOffice_{version}_Win_x86-64.msi")) }
        }

        fn with<T>(&self, act: impl FnOnce(&Tools) -> T) -> T {
            act(&Tools {
                download: &|file, dest, _| {
                    let name = file.url.rsplit('/').next().unwrap();
                    self.loaded.borrow_mut().push(name.into());
                    Ok(fs::write(dest, name)?)
                },
                unpack: &|msi, dest, keep, _| {
                    let name = read(msi);
                    if name.contains("helppack") {
                        let l = name.split("helppack_").nth(1).unwrap().trim_end_matches(".msi");
                        for f in [format!("help/{l}/langnames.js"), format!("help/media/files/{l}/x.png"), "program/fremd.dll".into()] {
                            if keep(&f) {
                                put(&dest.join(f), l);
                            }
                        }
                        return Ok(());
                    }
                    fake_unpack(dest)?;
                    for f in ["help/index.html", "help/media/files/x.png", "help/media/icon-themes/cmd/de/bold.svg", "readmes/x.txt"] {
                        if keep(f) {
                            put(&dest.join(f), "x");
                        }
                    }
                    Ok(())
                },
                self_test: &|_, _| if self.starts { Ok(()) } else { Err(PortableError("startet nicht".into())) },
                help_pack: &|r, _| Ok(Maker::file(&format!("LibreOffice_{}_Win_x86-64_helppack_{}.msi", r.version, self.help))),
            })
        }

        fn install(&self, version: &str, wish: &Wish) -> Result<()> {
            self.with(|t| install_with(&self.root, &Maker::release(version), wish, "de-DE", &mut |_| {}, t))
        }

        fn add_help(&self, version: &str, wish: &Wish) -> Result<()> {
            self.with(|t| help::add_with(&self.root, &Maker::release(version), wish, "de-DE", &mut |_| {}, t))
        }

        fn kept(&self) -> Vec<String> {
            let mut all: Vec<String> = fs::read_dir(packages::dir(&self.root)).into_iter().flatten().map(|e| e.unwrap().file_name().to_string_lossy().into()).collect();
            all.sort();
            all
        }

        fn has(&self, file: &str) -> bool {
            app_dir(&self.root).join(file).is_file()
        }

        fn loads(&self) -> usize {
            self.loaded.borrow_mut().drain(..).count()
        }
    }

    const PACK: &str = "LibreOffice_26.8.4_Win_x86-64.msi";

    fn keeping() -> Wish {
        Wish { keep_package: true, ..Default::default() }
    }

    fn reduced() -> Dropped {
        Dropped::preset(Preset::Reduced, "de")
    }

    #[test]
    fn kept_package_saves_the_download() {
        let m = Maker::new("paket_behalten");
        m.install("26.8.4", &keeping()).unwrap();
        assert_eq!((m.loads(), m.kept()), (1, vec![PACK.to_string()]));
        assert!(packages::kept(&m.root, &Maker::release("26.8.4").file));
        m.install("26.8.4", &Wish { dropped: reduced(), ..keeping() }).unwrap();
        assert_eq!((m.loads(), m.kept().len(), m.has("readmes/x.txt")), (0, 1, false), "andere Auswahl, kein Download");
    }

    #[test]
    fn a_damaged_package_is_fetched_again() {
        let m = Maker::new("paket_defekt");
        m.install("26.8.4", &keeping()).unwrap();
        m.loads();
        let file = packages::dir(&m.root).join(PACK);
        fs::write(&file, "x".repeat(PACK.len())).unwrap();
        m.install("26.8.4", &keeping()).unwrap();
        assert_eq!((m.loads(), read(&file).as_str()), (1, PACK));
    }

    #[test]
    fn a_new_version_replaces_the_package() {
        let mut m = Maker::new("paket_neu");
        m.install("26.8.3", &keeping()).unwrap();
        m.starts = false;
        assert!(m.install("26.8.4", &keeping()).is_err());
        assert!(m.kept().contains(&"LibreOffice_26.8.3_Win_x86-64.msi".to_string()), "die alte Version läuft noch, ihr Paket bleibt");
        assert_eq!(installed(&app_dir(&m.root)).unwrap().version, "26.8.3");
        m.starts = true;
        m.loads();
        m.install("26.8.4", &keeping()).unwrap();
        assert_eq!((m.loads(), m.kept()), (0, vec![PACK.to_string()]), "vom gescheiterten Versuch noch da");
    }

    #[test]
    fn without_the_tick_nothing_stays() {
        let m = Maker::new("paket_ohne");
        m.install("26.8.4", &keeping()).unwrap();
        m.install("26.8.4", &Wish::default()).unwrap();
        assert!(!packages::dir(&m.root).exists());
    }

    #[test]
    fn only_the_help_is_fetched() {
        let m = Maker::new("hilfe_dazu");
        m.install("26.8.4", &Wish::default()).unwrap();
        assert!(help::can_add(&installed(&app_dir(&m.root)).unwrap()));
        m.loads();
        let wish = Wish { offline_help: true, ..keeping() };
        m.add_help("26.8.4", &wish).unwrap();
        assert_eq!(*m.loaded.borrow(), ["LibreOffice_26.8.4_Win_x86-64_helppack_de.msi"]);
        assert!(m.has("help/de/langnames.js") && m.has("help/media/files/de/x.png") && m.has("help/index.html") && !m.has("program/fremd.dll"));
        assert_eq!(installed(&app_dir(&m.root)).unwrap().help.as_deref(), Some("de"));
        assert_eq!(m.kept().len(), 1);
        // Haken weg: ohne Download, der gemeinsame Teil bleibt
        m.loads();
        help::remove(&m.root).unwrap();
        assert!(!m.has("help/de/langnames.js") && !m.has("help/media/files/de/x.png") && m.has("help/index.html") && m.has("help/media/files/x.png"));
        assert!(m.has("help/media/icon-themes/cmd/de/bold.svg"), "Ordner mit Sprachnamen, aber aus dem großen Paket");
        assert!(!app_dir(&m.root).join("help/de").exists() && !app_dir(&m.root).join("help/media/files/de").exists(), "keine leeren Ordner");
        assert_eq!((installed(&app_dir(&m.root)).unwrap().help, m.loads()), (None, 0));
        assert!(!m.root.join(TEMP).exists());
    }

    #[test]
    fn help_comes_with_a_reduced_installation() {
        let m = Maker::new("hilfe_reduziert");
        m.install("26.8.4", &Wish { dropped: reduced(), ..Default::default() }).unwrap();
        assert!(!m.has("help/index.html") && !help::can_add(&installed(&app_dir(&m.root)).unwrap()), "der gemeinsame Teil fehlt, also ganz neu");
        m.install("26.8.4", &Wish { dropped: reduced(), offline_help: true, ..Default::default() }).unwrap();
        assert!(m.has("help/index.html") && m.has("help/de/langnames.js") && !m.has("readmes/x.txt"));
        help::remove(&m.root).unwrap();
        assert!(!app_dir(&m.root).join("help").exists());
        // Ein Update bringt die Hilfe wieder mit
        let m = Maker::new("hilfe_update");
        let wish = Wish { offline_help: true, ..Default::default() };
        m.install("26.8.3", &wish).unwrap();
        m.install("26.8.4", &wish).unwrap();
        assert!(m.has("help/de/langnames.js") && m.loaded.borrow().last().unwrap().contains("26.8.4_Win_x86-64_helppack"));
    }

    #[test]
    fn help_follows_the_language() {
        let mut m = Maker::new("hilfe_sprache");
        m.install("26.8.4", &Wish { offline_help: true, ..Default::default() }).unwrap();
        m.help = "fr";
        m.add_help("26.8.4", &Wish { offline_help: true, language: Some("fr".into()), ..Default::default() }).unwrap();
        assert!(m.has("help/fr/langnames.js") && m.has("help/media/files/fr/x.png") && !m.has("help/de/langnames.js") && !m.has("help/media/files/de/x.png"));
        assert_eq!(installed(&app_dir(&m.root)).unwrap().help.as_deref(), Some("fr"));
    }

    #[test]
    fn help_never_goes_into_another_version() {
        let m = Maker::new("hilfe_version");
        m.install("26.8.4", &Wish::default()).unwrap();
        m.loads();
        assert!(m.add_help("26.8.3", &Wish { offline_help: true, ..Default::default() }).unwrap_err().0.contains("inzwischen geändert"));
        assert_eq!((m.loads(), m.has("help/de/langnames.js")), (0, false));
    }

    /// Die Liste liegt offen auf der Platte. Was darin steht, darf nie aus `help` hinausführen.
    #[test]
    fn a_tampered_list_stays_inside() {
        let m = Maker::new("hilfe_liste");
        m.install("26.8.4", &Wish { offline_help: true, ..Default::default() }).unwrap();
        fs::write(m.root.join("meins.txt"), "x").unwrap();
        let outside = m.root.join("meins.txt");
        fs::write(app_dir(&m.root).join("help/de/liboject-dateien.txt"), format!("../../meins.txt\n{}\n/x\n\nde/langnames.js", outside.display())).unwrap();
        help::remove(&m.root).unwrap();
        assert!(outside.exists() && !m.has("help/de/langnames.js"));
    }

    #[test]
    fn cleaning_up_is_no_other_window() {
        let root = testdir("raeumt");
        let cleaning = CLEANING.lock();
        let held = lock_now(&root).unwrap();
        assert!(locked(&root) && lock_now(&root).unwrap_err().0.contains("anderen Fenster"));
        let (other, done) = (root.clone(), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let seen = done.clone();
        let waiting = std::thread::spawn(move || (lock(&other).is_ok(), seen.load(std::sync::atomic::Ordering::SeqCst)));
        std::thread::sleep(std::time::Duration::from_millis(100));
        done.store(true, std::sync::atomic::Ordering::SeqCst);
        drop(held);
        drop(cleaning);
        assert_eq!(waiting.join().unwrap(), (true, true), "gewartet statt abgelehnt");
        assert!(!locked(&root));
    }

    #[test]
    fn a_damaged_help_pack_changes_nothing() {
        let m = Maker::new("hilfe_defekt");
        let wish = Wish { offline_help: true, ..Default::default() };
        m.install("26.8.4", &wish).unwrap();
        let french = Wish { language: Some("fr".into()), ..wish };
        let e = m.with(|t| {
            let broken = Tools { unpack: &|_, dest, _, _| { put(&dest.join("help/leer.txt"), "x"); Ok(()) }, download: t.download, self_test: t.self_test, help_pack: t.help_pack };
            help::add_with(&m.root, &Maker::release("26.8.4"), &french, "de-DE", &mut |_| {}, &broken).unwrap_err()
        });
        assert!(e.0.contains("keine Hilfe"));
        assert!(m.has("help/de/langnames.js") && !m.has("help/leer.txt") && !m.root.join(TEMP).exists());
        assert_eq!(installed(&app_dir(&m.root)).unwrap().help.as_deref(), Some("de"));
    }

    #[test]
    fn dateiadresse() {
        assert_eq!(file_url(Path::new(r"D:\Größe ä\100%\x")), "file:///D:/Gr%C3%B6%C3%9Fe%20%C3%A4/100%25/x");
        assert_eq!(file_url(Path::new(r"\\server\Freigabe\x")), "file://server/Freigabe/x");
    }

    #[test]
    fn haengt_der_probestart_endet_er() {
        let start = Instant::now();
        let ping = |n: &str, limit| run_limited(Command::new("ping").args(["-n", n, "127.0.0.1"]), Duration::from_millis(limit)).unwrap();
        assert!(!ping("30", 300) && start.elapsed() < Duration::from_secs(5));
        assert!(ping("1", 20_000));
    }

    #[test]
    fn voreinstellungen_nachtraeglich() {
        let root = testdir("inst_vorgaben");
        fake_unpack(&app_dir(&root)).unwrap();
        let ini = app_dir(&root).join("program/soffice.ini");
        let xcd = app_dir(&root).join("share/registry/liboject.xcd");
        let mut wish = Wish::default();
        wish.defaults.no_splash = true;
        // Der erste Versuch startet nicht: alles wie vorher, auch die fehlende Datei
        assert!(change_defaults_with(&root, &wish, &|_, _| Err(PortableError("nein".into()))).is_err());
        assert!(read(&ini).contains("Logo=1") && !xcd.exists());
        change_defaults_with(&root, &wish, &|_, _| Ok(())).unwrap();
        assert!(read(&ini).contains("Logo=0") && read(&xcd).contains("AutoCheckEnabled") && !root.join(TEMP).exists());
    }

    #[test]
    fn probestart_erkennt_fehler() {
        let app = testdir("inst_probestart");
        // Beendet sich sofort, ohne etwas umzuwandeln
        fs::create_dir_all(app.join("program")).unwrap();
        fs::copy(r"C:\Windows\System32\where.exe", app.join("program/soffice.exe")).unwrap();
        assert!(self_test_within(&app, &app.join("probe"), TEST_LIMIT).unwrap_err().0.contains("startet nicht"));
        assert!(self_test_within(&testdir("inst_probe_leer"), &app.join("probe"), TEST_LIMIT).is_err());
    }
}
