//! Opera, GX und Developer x64, Versionsermittlung über Operas Ausgabeverzeichnis.
//!
//! Bezogen wird etwa aus https://get.geo.opera.com/pub/opera/desktop/ -- dort liegt je
//! freigegebener Version ein Ordner, darin der Installer und eine Datei mit der
//! SHA-256-Prüfsumme. Genommen wird die höchste Versionsnummer.
//!
//! Warum nicht die autoupdate-Schnittstelle? Die beantwortet, wie ihr Name sagt, die
//! Frage "was soll dieser Rechner als nächstes bekommen", und berücksichtigt dabei
//! die gestaffelte Verteilung. Bei einem Wechsel der Hauptversion hinkt sie deshalb
//! hinterher. Belegt am 31.07.2026: sie meldete 133.0.5932.85, während im
//! Verzeichnis bereits 134.0.5954.26 lag. Dasselbe Muster wie bei Edge.
//!
//! Sie bleibt als Ausweichweg erhalten, falls das Verzeichnis nicht erreichbar ist.
//! Ihre Anfrage ist ungewöhnlich verpackt: der Rumpf ist ein Base64-Text der Form
//! "<64 Zeichen Kennung>:<JSON>". Die Kennung wertet der Server offenbar nicht aus,
//! eine Folge von Einsen genügt.
//!
//! Von den beiden angebotenen Dateien wird die Autoupdate-Fassung genommen und nicht
//! die Setup-Fassung: sie enthält die Programmdateien flach, ohne inneres Archiv und
//! ohne Versionsunterordner, was das Entpacken einfach hält. Die Programmdatei ist
//! 'opera.exe'.

use crate::error::{PortableError, Result};
use crate::net::{get, head, post, read_all, Request, USER_AGENT};
use frameject::i18n::{t, tf};
use super::normalize_sha256;
use crate::spec::Release;
use crate::version::version_key;
use base64::Engine;
use serde_json::{json, Value};

/// Der Server erwartet eine 64 Zeichen lange Kennung vor dem JSON, prüft sie aber
/// nicht. Eine feste Folge vermeidet es, eine Gerätekennung zu erzeugen.
const CLIENT_ID: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const VERSION: &str = "{version}";
const TIMEOUT_MS: u32 = 30_000;
const HEAD_TIMEOUT_MS: u32 = 25_000;

/// Liest die Versionsordner (`href="a.b.c.d/"`) aus dem Verzeichnis, ohne Regex.
/// Doppelte fallen weg, die Reihenfolge der ersten Fundstelle bleibt.
pub fn parse_listing(html: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("href=\"") {
        rest = &rest[pos + 6..];
        let Some(end) = rest.find('"') else { break };
        let value = &rest[..end];
        rest = &rest[end..];
        let Some(name) = value.strip_suffix('/') else { continue };
        let parts: Vec<&str> = name.split('.').collect();
        let is_version =
            parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
        if is_version && !out.iter().any(|v| v == name) {
            out.push(name.to_string());
        }
    }
    out
}

fn fetch_text(url: &str) -> Result<String> {
    let req = Request { user_agent: USER_AGENT, headers: &[], timeout_ms: TIMEOUT_MS };
    let data = read_all(get(url, &req)?)?;
    Ok(String::from_utf8_lossy(&data).into_owned())
}

/// Größe der Datei laut Antwortkopf (HEAD, wie im Python-Original).
fn content_length(url: &str) -> Result<u64> {
    let req = Request { user_agent: USER_AGENT, headers: &[], timeout_ms: HEAD_TIMEOUT_MS };
    Ok(head(url, &req)?.content_length.unwrap_or(0))
}

/// Nimmt die höchste Version aus dem Ausgabeverzeichnis.
fn release_from_listing(dir: &str, file: &str) -> Result<Release> {
    let dir = dir.trim_end_matches('/');
    let versions = parse_listing(&fetch_text(&format!("{dir}/"))?);
    let version = versions
        .iter()
        .max_by_key(|v| version_key(v))
        .ok_or_else(|| PortableError(t("Im Ausgabeverzeichnis von Opera wurde keine Version gefunden.", "No version was found in Opera's release directory.").into()))?;

    let filename = file.replace(VERSION, version);
    let url = format!("{dir}/{version}/win/{filename}");

    // Daneben liegt die Prüfsumme. Bewusst anders als im Python-Original ("fehlt sie,
    // wird ohne Kontrolle installiert"): ohne gültigen Hash gilt der Verzeichnispfad
    // als gescheitert, und fetch_release weicht auf die autoupdate-Schnittstelle aus,
    // die den Hash als installer_checksum mitliefert. So bleibt Opera installierbar,
    // aber nie ohne Prüfung, wo die Quelle einen Hash nennt.
    let sha256 = required_sha256(version, fetch_text(&format!("{url}.sha256sum")))?;

    Ok(Release {
        build: version.clone(),
        display: version.clone(),
        filename,
        size: content_length(&url)?,
        checksum: sha256,
        urls: vec![url],
        lang: None,
    })
}

/// Macht aus dem Abruf der sha256sum-Datei einen Pflicht-Hash: Abruffehler,
/// leere Datei und ungültiger Inhalt sind alle ein Fehler.
fn required_sha256(version: &str, fetched: Result<String>) -> Result<String> {
    let missing = || PortableError(tf("Zur Opera-Version {} fehlt die Prüfsumme.", "The checksum for Opera version {} is missing.", &[version]));
    let sha = parse_sha256sum(&fetched.map_err(|_| missing())?)?;
    if sha.is_empty() {
        return Err(missing());
    }
    Ok(sha)
}

/// Erstes Wort der sha256sum-Datei ("<hash> *<datei>"), geprüft.
fn parse_sha256sum(text: &str) -> Result<String> {
    normalize_sha256(text.split_whitespace().next().unwrap_or(""))
}

fn request_body_at(product: &str, timestamp_ms: u128) -> Vec<u8> {
    let payload = json!({
        "country": "DE",
        "http_referrer": "https://www.opera.com/",
        "installer_name": "OperaSetup.exe",
        "product": {"name": product},
        "query": "/opera/stable/windows?utm_tryagain=yes",
        "system": {"platform": {
            "arch": "x86_64",
            "opsys": "Windows",
            "opsys-version": "10",
            "package": "EXE"
        }},
        "timestamp": timestamp_ms.to_string(),
        "uuid": "11111111-1111-1111-1111-111111111111"
    });
    base64::engine::general_purpose::STANDARD
        .encode(format!("{CLIENT_ID}:{payload}"))
        .into_bytes()
}

fn request_body(product: &str) -> Vec<u8> {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    request_body_at(product, ms)
}

/// Liest die Version aus 'Opera_133.0.5932.85_Autoupdate_x64.exe', `file` ist derselbe Name mit `{version}`.
fn version_from_filename<'a>(file: &str, filename: &'a str) -> &'a str {
    let prefix = file.split(VERSION).next().unwrap_or_default();
    let rest = filename.strip_prefix(prefix).unwrap_or(filename);
    rest.split('_').next().unwrap_or("")
}

/// Wertet die Antwort der autoupdate-Schnittstelle aus.
fn parse_autoupdate(data: &Value, file: &str) -> Result<Release> {
    if !data.is_object() {
        return Err(PortableError(t("Antwort von Opera hat ein unerwartetes Format.", "The response from Opera has an unexpected format.").into()));
    }
    let text = |key: &str| data.get(key).and_then(Value::as_str).unwrap_or("");
    let (filename, url) = (text("installer_filename"), text("installer"));
    if filename.is_empty() || url.is_empty() {
        return Err(PortableError(t("Antwort von Opera enthält keine Dateiangaben.", "The response from Opera contains no file details.").into()));
    }
    let version = version_from_filename(file, filename);
    if version.is_empty() {
        return Err(PortableError(tf("Aus '{}' ließ sich keine Version lesen.", "No version could be read from '{}'.", &[&filename])));
    }
    Ok(Release {
        build: version.to_string(),
        display: version.to_string(),
        filename: filename.to_string(),
        size: data.get("installer_size").and_then(Value::as_u64).unwrap_or(0),
        checksum: normalize_sha256(text("installer_checksum"))?,
        urls: vec![url.to_string()],
        lang: None,
    })
}

/// Ausweichweg: fragt Operas autoupdate-Schnittstelle.
fn release_from_autoupdate(api: &str, file: &str, product: &str) -> Result<Release> {
    let req = Request { user_agent: USER_AGENT, headers: &[], timeout_ms: TIMEOUT_MS };
    let fail = |msg: &str| PortableError(tf("Operas Updateschnittstelle ist nicht erreichbar:\n{}", "Opera's update service cannot be reached:\n{}", &[msg]));
    // Python schickt ohne Angabe application/x-www-form-urlencoded.
    let resp = post(api, &request_body(product), "application/x-www-form-urlencoded", &req).map_err(|e| fail(&e.0))?;
    let body = read_all(resp).map_err(|e| fail(&e.0))?;
    let data: Value = serde_json::from_slice(&body).map_err(|e| fail(&e.to_string()))?;
    parse_autoupdate(&data, file)
}

/// Neueste freigegebene Fassung eines Kanals, notfalls die vom Rollout angebotene.
pub fn fetch_release(dir: &str, file: &str, api: &str, product: &str) -> Result<Release> {
    release_from_listing(dir, file).or_else(|_| release_from_autoupdate(api, file, product))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "Opera_{version}_Autoupdate_x64.exe";

    #[test]
    fn opera_listing() {
        let html = "<a href=\"133.0.5932.85/\">..</a><a href=\"134.0.5954.26/\">..</a><a href=\"../\">..</a>\
<a href=\"134.0.5954.26/\">x</a><a href=\"1.2.3/\">x</a><a href=\"a.b.c.d/\">x</a><a href=\"1.2.3.4\">x</a>";
        let v = parse_listing(html);
        assert_eq!(v, ["133.0.5932.85", "134.0.5954.26"]);
        assert!(!v.iter().any(|x| x.contains("..")));
    }

    #[test]
    fn opera_listing_kaputt_ohne_panic() {
        for html in ["", "href=\"", "href=\"1.2.3.4/", "href=\"\u{fc}/\"", "<<<href=\"href=\"9.9.9.9/\""] {
            let _ = parse_listing(html);
        }
        assert_eq!(parse_listing("href=\"href=\"9.9.9.9/\""), Vec::<String>::new());
    }

    #[test]
    fn opera_listing_fixture() {
        let html = include_str!("../../tests/fixtures/opera_listing.html");
        let v = parse_listing(html);
        assert!(v.len() > 100, "{}", v.len());
        let top = v.iter().max_by_key(|x| version_key(x)).unwrap();
        // Zahlenvergleich: 99.0.4788.9 liegt im Verzeichnis zuletzt, ist aber nicht die höchste
        assert!(version_key(top) > version_key("99.0.4788.9"));
        assert!(top.split('.').next().unwrap().parse::<u32>().unwrap() >= 140);
    }

    #[test]
    fn opera_sha256_fixture() {
        let t = include_str!("../../tests/fixtures/opera_sha256.txt");
        let sha = t.split_whitespace().next().unwrap();
        assert_eq!(sha.len(), 64);
        assert!(sha.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn opera_hash_pruefung() {
        let sha = "de158d0cfe5ff8301a426fb2dd866d1d476c92ed9da5af39a387f3d6e1b90ae4";
        assert_eq!(parse_sha256sum(&format!("{sha} *Opera.exe\n")).unwrap(), sha);
        assert!(parse_sha256sum("<html>404</html>").is_err());
        assert!(parse_sha256sum(&sha[..40]).is_err());
        assert_eq!(parse_sha256sum("").unwrap(), "");

        let mut data = json!({"installer": "https://x", "installer_filename": "Opera_1.2.3.4_A.exe"});
        assert_eq!(parse_autoupdate(&data, FILE).unwrap().checksum, "");
        data["installer_checksum"] = json!("");
        assert_eq!(parse_autoupdate(&data, FILE).unwrap().checksum, "");
        data["installer_checksum"] = json!("abc123");
        assert!(parse_autoupdate(&data, FILE).is_err());
        data["installer_checksum"] = json!(sha.to_uppercase());
        assert_eq!(parse_autoupdate(&data, FILE).unwrap().checksum, sha);
    }

    #[test]
    fn opera_hash_ist_pflicht_im_verzeichnispfad() {
        let sha = "de158d0cfe5ff8301a426fb2dd866d1d476c92ed9da5af39a387f3d6e1b90ae4";
        let fehlt = "Zur Opera-Version 1.2.3.4 fehlt die Prüfsumme.";
        assert_eq!(required_sha256("1.2.3.4", Ok(format!("{sha}  x.exe\n"))).unwrap(), sha);
        let e = required_sha256("1.2.3.4", Err(PortableError("HTTP 404".into()))).unwrap_err();
        assert_eq!(e.0, fehlt);
        assert_eq!(required_sha256("1.2.3.4", Ok(String::new())).unwrap_err().0, fehlt);
        assert_eq!(required_sha256("1.2.3.4", Ok("  \n".into())).unwrap_err().0, fehlt);
        assert!(required_sha256("1.2.3.4", Ok("<html>".into())).is_err());
    }

    #[test]
    fn opera_version_aus_dateiname() {
        assert_eq!(version_from_filename(FILE, "Opera_133.0.5932.85_Autoupdate_x64.exe"), "133.0.5932.85");
        assert_eq!(version_from_filename("Opera_GX_{version}_Autoupdate_x64.exe", "Opera_GX_142.0.6098.68_Autoupdate_x64.exe"), "142.0.6098.68");
        assert_eq!(version_from_filename(FILE, "1.2.3.4_x.exe"), "1.2.3.4");
        assert_eq!(version_from_filename(FILE, ""), "");
    }

    #[test]
    fn opera_autoupdate_fixture() {
        let data: Value =
            serde_json::from_slice(include_bytes!("../../tests/fixtures/opera_autoupdate.json")).unwrap();
        let r = parse_autoupdate(&data, FILE).unwrap();
        assert_eq!(r.filename, format!("Opera_{}_Autoupdate_x64.exe", r.build));
        assert_eq!(r.display, r.build);
        assert!(r.size > 1_000_000);
        assert_eq!(r.checksum.len(), 64);
        assert!(r.urls[0].starts_with("https://"));
    }

    #[test]
    fn opera_autoupdate_fehler() {
        assert!(parse_autoupdate(&json!([]), FILE).unwrap_err().0.contains("unerwartetes Format"));
        assert!(parse_autoupdate(&json!({"installer": "x"}), FILE).unwrap_err().0.contains("keine Dateiangaben"));
        let e = parse_autoupdate(&json!({"installer": "x", "installer_filename": "_a.exe"}), FILE).unwrap_err();
        assert!(e.0.contains("keine Version"), "{}", e.0);
    }

    #[test]
    fn opera_anfrage_rumpf() {
        let body = request_body_at("opera_gx", 1_795_084_763_123);
        let raw = base64::engine::general_purpose::STANDARD.decode(&body).unwrap();
        let text = String::from_utf8(raw).unwrap();
        let (id, json_text) = text.split_once(':').unwrap();
        assert_eq!(id.len(), 64);
        assert!(id.chars().all(|c| c == '1'));
        let v: Value = serde_json::from_str(json_text).unwrap();
        assert_eq!(v["timestamp"], "1795084763123");
        assert_eq!(v["system"]["platform"]["opsys-version"], "10");
        assert_eq!(v["product"]["name"], "opera_gx");
    }
}
