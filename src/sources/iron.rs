//! SRWare Iron: immer dieselbe Adresse, ohne Liste und ohne Prüfsumme. Die Abfrage der offiziellen
//! Erweiterung (`iron_updater.php`) nennt nur die Hauptversion.
//!
//! Die genaue Version steht im Paket selbst: das RAR enthält eine Datei `<version>.manifest`, deren Name
//! unverschlüsselt weit vorne liegt. Gelesen wird deshalb nur der Anfang.

use crate::error::{PortableError, Result};
use crate::net::{get, head, Request, USER_AGENT};
use crate::spec::Release;
use frameject::i18n::t;
use std::io::Read;

const TIMEOUT_MS: u32 = 30_000;
const HEAD_BYTES: u64 = 4 * 1024 * 1024;
const MARK: &[u8] = b".manifest";

/// `…Iron/159.0.8350.0.manifest…` wird zu `159.0.8350.0`.
fn version(data: &[u8]) -> Option<String> {
    data.windows(MARK.len()).enumerate().filter(|(_, w)| *w == MARK).find_map(|(end, _)| {
        let start = data[..end].iter().rposition(|b| !(b.is_ascii_digit() || *b == b'.')).map_or(0, |i| i + 1);
        let text = std::str::from_utf8(&data[start..end]).ok()?;
        (text.split('.').count() == 4 && text.split('.').all(|p| !p.is_empty())).then(|| text.to_string())
    })
}

/// Ohne Prüfsumme, dafür verlangt `AppSpec::signer` signierte Programmdateien.
pub fn fetch_release(url: &str) -> Result<Release> {
    let size = head(url, &Request { user_agent: USER_AGENT, headers: &[], timeout_ms: TIMEOUT_MS })?.content_length.unwrap_or(0);
    let range = format!("bytes=0-{}", HEAD_BYTES - 1);
    let start = get(url, &Request { user_agent: USER_AGENT, headers: &[("Range", &range)], timeout_ms: TIMEOUT_MS })?;
    let mut data = Vec::new();
    // Auch wenn der Server den Bereich nicht beachtet, wird nicht mehr gelesen
    start.take(HEAD_BYTES).read_to_end(&mut data)?;
    let version = version(&data).ok_or_else(|| PortableError(t("Im Paket von Iron ist keine Version zu finden.", "No version can be found in the Iron package.").into()))?;
    Ok(Release { build: version.clone(), display: version, filename: "IronPortable64.exe".into(), size, checksum: String::new(), urls: vec![url.into()], lang: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_aus_dem_paketanfang() {
        let v = |s: &[u8]| version(s);
        assert_eq!(v(b"\x00asInvoker.manifest\x02IronPortable64/Iron/159.0.8350.0.manifest\n\x03\x02").as_deref(), Some("159.0.8350.0"));
        assert_eq!(v(b"1.2.3.4.manifest").as_deref(), Some("1.2.3.4"));
        for bad in [&b"x/159.0.manifest"[..], b"x/1..2.3.manifest", b".manifest", b"<html>404</html>", b""] {
            assert_eq!(v(bad), None);
        }
    }
}
