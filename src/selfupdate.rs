//! Portaject aktualisiert sich selbst aus den Ausgaben auf GitHub.
//!
//! Jede Ausgabe trägt `update.json`: Version, Größe und SHA-256 der Zip, signiert mit Ed25519. Installiert wird nur, was dazu passt.
//! Ausgetauscht wird durch Umbenennen, das geht auch bei laufenden Programmen. Der alte Stand liegt solange in `.portaject.update\alt`.
//! Die exe der Übersicht kommt zuletzt: liegt sie dort, ist der Austausch vollständig, sonst holt [`tidy`] beim nächsten Start alles zurück.

use crate::download::{download, Progress};
use crate::error::{PortableError, Result};
use crate::extract::{extract_zip, walk_files};
use crate::moving::{add_symbol, names, same_content};
use crate::net;
use crate::spec::Release;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use frameject::i18n::{t, tf};
use serde_json::{json, Value};
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Seite mit allen Ausgaben. Zum Ausprobieren lässt sich beim Bauen eine andere angeben, die Signatur muss trotzdem stimmen.
pub const RELEASES: &str = match option_env!("PORTAJECT_UPDATE_URL") {
    Some(url) => url,
    None => "https://github.com/DarkParad0xum/Portaject/releases",
};
/// Öffentlicher Teil von `keys/update-signing.key`
pub const PUBLIC_KEY: &str = "5eb76ddd3d5496a2a04bdbe82184496a1ccf0feeb10fa218d2fb9ab9261fc68d";
/// Name der Übersicht im Paket, hier darf sie anders heißen
const PROGRAM: &str = "Portaject.exe";
/// Oberster Ordner der Zip
const FOLDER: &str = "Portaject";
const WORK: &str = ".portaject.update";
const MAX_INFO: u64 = 64 * 1024;
const TIMEOUT_MS: u32 = 30_000;

/// Inhalt von `update.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub version: String,
    pub size: u64,
    pub sha256: String,
    pub signature: String,
}

/// Nur `1.2.3`: der Text landet in Adressen.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<&str> = version.split('.').collect();
    let n: Vec<u32> = parts.iter().filter(|p| p.len() < 7 && p.chars().all(|c| c.is_ascii_digit())).filter_map(|p| p.parse().ok()).collect();
    (parts.len() == 3).then(|| n.try_into().ok()).flatten()
}

pub fn is_newer(version: &str, own: &str) -> bool {
    matches!((numbers(version), numbers(own)), (Some(a), Some(b)) if a > b)
}

fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != 2 * N || !text.is_ascii() {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..N).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()).collect();
    bytes?.try_into().ok()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Info {
    /// Eigene Kennung, damit die Signatur eines anderen Programms hier nie passt.
    fn message(&self) -> String {
        format!("portaject-update-1\n{}\n{}\n{}\n", self.version, self.size, self.sha256)
    }

    pub fn sign(version: &str, size: u64, sha256: &str, key: &SigningKey) -> Info {
        let mut info = Info { version: version.into(), size, sha256: sha256.into(), signature: String::new() };
        info.signature = hex(&key.sign(info.message().as_bytes()).to_bytes());
        info
    }

    pub fn to_json(&self) -> String {
        format!("{:#}\n", json!({"version": self.version, "size": self.size, "sha256": self.sha256, "signature": self.signature}))
    }

    /// Liest `update.json` und nimmt nur an, was mit `key` signiert ist.
    pub fn read(text: &[u8], key: &str) -> Result<Info> {
        let bad = || PortableError(t("Die Angaben zur neuen Version sind nicht gültig signiert. Es wird nichts installiert.", "The details of the new version are not validly signed. Nothing will be installed.").into());
        let v: Value = serde_json::from_slice(text).map_err(|_| bad())?;
        let field = |name: &str| v[name].as_str().map(String::from).ok_or_else(bad);
        let info = Info { version: field("version")?, size: v["size"].as_u64().ok_or_else(bad)?, sha256: field("sha256")?, signature: field("signature")? };
        let key = unhex(key).and_then(|k| VerifyingKey::from_bytes(&k).ok()).ok_or_else(bad)?;
        let signature = Signature::from_bytes(&unhex(&info.signature).ok_or_else(bad)?);
        key.verify_strict(info.message().as_bytes(), &signature).map_err(|_| bad())?;
        if numbers(&info.version).is_none() || unhex::<32>(&info.sha256).is_none() {
            return Err(bad());
        }
        Ok(info)
    }

    pub fn zip_name(&self) -> String {
        format!("portaject-{}-windows-x64-portable.zip", self.version)
    }

    /// Seite dieser Ausgabe mit den Neuerungen
    pub fn page(&self) -> String {
        format!("{RELEASES}/tag/v{}", self.version)
    }
}

/// Neueste Ausgabe, wenn sie neuer ist als diese. Eine ohne `update.json` zählt nicht.
pub fn check() -> Result<Option<Info>> {
    let req = net::Request { user_agent: net::USER_AGENT, headers: &[], timeout_ms: TIMEOUT_MS };
    let resp = match net::get(&format!("{RELEASES}/latest/download/update.json"), &req) {
        Err(e) if net::http_status(&e) == Some(404) => return Ok(None),
        other => other?,
    };
    let mut text = Vec::new();
    resp.take(MAX_INFO).read_to_end(&mut text)?;
    let info = Info::read(&text, PUBLIC_KEY)?;
    Ok(Some(info).filter(|i| is_newer(&i.version, env!("CARGO_PKG_VERSION"))))
}

/// Lässt sich in `base` etwas austauschen?
pub fn writable(base: &Path) -> bool {
    let probe = base.join(format!("portaject-{}.tmp", std::process::id()));
    let ok = fs::write(&probe, "").is_ok();
    let _ = fs::remove_file(probe);
    ok
}

/// Ein Austausch zur selben Zeit genügt. Endet Portaject mittendrin, gibt Windows die Sperre frei.
struct Lock {
    _file: File,
    work: PathBuf,
}

impl Lock {
    fn take(base: &Path) -> std::io::Result<Lock> {
        let work = base.join(WORK);
        fs::create_dir_all(&work)?;
        let file = OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(work.join("sperre"))?;
        Ok(Lock { _file: file, work })
    }

    fn new(&self) -> PathBuf {
        self.work.join("neu")
    }

    fn old(&self) -> PathBuf {
        self.work.join("alt")
    }

    fn complete(&self) -> bool {
        self.old().join(PROGRAM).is_file()
    }

    /// Der Austausch kam nicht bis zum Ende: alles Ersetzte zurück.
    fn restore(&self, base: &Path) -> std::io::Result<()> {
        let old = self.old();
        for file in walk_files(&old) {
            let rel = file.strip_prefix(&old).unwrap_or(&file);
            let target = base.join(rel);
            if target.exists() {
                let aside = self.work.join("weg").join(rel);
                make_parent(&aside)?;
                let _ = fs::remove_file(&aside);
                rename(&target, &aside)?;
            }
            make_parent(&target)?;
            rename(&file, &target)?;
        }
        Ok(())
    }

    /// Löscht den alten Stand, die eigene exe zuletzt: ohne sie gälte der Rest als abgebrochener Austausch. `false`: etwas läuft noch.
    fn drop_old(&self) -> bool {
        let old = self.old();
        let gone = |f: &PathBuf| fs::remove_file(f).is_ok();
        let rest: Vec<bool> = walk_files(&old).iter().filter(|f| **f != old.join(PROGRAM)).map(gone).collect();
        rest.into_iter().all(|ok| ok) && (!old.exists() || fs::remove_dir_all(&old).is_ok())
    }

    /// Räumt den Arbeitsordner weg. `false`: etwas darin läuft noch.
    fn clear(self) -> bool {
        if !self.drop_old() {
            return false;
        }
        let work = self.work.clone();
        drop(self);
        fs::remove_dir_all(&work).is_ok() || !work.exists()
    }
}

fn make_parent(path: &Path) -> std::io::Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)
}

/// Ein Virenscanner hält frische Dateien gern kurz fest.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            // Zugriff verweigert, in Benutzung
            Err(e) if tries < 15 && matches!(e.raw_os_error(), Some(5 | 32)) => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(200));
            }
            other => return other,
        }
    }
}

/// Setzt `new` an die Stelle von `target`, der alte Stand kommt nach `old`. Scheitert es, ist alles wie vorher. `true`: es gab einen.
fn replace(new: &Path, target: &Path, old: &Path) -> std::io::Result<bool> {
    make_parent(target)?;
    let had = target.exists();
    if had {
        make_parent(old)?;
        rename(target, old)?;
    }
    if let Err(e) = rename(new, target) {
        if had {
            rename(old, target)?;
        }
        return Err(e);
    }
    Ok(had)
}

/// Tauscht alles aus `neu` aus, `program` ist der Name der laufenden exe.
fn swap(lock: &Lock, base: &Path, program: &str) -> Result<()> {
    let (from, old) = (lock.new().join(FOLDER), lock.old());
    let mut files: Vec<PathBuf> = walk_files(&from).iter().filter_map(|f| f.strip_prefix(&from).ok().map(Path::to_path_buf)).collect();
    // Ein Ordnersymbol, das schon da ist, bleibt. Neue Ordner bekommen danach eins.
    files.retain(|f| !f.ends_with("desktop.ini"));
    let Some(own) = files.iter().position(|f| f == Path::new(PROGRAM)) else {
        return Err(PortableError(t("Im neuen Paket fehlt Portaject.exe. Es wurde nichts geändert.", "Portaject.exe is missing from the new package. Nothing was changed.").into()));
    };
    let own = files.remove(own);
    files.push(own);
    let place = |rel: &Path| if rel == Path::new(PROGRAM) { base.join(program) } else { base.join(rel) };
    let mut done: Vec<(&PathBuf, bool)> = Vec::new();
    for rel in &files {
        let (new, target) = (from.join(rel), place(rel));
        // Die eigene exe immer, an ihr erkennt `tidy` das Ende
        if rel != Path::new(PROGRAM) && same_content(&new, &target) {
            continue;
        }
        match replace(&new, &target, &old.join(rel)) {
            Ok(had) => done.push((rel, had)),
            Err(e) => {
                for (rel, had) in done.into_iter().rev() {
                    let _ = rename(&place(rel), &from.join(rel));
                    if had {
                        let _ = rename(&old.join(rel), &place(rel));
                    }
                }
                return Err(PortableError(tf(
                    "'{}' ließ sich nicht austauschen:\n{}\n\nPortaject ist auf dem alten Stand geblieben.",
                    "'{}' could not be replaced:\n{}\n\nPortaject has been left as it was.",
                    &[&rel.display().to_string(), &e.to_string()],
                )));
            }
        }
    }
    for name in names() {
        add_symbol(name, &base.join(name));
    }
    Ok(())
}

/// Lädt die Ausgabe, prüft sie und tauscht aus. Danach muss Portaject neu starten.
pub fn install(base: &Path, program: &str, info: &Info, on_status: &mut dyn FnMut(&str), on_progress: Progress) -> Result<()> {
    install_with(base, program, info, on_status, on_progress, &|release, dest, progress| download(release, dest, progress))
}

/// Wie das Herunterladen, aber austauschbar, damit der Ablauf ohne Netz testbar ist.
type Fetch<'f> = &'f dyn Fn(&Release, &Path, Progress) -> Result<()>;

fn install_with(base: &Path, program: &str, info: &Info, on_status: &mut dyn FnMut(&str), on_progress: Progress, fetch: Fetch) -> Result<()> {
    let lock = Lock::take(base).map_err(|e| match e.raw_os_error() {
        Some(32) => PortableError(t("Ein anderes Fenster von Portaject aktualisiert gerade.", "Another Portaject window is updating right now.").into()),
        _ => e.into(),
    })?;
    let result = prepare(&lock, base, info, on_status, on_progress, fetch).and_then(|()| {
        on_status(t("Tausche Portaject aus …", "Replacing Portaject …"));
        swap(&lock, base, program)
    });
    if result.is_err() && walk_files(&lock.old()).is_empty() {
        lock.clear();
    }
    result
}

fn prepare(lock: &Lock, base: &Path, info: &Info, on_status: &mut dyn FnMut(&str), on_progress: Progress, fetch: Fetch) -> Result<()> {
    // Reste vom letzten Mal. Ein vollständiger Austausch, dessen alte exe noch läuft, steht hier nur im Weg.
    if !lock.complete() {
        lock.restore(base)?;
    }
    let left = ["neu", "weg"].map(|d| lock.work.join(d)).iter().any(|d| d.exists() && fs::remove_dir_all(d).is_err());
    if left || !lock.drop_old() {
        return Err(PortableError(t("Das letzte Update ist noch nicht aufgeräumt. Bitte alle Fenster von Portaject schließen und neu starten.", "The last update has not been cleaned up yet. Please close all Portaject windows and start again.").into()));
    }
    on_status(&tf("Lade Portaject {} herunter …", "Downloading Portaject {} …", &[&info.version]));
    let (name, zip) = (info.zip_name(), lock.work.join("paket.zip"));
    let release = Release {
        build: info.version.clone(),
        display: info.version.clone(),
        urls: vec![format!("{RELEASES}/download/v{}/{name}", info.version)],
        filename: name,
        size: info.size,
        checksum: info.sha256.clone(),
        lang: None,
    };
    fetch(&release, &zip, on_progress)?;
    on_status(t("Entpacke …", "Unpacking …"));
    extract_zip(&zip, &lock.new(), None)?;
    let _ = fs::remove_file(zip);
    Ok(())
}

/// Was vom letzten Austausch übrig ist: ein abgebrochener wird zurückgenommen, nach einem vollständigen kommen die Starter der Kanäle
/// dran und der alte Stand weg. `true`: gerade aktualisiert.
pub fn tidy(base: &Path) -> bool {
    if !base.join(WORK).is_dir() {
        return false;
    }
    // Gesperrt heißt: ein anderes Fenster tauscht gerade aus
    let Ok(lock) = Lock::take(base) else { return false };
    if !lock.complete() {
        if lock.restore(base).is_ok() {
            lock.clear();
        }
        return false;
    }
    drop(lock);
    let base = base.to_path_buf();
    let _ = std::thread::Builder::new().spawn(move || {
        {
            let _one = crate::moving::lock();
            crate::install::renew_all_starters(&base);
        }
        // Der alte Lauf ist womöglich noch beim Beenden
        for _ in 0..60 {
            if Lock::take(&base).is_ok_and(Lock::clear) {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;
    use sha2::{Digest, Sha256};
    use std::io::Write;

    fn key() -> SigningKey {
        SigningKey::from_bytes(&[7; 32])
    }

    fn public(key: &SigningKey) -> String {
        hex(&key.verifying_key().to_bytes())
    }

    fn put(dir: &Path, files: &[(&str, &str)]) {
        for (f, text) in files {
            make_parent(&dir.join(f)).unwrap();
            fs::write(dir.join(f), text).unwrap();
        }
    }

    fn text(path: PathBuf) -> String {
        fs::read_to_string(&path).unwrap_or_else(|e| format!("{}: {e}", path.display()))
    }

    fn package(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, text) in files {
            zip.start_file(format!("Portaject/{name}"), zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    /// Ganzer Ablauf, die Zip kommt aus dem Speicher. Geprüft wird sie wie aus dem Netz.
    fn run(base: &Path, program: &str, zip: &[u8], sha256: &str) -> Result<()> {
        let info = Info::sign("2.7.1", zip.len() as u64, sha256, &key());
        install_with(base, program, &info, &mut |_| {}, &mut |_, _| {}, &|r, dest, p| {
            assert!(r.urls[0].ends_with("/releases/download/v2.7.1/portaject-2.7.1-windows-x64-portable.zip"), "{}", r.urls[0]);
            crate::download::copy_verified(&mut &zip[..], false, Some(zip.len() as u64), r, dest, p)
        })
    }

    const OLD: [(&str, &str); 7] = [
        ("Portaject.exe", "alt"),
        ("Portaject.json", "meins"),
        ("Bin/7zr.exe", "gleich"),
        ("Brave/Brave Portable.exe", "alt"),
        ("Brave/desktop.ini", "mein Symbol"),
        ("Brave/App/brave.exe", "browser"),
        ("Brave/Profile/x", "profil"),
    ];
    const NEW: [(&str, &str); 6] = [
        ("Bin/7zr.exe", "gleich"),
        ("Brave/Brave Portable.exe", "neu"),
        ("Brave/desktop.ini", "neu"),
        ("Portaject.exe", "neu"),
        ("Zen/Zen Portable.exe", "neu"),
        ("Zen/desktop.ini", "x"),
    ];

    #[test]
    fn only_higher_plain_versions_count() {
        assert!(is_newer("2.7.1", "2.6.1") && is_newer("2.10.1", "2.9.9") && is_newer("3.0.0", "2.99.99"));
        for no in ["2.6.1", "2.6.0", "1.9.9", "", "2.7", "2.7.1.1", "2.7.1-beta", "v2.7.1", "2.7.+1", "2.7.1/../x", "99999999.0.0"] {
            assert!(!is_newer(no, "2.6.1"), "{no}");
        }
    }

    #[test]
    fn only_our_signature_counts() {
        let sum = "ab".repeat(32);
        let info = Info::sign("2.7.1", 5, &sum, &key());
        let json = info.to_json();
        assert_eq!(Info::read(json.as_bytes(), &public(&key())).unwrap(), info);
        assert!(Info::read(json.as_bytes(), &public(&SigningKey::from_bytes(&[8; 32]))).is_err(), "fremder Schlüssel");
        for (a, b) in [("2.7.1", "2.7.2"), ("\"size\": 5", "\"size\": 6"), ("abab", "abac"), ("signature", "sig")] {
            assert!(Info::read(json.replacen(a, b, 1).as_bytes(), &public(&key())).is_err(), "{a}");
        }
        for bad in [Info::sign("2.7/../1", 5, &sum, &key()), Info::sign("2.7.1", 5, "abc", &key())] {
            assert!(Info::read(bad.to_json().as_bytes(), &public(&key())).is_err(), "signiert, aber unbrauchbar: {bad:?}");
        }
        assert!(Info::read(b"<html>", &public(&key())).is_err());
    }

    #[test]
    fn built_in_key_is_usable() {
        assert!(VerifyingKey::from_bytes(&unhex(PUBLIC_KEY).unwrap()).is_ok());
    }

    #[test]
    fn replaces_the_package_and_nothing_else() {
        let base = testdir("self_swap");
        put(&base, &OLD);
        let zip = package(&NEW);
        run(&base, "Portaject.exe", &zip, &hex(&Sha256::digest(&zip))).unwrap();
        for f in ["Portaject.exe", "Brave/Brave Portable.exe", "Zen/Zen Portable.exe"] {
            assert_eq!(text(base.join(f)), "neu", "{f}");
        }
        assert_eq!(text(base.join("Portaject.json")), "meins");
        assert_eq!(text(base.join("Brave/desktop.ini")), "mein Symbol");
        assert_eq!((text(base.join("Brave/App/brave.exe")), text(base.join("Brave/Profile/x"))), ("browser".into(), "profil".into()));
        assert!(text(base.join("Zen/desktop.ini")).contains("IconResource=Zen Portable.exe,0"));
        let old = base.join(WORK).join("alt");
        assert_eq!(text(old.join("Portaject.exe")), "alt");
        assert!(!old.join("Bin").exists(), "gleich, also nicht angefasst");
        // Der neue Lauf räumt auf
        assert!(tidy(&base));
        for _ in 0..50 {
            if !base.join(WORK).exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!base.join(WORK).exists());
        assert!(!tidy(&base));
        crate::install::clear_attributes(&base.join("Zen"));
    }

    #[test]
    fn the_running_program_may_have_another_name() {
        let base = testdir("self_name");
        put(&base, &[("Mein Portaject.exe", "alt")]);
        let zip = package(&[("Portaject.exe", "neu")]);
        run(&base, "Mein Portaject.exe", &zip, &hex(&Sha256::digest(&zip))).unwrap();
        assert_eq!(text(base.join("Mein Portaject.exe")), "neu");
        assert!(!base.join("Portaject.exe").exists() && base.join(WORK).join("alt").join("Portaject.exe").is_file());
    }

    #[test]
    fn a_wrong_package_changes_nothing() {
        let base = testdir("self_wrong");
        put(&base, &OLD);
        let zip = package(&NEW);
        assert!(run(&base, "Portaject.exe", &zip, &"00".repeat(32)).is_err(), "Prüfsumme");
        let other = package(&[("Brave/Brave Portable.exe", "neu")]);
        assert!(run(&base, "Portaject.exe", &other, &hex(&Sha256::digest(&other))).unwrap_err().0.contains("Portaject.exe"));
        for (f, old) in OLD {
            assert_eq!(text(base.join(f)), old, "{f}");
        }
        assert!(!base.join(WORK).exists());
    }

    /// Eine Datei lässt sich nicht umbenennen: alles davor kommt zurück.
    #[test]
    fn a_locked_file_rolls_everything_back() {
        let base = testdir("self_locked");
        put(&base, &OLD);
        put(&base, &[("Zen/Zen Portable.exe", "alt")]);
        let zip = package(&NEW);
        let held = OpenOptions::new().read(true).share_mode(1).open(base.join("Zen/Zen Portable.exe")).unwrap();
        let e = run(&base, "Portaject.exe", &zip, &hex(&Sha256::digest(&zip))).unwrap_err();
        assert!(e.0.contains("Zen Portable.exe"), "{}", e.0);
        for (f, old) in OLD {
            assert_eq!(text(base.join(f)), old, "{f}");
        }
        assert!(!base.join(WORK).exists());
        drop(held);
        run(&base, "Portaject.exe", &zip, &hex(&Sha256::digest(&zip))).unwrap();
        assert_eq!(text(base.join("Portaject.exe")), "neu", "danach geht es");
    }

    /// Mittendrin beendet: die Übersicht ist noch die alte und stellt beim Start alles wieder her.
    #[test]
    fn an_interrupted_swap_is_undone() {
        let base = testdir("self_interrupted");
        put(&base, &OLD);
        put(&base, &[("Brave/Brave Portable.exe", "neu")]);
        put(&base.join(WORK), &[("sperre", ""), ("alt/Brave/Brave Portable.exe", "alt"), ("alt/Bin/7zr.exe", "gleich"), ("neu/Portaject/Portaject.exe", "neu")]);
        fs::remove_file(base.join("Bin/7zr.exe")).unwrap();
        assert!(!tidy(&base));
        for (f, old) in OLD {
            assert_eq!(text(base.join(f)), old, "{f}");
        }
        assert!(!base.join(WORK).exists());
    }

    /// Ein alter Einzel-Updater läuft noch, während der neue Stand schon gilt.
    #[test]
    fn a_finished_swap_is_never_undone() {
        let base = testdir("self_finished");
        put(&base, &NEW);
        put(&base.join(WORK), &[("alt/Portaject.exe", "alt"), ("alt/Brave/Brave Portable.exe", "alt"), ("alt/Zen/Zen Portable.exe", "alt")]);
        let old = base.join(WORK).join("alt");
        let held = OpenOptions::new().read(true).share_mode(1).open(old.join("Zen/Zen Portable.exe")).unwrap();
        assert!(!Lock::take(&base).unwrap().clear());
        assert!(old.join("Portaject.exe").is_file() && !old.join("Brave/Brave Portable.exe").exists());
        drop(held);
        assert!(Lock::take(&base).unwrap().clear() && !base.join(WORK).exists());
        for (f, new) in NEW {
            assert_eq!(text(base.join(f)), new, "{f}");
        }
    }

    #[test]
    fn a_second_window_keeps_out() {
        let base = testdir("self_second");
        put(&base, &OLD);
        put(&base.join(WORK), &[("alt/Brave/Brave Portable.exe", "davor")]);
        let held = Lock::take(&base).unwrap();
        assert!(!tidy(&base));
        assert_eq!(text(base.join("Brave/Brave Portable.exe")), "alt", "nichts zurückgeholt");
        let zip = package(&NEW);
        assert!(run(&base, "Portaject.exe", &zip, &hex(&Sha256::digest(&zip))).unwrap_err().0.contains("anderes Fenster"));
        drop(held);
    }

    /// Laufende Programme lassen sich umbenennen, auch in einen anderen Ordner.
    #[test]
    fn running_programs_are_no_obstacle() {
        let base = testdir("self_running");
        put(&base, &OLD);
        let ping = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("PING.EXE");
        fs::copy(ping, base.join("Portaject.exe")).unwrap();
        let mut child = std::process::Command::new(base.join("Portaject.exe")).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let zip = package(&NEW);
        let result = run(&base, "Portaject.exe", &zip, &hex(&Sha256::digest(&zip)));
        let now = text(base.join("Portaject.exe"));
        child.kill().unwrap();
        child.wait().unwrap();
        result.unwrap();
        assert_eq!(now, "neu");
    }

    /// Fragt das echte GitHub, mit und ohne neuere Ausgabe ist beides in Ordnung.
    #[test]
    #[ignore]
    fn live_check() {
        println!("{:?}", check().unwrap());
    }
}
