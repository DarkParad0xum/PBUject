//! Hilfe ohne Netz. Das Paket einer Sprache bringt nur eigene Unterordner mit, der gemeinsame Teil steckt im großen Paket.
//! LibreOffice erkennt sie am Ordner `help/<Sprache>`, ohne ihn öffnet F1 die Seite im Netz.

use crate::config::{installed, write_installed, Installed, Wish};
use crate::download::{Progress, RemoteFile};
use crate::error::{PortableError, Result};
use crate::install::{app_dir, changed, copy_dir, enough_space, fs_err, lock, Step, Tools, REAL, TEMP};
use crate::packages;
use crate::parts::Part;
use crate::source::Release;
use frameject::i18n::t;
use std::path::{Component, Path, PathBuf};

/// Entpackt, je Sprache ungefähr gleich viel
pub const SIZE: u64 = 34_000_000;
/// Der gemeinsame Teil, fehlt mit dem Beiwerk
pub const SHARED_SIZE: u64 = 11_000_000;

/// Genügt das kleine Paket? Der gemeinsame Teil fehlt, wenn das Beiwerk abgewählt ist und noch keine Hilfe da war.
pub fn can_add(i: &Installed) -> bool {
    i.help.is_some() || !i.dropped.parts.contains(&Part::Extras)
}

/// Was das Hilfepaket mitgebracht hat, in `help/<Sprache>`. Auch das große Paket hat Ordner mit Sprachnamen, etwa die Symbole unter
/// `help/media/icon-themes/cmd/de`. Nach dem Namen allein lässt sich deshalb nichts entfernen.
const LIST: &str = "liboject-dateien.txt";

/// Sprachen, deren Hilfe wir nach `app` gelegt haben.
fn languages(app: &Path) -> Vec<String> {
    folders_with(app, LIST)
}

fn folders_with(app: &Path, file: &str) -> Vec<String> {
    let all = std::fs::read_dir(app.join("help")).into_iter().flatten().flatten();
    all.filter(|e| e.path().join(file).is_file()).filter_map(|e| e.file_name().into_string().ok()).collect()
}

fn list(app: &Path, language: &str) -> PathBuf {
    app.join("help").join(language).join(LIST)
}

/// Die Datei liegt offen da, deshalb zählen nur einfache Pfade unterhalb von `help`.
fn listed(app: &Path, language: &str) -> Vec<String> {
    let text = std::fs::read_to_string(list(app, language)).unwrap_or_default();
    text.lines().filter(|l| Path::new(l).components().all(|c| matches!(c, Component::Normal(_))) && !l.is_empty()).map(String::from).collect()
}

/// Entfernt genau, was mit der Hilfe dieser Sprachen kam, und Ordner, die dadurch leer sind. Die Liste geht zuletzt, dann lässt
/// sich ein gescheiterter Versuch wiederholen.
fn drop_languages(app: &Path, names: &[String]) -> std::io::Result<()> {
    let help = app.join("help");
    for name in names {
        let all = listed(app, name);
        for file in all.iter().map(|f| help.join(f)).chain([list(app, name)]) {
            match std::fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
            // Scheitert, sobald noch etwas darin liegt
            for dir in file.ancestors().skip(1).take_while(|d| *d != help) {
                if std::fs::remove_dir(dir).is_err() {
                    break;
                }
            }
        }
    }
    Ok(())
}

fn files(dir: &Path, prefix: &str, out: &mut Vec<String>) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let name = format!("{prefix}{}", e.file_name().to_string_lossy());
        if e.path().is_dir() {
            files(&e.path(), &format!("{name}/"), out)?;
        } else {
            out.push(name);
        }
    }
    Ok(())
}

/// Packt das Paket nach `temp` aus und legt nur die Hilfe nach `app`.
pub(crate) fn place(pack: &Path, app: &Path, temp: &Path, tools: &Tools, on_progress: Progress) -> Result<()> {
    let stage = temp.join("hilfe");
    (tools.unpack)(pack, &stage, &|f| f.starts_with("help/") && !f.ends_with('/'), on_progress)?;
    let names = folders_with(&stage, "langnames.js");
    let Some(name) = names.first() else {
        return Err(PortableError(t("Im Hilfepaket steckt keine Hilfe.", "The help package contains no help.").into()));
    };
    let (mut new, before) = (Vec::new(), listed(app, name));
    files(&stage.join("help"), "", &mut new).map_err(fs_err)?;
    // Was schon vorher da war, gehört dem großen Paket
    new.retain(|f| before.contains(f) || !app.join("help").join(f).exists());
    // Die Liste zuerst: bricht das Kopieren ab, lässt sich trotzdem alles wieder entfernen
    std::fs::create_dir_all(app.join("help").join(name)).and_then(|()| std::fs::write(list(app, name), new.join("\n"))).map_err(fs_err)?;
    copy_dir(&stage.join("help"), &app.join("help")).map_err(fs_err)
}

/// Holt nur die Hilfe nach. LibreOffice darf dabei laufen.
pub fn add(root: &Path, release: &Release, wish: &Wish, windows: &str, on_step: &mut dyn FnMut(Step)) -> Result<()> {
    add_with(root, release, wish, windows, on_step, &REAL)
}

pub(crate) fn add_with(root: &Path, release: &Release, wish: &Wish, windows: &str, on_step: &mut dyn FnMut(Step), tools: &Tools) -> Result<()> {
    on_step(Step::Checking);
    let app = app_dir(root);
    let Some(language) = wish.help_language(windows) else { return Ok(()) };
    let file: RemoteFile = (tools.help_pack)(release, &language)?;
    let _held = lock(root)?;
    // Erst unter der Sperre: ein anderes Fenster kann inzwischen eine neue Version eingesetzt haben
    let Some(old) = installed(&app).filter(|i| i.version == release.version) else { return Err(changed()) };
    let temp = root.join(TEMP);
    let _ = std::fs::remove_dir_all(&temp);
    let mut run = || -> Result<()> {
        enough_space(root, file.size * 2 + SIZE * 2)?;
        std::fs::create_dir_all(&temp).map_err(fs_err)?;
        let pack = packages::fetch(root, &file, &temp, wish.keep_package, tools.download, &mut |a, b| on_step(Step::Help(a, b)))?;
        // Die Sprache von vorher macht Platz, aber erst wenn die neue geprüft hier liegt
        let before = languages(&app);
        if let Err(e) = place(&pack, &app, &temp, tools, &mut |_, _| {}) {
            let new: Vec<String> = languages(&app).into_iter().filter(|l| !before.contains(l)).collect();
            let _ = drop_languages(&app, &new);
            return Err(e);
        }
        let now = folders_with(&temp.join("hilfe"), "langnames.js");
        let gone: Vec<String> = before.into_iter().filter(|l| !now.contains(l)).collect();
        drop_languages(&app, &gone).map_err(fs_err)?;
        write_installed(&app, &Installed { help: Some(language.clone()), ..old.clone() })
    };
    let result = run();
    let _ = std::fs::remove_dir_all(&temp);
    if result.is_ok() && wish.keep_package {
        packages::tidy(root, &[&release.file, &file]);
    }
    result
}

/// Der Haken ist weg. Ohne Beiwerk geht auch der gemeinsame Teil, sonst passte der Stand nicht zur Auswahl.
pub fn remove(root: &Path) -> Result<()> {
    let app = app_dir(root);
    let _held = lock(root)?;
    let Some(old) = installed(&app).filter(|i| i.help.is_some()) else { return Ok(()) };
    let help = app.join("help");
    if old.dropped.parts.contains(&Part::Extras) {
        std::fs::remove_dir_all(&help).map_err(fs_err)?;
    } else {
        drop_languages(&app, &languages(&app)).map_err(fs_err)?;
    }
    write_installed(&app, &Installed { help: None, ..old })
}
