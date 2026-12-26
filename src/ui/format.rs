//! Reine Textaufbereitung für die Oberfläche.

use frameject::i18n::t;

const MEGABYTE: f64 = 1024.0 * 1024.0;

/// Längste Pfadangabe, die ungekürzt bleibt, in Zeichen.
pub const PATH_LIMIT: usize = 44;

/// "1.5 / 10.0 MB", leer, solange die Gesamtgröße unbekannt ist.
pub fn progress_detail(done: u64, total: u64) -> String {
    if total == 0 {
        return String::new();
    }
    format!("{:.1} / {:.1} MB", done as f64 / MEGABYTE, total as f64 / MEGABYTE)
}

/// Text der Spalte "installiert". `missing` steht da, wenn nichts installiert ist
/// (Einzel-Updater "nicht installiert", Übersicht "—").
pub fn installed_text(build: Option<&str>, display: Option<String>, present: bool) -> String {
    match (build, display) {
        (Some(_), Some(display)) => display,
        (Some(build), None) => build.to_string(),
        (None, _) if present => t("unbekannt", "unknown").into(),
        (None, _) => "—".into(),
    }
}

/// Kürzt einen langen Pfad in der Mitte, Anfang und Ende bleiben lesbar.
pub fn shorten_path(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= PATH_LIMIT {
        return text.to_string();
    }
    let keep = (PATH_LIMIT - 3) / 2;
    let head: String = chars[..keep].iter().collect();
    let tail: String = chars[chars.len() - keep..].iter().collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail() {
        assert_eq!(progress_detail(1_572_864, 10_485_760), "1.5 / 10.0 MB");
        assert_eq!(progress_detail(5, 0), "");
    }

    #[test]
    fn installed() {
        assert_eq!(installed_text(Some("1.0"), Some("1.0 Stable".into()), true), "1.0 Stable");
        assert_eq!(installed_text(Some("1.0"), None, true), "1.0");
        assert_eq!(installed_text(None, None, true), "unbekannt");
        assert_eq!(installed_text(None, None, false), "—");
    }

    #[test]
    fn shorten() {
        let s = "D:\\Ein sehr langer Pfad\\mit vielen Ebenen\\und noch mehr\\Browser";
        let r = shorten_path(s);
        assert_eq!(r.chars().count(), 41);
        assert!(r.starts_with("D:\\Ein sehr langer P…"));
        assert!(r.contains('…'));
        assert_eq!(shorten_path("C:\\kurz"), "C:\\kurz");
    }
}
