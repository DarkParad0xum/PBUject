//! Sprache der Oberfläche und Namen der Sprachen.

use frameject::i18n::Lang;
use windows_sys::Win32::Globalization::{CompareStringEx, GetLocaleInfoEx, GetUserPreferredUILanguages, LINGUISTIC_IGNORECASE, LOCALE_SENGLISHDISPLAYNAME, LOCALE_SNATIVEDISPLAYNAME, MUI_LANGUAGE_NAME};

pub const ENGLISH: &str = "en-US";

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

/// Sprachen von LibreOffice, deren Namen Windows nicht kennt.
const UNKNOWN_TO_WINDOWS: [(&str, &str); 10] = [
    ("ab", "Abkhazian"),
    ("an", "Aragonés"),
    ("ca-valencia", "Valencià"),
    ("dgo", "Dogri"),
    ("gug", "Guarani"),
    ("kmr-Latn", "Kurmancî"),
    ("sid", "Sidama"),
    ("szl", "Silesian"),
    ("tl", "Tagalog"),
    ("vec", "Vèneto"),
];

/// `Français (fr)`, wo die Schrift nicht reicht `Japanese (ja)`, bei einem Code, den Windows nicht kennt, nur der Code.
pub fn name(code: &str) -> String {
    let own = locale_text(code, LOCALE_SNATIVEDISPLAYNAME).filter(|n| drawable(n)).or_else(|| locale_text(code, LOCALE_SENGLISHDISPLAYNAME));
    let own = own.or_else(|| UNKNOWN_TO_WINDOWS.iter().find(|(c, _)| *c == code).map(|(_, n)| n.to_string()));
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

/// Der Eintrag aus `list`, der zur Sprache von Windows am besten passt.
pub fn closest<'a>(windows: &str, list: &[&'a str]) -> Option<&'a str> {
    let main = windows.split('-').next().unwrap_or_default();
    let part = |p: &str| windows.split('-').any(|w| w == p);
    // Wo die Sprache allein nicht reicht: Schrift oder Hauptform
    let usual = match main {
        "zh" if ["Hant", "TW", "HK", "MO"].iter().any(|p| part(p)) => "zh-TW",
        "zh" => "zh-CN",
        "no" => "nb",
        "en" => ENGLISH,
        "sr" if part("Latn") => "sr-Latn",
        _ => main,
    };
    let find = |code: &str| list.iter().copied().find(|c| *c == code);
    find(windows).or_else(|| find(usual)).or_else(|| list.iter().copied().find(|c| !main.is_empty() && c.split('-').next() == Some(main)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oberflaeche_folgt_windows_bis_zur_wahl() {
        assert_eq!([(None, "de-AT"), (None, "fr-FR"), (None, ""), (Some(Lang::De), "en-US")].map(|(c, w)| ui_language(c, w)), [Lang::De, Lang::En, Lang::En, Lang::De]);
        assert!(windows().len() >= 2);
    }

    #[test]
    fn naechste_sprache() {
        let list = ["ca", "ca-valencia", "de", "en-GB", "en-US", "es", "gug", "nb", "nn", "pt", "pt-BR", "sr", "sr-Latn", "zh-CN", "zh-TW"];
        for (windows, want) in [("pt-BR", "pt-BR"), ("pt-AO", "pt"), ("de-AT", "de"), ("es-MX", "es"), ("nb-NO", "nb"), ("nn-NO", "nn"), ("en-GB", "en-GB"), ("en-AU", "en-US"), ("zh-Hant-TW", "zh-TW"), ("zh-HK", "zh-TW"), ("zh-Hans-CN", "zh-CN"), ("sr-Latn-RS", "sr-Latn"), ("sr-Cyrl-RS", "sr"), ("ca-ES-valencia", "ca")] {
            assert_eq!(closest(windows, &list), Some(want), "{windows}");
        }
        assert_eq!((closest("tlh", &list), closest("", &list)), (None, None));
    }

    #[test]
    fn namen() {
        assert_eq!((name("fr").as_str(), name("de").as_str(), name("ja").as_str()), ("Français (fr)", "Deutsch (de)", "Japanese (ja)"));
        assert_eq!(name("xx-YYYY"), "xx-YYYY");
        for c in crate::parts::LANGUAGES.iter().chain(crate::parts::DICTIONARIES) {
            assert_ne!(name(c), *c);
        }
        let codes = named(["zu", "cs", "de", "ar", "en-US"].map(String::from).to_vec()).into_iter().map(|n| n.0).collect::<Vec<_>>();
        assert_eq!(codes, ["ar", "cs", "de", "en-US", "zu"], "Čeština bei C, nicht hinter Z");
    }
}
