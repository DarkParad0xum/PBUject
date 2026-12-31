//! Vorgaben für Firefox und alles daraus in `distribution\policies.json`. Geschrieben werden sie vor jedem Start, denn der
//! Programmordner wird bei jeder Aktualisierung ersetzt. Das Selbst-Update schaltet schon `install` ab.

use crate::json_out::{read_object, update_object};
use crate::language::{self, Support};
use crate::spec::{AppSpec, ProfileStyle};
use serde_json::{json, Map, Value};
use std::path::Path;

/// Beim ersten Start legt der Browser eine Verknüpfung "Privater Modus" ins Startmenü und lässt Windows fragen, ob er an die
/// Taskleiste soll. Beides zeigt auf seine exe und startet ohne das portable Profil. Die erste Angabe heißt "schon erledigt", die
/// zweite unterdrückt die Frage (`StartupOSIntegration.sys.mjs` und `MessagingTargetingConstants.sys.mjs`, gelesen am 31.12.2026).
const NO_OWN_LINKS: [&str; 2] = ["browser.privacySegmentation.createdShortcut", "browser.bypassAutoTriggerActions"];

/// Thunderbird tut nichts davon.
fn browser(spec: &AppSpec) -> bool {
    spec.profile_style == ProfileStyle::Mozilla && spec.category == crate::apps::Category::Browser
}

/// Ergänzt `rules`. Was dort schon anders steht, bleibt, nur die Sprache gibt Portaject vor.
fn complete(rules: &mut Map<String, Value>, language: Option<String>) {
    // Waterfox und Zen starten sonst englisch. Sie übernehmen die Sprache nur, wenn sich die Vorgabe geändert hat, wer sie im
    // Browser selbst umstellt, behält also seine Wahl.
    if let Some(code) = language {
        rules.insert("RequestedLocales".into(), json!([code]));
    }
    if let Some(prefs) = rules.entry("Preferences").or_insert_with(|| json!({})).as_object_mut() {
        for name in NO_OWN_LINKS {
            prefs.entry(name).or_insert_with(|| json!({ "Value": true, "Status": "default" }));
        }
    }
}

pub fn write(spec: &AppSpec, root: &Path) -> std::io::Result<()> {
    if !browser(spec) {
        return Ok(());
    }
    let folder = spec.install_dir(root).join("distribution");
    let file = folder.join("policies.json");
    let all = read_object(&file);
    let readable = || std::fs::read_to_string(&file).is_ok_and(|s| serde_json::from_str::<Map<String, Value>>(s.trim_start_matches('\u{feff}')).is_ok());
    if all.is_empty() && file.exists() && !readable() {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let have = all.get("policies").cloned().unwrap_or_else(|| json!({}));
    let mut want = have.clone();
    let rules = want.as_object_mut().ok_or(std::io::ErrorKind::InvalidData)?;
    complete(rules, (language::support(spec) == Support::Policy).then(|| language::for_package(spec, root)));
    if want == have {
        return Ok(());
    }
    // Nur dieser eine Ordner: fehlt der Programmordner, wird er gerade ausgetauscht und darf nicht neu entstehen
    if !folder.is_dir() {
        std::fs::create_dir(&folder)?;
    }
    update_object(&file, |all| {
        all.insert("policies".into(), want);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{FIREFOX, THUNDERBIRD, ZEN};
    use crate::testutil::testdir;

    #[test]
    fn language_and_links() {
        let root = testdir("policy_zen");
        assert!(write(&ZEN, &root).is_err() && !root.join("App").exists(), "kein halber Programmordner");
        std::fs::create_dir(root.join("App")).unwrap();
        std::fs::write(root.join("launcher.json"), r#"{"language": "fr"}"#).unwrap();
        write(&ZEN, &root).unwrap();
        let file = root.join("App/distribution/policies.json");
        let rules = read_object(&file)["policies"].clone();
        assert_eq!(rules["RequestedLocales"], json!(["fr"]));
        assert_eq!(rules["Preferences"][NO_OWN_LINKS[0]], json!({"Value": true, "Status": "default"}));
        assert_eq!(rules["Preferences"].as_object().unwrap().len(), 2);
        // Unverändert wird nicht geschrieben, das ginge auf einem schreibgeschützten Stick schief
        let before = std::fs::metadata(&file).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        write(&ZEN, &root).unwrap();
        assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), before);
        std::fs::write(&file, "{}").unwrap();
        write(&ZEN, &root).unwrap();
        assert_eq!(read_object(&file)["policies"], rules, "leer ist nicht kaputt");
        std::fs::write(&file, "kaputt").unwrap();
        assert!(write(&ZEN, &root).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "kaputt");
    }

    #[test]
    fn own_rules_stay() {
        let root = testdir("policy_firefox");
        let file = root.join("App/distribution/policies.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, r#"{"policies": {"DisableAppUpdate": true, "Preferences": {"browser.bypassAutoTriggerActions": {"Value": false}, "x": 1}}}"#).unwrap();
        write(&FIREFOX, &root).unwrap();
        let rules = read_object(&file)["policies"].clone();
        assert_eq!((&rules["DisableAppUpdate"], rules.get("RequestedLocales")), (&json!(true), None), "die Sprache steckt im Paket");
        assert_eq!((&rules["Preferences"]["browser.bypassAutoTriggerActions"], &rules["Preferences"]["x"]), (&json!({"Value": false}), &json!(1)));
        assert!(rules["Preferences"].get(NO_OWN_LINKS[0]).is_some());
        let mail = testdir("policy_thunderbird");
        std::fs::create_dir(mail.join("App")).unwrap();
        write(&THUNDERBIRD, &mail).unwrap();
        assert!(!mail.join("App/distribution").exists());
    }
}
