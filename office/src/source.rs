//! Welche Versionen es gibt: das Verzeichnis der Document Foundation, siehe `docs/libreoffice.md`.

use crate::download::RemoteFile;
use crate::error::{PortableError, Result};
use crate::net::{self, Request};
use crate::version::{compare_versions, version_key, Verdict};
use frameject::i18n::{t, tf};

pub const DEFAULT_URL: &str = "https://download.documentfoundation.org/libreoffice/stable/";

/// Welche Version der Benutzer möchte.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Track {
    /// Immer die neueste fertige
    #[default]
    Newest,
    /// Auch Release Candidates, bis die fertige da ist
    Preview,
    /// Bei einem Zweig wie `26.2` bleiben
    Branch(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// Release Candidate, zum Testen gedacht
    pub preview: bool,
    pub file: RemoteFile,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Release(Release),
    /// Der gewählte Zweig wird nicht mehr angeboten
    BranchGone { branch: String, newest: Release },
}

/// Alle Ordner der Form `26.8.4/`, aufsteigend.
pub fn versions(html: &str) -> Vec<String> {
    let number = |v: &&str| (3..=4).contains(&v.split('.').count()) && v.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    let mut all: Vec<String> = html.split("href=\"").skip(1).filter_map(|p| p.split('"').next()?.strip_suffix('/')).filter(number).map(String::from).collect();
    all.sort_by_key(|v| version_key(v));
    all.dedup();
    all
}

/// `26.8.4` gehört zu `26.8`.
pub fn branch(version: &str) -> &str {
    version.match_indices('.').nth(1).map_or(version, |(i, _)| &version[..i])
}

/// Neuester zuerst.
pub fn branches(versions: &[String]) -> Vec<String> {
    let mut all: Vec<String> = versions.iter().rev().map(|v| branch(v).to_string()).collect();
    all.dedup();
    all
}

/// Bewerber für einen Zweig oder ohne Angabe für alle, der beste zuerst.
pub fn pick<'a>(versions: &'a [String], wanted: Option<&str>) -> Vec<&'a str> {
    versions.iter().rev().map(String::as_str).filter(|v| wanted.is_none_or(|w| branch(v) == w)).collect()
}

/// Zeile der Form `<64 Hexzeichen>  <Datei>`.
pub fn parse_sum(text: &str, file: &str) -> Result<String> {
    let hit = text.lines().filter_map(|l| l.trim().split_once(char::is_whitespace)).find(|(_, name)| name.trim_start().trim_start_matches('*') == file);
    match hit {
        Some((sum, _)) if sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()) => Ok(sum.to_lowercase()),
        _ => Err(PortableError(crate::download::no_checksum().into())),
    }
}

/// Prüft eine eigene Downloadquelle, am Ende steht immer ein Schrägstrich.
pub fn normal_url(text: &str) -> Result<String> {
    let url = text.trim();
    let host = url.strip_prefix("https://").unwrap_or_default();
    if host.is_empty() || host.starts_with('/') || url.contains(|c: char| c.is_whitespace() || c.is_control() || c == '\\') {
        return Err(PortableError(t("Die Downloadquelle muss mit https:// beginnen.", "The download source must start with https://.").into()));
    }
    Ok(format!("{}/", url.trim_end_matches('/')))
}

/// Leer und die eingebaute Adresse heißen: keine eigene.
pub fn own_url(text: &str) -> Result<Option<String>> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    normal_url(text).map(|u| Some(u).filter(|u| u != DEFAULT_URL))
}

/// Steht in beiden Fenstern, die die Quelle ändern.
pub fn hint() -> &'static str {
    t(
        "Ordner mit den Versionen, aufgebaut wie der von The Document Foundation. Auch die Prüfsumme kommt von dort, nimm also nur eine Quelle, der du vertraust. Vorabversionen gibt es nur, wenn der Ordner stable heißt und testing daneben liegt.",
        "Folder with the versions, laid out like the one of The Document Foundation. The checksum comes from there too, so only use a source you trust. Preview versions need a folder called stable with testing next to it.",
    )
}

fn unreachable(e: PortableError) -> PortableError {
    PortableError(tf("Die Versionsliste ist nicht erreichbar:\n{}", "The version list cannot be reached:\n{}", &[&e.0]))
}

fn text(url: &str) -> Result<String> {
    let req = Request { user_agent: net::USER_AGENT, headers: &[], timeout_ms: net::QUERY_TIMEOUT_MS };
    net::get(url, &req).and_then(net::read_all).map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn missing(e: &PortableError) -> bool {
    net::http_status(e) == Some(404)
}

/// Größe und Prüfsumme einer Datei, `None`, wenn es sie nicht gibt.
fn remote(url: String) -> Result<Option<RemoteFile>> {
    let file = url.rsplit('/').next().unwrap_or_default().to_string();
    let req = Request { user_agent: net::USER_AGENT, headers: &[], timeout_ms: net::QUERY_TIMEOUT_MS };
    let size = match net::head(&url, &req) {
        Err(e) if missing(&e) => return Ok(None),
        other => other.map_err(unreachable)?.content_length.unwrap_or(0),
    };
    let sum = match text(&format!("{url}.sha256")) {
        Err(e) if missing(&e) => return Ok(None),
        other => other.map_err(unreachable)?,
    };
    Ok(Some(RemoteFile { sha256: parse_sum(&sum, &file)?, url, size }))
}

/// `None`, wenn es das Paket dort nicht gibt: ein neuer Ordner steht manchmal vor seinen Dateien da.
fn package(folder: &str, version: &str, preview: bool) -> Result<Option<Release>> {
    let file = remote(format!("{folder}LibreOffice_{version}_Win_x86-64.msi"))?;
    Ok(file.map(|file| Release { version: version.into(), preview, file }))
}

/// Das Hilfepaket einer Sprache. Gibt es keines, kommt das englische, das nimmt LibreOffice dann auch.
pub fn help_pack(release: &Release, language: &str) -> Result<RemoteFile> {
    let base = release.file.url.strip_suffix(".msi").unwrap_or(&release.file.url);
    for l in [language, crate::language::ENGLISH] {
        if let Some(file) = remote(format!("{base}_helppack_{l}.msi"))? {
            return Ok(file);
        }
    }
    Err(PortableError(tf(
        "Für LibreOffice {} gibt es keine Offline-Hilfe.\n\nBitte unter \"Umfang\" den Haken dafür wegnehmen.",
        "There is no offline help for LibreOffice {}.\n\nPlease untick it under \"Scope\".",
        &[&release.version],
    )))
}

fn release(base: &str, version: &str) -> Result<Option<Release>> {
    package(&format!("{base}{version}/win/x86_64/"), version, false)
}

/// Versionen der Pakete in einem Ordner, neueste zuerst. Alphas und Betas heißen `LibreOfficeDev_` und bringen eigene Namen
/// und Kennungen mit, sie zählen nicht.
fn packages(html: &str) -> Vec<String> {
    let name = |p: &str| p.split('"').next()?.strip_prefix("LibreOffice_")?.strip_suffix("_Win_x86-64.msi").map(String::from);
    let mut all: Vec<String> = html.split("href=\"").skip(1).filter_map(name).filter(|v| v.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))).collect();
    all.sort_by_key(|v| std::cmp::Reverse(version_key(v)));
    all
}

/// Neuester Release Candidate, `None` ohne einen. Er liegt im Nachbarordner `testing` von `stable`.
fn preview(base: &str) -> Result<Option<Release>> {
    let Some(base) = base.strip_suffix("stable/").map(|b| format!("{b}testing/")) else { return Ok(None) };
    let index = |url: &str| match text(url) {
        Err(e) if missing(&e) => Ok(String::new()),
        other => other.map_err(unreachable),
    };
    for folder in versions(&index(&base)?).iter().rev() {
        let folder = format!("{base}{folder}/win/x86_64/");
        for version in packages(&index(&folder)?) {
            if let Some(r) = package(&folder, &version, true)? {
                return Ok(Some(r));
            }
        }
    }
    Ok(None)
}

fn first(base: &str, versions: &[&str]) -> Result<Option<Release>> {
    for v in versions {
        if let Some(r) = release(base, v)? {
            return Ok(Some(r));
        }
    }
    Ok(None)
}

/// Fragt das Verzeichnis ab, `base` endet mit einem Schrägstrich. Dazu kommen alle Zweige für die Auswahl.
pub fn fetch(base: &str, track: &Track) -> Result<(Found, Vec<String>)> {
    let wanted = match track {
        Track::Branch(b) => Some(b.as_str()),
        _ => None,
    };
    let all = versions(&text(base).map_err(unreachable)?);
    let none = |what: &str| PortableError(tf("Unter {} liegt gerade kein Paket für {}.", "At {} there is currently no package for {}.", &[base, what]));
    let branches = branches(&all);
    let gone = wanted.filter(|w| !branches.iter().any(|b| b == w));
    let hit = first(base, &pick(&all, wanted.filter(|_| gone.is_none())))?.ok_or_else(|| none(&format!("LibreOffice {}", wanted.unwrap_or_default()).trim_end()))?;
    if *track == Track::Preview {
        // Ist die fertige Version schon da, gewinnt sie
        let newer = preview(base)?.filter(|p| compare_versions(&hit.version, &p.version) == Verdict::Older);
        return Ok((Found::Release(newer.unwrap_or(hit)), branches));
    }
    let found = match gone {
        Some(b) => Found::BranchGone { branch: b.into(), newest: hit },
        None => Found::Release(hit),
    };
    Ok((found, branches))
}

#[cfg(test)]
mod tests {
    use crate::testutil::site;
    use super::*;

    #[test]
    fn versionen_aus_dem_verzeichnis() {
        let v = versions(include_str!("../tests/fixtures/stable.html"));
        assert_eq!(v, ["25.8.7", "26.2.7", "26.8.3", "26.8.4"]);
        assert_eq!(branches(&v), ["26.8", "26.2", "25.8"]);
        assert_eq!(pick(&v, None), ["26.8.4", "26.8.3", "26.2.7", "25.8.7"]);
        assert_eq!(pick(&v, Some("26.2")), ["26.2.7"]);
        assert!(pick(&v, Some("24.8")).is_empty());
        assert!(versions("<html>Wartung</html>").is_empty());
    }

    #[test]
    fn zahlen_nicht_buchstaben() {
        let v = versions(r#"<a href="26.8.9/"><a href="26.8.10/"><a href="26.8.9/"><a href="../"><a href="latest/"><a href="1.2/"><a href="26.8.10.1.html">"#);
        assert_eq!(v, ["26.8.9", "26.8.10"]);
        assert_eq!(pick(&v, None)[0], "26.8.10");
        // 26.1 ist nicht der Anfang von 26.10
        assert_eq!(pick(&versions(r#"<a href="26.10.1/"><a href="26.1.2/">"#), Some("26.1")), ["26.1.2"]);
    }

    #[test]
    fn pruefsumme_gehoert_zur_datei() {
        let h = "ee44cbdb322e78eb730ccc4f6a3363443f71918b8ac7970dd3297a44da4588db";
        let n = "LibreOffice_26.8.4_Win_x86-64.msi";
        assert_eq!(parse_sum(&format!("{h}  {n}\n"), n).unwrap(), h);
        assert_eq!(parse_sum(&format!("{} *{n}\r\n", h.to_uppercase()), n).unwrap(), h);
        assert!(parse_sum(&format!("{h}  anders.msi\n"), n).is_err());
        assert!(parse_sum(&format!("{}  {n}\n", &h[1..]), n).is_err());
        assert!(parse_sum("<html>404</html>", n).is_err());
    }

    #[test]
    fn eigene_adresse() {
        assert_eq!(normal_url("https://spiegel.example/lo/stable").unwrap(), "https://spiegel.example/lo/stable/");
        assert_eq!(normal_url(" https://spiegel.example/lo/ ").unwrap(), "https://spiegel.example/lo/");
        for bad in ["", "http://spiegel.example/", "ftp://x/", "https://a b/", "https://", "D:\\lo"] {
            assert!(normal_url(bad).is_err(), "{bad}");
        }
    }

    const INDEX: &str = r#"<a href="26.2.7/"><a href="26.8.3/"><a href="26.8.4/">"#;
    const SUM: &str = "ee44cbdb322e78eb730ccc4f6a3363443f71918b8ac7970dd3297a44da4588db  LibreOffice_26.8.3_Win_x86-64.msi";

    #[test]
    fn fehlt_das_paket_kommt_die_vorige() {
        // 26.8.4 steht schon im Verzeichnis, das Paket fehlt noch auf dem Spiegel
        let base = site(&[("/", INDEX), ("/26.8.3/win/x86_64/LibreOffice_26.8.3_Win_x86-64.msi", "12345"), ("/26.8.3/win/x86_64/LibreOffice_26.8.3_Win_x86-64.msi.sha256", SUM)]);
        let (found, all) = fetch(&base, &Track::Newest).unwrap();
        assert_eq!(all, ["26.8", "26.2"]);
        let Found::Release(r) = found else { panic!() };
        assert_eq!((r.version.as_str(), r.file.size, r.file.sha256.as_str()), ("26.8.3", 5, &SUM[..64]));
        assert!(r.file.url.ends_with("/26.8.3/win/x86_64/LibreOffice_26.8.3_Win_x86-64.msi"));
        // Ein verschwundener Zweig wird gemeldet, nicht still gewechselt
        let Found::BranchGone { branch, newest } = fetch(&base, &Track::Branch("25.8".into())).unwrap().0 else { panic!() };
        assert_eq!((branch.as_str(), newest.version.as_str()), ("25.8", "26.8.3"));
        // Den Zweig gibt es, sein Paket nicht
        assert!(fetch(&base, &Track::Branch("26.2".into())).unwrap_err().0.contains("26.2"));
    }

    #[test]
    fn help_pack_falls_back_to_english() {
        const DE: &str = "ee44cbdb322e78eb730ccc4f6a3363443f71918b8ac7970dd3297a44da4588db  LibreOffice_26.8.4_Win_x86-64_helppack_de.msi";
        const EN: &str = "1ca546a2f62a08ed09468b5adc679711f741513f67689c006de0ddfe606e75da  LibreOffice_26.8.4_Win_x86-64_helppack_en-US.msi";
        let base = site(&[
            ("/LibreOffice_26.8.4_Win_x86-64_helppack_de.msi", "123"),
            ("/LibreOffice_26.8.4_Win_x86-64_helppack_de.msi.sha256", DE),
            ("/LibreOffice_26.8.4_Win_x86-64_helppack_en-US.msi", "1234"),
            ("/LibreOffice_26.8.4_Win_x86-64_helppack_en-US.msi.sha256", EN),
        ]);
        let release = |base: &str| Release { version: "26.8.4".into(), preview: false, file: RemoteFile { url: format!("{base}LibreOffice_26.8.4_Win_x86-64.msi"), size: 1, sha256: String::new() } };
        let de = help_pack(&release(&base), "de").unwrap();
        assert_eq!((de.size, &de.sha256[..4], de.url.ends_with("_helppack_de.msi")), (3, "ee44", true));
        assert!(help_pack(&release(&base), "tlh").unwrap().url.ends_with("_helppack_en-US.msi"));
        let none = help_pack(&release(&site(&[])), "de").unwrap_err().0;
        assert!(none.contains("26.8.4") && none.contains("keine Offline-Hilfe"), "{none}");
    }

    #[test]
    fn kaputte_pruefsumme_ist_ein_fehler() {
        let base = site(&[("/", r#"<a href="26.8.3/">"#), ("/26.8.3/win/x86_64/LibreOffice_26.8.3_Win_x86-64.msi", "12345"), ("/26.8.3/win/x86_64/LibreOffice_26.8.3_Win_x86-64.msi.sha256", "Wartung")]);
        assert!(fetch(&base, &Track::Newest).is_err());
        assert!(fetch(&site(&[("/", "leer")]), &Track::Newest).is_err());
        assert!(fetch("http://127.0.0.1:9/", &Track::Newest).is_err());
    }

    const NAME: &str = "LibreOffice_27.2.0.1_Win_x86-64.msi";
    const RC_SUM: &str = "1ca546a2f62a08ed09468b5adc679711f741513f67689c006de0ddfe606e75da  LibreOffice_27.2.0.1_Win_x86-64.msi";
    const STABLE_FILES: [(&str, &str); 3] = [
        ("/stable/", r#"<a href="26.8.3/">"#),
        ("/stable/26.8.3/win/x86_64/LibreOffice_26.8.3_Win_x86-64.msi", "12345"),
        ("/stable/26.8.3/win/x86_64/LibreOffice_26.8.3_Win_x86-64.msi.sha256", SUM),
    ];

    fn preview_site(testing: &[(&'static str, &'static str)]) -> String {
        site(Vec::leak(STABLE_FILES.iter().chain(testing).copied().collect())) + "stable/"
    }

    #[test]
    fn vorabversion_nur_auf_wunsch() {
        // Beta-Pakete heißen LibreOfficeDev und zählen nicht, Hilfe- und Entwicklerpakete auch nicht
        let base = preview_site(&[
            ("/testing/", r#"<a href="27.2.0/"><a href="27.8.0/">"#),
            ("/testing/27.8.0/win/x86_64/", r#"<a href="LibreOfficeDev_27.8.0.0.beta1_Win_x86-64.msi">"#),
            ("/testing/27.2.0/win/x86_64/", r#"<a href="LibreOffice_27.2.0.1_Win_x86-64.msi"><a href="LibreOffice_27.2.0.1_Win_x86-64.msi.asc"><a href="LibreOffice_27.2.0.1_Win_x86-64_sdk.msi"><a href="LibreOffice_27.2.0.1_Win_x86-64_helppack_de.msi">"#),
            ("/testing/27.2.0/win/x86_64/LibreOffice_27.2.0.1_Win_x86-64.msi", "123456"),
            ("/testing/27.2.0/win/x86_64/LibreOffice_27.2.0.1_Win_x86-64.msi.sha256", RC_SUM),
        ]);
        let get = |t: Track| match fetch(&base, &t).unwrap() {
            (Found::Release(r), all) => (r, all),
            other => panic!("{other:?}"),
        };
        let (r, all) = get(Track::Preview);
        assert_eq!((r.version.as_str(), r.preview, r.file.size, r.file.sha256.as_str()), ("27.2.0.1", true, 6, &RC_SUM[..64]));
        assert!(r.file.url.ends_with(NAME));
        assert_eq!(all, ["26.8"], "zur Auswahl stehen nur fertige Zweige");
        let (r, _) = get(Track::Newest);
        assert_eq!((r.version.as_str(), r.preview), ("26.8.3", false));
    }

    #[test]
    fn ohne_neuere_vorabversion_kommt_die_fertige() {
        let sum = "1ca546a2f62a08ed09468b5adc679711f741513f67689c006de0ddfe606e75da  LibreOffice_26.8.3.2_Win_x86-64.msi";
        let old = preview_site(&[
            ("/testing/", r#"<a href="26.8.3/">"#),
            ("/testing/26.8.3/win/x86_64/", r#"<a href="LibreOffice_26.8.3.2_Win_x86-64.msi">"#),
            ("/testing/26.8.3/win/x86_64/LibreOffice_26.8.3.2_Win_x86-64.msi", "1"),
            ("/testing/26.8.3/win/x86_64/LibreOffice_26.8.3.2_Win_x86-64.msi.sha256", sum),
        ]);
        for base in [old, preview_site(&[]), preview_site(&[("/testing/", "leer")])] {
            let Found::Release(r) = fetch(&base, &Track::Preview).unwrap().0 else { panic!() };
            assert_eq!((r.version.as_str(), r.preview), ("26.8.3", false));
        }
    }

    #[test]
    #[ignore]
    fn echte_quelle() {
        let (_, all) = fetch(DEFAULT_URL, &Track::Newest).unwrap();
        for track in [Track::Newest, Track::Preview].into_iter().chain(all.iter().map(|b| Track::Branch(b.clone()))) {
            let Found::Release(r) = fetch(DEFAULT_URL, &track).unwrap().0 else { panic!("{track:?}") };
            println!("{track:?}: {} {} {}", r.version, r.file.size, r.file.sha256);
            assert!(r.file.sha256.len() == 64 && r.file.size > 200_000_000);
        }
    }
}
