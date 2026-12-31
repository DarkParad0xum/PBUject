//! Zustandsdatei der Installation, Wiederherstellung nach Abbruch, Sperrprüfung.

use crate::error::{PortableError, Result};
use crate::folders::{backup_dir, owner};
use crate::json_out::to_python_json;
use crate::spec::{AppSpec, Release};
use frameject::i18n::tf;
use serde_json::{Map, Value};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE, ERROR_SHARING_VIOLATION};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_DELETE_ON_CLOSE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::SystemInformation::GetSystemTime;

/// Ein BOM am Dateianfang wird bewusst toleriert (Abweichung vom Python-Original).
///
/// Liest die Zustandsdatei. Fehlt sie oder ist sie kaputt, kein JSON-Objekt
/// oder nicht UTF-8, kommt eine leere Map zurück.
pub fn read_state(spec: &AppSpec, root: &Path) -> Map<String, Value> {
    let path = spec.install_dir(root).join(spec.state_filename);
    if !path.is_file() {
        return Map::new();
    }
    let Ok(bytes) = std::fs::read(&path) else {
        return Map::new();
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return Map::new();
    };
    // Ein BOM (z. B. von Hand mit dem Editor gespeichert) ist kein Fehler.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// Aktuelle UTC-Zeit als `YYYY-MM-DDTHH:MM:SS+00:00`.
fn utc_now_iso() -> String {
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetSystemTime(&mut t) };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+00:00",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// `dir` ist der Programmordner oder das, was gleich dorthin kommt.
pub fn write_state(spec: &AppSpec, dir: &Path, release: &Release) -> Result<()> {
    let mut payload = Map::new();
    payload.insert("build".into(), Value::String(release.build.clone()));
    payload.insert("version".into(), Value::String(release.display.clone()));
    payload.insert("app".into(), Value::String(spec.key.to_string()));
    payload.insert("arch".into(), Value::String("x64".into()));
    if let Some(lang) = &release.lang {
        payload.insert("lang".into(), Value::String(lang.clone()));
    }
    payload.insert("installed_at".into(), Value::String(utc_now_iso()));
    let path = dir.join(spec.state_filename);
    std::fs::write(path, to_python_json(&Value::Object(payload))).map_err(crate::install::fs_err)?;
    Ok(())
}

fn lock_file(spec: &AppSpec, root: &Path) -> std::path::PathBuf {
    root.join(format!("{}.lock", spec.temp_dirname))
}

/// Ein anderes Programm installiert gerade dieselbe Anwendung, auch auf einem anderen PC im Netz.
fn locked(spec: &AppSpec, root: &Path) -> bool {
    let file = std::fs::OpenOptions::new().read(true).open(lock_file(spec, root));
    file.is_err_and(|e| e.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32))
}

/// Sperrt die Anwendung, bis das Ergebnis verfällt. Windows entfernt die Datei dann, auch nach einem Absturz.
pub fn lock(spec: &AppSpec, root: &Path) -> Result<std::fs::File> {
    std::fs::create_dir_all(root).map_err(crate::install::fs_err)?;
    let file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).custom_flags(FILE_FLAG_DELETE_ON_CLOSE).open(lock_file(spec, root));
    file.map_err(|e| match e.raw_os_error() {
        Some(c) if c == ERROR_SHARING_VIOLATION as i32 => PortableError(tf("{} wird gerade in einem anderen Fenster installiert.", "{} is being installed in another window.", &[spec.app_name])),
        _ => crate::install::fs_err(e),
    })
}

/// Ein harter Abbruch mitten im Austausch hinterlässt `<install_dir>.alt` ohne
/// `install_dir`. Dann wird die alte Installation zurückbenannt.
pub fn recover_backup(spec: &AppSpec, root: &Path) -> bool {
    !locked(spec, root) && restore(spec, root)
}

/// Wie `recover_backup`, für den, der die Sperre selbst hält.
pub fn restore(spec: &AppSpec, root: &Path) -> bool {
    let dir = spec.install_dir(root);
    let alt = backup_dir(&dir);
    if dir.exists() || !alt.is_dir() {
        return false;
    }
    let ours = match owner(spec, &alt) {
        Some(key) => key == spec.key,
        // Vor 2.4.1 kam die Zustandsdatei erst nach dem Austausch
        None => spec.channel.is_none() && dir == root.join(spec.install_dirname),
    };
    ours && std::fs::rename(&alt, &dir).is_ok()
}

pub fn is_installed(spec: &AppSpec, root: &Path) -> bool {
    recover_backup(spec, root);
    spec.exe_path(root).is_file()
}

/// Im Programmordner liegt noch eine andere Anwendung (Ungoogled im Ordner `Chromium` bis 2.3.1). Ohne
/// eigene Zustandsdatei ist es auch nicht unsere.
pub fn foreign_install(spec: &AppSpec, root: &Path) -> bool {
    let dir = spec.install_dir(root);
    spec.foreign_state.is_some_and(|name| dir.join(name).is_file() || (dir.join(spec.exe_name).is_file() && !dir.join(spec.state_filename).is_file()))
}

/// Liefert (build, Anzeigename) der Installation, jeweils None wenn unbekannt.
pub fn installed_release(spec: &AppSpec, root: &Path) -> (Option<String>, Option<String>) {
    if !is_installed(spec, root) {
        return (None, None);
    }
    let state = read_state(spec, root);
    let build = match state.get("build") {
        Some(Value::String(b)) if !b.is_empty() => b.clone(),
        _ => return (None, None),
    };
    let display = match state.get("version") {
        Some(Value::String(d)) if !d.is_empty() => d.clone(),
        _ => build.clone(),
    };
    (Some(build), Some(display))
}

/// Sprache des installierten Pakets, `None`, wo es keine eigenen Pakete je Sprache gibt. Vor 2.4.2 stand sie nicht in
/// der Zustandsdatei: dann gilt `before`, siehe `sources::language_before`.
pub fn installed_language(spec: &AppSpec, root: &Path, before: Option<&str>) -> Option<String> {
    if crate::language::support(spec) != crate::language::Support::Package {
        return None;
    }
    let state = read_state(spec, root);
    state.get("lang").and_then(Value::as_str).or(before).map(String::from)
}

/// Windows sperrt die Programmdatei eines laufenden Prozesses gegen
/// Schreibzugriff. Das trifft nur die eigene Installation und nicht eine
/// daneben installierte Kopie, anders als eine Suche nach Prozessnamen.
pub fn app_in_use(spec: &AppSpec, root: &Path) -> bool {
    let exe = spec.exe_path(root);
    if !exe.is_file() {
        return false;
    }
    let wide: Vec<u16> = exe.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return true;
    }
    unsafe { CloseHandle(handle) };
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;
    use crate::apps::{BRAVE, CHROMIUM, UNGOOGLED};
    use crate::json_out::to_python_json;
    use std::fs;
    use std::os::windows::fs::OpenOptionsExt;

    fn make_exe(root: &Path) {
        let app = root.join("App");
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join("brave.exe"), b"x").unwrap();
    }

    fn put_state(root: &Path, text: &str) {
        fs::write(root.join("App").join("brave-portable.json"), text).unwrap();
    }

    #[test]
    fn only_one_installs_and_nobody_recovers_meanwhile() {
        let root = testdir("state_lock");
        let held = lock(&BRAVE, &root).unwrap();
        assert!(lock(&BRAVE, &root).unwrap_err().0.contains("anderen Fenster"));
        assert!(lock(&crate::apps::BRAVE_BETA, &root).is_ok(), "je Kanal");
        fs::create_dir_all(root.join("App.alt")).unwrap();
        assert!(!recover_backup(&BRAVE, &root));
        drop(held);
        assert!(!lock_file(&BRAVE, &root).exists());
        assert!(recover_backup(&BRAVE, &root));
    }

    /// Eine Sicherung kommt nur zu ihrer eigenen Anwendung zurück.
    #[test]
    fn foreign_backups_stay() {
        let root = testdir("state_foreign_backup");
        fs::create_dir_all(root.join("App.alt")).unwrap();
        fs::write(root.join("App.alt").join("brave-portable.json"), r#"{"app":"brave-beta"}"#).unwrap();
        fs::create_dir_all(root.join("Beta.alt")).unwrap();
        assert!(!recover_backup(&BRAVE, &root) && !recover_backup(&crate::apps::BRAVE_BETA, &root));
        fs::rename(root.join("App.alt"), root.join("x")).unwrap();
        fs::remove_dir(root.join("Beta.alt")).unwrap();
        fs::rename(root.join("x"), root.join("Beta.alt")).unwrap();
        assert!(recover_backup(&crate::apps::BRAVE_BETA, &root));
    }

    #[test]
    fn state_roundtrip_matches_python_bytes() {
        let root = testdir("state_roundtrip");
        make_exe(&root);
        let release = Release {
            build: "1.2.3".into(),
            display: "1.2.3 (x)".into(),
            filename: "f".into(),
            size: 1,
            checksum: String::new(),
            urls: vec![],
            lang: None,
        };
        write_state(&BRAVE, &root.join("App"), &release).unwrap();
        let bytes = fs::read(root.join("App").join("brave-portable.json")).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.starts_with("{\r\n  \"build\": \"1.2.3\",\r\n"), "{text}");
        assert!(text.ends_with("}\r\n"));
        assert!(!text.replace("\r\n", "").contains('\n'));
        assert!(text.contains("  \"version\": \"1.2.3 (x)\",\r\n  \"app\": \"brave\",\r\n  \"arch\": \"x64\",\r\n  \"installed_at\": \""));
        let stamp = read_state(&BRAVE, &root)["installed_at"].as_str().unwrap().to_string();
        let b = stamp.as_bytes();
        assert_eq!(stamp.len(), 25, "{stamp}");
        assert!(stamp.ends_with("+00:00"));
        assert!(b[4] == b'-' && b[7] == b'-' && b[10] == b'T' && b[13] == b':' && b[16] == b':');
    }

    #[test]
    fn installed_release_variants() {
        let s = &BRAVE;
        let root = testdir("installed_release");
        assert_eq!(installed_release(s, &root), (None, None));
        make_exe(&root);
        assert_eq!(installed_release(s, &root), (None, None));
        put_state(&root, r#"{"build":"1.2","version":"1.2 (x)"}"#);
        assert_eq!(installed_release(s, &root), (Some("1.2".into()), Some("1.2 (x)".into())));
        put_state(&root, r#"{"build":"1.2"}"#);
        assert_eq!(installed_release(s, &root), (Some("1.2".into()), Some("1.2".into())));
        for kaputt in ["kein json", "[]", r#"{"build": 5}"#, "", r#"{"build": ""}"#] {
            put_state(&root, kaputt);
            assert_eq!(installed_release(s, &root), (None, None), "{kaputt:?}");
        }
        fs::write(root.join("App").join("brave-portable.json"), [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(installed_release(s, &root), (None, None));
    }

    #[test]
    fn language_of_the_package() {
        use crate::apps::FIREFOX;
        let root = testdir("state_language");
        let dir = root.join("App");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(FIREFOX.state_filename), r#"{"build":"162.0.2"}"#).unwrap();
        assert_eq!(installed_language(&FIREFOX, &root, Some("de")).as_deref(), Some("de"), "bis 2.4.1");
        assert_eq!(installed_language(&FIREFOX, &root, None), None, "eigene Adresse ohne Sprache");
        assert_eq!(installed_language(&FIREFOX, &root, Some("fr")).as_deref(), Some("fr"));
        let r = |lang: Option<&str>| Release { build: "1".into(), display: "1".into(), filename: String::new(), size: 0, checksum: String::new(), urls: vec![], lang: lang.map(String::from) };
        write_state(&FIREFOX, &dir, &r(Some("pl"))).unwrap();
        assert_eq!(installed_language(&FIREFOX, &root, Some("fr")).as_deref(), Some("pl"));
        write_state(&BRAVE, &dir, &r(None)).unwrap();
        assert!(!read_state(&BRAVE, &root).contains_key("lang"));
        assert_eq!(installed_language(&BRAVE, &root, None), None);
    }

    #[test]
    fn foreign_install_only_for_chromium() {
        let root = testdir("foreign_install");
        fs::create_dir_all(root.join("App")).unwrap();
        assert!(!foreign_install(&CHROMIUM, &root));
        fs::write(root.join("App").join("chromium-portable.json"), "{}").unwrap();
        assert!(foreign_install(&CHROMIUM, &root));
        assert!(!foreign_install(&UNGOOGLED, &root));
    }

    #[test]
    fn recover_backup_restores_alt() {
        let s = &BRAVE;
        let root = testdir("recover_backup");
        let alt = root.join("App.alt");
        fs::create_dir_all(&alt).unwrap();
        fs::write(alt.join("brave.exe"), b"x").unwrap();
        assert!(is_installed(s, &root));
        assert!(root.join("App").join("brave.exe").is_file());
        assert!(!alt.exists());

        // Beide vorhanden: nichts passiert.
        fs::create_dir_all(&alt).unwrap();
        assert!(!recover_backup(s, &root));
        assert!(alt.exists());
        assert!(root.join("App").join("brave.exe").is_file());
    }

    #[test]
    fn app_in_use_detects_open_handle() {
        let s = &BRAVE;
        let root = testdir("app_in_use");
        assert!(!app_in_use(s, &root));
        make_exe(&root);
        assert!(!app_in_use(s, &root));
        let held = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(s.exe_path(&root))
            .unwrap();
        assert!(app_in_use(s, &root));
        drop(held);
        assert!(!app_in_use(s, &root));
    }

    #[test]
    fn python_json_escapes_non_ascii() {
        let v: Value = serde_json::from_str(r#"{"a":"Für"}"#).unwrap();
        assert_eq!(to_python_json(&v), "{\r\n  \"a\": \"F\\u00fcr\"\r\n}\r\n");
        let del = Value::String("\u{7f}".into());
        assert_eq!(to_python_json(&del), "\"\\u007f\"\r\n");
        let v: Value = serde_json::from_str(r#"{"a":"😀\n\"\\","b":[],"c":{}}"#).unwrap();
        assert_eq!(
            to_python_json(&v),
            "{\r\n  \"a\": \"\\ud83d\\ude00\\n\\\"\\\\\",\r\n  \"b\": [],\r\n  \"c\": {}\r\n}\r\n"
        );
    }
}
