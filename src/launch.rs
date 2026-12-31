//! Start der Anwendung und Einstiegspunkt der Launcher.

use crate::config::build_command;
use crate::error::{PortableError, Result};
use crate::language;
use crate::spec::AppSpec;
use crate::sys::{message_box, MbKind};
use frameject::i18n::tf;
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

/// Entfernt ein führendes `\\?\` (bei Netzpfaden `\\?\UNC\`), das `canonicalize` liefert.
fn strip_verbatim(path: &Path) -> PathBuf {
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    let prefix: Vec<u16> = r"\\?\".encode_utf16().collect();
    let unc: Vec<u16> = r"\\?\UNC\".encode_utf16().collect();
    if wide.starts_with(&unc) {
        let mut out: Vec<u16> = r"\\".encode_utf16().collect();
        out.extend_from_slice(&wide[unc.len()..]);
        return PathBuf::from(OsString::from_wide(&out));
    }
    if wide.starts_with(&prefix) {
        return PathBuf::from(OsString::from_wide(&wide[prefix.len()..]));
    }
    path.to_path_buf()
}

/// Ordner der laufenden exe.
pub fn app_root() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let exe = std::fs::canonicalize(&exe).map(|p| strip_verbatim(&p)).unwrap_or(exe);
    exe.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
}

/// Startet die Anwendung losgelöst vom eigenen Prozess.
pub fn launch(spec: &AppSpec, root: &Path, passthrough: &[OsString]) -> Result<()> {
    let command = build_command(spec, root, passthrough)?;
    // Misslingt das, etwa auf einem schreibgeschützten Stick, startet der Browser in seiner bisherigen Sprache
    let _ = language::write_policy(spec, root);
    Command::new(&command[0])
        .args(&command[1..])
        .current_dir(root)
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .map(|_| ())
        .map_err(|e| PortableError(tf("{} konnte nicht gestartet werden:\n{}", "{} could not be started:\n{}", &[spec.app_name, &e.to_string()])))
}

/// Einstiegspunkt der Launcher-Programme. Rückgabe ist der Exit-Code.
pub fn launcher_main(spec: &AppSpec) -> i32 {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let root = app_root();
    language::apply(&language::settings_file(&root, true));
    match launch(spec, &root, &args) {
        Ok(()) => 0,
        Err(e) => {
            message_box(spec.app_name, &e.0, MbKind::Error);
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbatim_praefix_wird_entfernt() {
        assert_eq!(strip_verbatim(Path::new(r"\\?\D:\Browser Für Alle")), PathBuf::from(r"D:\Browser Für Alle"));
        assert_eq!(strip_verbatim(Path::new(r"\\?\UNC\srv\share\x")), PathBuf::from(r"\\srv\share\x"));
        assert_eq!(strip_verbatim(Path::new(r"D:\x")), PathBuf::from(r"D:\x"));
    }

    #[test]
    fn app_root_ist_ein_vorhandener_ordner_ohne_praefix() {
        let root = app_root();
        assert!(root.is_dir());
        assert!(!root.to_string_lossy().starts_with(r"\\?\"));
    }
}
