//! Versionsquellen der Anwendungen.

pub mod brave;
pub mod chrome;
pub mod edge;
mod fields;
pub mod github;
pub mod iron;
pub mod librewolf;
pub mod mozilla;
pub mod nightly;
pub mod omaha;
pub mod opera;
pub mod vivaldi;
pub mod waterfox;

pub use fields::*;

use crate::error::{PortableError, Result};
use frameject::i18n::{t, tf};

/// Prüft eine von der Quelle gelieferte SHA-256-Prüfsumme.
///
/// Leer bleibt leer (die Quelle nennt keinen Hash). Sonst müssen es genau
/// 64 Hexzeichen sein, das Ergebnis ist kleingeschrieben. Alles andere wäre
/// ein Hash, den der Downloader nie bestätigen könnte, oder Müll wie eine
/// HTML-Fehlerseite, und darf nicht stillschweigend als "kein Hash" gelten.
pub fn normalize_sha256(text: &str) -> Result<String> {
    normalize(text, 64).ok_or_else(|| PortableError(t("Die Quelle nennt eine ungültige SHA-256-Prüfsumme.", "The source gives an invalid SHA-256 checksum.").into()))
}

/// Dasselbe für SHA-512.
pub fn normalize_sha512(text: &str) -> Result<String> {
    normalize(text, 128).ok_or_else(|| PortableError(t("Die Quelle nennt eine ungültige SHA-512-Prüfsumme.", "The source gives an invalid SHA-512 checksum.").into()))
}

fn normalize(text: &str, digits: usize) -> Option<String> {
    let sum = text.trim();
    if sum.is_empty() {
        return Some(String::new());
    }
    (sum.len() == digits && sum.bytes().all(|b| b.is_ascii_hexdigit())).then(|| sum.to_ascii_lowercase())
}

/// Der Hersteller bietet diese Ausgabe nicht in der gewünschten Sprache an.
fn no_language(code: &str) -> PortableError {
    PortableError(tf("Diese Ausgabe gibt es nicht in der Sprache {}.", "This edition is not available in {}.", &[&crate::language::name(code)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_normalisieren() {
        assert_eq!(normalize_sha256("").unwrap(), "");
        assert_eq!(normalize_sha256("  \r\n").unwrap(), "");
        let upper = "DE158D0CFE5FF8301A426FB2DD866D1D476C92ED9DA5AF39A387F3D6E1B90AE4";
        assert_eq!(normalize_sha256(&format!(" {upper}\n")).unwrap(), upper.to_lowercase());
        assert!(normalize_sha256(&upper[..63]).is_err());
        assert!(normalize_sha256(&format!("{upper}0")).is_err());
        assert!(normalize_sha256(&"g".repeat(64)).is_err());
        assert!(normalize_sha256("<html><body>403 Forbidden</body></html>").is_err());
        assert!(normalize_sha256(&format!("{upper} *datei.exe")).is_err());
        assert_eq!(normalize_sha512(&upper.repeat(2)).unwrap().len(), 128);
        assert!(normalize_sha512(upper).is_err() && normalize_sha256(&upper.repeat(2)).is_err(), "nie das eine für das andere");
    }
}
