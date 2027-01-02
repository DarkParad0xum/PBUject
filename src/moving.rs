//! Was beim Umstellen eines Hauptordners mitkommt: Starter, Einzel-Updater und Startkonfiguration. Installation und Profil verschiebt
//! Portaject nie.

use crate::apps;
use crate::folders::GUESTS;
use crate::install::{apply_folder_icon, clear_attributes, renew_starters};
use office::places::{self, BACK};
use std::fs;
use std::io::Result;
use std::path::Path;

/// Was Portaject selbst in einen Hauptordner legt.
struct Own {
    /// Aus dem Paket, ohne sie geht dort nichts
    programs: Vec<String>,
    configs: Vec<&'static str>,
    /// Starter der Kanäle, sie kommen mit deren Installation wieder
    extra: Vec<&'static str>,
}

fn family(name: &str) -> impl Iterator<Item = &'static crate::spec::AppSpec> + '_ {
    apps::all().filter(move |s| s.folder_name == name)
}

/// Standardordner aller Anwendungen.
pub fn names() -> impl Iterator<Item = &'static str> {
    apps::all().filter(|s| s.channel.is_none()).map(|s| s.folder_name).chain(GUESTS)
}

pub fn updater(name: &str) -> String {
    format!("Portable {name} Updater.exe")
}

/// Programm, das dem Hauptordner sein Symbol gibt. Es liegt schon vor der Installation da.
pub fn symbol(name: &str) -> String {
    if GUESTS.contains(&name) { updater(name) } else { format!("{name} Portable.exe") }
}

/// Ein Symbol, das schon da ist, bleibt.
pub(crate) fn add_symbol(name: &str, root: &Path) {
    if !root.join("desktop.ini").exists() && root.join(symbol(name)).is_file() {
        apply_folder_icon(root, &symbol(name));
    }
}

fn own(name: &str) -> Own {
    let mut o = Own { programs: vec![updater(name)], configs: family(name).map(|s| s.config_filename).collect(), extra: family(name).flat_map(|s| s.starters.iter().copied()).collect() };
    if GUESTS.contains(&name) {
        o.configs.push(office::config::FILE);
    } else {
        o.programs.push(symbol(name));
    }
    o
}

pub(crate) fn same_content(a: &Path, b: &Path) -> bool {
    let size = |p: &Path| fs::metadata(p).map(|m| m.len()).ok();
    size(a).is_some() && size(a) == size(b) && fs::read(a).is_ok_and(|a| fs::read(b).is_ok_and(|b| a == b))
}

/// Liegt entweder ganz da oder gar nicht, auch wenn Portaject mittendrin endet.
fn copy(from: &Path, to: &Path) -> Result<()> {
    let mut near = to.as_os_str().to_owned();
    near.push(".neu");
    let done = fs::copy(from, &near).and_then(|_| fs::rename(&near, to));
    if done.is_err() {
        let _ = fs::remove_file(&near);
    }
    done
}

/// Derselbe Ordner unter zwei Namen, etwa über eine Freigabe? Die Pfade verraten es nicht immer.
fn one_place(a: &Path, b: &Path) -> bool {
    let probe = format!("portaject-{}.tmp", std::process::id());
    if places::same(a, b) || fs::write(a.join(&probe), "").is_err() {
        return true;
    }
    let both = b.join(&probe).exists();
    let _ = fs::remove_file(a.join(&probe));
    both
}

/// Schritt nach dem Speichern: Starter der Kanäle, die am neuen Ort schon liegen, dann das leere Gerüst am alten weg.
pub fn finish(name: &str, old: &Path, new: &Path) {
    for spec in family(name).filter(|s| s.exe_path(new).is_file()) {
        renew_starters(spec, new);
    }
    drop_empty(name, old, new);
}

/// Bringt Programme und Startkonfiguration von `old` nach `new`. Eine Konfiguration, die es dort schon gibt, gilt.
pub fn bring(name: &str, old: &Path, new: &Path) -> Result<()> {
    if places::same(old, new) {
        return Ok(());
    }
    fs::create_dir_all(new)?;
    let o = own(name);
    for f in &o.programs {
        let (from, to) = (old.join(f), new.join(f));
        if from.is_file() && !same_content(&from, &to) {
            copy(&from, &to)?;
        }
    }
    for f in &o.configs {
        let (from, to) = (old.join(f), new.join(f));
        if from.is_file() && !to.exists() {
            copy(&from, &to)?;
        }
    }
    add_symbol(name, new);
    Ok(())
}

/// Entfernt `old`, wenn dort nur noch das leere Gerüst liegt und alles davon auch in `new` steht. Sonst bleibt alles: eine Installation
/// dort braucht ihren Starter, Verknüpfungen zeigen darauf.
fn drop_empty(name: &str, old: &Path, new: &Path) {
    if !old.is_dir() || one_place(new, old) {
        return;
    }
    let Ok(files) = fs::read_dir(old) else { return };
    let o = own(name);
    let kept: Vec<&str> = o.programs.iter().map(String::as_str).chain(o.configs.iter().copied()).collect();
    let loose: Vec<&str> = ["desktop.ini", BACK].into();
    // Ein Kanal, der am neuen Ort liegt, braucht dort erst seinen Starter
    let needed = |f: &str| !new.join(f).is_file() && family(name).any(|s| s.starters.iter().any(|x| x.eq_ignore_ascii_case(f)) && s.exe_path(new).is_file());
    let is = |f: &str, all: &[&str]| all.iter().any(|a| a.eq_ignore_ascii_case(f));
    let mut gone = Vec::new();
    for f in files {
        let Ok(f) = f else { return };
        let text = f.file_name().to_string_lossy().into_owned();
        let ours = is(&text, &kept) && same_content(&f.path(), &new.join(&text)) || is(&text, &loose) || is(&text, &o.extra) && !needed(&text);
        if !ours || !f.path().is_file() {
            return;
        }
        gone.push(f.path());
    }
    // Ein laufendes Programm lässt sich nicht löschen, dann bleibt der Rest für den nächsten Start
    gone.sort_by_key(|p| !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")));
    if gone.iter().all(|p| fs::remove_file(p).is_ok()) {
        // Der Schreibschutz gehört zum Ordnersymbol
        clear_attributes(old);
        let _ = fs::remove_dir(old);
    }
}

/// `settle_all` kann noch auf eine Freigabe warten, während im Fenster schon umgestellt wird.
pub fn lock() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// [`settle_all`] beim Start. Antwortet ein Laufwerk nicht, geht das Fenster trotzdem auf.
pub fn settle_soon(base: &Path) {
    let (tx, rx) = std::sync::mpsc::channel();
    let base = base.to_path_buf();
    let started = std::thread::Builder::new().spawn(move || {
        settle_all(&base);
        let _ = tx.send(());
    });
    if started.is_ok() {
        let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
    }
}

/// Beim Start der Übersicht: ein neues Paket legt seine Dateien in die Standardordner, von dort kommen sie in die eingetragenen. Fehlt
/// ein Hauptordner, etwa mit seinem Laufwerk, bleibt alles, wie es ist.
pub fn settle_all(base: &Path) {
    let _one = lock();
    for name in names().filter(|n| places::own(base, n).is_some()) {
        let (old, new) = (base.join(name), places::root(base, name));
        if !new.is_dir() || places::same(&old, &new) {
            continue;
        }
        let _ = places::link_back(base, &new);
        if !old.is_dir() || bring(name, &old, &new).is_ok() {
            finish(name, &old, &new);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::testdir;

    fn put(dir: &Path, files: &[(&str, &str)]) {
        fs::create_dir_all(dir).unwrap();
        for (f, text) in files {
            fs::write(dir.join(f), text).unwrap();
        }
    }

    fn list(dir: &Path) -> Vec<String> {
        let mut all: Vec<String> = fs::read_dir(dir).into_iter().flatten().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect();
        all.sort();
        all
    }

    const PACKAGE: [(&str, &str); 3] = [("Brave Portable.exe", "s1"), ("Portable Brave Updater.exe", "u1"), ("desktop.ini", "x")];

    #[test]
    fn names_match_the_package() {
        let script = include_str!("../build.ps1");
        for name in names() {
            assert!(script.contains(&format!("Exe = '{}'", updater(name))), "{name}");
            for f in own(name).programs {
                assert!(script.contains("IconResource=$($a.Exe),0") && script.contains(&format!("Dir = '{name}'")) && script.contains(&format!("Exe = '{f}'")), "{f}");
            }
        }
    }

    #[test]
    fn empty_shell_moves_along() {
        let all = testdir("moving_shell");
        let (base, far) = (all.join("Portaject"), all.join("Internet").join("Brave_portable"));
        let old = base.join("Brave");
        put(&old, &PACKAGE);
        put(&old, &[("launcher.json", r#"{"extra_args": ["--x"]}"#), ("Brave Beta Portable.exe", "b")]);
        bring("Brave", &old, &far).unwrap();
        crate::install::apply_folder_icon(&old, r"App\brave.exe");
        drop_empty("Brave", &old, &far);
        assert_eq!(list(&far), ["Brave Portable.exe", "Portable Brave Updater.exe", "desktop.ini", "launcher.json"]);
        assert!(fs::read_to_string(far.join("desktop.ini")).unwrap().contains("IconResource=Brave Portable.exe,0"));
        assert!(!old.exists(), "auch mit Schreibschutz: {:?}", list(&old));
    }

    #[test]
    fn whatever_else_is_there_stays() {
        let all = testdir("moving_stays");
        let (old, far) = (all.join("Brave"), all.join("weit"));
        put(&old, &PACKAGE);
        put(&old.join("Profile"), &[("x", "wichtig")]);
        bring("Brave", &old, &far).unwrap();
        drop_empty("Brave", &old, &far);
        assert_eq!(list(&old), ["Brave Portable.exe", "Portable Brave Updater.exe", "Profile", "desktop.ini"]);
        // Auch eine Startkonfiguration, die am neuen Ort anders lautet
        let old = all.join("zwei");
        put(&old, &PACKAGE);
        put(&old, &[("launcher.json", "alt")]);
        put(&far, &[("launcher.json", "neu")]);
        bring("Brave", &old, &far).unwrap();
        drop_empty("Brave", &old, &far);
        assert_eq!((fs::read_to_string(far.join("launcher.json")).unwrap().as_str(), list(&old).len()), ("neu", 4));
    }

    /// Schon von Hand verschoben, erst danach umgestellt.
    #[test]
    fn channel_starters_are_not_lost() {
        let all = testdir("moving_channel");
        let (base, far) = (all.join("Portaject"), all.join("weit"));
        let old = base.join("Brave");
        put(&old, &PACKAGE);
        put(&old, &[("Brave Beta Portable.exe", "b")]);
        put(&far.join("Beta"), &[("brave.exe", "x")]);
        bring("Brave", &old, &far).unwrap();
        places::save(&base, "Brave", &far.to_string_lossy()).unwrap();
        places::link_back(&base, &far).unwrap();
        finish("Brave", &old, &far);
        assert!(old.join("Brave Beta Portable.exe").is_file(), "ohne Bin\\Starter gibt es keinen neuen");
        put(&base.join("Bin").join("Starter"), &[("Brave Beta Portable.exe", "b")]);
        finish("Brave", &old, &far);
        assert!(far.join("Brave Beta Portable.exe").is_file() && !old.exists());
    }

    #[test]
    fn one_folder_under_two_names() {
        let all = testdir("moving_names");
        assert!(one_place(&all, &all.join("x").join("..")) && !one_place(&all, &all.join("..")));
        assert!(list(&all).is_empty(), "{:?}", list(&all));
    }

    #[test]
    fn a_new_package_reaches_the_far_folder() {
        let all = testdir("moving_package");
        let (base, far) = (all.join("Portaject"), all.join("weit"));
        put(&base.join("Brave"), &PACKAGE);
        places::save(&base, "Brave", &far.to_string_lossy()).unwrap();
        settle_all(&base);
        assert!(base.join("Brave").is_dir() && !far.exists(), "fehlt der Ordner, bleibt alles");
        put(&far, &[("Brave Portable.exe", "s0"), ("Portable Brave Updater.exe", "u0")]);
        put(&far.join("App"), &[("brave.exe", "x")]);
        put(&far.join("Beta"), &[("brave.exe", "x")]);
        put(&base.join("Bin").join("Starter"), &[("Brave Beta Portable.exe", "b1")]);
        settle_all(&base);
        let text = |f: &str| fs::read_to_string(far.join(f)).unwrap();
        assert_eq!((text("Brave Portable.exe"), text("Portable Brave Updater.exe"), text("Brave Beta Portable.exe")), ("s1".into(), "u1".into(), "b1".into()));
        assert!(!base.join("Brave").exists());
        assert_eq!(places::base(&far), base);
    }
}
