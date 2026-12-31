//! Voreinstellungen und das Einrichten des Programmordners.
//!
//! `share/registry/liboject.xcd` liegt neben den Dateien von LibreOffice und liefert Standardwerte. Was jemand in LibreOffice
//! selbst einstellt, steht im Profil und gewinnt. Ein Fehler in dieser Datei verhindert jeden Start, deshalb folgt auf
//! jede Änderung ein Probestart, siehe `install.rs`.

use crate::error::Result;
use std::path::Path;

/// Aussehen von LibreOffice, die Zahlen sind seine eigenen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Appearance {
    #[default]
    Windows = 0,
    Light = 1,
    Dark = 2,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Defaults {
    pub no_update_check: bool,
    pub no_welcome: bool,
    pub no_tips: bool,
    pub no_donate: bool,
    pub no_crash_report: bool,
    pub no_alien_warning: bool,
    pub no_splash: bool,
    pub appearance: Appearance,
    /// Zoom in Writer in Prozent
    pub zoom: Option<u16>,
}

/// Ab Werk nur die Updateprüfung: Updates macht Portaject, sonst melden sich beide.
impl Default for Defaults {
    fn default() -> Defaults {
        Defaults { no_update_check: true, no_welcome: false, no_tips: false, no_donate: false, no_crash_report: false, no_alien_warning: false, no_splash: false, appearance: Appearance::Windows, zoom: None }
    }
}

fn prop(name: &str, value: &str) -> String {
    format!(r#"<prop oor:name="{name}"><value>{value}</value></prop>"#)
}

fn node(name: &str, content: &str) -> String {
    if content.is_empty() { String::new() } else { format!(r#"<node oor:name="{name}">{content}</node>"#) }
}

fn component(package: &str, name: &str, content: &str) -> String {
    if content.is_empty() { String::new() } else { format!("<oor:component-data oor:name=\"{name}\" oor:package=\"{package}\">{content}</oor:component-data>\n") }
}

/// Der Inhalt von `liboject.xcd`. `ui` ist die Sprache der Oberfläche, `None` überlässt sie LibreOffice.
pub fn xcd(d: &Defaults, ui: Option<&str>) -> String {
    const OFFICE: &str = "org.openoffice.Office";
    let when = |on: bool, text: String| if on { text } else { String::new() };
    let common = [
        node("Misc", &[when(d.no_tips, prop("ShowTipOfTheDay", "false")), when(d.no_crash_report, prop("CrashReport", "false"))].concat()),
        node("Save", &node("Document", &when(d.no_alien_warning, prop("WarnAlienFormat", "false")))),
        node("Appearance", &when(d.appearance != Appearance::Windows, prop("ApplicationAppearance", &(d.appearance as u8).to_string()))),
    ];
    // Zeitpunkt der letzten Anzeige, weit in der Zukunft
    let shown = ["LastTimeDonateShown", "LastTimeGetInvolvedShown"].map(|n| prop(n, "9999999999")).concat();
    let setup = node("Product", &[when(d.no_donate, shown), when(d.no_welcome, prop("WhatsNew", "false"))].concat());
    let check = r#"<prop oor:name="AutoCheckEnabled" oor:type="xs:boolean" oor:op="replace"><value>false</value></prop>"#;
    let jobs = when(d.no_update_check, node("Jobs", &node("UpdateCheck", &node("Arguments", check))));
    let writer = d.zoom.map_or(String::new(), |z| node("Layout", &node("Zoom", &[prop("Type", "0"), prop("Value", &z.to_string())].concat())));
    let language = ui.map_or(String::new(), |l| node("General", &prop("UILocale", l)));
    let mut out = String::from(r#"<?xml version="1.0"?>
<oor:data xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:oor="http://openoffice.org/2001/registry"><dependency file="main"/>"#);
    for (file, used) in [("onlineupdate", !jobs.is_empty()), ("writer", !writer.is_empty())] {
        out += &when(used, format!(r#"<dependency file="{file}"/>"#));
    }
    out += &component(OFFICE, "Common", &common.concat());
    out += &component("org.openoffice", "Setup", &setup);
    out += &component(OFFICE, "Jobs", &jobs);
    out += &component(OFFICE, "Writer", &writer);
    out += &component(OFFICE, "Linguistic", &language);
    out + "</oor:data>\n"
}

/// Setzt `name=value`, die übrigen Zeilen und die Zeilenenden bleiben.
fn set_line(path: &Path, name: &str, value: &str) -> Result<()> {
    let text = std::fs::read_to_string(path)?;
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let new = format!("{name}={value}");
    let mut found = false;
    let mut lines: Vec<&str> = text.lines().collect();
    for l in lines.iter_mut().filter(|l| l.split('=').next() == Some(name)) {
        (*l, found) = (&new, true);
    }
    if !found {
        lines.push(&new);
    }
    Ok(std::fs::write(path, lines.join(end) + end)?)
}

/// Verschiebt alle Dateien aus `from`, Vorhandenes in `to` bleibt. Einen Ordner, den es nicht gibt, hat jemand abgewählt.
fn move_files(from: &Path, to: &Path) -> Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let target = to.join(e.file_name());
        if !target.exists() {
            std::fs::rename(e.path(), target)?;
        }
    }
    Ok(std::fs::remove_dir_all(from)?)
}

/// Nimmt aus der Liste der Spracherkennung, was abgewählt ist. Fehlt auch nur eine Datei daraus, erkennt LibreOffice sonst
/// gar keine Sprache mehr.
fn shorten_language_list(app: &Path) -> Result<()> {
    let dir = app.join("share").join("fingerprint");
    let Ok(text) = std::fs::read(dir.join("fpdb.conf")) else { return Ok(()) };
    let there = |line: &&[u8]| {
        let name = String::from_utf8_lossy(line.split(|b| b.is_ascii_whitespace()).next().unwrap_or_default()).into_owned();
        !name.ends_with(".lm") || dir.join(name).is_file()
    };
    let new = text.split_inclusive(|b| *b == b'\n').filter(there).collect::<Vec<_>>().concat();
    Ok(if new != text { std::fs::write(dir.join("fpdb.conf"), new)? })
}

/// Macht aus dem ausgepackten Paket ein portables LibreOffice.
pub fn arrange(app: &Path, d: &Defaults, ui: Option<&str>) -> Result<()> {
    // Ohne installierte VC++-Runtime startet es sonst nicht
    move_files(&app.join("System64"), &app.join("program"))?;
    // Nur hier findet LibreOffice die mitgelieferten Schriften
    move_files(&app.join("Fonts"), &app.join("share").join("fonts").join("truetype"))?;
    // Das eigene Profil gilt damit auch, wenn jemand swriter.exe direkt startet
    set_line(&app.join("program").join("bootstrap.ini"), "UserInstallation", "$ORIGIN/../../Profile")?;
    shorten_language_list(app)?;
    write_defaults(app, d, ui)
}

/// Nur die Voreinstellungen, auch nachträglich.
pub fn write_defaults(app: &Path, d: &Defaults, ui: Option<&str>) -> Result<()> {
    set_line(&app.join("program").join("soffice.ini"), "Logo", if d.no_splash { "0" } else { "1" })?;
    Ok(crate::json_out::write_file(&app.join("share").join("registry").join("liboject.xcd"), &xcd(d, ui))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;
    use std::fs;

    fn all() -> Defaults {
        Defaults { no_update_check: true, no_welcome: true, no_tips: true, no_donate: true, no_crash_report: true, no_alien_warning: true, no_splash: true, appearance: Appearance::Dark, zoom: Some(120) }
    }

    #[test]
    fn ab_werk_nur_die_updatepruefung() {
        let x = xcd(&Defaults::default(), None);
        roxmltree::Document::parse(&x).unwrap();
        // Ohne Typ und op="replace" startet LibreOffice nicht mehr
        assert!(x.contains(r#"<prop oor:name="AutoCheckEnabled" oor:type="xs:boolean" oor:op="replace"><value>false</value></prop>"#));
        assert!(x.contains(r#"<dependency file="main"/><dependency file="onlineupdate"/>"#) && !x.contains(r#"file="writer""#));
        for k in ["ShowTipOfTheDay", "LastTimeDonateShown", "CrashReport", "WarnAlienFormat", "WhatsNew", "UILocale", "ApplicationAppearance", "Zoom"] {
            assert!(!x.contains(k), "{k}");
        }
    }

    #[test]
    fn ohne_alles_bleibt_die_datei_leer() {
        let x = xcd(&Defaults { no_update_check: false, ..Defaults::default() }, None);
        let doc = roxmltree::Document::parse(&x).unwrap();
        assert_eq!(doc.root_element().children().count(), 1, "nur die Abhängigkeit von main: {x}");
    }

    #[test]
    fn alles_gesetzt() {
        let x = xcd(&all(), Some("fr"));
        let doc = roxmltree::Document::parse(&x).unwrap();
        // Pfad jeder Einstellung samt Wert
        let mut found: Vec<String> = doc
            .descendants()
            .filter(|n| n.has_tag_name("prop"))
            .map(|n| {
                let mut names: Vec<_> = n.ancestors().filter_map(|a| a.attributes().find(|a| a.name() == "name").map(|a| a.value().to_string())).collect();
                names.reverse();
                format!("{}={}", names.join("/"), n.descendants().find(|v| v.has_tag_name("value")).unwrap().text().unwrap())
            })
            .collect();
        found.sort();
        assert_eq!(
            found,
            [
                "Common/Appearance/ApplicationAppearance=2",
                "Common/Misc/CrashReport=false",
                "Common/Misc/ShowTipOfTheDay=false",
                "Common/Save/Document/WarnAlienFormat=false",
                "Jobs/Jobs/UpdateCheck/Arguments/AutoCheckEnabled=false",
                "Linguistic/General/UILocale=fr",
                "Setup/Product/LastTimeDonateShown=9999999999",
                "Setup/Product/LastTimeGetInvolvedShown=9999999999",
                "Setup/Product/WhatsNew=false",
                "Writer/Layout/Zoom/Type=0",
                "Writer/Layout/Zoom/Value=120",
            ]
        );
        assert!(x.contains(r#"file="writer""#));
    }

    fn app(name: &str) -> std::path::PathBuf {
        let app = testdir(name).join("App");
        for (f, text) in [
            ("System64/vcruntime140.dll", "neu"),
            ("System64/msvcp140.dll", "neu"),
            ("program/msvcp140.dll", "alt"),
            ("Fonts/Carlito-Regular.ttf", "x"),
            ("program/bootstrap.ini", "[Bootstrap]\r\nInstallMode=<installmode>\r\nProductKey=LibreOffice 26.8\r\nUserInstallation=$SYSUSERCONFIG/LibreOffice/4\r\n"),
            ("program/soffice.ini", "[Bootstrap]\nHideEula=1\nLogo=1\nNativeProgress=false\n"),
            ("share/registry/main.xcd", ""),
        ] {
            fs::create_dir_all(app.join(f).parent().unwrap()).unwrap();
            fs::write(app.join(f), text).unwrap();
        }
        app
    }

    #[test]
    fn einrichten() {
        let app = app("einrichten");
        let read = |f: &str| fs::read_to_string(app.join(f)).unwrap();
        arrange(&app, &all(), Some("fr")).unwrap();
        assert_eq!((read("program/vcruntime140.dll").as_str(), read("program/msvcp140.dll").as_str()), ("neu", "alt"), "Vorhandenes bleibt");
        assert!(app.join("share/fonts/truetype/Carlito-Regular.ttf").is_file() && !app.join("Fonts").exists());
        assert_eq!(read("program/bootstrap.ini"), "[Bootstrap]\r\nInstallMode=<installmode>\r\nProductKey=LibreOffice 26.8\r\nUserInstallation=$ORIGIN/../../Profile\r\n");
        assert_eq!(read("program/soffice.ini"), "[Bootstrap]\nHideEula=1\nLogo=0\nNativeProgress=false\n");
        assert_eq!(read("share/registry/liboject.xcd"), xcd(&all(), Some("fr")));
        // Später zurück auf ab Werk, ohne neuen Download
        write_defaults(&app, &Defaults::default(), None).unwrap();
        assert!(read("program/soffice.ini").contains("Logo=1") && read("share/registry/liboject.xcd") == xcd(&Defaults::default(), None));
    }

    #[test]
    fn ohne_schriften_und_laufzeit() {
        let app = app("einrichten_wenig");
        fs::remove_dir_all(app.join("Fonts")).unwrap();
        fs::remove_dir_all(app.join("System64")).unwrap();
        // Fehlt die Zeile, kommt sie dazu
        fs::write(app.join("program/bootstrap.ini"), "[Bootstrap]\nProductKey=x").unwrap();
        arrange(&app, &Defaults::default(), None).unwrap();
        assert_eq!(fs::read_to_string(app.join("program/bootstrap.ini")).unwrap(), "[Bootstrap]\nProductKey=x\nUserInstallation=$ORIGIN/../../Profile\n");
        // Ohne bootstrap.ini liefe LibreOffice mit dem Profil in AppData
        fs::remove_file(app.join("program/bootstrap.ini")).unwrap();
        assert!(arrange(&app, &Defaults::default(), None).is_err());
    }

    /// Fehlt eine Datei aus der Liste, erkennt LibreOffice gar keine Sprache mehr.
    #[test]
    fn spracherkennung_nennt_nur_was_da_ist() {
        let app = testdir("fpdb");
        let dir = app.join("share/fingerprint");
        fs::create_dir_all(&dir).unwrap();
        let conf = dir.join("fpdb.conf");
        let text = "# Liste\n\nfr.lm   fr--utf8\nde.lm\tde--utf8  #deutsch\nzh-Hans.lm  zh-CN-utf8\nen.lm en--utf8\n";
        fs::write(&conf, text).unwrap();
        for l in ["de", "en", "fr", "zh-Hans"] {
            fs::write(dir.join(format!("{l}.lm")), "").unwrap();
        }
        shorten_language_list(&app).unwrap();
        assert_eq!(fs::read_to_string(&conf).unwrap(), text, "vollständig bleibt sie, wie sie ist");
        fs::remove_file(dir.join("fr.lm")).unwrap();
        fs::remove_file(dir.join("zh-Hans.lm")).unwrap();
        shorten_language_list(&app).unwrap();
        assert_eq!(fs::read_to_string(&conf).unwrap(), "# Liste\n\nde.lm\tde--utf8  #deutsch\nen.lm en--utf8\n");
        fs::remove_dir_all(&dir).unwrap();
        shorten_language_list(&app).unwrap();
        assert!(!dir.exists());
    }
}
