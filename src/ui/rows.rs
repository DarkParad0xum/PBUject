//! Reine Zeilenlogik der Übersicht: Farbe, Aktionsbutton und Zusammenfassung.
//! Wie `AppRow.update_action`, `needs_update`, `is_newer_than_offered` und
//! `UpdaterWindow._refresh_update_all` im Python-Original.

use crate::spec::Release;
use crate::version::{compare_versions, later_run, same_run, Verdict};
use frameject::i18n::{t, tf};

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
    /// Aktuell, aber die Auswahl passt nicht mehr zur Installation
    Changed,
}

/// Der Text entsteht erst beim Zeichnen, die Sprache kann jederzeit wechseln.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Pending,
    Install,
    Update,
    Current,
    Downgrade,
    SwitchLanguage,
    /// Die übrigen öffnen das eigene Fenster einer Anwendung
    SetUp,
    Rearrange,
    StepBack,
}

impl Action {
    pub fn text(self) -> &'static str {
        match self {
            Action::None => "—",
            Action::Pending => "…",
            Action::Install => t("Installieren", "Install"),
            Action::Update => t("Aktualisieren", "Update"),
            Action::Current => t("Aktuell", "Up to date"),
            Action::Downgrade => t("Zurückstufen", "Downgrade"),
            Action::SwitchLanguage => t("Sprache wechseln", "Change language"),
            Action::SetUp => t("Einrichten", "Set up"),
            Action::Rearrange => t("Neu einrichten", "Set up again"),
            Action::StepBack => t("Zurückgehen", "Go back"),
        }
    }
}

/// Was eine Zeile anzeigt und anbietet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowView {
    pub light: Light,
    pub action: Action,
    pub action_enabled: bool,
    /// Aktualisierung einer vorhandenen Installation, zählt für "Alle aktualisieren".
    pub needs_update: bool,
    pub newer_than_offered: bool,
}

/// Zeile nach dem Stand der Installation und der angebotenen Version. Ohne
/// Release ist der Stand unbekannt. `lang` ist die Sprache des installierten Pakets.
pub fn row_view(installed: bool, installed_build: Option<&str>, lang: Option<&str>, release: Option<&Release>) -> RowView {
    let view = |light, action, action_enabled, needs_update, newer_than_offered| RowView {
        light,
        action,
        action_enabled,
        needs_update,
        newer_than_offered,
    };
    let Some(release) = release else {
        return view(Light::Unknown, Action::None, false, false, false);
    };
    if !installed {
        return view(Light::Missing, Action::Install, true, false, false);
    }
    let (have, offer) = (installed_build.unwrap_or(""), release.build.as_str());
    let other_language = lang.zip(release.lang.as_deref()).is_some_and(|(a, b)| a != b);
    // Nightly hängt den Zeitpunkt an, zu dem genau diese Sprache hochgeladen wurde: der taugt nur innerhalb einer
    let number = |b: &'_ str| if other_language { b.split('-').next().unwrap_or_default().to_string() } else { b.to_string() };
    match compare_versions(&number(have), &number(offer)) {
        Verdict::Same if other_language && later_run(have, offer) => view(Light::Outdated, Action::Update, true, true, false),
        Verdict::Same if other_language && same_run(have, offer) => view(Light::Outdated, Action::SwitchLanguage, true, true, false),
        Verdict::Same if other_language => view(Light::Unknown, Action::Downgrade, true, false, true),
        Verdict::Same => view(Light::Current, Action::Current, false, false, false),
        Verdict::Older => view(Light::Outdated, Action::Update, true, true, false),
        // Installiert ist neuer als angeboten. Kein Fehler, aber auch kein
        // Update, deshalb neutral und ausdrücklich als Rückstufung benannt.
        Verdict::Newer => view(Light::Unknown, Action::Downgrade, true, false, true),
    }
}

/// Statuszeile nach der Prüfung. Bewusst nur Anzahlen, keine Namen: die Zeile
/// darf das Fenster nicht breiter ziehen. `None` lässt den Status stehen.
pub fn summary(pending: usize, ahead: usize, installed: usize, any_release: bool) -> Option<String> {
    let mut notes = Vec::new();
    if pending > 0 {
        notes.push(if pending == 1 {
            t("1 Anwendung mit verfügbarem Update", "1 application with an update available").into()
        } else {
            tf("{} Anwendungen mit verfügbarem Update", "{} applications with updates available", &[&pending.to_string()])
        });
    }
    if ahead > 0 {
        notes.push(tf("{} neuer als angeboten", "{} newer than offered", &[&ahead.to_string()]));
    }
    if !notes.is_empty() {
        return Some(notes.join(", ") + ".");
    }
    any_release.then(|| if installed > 0 { t("Alle installierten Anwendungen sind aktuell.", "All installed applications are up to date.") } else { t("Noch keine Anwendung installiert.", "No application installed yet.") }.to_string())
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
            checksum: String::new(),
            urls: Vec::new(),
            lang: None,
        }
    }

    #[test]
    fn rows() {
        let r = release("2.0");
        let v = row_view(true, Some("2.0"), None, None);
        assert_eq!((v.action, v.action_enabled, v.needs_update, v.newer_than_offered), (Action::None, false, false, false));

        let v = row_view(false, None, None, Some(&r));
        assert_eq!(v, RowView { light: Light::Missing, action: Action::Install, action_enabled: true, needs_update: false, newer_than_offered: false });

        let v = row_view(true, Some("2.0"), None, Some(&r));
        assert_eq!(v, RowView { light: Light::Current, action: Action::Current, action_enabled: false, needs_update: false, newer_than_offered: false });

        let v = row_view(true, Some("1.9"), None, Some(&r));
        assert_eq!(v, RowView { light: Light::Outdated, action: Action::Update, action_enabled: true, needs_update: true, newer_than_offered: false });

        let v = row_view(true, Some("2.1"), None, Some(&r));
        assert_eq!(v, RowView { light: Light::Unknown, action: Action::Downgrade, action_enabled: true, needs_update: false, newer_than_offered: true });

        // Installiert, aber Stand unbekannt: zählt wie älter (leerer Build in Python).
        let v = row_view(true, None, None, Some(&r));
        assert_eq!((v.light, v.action, v.needs_update), (Light::Outdated, Action::Update, true));
    }

    /// Installiert, angeboten, Aktion und ob "Alle aktualisieren" die Zeile mitnimmt.
    #[test]
    fn other_language() {
        for (have, a, offer, b, action, update) in [
            ("162.0.2", "de", "162.0.2", "en-US", Action::SwitchLanguage, true),
            ("162.0.1", "de", "162.0.2", "en-US", Action::Update, true),
            ("162.0.3", "de", "162.0.2", "en-US", Action::Downgrade, false),
            ("162.0.2", "de", "162.0.2", "de", Action::Current, false),
            ("164.0a1-20261226123000", "de", "164.0a1-20261226122200", "en-US", Action::SwitchLanguage, true),
            ("164.0a1-20261226122200", "en-US", "164.0a1-20261226123000", "de", Action::SwitchLanguage, true),
            ("164.0a1-20261226123000", "de", "164.0a1-20261226002958", "en-US", Action::Downgrade, false),
            ("164.0a1-20261226003000", "de", "164.0a1-20261225235000", "en-US", Action::SwitchLanguage, true),
            ("164.0a1-20270101003000", "de", "164.0a1-20261231235000", "en-US", Action::SwitchLanguage, true),
            ("164.0a1-20280301003000", "de", "164.0a1-20280229120000", "en-US", Action::Downgrade, false),
            ("164.0a1-20261226002958", "de", "164.0a1-20261226123000", "de", Action::Update, true),
            ("163.0a1-20261226002958", "de", "164.0a1-20261226123000", "fr", Action::Update, true),
            // Neuer und andere Sprache ist vor allem ein Update
            ("164.0a1-20261226002900", "de", "164.0a1-20261228002900", "en-US", Action::Update, true),
        ] {
            let v = row_view(true, Some(have), Some(a), Some(&Release { lang: Some(b.into()), ..release(offer) }));
            assert_eq!((v.action, v.needs_update, v.action_enabled), (action, update, action != Action::Current), "{have} {a} -> {offer} {b}");
        }
    }

    #[test]
    fn summary() {
        assert_eq!(super::summary(2, 1, 5, true).as_deref(), Some("2 Anwendungen mit verfügbarem Update, 1 neuer als angeboten."));
        assert_eq!(super::summary(1, 0, 1, true).as_deref(), Some("1 Anwendung mit verfügbarem Update."));
        assert_eq!(super::summary(0, 2, 2, true).as_deref(), Some("2 neuer als angeboten."));
        assert_eq!(super::summary(0, 0, 1, true).as_deref(), Some("Alle installierten Anwendungen sind aktuell."));
        assert_eq!(super::summary(0, 0, 0, true).as_deref(), Some("Noch keine Anwendung installiert."));
        assert_eq!(super::summary(0, 0, 0, false), None);
    }
}
