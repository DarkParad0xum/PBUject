//! Firefox und Thunderbird, Versionsabfrage über Mozillas Download-Umleitung.
//!
//! Mozilla nennt keine Version, sondern leitet auf die jeweils aktuelle Datei um.
//! Die Version steht dann im Zielpfad:
//!
//! ```text
//! .../pub/firefox/releases/153.0/win64/de/Firefox Setup 153.0.exe
//! ```
//!
//! Die Prüfsumme liegt nicht in der Umleitung, sondern in einer eigenen Datei
//! SHA256SUMS je Veröffentlichung. Beide Installer enthalten die Programmdateien
//! direkt im Ordner 'core', ein inneres Archiv gibt es nicht.

use frameject::i18n::tf;
use super::normalize_sha256;
use crate::error::{PortableError, Result};
use crate::net::{get, head, http_status, read_all, Request, USER_AGENT};
use crate::spec::Release;

const TIMEOUT_MS: u32 = 30_000;

/// Percent-Dekodierung als UTF-8. Ungültige Folgen bleiben wörtlich stehen,
/// ungültiges UTF-8 wird ersetzt (wie `urllib.parse.unquote` im Original).
pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |b: u8| (b as char).to_digit(16);
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Liest Version und Pfad dahinter aus der Zieladresse der Umleitung, dekodiert:
/// `/releases/<Version>/win64/de/Firefox Setup <Version>.exe`. Der Pfad steht so auch in SHA256SUMS,
/// die Sprache kommt damit aus der Adresse.
pub fn parse_release_url(final_url: &str) -> Option<(String, String)> {
    let (_, after) = final_url.split_once("/releases/")?;
    let (version, path) = after.split_once('/')?;
    let path = percent_decode(path);
    if version.is_empty() || path.is_empty() || path.ends_with('/') {
        return None;
    }
    Some((version.to_string(), path))
}

/// Sprache aus dem Pfad, `win64/pt-BR/...` nennt `pt-BR`.
fn path_language(path: &str) -> Option<String> {
    let code = path.split('/').nth(1)?;
    (path.split('/').count() > 2 && crate::language::valid(code)).then(|| code.into())
}

/// Sucht in SHA256SUMS die Zeile, die auf `path_suffix` endet (ganze Pfadteile),
/// und gibt deren Hash-Spalte zurück.
pub fn find_sum(sums: &str, path_suffix: &str) -> Option<String> {
    for line in sums.lines() {
        // Aufbau: "<Hash><Leerzeichen><Pfad>", der Pfad darf Leerzeichen enthalten.
        let line = line.trim();
        let Some((hash, path)) = line.split_once(char::is_whitespace) else { continue };
        let path = path.trim_start().trim_start_matches('*');
        let matches = path == path_suffix
            || path.strip_suffix(path_suffix).is_some_and(|head| head.ends_with('/'));
        if matches {
            return Some(hash.to_string());
        }
    }
    None
}

/// Macht aus dem Abruf von SHA256SUMS einen Pflicht-Hash.
///
/// Bewusst anders als im Python-Original ("Ohne Pruefsummenliste wird trotzdem
/// installiert"): Mozilla nennt für jede Datei einen Hash, also wird ohne gültigen
/// Hash nichts installiert. Abruffehler, fehlende Zeile und ungültiger Hash sind
/// deshalb alle ein Fehler.
fn required_sha256(version: &str, path: &str, fetched: Result<String>) -> Result<String> {
    let missing = || PortableError(tf("Zur Version {} wurde keine Prüfsumme gefunden.", "No checksum was found for version {}.", &[version]));
    let sums = fetched.map_err(|e| PortableError(format!("{}\n{}", missing().0, e.0)))?;
    let raw = find_sum(&sums, path).ok_or_else(missing)?;
    let sha = normalize_sha256(&raw)?;
    if sha.is_empty() {
        return Err(missing());
    }
    Ok(sha)
}

fn fetch_sums(url: &str, version: &str) -> Result<String> {
    let url = url.replace("{version}", version);
    let req = Request { user_agent: USER_AGENT, headers: &[], timeout_ms: TIMEOUT_MS };
    let data = read_all(get(&url, &req)?)?;
    Ok(String::from_utf8_lossy(&data).into_owned())
}

/// Für eine Sprache, die es nicht gibt, fehlt die Weiterleitung. `asked`: die Sprache stand in der Anfrage.
fn no_answer(e: PortableError, asked: bool, lang: &str) -> PortableError {
    if asked && http_status(&e) == Some(404) {
        return super::no_language(lang);
    }
    PortableError(tf("Mozillas Downloadserver ist nicht erreichbar:\n{}", "Mozilla's download server cannot be reached:\n{}", &[&e.0]))
}

/// Folgt Mozillas Umleitung und liest Version, Größe und Prüfsumme. `lang` kommt an die Stelle des
/// Platzhalters, eine selbst eingetragene Sprache bleibt.
pub fn fetch_release(url: &str, sums: &str, lang: &str) -> Result<Release> {
    let req = Request { user_agent: USER_AGENT, headers: &[], timeout_ms: TIMEOUT_MS };
    let filled = url.replace(super::LANG_SLOT, lang);
    // HEAD genügt für Weiterleitungsziel und Größe, der Installer wird nicht geladen.
    let (final_url, size) = match head(&filled, &req) {
        Ok(resp) => (resp.final_url.clone(), resp.content_length.unwrap_or(0)),
        Err(e) => return Err(no_answer(e, filled != url, lang)),
    };

    let (version, path) = parse_release_url(&final_url).ok_or_else(|| {
        PortableError(tf("Die Versionsnummer ließ sich nicht aus der Downloadadresse lesen:\n{}", "The version number could not be read from the download address:\n{}", &[&final_url]))
    })?;
    let sha256 = required_sha256(&version, &path, fetch_sums(sums, &version))?;
    let filename = path.rsplit('/').next().unwrap_or_default().to_string();

    Ok(Release { build: version.clone(), display: version, filename, size, checksum: sha256, urls: vec![final_url], lang: path_language(&path) })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMS: &str = include_str!("../../tests/fixtures/mozilla_sha256sums.txt");
    const FF_HASH: &str = "251c5670c706d135c7b17f8b3dbe4a0f298a1f4a9d1c6c88692dc0115139f8e9";

    #[test]
    fn parse_firefox_url() {
        assert_eq!(
            parse_release_url("https://download-installer.cdn.mozilla.net/pub/firefox/releases/153.0/win64/de/Firefox%20Setup%20153.0.exe"),
            Some(("153.0".into(), "win64/de/Firefox Setup 153.0.exe".into()))
        );
        assert_eq!(
            parse_release_url("https://x/pub/thunderbird/releases/140.13.0esr/win64/de/Thunderbird%20Setup%20140.13.0esr.exe").unwrap().0,
            "140.13.0esr"
        );
        assert!(parse_release_url("https://x/other").is_none());
    }

    #[test]
    fn missing_language_is_named() {
        let answer = |e: &str, asked| no_answer(PortableError(e.into()), asked, "hi-IN").0;
        assert!(answer("HTTP 404 Not Found", true).contains("(hi-IN)"));
        assert!(answer("HTTP 404 Not Found", false).starts_with("Mozillas Downloadserver"));
        assert!(answer("Zeitlimit nach 40400 ms", true).starts_with("Mozillas Downloadserver"));
    }

    #[test]
    fn language_comes_from_the_path() {
        let (version, path) = parse_release_url("https://x/pub/firefox/releases/162.0.2/win64/pt-BR/Firefox%20Setup%20162.0.2.exe").unwrap();
        assert_eq!((version.as_str(), path_language(&path).as_deref()), ("162.0.2", Some("pt-BR")));
        assert_eq!(path_language("win64/Firefox Setup.exe"), None);
        assert_eq!(path_language("win64/../x.exe"), None);
    }

    #[test]
    fn parse_url_grenzfaelle() {
        assert!(parse_release_url("https://x/releases//win64/de/a.exe").is_none());
        assert!(parse_release_url("https://x/releases/1.0").is_none());
        assert!(parse_release_url("https://x/releases/1.0/win64/de/").is_none());
        assert_eq!(parse_release_url("https://x/releases/1.0/a/B%C3%A4.exe").unwrap().1, "a/Bä.exe");
    }

    #[test]
    fn prozent_dekodierung() {
        assert_eq!(percent_decode("a%20b"), "a b");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz%4"), "%zz%4");
        assert_eq!(percent_decode("%41"), "A");
        assert_eq!(percent_decode("%FF"), "\u{FFFD}");
    }

    #[test]
    fn find_sum_in_fixture() {
        assert_eq!(find_sum(SUMS, "win64/de/Firefox Setup 160.0.1.exe").as_deref(), Some(FF_HASH));
        assert!(find_sum(SUMS, "win64/de/Firefox Setup 999.0.exe").is_none());
        // Teilpfade zählen nicht: "Setup 160.0.1.exe" allein ist kein ganzer Pfadteil.
        assert!(find_sum(SUMS, "Setup 160.0.1.exe").is_none());
        // Die Zeile aus update/win64/de/ trifft nur mit ihrem vollen Dateinamen.
        assert!(find_sum(SUMS, "win64/de/firefox-158.0.1-160.0.1.partial.mar").is_some());
    }

    #[test]
    fn pflicht_hash() {
        let ok = required_sha256("160.0.1", "win64/de/Firefox Setup 160.0.1.exe", Ok(SUMS.into()));
        assert_eq!(ok.unwrap(), FF_HASH);

        let msg = "Zur Version 160.0.1 wurde keine Prüfsumme gefunden.";
        let no_net = required_sha256("160.0.1", "x.exe", Err(PortableError("HTTP 404".into())));
        assert_eq!(no_net.unwrap_err().0, format!("{msg}\nHTTP 404"));
        let no_line = required_sha256("160.0.1", "Unbekannt.exe", Ok(SUMS.into()));
        assert_eq!(no_line.unwrap_err().0, msg);
        let bad = required_sha256("160.0.1", "win64/de/a.exe", Ok("nichthex  win64/de/a.exe\n".into()));
        assert!(bad.is_err());
        let upper = format!("{}  win64/de/a.exe\n", FF_HASH.to_uppercase());
        assert_eq!(required_sha256("1", "win64/de/a.exe", Ok(upper)).unwrap(), FF_HASH);
    }
}
