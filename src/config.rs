//! Launcher-Konfiguration (`launcher.json`) und Aufbau der Kommandozeile.

use crate::error::{PortableError, Result};
use crate::json_out::{read_object, to_python_json, write_file};
use crate::language::{support, wanted, Support, Wanted};
use crate::spec::{AppSpec, ProfileStyle};
use frameject::i18n::tf;
use serde_json::{Map, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Liest die Launcher-Konfiguration und legt sie beim ersten Mal an.
pub fn read_config(spec: &AppSpec, root: &Path) -> Result<Map<String, Value>> {
    let path = root.join(spec.config_filename);
    if !path.is_file() {
        let mut default = Map::new();
        default.insert("user_data_dir".into(), Value::String(spec.default_profile.into()));
        let extra = spec.default_extra_args.iter().map(|a| Value::String((*a).into())).collect();
        default.insert("extra_args".into(), Value::Array(extra));
        // Nicht schreibbar ist kein Fehler, die Standardwerte gelten trotzdem.
        let _ = std::fs::write(&path, to_python_json(&Value::Object(default.clone())));
        return Ok(default);
    }
    let unreadable = |why: String| PortableError(tf("{} konnte nicht gelesen werden:\n{}", "{} could not be read:\n{}", &[spec.config_filename, &why]));
    let bytes = std::fs::read(&path).map_err(|e| unreadable(e.to_string()))?;
    let text = String::from_utf8(bytes).map_err(|e| unreadable(e.to_string()))?;
    // Ein BOM (z. B. vom Windows-Editor) ist kein Fehler.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(PortableError(tf("{} muss ein JSON-Objekt enthalten.", "{} must contain a JSON object.", &[spec.config_filename]))),
        Err(e) => Err(unreadable(e.to_string())),
    }
}

/// Wie `read_config`, legt aber nichts an. Fehlt die Datei oder ist sie kaputt, kommt nichts zurück.
pub fn read_config_quiet(spec: &AppSpec, root: &Path) -> Map<String, Value> {
    read_object(&root.join(spec.config_filename))
}

/// Ändert die Startkonfiguration, alles Übrige bleibt stehen.
pub fn edit_config(spec: &AppSpec, root: &Path, change: impl FnOnce(&mut Map<String, Value>)) -> Result<()> {
    let fail = |e: std::io::Error| PortableError(tf("{} konnte nicht gespeichert werden:\n{}", "{} could not be saved:\n{}", &[spec.config_filename, &e.to_string()]));
    std::fs::create_dir_all(root).map_err(fail)?;
    let mut config = read_config(spec, root)?;
    change(&mut config);
    write_file(&root.join(spec.config_filename), &to_python_json(&Value::Object(config))).map_err(fail)
}

/// Pythons Wahrheitswert eines JSON-Werts (leer, 0, false und null sind falsch).
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `str(arg)` wie in Python: Texte unverändert, Zahlen und Wahrheitswerte als Text.
fn arg_text(v: &Value) -> OsString {
    match v {
        Value::String(s) => OsString::from(s),
        Value::Bool(b) => OsString::from(if *b { "True" } else { "False" }),
        Value::Null => OsString::from("None"),
        other => OsString::from(other.to_string()),
    }
}

/// Baut die Kommandozeile zusammen, ohne Nebenwirkungen auf die Installation.
pub fn build_command(spec: &AppSpec, root: &Path, passthrough: &[OsString]) -> Result<Vec<OsString>> {
    // Bewusst nur die exe prüfen: ein Launcher darf bei laufendem Update
    // nichts zurückverschieben (kein recover_backup).
    let exe = spec.exe_path(root);
    if !exe.is_file() {
        return Err(PortableError(tf(
            "{} ist nicht installiert.\n\nErwartet wurde:\n{}\n\nBitte zuerst '{}' ausführen.",
            "{} is not installed.\n\nExpected at:\n{}\n\nPlease run '{}' first.",
            &[spec.app_name, &exe.display().to_string(), spec.app_title],
        )));
    }
    let config = read_config(spec, root)?;
    let mut command = vec![exe.into_os_string()];

    if let Some(dir) = config.get("user_data_dir").filter(|v| truthy(v)) {
        let Value::String(dir) = dir else {
            return Err(PortableError(tf("\"user_data_dir\" in {} muss ein Text sein.", "\"user_data_dir\" in {} must be a string.", &[spec.config_filename])));
        };
        let mut profile = PathBuf::from(dir);
        if !profile.is_absolute() {
            profile = root.join(profile);
        }
        match spec.profile_style {
            // Chromium erwartet --user-data-dir=<pfad>, Mozilla -profile <pfad>.
            ProfileStyle::Chromium => {
                let mut arg = OsString::from("--user-data-dir=");
                arg.push(profile.as_os_str());
                command.push(arg);
            }
            ProfileStyle::Mozilla => {
                command.push("-profile".into());
                command.push(profile.into_os_string());
            }
        }
    }

    let mut extra: Vec<OsString> = Vec::new();
    if let Some(own) = config.get("extra_args").filter(|v| truthy(v)) {
        let Value::Array(items) = own else {
            return Err(PortableError(tf("\"extra_args\" in {} muss eine Liste sein.", "\"extra_args\" in {} must be a list.", &[spec.config_filename])));
        };
        extra.extend(items.iter().map(arg_text));
    }
    extra.extend(passthrough.iter().cloned());
    // Ein selbst angegebener Parameter geht vor. Ohne Auswahl nimmt der Browser die Sprache von Windows.
    let given = extra.iter().any(|a| a == "--lang" || a.to_string_lossy().starts_with("--lang="));
    if let (Support::Switch, false, Wanted::Code(code)) = (support(spec), given, wanted(spec, root)) {
        command.push(format!("--lang={code}").into());
    }
    command.extend(extra);
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;
    use crate::apps::{BRAVE, THUNDERBIRD};

    fn install(spec: &AppSpec, root: &Path) {
        let app = spec.install_dir(root);
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(spec.exe_path(root), b"").unwrap();
    }

    fn write_config(spec: &AppSpec, root: &Path, text: &str) {
        std::fs::write(root.join(spec.config_filename), text).unwrap();
    }

    fn os(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn language_switch() {
        let base = testdir("config_language");
        let command = |spec: &AppSpec, config: &str, args: &[&str]| -> Vec<String> {
            let root = base.join(spec.folder_name);
            std::fs::create_dir_all(root.join("App")).unwrap();
            std::fs::write(root.join("App").join(spec.exe_name), b"x").unwrap();
            std::fs::write(root.join(spec.config_filename), config).unwrap();
            let args: Vec<OsString> = args.iter().map(Into::into).collect();
            build_command(spec, &root, &args).unwrap()[1..].iter().map(|a| a.to_string_lossy().into_owned()).collect()
        };
        let none: [String; 0] = [];
        assert_eq!(command(&BRAVE, "{}", &[]), none, "nichts gewählt");
        let profile = format!("--user-data-dir={}", base.join("Brave").join("P").display());
        assert_eq!(command(&BRAVE, r#"{"user_data_dir": "P", "language": "fr", "extra_args": ["-x"]}"#, &["https://a"]), [profile.as_str(), "--lang=fr", "-x", "https://a"]);
        assert_eq!(command(&BRAVE, r#"{"language": "fr", "extra_args": ["--lang=pl"]}"#, &[]), ["--lang=pl"]);
        assert_eq!(command(&BRAVE, r#"{"language": "fr"}"#, &["--lang=it"]), ["--lang=it"]);
        assert_eq!(command(&BRAVE, r#"{"language": "../x"}"#, &[]), none);
        std::fs::write(base.join("Portaject.json"), r#"{"ansicht": {"sprache": "en-US"}}"#).unwrap();
        assert_eq!(command(&BRAVE, "{}", &[]), ["--lang=en-US"]);
        // Mozilla und LibreWolf bekommen die Sprache nie als Parameter
        for spec in [&crate::apps::FIREFOX, &crate::apps::LIBREWOLF] {
            assert_eq!(command(spec, r#"{"language": "fr"}"#, &[]), none, "{}", spec.key);
        }
    }

    #[test]
    fn creates_default_config_python_format() {
        let root = testdir("cfg_default");
        install(&THUNDERBIRD, &root);
        let cfg = read_config(&THUNDERBIRD, &root).unwrap();
        assert_eq!(cfg["user_data_dir"], "Profile");
        let text = std::fs::read_to_string(root.join("launcher.json")).unwrap();
        assert_eq!(
            text,
            "{\r\n  \"user_data_dir\": \"Profile\",\r\n  \"extra_args\": [\r\n    \"-no-remote\"\r\n  ]\r\n}\r\n"
        );
    }

    #[test]
    fn chromium_command() {
        let root = testdir("cfg_chromium").join("Browser Für Alle").join("Brave");
        install(&BRAVE, &root);
        let pass = os(&["https://a.b/?x=1&y=2", "C:\\a b\\x.html"]);
        let cmd = build_command(&BRAVE, &root, &pass).unwrap();
        let expected = vec![
            root.join("App").join("brave.exe").into_os_string(),
            OsString::from(format!("--user-data-dir={}", root.join("Profile").display())),
            OsString::from("https://a.b/?x=1&y=2"),
            OsString::from("C:\\a b\\x.html"),
        ];
        assert_eq!(cmd, expected);
    }

    #[test]
    fn mozilla_command_with_absolute_profile_and_extra() {
        let root = testdir("cfg_mozilla");
        install(&THUNDERBIRD, &root);
        write_config(&THUNDERBIRD, &root, r#"{"user_data_dir": "D:\\P", "extra_args": ["-no-remote", 5]}"#);
        let cmd = build_command(&THUNDERBIRD, &root, &[]).unwrap();
        let exe = THUNDERBIRD.exe_path(&root).into_os_string();
        assert_eq!(cmd, [exe, "-profile".into(), "D:\\P".into(), "-no-remote".into(), "5".into()]);
    }

    #[test]
    fn null_profile_and_errors() {
        let root = testdir("cfg_errors");
        install(&BRAVE, &root);
        let exe = BRAVE.exe_path(&root).into_os_string();

        write_config(&BRAVE, &root, r#"{"user_data_dir": null, "extra_args": []}"#);
        assert_eq!(build_command(&BRAVE, &root, &[]).unwrap(), [exe.clone()]);

        write_config(&BRAVE, &root, r#"{"extra_args": "x"}"#);
        let e = build_command(&BRAVE, &root, &[]).unwrap_err();
        assert_eq!(e.0, "\"extra_args\" in launcher.json muss eine Liste sein.");

        write_config(&BRAVE, &root, "[]");
        let e = build_command(&BRAVE, &root, &[]).unwrap_err();
        assert_eq!(e.0, "launcher.json muss ein JSON-Objekt enthalten.");

        write_config(&BRAVE, &root, "kein json");
        let e = build_command(&BRAVE, &root, &[]).unwrap_err();
        assert!(e.0.starts_with("launcher.json konnte nicht gelesen werden:\n"));

        let leer = testdir("cfg_missing_exe");
        let e = build_command(&BRAVE, &leer, &[]).unwrap_err();
        assert!(e.0.starts_with("Brave ist nicht installiert."));
        assert!(!leer.join("launcher.json").exists());
    }
}
