//! Brave x64, Versionsabfrage über den Omaha-Updateserver.

use super::omaha;
use crate::error::Result;
use crate::net::post_xml;
use crate::spec::Release;

const OMAHA_USER_AGENT: &str = "Google Update/1.3.101.0;winhttp";

fn request_body(app_id: &str, ap: &str) -> String {
    let (app_id, ap) = (super::omaha::escape(app_id), super::omaha::escape(ap));
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<request protocol=\"3.0\" version=\"1.3.99.0\" shell_version=\"1.3.99.0\" ismachine=\"1\" \
sessionid=\"{{11111111-1111-1111-1111-111111111111}}\" installsource=\"taggedmi\" \
testsource=\"auto\" requestid=\"{{11111111-1111-1111-1111-111111111111}}\" dedup=\"cr\">\
<os platform=\"win\" version=\"\" sp=\"\" arch=\"x86\"/>\
<app appid=\"{app_id}\" version=\"\" nextversion=\"\" ap=\"{ap}\" lang=\"en\" brand=\"\" client=\"\" \
installage=\"-1\" installdate=\"-1\"><updatecheck/></app></request>"
    )
}

/// Brave zählt intern mit vorangestellter Chromium-Hauptversion:
/// 150.1.92.144 entspricht der veröffentlichten Version 1.92.144.
fn finish(mut release: Release) -> Release {
    let shown = release.build.split_once('.').map(|(_, rest)| rest).unwrap_or("");
    if !shown.is_empty() {
        release.display = shown.to_string();
    }
    release
}

/// Brave nimmt jede gelieferte Adresse, nicht nur `https://` (wie das Python-Original).
pub fn parse(xml: &[u8]) -> Result<Release> {
    omaha::parse_with(xml, false).map(finish)
}

/// Fragt den Brave-Updateserver nach der aktuellen Version eines Kanals.
pub fn fetch_release(url: &str, app_id: &str, ap: &str) -> Result<Release> {
    parse(&post_xml(url, &request_body(app_id, ap), OMAHA_USER_AGENT)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anzeige_ohne_chromium_hauptversion() {
        let r = parse(include_bytes!("../../tests/fixtures/brave_update2.xml")).unwrap();
        assert_eq!(r.display, r.build.split_once('.').unwrap().1);
        assert_eq!(r.display.split('.').count(), 3);
    }

    #[test]
    fn anfrage_ist_wohlgeformt() {
        let body = request_body("{103BD053-949B-43A8-9120-2E424887DE11}", "x64-be");
        assert!(roxmltree::Document::parse(&body).is_ok());
        assert!(body.contains("appid=\"{103BD053-949B-43A8-9120-2E424887DE11}\"") && body.contains("ap=\"x64-be\""));
        assert!(body.contains("sessionid=\"{11111111-1111-1111-1111-111111111111}\""));
    }
}
