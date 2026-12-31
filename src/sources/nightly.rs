//! Firefox Nightly und Thunderbird Daily, direkt aus Mozillas Verzeichnis.
//!
//! Die Weiterleitung unter download.mozilla.org liefert Daily nur auf Englisch, alle Sprachen
//! liegen in den `-l10n`-Verzeichnissen. Dort steht je Datei eine `.checksums` daneben.
//!
//! Die Versionsnummer (`164.0a1`) bleibt wochenlang gleich, gebaut wird täglich. Zur Kennung gehört
//! deshalb der Zeitpunkt, zu dem der Installer hochgeladen wurde.

use frameject::i18n::tf;
use super::mozilla::percent_decode;
use super::normalize_sha256;
use crate::error::{PortableError, Result};
use crate::net::{get, head, read_all, Request, USER_AGENT};
use crate::spec::Release;
use crate::version::version_key;

const TIMEOUT_MS: u32 = 30_000;
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

fn suffix(lang: &str) -> String {
    format!(".{lang}.win64.installer.exe")
}

/// Dateiname und Version des neuesten x64-Installers in dieser Sprache.
fn newest_installer(html: &str, lang: &str) -> Option<(String, String)> {
    let suffix = suffix(lang);
    html.split("href=\"")
        .skip(1)
        .filter_map(|part| part.split('"').next())
        .map(|link| percent_decode(link.rsplit('/').next().unwrap_or_default()))
        .filter_map(|name| {
            let version = name.strip_suffix(&suffix)?.split_once('-')?.1.to_string();
            (!version_key(&version).is_empty()).then_some((name, version))
        })
        .max_by_key(|(_, version)| version_key(version))
}

/// `Sat, 26 Dec 2026 00:29:58 GMT` wird zu (`20261226002958`, `26.12. 00:29`). Mit Uhrzeit, denn
/// an manchen Tagen erscheinen zwei.
fn stamp(last_modified: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = last_modified.split_whitespace().collect();
    let [_, day, month, year, time, "GMT"] = parts[..] else { return None };
    let month = MONTHS.iter().position(|m| *m == month)? + 1;
    let day: u32 = day.parse().ok()?;
    let time = time.replace(':', "");
    let digits = |s: &str, n| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    (digits(year, 4) && digits(&time, 6)).then(|| (format!("{year}{month:02}{day:02}{time}"), format!("{day:02}.{month:02}. {}:{}", &time[..2], &time[2..4])))
}

/// Zeilen der Form `<hash> <algorithmus> <größe> <datei>`.
fn find_sha256(checksums: &str, filename: &str) -> Result<String> {
    let hit = checksums.lines().find_map(|l| {
        let parts: Vec<&str> = l.split_whitespace().collect();
        match parts[..] {
            [hash, "sha256", _, file] if file == filename => Some(hash),
            _ => None,
        }
    });
    normalize_sha256(hit.unwrap_or_default())
}

fn build(filename: String, version: &str, last_modified: &str, size: u64, checksums: &str, url: String) -> Result<Release> {
    let (id, day) = stamp(last_modified).ok_or_else(|| PortableError(tf("Zu {} fehlt das Datum.", "The date for {} is missing.", &[&filename])))?;
    let sha256 = find_sha256(checksums, &filename)?;
    Ok(Release { build: format!("{version}-{id}"), display: format!("{version} ({day})"), filename, size, checksum: sha256, urls: vec![url], lang: None })
}

pub fn fetch_release(dir: &str, lang: &str) -> Result<Release> {
    let req = Request { user_agent: USER_AGENT, headers: &[], timeout_ms: TIMEOUT_MS };
    let text = |url: &str| -> Result<String> { Ok(String::from_utf8_lossy(&read_all(get(url, &req)?)?).into_owned()) };
    let dir = dir.trim_end_matches('/');
    let html = text(&format!("{dir}/"))?;
    let (filename, version) = newest_installer(&html, lang).ok_or_else(|| {
        // Der Rest des Verzeichnisses stimmt, nur diese Sprache fehlt
        if newest_installer(&html, "en-US").is_some() { super::no_language(lang) } else { PortableError(tf("Im Verzeichnis liegt kein Installer mit der Endung {}.", "The directory contains no installer ending in {}.", &[&suffix(lang)])) }
    })?;
    let url = format!("{dir}/{filename}");
    let info = head(&url, &req)?;
    let checksums = text(&format!("{}.checksums", url.trim_end_matches(".installer.exe")))?;
    build(filename, &version, info.last_modified.as_deref().unwrap_or_default(), info.content_length.unwrap_or(0), &checksums, url).map(|r| Release { lang: Some(lang.into()), ..r })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::version::{compare_versions, Verdict};

    const HASH: &str = "21f5e5dbd05037a48413fe2981dc8cfd707eb34c9ae62650d0df0b2819422c31";
    const NAME: &str = "firefox-164.0a1.de.win64.installer.exe";

    #[test]
    fn neuester_installer() {
        let dir = "/pub/firefox/nightly/latest-mozilla-central-l10n/";
        let html: String = [
            "firefox-164.0a1.de.win64-aarch64.installer.exe",
            "firefox-163.0a1.de.win64.installer.exe",
            NAME,
            "firefox-165.0a1.en-US.win64.installer.exe",
            "firefox-164.0a1.de.win64.checksums",
        ]
        .iter()
        .map(|n| format!("<a href=\"{dir}{n}\">{n}</a>"))
        .collect();
        assert_eq!(newest_installer(&html, "de"), Some((NAME.into(), "164.0a1".into())));
        assert_eq!(newest_installer(&html, "en-US").unwrap().1, "165.0a1");
        assert_eq!(newest_installer(&html, "fr"), None);
        for bad in ["", "<html>404</html>", "href=\"", "<a href=\"/x/firefox.de.win64.installer.exe\">"] {
            assert_eq!(newest_installer(bad, "de"), None, "{bad}");
        }
    }

    #[test]
    fn kennung_mit_datum() {
        let sums = format!("aa sha512 9 {NAME}\n{HASH} sha256 99694968 {NAME}\nbb sha256 1 anders.exe\n");
        let release = |date: &str| build(NAME.into(), "164.0a1", date, 5, &sums, "https://x".into());
        let r = release("Sat, 26 Dec 2026 00:29:58 GMT").unwrap();
        assert_eq!((r.build.as_str(), r.display.as_str(), r.checksum.as_str()), ("164.0a1-20261226002958", "164.0a1 (26.12. 00:29)", HASH));
        let next = release("Sun, 27 Dec 2026 00:12:01 GMT").unwrap();
        assert_eq!(compare_versions(&r.build, &next.build), Verdict::Older);
        assert_eq!(compare_versions(&next.build, "165.0a1-20260101000000"), Verdict::Older);
        for bad in ["", "26.12.2026", "Sat, 26 Foo 2026 00:29:58 GMT", "Sat, 26 Dec 2026 0:29 GMT"] {
            assert!(release(bad).is_err(), "{bad}");
        }
        let none = build(NAME.into(), "1.0a1", "Sat, 26 Dec 2026 00:29:58 GMT", 5, "<html>", "https://x".into()).unwrap();
        assert_eq!(none.checksum, "", "Source::fetch lehnt das ab");
    }
}
