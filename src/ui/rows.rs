//! Reine Zeilenlogik der Übersicht: Farbe, Aktionsbutton und Zusammenfassung.
//! Wie `AppRow.update_action`, `needs_update`, `is_newer_than_offered` und
//! `UpdaterWindow._refresh_update_all` im Python-Original.

use crate::spec::Release;
use crate::version::{compare_versions, Verdict};

/// Stand einer Zeile, als Zeichen und Farbe vor dem Namen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    /// noch nicht geprüft oder neuer als angeboten
    Unknown,
    Current,
    Outdated,
    Missing,
    Failed,
    /// Im Ordner liegt noch eine andere Anwendung
    Foreign,
}

/// Was eine Zeile anzeigt und anbietet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowView {
    pub light: Light,
    pub action: &'static str,
    pub action_enabled: bool,
    /// Aktualisierung einer vorhandenen Installation, zählt für "Alle aktualisieren".
    pub needs_update: bool,
    pub newer_than_offered: bool,
}

/// Zeile nach dem Stand der Installation und der angebotenen Version. Ohne
/// Release ist der Stand unbekannt.
pub fn row_view(installed: bool, installed_build: Option<&str>, release: Option<&Release>) -> RowView {
    let view = |light, action, action_enabled, needs_update, newer_than_offered| RowView {
        light,
        action,
        action_enabled,
        needs_update,
        newer_than_offered,
    };
    let Some(release) = release else {
        return view(Light::Unknown, "—", false, false, false);
    };
    if !installed {
        return view(Light::Missing, "Installieren", true, false, false);
    }
    match compare_versions(installed_build.unwrap_or(""), &release.build) {
        Verdict::Same => view(Light::Current, "Aktuell", false, false, false),
        Verdict::Older => view(Light::Outdated, "Aktualisieren", true, true, false),
        // Installiert ist neuer als angeboten. Kein Fehler, aber auch kein
        // Update, deshalb neutral und ausdrücklich als Rückstufung benannt.
        Verdict::Newer => view(Light::Unknown, "Zurückstufen", true, false, true),
    }
}

/// Statuszeile nach der Prüfung. Bewusst nur Anzahlen, keine Namen: die Zeile
/// darf das Fenster nicht breiter ziehen. `None` lässt den Status stehen.
pub fn summary(pending: usize, ahead: usize, installed: usize, any_release: bool) -> Option<String> {
    let mut notes = Vec::new();
    if pending > 0 {
        notes.push(format!("{pending} Anwendung(en) mit verfügbarem Update"));
    }
    if ahead > 0 {
        notes.push(format!("{ahead} neuer als angeboten"));
    }
    if !notes.is_empty() {
        return Some(notes.join(", ") + ".");
    }
    any_release.then(|| if installed > 0 { "Alle installierten Anwendungen sind aktuell." } else { "Noch keine Anwendung installiert." }.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(build: &str) -> Release {
        Release {
            build: build.into(),
            display: build.into(),
            filename: String::new(),
            size: 0,
            sha256: String::new(),
            urls: Vec::new(),
        }
    }

    #[test]
    fn rows() {
        let r = release("2.0");
        let v = row_view(true, Some("2.0"), None);
        assert_eq!((v.action, v.action_enabled, v.needs_update, v.newer_than_offered), ("—", false, false, false));

        let v = row_view(false, None, Some(&r));
        assert_eq!(v, RowView { light: Light::Missing, action: "Installieren", action_enabled: true, needs_update: false, newer_than_offered: false });

        let v = row_view(true, Some("2.0"), Some(&r));
        assert_eq!(v, RowView { light: Light::Current, action: "Aktuell", action_enabled: false, needs_update: false, newer_than_offered: false });

        let v = row_view(true, Some("1.9"), Some(&r));
        assert_eq!(v, RowView { light: Light::Outdated, action: "Aktualisieren", action_enabled: true, needs_update: true, newer_than_offered: false });

        let v = row_view(true, Some("2.1"), Some(&r));
        assert_eq!(v, RowView { light: Light::Unknown, action: "Zurückstufen", action_enabled: true, needs_update: false, newer_than_offered: true });

        // Installiert, aber Stand unbekannt: zählt wie älter (leerer Build in Python).
        let v = row_view(true, None, Some(&r));
        assert_eq!((v.light, v.action, v.needs_update), (Light::Outdated, "Aktualisieren", true));
    }

    #[test]
    fn summary() {
        assert_eq!(super::summary(2, 1, 5, true).as_deref(), Some("2 Anwendung(en) mit verfügbarem Update, 1 neuer als angeboten."));
        assert_eq!(super::summary(1, 0, 1, true).as_deref(), Some("1 Anwendung(en) mit verfügbarem Update."));
        assert_eq!(super::summary(0, 2, 2, true).as_deref(), Some("2 neuer als angeboten."));
        assert_eq!(super::summary(0, 0, 1, true).as_deref(), Some("Alle installierten Anwendungen sind aktuell."));
        assert_eq!(super::summary(0, 0, 0, true).as_deref(), Some("Noch keine Anwendung installiert."));
        assert_eq!(super::summary(0, 0, 0, false), None);
    }
}
