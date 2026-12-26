//! Google Chrome x64, Versionsabfrage über den Omaha-Updateserver.
//!
//! Anders als Brave verlangt Google eine konkrete Windows-Version in der Anfrage,
//! sonst antwortet der Server mit 'error-osnotsupported'.
//!
//! Google stellt für diesen Weg nur einen unkomprimierten Installer bereit
//! (rund 466 MB). Der CDN liefert ihn auf Wunsch gzip-gepackt aus, wodurch die
//! Übertragung auf etwa 225 MB sinkt -- das erledigt der gemeinsame Downloader.

use super::omaha;
use crate::error::Result;
use crate::net::post_xml;
use crate::spec::Release;

const OMAHA_USER_AGENT: &str = "Google Update/1.3.36.152;winhttp";
/// Der Server prüft die Windows-Version; eine konkrete Angabe ist Pflicht.
const OS_VERSION: &str = "10.0.22621.1028";

fn request_body(app_id: &str, ap: &str) -> String {
    let (app_id, ap) = (super::omaha::escape(app_id), super::omaha::escape(ap));
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<request protocol=\"3.0\" updater=\"Omaha\" updaterversion=\"1.3.36.152\" \
shell_version=\"1.3.36.151\" ismachine=\"0\" \
sessionid=\"{{11111111-1111-1111-1111-111111111111}}\" installsource=\"taggedmi\" \
requestid=\"{{11111111-1111-1111-1111-111111111111}}\" dedup=\"cr\" domainjoined=\"0\">\
<os platform=\"win\" version=\"{OS_VERSION}\" sp=\"\" arch=\"x64\"/>\
<app appid=\"{app_id}\" version=\"\" nextversion=\"\" ap=\"{ap}\" lang=\"en\" brand=\"\" client=\"\" \
installage=\"-1\" installdate=\"-1\"><updatecheck/>\
<data name=\"install\" index=\"empty\"/></app></request>"
    )
}

/// Fragt den Google-Updateserver nach der aktuellen Version eines Kanals.
pub fn fetch_release(url: &str, app_id: &str, ap: &str) -> Result<Release> {
    omaha::parse(&post_xml(url, &request_body(app_id, ap), OMAHA_USER_AGENT)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anfrage_ist_wohlgeformt() {
        let body = request_body("{4EA16AC7-FD5A-47C3-875B-DBF4A2008C20}", "x64-canary-statsdef_1");
        assert!(roxmltree::Document::parse(&body).is_ok());
        assert!(body.contains("os platform=\"win\" version=\"10.0.22621.1028\""));
        assert!(body.contains("appid=\"{4EA16AC7-FD5A-47C3-875B-DBF4A2008C20}\"") && body.contains("ap=\"x64-canary-statsdef_1\""));
        assert!(body.contains("<data name=\"install\" index=\"empty\"/>"));
    }
}
