//! Waterfox: Die Versionen stehen bei GitHub, dort aber ohne Dateien. Die Pakete liegen beim Hersteller, daneben je eine `.sha512`.

use super::normalize_sha512;
use crate::error::{PortableError, Result};
use crate::net::{get, head, http_status, read_all, read_json_url, Request, USER_AGENT};
use crate::spec::Release;
use crate::version::version_key;
use frameject::i18n::t;
use serde_json::Value;

const TIMEOUT_MS: u32 = 30_000;
/// Der Eintrag bei GitHub kann vor dem Paket erscheinen, dann gilt die Version davor.
const TRIES: usize = 3;

/// Fertige Versionen, neueste zuerst. `G6.0b5` und Vorabversionen zählen nicht.
fn versions(list: &Value) -> Vec<String> {
    let flag = |i: &Value, k: &str| i[k].as_bool().unwrap_or(false);
    let plain = |v: &str| v.split('.').count() > 1 && v.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    let items = list.as_array().map_or(&[][..], Vec::as_slice).iter().filter(|i| !flag(i, "prerelease") && !flag(i, "draft"));
    let mut all: Vec<String> = items.filter_map(|i| i["tag_name"].as_str()).filter(|v| plain(v)).map(String::from).collect();
    all.sort_by_key(|v| std::cmp::Reverse(version_key(v)));
    all.dedup();
    all
}

fn first_word(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or_default()
}

fn missing(e: &PortableError) -> bool {
    matches!(http_status(e), Some(403 | 404))
}

/// Die neueste Version, deren Paket und Prüfsumme schon da sind.
fn first_ready<T>(versions: &[String], mut look: impl FnMut(&str) -> Result<T>) -> Result<T> {
    let mut last = PortableError(t("In der Ausgabenliste steht keine Version.", "The release list contains no version.").into());
    for v in versions.iter().take(TRIES) {
        match look(v) {
            Err(e) if missing(&e) => last = e,
            other => return other,
        }
    }
    Err(last)
}

pub fn fetch_release(list: &str, package: &str) -> Result<Release> {
    let req = Request { user_agent: USER_AGENT, headers: &[], timeout_ms: TIMEOUT_MS };
    first_ready(&versions(&read_json_url(list)?), |v| {
        let url = package.replace("{version}", v);
        let sum = read_all(get(&format!("{url}.sha512"), &req)?)?;
        let checksum = normalize_sha512(first_word(&String::from_utf8_lossy(&sum)))?;
        let size = head(&url, &req)?.content_length.unwrap_or(0);
        Ok(Release { build: v.into(), display: v.into(), filename: format!("Waterfox Setup {v}.exe"), size, checksum, urls: vec![url], lang: None })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finished_versions_newest_first() {
        let tag = |t: &str| json!({"tag_name": t, "prerelease": false});
        let list = json!([tag("6.7.9"), tag("6.7.11"), tag("6.7.10"), {"tag_name": "6.8.1", "prerelease": true}, {"tag_name": "6.8.2", "draft": true}, tag("G6.0.20"), tag("6.8b1"), tag("7"), {}]);
        assert_eq!(versions(&list), ["6.7.11", "6.7.10", "6.7.9"]);
        assert!(versions(&json!({"message": "Not Found"})).is_empty());
    }

    #[test]
    fn waits_for_the_package() {
        let all = ["4.0", "3.0", "2.0", "1.0"].map(String::from);
        let http = |s: &str| PortableError(format!("HTTP {s}"));
        assert_eq!(first_ready(&all, |v| if v == "4.0" { Err(http("404 Not Found")) } else { Ok(v.to_string()) }), Ok("3.0".into()));
        // Kein Netz ist kein Grund, eine ältere Version anzubieten
        assert!(first_ready(&all, |v| if v == "4.0" { Err(http("503")) } else { Ok(()) }).is_err());
        let mut seen = 0;
        assert!(first_ready(&all, |_| -> Result<()> { seen += 1; Err(http("404")) }).is_err());
        assert_eq!(seen, TRIES);
        assert!(first_ready(&[], |_| Ok(())).is_err());
    }
}
