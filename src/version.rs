//! Versionsvergleich über alle Ziffernfolgen, wie ein Python-Tupel.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Same,
    Older,
    Newer,
}

/// Alle Ziffernfolgen des Textes als Zahlen, ohne Regex. Überlauf sättigt.
pub fn version_key(text: &str) -> Vec<u64> {
    let mut out = Vec::new();
    let mut cur: Option<u64> = None;
    for c in text.chars() {
        match c.to_digit(10) {
            Some(d) => {
                cur = Some(cur.unwrap_or(0).saturating_mul(10).saturating_add(d as u64));
            }
            None => {
                if let Some(n) = cur.take() {
                    out.push(n);
                }
            }
        }
    }
    if let Some(n) = cur {
        out.push(n);
    }
    out
}

/// Vergleicht die installierte mit der angebotenen Version.
pub fn compare_versions(installed: &str, offered: &str) -> Verdict {
    use std::cmp::Ordering::*;
    match version_key(installed).cmp(&version_key(offered)) {
        Equal => Verdict::Same,
        Less => Verdict::Older,
        Greater => Verdict::Newer,
    }
}

/// Minuten seit einem festen Tag aus dem Zeitstempel hinter dem ersten `-`, `164.0a1-20261226002958`.
fn minutes(build: &str) -> Option<i64> {
    let stamp = build.split_once('-')?.1;
    if stamp.len() != 14 || !stamp.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let part = |r: std::ops::Range<usize>| stamp[r].parse::<i64>().ok();
    let (mut year, month, day) = (part(0..4)?, part(4..6)?, part(6..8)?);
    // Jahr ab März, dann liegt der Schalttag am Ende
    if month <= 2 {
        year -= 1;
    }
    let days = 365 * year + year / 4 - year / 100 + year / 400 + (153 * ((month + 9) % 12) + 2) / 5 + day;
    Some((days * 24 + part(8..10)?) * 60 + part(10..12)?)
}

/// `true`, wenn das Angebot sicher aus einem späteren Bau stammt.
pub fn later_run(installed: &str, offered: &str) -> bool {
    matches!((minutes(installed), minutes(offered)), (Some(have), Some(offer)) if offer - have > 180)
}

/// Mozilla lädt die Sprachen eines Baus nacheinander hoch, bis zu 42 Minuten auseinander. `false`, wenn das
/// Angebot von einem früheren Bau stammt. Ohne Zeitstempel ist es derselbe.
pub fn same_run(installed: &str, offered: &str) -> bool {
    match (minutes(installed), minutes(offered)) {
        (Some(have), Some(offer)) => have - offer <= 180,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_extracts_all_digit_groups() {
        assert_eq!(version_key("151.0.7922.71-1.1"), vec![151, 0, 7922, 71, 1, 1]);
        assert_eq!(version_key("140.13.0esr"), vec![140, 13, 0]);
        assert_eq!(version_key(""), Vec::<u64>::new());
    }

    #[test]
    fn compare() {
        assert_eq!(compare_versions("151.0.1", "151.0.1"), Verdict::Same);
        assert_eq!(compare_versions("v151.0.1", "151.0.1"), Verdict::Same);
        assert_eq!(compare_versions("150.9", "151.0"), Verdict::Older);
        assert_eq!(compare_versions("151.0.10", "151.0.9"), Verdict::Newer);
        assert_eq!(compare_versions("", "1.0"), Verdict::Older);
    }

    #[test]
    fn ueberlauf_sattigt_ohne_panic() {
        let k = version_key("99999999999999999999999999");
        assert_eq!(k, vec![u64::MAX]);
    }
}
