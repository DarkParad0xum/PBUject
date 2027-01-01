//! Beide Chromium, Zen und Floorp, Versionsabfrage über die GitHub-Releases.
//!
//! Genommen wird die höchste Versionsnummer, nicht die erste der Liste: deren Reihenfolge stimmt
//! nicht immer. Entwürfe und Ausgaben ohne passende Datei zählen nie, Vorabversionen nur auf Wunsch.

use crate::error::{PortableError, Result};
use crate::net::read_json_url;
use crate::spec::Release;
use crate::version::version_key;
use frameject::i18n::tf;
use serde_json::Value;

/// Fehlend oder null wird leer.
fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// `v159.0.8154.113-r1739869` wird zu `159.0.8154.113`, `159.0.8154.112-1.1` bleibt.
fn version(tag: &str) -> &str {
    let tag = tag.trim();
    let tag = tag.strip_prefix('v').unwrap_or(tag);
    match tag.rsplit_once("-r") {
        Some((version, revision)) if !revision.is_empty() && revision.bytes().all(|b| b.is_ascii_digit()) => version,
        _ => tag,
    }
}

fn release(item: &Value, suffix: &str, previews: bool) -> Option<Release> {
    let flag = |k: &str| item.get(k).and_then(Value::as_bool).unwrap_or(false);
    let version = version(text(item, "tag_name"));
    if flag("prerelease") && !previews || flag("draft") || version_key(version).is_empty() {
        return None;
    }
    let assets = item.get("assets").and_then(Value::as_array)?;
    let asset = assets.iter().find(|a| text(a, "name").ends_with(suffix) && !text(a, "browser_download_url").is_empty())?;
    Some(Release {
        build: version.into(),
        display: version.into(),
        filename: text(asset, "name").into(),
        size: asset.get("size").and_then(Value::as_u64).unwrap_or(0),
        // GitHub liefert den Hash als "sha256:<hex>". Ein kaputter gilt als fehlend, dann wird nichts installiert.
        checksum: super::normalize_sha256(text(asset, "digest").strip_prefix("sha256:").unwrap_or("")).unwrap_or_default(),
        urls: vec![text(asset, "browser_download_url").into()],
        lang: None,
    })
}

/// Liste der Ausgaben oder eine einzelne (`…/releases/latest`).
pub fn newest(data: &Value, suffix: &str, previews: bool) -> Result<Release> {
    let items = data.as_array().map_or(std::slice::from_ref(data), Vec::as_slice);
    items
        .iter()
        .filter_map(|i| release(i, suffix, previews))
        .max_by_key(|r| version_key(&r.build))
        .ok_or_else(|| PortableError(tf("In den Veröffentlichungen fehlt eine Datei mit der Endung '{}'.", "The releases contain no file ending in '{}'.", &[suffix])))
}

/// Ein festes Release, dessen Datei ständig ausgetauscht wird, wie Zens Twilight. Die Version steht nur im Titel und bleibt lange
/// gleich, die Kennung beginnt deshalb mit dem Zeitpunkt der Datei. Der entscheidet allein, auch bei `1.29t` gegen `1.29.1t`.
fn rolling(item: &Value, suffix: &str) -> Option<Release> {
    let version = text(item, "name").split_whitespace().find(|w| w.contains('.') && w.starts_with(|c: char| c.is_ascii_digit()))?;
    let mut plain = item.clone();
    plain["tag_name"] = version.into();
    let found = release(&plain, suffix, true)?;
    let assets = item.get("assets")?.as_array()?;
    let changed = text(assets.iter().find(|a| text(a, "name") == found.filename)?, "updated_at");
    // 2026-12-30T00:16:13Z
    let digits: String = changed.chars().filter(char::is_ascii_digit).collect();
    let day = (digits.len() == 14).then(|| format!("{}.{}. {}:{}", &digits[6..8], &digits[4..6], &digits[8..10], &digits[10..12]))?;
    Some(Release { build: format!("{digits}-{version}"), display: format!("{version} ({day})"), ..found })
}

pub fn fetch_rolling(address: &str, suffix: &str) -> Result<Release> {
    rolling(&read_json_url(address)?, suffix)
        .ok_or_else(|| PortableError(tf("In den Veröffentlichungen fehlt eine Datei mit der Endung '{}'.", "The releases contain no file ending in '{}'.", &[suffix])))
}

pub fn fetch_release(list: &str, suffix: &str, previews: bool) -> Result<Release> {
    newest(&read_json_url(list)?, suffix, previews)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HASH: &str = "5bfbcf41450645a5927d6851c17bfaa730d259a5c190670df11359a9d14bfd9a";

    fn item(tag: &str, file: &str) -> Value {
        json!({"tag_name": tag, "assets": [{"name": "chrome.7z", "browser_download_url": "https://x/7z"},
            {"name": file, "browser_download_url": format!("https://x/{tag}"), "size": 5, "digest": format!("sha256:{HASH}")}]})
    }

    #[test]
    fn hoechste_version_statt_erster() {
        let mut pre = item("v160.0.1.1-r1", "mini_installer.exe");
        pre["prerelease"] = json!(true);
        let list = json!([
            item("v159.0.8154.59-r1739869", "mini_installer.exe"),
            pre,
            item("v161.0.1.1-r1", "anders.zip"),
            item("v159.0.8154.113-r1739869", "mini_installer.exe"),
            item("v159.0.8154.108-r1739869", "mini_installer.exe"),
        ]);
        let r = newest(&list, "mini_installer.exe", false).unwrap();
        assert_eq!((r.build.as_str(), r.display.as_str(), r.size, r.checksum.as_str()), ("159.0.8154.113", "159.0.8154.113", 5, HASH));
        assert_eq!(r.urls, ["https://x/v159.0.8154.113-r1739869"]);
    }

    #[test]
    fn ungoogled_fixture() {
        let v: Value = serde_json::from_slice(include_bytes!("../../tests/fixtures/ungoogled_latest.json")).unwrap();
        let r = newest(&v, "_windows_x64.zip", false).unwrap();
        assert_eq!(r.build, v["tag_name"].as_str().unwrap(), "Kennung bestehender Installationen");
        assert!(r.checksum.len() == 64 && r.size > 10_000_000 && r.urls[0].ends_with(&r.filename));
        assert_eq!(version("159.0.8154.112-1.1"), "159.0.8154.112-1.1");
    }

    /// Floorp führt beides in einer Liste, auseinander hält sie nur der Dateiname.
    #[test]
    fn floorp_and_its_preview() {
        let file = |kind: &str| format!("floorp-{kind}windows-x86_64.installer.exe");
        let preview = |tag: &str| {
            let mut i = item(tag, &file("daylight-"));
            i["prerelease"] = json!(true);
            i
        };
        let list = json!([preview("v12.21.6-daylight.2"), item("v12.21.6", &file("")), preview("v12.21.6-daylight.1"), item("v12.21.5", &file(""))]);
        assert_eq!(newest(&list, &file(""), false).unwrap().build, "12.21.6");
        assert_eq!(newest(&list, &file("daylight-"), true).unwrap().display, "12.21.6-daylight.2");
        assert!(newest(&list, &file("daylight-"), false).is_err());
        use crate::version::{compare_versions, Verdict};
        assert_eq!(compare_versions("12.21.6-daylight.1", "12.21.6-daylight.2"), Verdict::Older);
        assert_eq!(compare_versions("12.21.6-daylight.9", "12.22.0-daylight.1"), Verdict::Older);
    }

    #[test]
    fn twilight_by_the_time_of_the_file() {
        let asset = |name: &str, time: &str| json!({"name": name, "browser_download_url": format!("https://x/{name}"), "size": 5, "digest": format!("sha256:{HASH}"), "updated_at": time});
        let item = |title: &str, time: &str| json!({"tag_name": "twilight-1", "name": title, "prerelease": true, "assets": [asset("zen.installer-arm64.exe", "2027-01-01T00:00:00Z"), asset("zen.installer.exe", time)]});
        let r = rolling(&item("Twilight build - 1.29t (2026-12-29 at 22:03:36)", "2026-12-30T00:16:13Z"), "zen.installer.exe").unwrap();
        assert_eq!((r.build.as_str(), r.display.as_str(), r.checksum.as_str()), ("20261230001613-1.29t", "1.29t (30.12. 00:16)", HASH));
        assert!(r.urls[0].ends_with("/zen.installer.exe"));
        use crate::version::{compare_versions, Verdict};
        for later in ["1.29t", "1.29.1t", "1.30t"] {
            let next = rolling(&item(&format!("Twilight build - {later} (x)"), "2026-12-31T00:16:13Z"), "zen.installer.exe").unwrap();
            assert_eq!((compare_versions(&r.build, &next.build), compare_versions(&next.build, &r.build)), (Verdict::Older, Verdict::Newer), "{later}");
        }
        assert_eq!(compare_versions(&r.build, &r.build), Verdict::Same);
        for (title, time) in [("Twilight build", "2026-12-30T00:16:13Z"), ("Twilight build - 1.29t", "gestern")] {
            assert_eq!(rolling(&item(title, time), "zen.installer.exe"), None, "{title}");
        }
    }

    #[test]
    fn ohne_treffer() {
        for bad in [json!([]), json!({}), json!("x"), json!([{"tag_name": "1.0", "assets": null}]), json!({"message": "Not Found"})] {
            assert!(newest(&bad, ".exe", false).unwrap_err().0.contains("'.exe'"), "{bad}");
        }
        let mut no_hash = item("1.0", "a.exe");
        no_hash["assets"][1]["digest"] = json!("md5:ab");
        assert_eq!(newest(&no_hash, ".exe", false).unwrap().checksum, "");
    }
}
