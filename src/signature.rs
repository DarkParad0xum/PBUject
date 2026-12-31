//! Digitale Signatur von Programmdateien. Ersetzt die Prüfsumme, wo ein Hersteller keine nennt.

use crate::error::{PortableError, Result};
use crate::extract::walk_files;
use crate::sys::wide;
use frameject::i18n::tf;
use std::path::Path;
use windows_sys::Win32::Security::Cryptography::{CertGetNameStringW, CERT_NAME_SIMPLE_DISPLAY_TYPE};
use windows_sys::Win32::Security::WinTrust::{
    WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2,
    WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
};

/// Beigelegte Teile von Windows, etwa `d3dcompiler_47.dll`
const MICROSOFT: &str = "Microsoft Corporation";

/// Name des Unterzeichners, `None` ohne gültige Signatur.
pub fn signer(path: &Path) -> Option<String> {
    let name = wide(&path.to_string_lossy());
    // SAFETY: reine C-Strukturen, null ist für jedes Feld gültig
    let mut file: WINTRUST_FILE_INFO = unsafe { std::mem::zeroed() };
    file.cbStruct = std::mem::size_of::<WINTRUST_FILE_INFO>() as u32;
    file.pcwszFilePath = name.as_ptr();
    let mut data: WINTRUST_DATA = unsafe { std::mem::zeroed() };
    data.cbStruct = std::mem::size_of::<WINTRUST_DATA>() as u32;
    data.dwUIChoice = WTD_UI_NONE;
    data.fdwRevocationChecks = WTD_REVOKE_NONE;
    data.dwUnionChoice = WTD_CHOICE_FILE;
    data.Anonymous = WINTRUST_DATA_0 { pFile: &mut file };
    data.dwStateAction = WTD_STATEACTION_VERIFY;
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let window = -1isize as _; // INVALID_HANDLE_VALUE: ohne Fenster
    // SAFETY: `file`, `name` und `data` leben bis nach dem Schließen, die Zeiger aus dem Zustand nur bis dahin
    unsafe {
        let valid = WinVerifyTrust(window, &mut action, (&mut data as *mut WINTRUST_DATA).cast()) == 0;
        let found = valid.then(|| signer_of_state(data.hWVTStateData)).flatten();
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(window, &mut action, (&mut data as *mut WINTRUST_DATA).cast());
        found
    }
}

/// # Safety
/// `state` stammt aus einem erfolgreichen `WinVerifyTrust` und ist noch nicht geschlossen.
unsafe fn signer_of_state(state: windows_sys::Win32::Foundation::HANDLE) -> Option<String> {
    let provider = WTHelperProvDataFromStateData(state);
    if provider.is_null() {
        return None;
    }
    let signer = WTHelperGetProvSignerFromChain(provider, 0, 0, 0);
    if signer.is_null() {
        return None;
    }
    let cert = WTHelperGetProvCertFromChain(signer, 0);
    if cert.is_null() || (*cert).pCert.is_null() {
        return None;
    }
    let mut buf = [0u16; 256];
    let len = CertGetNameStringW((*cert).pCert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, std::ptr::null(), buf.as_mut_ptr(), buf.len() as u32) as usize;
    (len > 1).then(|| String::from_utf16_lossy(&buf[..len - 1]))
}

/// Der Installer selbst muss von `expected` unterschrieben sein. Das deckt alles darin ab, auch Datendateien.
pub fn check_file(path: &Path, expected: &str) -> Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match signer(path) {
        Some(n) if n == expected => Ok(()),
        found => Err(refused(&name, found, expected)),
    }
}

fn refused(name: &str, found: Option<String>, expected: &str) -> PortableError {
    PortableError(match found {
        None => tf("'{}' hat keine gültige digitale Signatur.\nEs wurde nichts installiert.", "'{}' has no valid digital signature.\nNothing was installed.", &[name]),
        Some(n) => tf("'{}' ist von '{}' signiert statt von '{}'.\nEs wurde nichts installiert.", "'{}' is signed by '{}' instead of '{}'.\nNothing was installed.", &[name, &n, expected]),
    })
}

/// Jede exe und dll unter `dir` muss von `expected` oder Microsoft unterschrieben sein.
pub fn check_all(dir: &Path, expected: &str) -> Result<()> {
    let is_program = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("dll"));
    let programs: Vec<_> = walk_files(dir).into_iter().filter(|p| is_program(p)).collect();
    let mut own = false;
    for path in &programs {
        let found = signer(path);
        own |= found.as_deref() == Some(expected);
        if !found.as_deref().is_some_and(|n| n == expected || n == MICROSOFT) {
            let name = path.strip_prefix(dir).unwrap_or(path).display();
            let name = name.to_string();
            return Err(refused(&name, found, expected));
        }
    }
    if !own {
        return Err(PortableError(tf("Im Paket ist nichts von '{}' signiert.\nEs wurde nichts installiert.", "Nothing in the package is signed by '{}'.\nNothing was installed.", &[expected])));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;

    /// Teil von Windows mit eingebetteter Signatur, die meisten stehen nur im Katalog
    fn signed() -> std::path::PathBuf {
        let root = std::env::var("SystemRoot").unwrap();
        [r"explorer.exe", r"System32\ntdll.dll", r"System32\kernel32.dll", r"System32\d3dcompiler_47.dll"]
            .iter()
            .map(|n| Path::new(&root).join(n))
            .find(|p| signer(p).is_some())
            .expect("keine signierte Datei gefunden")
    }

    #[test]
    fn nur_der_erwartete_unterzeichner() {
        let dir = testdir("signatur");
        let source = signed();
        let name = signer(&source).unwrap();
        assert!(name.starts_with("Microsoft"), "{name}");
        std::fs::copy(&source, dir.join("a.exe")).unwrap();
        std::fs::write(dir.join("daten.pak"), "ohne Signatur").unwrap();
        assert_eq!(check_all(&dir, &name), Ok(()));
        assert_eq!(check_file(&dir.join("a.exe"), &name), Ok(()));
        assert!(check_file(&dir.join("a.exe"), "Jemand anders").unwrap_err().0.contains("Jemand anders"));
        assert!(check_file(&dir.join("daten.pak"), &name).unwrap_err().0.contains("keine gültige"));
        let err = check_all(&dir, "Jemand anders").unwrap_err().0;
        assert!(err.contains("Jemand anders") && err.contains("nichts installiert"), "{err}");

        // Ein verändertes Byte, eine Datei ohne Signatur, auch im Unterordner und groß geschrieben
        let mut bytes = std::fs::read(&source).unwrap();
        let middle = bytes.len() / 3;
        bytes[middle] ^= 1;
        std::fs::write(dir.join("a.exe"), bytes).unwrap();
        assert!(check_all(&dir, &name).unwrap_err().0.contains("'a.exe' hat keine gültige"));
        std::fs::copy(&source, dir.join("a.exe")).unwrap();
        std::fs::create_dir(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub").join("B.DLL"), "MZ").unwrap();
        assert!(check_all(&dir, &name).unwrap_err().0.contains("B.DLL"));
    }

    #[test]
    fn leeres_paket_zaehlt_nicht() {
        assert!(check_all(&testdir("signatur_leer"), "x").is_err());
    }
}
