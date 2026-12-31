//! Welche Sprache für einen Eintrag gilt. Übersicht, Einzel-Updater und Starter fragen alle hier, sonst startete
//! derselbe Browser je nach Weg in einer anderen.
//!
//! Reihenfolge: eigene Wahl (`language` in der Startkonfiguration), dann die im Menü gewählte Sprache der
//! Oberfläche (`ansicht.sprache` in `Portaject.json`), dann Windows.

use crate::config::{edit_config, read_config_quiet};
use crate::error::Result;
use crate::json_out::{read_object, update_object};
use crate::sources::Kind;
use crate::spec::{AppSpec, ProfileStyle};
use frameject::i18n::{set_lang, Lang};
use serde_json::Value;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Globalization::{CompareStringEx, GetLocaleInfoEx, GetUserPreferredUILanguages, LINGUISTIC_IGNORECASE, LOCALE_SENGLISHDISPLAYNAME, LOCALE_SNATIVEDISPLAYNAME, MUI_LANGUAGE_NAME};

const FILE: &str = "Portaject.json";
/// Bis 2.4.2
const FORMER: &str = "PBUject.json";
const KEY: &str = "language";
const ENGLISH: &str = "en-US";

/// Sprachen von Firefox, die Codes aus `SHA256SUMS`.
pub static FIREFOX: &[&str] = &[
    "ach", "af", "an", "ar", "ast", "az", "be", "bg", "bn", "br", "bs", "ca", "ca-valencia", "cak", "cs", "cy", "da", "de", "dsb", "el", "en-CA", "en-GB",
    "en-US", "eo", "es-AR", "es-CL", "es-ES", "es-MX", "et", "eu", "fa", "ff", "fi", "fr", "fur", "fy-NL", "ga-IE", "gd", "gl", "gn", "gu-IN", "he",
    "hi-IN", "hr", "hsb", "hu", "hy-AM", "ia", "id", "is", "it", "ja", "ka", "kab", "kk", "km", "kn", "ko", "lij", "lt", "lv", "mk", "mr", "ms", "my",
    "nb-NO", "ne-NP", "nl", "nn-NO", "oc", "pa-IN", "pl", "pt-BR", "pt-PT", "rm", "ro", "ru", "sat", "sc", "sco", "si", "sk", "skr", "sl", "son", "sq",
    "sr", "sv-SE", "szl", "ta", "te", "tg", "th", "tl", "tr", "trs", "uk", "ur", "uz", "vi", "xh", "zh-CN", "zh-TW",
];

pub static THUNDERBIRD: &[&str] = &[
    "af", "ar", "ast", "be", "bg", "br", "ca", "cak", "cs", "cy", "da", "de", "dsb", "el", "en-CA", "en-GB", "en-US", "es-AR", "es-ES", "es-MX", "et",
    "eu", "fi", "fr", "fy-NL", "ga-IE", "gd", "gl", "he", "hr", "hsb", "hu", "hy-AM", "id", "is", "it", "ja", "ka", "kab", "kk", "ko", "lt", "lv", "ms",
    "nb-NO", "nl", "nn-NO", "pa-IN", "pl", "pt-BR", "pt-PT", "rm", "ro", "ru", "sk", "sl", "sq", "sr", "sv-SE", "th", "tr", "uk", "uz", "vi", "zh-CN",
    "zh-TW",
];

/// Was alle Browser der Chromium-Familie mitbringen, solange keiner installiert ist.
pub static COMMON: &[&str] = &[
    "bg", "ca", "cs", "da", "de", "el", "en-GB", "en-US", "es", "es-419", "fi", "fil", "fr", "hi", "hr", "hu", "id", "it", "ja", "ko", "lt", "lv", "ms",
    "nb", "nl", "pl", "pt-BR", "pt-PT", "ro", "ru", "sk", "sr", "sv", "ta", "te", "th", "tr", "uk", "vi", "zh-CN", "zh-TW",
];

/// Zen, aus `res/multilocale.txt` im Paket. Waterfox bringt alle Sprachen von Firefox mit.
pub static ZEN: &[&str] = &[
    "ar", "bg", "bs", "ca", "cs", "cy", "da", "de", "el", "en-GB", "en-US", "es-ES", "et", "fa", "fi", "fr", "ga-IE", "he", "hu", "id", "is", "it", "ja",
    "ko", "lt", "nb-NO", "nl", "nn-NO", "pl", "pt-BR", "pt-PT", "ro", "ru", "sk", "sv-SE", "th", "tr", "uk", "vi", "zh-CN", "zh-TW",
];

/// Wie eine Anwendung zu ihrer Sprache kommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    /// Je Sprache ein eigenes Paket
    Package,
    /// Alle Sprachen in einem Paket, gewählt beim Start
    Switch,
    /// Alle Sprachen in einem Paket, gewählt über `policies.json`, siehe [`write_policy`]
    Policy,
    EnglishOnly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// Nichts gewählt, die Sprache von Windows
    Windows,
    Code(String),
}

pub fn support(spec: &AppSpec) -> Support {
    match spec.source.kind {
        Kind::Mozilla | Kind::MozillaNightly => Support::Package,
        Kind::LibreWolf => Support::EnglishOnly,
        _ if spec.profile_style == ProfileStyle::Mozilla => Support::Policy,
        _ => Support::Switch,
    }
}

/// Einstellungen der Übersicht in `root` oder des Einzel-Updaters in dessen Unterordner. Der nimmt die Datei
/// eine Ebene höher, wenn es sie gibt. Solange [`take_over`] noch nicht lief, etwa beim ersten Start über einen
/// Starter, ist es die Datei mit dem früheren Namen.
pub fn settings_file(root: &Path, single: bool) -> PathBuf {
    let shared = root.parent().filter(|_| single).filter(|p| is_base(p));
    let file = shared.unwrap_or(root).join(FILE);
    let former = file.with_file_name(FORMER);
    if !file.is_file() && former.is_file() { former } else { file }
}

/// Liegt hier die Übersicht mit den gemeinsamen Einstellungen?
fn is_base(dir: &Path) -> bool {
    [FILE, "Portaject.exe", FORMER].iter().any(|n| dir.join(n).is_file())
}

/// Übernimmt die Einstellungen aus der Zeit als PBUject. Ältere Starter in den Ordnern der Anwendungen lesen die
/// Sprache noch aus der früheren Datei. Sie verschwindet deshalb erst, wenn `renew` alle erneuert hat, sonst
/// beim nächsten Start.
pub fn take_over(file: PathBuf, renew: impl FnOnce(&Path) -> bool) -> PathBuf {
    let (new, former) = (file.with_file_name(FILE), file.with_file_name(FORMER));
    if !former.is_file() {
        return file;
    }
    if !new.is_file() && std::fs::copy(&former, &new).is_err() {
        // Halb geschrieben gälte sie beim nächsten Mal als übernommen
        let _ = std::fs::remove_file(&new);
        return former;
    }
    if new.parent().is_some_and(renew) {
        let _ = std::fs::remove_file(&former);
    }
    new
}

// -- Windows

/// Anzeigesprache dieses Benutzers, etwa `de-DE`. Leer, wenn Windows keine nennt.
pub fn windows() -> String {
    let mut buffer = [0u16; 512];
    let (mut count, mut len) = (0, buffer.len() as u32);
    // SAFETY: `len` ist die Länge des Puffers
    let ok = unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buffer.as_mut_ptr(), &mut len) };
    if ok == 0 { String::new() } else { until_zero(&buffer) }
}

fn until_zero(text: &[u16]) -> String {
    String::from_utf16_lossy(text.split(|c| *c == 0).next().unwrap_or_default())
}

fn locale_text(code: &str, kind: u32) -> Option<String> {
    let mut buffer = [0u16; 160];
    let locale = crate::sys::wide(code);
    // SAFETY: `locale` endet mit null, die Länge des Puffers steht dabei
    let n = unsafe { GetLocaleInfoEx(locale.as_ptr(), kind, buffer.as_mut_ptr(), buffer.len() as i32) };
    // Bei unbekannten nennt Windows den Code selbst, allein oder in einem Satz
    let known = |s: &String| !s.is_empty() && !s.split(|c: char| !(c.is_alphanumeric() || c == '-')).any(|w| w.eq_ignore_ascii_case(code));
    Some(until_zero(&buffer)).filter(|_| n > 0).filter(known)
}

/// Lateinisch, griechisch, kyrillisch: mehr können die Schriften der Oberfläche nicht.
fn drawable(text: &str) -> bool {
    text.chars().all(|c| (c as u32) < 0x530 || (0x1e00..0x2070).contains(&(c as u32)))
}

/// `Français (fr)`, wo die Schrift nicht reicht `Japanese (ja)`, bei einem Code, den Windows nicht kennt, nur der Code.
pub fn name(code: &str) -> String {
    let own = locale_text(code, LOCALE_SNATIVEDISPLAYNAME).filter(|n| drawable(n)).or_else(|| locale_text(code, LOCALE_SENGLISHDISPLAYNAME));
    let Some(own) = own else { return code.into() };
    let mut rest = own.chars();
    let first = rest.next().into_iter().flat_map(char::to_uppercase);
    format!("{}{} ({code})", first.collect::<String>(), rest.as_str())
}

/// Code und Name, nach dem Namen sortiert, wie Windows es tut.
pub fn named(codes: Vec<String>) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = codes.into_iter().map(|c| (name(&c), c)).map(|(n, c)| (c, n)).collect();
    all.sort_by(|a, b| {
        let (x, y): (Vec<u16>, Vec<u16>) = (a.1.encode_utf16().collect(), b.1.encode_utf16().collect());
        // SAFETY: beide Texte mit ihrer Länge, `null` heißt die Einstellung des Benutzers
        let order = unsafe { CompareStringEx(std::ptr::null(), LINGUISTIC_IGNORECASE, x.as_ptr(), x.len() as i32, y.as_ptr(), y.len() as i32, std::ptr::null(), std::ptr::null(), 0) };
        // 1 kleiner, 2 gleich, 3 größer
        order.cmp(&2)
    });
    all
}

// -- Was gilt

/// Sprachcode wie `de`, `en-US` oder `ca-valencia`. Alles andere darf nie in eine Adresse oder Kommandozeile.
pub fn valid(code: &str) -> bool {
    let mut parts = code.split('-');
    let main = parts.next().unwrap_or_default();
    (2..=3).contains(&main.len()) && main.bytes().all(|b| b.is_ascii_lowercase()) && parts.all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// Im Menü gewählte Sprache der Oberfläche.
pub fn chosen_ui(file: &Path) -> Option<Lang> {
    from_setting(read_object(file).get("ansicht")?.get("sprache")?.as_str()?)
}

pub fn from_setting(value: &str) -> Option<Lang> {
    match value {
        "de-DE" => Some(Lang::De),
        ENGLISH => Some(Lang::En),
        _ => None,
    }
}

pub fn ui_language(chosen: Option<Lang>, windows: &str) -> Lang {
    chosen.unwrap_or(if windows.split('-').next() == Some("de") { Lang::De } else { Lang::En })
}

/// Stellt die Texte dieses Prozesses um.
pub fn apply(file: &Path) {
    set_lang(ui_language(chosen_ui(file), &windows()));
}

/// Eigene Wahl für diesen Eintrag.
pub fn own(spec: &AppSpec, root: &Path) -> Option<String> {
    read_config_quiet(spec, root).get(KEY).and_then(Value::as_str).filter(|c| valid(c)).map(String::from)
}

/// `None` heißt wieder "Automatisch".
pub fn save(spec: &AppSpec, root: &Path, code: Option<&str>) -> Result<()> {
    edit_config(spec, root, |config| match code {
        Some(c) => {
            config.insert(KEY.into(), c.into());
        }
        None => {
            config.shift_remove(KEY);
        }
    })
}

/// Was "Automatisch" gerade bedeutet.
pub fn automatic(root: &Path) -> Wanted {
    match chosen_ui(&settings_file(root, true)) {
        Some(Lang::De) => Wanted::Code("de".into()),
        Some(Lang::En) => Wanted::Code(ENGLISH.into()),
        None => Wanted::Windows,
    }
}

/// `root` ist der Ordner der Anwendung.
pub fn wanted(spec: &AppSpec, root: &Path) -> Wanted {
    own(spec, root).map_or_else(|| automatic(root), Wanted::Code)
}

/// Code des Pakets bei Mozilla. Eine gewählte Sprache wird nie still ersetzt, nur die von Windows.
pub fn package(spec: &AppSpec, wanted: &Wanted, windows: &str) -> String {
    match wanted {
        Wanted::Code(c) => c.clone(),
        Wanted::Windows => closest(windows, packages(spec)).unwrap_or(ENGLISH).into(),
    }
}

/// Code, mit dem dieser Eintrag abgefragt wird.
pub fn for_package(spec: &AppSpec, root: &Path) -> String {
    package(spec, &wanted(spec, root), &windows())
}

fn packages(spec: &AppSpec) -> &'static [&'static str] {
    match spec.folder_name {
        "Thunderbird" => THUNDERBIRD,
        "Zen" => ZEN,
        _ => FIREFOX,
    }
}

/// Waterfox und Zen starten ohne Vorgabe englisch. Sie übernehmen die Sprache nur, wenn sich die Vorgabe geändert hat, wer sie
/// im Browser selbst umstellt, behält also seine Wahl. Geschrieben wird vor jedem Start, denn der Programmordner wird bei jeder
/// Aktualisierung ersetzt.
pub fn write_policy(spec: &AppSpec, root: &Path) -> std::io::Result<()> {
    if support(spec) != Support::Policy {
        return Ok(());
    }
    let file = spec.install_dir(root).join("distribution").join("policies.json");
    let want = serde_json::json!([for_package(spec, root)]);
    let all = read_object(&file);
    if all.get("policies").and_then(|p| p.get("RequestedLocales")) == Some(&want) {
        return Ok(());
    }
    if all.is_empty() && file.exists() {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    // Nur dieser eine Ordner: fehlt der Programmordner, wird er gerade ausgetauscht und darf nicht neu entstehen
    let folder = spec.install_dir(root).join("distribution");
    if !folder.is_dir() {
        std::fs::create_dir(folder)?;
    }
    update_object(&file, |all| {
        if let Some(rules) = all.entry("policies").or_insert_with(|| serde_json::json!({})).as_object_mut() {
            rules.insert("RequestedLocales".into(), want);
        }
    })
}

/// Der Eintrag aus `list`, der zur Sprache von Windows am besten passt.
pub fn closest<'a>(windows: &str, list: &[&'a str]) -> Option<&'a str> {
    let main = windows.split('-').next().unwrap_or_default();
    // Wo die Sprache allein nicht reicht: Schrift oder Hauptform
    let usual = match main {
        "zh" if ["Hant", "TW", "HK", "MO"].iter().any(|p| windows.split('-').any(|w| w == *p)) => "zh-TW",
        "zh" => "zh-CN",
        "nb" | "no" => "nb-NO",
        "en" => ENGLISH,
        "es" if ["es", "es-ES"].contains(&windows) => "es-ES",
        // Amerika, wo es kein eigenes Paket gibt
        "es" => "es-MX",
        "pt" => "pt-PT",
        _ => main,
    };
    let find = |code: &str| list.iter().copied().find(|c| *c == code);
    find(windows).or_else(|| find(usual)).or_else(|| list.iter().copied().find(|c| !main.is_empty() && c.split('-').next() == Some(main)))
}

/// Sprachen zur Auswahl.
pub fn offered(spec: &AppSpec, root: &Path) -> Vec<String> {
    let list = match support(spec) {
        Support::Package | Support::Policy => packages(spec),
        Support::EnglishOnly => &[],
        Support::Switch => {
            let mut found = Vec::new();
            find_paks(&spec.install_dir(root), 2, &mut found);
            if !found.is_empty() {
                found.sort();
                found.dedup();
                return found;
            }
            COMMON
        }
    };
    list.iter().map(|c| c.to_string()).collect()
}

/// Sammelt `<code>.pak` aus `locales` (Opera: `localization`), je nach Browser unter einem Ordner mit der Version.
/// Daneben liegen dort Varianten wie `de_FEMININE.pak` und bei Iron zwei Testsprachen.
fn find_paks(dir: &Path, depth: usize, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.path().is_dir()) {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name == "locales" || name == "localization" {
            let files = std::fs::read_dir(entry.path()).into_iter().flatten().flatten();
            found.extend(files.filter_map(|f| f.file_name().to_str()?.strip_suffix(".pak").filter(|c| valid(c) && *c != "en-XA" && *c != "ar-XB").map(String::from)));
        } else if depth > 1 {
            find_paks(&entry.path(), depth - 1, found);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{BRAVE, FIREFOX as FIREFOX_SPEC, LIBREWOLF, THUNDERBIRD as THUNDERBIRD_SPEC, WATERFOX, ZEN as ZEN_SPEC};
    use crate::testutil::testdir;

    #[test]
    fn ui_follows_windows_until_chosen() {
        assert_eq!(ui_language(None, "de-AT"), Lang::De);
        assert_eq!(ui_language(None, "fr-FR"), Lang::En);
        assert_eq!(ui_language(None, ""), Lang::En);
        assert_eq!(ui_language(Some(Lang::De), "en-US"), Lang::De);
        assert!(valid(&windows()), "{}", windows());
    }

    #[test]
    fn codes() {
        for bad in ["", "d", "../x", "de --flag", "de_DE", "DE", "de-", "deutsch", "de\u{e4}"] {
            assert!(!valid(bad), "{bad}");
        }
        for good in ["de", "en-US", "es-419", "ca-valencia", "sr-Cyrl-BA", "fil"] {
            assert!(valid(good), "{good}");
        }
    }

    #[test]
    fn closest_package() {
        for (windows, want) in [("pt-BR", "pt-BR"), ("de-AT", "de"), ("sv-FI", "sv-SE"), ("zh-Hant-TW", "zh-TW"), ("zh-HK", "zh-TW"), ("zh-Hans-CN", "zh-CN"), ("nn-NO", "nn-NO"), ("nb-NO", "nb-NO"), ("en-AU", "en-US")] {
            assert_eq!(closest(windows, FIREFOX), Some(want), "{windows}");
        }
        assert_eq!(closest("hi-IN", THUNDERBIRD), None);
        assert_eq!(closest("", FIREFOX), None);
        assert_eq!(package(&THUNDERBIRD_SPEC, &Wanted::Windows, "hi-IN"), "en-US");
        assert_eq!(package(&FIREFOX_SPEC, &Wanted::Windows, "hi-IN"), "hi-IN");
        assert_eq!(package(&THUNDERBIRD_SPEC, &Wanted::Code("hi-IN".into()), "de-DE"), "hi-IN");
    }

    #[test]
    fn wanted_order() {
        let base = testdir("language_order");
        let root = base.join("Firefox");
        std::fs::create_dir_all(&root).unwrap();
        let ui = |v: &str| std::fs::write(base.join(FILE), format!(r#"{{"ansicht": {{"sprache": {v}}}}}"#)).unwrap();
        let entry = |v: &str| std::fs::write(root.join("launcher.json"), format!(r#"{{"language": {v}}}"#)).unwrap();
        let code = |c: &str| Wanted::Code(c.into());
        assert_eq!(wanted(&FIREFOX_SPEC, &root), Wanted::Windows, "ohne Dateien");
        assert!(!root.join("launcher.json").exists(), "Nachsehen legt nichts an");
        ui(r#""en-US""#);
        assert_eq!(wanted(&FIREFOX_SPEC, &root), code("en-US"));
        ui(r#""de-DE""#);
        assert_eq!(wanted(&FIREFOX_SPEC, &root), code("de"));
        entry(r#""fr""#);
        assert_eq!(wanted(&FIREFOX_SPEC, &root), code("fr"));
        for bad in ["5", r#""""#, r#""../x""#, r#""de --flag""#, "null"] {
            entry(bad);
            assert_eq!(wanted(&FIREFOX_SPEC, &root), code("de"), "{bad}");
        }
        ui(r#""klingonisch""#);
        assert_eq!(wanted(&FIREFOX_SPEC, &root), Wanted::Windows);
    }

    #[test]
    fn save_keeps_the_rest() {
        let root = testdir("language_save");
        let file = root.join("launcher.json");
        std::fs::write(&file, r#"{"user_data_dir": "Mein", "extra_args": ["-x"], "fremd": 7}"#).unwrap();
        save(&BRAVE, &root, Some("fr")).unwrap();
        assert_eq!(own(&BRAVE, &root).as_deref(), Some("fr"));
        save(&BRAVE, &root, None).unwrap();
        assert_eq!(Value::Object(read_object(&file)), serde_json::json!({"user_data_dir": "Mein", "extra_args": ["-x"], "fremd": 7}));
    }

    #[test]
    fn policy_carries_the_language() {
        let base = testdir("language_policy");
        let root = base.join("Zen");
        let file = root.join("App/distribution/policies.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, r#"{"policies": {"DisableAppUpdate": true}}"#).unwrap();
        std::fs::write(base.join(FILE), r#"{"ansicht": {"sprache": "de-DE"}}"#).unwrap();
        let rules = || read_object(&file)["policies"].clone();
        write_policy(&ZEN_SPEC, &root).unwrap();
        assert_eq!(rules(), serde_json::json!({"DisableAppUpdate": true, "RequestedLocales": ["de"]}));
        save(&ZEN_SPEC, &root, Some("fr")).unwrap();
        write_policy(&ZEN_SPEC, &root).unwrap();
        assert_eq!(rules()["RequestedLocales"], serde_json::json!(["fr"]));
        // Unverändert heißt nicht anfassen
        let before = std::fs::metadata(&file).unwrap().modified().unwrap();
        write_policy(&ZEN_SPEC, &root).unwrap();
        assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), before);
        // Kaputtes wird nicht überschrieben
        std::fs::write(&file, "kaputt").unwrap();
        assert!(write_policy(&ZEN_SPEC, &root).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "kaputt");
        // Firefox hat je Sprache ein Paket, LibreWolf eigene Regeln
        for spec in [&FIREFOX_SPEC, &LIBREWOLF, &BRAVE] {
            write_policy(spec, &base.join("x")).unwrap();
        }
        assert!(write_policy(&ZEN_SPEC, &base.join("x")).is_err() && !base.join("x").exists(), "kein halber Programmordner");
        assert_eq!((support(&WATERFOX), offered(&WATERFOX, &root).len(), offered(&ZEN_SPEC, &root).len()), (Support::Policy, 103, 41));
        assert_eq!(package(&ZEN_SPEC, &Wanted::Windows, "de-AT"), "de");
    }

    #[test]
    fn offered_reads_paks() {
        let root = testdir("language_paks");
        assert_eq!(offered(&BRAVE, &root), COMMON);
        let dir = root.join("App").join("1.2.3").join("Locales");
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["en-US.pak", "de.pak", "de_FEMININE.pak", "copilot_overlay_strings_de.pak", "en-XA.pak", "de.pak.info"] {
            std::fs::write(dir.join(f), b"").unwrap();
        }
        assert_eq!(offered(&BRAVE, &root), ["de", "en-US"]);
        assert_eq!(offered(&FIREFOX_SPEC, &root).len(), 103);
        assert!(offered(&LIBREWOLF, &root).is_empty());
    }

    #[test]
    fn lists_are_sorted_and_valid() {
        for (list, n) in [(FIREFOX, 103), (THUNDERBIRD, 66), (COMMON, 41), (ZEN, 41)] {
            assert_eq!(list.len(), n);
            assert!(list.is_sorted_by(|a, b| a < b) && list.iter().all(|c| valid(c)), "{list:?}");
            assert!(list.contains(&"de") && list.contains(&"en-US"));
        }
    }

    #[test]
    fn names() {
        assert_eq!((name("fr").as_str(), name("de").as_str()), ("Français (fr)", "Deutsch (de)"));
        assert_eq!(name("xx-YYYY"), "xx-YYYY");
        assert_eq!((name("ja").as_str(), name("ru").as_str()), ("Japanese (ja)", "Русский (ru)"));
        for c in FIREFOX.iter().chain(COMMON) {
            println!("{}", name(c));
        }
    }

    /// Ohne genauen Treffer die Hauptform, nicht die erste im Alphabet.
    #[test]
    fn regions_without_own_package() {
        let pick = |w: &str| closest(w, FIREFOX).unwrap();
        assert_eq!(["es", "es-CO", "es-US", "es-419", "pt-AO", "pt-BR"].map(pick), ["es-ES", "es-MX", "es-MX", "es-MX", "pt-PT", "pt-BR"]);
    }

    #[test]
    fn sorted_by_name() {
        let codes = named(["zu", "cs", "de", "ar", "cak", "en-US"].map(String::from).to_vec()).into_iter().map(|n| n.0).collect::<Vec<_>>();
        assert_eq!(codes, ["ar", "cak", "cs", "de", "en-US", "zu"], "Čeština bei C, nicht hinter Z");
    }

    /// Die festen Listen gegen die aktuelle Version.
    #[test]
    #[ignore]
    fn languages_live() {
        use crate::net::{get, head, read_all, Request, USER_AGENT};
        let req = Request { user_agent: USER_AGENT, headers: &[], timeout_ms: 30_000 };
        for (product, dir, list) in [("firefox-latest", "firefox", FIREFOX), ("Thunderbird-latest", "thunderbird", THUNDERBIRD)] {
            let url = head(&format!("https://download.mozilla.org/?product={product}&os=win64&lang=de"), &req).unwrap().final_url.clone();
            let version = url.split("/releases/").nth(1).unwrap().split('/').next().unwrap().to_string();
            let sums = read_all(get(&format!("https://ftp.mozilla.org/pub/{dir}/releases/{version}/SHA256SUMS"), &req).unwrap()).unwrap();
            let sums = String::from_utf8(sums).unwrap();
            let mut found: Vec<&str> = sums.lines().filter(|l| l.contains(" Setup ") && l.ends_with(".exe")).filter_map(|l| l.split(" win64/").nth(1)?.split('/').next()).collect();
            found.sort();
            found.dedup();
            assert_eq!(found, list, "{dir} {version}");
        }
    }

    #[test]
    fn single_shares_the_file_above() {
        let base = testdir("settings_path");
        let brave = base.join("Brave");
        std::fs::create_dir_all(&brave).unwrap();
        assert_eq!(settings_file(&brave, true), brave.join(FILE), "Ordner einzeln weitergegeben");
        std::fs::write(base.join("Portaject.exe"), b"").unwrap();
        assert_eq!(settings_file(&brave, true), base.join(FILE));
        assert_eq!(settings_file(&base, false), base.join(FILE));
    }

    #[test]
    fn former_settings_are_taken_over() {
        let base = testdir("settings_former");
        let brave = base.join("Brave");
        std::fs::create_dir_all(&brave).unwrap();
        let (new, former) = (base.join(FILE), base.join(FORMER));
        std::fs::write(&former, "alt").unwrap();
        for (root, single) in [(&base, false), (&brave, true)] {
            assert_eq!(settings_file(root, single), former, "vor der Übernahme lesen auch Starter die alte");
        }
        // Ein Starter war gesperrt: beide bleiben, gelesen wird die neue
        let blocked = |dir: &Path| {
            assert_eq!(dir, base);
            false
        };
        assert_eq!(take_over(former.clone(), blocked), new);
        assert!(former.is_file() && settings_file(&brave, true) == new);
        // Beim nächsten Start klappt es, die inzwischen geänderte neue Datei bleibt
        std::fs::write(&new, "neu").unwrap();
        assert_eq!(take_over(new.clone(), |_| true), new);
        assert!(!former.exists() && std::fs::read(&new).unwrap() == b"neu");
        assert_eq!(take_over(new.clone(), |_| unreachable!("nichts mehr zu tun")), new);
    }
}
