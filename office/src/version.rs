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

/// Fertige Versionen haben drei Stellen, ihre Vorabversionen vier: erst 27.2.0.1, 27.2.0.2, dann 27.2.0.
fn order(version: &str) -> Vec<u64> {
    let mut key = version_key(version);
    if key.len() == 3 {
        key.push(u64::MAX);
    }
    key
}

/// Vergleicht die installierte mit der angebotenen Version.
pub fn compare_versions(installed: &str, offered: &str) -> Verdict {
    use std::cmp::Ordering::*;
    match order(installed).cmp(&order(offered)) {
        Equal => Verdict::Same,
        Less => Verdict::Older,
        Greater => Verdict::Newer,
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
    fn fertige_version_ist_neuer_als_ihre_vorabversionen() {
        assert_eq!(compare_versions("27.2.0.1", "27.2.0"), Verdict::Older);
        assert_eq!(compare_versions("27.2.0", "27.2.0.3"), Verdict::Newer);
        assert_eq!(compare_versions("27.2.0.1", "27.2.0.2"), Verdict::Older);
        assert_eq!(compare_versions("26.8.4", "27.2.0.1"), Verdict::Older);
        assert_eq!(compare_versions("27.2.0.1", "27.2.1"), Verdict::Older);
    }

    #[test]
    fn ueberlauf_sattigt_ohne_panic() {
        let k = version_key("99999999999999999999999999");
        assert_eq!(k, vec![u64::MAX]);
    }
}
