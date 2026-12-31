//! Vivaldi: die Liste, nach der sich der Browser selbst aktualisiert. Sie nennt Version und Paket, aber keine Prüfsumme.
//! Auf der Archivseite gibt es welche, dort fehlt jedoch die aktuelle Version. Geprüft wird deshalb die Signatur des
//! Installers, siehe `AppSpec::signer`.

use crate::error::{PortableError, Result};
use crate::net::{get, head, read_all, Request, USER_AGENT};
use crate::spec::Release;
use crate::version::version_key;
use frameject::i18n::t;

const TIMEOUT_MS: u32 = 30_000;

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    tag.split_once(&format!(" {name}=\""))?.1.split('"').next()
}

/// Version und Adresse des vollen Pakets. Einträge mit `deltaFrom` sind nur Unterschiede zu einer älteren Version.
fn newest(xml: &str) -> Option<(&str, &str)> {
    let tags = xml.split("<enclosure").skip(1).filter_map(|rest| rest.split('>').next());
    let full = tags.filter(|tag| attribute(tag, "sparkle:deltaFrom").is_none());
    let found = full.filter_map(|tag| Some((attribute(tag, "sparkle:version")?, attribute(tag, "url")?)));
    found.filter(|(version, url)| !version_key(version).is_empty() && url.starts_with("https://") && url.ends_with(".exe")).max_by_key(|(version, _)| version_key(version))
}

pub fn fetch_release(list: &str) -> Result<Release> {
    let req = Request { user_agent: USER_AGENT, headers: &[], timeout_ms: TIMEOUT_MS };
    let xml = read_all(get(list, &req)?)?;
    let xml = String::from_utf8_lossy(&xml);
    let (version, url) = newest(&xml).ok_or_else(|| PortableError(t("Vivaldis Versionsliste nennt kein Paket.", "Vivaldi's version list names no package.").into()))?;
    let size = head(url, &req)?.content_length.unwrap_or(0);
    let filename = url.rsplit('/').next().unwrap_or_default().into();
    Ok(Release { build: version.into(), display: version.into(), filename, size, checksum: String::new(), urls: vec![url.into()], lang: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_package_not_the_delta() {
        let xml = r#"<item><sparkle:deltas>
            <enclosure url="https://d/Vivaldi.8.3.4191.64-9.0.1.1.x64.delta.7z.cab" sparkle:deltaFrom="8.3.4191.64" sparkle:version="9.0.1.1"/>
            </sparkle:deltas><enclosure url="https://d/Vivaldi.8.3.4191.69.x64.exe" sparkle:version="8.3.4191.69"/></item>"#;
        assert_eq!(newest(xml), Some(("8.3.4191.69", "https://d/Vivaldi.8.3.4191.69.x64.exe")));
        for bad in ["", "<html>404</html>", r#"<enclosure url="http://d/a.exe" sparkle:version="1.2"/>"#, r#"<enclosure url="https://d/a.exe" sparkle:version=""/>"#, r#"<enclosure url="https://d/a.exe"#] {
            assert_eq!(newest(bad), None, "{bad}");
        }
    }
}
