//! Microsoft Edge x64, Versionsabfrage über zwei Microsoft-Schnittstellen.
//!
//! Die Version kommt aus der Unternehmensliste unter edgeupdates.microsoft.com, die
//! Downloadadresse und die Prüfsumme aus der CDP-Schnittstelle.
//!
//! Warum nicht alles aus der CDP-Schnittstelle? Deren Aufruf
//! 'versions/latest?action=select' beantwortet die Frage "was soll dieser Rechner
//! jetzt bekommen" und berücksichtigt dabei die gestaffelte Verteilung. Bei einem
//! Versionswechsel liefert er deshalb noch wochenlang die alte Ausgabe, obwohl die
//! neue längst freigegeben ist. Belegt am 31.07.2026: 'latest' meldete
//! 150.0.4078.105, während Stable bereits auf 151.0.4129.59 stand, und diese 151
//! ließ sich unter demselben Kanalnamen problemlos herunterladen.
//!
//! Die Unternehmensliste nennt dagegen alle freigegebenen Ausgaben. Wichtig dabei:
//! **nach höchster Versionsnummer auswählen, nicht nach Datum.** Microsoft
//! veröffentlicht Nachträge für die alte Hauptversion auch noch nach dem Wechsel,
//! am 31.07.2026 kam 150.0.4078.110 vierundzwanzig Minuten nach 151.0.4129.59.
//!
//! Canary steht nicht in dieser Liste, dort gilt immer 'latest'.
//!
//! Die Dateiliste einer Version enthält überwiegend Delta-Pakete für Updates von
//! einer bestimmten Vorversion; gebraucht wird das Vollpaket, das man daran erkennt,
//! dass im Dateinamen keine zweite Versionsnummer steht.
//!
//! Die Prüfsumme liefert Microsoft als Base64 und nicht als Hexadezimalwert.

use crate::error::{PortableError, Result};
use crate::net::{get, post, read_all, Request, USER_AGENT};
use frameject::i18n::{t, tf};
use super::normalize_sha256;
use crate::spec::Release;
use crate::version::version_key;
use base64::Engine;
use serde_json::Value;

const EDGE_USER_AGENT: &str = "Microsoft Edge Update/1.3.129.35;winhttp";
const PLATFORM: &str = "Windows";
const ARCHITECTURE: &str = "x64";
const TIMEOUT_MS: u32 = 30_000;

fn version_url(api: &str, name: &str) -> String {
    format!("{api}/contents/Browser/namespaces/Default/names/{name}/versions/latest?action=select")
}

fn files_url(api: &str, name: &str, version: &str) -> String {
    format!(
        "{api}/internal/contents/Browser/namespaces/Default/names/{name}\
/versions/{version}/files?action=GenerateDownloadInfo&foregroundPriority=true"
    )
}

fn post_json(url: &str, body: &[u8]) -> Result<Value> {
    let headers = [("Accept", "application/json")];
    let req = Request { user_agent: EDGE_USER_AGENT, headers: &headers, timeout_ms: TIMEOUT_MS };
    let fail = |msg: &str| PortableError(tf("Die Edge-Updateschnittstelle ist nicht erreichbar:\n{}", "The Edge update service cannot be reached:\n{}", &[msg]));
    let resp = post(url, body, "application/json", &req).map_err(|e| fail(&e.0))?;
    let data = read_all(resp).map_err(|e| fail(&e.0))?;
    serde_json::from_slice(&data).map_err(|e| fail(&e.to_string()))
}

fn get_json(url: &str) -> Result<Value> {
    let req = Request { user_agent: USER_AGENT, headers: &[], timeout_ms: TIMEOUT_MS };
    let data = read_all(get(url, &req)?)?;
    serde_json::from_slice(&data).map_err(|e| PortableError(e.to_string()))
}

/// Höchste freigegebene Version eines Kanals aus Microsofts Unternehmensliste.
///
/// Bewusst nach Versionsnummer sortiert und nicht nach Veröffentlichungsdatum,
/// Nachträge für die vorige Hauptversion erscheinen auch danach noch.
pub fn pick_version(enterprise: &Value, product: &str) -> Result<String> {
    let products = enterprise.as_array().map(Vec::as_slice).unwrap_or_default();
    products
        .iter()
        .filter(|p| p.get("Product").and_then(Value::as_str) == Some(product))
        .filter_map(|p| p.get("Releases").and_then(Value::as_array))
        .flatten()
        .filter(|r| {
            r.get("Platform").and_then(Value::as_str) == Some(PLATFORM)
                && r.get("Architecture").and_then(Value::as_str) == Some(ARCHITECTURE)
        })
        .filter_map(|r| r.get("ProductVersion").and_then(Value::as_str))
        .filter(|v| !v.is_empty())
        .max_by_key(|v| version_key(v))
        .map(str::to_string)
        .ok_or_else(|| PortableError(tf("Die Edge-Unternehmensliste nennt keine Ausgabe für {}.", "The Edge enterprise list has no release for {}.", &[product])))
}

/// Ausweichweg und Weg für Canary: die Version, die die CDP-Schnittstelle gerade anbietet.
fn rollout_version(api: &str, name: &str) -> Result<String> {
    let selected = post_json(&version_url(api, name), br#"{"targetingAttributes":{"Updater":"MicrosoftEdgeUpdate"}}"#)?;
    let entry = match selected.as_array() {
        Some(list) if !list.is_empty() => &list[0],
        _ => &selected,
    };
    let version = entry
        .get("ContentId")
        .and_then(|c| c.get("Version"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if version.is_empty() {
        return Err(PortableError(t("Die Edge-Updateschnittstelle nennt keine Version.", "The Edge update service gives no version.").into()));
    }
    Ok(version.to_string())
}

/// Rechnet die Base64-Prüfsumme von Microsoft in Hexadezimal um.
///
/// Fehlt der Wert, ist das kein Fehler (leer). Ein vorhandener, aber kaputter
/// oder nicht 32 Byte langer Wert ist dagegen ein Fehler, damit nie ohne Prüfung
/// installiert wird, obwohl die Quelle einen Hash nennt.
fn decode_sha256(value: &str) -> Result<String> {
    if value.trim().is_empty() {
        return Ok(String::new());
    }
    let invalid = || PortableError(t("Die Edge-Updateschnittstelle nennt eine ungültige SHA-256-Prüfsumme.", "The Edge update service gives an invalid SHA-256 checksum.").into());
    let raw = base64::engine::general_purpose::STANDARD.decode(value.trim()).map_err(|_| invalid())?;
    if raw.len() != 32 {
        return Err(invalid());
    }
    let hex: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    normalize_sha256(&hex).map_err(|_| invalid())
}

/// Sucht das Vollpaket zur Version in der Dateiliste der CDP-Schnittstelle.
pub fn pick_full_package(files: &Value, version: &str) -> Result<Release> {
    let list = match files.as_array() {
        Some(l) if !l.is_empty() => l,
        _ => return Err(PortableError(tf("Für Edge {} wurde keine Datei angeboten.", "No file was offered for Edge {}.", &[version]))),
    };

    // Vollpaket heißt MicrosoftEdge_X64_<version>.exe, Delta-Pakete tragen
    // zusätzlich die Vorversion im Namen.
    let wanted = format!("microsoftedge_x64_{version}.exe").to_lowercase();
    let text = |item: &Value, key: &str| item.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let full = list
        .iter()
        .find(|item| text(item, "FileId").to_lowercase() == wanted)
        .ok_or_else(|| {
            PortableError(tf(
                "Für Edge {} wurde kein Vollpaket gefunden,\nnur {} Aktualisierungspakete.",
                "No full package was found for Edge {},\nonly {} update packages.",
                &[version, &list.len().to_string()],
            ))
        })?;

    let url = text(full, "Url");
    if url.is_empty() {
        return Err(PortableError(t("Die Edge-Updateschnittstelle nennt keine Download-Adresse.", "The Edge update service gives no download address.").into()));
    }
    // Microsoft liefert die Adresse unverschlüsselt; https zuerst versuchen.
    let urls = match url.strip_prefix("http://") {
        Some(rest) => vec![format!("https://{rest}"), url.clone()],
        None => vec![url],
    };

    let file_id = text(full, "FileId");
    let sha256 = decode_sha256(
        full.get("Hashes").and_then(|h| h.get("Sha256")).and_then(Value::as_str).unwrap_or(""),
    )?;
    Ok(Release {
        build: version.to_string(),
        display: version.to_string(),
        filename: if file_id.is_empty() { format!("MicrosoftEdge_X64_{version}.exe") } else { file_id },
        size: full.get("SizeInBytes").and_then(Value::as_u64).unwrap_or(0),
        checksum: sha256,
        urls,
        lang: None,
    })
}

/// Ermittelt Version und Vollpaket der aktuellen Ausgabe eines Kanals. Ohne `list` gilt die Rollout-Version.
pub fn fetch_release(api: &str, name: &str, list: &str, product: &str) -> Result<Release> {
    let api = api.trim_end_matches('/');
    // Ist die Unternehmensliste nicht erreichbar, lieber die möglicherweise
    // ältere Rollout-Version als gar keine.
    let listed = (!list.is_empty()).then(|| get_json(list).and_then(|d| pick_version(&d, product)).ok()).flatten();
    let version = match listed {
        Some(v) => v,
        None => rollout_version(api, name)?,
    };
    let files = post_json(&files_url(api, name, &version), b"{}")?;
    pick_full_package(&files, &version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture(bytes: &[u8]) -> Value {
        serde_json::from_slice(bytes).unwrap()
    }

    #[test]
    fn edge_picks_highest_number_not_date() {
        let data = json!([
            {"Product": "Beta", "Releases": [
                {"Platform": "Windows", "Architecture": "x64", "ProductVersion": "999.0.1.1"}]},
            {"Product": "Stable", "Releases": [
                {"Platform": "Windows", "Architecture": "x64", "ProductVersion": "150.0.4078.110",
                 "PublishedTime": "2026-07-31T10:24:00"},
                {"Platform": "Windows", "Architecture": "x64", "ProductVersion": "151.0.4129.59",
                 "PublishedTime": "2026-07-31T10:00:00"},
                {"Platform": "Windows", "Architecture": "x86", "ProductVersion": "152.0.1.1"},
                {"Platform": "Linux", "Architecture": "x64", "ProductVersion": "153.0.1.1"}]}
        ]);
        assert_eq!(pick_version(&data, "Stable").unwrap(), "151.0.4129.59");
        assert_eq!(pick_version(&data, "Beta").unwrap(), "999.0.1.1");
    }

    #[test]
    fn edge_pick_version_ohne_treffer() {
        for data in [json!([]), json!({}), json!("x"), json!([{"Product": "Stable"}])] {
            assert_eq!(
                pick_version(&data, "Stable").unwrap_err().0,
                "Die Edge-Unternehmensliste nennt keine Ausgabe für Stable."
            );
        }
    }

    #[test]
    fn edge_full_package_and_base64() {
        let files = json!([
            {"Url": "http://x/delta.exe", "FileId": "MicrosoftEdge_X64_151.0.4129.59_150.0.4078.105.exe",
             "SizeInBytes": 5, "Hashes": {"Sha256": "AAAA"}},
            {"Url": "http://x/y.exe", "FileId": "MicrosoftEdge_X64_151.0.4129.59.exe",
             "SizeInBytes": 123, "Hashes": {"Sha256": "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="}}
        ]);
        let r = pick_full_package(&files, "151.0.4129.59").unwrap();
        assert_eq!(r.filename, "MicrosoftEdge_X64_151.0.4129.59.exe");
        assert_eq!(r.checksum, "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f");
        assert_eq!(r.size, 123);
        assert_eq!(r.build, "151.0.4129.59");
        assert_eq!(r.urls, ["https://x/y.exe", "http://x/y.exe"]);
    }

    #[test]
    fn edge_https_bleibt_einzeln_und_fehler() {
        let files = json!([{"Url": "https://x/y.exe", "FileId": "microsoftedge_x64_1.2.3.4.exe"}]);
        let r = pick_full_package(&files, "1.2.3.4").unwrap();
        assert_eq!(r.urls, ["https://x/y.exe"]);
        assert_eq!(r.checksum, "");
        assert_eq!(r.filename, "microsoftedge_x64_1.2.3.4.exe");

        let e = pick_full_package(&files, "9.9.9.9").unwrap_err().0;
        assert_eq!(e, "Für Edge 9.9.9.9 wurde kein Vollpaket gefunden,\nnur 1 Aktualisierungspakete.");
        assert!(pick_full_package(&json!([]), "1").unwrap_err().0.contains("keine Datei"));
        assert!(pick_full_package(&json!({}), "1").is_err());
        let no_url = json!([{"FileId": "MicrosoftEdge_X64_1.exe"}]);
        assert!(pick_full_package(&no_url, "1").unwrap_err().0.contains("Download-Adresse"));
    }

    #[test]
    fn edge_hash_pruefung() {
        assert!(decode_sha256("kein base64!").is_err());
        assert!(decode_sha256("AAEC").is_err());
        assert_eq!(decode_sha256("").unwrap(), "");
        let ok = decode_sha256("AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=").unwrap();
        assert_eq!(ok.len(), 64);

        let kaputt = json!([{"Url": "https://x/y.exe", "FileId": "MicrosoftEdge_X64_1.exe",
                             "Hashes": {"Sha256": "AAEC"}}]);
        let e = pick_full_package(&kaputt, "1").unwrap_err();
        assert_eq!(e.0, "Die Edge-Updateschnittstelle nennt eine ungültige SHA-256-Prüfsumme.");
        let ohne = json!([{"Url": "https://x/y.exe", "FileId": "MicrosoftEdge_X64_1.exe"}]);
        assert_eq!(pick_full_package(&ohne, "1").unwrap().checksum, "");
        let leer = json!([{"Url": "https://x/y.exe", "FileId": "MicrosoftEdge_X64_1.exe",
                           "Hashes": {"Sha256": ""}}]);
        assert_eq!(pick_full_package(&leer, "1").unwrap().checksum, "");
    }

    #[test]
    fn edge_fixture() {
        let enterprise = fixture(include_bytes!("../../tests/fixtures/edge_enterprise.json"));
        let files = fixture(include_bytes!("../../tests/fixtures/edge_files.json"));
        let version = pick_version(&enterprise, "Stable").unwrap();
        let r = pick_full_package(&files, &version).unwrap();
        assert_eq!(r.build, version);
        assert_eq!(r.checksum.len(), 64);
        assert!(r.checksum.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(r.urls[0].starts_with("https://"));
        assert!(r.size > 0);
    }
}
