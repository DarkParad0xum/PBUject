//! Zwei Sprachen: Deutsch (Standard) und Englisch. Texte stehen als Paar direkt im Code:
//! `t("Verbinden", "Connect")`. Das Programm stellt die Sprache mit [`set_lang`] ein, sie gilt dann auch für die
//! Texte des Gerüsts.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    De,
    En,
}

static LANG: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(l: Lang) {
    LANG.store(if l == Lang::En { 1 } else { 0 }, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == 1 { Lang::En } else { Lang::De }
}

/// Sprache aus einer Einstellung ("de-DE", "en-US", "en"), Unbekanntes ist Deutsch.
pub fn lang_from_setting(s: &str) -> Lang {
    if s.to_ascii_lowercase().starts_with("en") { Lang::En } else { Lang::De }
}

pub fn lang_setting(l: Lang) -> &'static str {
    match l {
        Lang::De => "de-DE",
        Lang::En => "en-US",
    }
}

#[inline]
pub fn t(de: &'static str, en: &'static str) -> &'static str {
    if lang() == Lang::En { en } else { de }
}

/// Formatierte Variante: `tf("{} Einträge", "{} entries", &[&n.to_string()])`.
pub fn tf(de: &str, en: &str, args: &[&str]) -> String {
    let text = if lang() == Lang::En { en } else { de };
    // Weiter hinter dem Eingesetzten: ein "{}" in einem Namen ist keine Lücke
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    for a in args {
        let Some((before, after)) = rest.split_once("{}") else { break };
        out.push_str(before);
        out.push_str(a);
        rest = after;
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ein "{}" in einem eingesetzten Wert bleibt stehen, der nächste Wert kommt an seine Stelle.
    #[test]
    fn tf_leaves_braces_in_values() {
        assert_eq!(tf("{} -> {}", "{} -> {}", &["a {} b", "c"]), "a {} b -> c");
        assert_eq!(tf("{}, {}", "{}, {}", &["a"]), "a, {}");
        assert_eq!(tf("ohne", "ohne", &["a"]), "ohne");
    }
}
