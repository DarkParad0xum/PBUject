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
    let sum = text.trim();
    if sum.is_empty() {
        return Ok(String::new());
    }
    if sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(sum.to_ascii_lowercase());
    }
    Err(PortableError(t("Die Quelle nennt eine ungültige SHA-256-Prüfsumme.", "The source gives an invalid SHA-256 checksum.").into()))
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
    }
}
