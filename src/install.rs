//! Installation: Austausch des Programmordners mit Rücksetzung, Aufräumen und
//! Ordnersymbol, entspricht dem Rest von `portable_core.py` bis `apply_folder_icon`.

use crate::download::{download, download_unchecked, Progress};
use crate::error::{PortableError, Result};
use crate::extract::{
    extract_7zip, extract_rar, extract_zip, find_7zip, find_dir_with_exe, find_inner_archive, locate_exe_dir,
};
use crate::folders::{backup_dir, check_target, staging_dir};
use crate::json_out::read_object;
use crate::sources::Kind;
use crate::spec::{AppSpec, InstallKind, ProfileStyle, Release};
use crate::state::{foreign_install, lock, restore, write_state};
use crate::sys::wide;
use frameject::i18n::{t, tf};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileAttributesW, SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL,
    FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM, INVALID_FILE_ATTRIBUTES,
};

/// Windows-Fehler `ERROR_NOT_SAME_DEVICE`: Verschieben über Laufwerksgrenzen.
const ERROR_NOT_SAME_DEVICE: i32 = 17;
/// Zugriff verweigert, von einem anderen Prozess geöffnet, teilweise gesperrt.
const HELD: [i32; 3] = [5, 32, 33];
/// So lange wird auf einen Virenscanner gewartet, der frisch entpackte Dateien noch offen hält.
const PATIENCE: Duration = if cfg!(test) { Duration::from_millis(800) } else { Duration::from_secs(15) };

/// Benennt einen Ordner um. Solange darin noch eine Datei offen ist, verweigert Windows das.
fn rename_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    let start = Instant::now();
    loop {
        match fs::rename(from, to) {
            Err(e) if e.raw_os_error().is_some_and(|c| HELD.contains(&c)) && start.elapsed() < PATIENCE => {
                std::thread::sleep(Duration::from_millis(100));
            }
            result => return result,
        }
    }
}

/// Dateisystemfehler im Installationsablauf, Text wie `_worker_install` in Python.
/// Bewusst nicht in `From<io::Error>`, damit Launcher-Fehler kein Präfix bekommen.
pub(crate) fn fs_err(e: std::io::Error) -> PortableError {
    PortableError(tf("Dateizugriff fehlgeschlagen:\n{}", "File access failed:\n{}", &[&e.to_string()]))
}

fn find_7zip_or_error(root: &Path) -> Result<PathBuf> {
    find_7zip(root).ok_or_else(|| {
        PortableError(tf(
            "7-Zip wurde nicht gefunden.\n\nBitte 7-Zip installieren (https://www.7-zip.org/) oder 7zr.exe\nin den Ordner '{}' legen.",
            "7-Zip was not found.\n\nPlease install 7-Zip (https://www.7-zip.org/) or put 7zr.exe\ninto the folder '{}'.",
            &[&root.join("Bin").display().to_string()],
        ))
    })
}

/// Rekursives Kopieren, Rückfall für das Verschieben über Laufwerksgrenzen.
fn copy_dir_all(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to).map_err(fs_err)?;
    for entry in fs::read_dir(from).map_err(fs_err)? {
        let entry = entry.map_err(fs_err)?;
        let target = to.join(entry.file_name());
        if entry.file_type().map_err(fs_err)?.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target).map_err(fs_err)?;
        }
    }
    Ok(())
}

/// Legt den fertigen Stand neben den Programmordner. Über Laufwerksgrenzen dauert das Kopieren, der
/// eigentliche Austausch ist danach immer nur ein Umbenennen. `state` kommt zuerst an, daran ist ein
/// abgebrochener Rest beim nächsten Mal als unserer zu erkennen.
fn bring_near(source: &Path, target: &Path, state: &str) -> Result<PathBuf> {
    let near = staging_dir(target);
    if near.exists() {
        fs::remove_dir_all(&near).map_err(fs_err)?;
    }
    move_dir(source, &near, state).inspect_err(|_| {
        let _ = fs::remove_dir_all(&near);
    })?;
    Ok(near)
}

/// Verschiebt einen Ordner, über Laufwerksgrenzen per Kopie.
fn move_dir(source: &Path, target: &Path, first: &str) -> Result<()> {
    match rename_dir(source, target) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(ERROR_NOT_SAME_DEVICE) && source.is_dir() => {
            fs::create_dir_all(target).map_err(fs_err)?;
            fs::copy(source.join(first), target.join(first)).map_err(fs_err)?;
            copy_dir_all(source, target)?;
            let _ = fs::remove_dir_all(source);
            Ok(())
        }
        Err(e) => Err(fs_err(e)),
    }
}

/// Ersetzt `target` durch `source` und stellt bei einem Fehler den Altstand her.
/// Das `.alt` wird erst gelöscht, wenn der neue Ordner an seinem Platz liegt.
pub fn replace_directory(target: &Path, source: &Path) -> Result<()> {
    replace_directory_with(target, source, |from, to| rename_dir(from, to).map_err(fs_err))
}

/// Wie `replace_directory`, mit austauschbarem Verschieben (für den Test des Rückwegs).
fn replace_directory_with(target: &Path, source: &Path, mover: impl Fn(&Path, &Path) -> Result<()>) -> Result<()> {
    let backup = backup_dir(target);
    if !target.exists() && backup.exists() {
        return Err(PortableError(tf(
            "Die bisherige Installation liegt noch in '{}' und konnte nicht wiederhergestellt werden.",
            "The previous installation is still in '{}' and could not be restored.",
            &[&backup.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()],
        )));
    }
    let _ = fs::remove_dir_all(&backup);
    let had_old = target.exists();
    if had_old {
        rename_dir(target, &backup).map_err(fs_err)?;
    }
    if let Err(e) = mover(source, target) {
        // Nur zurückrollen, solange der Altstand noch als .alt daliegt. Hat ein zweiter
        // Updater ihn inzwischen nach App zurückgeholt, bleibt dieser unangetastet.
        if had_old && backup.exists() {
            let _ = fs::remove_dir_all(target);
            let _ = fs::rename(&backup, target);
        } else if !had_old {
            let _ = fs::remove_dir_all(target);
        }
        return Err(e);
    }
    let _ = fs::remove_dir_all(&backup);
    Ok(())
}

/// Nur der letzte Pfadteil eines vom Server gelieferten Dateinamens, damit er
/// nicht aus dem Arbeitsordner herausführt (etwa "..\evil.exe").
fn safe_file_name(name: &str, default: &str) -> String {
    Path::new(name)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty() && n != "..")
        .unwrap_or_else(|| default.to_string())
}

fn fresh_temp_dir(spec: &AppSpec, root: &Path) -> Result<PathBuf> {
    let temp_dir = root.join(spec.temp_dirname);
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).map_err(fs_err)?;
    fs::write(temp_dir.join(crate::folders::TEMP_MARK), "").map_err(fs_err)?;
    Ok(temp_dir)
}

/// Entfernt die in `remove_after_install` genannten Dateien. Fehler sind stumm,
/// eine gesperrte oder fehlende Datei darf die Installation nicht scheitern lassen.
pub fn remove_unwanted(spec: &AppSpec, install_dir: &Path) {
    for name in spec.remove_after_install {
        let target = install_dir.join(name);
        if target.is_dir() {
            let _ = fs::remove_dir_all(&target);
        } else {
            let _ = fs::remove_file(&target);
        }
    }
}

pub fn desktop_ini_text(icon_target: &str) -> String {
    format!("[.ShellClassInfo]\r\nIconResource={icon_target},0\r\n")
}

fn get_attributes(path: &Path) -> Option<u32> {
    let w = wide(&path.to_string_lossy());
    let a = unsafe { GetFileAttributesW(w.as_ptr()) };
    (a != INVALID_FILE_ATTRIBUTES).then_some(a)
}

fn set_attributes(path: &Path, attrs: u32) {
    let w = wide(&path.to_string_lossy());
    unsafe { SetFileAttributesW(w.as_ptr(), attrs) };
}

/// Damit sich ein Ordner löschen lässt, den [`apply_folder_icon`] markiert hat.
pub fn clear_attributes(folder: &Path) {
    set_attributes(folder, FILE_ATTRIBUTE_NORMAL);
}

/// Gibt dem Ordner im Explorer das Symbol der Anwendung. Der Verweis ist relativ
/// (`App\brave.exe`), damit er auf jedem Laufwerksbuchstaben stimmt. Explorer
/// beachtet die `desktop.ini` nur, wenn sie versteckt und Systemdatei ist und der
/// Ordner schreibgeschützt markiert ist. Fehler sind unkritisch.
pub fn apply_folder_icon(folder: &Path, icon_target: &str) {
    let path = folder.join("desktop.ini");
    if let Some(a) = get_attributes(&path) {
        let cleared = a & !(FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_READONLY);
        set_attributes(&path, if cleared == 0 { FILE_ATTRIBUTE_NORMAL } else { cleared });
    }
    // Nur ASCII, Windows liest desktop.ini ohne BOM als ANSI.
    if !icon_target.is_ascii() || fs::write(&path, desktop_ini_text(icon_target)).is_err() {
        return;
    }
    set_attributes(&path, FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM);
    if let Some(a) = get_attributes(folder) {
        set_attributes(folder, a | FILE_ATTRIBUTE_READONLY);
    }
}

/// Wie das Herunterladen, aber austauschbar, damit der Ablauf ohne Netz testbar ist.
type Fetch<'f> = &'f dyn Fn(&Release, &Path, Progress) -> Result<()>;

fn finish_install(
    spec: &'static AppSpec,
    root: &Path,
    release: &Release,
    staged: &Path,
    on_status: &mut dyn FnMut(&str),
) -> Result<()> {
    on_status(t("Installiere …", "Installing …"));
    // Erst fertig machen, dann austauschen: im Programmordner liegt nie ein halber Stand
    remove_unwanted(spec, staged);
    if let Some(signer) = spec.signer {
        on_status(t("Prüfe Signaturen …", "Checking signatures …"));
        crate::signature::check_all(staged, signer)?;
    }
    if spec.profile_style == ProfileStyle::Mozilla {
        disable_self_update(staged)?;
    }
    write_state(spec, staged, release)?;
    let install_dir = spec.install_dir(root);
    if let Some(parent) = install_dir.parent() {
        fs::create_dir_all(parent).map_err(fs_err)?;
    }
    // Noch einmal: seit der ersten Prüfung sind durch das Herunterladen Minuten vergangen
    check_target(spec, root)?;
    let near = bring_near(staged, &install_dir, spec.state_filename)?;
    replace_directory(&install_dir, &near).inspect_err(|_| {
        let _ = fs::remove_dir_all(&near);
    })?;
    if spec.channel.is_none() {
        let (exe, starter) = (spec.exe_path(root), crate::moving::symbol(spec.folder_name));
        let icon = if root.join(&starter).is_file() { starter } else { exe.strip_prefix(root).unwrap_or(&exe).to_string_lossy().into_owned() };
        apply_folder_icon(root, &icon);
    }
    Ok(())
}

/// Firefox, LibreWolf und Thunderbird aktualisierten sich sonst selbst, am gemerkten Stand vorbei.
fn disable_self_update(dir: &Path) -> Result<()> {
    let folder = dir.join("distribution");
    fs::create_dir_all(&folder).map_err(fs_err)?;
    let path = folder.join("policies.json");
    // LibreWolf bringt eigene Regeln mit, darauf beruht sein Datenschutz
    let unreadable = || PortableError(t("Die mitgelieferte 'policies.json' ist nicht lesbar.", "The included 'policies.json' cannot be read.").into());
    let mut all = read_object(&path);
    if all.is_empty() && path.exists() {
        return Err(unreadable());
    }
    let rules = all.entry("policies").or_insert_with(|| serde_json::json!({}));
    if !rules.is_object() {
        return Err(unreadable());
    }
    if rules["DisableAppUpdate"] == true {
        return Ok(());
    }
    rules["DisableAppUpdate"] = true.into();
    fs::write(&path, format!("{:#}\n", serde_json::Value::Object(all))).map_err(fs_err)
}

/// Bringt die Programme aus `Bin\Starter` in den Ordner der Anwendung, wenn sie fehlen oder abweichen.
/// Die Installation steht da schon, deshalb nur Warnungen. Auch nach einer Sprachwahl nötig: ältere Starter
/// kennen sie nicht.
pub fn renew_starters(spec: &AppSpec, root: &Path) -> Vec<String> {
    let source = office::places::base(root).join("Bin").join("Starter");
    let mut warnings = Vec::new();
    for name in spec.starters {
        let (from, to) = (source.join(name), root.join(name));
        let result = match fs::read(&from) {
            Err(_) if to.is_file() => continue,
            Err(e) => Err(e),
            Ok(new) if fs::read(&to).is_ok_and(|old| old == new) => continue,
            Ok(new) => fs::write(&to, new),
        };
        if let Err(e) = result {
            warnings.push(tf("{} ist installiert, aber '{}' konnte nicht angelegt werden:\n{}", "{} is installed, but '{}' could not be created:\n{}", &[spec.app_name, name, &e.to_string()]));
        }
    }
    warnings
}

/// Erneuert die Starter aller vorhandenen Anwendungen unter `base`. `false`, wenn einer nicht ging. Ohne
/// `is_installed`: dort kann gerade ein anderes Fenster installieren.
pub fn renew_all_starters(base: &Path) -> bool {
    let present = crate::apps::all().map(|s| (s, s.app_dir(base))).filter(|(s, root)| s.exe_path(root).is_file());
    present.map(|(s, root)| renew_starters(s, &root).is_empty()).fold(true, |all, ok| all && ok)
}

/// Für selbstentpackende Installer. Liegt die Programmdatei nach dem ersten
/// Entpacken nicht vor (Brave, Edge), wird das innere Archiv zusätzlich entpackt.
fn install_from_installer(
    spec: &'static AppSpec,
    root: &Path,
    release: &Release,
    temp_dir: &Path,
    on_status: &mut dyn FnMut(&str),
    on_progress: Progress,
    fetch: Fetch,
) -> Result<()> {
    let seven_zip = find_7zip_or_error(root)?;
    let installer = temp_dir.join(safe_file_name(&release.filename, "installer.exe"));
    on_status(&tf("Lade {} {} herunter …", "Downloading {} {} …", &[spec.app_name, &release.display]));
    fetch(release, &installer, on_progress)?;
    if let Some(signer) = spec.signer {
        crate::signature::check_file(&installer, signer)?;
    }

    on_status(t("Entpacke Installer …", "Unpacking installer …"));
    let stage = temp_dir.join("stage");
    extract_7zip(&seven_zip, &installer, &stage)?;
    if locate_exe_dir(&stage, spec.exe_name).is_none() {
        extract_7zip(&seven_zip, &find_inner_archive(&stage, ".7z")?, &stage)?;
    }
    let staged = find_dir_with_exe(&stage, spec.exe_name)?;
    check_version(spec, &staged, release)?;
    finish_install(spec, root, release, &staged, on_status)
}

/// Die Signatur sagt nur, von wem ein Paket ist, nicht welche Version es enthält. Bei Vivaldi heißt der Ordner darin so.
fn check_version(spec: &AppSpec, staged: &Path, release: &Release) -> Result<()> {
    if spec.source.kind != Kind::Vivaldi || staged.join(&release.build).is_dir() {
        return Ok(());
    }
    Err(PortableError(tf("Das Paket enthält nicht die angekündigte Version {}.\nEs wurde nichts installiert.", "The package does not contain the announced version {}.\nNothing was installed.", &[&release.display])))
}

/// Für Anwendungen mit fertigem ZIP.
fn install_from_zip(
    spec: &'static AppSpec,
    root: &Path,
    release: &Release,
    temp_dir: &Path,
    on_status: &mut dyn FnMut(&str),
    on_progress: Progress,
    fetch: Fetch,
) -> Result<()> {
    let archive = temp_dir.join(safe_file_name(&release.filename, "download.zip"));
    on_status(&tf("Lade {} {} herunter …", "Downloading {} {} …", &[spec.app_name, &release.display]));
    fetch(release, &archive, on_progress)?;

    on_status(t("Entpacke Archiv …", "Unpacking archive …"));
    let stage = temp_dir.join("stage");
    extract_zip(&archive, &stage, Some(on_progress))?;
    let staged = find_dir_with_exe(&stage, spec.exe_name)?;
    finish_install(spec, root, release, &staged, on_status)
}

/// Für selbstentpackende RAR.
fn install_from_rar(
    spec: &'static AppSpec,
    root: &Path,
    release: &Release,
    temp_dir: &Path,
    on_status: &mut dyn FnMut(&str),
    on_progress: Progress,
    fetch: Fetch,
) -> Result<()> {
    let archive = temp_dir.join(safe_file_name(&release.filename, "download.exe"));
    on_status(&tf("Lade {} {} herunter …", "Downloading {} {} …", &[spec.app_name, &release.display]));
    fetch(release, &archive, on_progress)?;

    on_status(t("Entpacke Archiv …", "Unpacking archive …"));
    let stage = temp_dir.join("stage");
    extract_rar(&archive, &stage)?;
    let staged = find_dir_with_exe(&stage, spec.exe_name)?;
    finish_install(spec, root, release, &staged, on_status)
}

fn install_with(
    spec: &'static AppSpec,
    root: &Path,
    release: &Release,
    on_status: &mut dyn FnMut(&str),
    on_progress: Progress,
    fetch: Fetch,
) -> Result<()> {
    let _lock = lock(spec, root)?;
    restore(spec, root);
    if foreign_install(spec, root) {
        return Err(PortableError(foreign_hint(spec)));
    }
    check_target(spec, root)?;
    let temp_dir = fresh_temp_dir(spec, root)?;
    let result = match spec.install_kind {
        InstallKind::Installer => {
            install_from_installer(spec, root, release, &temp_dir, on_status, on_progress, fetch)
        }
        InstallKind::Zip => {
            install_from_zip(spec, root, release, &temp_dir, on_status, on_progress, fetch)
        }
        InstallKind::Rar => {
            install_from_rar(spec, root, release, &temp_dir, on_status, on_progress, fetch)
        }
    };
    let _ = fs::remove_dir_all(&temp_dir);
    result
}

/// Hinweis, wenn im Programmordner noch die frühere Anwendung liegt.
pub fn foreign_hint(spec: &AppSpec) -> String {
    let folder = spec.folder_name;
    tf(
        "Im Ordner '{}' liegt noch Ungoogled Chromium, das jetzt einen eigenen Ordner hat.\n\nBitte App, Profile und launcher.json von '{}' nach 'Ungoogled Chromium' verschieben.",
        "The folder '{}' still contains Ungoogled Chromium, which now has its own folder.\n\nPlease move App, Profile and launcher.json from '{}' to 'Ungoogled Chromium'.",
        &[folder, folder],
    )
}

/// Lädt die Version herunter und ersetzt die Installation. Der Arbeitsordner verschwindet in
/// jedem Fall, auch bei einem Fehler. Das Ergebnis sind Warnungen.
pub fn install_release(
    spec: &'static AppSpec,
    root: &Path,
    release: &Release,
    on_status: &mut dyn FnMut(&str),
    on_progress: Progress,
) -> Result<Vec<String>> {
    let fetch: Fetch = if spec.signer.is_some() { &download_unchecked } else { &download };
    install_with(spec, root, release, on_status, on_progress, fetch)?;
    Ok(renew_starters(spec, root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{BRAVE, BRAVE_BETA, CHROMIUM, FIREFOX_BETA, IRON, OPERA, UNGOOGLED};
    use crate::error::PortableError;
    use crate::spec::Release;
    use crate::testutil::testdir;
    use std::fs;
    use std::io::Write;
    use std::os::windows::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    fn release() -> Release {
        Release {
            build: "42".into(),
            display: "1.2.3".into(),
            filename: "paket".into(),
            size: 0,
            checksum: String::new(),
            urls: vec![],
            lang: None,
        }
    }

    #[test]
    fn replace_directory_swaps_and_cleans() {
        let root = testdir("install_swap");
        fs::create_dir_all(root.join("App")).unwrap();
        fs::write(root.join("App").join("a.txt"), "alt").unwrap();
        fs::create_dir_all(root.join("neu")).unwrap();
        fs::write(root.join("neu").join("b.txt"), "neu").unwrap();
        fs::create_dir_all(root.join("App.alt")).unwrap();
        fs::write(root.join("App.alt").join("stale.txt"), "x").unwrap();
        replace_directory(&root.join("App"), &root.join("neu")).unwrap();
        assert!(root.join("App").join("b.txt").is_file());
        assert!(!root.join("App").join("a.txt").exists());
        assert!(!root.join("App.alt").exists());
        assert!(!root.join("neu").exists());
    }

    #[test]
    fn replace_directory_without_old_install() {
        let root = testdir("install_fresh");
        fs::create_dir_all(root.join("neu")).unwrap();
        fs::write(root.join("neu").join("b.txt"), "neu").unwrap();
        replace_directory(&root.join("App"), &root.join("neu")).unwrap();
        assert!(root.join("App").join("b.txt").is_file());
    }

    #[test]
    fn safe_file_name_cuts_path_parts() {
        assert_eq!(safe_file_name("Setup.exe", "x.exe"), "Setup.exe");
        assert_eq!(safe_file_name("..\\evil.exe", "x.exe"), "evil.exe");
        assert_eq!(safe_file_name("a/b/../c.zip", "x.zip"), "c.zip");
        assert_eq!(safe_file_name("", "x.exe"), "x.exe");
        assert_eq!(safe_file_name("..", "x.exe"), "x.exe");
        assert_eq!(safe_file_name("C:\\", "x.exe"), "x.exe");
    }

    #[test]
    fn replace_directory_keeps_restored_old_state_when_move_fails() {
        let root = testdir("install_rollback_restored");
        fs::create_dir_all(root.join("App")).unwrap();
        fs::write(root.join("App").join("a.txt"), "alt").unwrap();
        fs::create_dir_all(root.join("neu")).unwrap();
        // Ein zweiter Updater holt App.alt zurück nach App, dann scheitert das Verschieben.
        let mover = |_: &Path, _: &Path| -> Result<()> {
            fs::rename(root.join("App.alt"), root.join("App")).unwrap();
            Err(PortableError("Verschieben gescheitert".into()))
        };
        let err = replace_directory_with(&root.join("App"), &root.join("neu"), mover);
        assert!(err.is_err());
        assert_eq!(fs::read_to_string(root.join("App").join("a.txt")).unwrap(), "alt");
        assert!(!root.join("App.alt").exists());
    }

    #[test]
    fn replace_directory_rolls_back_on_failure() {
        let root = testdir("install_rollback");
        fs::create_dir_all(root.join("App")).unwrap();
        fs::write(root.join("App").join("a.txt"), "alt").unwrap();
        let err = replace_directory(&root.join("App"), &root.join("gibtsnicht"));
        assert!(err.is_err());
        assert_eq!(fs::read_to_string(root.join("App").join("a.txt")).unwrap(), "alt");
        assert!(!root.join("App.alt").exists());
    }

    #[test]
    fn copy_dir_all_copies_recursively() {
        let root = testdir("install_copy");
        fs::create_dir_all(root.join("q").join("sub")).unwrap();
        fs::write(root.join("q").join("sub").join("f.txt"), "1").unwrap();
        copy_dir_all(&root.join("q"), &root.join("z")).unwrap();
        assert_eq!(fs::read_to_string(root.join("z").join("sub").join("f.txt")).unwrap(), "1");
    }

    #[test]
    fn desktop_ini_bytes() {
        assert_eq!(
            desktop_ini_text("App\\brave.exe"),
            "[.ShellClassInfo]\r\nIconResource=App\\brave.exe,0\r\n"
        );
    }

    #[test]
    fn folder_icon_sets_attributes_and_can_be_rewritten() {
        let root = testdir("install_icon");
        apply_folder_icon(&root, "App\\brave.exe");
        let ini = root.join("desktop.ini");
        assert_eq!(fs::read(&ini).unwrap(), desktop_ini_text("App\\brave.exe").as_bytes());
        let a = fs::metadata(&ini).unwrap().file_attributes();
        assert_eq!(a & 0x6, 0x6, "hidden+system erwartet: {a:#x}");
        assert_ne!(fs::metadata(&root).unwrap().file_attributes() & 0x1, 0, "Ordner readonly");
        apply_folder_icon(&root, "App\\chrome.exe");
        assert_eq!(fs::read(&ini).unwrap(), desktop_ini_text("App\\chrome.exe").as_bytes());
        assert_eq!(fs::metadata(&ini).unwrap().file_attributes() & 0x6, 0x6);
        // Aufräumen: Attribute zurücknehmen, damit der Ordner beim nächsten Lauf löschbar ist.
        set_attributes(&ini, 0x80);
        set_attributes(&root, 0x10);
    }

    #[test]
    fn remove_unwanted_ignores_missing() {
        let root = testdir("install_unwanted");
        fs::create_dir_all(&root).unwrap();
        remove_unwanted(&OPERA, &root);
        fs::write(root.join("opera_gx_splash.exe"), b"x").unwrap();
        fs::write(root.join("opera.exe"), b"x").unwrap();
        remove_unwanted(&OPERA, &root);
        assert!(!root.join("opera_gx_splash.exe").exists());
        assert!(root.join("opera.exe").exists());
    }

    fn zip_with_exe(path: &Path, exe: &str) {
        let mut w = zip::ZipWriter::new(fs::File::create(path).unwrap());
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        w.start_file(format!("pack/{exe}"), opts).unwrap();
        w.write_all(b"MZ").unwrap();
        w.finish().unwrap();
    }

    #[test]
    fn install_zip_flow_and_cleans_tmp() {
        let root = testdir("install_zipflow").join("Ordner Für Zip");
        fs::create_dir_all(root.join("App.alt")).unwrap();
        fs::write(root.join("App.alt").join("alt.txt"), "alt").unwrap();
        // Abbruch-Zustand: App fehlt, App.alt da -> wird zuerst zurückgeholt, dann ersetzt.
        let mut status = Vec::new();
        let mut prog = |_: u64, _: u64| {};
        install_with(
            &UNGOOGLED,
            &root,
            &release(),
            &mut |s| status.push(s.to_string()),
            &mut prog,
            &|_, dest, _| {
                zip_with_exe(dest, "chrome.exe");
                Ok(())
            },
        )
        .unwrap();
        assert!(root.join("App").join("chrome.exe").is_file());
        assert!(!root.join("App").join("alt.txt").exists());
        assert!(!root.join("App.alt").exists());
        assert!(!root.join(".tmp").exists());
        let state = fs::read_to_string(root.join("App").join(UNGOOGLED.state_filename)).unwrap();
        assert!(state.contains("\"build\": \"42\""), "{state}");
        let ini = fs::read_to_string(root.join("desktop.ini")).unwrap();
        assert_eq!(ini, "[.ShellClassInfo]\r\nIconResource=App\\chrome.exe,0\r\n");
        assert_eq!(
            status,
            ["Lade Ungoogled Chromium 1.2.3 herunter …", "Entpacke Archiv …", "Installiere …"]
        );
        let ini_path = root.join("desktop.ini");
        set_attributes(&ini_path, 0x80);
        set_attributes(&root, 0x10);
    }

    #[test]
    fn install_recovers_abort_state_even_if_install_then_fails() {
        let root = testdir("install_recover_then_fail");
        fs::create_dir_all(root.join("App.alt")).unwrap();
        fs::write(root.join("App.alt").join("alt.txt"), "alt").unwrap();
        let mut prog = |_: u64, _: u64| {};
        let err = install_with(
            &UNGOOGLED,
            &root,
            &release(),
            &mut |_| {},
            &mut prog,
            &|_, _, _| Err(PortableError("Netz weg".into())),
        );
        assert!(err.is_err());
        assert_eq!(fs::read_to_string(root.join("App").join("alt.txt")).unwrap(), "alt");
        assert!(!root.join("App.alt").exists());
        assert!(!root.join(".tmp").exists());
    }

    #[test]
    fn replace_directory_keeps_backup_when_target_missing() {
        let root = testdir("install_guard_alt");
        fs::create_dir_all(root.join("App.alt")).unwrap();
        fs::write(root.join("App.alt").join("alt.txt"), "alt").unwrap();
        fs::create_dir_all(root.join("neu")).unwrap();
        fs::write(root.join("neu").join("b.txt"), "neu").unwrap();
        let err = replace_directory(&root.join("App"), &root.join("neu")).unwrap_err().0;
        assert!(err.contains("App.alt"), "{err}");
        assert!(root.join("App.alt").join("alt.txt").is_file());
        assert!(!root.join("App").exists());
        assert!(root.join("neu").join("b.txt").is_file());
    }

    #[test]
    fn io_error_in_install_gets_python_prefix() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = testdir("install_io_prefix");
        fs::create_dir_all(root.join("App")).unwrap();
        // Eine ohne Freigabe geöffnete Datei sperrt das Umbenennen von App.
        let _lock = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .share_mode(0)
            .open(root.join("App").join("chrome.exe"))
            .unwrap();
        let mut prog = |_: u64, _: u64| {};
        let err = install_with(&UNGOOGLED, &root, &release(), &mut |_| {}, &mut prog, &|_, dest, _| {
            zip_with_exe(dest, "chrome.exe");
            Ok(())
        })
        .unwrap_err()
        .0;
        assert!(err.starts_with("Dateizugriff fehlgeschlagen:\n"), "{err}");
        assert!(root.join("App").join("chrome.exe").is_file());
        drop(_lock);
        assert!(!root.join(".tmp").exists());
    }

    #[test]
    fn install_removes_tmp_on_error_and_keeps_old_app() {
        let root = testdir("install_error");
        fs::create_dir_all(root.join("App")).unwrap();
        fs::write(root.join("App").join("brave.exe"), "alt").unwrap();
        let mut prog = |_: u64, _: u64| {};
        let err = install_with(
            &BRAVE,
            &root,
            &release(),
            &mut |_| {},
            &mut prog,
            &|_, _, _| Err(PortableError("Netz weg".into())),
        );
        assert_eq!(err, Err(PortableError("Netz weg".into())));
        assert!(!root.join(".tmp").exists());
        assert_eq!(fs::read_to_string(root.join("App").join("brave.exe")).unwrap(), "alt");
    }

    #[test]
    fn install_installer_flow_with_inner_archive() {
        let seven = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), r"\res\bin\7zr.exe"));
        assert!(seven.is_file(), "7zr.exe fehlt unter res\\bin");
        let base = testdir("install_installerflow");
        let root = base.join("Browser Für Alle");
        fs::create_dir_all(root.join("Bin")).unwrap();
        fs::copy(&seven, root.join("Bin").join("7zr.exe")).unwrap();
        // Äußerer Installer enthält nur Chrome.7z, das innere Archiv die brave.exe.
        let inner_dir = base.join("inner");
        fs::create_dir_all(inner_dir.join("Chrome-bin")).unwrap();
        fs::write(inner_dir.join("Chrome-bin").join("brave.exe"), b"MZ").unwrap();
        let sz = |archive: &Path, input: &Path| {
            let st = Command::new(&seven)
                .arg("a")
                .arg(archive)
                .arg(input)
                .stdout(Stdio::null())
                .status()
                .unwrap();
            assert!(st.success());
        };
        let inner_archive = base.join("outer_src").join("Chrome.7z");
        fs::create_dir_all(inner_archive.parent().unwrap()).unwrap();
        sz(&inner_archive, &inner_dir.join("Chrome-bin"));
        let outer = base.join("outer.7z");
        sz(&outer, &inner_archive);
        let mut prog = |_: u64, _: u64| {};
        let mut status = Vec::new();
        install_with(
            &BRAVE,
            &root,
            &release(),
            &mut |s| status.push(s.to_string()),
            &mut prog,
            &|_, dest, _| {
                fs::copy(&outer, dest)?;
                Ok(())
            },
        )
        .unwrap();
        assert!(root.join("App").join("brave.exe").is_file());
        assert!(!root.join(".tmp").exists());
        assert_eq!(status[1], "Entpacke Installer …");
        let ini = root.join("desktop.ini");
        set_attributes(&ini, 0x80);
        set_attributes(&root, 0x10);
    }

    #[test]
    fn vivaldi_must_be_the_announced_version() {
        let dir = testdir("install_vivaldi_version");
        assert!(check_version(&crate::apps::VIVALDI, &dir, &release()).unwrap_err().0.contains("angekündigte"));
        assert_eq!(check_version(&BRAVE, &dir, &release()), Ok(()));
        fs::create_dir(dir.join(&release().build)).unwrap();
        assert_eq!(check_version(&crate::apps::VIVALDI, &dir, &release()), Ok(()));
    }

    /// LibreWolfs Regeln bleiben, nur das Selbst-Update kommt dazu, falls es fehlt.
    #[test]
    fn supplied_policies_survive() {
        let dir = testdir("install_policies_own");
        let path = dir.join("distribution").join("policies.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let own = r#"{"policies": {"DisableTelemetry": true, "DisableAppUpdate": true}}"#;
        fs::write(&path, own).unwrap();
        disable_self_update(&dir).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), own, "unverändert");
        fs::write(&path, r#"{"policies": {"DisableTelemetry": true}}"#).unwrap();
        disable_self_update(&dir).unwrap();
        assert_eq!(read_object(&path)["policies"], serde_json::json!({"DisableTelemetry": true, "DisableAppUpdate": true}));
        for bad in ["kaputt", r#"{"policies": 5}"#] {
            fs::write(&path, bad).unwrap();
            assert!(disable_self_update(&dir).is_err(), "{bad}");
        }
    }

    /// Ohne gültige Signatur kommt nichts an seinen Platz, eine vorhandene Installation bleibt.
    #[test]
    fn unsigned_iron_is_refused() {
        let root = testdir("install_unsigned").join("Iron");
        let staged = root.join(".tmp").join("stage");
        fs::create_dir_all(&staged).unwrap();
        fs::create_dir_all(root.join("App")).unwrap();
        fs::write(root.join("App").join("chrome.exe"), "alt").unwrap();
        fs::write(staged.join("chrome.exe"), "MZ").unwrap();
        let err = finish_install(&IRON, &root, &release(), &staged, &mut |_| {}).unwrap_err().0;
        assert!(err.contains("'chrome.exe' hat keine gültige digitale Signatur"), "{err}");
        assert_eq!(fs::read_to_string(root.join("App").join("chrome.exe")).unwrap(), "alt");
    }

    #[test]
    fn install_without_7zip_names_the_bin_folder() {
        let root = testdir("install_no7z").join("a").join("b");
        fs::create_dir_all(&root).unwrap();
        let mut prog = |_: u64, _: u64| {};
        // PATH enthält möglicherweise ein echtes 7-Zip, dann ist der Test nicht aussagekräftig.
        if find_7zip(&root).is_some() {
            return;
        }
        let err = install_with(&BRAVE, &root, &release(), &mut |_| {}, &mut prog, &|_, _, _| Ok(()))
            .unwrap_err()
            .0;
        assert!(err.starts_with("7-Zip wurde nicht gefunden."), "{err}");
        assert!(err.contains(&root.join("Bin").display().to_string()), "{err}");
    }

    /// Installiert `spec` aus einem ZIP-artigen Ordner, ohne Netz und ohne 7-Zip.
    fn finish(spec: &'static AppSpec, root: &Path) {
        let staged = root.join(spec.temp_dirname).join("stage");
        fs::create_dir_all(&staged).unwrap();
        fs::write(staged.join(spec.exe_name), b"neu").unwrap();
        finish_install(spec, root, &release(), &staged, &mut |_| {}).unwrap();
    }

    #[test]
    fn kanal_laesst_stable_in_ruhe() {
        let root = testdir("install_channel").join("Brave");
        for dir in ["App", "Profile", ".tmp"] {
            fs::create_dir_all(root.join(dir)).unwrap();
            fs::write(root.join(dir).join("stable.txt"), dir).unwrap();
        }
        fs::write(root.join("desktop.ini"), "stable").unwrap();
        fresh_temp_dir(&BRAVE_BETA, &root).unwrap();
        finish(&BRAVE_BETA, &root);
        assert!(root.join("Beta").join("brave.exe").is_file() && root.join("Beta").join("brave-portable.json").is_file());
        for dir in ["App", "Profile", ".tmp"] {
            assert_eq!(fs::read_to_string(root.join(dir).join("stable.txt")).unwrap(), dir);
        }
        assert_eq!(fs::read_to_string(root.join("desktop.ini")).unwrap(), "stable");
        assert!(!root.join("Beta").join("distribution").exists());
    }

    #[test]
    fn mozilla_ohne_selbst_update() {
        let root = testdir("install_policies").join("Firefox");
        finish(&FIREFOX_BETA, &root);
        let v = crate::json_out::read_object(&root.join("Beta").join("distribution").join("policies.json"));
        assert_eq!(v["policies"]["DisableAppUpdate"], true);
    }

    #[test]
    fn eigener_ordner_wird_ersetzt_fremder_nicht() {
        let base = testdir("install_own_dir");
        let root = base.join("Brave");
        let folders = crate::folders::Folders { app: r"..\Neu\Beta".into(), profile: "Profile Beta".into() };
        crate::folders::save(&BRAVE_BETA, &root, &folders).unwrap();
        finish(&BRAVE_BETA, &root);
        finish(&BRAVE_BETA, &root);
        let dir = base.join("Neu").join("Beta");
        assert!(dir.join("brave.exe").is_file() && !root.join("Beta").exists() && !base.join("Neu").join("Beta.alt").exists());
        // Harter Abbruch: der alte Stand kommt auch am eigenen Ort zurück
        fs::rename(&dir, base.join("Neu").join("Beta.alt")).unwrap();
        assert!(crate::state::is_installed(&BRAVE_BETA, &root));

        fs::remove_file(dir.join("brave-portable.json")).unwrap();
        fs::write(dir.join("wichtig.txt"), b"x").unwrap();
        let err = install_with(&BRAVE_BETA, &root, &release(), &mut |_| {}, &mut |_, _| {}, &|_, _, _| panic!("lädt nichts")).unwrap_err();
        assert!(err.0.contains("andere Dateien"), "{err}");
        assert!(dir.join("wichtig.txt").is_file());
    }

    #[test]
    fn altes_ungoogled_bleibt_liegen() {
        let root = testdir("install_foreign").join("Chromium");
        fs::create_dir_all(root.join("App")).unwrap();
        fs::write(root.join("App").join("chromium-portable.json"), "{}").unwrap();
        let err = install_with(&CHROMIUM, &root, &release(), &mut |_| {}, &mut |_, _| {}, &|_, _, _| panic!("lädt nichts")).unwrap_err();
        assert!(err.0.contains("Ungoogled Chromium"), "{err}");
        assert!(root.join("App").join("chromium-portable.json").is_file() && !root.join(".tmp").exists());
    }

    #[test]
    fn starter_kommen_mit_der_installation() {
        use std::os::windows::fs::OpenOptionsExt;
        let base = testdir("install_starters");
        let (from, root) = (base.join("Bin").join("Starter"), base.join("Brave"));
        fs::create_dir_all(&from).unwrap();
        fs::create_dir_all(&root).unwrap();
        let name = "Brave Beta Portable.exe";
        let warnings = renew_starters(&BRAVE_BETA, &root);
        assert!(warnings.len() == 1 && warnings[0].contains(name), "fehlt im Paket: {warnings:?}");
        for text in ["eins", "zwei"] {
            fs::write(from.join(name), text).unwrap();
            assert!(renew_starters(&BRAVE_BETA, &root).is_empty());
            assert_eq!(fs::read_to_string(root.join(name)).unwrap(), text);
        }
        {
            let _lock = fs::OpenOptions::new().read(true).share_mode(1).open(root.join(name)).unwrap();
            assert!(renew_starters(&BRAVE_BETA, &root).is_empty(), "gleich, also nicht angefasst");
            fs::write(from.join(name), "drei").unwrap();
            assert_eq!(renew_starters(&BRAVE_BETA, &root).len(), 1, "gesperrt");
        }
        assert_eq!(fs::read_to_string(root.join(name)).unwrap(), "zwei");
        fs::remove_dir_all(&from).unwrap();
        assert!(renew_starters(&BRAVE_BETA, &root).is_empty(), "vorhanden, ohne Paket daneben");
        assert!(renew_starters(&BRAVE, &root).is_empty());
    }

    /// Virenscanner halten frisch entpackte Dateien noch kurz offen.
    #[test]
    fn wartet_auf_kurz_gesperrte_dateien() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = testdir("install_held");
        fs::create_dir_all(root.join("neu")).unwrap();
        fs::write(root.join("neu").join("a.dll"), b"x").unwrap();
        let held = fs::OpenOptions::new().read(true).share_mode(1).open(root.join("neu").join("a.dll")).unwrap();
        assert!(fs::rename(root.join("neu"), root.join("App")).is_err(), "die Sperre wirkt");
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        replace_directory(&root.join("App"), &root.join("neu")).unwrap();
        release.join().unwrap();
        assert!(root.join("App").join("a.dll").is_file());
    }

    #[test]
    fn neuer_stand_liegt_erst_daneben() {
        let root = testdir("install_near");
        for d in ["quelle", "App", "App.neu"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fs::write(root.join("quelle").join("z.json"), "{}").unwrap();
        fs::write(root.join("App.neu").join("rest.dll"), "x").unwrap();
        let near = bring_near(&root.join("quelle"), &root.join("App"), "z.json").unwrap();
        assert_eq!(near, root.join("App.neu"));
        assert!(near.join("z.json").is_file() && !near.join("rest.dll").exists() && root.join("App").exists());
    }

    /// Während des Herunterladens legt jemand etwas in den eigenen, bis dahin leeren Ordner.
    #[test]
    fn pruefung_auch_nach_dem_herunterladen() {
        let root = testdir("install_late").join("Ungoogled Chromium");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("launcher.json"), r#"{"app_dir":"Neu\\"}"#).unwrap();
        let run = |disturb: bool| {
            let fetch = |_: &Release, dest: &Path, _: Progress| -> Result<()> {
                if disturb {
                    fs::create_dir_all(root.join("Neu")).unwrap();
                    fs::write(root.join("Neu").join("brief.txt"), "x").unwrap();
                }
                zip_with_exe(dest, "chrome.exe");
                Ok(())
            };
            install_with(&UNGOOGLED, &root, &release(), &mut |_| {}, &mut |_, _| {}, &fetch)
        };
        assert!(run(true).unwrap_err().0.contains("andere Dateien"));
        assert!(root.join("Neu").join("brief.txt").is_file());
        fs::remove_dir_all(root.join("Neu")).unwrap();
        run(false).unwrap();
        run(false).unwrap();
        assert!(root.join("Neu").join("chrome.exe").is_file(), "auch das zweite Mal, trotz Schrägstrich am Ende");
        let left: Vec<_> = fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert!(left.iter().all(|n| !n.contains(".neu") && !n.contains(".alt") && !n.contains(".tmp")), "{left:?}");
    }
}
