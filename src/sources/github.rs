//! Beide Chromium, Versionsabfrage über die GitHub-Releases.
//!
//! Genommen wird die höchste Versionsnummer, nicht die erste der Liste: deren Reihenfolge stimmt
//! nicht immer. Vorabversionen, Entwürfe und Ausgaben ohne passende Datei zählen nicht.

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

fn release(item: &Value, suffix: &str) -> Option<Release> {
    let flag = |k: &str| item.get(k).and_then(Value::as_bool).unwrap_or(false);
    let version = version(text(item, "tag_name"));
    if flag("prerelease") || flag("draft") || version_key(version).is_empty() {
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
        sha256: super::normalize_sha256(text(asset, "digest").strip_prefix("sha256:").unwrap_or("")).unwrap_or_default(),
        urls: vec![text(asset, "browser_download_url").into()],
        lang: None,
    })
}

/// Liste der Ausgaben oder eine einzelne (`…/releases/latest`).
pub fn newest(data: &Value, suffix: &str) -> Result<Release> {
    let items = data.as_array().map_or(std::slice::from_ref(data), Vec::as_slice);
    items
        .iter()
        .filter_map(|i| release(i, suffix))
        .max_by_key(|r| version_key(&r.build))
        .ok_or_else(|| PortableError(tf("In den Veröffentlichungen fehlt eine Datei mit der Endung '{}'.", "The releases contain no file ending in '{}'.", &[suffix])))
}

pub fn fetch_release(list: &str, suffix: &str) -> Result<Release> {
    newest(&read_json_url(list)?, suffix)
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
        let r = newest(&list, "mini_installer.exe").unwrap();
        assert_eq!((r.build.as_str(), r.display.as_str(), r.size, r.sha256.as_str()), ("159.0.8154.113", "159.0.8154.113", 5, HASH));
        assert_eq!(r.urls, ["https://x/v159.0.8154.113-r1739869"]);
    }

    #[test]
    fn ungoogled_fixture() {
        let v: Value = serde_json::from_slice(include_bytes!("../../tests/fixtures/ungoogled_latest.json")).unwrap();
        let r = newest(&v, "_windows_x64.zip").unwrap();
        assert_eq!(r.build, v["tag_name"].as_str().unwrap(), "Kennung bestehender Installationen");
        assert!(r.sha256.len() == 64 && r.size > 10_000_000 && r.urls[0].ends_with(&r.filename));
        assert_eq!(version("159.0.8154.112-1.1"), "159.0.8154.112-1.1");
    }

    #[test]
    fn ohne_treffer() {
        for bad in [json!([]), json!({}), json!("x"), json!([{"tag_name": "1.0", "assets": null}]), json!({"message": "Not Found"})] {
            assert!(newest(&bad, ".exe").unwrap_err().0.contains("'.exe'"), "{bad}");
        }
        let mut no_hash = item("1.0", "a.exe");
        no_hash["assets"][1]["digest"] = json!("md5:ab");
        assert_eq!(newest(&no_hash, ".exe").unwrap().sha256, "");
    }
}
