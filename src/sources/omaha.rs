//! Gemeinsamer Parser für die Antworten der Omaha-Updateserver (Brave und Chrome).
//!
//! Beide Server liefern dasselbe Format. Brave unterscheidet sich nur in zwei Punkten:
//! Die Download-Adressen werden nicht auf `https://` gefiltert (Python-Original), und
//! die angezeigte Version lässt die vorangestellte Chromium-Hauptversion weg. Beides
//! regelt der Aufrufer über [`parse_with`] beziehungsweise nach dem Parsen.

use crate::error::{PortableError, Result};
use crate::spec::Release;
use frameject::i18n::{t, tf};
use roxmltree::{Document, Node};

fn err(text: &str) -> PortableError {
    PortableError(text.to_string())
}

/// Für Attribute, die Angaben sind änderbar.
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|n| n.is_element() && n.tag_name().name() == name)
}

/// Chrome-Fassung: nur verschlüsselte Adressen, Anzeige gleich Build.
pub fn parse(xml: &[u8]) -> Result<Release> {
    parse_with(xml, true)
}

/// `https_only` false entspricht dem Verhalten von `browser_brave.py` (jede Adresse zählt).
pub fn parse_with(xml: &[u8], https_only: bool) -> Result<Release> {
    let unreadable = |detail: &str| PortableError(tf("Antwort des Updateservers ist unlesbar:\n{}", "The response of the update server cannot be read:\n{}", &[detail]));
    let text = std::str::from_utf8(xml).map_err(|e| unreadable(&e.to_string()))?;
    let doc = Document::parse(text).map_err(|e| unreadable(&e.to_string()))?;
    let root = doc.root_element();

    // Wie ET.find("./app/updatecheck"): erstes app-Element, das ein updatecheck enthält.
    let updatecheck = root
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "app")
        .find_map(|app| child(app, "updatecheck"))
        .ok_or_else(|| err(t("Antwort des Updateservers enthält kein Update-Ergebnis.", "The response of the update server contains no update result.")))?;

    let status = updatecheck.attribute("status");
    if status != Some("ok") {
        // Python formatiert ein fehlendes Attribut als 'None'.
        return Err(PortableError(tf("Der Updateserver meldet den Status '{}'.", "The update server reports the status '{}'.", &[status.unwrap_or("None")])));
    }

    let no_package = || err(t("Antwort des Updateservers enthält keine Paketangaben.", "The response of the update server contains no package details."));
    let manifest = child(updatecheck, "manifest").ok_or_else(no_package)?;
    let package = child(manifest, "packages")
        .and_then(|p| child(p, "package"))
        .ok_or_else(no_package)?;
    let build = manifest.attribute("version").filter(|v| !v.is_empty()).ok_or_else(no_package)?;

    // Omaha listet auch http-Adressen auf. Für Chrome werden nur verschlüsselte verwendet.
    let bases: Vec<&str> = child(updatecheck, "urls")
        .map(|urls| {
            urls.children()
                .filter(|n| n.is_element() && n.tag_name().name() == "url")
                .filter_map(|n| n.attribute("codebase"))
                .filter(|b| if https_only { b.starts_with("https://") } else { !b.is_empty() })
                .collect()
        })
        .unwrap_or_default();
    if bases.is_empty() {
        return Err(err(if https_only {
            t("Antwort des Updateservers enthält keine sichere Download-Adresse.", "The response of the update server contains no secure download address.")
        } else {
            t("Antwort des Updateservers enthält keine Download-Adresse.", "The response of the update server contains no download address.")
        }));
    }

    let filename = package.attribute("name").unwrap_or("");
    // Python würde bei nicht numerischer Größe mit ValueError abbrechen; hier kein Panic.
    let size = match package.attribute("size").filter(|s| !s.is_empty()) {
        None => 0,
        Some(s) => s.parse().map_err(|_| no_package())?,
    };

    Ok(Release {
        build: build.to_string(),
        display: build.to_string(),
        filename: filename.to_string(),
        size,
        checksum: super::normalize_sha256(package.attribute("hash_sha256").unwrap_or(""))?,
        urls: bases.iter().map(|b| format!("{}/{filename}", b.trim_end_matches('/'))).collect(),
        lang: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(r: &Release) {
        assert_eq!(r.build.split('.').count(), 4);
        assert!(r.urls.iter().all(|u| u.starts_with("https://") && u.ends_with(&r.filename)));
        assert_eq!(r.checksum.len(), 64);
        assert!(r.size > 100_000_000);
    }

    #[test]
    fn attribute_werden_maskiert() {
        let xml = format!("<a b=\"{}\"/>", escape("x\"&<y"));
        assert_eq!(Document::parse(&xml).unwrap().root_element().attribute("b"), Some("x\"&<y"));
    }

    #[test]
    fn chrome_fixture() {
        check(&parse(include_bytes!("../../tests/fixtures/chrome_update2.xml")).unwrap());
    }

    #[test]
    fn brave_fixture() {
        check(&parse_with(include_bytes!("../../tests/fixtures/brave_update2.xml"), false).unwrap());
        // Auch mit https-Filter verwertbar, da Brave nur https liefert.
        check(&parse(include_bytes!("../../tests/fixtures/brave_update2.xml")).unwrap());
    }

    #[test]
    fn omaha_errors() {
        let e = |x: &[u8]| parse(x).unwrap_err().0;
        assert_eq!(
            e(b"<response><app><updatecheck status=\"noupdate\"/></app></response>"),
            "Der Updateserver meldet den Status 'noupdate'."
        );
        let http_only = b"<response><app><updatecheck status=\"ok\"><urls><url codebase=\"http://a/\"/></urls>\
            <manifest version=\"1.2.3.4\"><packages><package name=\"x.exe\"/></packages></manifest></updatecheck></app></response>";
        assert!(e(http_only).ends_with("keine sichere Download-Adresse."));
        assert!(parse_with(http_only, false).is_ok());
        assert!(e(b"kein xml").starts_with("Antwort des Updateservers ist unlesbar"));
        assert!(e(b"<response/>").ends_with("kein Update-Ergebnis."));
        assert!(e(b"<response><app><updatecheck status=\"ok\"/></app></response>").ends_with("keine Paketangaben."));
        let ohne_attr = b"<response><app><updatecheck status=\"ok\"><manifest/></updatecheck></app></response>";
        assert!(e(ohne_attr).ends_with("keine Paketangaben."));
        assert_eq!(e(b"<response><app><updatecheck/></app></response>"), "Der Updateserver meldet den Status 'None'.");
    }
}
