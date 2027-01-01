//! LibreWolf: Ausgaben eines Forgejo-Servers, aufgebaut wie bei GitHub. Größe und Prüfsumme stehen dort
//! nicht, neben jeder Datei liegt aber eine `.sha256sum`.

use super::{github, normalize_sha256};
use crate::error::Result;
use crate::net::{get, head, read_all, read_json_url, Request, USER_AGENT};
use crate::spec::Release;

const TIMEOUT_MS: u32 = 30_000;

/// Nur der Hash oder `<hash> *<datei>`.
fn first_word(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or_default()
}

pub fn fetch_release(list: &str, suffix: &str) -> Result<Release> {
    let mut release = github::newest(&read_json_url(list)?, suffix, false)?;
    let req = Request { user_agent: USER_AGENT, headers: &[], timeout_ms: TIMEOUT_MS };
    let url = &release.urls[0];
    release.size = head(url, &req)?.content_length.unwrap_or(0);
    let sum = read_all(get(&format!("{url}.sha256sum"), &req)?)?;
    release.checksum = normalize_sha256(first_word(&String::from_utf8_lossy(&sum)))?;
    Ok(release)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn richtige_datei_und_pruefsumme() {
        let asset = |n: &str| json!({"name": n, "size": 0, "browser_download_url": format!("https://dl/{n}")});
        let list = json!([{"tag_name": "162.0.1-1", "prerelease": false, "draft": false, "assets": [
            asset("librewolf-162.0.1-1-windows-arm64-package.zip"),
            asset("librewolf-162.0.1-1-windows-x86_64-package.zip.sha256sum"),
            asset("librewolf-162.0.1-1-windows-x86_64-portable.zip"),
            asset("librewolf-162.0.1-1-windows-x86_64-package.zip")]}]);
        let r = github::newest(&list, "-windows-x86_64-package.zip", false).unwrap();
        assert_eq!((r.build.as_str(), r.urls[0].as_str()), ("162.0.1-1", "https://dl/librewolf-162.0.1-1-windows-x86_64-package.zip"));
        assert_eq!((first_word("ab12\n"), first_word("ab12 *x.zip"), first_word("")), ("ab12", "ab12", ""));
    }
}
