//! Entpacken (7-Zip, ZIP) und Suchen der Programmdatei, entspricht dem Abschnitt
//! "Entpacken" in `portable_core.py`.

use crate::download::Progress;
use crate::error::{PortableError, Result};
use frameject::i18n::{t, tf};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows_sys::Win32::Globalization::{MultiByteToWideChar, CP_OEMCP};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Sucht 7-Zip: erst mitgeliefert, dann im System. Neben dem Anwendungsordner
/// wird auch die Ebene darüber durchsucht (zentrales `Browser\Bin`).
pub fn find_7zip(root: &Path) -> Option<PathBuf> {
    let parent = root.parent().unwrap_or(root);
    let candidates = [
        root.join("Bin").join("7zr.exe"),
        root.join("Bin").join("7z.exe"),
        root.join("7zr.exe"),
        root.join("7z.exe"),
        parent.join("Bin").join("7zr.exe"),
        parent.join("Bin").join("7z.exe"),
        PathBuf::from(r"C:\Program Files\7-Zip\7z.exe"),
        PathBuf::from(r"C:\Program Files (x86)\7-Zip\7z.exe"),
    ];
    if let Some(found) = candidates.into_iter().find(|c| c.is_file()) {
        return Some(found);
    }
    let path = std::env::var_os("PATH")?;
    for name in ["7z", "7zr"] {
        for dir in std::env::split_paths(&path) {
            let exe = dir.join(format!("{name}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

/// Konsolenausgabe in der OEM-Codepage nach String, ungültige Zeichen werden ersetzt.
fn decode_oem(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let Ok(len) = i32::try_from(bytes.len()) else {
        return String::from_utf8_lossy(bytes).into_owned();
    };
    unsafe {
        let needed = MultiByteToWideChar(CP_OEMCP, 0, bytes.as_ptr(), len, std::ptr::null_mut(), 0);
        if needed <= 0 {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        let mut wide = vec![0u16; needed as usize];
        let written =
            MultiByteToWideChar(CP_OEMCP, 0, bytes.as_ptr(), len, wide.as_mut_ptr(), needed);
        wide.truncate(written.max(0) as usize);
        String::from_utf16_lossy(&wide)
    }
}

/// Die letzten `n` Zeichen, ohne Leerraum an den Rändern.
fn last_chars(text: &str, n: usize) -> String {
    let trimmed = text.trim();
    let count = trimmed.chars().count();
    trimmed.chars().skip(count.saturating_sub(n)).collect()
}

fn file_name_lossy(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn extract_7zip(seven_zip: &Path, archive: &Path, dest: &Path) -> Result<()> {
    let mut out_arg = OsString::from("-o");
    out_arg.push(dest);
    let output = Command::new(seven_zip)
        .arg("x")
        .arg(archive)
        .arg(out_arg)
        .arg("-y")
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| PortableError(tf("7-Zip konnte nicht gestartet werden:\n{}", "7-Zip could not be started:\n{}", &[&e.to_string()])))?;
    if !output.status.success() {
        let stderr = decode_oem(&output.stderr);
        let shown = if stderr.trim().is_empty() { decode_oem(&output.stdout) } else { stderr };
        return Err(PortableError(tf(
            "7-Zip konnte '{}' nicht entpacken:\n{}",
            "7-Zip could not unpack '{}':\n{}",
            &[&file_name_lossy(archive), &last_chars(&shown, 600)],
        )));
    }
    Ok(())
}

/// Entpackt ein ZIP ohne 7-Zip. Nur über `enclosed_name()`, Einträge die aus dem
/// Zielordner hinauszeigen (Zip-Slip) werden übersprungen.
pub fn extract_zip(archive: &Path, dest: &Path, on_progress: Option<Progress>) -> Result<()> {
    let name = file_name_lossy(archive);
    let fail = |e: &dyn std::fmt::Display| {
        PortableError(tf("'{}' konnte nicht entpackt werden:\n{}", "'{}' could not be unpacked:\n{}", &[&name, &e.to_string()]))
    };
    let file = fs::File::open(archive).map_err(|e| fail(&e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| fail(&e))?;
    let mut total = 0u64;
    for i in 0..zip.len() {
        total += zip.by_index_raw(i).map_err(|e| fail(&e))?.size();
    }
    let total = total.max(1);
    let mut done = 0u64;
    let mut on_progress = on_progress;
    fs::create_dir_all(dest).map_err(|e| fail(&e))?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| fail(&e))?;
        let size = entry.size();
        if let Some(rel) = entry.enclosed_name() {
            let out = dest.join(rel);
            if entry.is_dir() {
                fs::create_dir_all(&out).map_err(|e| fail(&e))?;
            } else {
                if let Some(parent) = out.parent() {
                    fs::create_dir_all(parent).map_err(|e| fail(&e))?;
                }
                let mut target = fs::File::create(&out).map_err(|e| fail(&e))?;
                io::copy(&mut entry, &mut target).map_err(|e| fail(&e))?;
            }
        }
        done += size;
        if let Some(cb) = on_progress.as_mut() {
            cb(done, total);
        }
    }
    Ok(())
}

/// Kopiert das RAR aus einer selbstentpackenden exe, ohne sie auszuführen.
fn cut_rar(exe: &Path, rar: &Path) -> io::Result<()> {
    const MARK: &[u8] = b"Rar!\x1a\x07";
    /// Der Entpacker davor ist wenige hundert KB groß
    const LIMIT: u64 = 8 * 1024 * 1024;
    let mut file = fs::File::open(exe)?;
    let mut head = Vec::new();
    file.by_ref().take(LIMIT).read_to_end(&mut head)?;
    let start = head.windows(MARK.len()).position(|w| w == MARK).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, t("kein RAR enthalten", "contains no RAR")))?;
    file.seek(SeekFrom::Start(start as u64))?;
    io::copy(&mut file, &mut fs::File::create(rar)?).map(|_| ())
}

/// Entpackt ein selbstentpackendes RAR mit dem `tar.exe` von Windows, 7zr kann kein RAR.
pub fn extract_rar(exe: &Path, dest: &Path) -> Result<()> {
    let fail = |e: String| PortableError(tf("'{}' konnte nicht entpackt werden:\n{}", "'{}' could not be unpacked:\n{}", &[&file_name_lossy(exe), &e]));
    fs::create_dir_all(dest).map_err(|e| fail(e.to_string()))?;
    let rar = dest.with_extension("rar");
    cut_rar(exe, &rar).map_err(|e| fail(e.to_string()))?;
    let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from).join("System32");
    // Nur der Dateiname, damit Umlaute im Pfad nicht durch die Konsole müssen
    let output = Command::new(system.join("tar.exe"))
        .args(["-xf"])
        .arg(Path::new("..").join(rar.file_name().unwrap_or_default()))
        .current_dir(dest)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| fail(tf("tar.exe von Windows fehlt oder startet nicht: {}", "tar.exe of Windows is missing or does not start: {}", &[&e.to_string()])))?;
    let _ = fs::remove_file(&rar);
    if !output.status.success() {
        return Err(fail(last_chars(&decode_oem(&output.stderr), 600)));
    }
    // Müll nach der Kennung hält tar für ein leeres Archiv
    if walk_files(dest).is_empty() {
        return Err(fail(t("Es ist nichts darin.", "It is empty.").into()));
    }
    Ok(())
}

/// Alle Dateien unter `stage` (rekursiv), Lesefehler werden übersprungen.
pub(crate) fn walk_files(stage: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![stage.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => pending.push(path),
                Ok(_) => files.push(path),
                Err(_) => {}
            }
        }
    }
    files.sort();
    files
}

/// Sucht den Ordner, der die Programmdatei enthält (Groß-/Kleinschreibung egal).
pub fn locate_exe_dir(stage: &Path, exe_name: &str) -> Option<PathBuf> {
    let wanted = exe_name.to_lowercase();
    // Flachste Ebene zuerst (wie os.walk von oben nach unten), dann nach Pfad.
    let mut hits: Vec<PathBuf> = walk_files(stage)
        .into_iter()
        .filter(|f| file_name_lossy(f).to_lowercase() == wanted)
        .collect();
    hits.sort_by_key(|f| (f.components().count(), f.clone()));
    hits.into_iter().next().and_then(|f| f.parent().map(Path::to_path_buf))
}

/// Wie `locate_exe_dir`, meldet aber einen Fehler samt Fundlage.
pub fn find_dir_with_exe(stage: &Path, exe_name: &str) -> Result<PathBuf> {
    if let Some(found) = locate_exe_dir(stage, exe_name) {
        return Ok(found);
    }
    let mut entries: Vec<String> = fs::read_dir(stage)
        .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    entries.sort();
    entries.truncate(12);
    let hint = if entries.is_empty() {
        String::new()
    } else {
        tf("\n\nGefunden wurde stattdessen:\n  {}", "\n\nFound instead:\n  {}", &[&entries.join("\n  ")])
    };
    Err(PortableError(tf("Im entpackten Archiv wurde '{}' nicht gefunden.{}", "'{}' was not found in the unpacked archive.{}", &[exe_name, &hint])))
}

/// Findet das innere Archiv eines selbstentpackenden Installers (sortiert, erstes).
pub fn find_inner_archive(stage: &Path, suffix: &str) -> Result<PathBuf> {
    let suffix = suffix.to_lowercase();
    walk_files(stage)
        .into_iter()
        .find(|f| file_name_lossy(f).to_lowercase().ends_with(&suffix))
        .ok_or_else(|| {
            PortableError(tf("Im Installer wurde kein inneres Archiv ({}) gefunden.", "No inner archive ({}) was found in the installer.", &[&suffix]))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;
    use std::io::Write;

    fn seven_zr() -> PathBuf {
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), r"\res\bin\7zr.exe"))
    }

    #[test]
    fn rar_is_cut_out_of_the_exe() {
        let dir = testdir("extract_rar");
        let (exe, rar) = (dir.join("a.exe"), dir.join("a.rar"));
        fs::write(&exe, b"MZ Entpacker Rar!\x1a\x07\x01\x00 Inhalt Rar!\x1a\x07").unwrap();
        cut_rar(&exe, &rar).unwrap();
        assert_eq!(fs::read(&rar).unwrap(), b"Rar!\x1a\x07\x01\x00 Inhalt Rar!\x1a\x07");
        fs::write(&exe, b"MZ ohne Archiv").unwrap();
        assert!(extract_rar(&exe, &dir.join("stage")).unwrap_err().0.contains("kein RAR enthalten"));
        fs::write(&exe, b"MZ Rar!\x1a\x07\x01\x00 kaputt").unwrap();
        assert!(extract_rar(&exe, &dir.join("stage")).unwrap_err().0.contains("'a.exe' konnte nicht entpackt werden"));
        assert!(!dir.join("stage.rar").exists());
    }

    #[test]
    fn locate_and_inner_archive() {
        let stage = testdir("extract_locate");
        fs::create_dir_all(stage.join("x")).unwrap();
        fs::create_dir_all(stage.join("y")).unwrap();
        fs::write(stage.join("x").join("Chrome.7z"), b"1").unwrap();
        fs::write(stage.join("y").join("BRAVE.EXE"), b"2").unwrap();
        assert_eq!(locate_exe_dir(&stage, "brave.exe"), Some(stage.join("y")));
        assert_eq!(locate_exe_dir(&stage, "fehlt.exe"), None);
        assert_eq!(find_inner_archive(&stage, ".7z").unwrap(), stage.join("x").join("Chrome.7z"));
        assert!(find_inner_archive(&stage, ".cab").is_err());
        let err = find_dir_with_exe(&stage, "fehlt.exe").unwrap_err().0;
        assert!(err.contains("'fehlt.exe' nicht gefunden") && err.contains("\n  x\n  y"), "{err}");
    }

    #[test]
    fn shallowest_exe_wins_over_sorted_subfolder() {
        let stage = testdir("extract_shallow");
        fs::create_dir_all(stage.join("a")).unwrap();
        fs::write(stage.join("a").join("x.exe"), b"1").unwrap();
        fs::write(stage.join("x.exe"), b"2").unwrap();
        assert_eq!(locate_exe_dir(&stage, "x.exe"), Some(stage.clone()));
    }

    #[test]
    fn zip_extract_with_progress_and_slip_guard() {
        let dir = testdir("extract_zip");
        let archive = dir.join("t.zip");
        {
            let mut w = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            w.start_file("a/b.txt", opts).unwrap();
            w.write_all(b"hallo welt").unwrap();
            w.start_file("../evil.txt", opts).unwrap();
            w.write_all(b"boese").unwrap();
            w.finish().unwrap();
        }
        let dest = dir.join("out");
        let mut calls: Vec<(u64, u64)> = Vec::new();
        let mut cb = |d: u64, t: u64| calls.push((d, t));
        extract_zip(&archive, &dest, Some(&mut cb)).unwrap();
        assert_eq!(fs::read(dest.join("a").join("b.txt")).unwrap(), b"hallo welt");
        assert!(!dir.join("evil.txt").exists());
        assert!(!dest.join("evil.txt").exists());
        assert_eq!(calls.last(), Some(&(15, 15)));
        let bad = dir.join("kaputt.zip");
        fs::write(&bad, b"kein zip").unwrap();
        let err = extract_zip(&bad, &dir.join("o2"), None).unwrap_err().0;
        assert!(err.starts_with("'kaputt.zip' konnte nicht entpackt werden:"), "{err}");
    }

    #[test]
    fn seven_zip_roundtrip_with_spaces() {
        assert!(seven_zr().is_file(), "7zr.exe fehlt unter res\\bin");
        let base = testdir("extract_7z");
        let src = base.join("Ordner Für Test");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("datei.txt"), "Inhalt äöü").unwrap();
        let archive = src.join("paket.7z");
        let st = Command::new(seven_zr())
            .arg("a")
            .arg(&archive)
            .arg(src.join("datei.txt"))
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(st.success());
        let dest = base.join("Ziel Ä");
        extract_7zip(&seven_zr(), &archive, &dest).unwrap();
        assert_eq!(fs::read_to_string(dest.join("datei.txt")).unwrap(), "Inhalt äöü");
        let bad = base.join("kaputt.7z");
        fs::write(&bad, b"kein archiv").unwrap();
        let err = extract_7zip(&seven_zr(), &bad, &base.join("o")).unwrap_err().0;
        assert!(err.starts_with("7-Zip konnte 'kaputt.7z' nicht entpacken:"), "{err}");
        let err = extract_7zip(&base.join("gibtsnicht.exe"), &bad, &base.join("o")).unwrap_err().0;
        assert!(err.starts_with("7-Zip konnte nicht gestartet werden:"), "{err}");
    }

    #[test]
    fn find_7zip_prefers_bin_next_to_root() {
        let root = testdir("extract_find7z");
        fs::create_dir_all(root.join("Bin")).unwrap();
        fs::write(root.join("Bin").join("7z.exe"), b"").unwrap();
        assert_eq!(find_7zip(&root), Some(root.join("Bin").join("7z.exe")));
        fs::write(root.join("Bin").join("7zr.exe"), b"").unwrap();
        assert_eq!(find_7zip(&root), Some(root.join("Bin").join("7zr.exe")));
    }
}
