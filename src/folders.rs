//! Eigene Ordner für Programm und Profil, gespeichert in der Startkonfiguration des Eintrags
//! (`launcher.json`), die Starter, Einzel-Updater und Übersicht ohnehin lesen.
//!
//! Der Programmordner wird bei jeder Aktualisierung komplett ersetzt. Ein eigener wird deshalb nur
//! angenommen, wenn er fehlt, leer ist oder schon diese Anwendung enthält.

use crate::config::edit_config;
use crate::error::{PortableError, Result};
use crate::json_out::read_object;
use crate::spec::AppSpec;
use frameject::i18n::{t, tf};
use office::places::{self, tidy};
use serde_json::Value;
use std::path::{Component, Path, PathBuf, Prefix};

const APP_KEY: &str = "app_dir";
const PROFILE_KEY: &str = "user_data_dir";

/// Ordner neben den Browsern, die einer Anwendung mit eigenem Fenster gehören. Sie tauscht darin selbst aus.
pub const GUESTS: [&str; 1] = ["LibreOffice"];

/// Wie eingetragen, relativ zum Ordner der Anwendung oder absolut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    pub app: String,
    /// Leer: die Anwendung nimmt ihr eigenes Profil.
    pub profile: String,
}

impl Folders {
    pub fn standard(spec: &AppSpec) -> Folders {
        Folders { app: spec.install_dirname.into(), profile: spec.default_profile.into() }
    }
}

/// Eine Zeile mit ihrem Ordner und den Angaben dazu.
pub struct Entry {
    pub spec: &'static AppSpec,
    pub root: PathBuf,
    /// Ordner der Übersicht
    pub base: PathBuf,
    /// Hauptordner von LibreOffice, für alle tabu
    pub guest: PathBuf,
    /// Der Hauptordner ist selbst gewählt, dort kann schon etwas anderes liegen
    pub chosen: bool,
    pub folders: Folders,
}

impl Entry {
    pub fn new(spec: &'static AppSpec, root: PathBuf, base: &Path) -> Entry {
        let mut e = Entry { spec, folders: load(spec, &root), root: PathBuf::new(), base: base.into(), guest: places::root(base, GUESTS[0]), chosen: false };
        // Ein von Hand umbenannter Ordner steht nicht in der Datei, sein `App` gehörte schon immer uns
        let listed = places::own(base, spec.folder_name).is_some() && places::same(&places::root(base, spec.folder_name), &root);
        e.settle(root);
        e.chosen &= listed;
        e
    }

    /// Stellt den Hauptordner um, noch ohne ihn zu speichern.
    pub fn settle(&mut self, root: PathBuf) {
        self.chosen = parts(&root) != parts(&self.base.join(self.spec.folder_name));
        self.root = root;
    }
}

/// Hauptordner einer Anwendung, wie eingetragen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Main {
    /// Standardordner neben der Übersicht
    pub name: &'static str,
    pub dir: String,
}

impl Main {
    pub fn load(name: &'static str, base: &Path) -> Main {
        let dir = places::own(base, name).unwrap_or_else(|| name.into());
        // Ohne Laufwerk gespeichert, gezeigt wird der ganze Pfad
        let short = Path::new(&dir).components().all(|c| matches!(c, Component::Normal(_)));
        Main { name, dir: if short { dir } else { tidy(&base.join(dir)).to_string_lossy().into_owned() } }
    }

    pub fn path(&self, base: &Path) -> PathBuf {
        tidy(&base.join(self.dir.trim()))
    }
}

fn own_app_dir(spec: &AppSpec, root: &Path) -> Option<String> {
    let config = read_object(&root.join(spec.config_filename));
    config.get(APP_KEY).and_then(Value::as_str).map(str::trim).filter(|d| !d.is_empty()).map(String::from)
}

/// Programmordner, ohne eigene Angabe der übliche.
pub fn app_dir(spec: &AppSpec, root: &Path) -> PathBuf {
    tidy(&root.join(own_app_dir(spec, root).as_deref().unwrap_or(spec.install_dirname)))
}

fn beside(dir: &Path, suffix: &str) -> PathBuf {
    let mut name = tidy(dir).into_os_string();
    name.push(suffix);
    name.into()
}

/// Hier liegt während des Austauschs der alte Stand.
pub fn backup_dir(app: &Path) -> PathBuf {
    beside(app, ".alt")
}

/// Hier wird der neue Stand auf dem Ziellaufwerk bereitgelegt.
pub fn staging_dir(app: &Path) -> PathBuf {
    beside(app, ".neu")
}

/// Wem ein Programmordner laut seiner Zustandsdatei gehört.
pub fn owner(spec: &AppSpec, dir: &Path) -> Option<String> {
    read_object(&dir.join(spec.state_filename)).get("app").and_then(Value::as_str).map(String::from)
}

/// Steht in jedem Arbeitsordner, den Portaject anlegt.
pub const TEMP_MARK: &str = "portaject";

pub fn load(spec: &AppSpec, root: &Path) -> Folders {
    let path = root.join(spec.config_filename);
    let mut out = Folders::standard(spec);
    if path.is_file() {
        out.profile = read_object(&path).get(PROFILE_KEY).and_then(Value::as_str).unwrap_or_default().into();
    }
    if let Some(dir) = own_app_dir(spec, root) {
        out.app = dir;
    }
    out
}

/// Ändert nur die beiden Angaben. Verschoben wird nichts.
pub fn save(spec: &AppSpec, root: &Path, folders: &Folders) -> Result<()> {
    let (app, profile) = (folders.app.trim(), folders.profile.trim());
    edit_config(spec, root, |config| {
        config.insert(PROFILE_KEY.into(), if profile.is_empty() { Value::Null } else { Value::String(profile.into()) });
        if app == spec.install_dirname {
            config.shift_remove(APP_KEY);
        } else {
            config.insert(APP_KEY.into(), Value::String(app.into()));
        }
    })
}

/// Pfadteile ohne `.` und `..`, klein geschrieben, zum Vergleichen.
fn parts(path: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in path.components() {
        match c {
            Component::CurDir | Component::RootDir => {}
            Component::ParentDir => {
                if out.len() > 1 {
                    out.pop();
                }
            }
            // `\\?\D:` und `D:` sind dasselbe Laufwerk
            Component::Prefix(p) => out.push(match p.kind() {
                Prefix::Disk(d) | Prefix::VerbatimDisk(d) => format!("{}:", (d as char).to_ascii_lowercase()),
                Prefix::UNC(a, b) | Prefix::VerbatimUNC(a, b) => format!(r"\\{}\{}", a.to_string_lossy(), b.to_string_lossy()).to_lowercase(),
                _ => p.as_os_str().to_string_lossy().to_lowercase(),
            }),
            // Windows lässt Punkte und Leerzeichen am Ende weg
            Component::Normal(n) => out.push(n.to_string_lossy().trim_end_matches(['.', ' ']).to_lowercase()),
        }
    }
    out
}

/// Einer liegt im anderen, oder beide sind derselbe.
fn overlap(a: &Path, b: &Path) -> bool {
    let (a, b) = (parts(a), parts(b));
    a.starts_with(&b) || b.starts_with(&a)
}

fn unusable(text: &str) -> bool {
    let path = Path::new(text);
    let drive_relative = matches!(path.components().next(), Some(Component::Prefix(_))) && !path.is_absolute();
    let after_drive = text.strip_prefix(r"\\?\").unwrap_or(text);
    let colon = after_drive.char_indices().any(|(i, c)| c == ':' && i != 1);
    drive_relative || colon || after_drive.chars().any(|c| c.is_control() || r#"<>"|?*"#.contains(c))
}

/// Löst Junctions, Verknüpfungen und Netzlaufwerke auf, soweit der Pfad schon existiert.
fn resolve(path: &Path) -> PathBuf {
    let path = tidy(path);
    for known in path.ancestors() {
        if let Ok(real) = std::fs::canonicalize(known) {
            return path.strip_prefix(known).map_or(real.clone(), |rest| real.join(rest));
        }
    }
    path
}

/// Fremder Inhalt, der beim Aktualisieren verloren ginge.
fn holds_foreign_files(spec: &AppSpec, dir: &Path) -> bool {
    if !dir.exists() {
        return false;
    }
    let empty = std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_none());
    !empty && owner(spec, dir).as_deref() != Some(spec.key)
}

impl Entry {
    fn app(&self) -> PathBuf {
        tidy(&self.root.join(self.folders.app.trim()))
    }

    fn profile(&self) -> Option<PathBuf> {
        Some(self.folders.profile.trim()).filter(|p| !p.is_empty()).map(|p| self.root.join(p))
    }

    /// Gehört der Ordner einer Anwendung, die nicht unter `all` steht?
    fn guest(&self, dir: &Path, place: Place) -> Option<String> {
        overlap(dir, &place.at(&self.guest)).then(|| tf("Dieser Ordner gehört {}.", "This folder belongs to {}.", &[GUESTS[0]]))
    }

    /// Alles, was eine Installation löscht oder ersetzt.
    fn cleared(&self) -> [PathBuf; 4] {
        let app = self.app();
        [backup_dir(&app), staging_dir(&app), self.root.join(self.spec.temp_dirname), app]
    }
}

/// Wie gründlich verglichen wird.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// Beim Tippen: nur der Text, ein halb eingegebener Netzwerkpfad hielte das Fenster an
    Typed,
    /// Die wirklichen Orte
    Real,
}

impl Place {
    fn at(self, path: &Path) -> PathBuf {
        if self == Place::Real { resolve(path) } else { tidy(path) }
    }

    pub fn may_look(self, path: &Path) -> bool {
        self == Place::Real || !path.to_string_lossy().starts_with(r"\\")
    }
}

/// Was am Hauptordner `i` nicht geht.
pub fn main_problem(all: &[Main], i: usize, base: &Path, place: Place) -> Option<String> {
    let me = all.get(i)?;
    if me.dir.trim().is_empty() {
        return Some(t("Der Hauptordner fehlt.", "The main folder is missing.").into());
    }
    if unusable(me.dir.trim()) {
        return Some(t("Der Hauptordner ist kein gültiger Pfad.", "The main folder is not a valid path.").into());
    }
    let path = place.at(&me.path(base));
    if parts(&path).len() < 2 {
        return Some(t("Der Hauptordner darf kein ganzes Laufwerk sein.", "The main folder must not be a whole drive.").into());
    }
    let own = place.at(base);
    if parts(&own).starts_with(&parts(&path)) || overlap(&path, &own.join("Bin")) {
        return Some(t("Hier liegt Portaject selbst.", "This is where Portaject itself is located.").into());
    }
    if let Some((_, other)) = all.iter().enumerate().find(|(j, o)| *j != i && overlap(&path, &place.at(&o.path(base)))) {
        return Some(tf("Der Hauptordner überschneidet sich mit dem von {}.", "The main folder overlaps with that of {}.", &[other.name]));
    }
    // Auch umgezogen: ein neues Paket legt dort wieder dessen Dateien ab, und beide läsen dieselbe `launcher.json`
    let theirs = |n: &&str| overlap(&path, &own.join(n)) || place.may_look(&path) && path.join(crate::moving::updater(n)).is_file();
    let owner = crate::moving::names().filter(|n| *n != me.name).find(theirs)?;
    Some(tf("Dieser Ordner gehört {}.", "This folder belongs to {}.", &[owner]))
}

/// Ob die Zeile LibreOffice in die Quere kommt.
pub fn guest_problem(e: &Entry, place: Place) -> Option<String> {
    e.guest(&place.at(&e.app()), place).or_else(|| e.guest(&place.at(&e.profile()?), place))
}

/// Was an den Ordnern der Zeile `i` nicht geht, auch im Zusammenspiel mit den anderen.
pub fn problem(all: &[Entry], i: usize) -> Option<String> {
    check(all, i, Place::Real)
}

pub fn check(all: &[Entry], i: usize, place: Place) -> Option<String> {
    let me = all.get(i)?;
    if unusable(me.folders.profile.trim()) {
        return Some(t("Der Profilordner ist kein gültiger Pfad.", "The profile folder is not a valid path.").into());
    }
    if let Some(text) = app_problem(all, i, place) {
        return Some(text);
    }
    let profile = place.at(&me.profile()?);
    if let Some(text) = me.guest(&profile, place) {
        return Some(text);
    }
    for (_, other) in all.iter().enumerate().filter(|(j, _)| *j != i) {
        let name = other.spec.app_name;
        if other.cleared().iter().any(|p| overlap(&profile, &place.at(p))) {
            return Some(tf("Der Profilordner überschneidet sich mit dem App-Ordner von {}.", "The profile folder overlaps with the app folder of {}.", &[name]));
        }
        if other.profile().is_some_and(|p| overlap(&profile, &place.at(&p))) {
            return Some(tf("Den Profilordner benutzt schon {}.", "The profile folder is already used by {}.", &[name]));
        }
    }
    None
}

/// Nur was beim Installieren verloren ginge.
fn app_problem(all: &[Entry], i: usize, place: Place) -> Option<String> {
    let me = all.get(i)?;
    let app_text = me.folders.app.trim();
    if app_text.is_empty() {
        return Some(t("Der App-Ordner fehlt.", "The app folder is missing.").into());
    }
    if unusable(app_text) {
        return Some(t("Der App-Ordner ist kein gültiger Pfad.", "The app folder is not a valid path.").into());
    }
    let app = place.at(&me.app());
    if parts(&app).len() < 2 {
        return Some(t("Der App-Ordner darf kein ganzes Laufwerk sein.", "The app folder must not be a whole drive.").into());
    }
    if parts(&place.at(&me.root)).starts_with(&parts(&app)) {
        return Some(t("Der App-Ordner darf nicht der Ordner der Anwendung sein oder ihn enthalten.", "The app folder must not be the folder of the application or contain it.").into());
    }
    if overlap(&app, &place.at(&me.root.join(me.spec.temp_dirname))) {
        return Some(t("Diesen Ordner braucht Portaject beim Herunterladen.", "Portaject needs this folder for downloading.").into());
    }
    if let Some(text) = me.guest(&app, place) {
        return Some(text);
    }
    let mine = me.cleared().map(|p| place.at(&p));
    let hits = |path: &Path| mine.iter().any(|p| overlap(p, path));
    for (j, other) in all.iter().enumerate() {
        let name = other.spec.app_name;
        if other.profile().is_some_and(|p| hits(&place.at(&p))) {
            return Some(tf("App-Ordner und Profil von {} überschneiden sich. Beim Aktualisieren ginge das Profil verloren.", "The app folder and the profile of {} overlap. The profile would be lost when updating.", &[name]));
        }
        if j != i && other.cleared().iter().any(|p| hits(&place.at(p))) {
            return Some(tf("Den App-Ordner benutzt schon {}.", "The app folder is already used by {}.", &[name]));
        }
    }
    if !place.may_look(&app) {
        return None;
    }
    // Nur `App` im Ordner der Anwendung gehörte schon immer uns, in einem Ordner namens `Beta` oder an einem eigenen Ort kann etwas Eigenes liegen
    let ours = !me.chosen && me.spec.channel.is_none() && parts(&me.app()) == parts(&me.root.join(me.spec.install_dirname));
    let app = me.app();
    let checked = if ours { vec![staging_dir(&app)] } else { vec![app.clone(), backup_dir(&app), staging_dir(&app)] };
    let temp = me.root.join(me.spec.temp_dirname);
    let foreign = checked.into_iter().find(|d| holds_foreign_files(me.spec, d)).or_else(|| Some(temp).filter(|t| me.chosen && t.is_dir() && !t.join(TEMP_MARK).is_file()))?;
    Some(tf("In '{}' liegen andere Dateien. Beim Aktualisieren gingen sie verloren.", "'{}' contains other files. They would be lost when updating.", &[&foreign.display().to_string()]))
}

/// Vor jeder Installation, denn die Dateien lassen sich auch von Hand ändern.
pub fn check_target(spec: &'static AppSpec, root: &Path) -> Result<()> {
    let base = &places::base(root);
    let place_of = |s: &AppSpec| if s.folder_name == spec.folder_name { root.to_path_buf() } else { s.app_dir(base) };
    let all: Vec<Entry> = crate::apps::all().map(|s| (s, place_of(s))).map(|(spec, root)| Entry::new(spec, root, base)).collect();
    let i = all.iter().position(|e| e.spec.key == spec.key).unwrap_or_default();
    app_problem(&all, i, Place::Real).map_or(Ok(()), |text| Err(PortableError(text)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{BRAVE, BRAVE_BETA, EDGE};
    use crate::testutil::testdir;

    fn f(app: &str, profile: &str) -> Folders {
        Folders { app: app.into(), profile: profile.into() }
    }

    fn entries(base: &Path, brave: Folders) -> Vec<Entry> {
        let std = |spec: &'static AppSpec| Entry { folders: Folders::standard(spec), ..Entry::new(spec, spec.app_dir(base), base) };
        vec![Entry { folders: brave, ..std(&BRAVE) }, std(&BRAVE_BETA), std(&EDGE)]
    }

    #[test]
    fn speichern_und_lesen() {
        let root = testdir("folders_save").join("Brave");
        assert_eq!(load(&BRAVE, &root), Folders::standard(&BRAVE));
        save(&BRAVE, &root, &Folders::standard(&BRAVE)).unwrap();
        let file = root.join("launcher.json");
        assert!(!std::fs::read_to_string(&file).unwrap().contains("app_dir"), "Standard wird nicht vermerkt");
        std::fs::write(&file, r#"{"user_data_dir":"Profile","extra_args":["--x"],"fremd":1}"#).unwrap();
        save(&BRAVE, &root, &f(r"D:\Programme\Brave", "")).unwrap();
        let all = read_object(&file);
        assert_eq!((&all["extra_args"][0], &all["fremd"], &all["user_data_dir"]), (&Value::from("--x"), &Value::from(1), &Value::Null));
        assert_eq!(load(&BRAVE, &root), f(r"D:\Programme\Brave", ""));
        assert_eq!(BRAVE.exe_path(&root), Path::new(r"D:\Programme\Brave\brave.exe"));
        save(&BRAVE, &root, &Folders::standard(&BRAVE)).unwrap();
        assert_eq!((load(&BRAVE, &root), app_dir(&BRAVE, &root)), (Folders::standard(&BRAVE), root.join("App")));
        assert_eq!(load(&BRAVE_BETA, &root), Folders::standard(&BRAVE_BETA), "eigene Datei je Kanal");
        std::fs::write(&file, "kaputt").unwrap();
        assert!(save(&BRAVE, &root, &f("X", "Y")).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "kaputt");
    }

    #[test]
    fn was_abgelehnt_wird() {
        let base = testdir("folders_bad");
        let ok = |app: &str, profile: &str| problem(&entries(&base, f(app, profile)), 0);
        for (app, profile) in [("App", "Profile"), ("Programm", "Profile"), (r"..\Woanders", ""), (r"App\..\Neu", r"E:\Profile\Brave"), ("App.neu", "Profile")] {
            assert_eq!(ok(app, profile), None, "{app} {profile}");
        }
        for (app, profile, text) in [
            ("", "Profile", "fehlt"),
            (r"D:\", "Profile", "Laufwerk"),
            ("D:", "Profile", "kein gültiger Pfad"),
            ("D:neu", "Profile", "kein gültiger Pfad"),
            ("a?b", "Profile", "App-Ordner ist kein"),
            ("App", "a|b", "Profilordner ist kein"),
            (".", "Profile", "Ordner der Anwendung"),
            (r"..", "Profile", "Ordner der Anwendung"),
            ("Profile", "Profile", "Profil von Brave "),
            (r"PROFILE\app", "Profile", "Profil von Brave "),
            ("App", r"App\Profil", "Profil von Brave "),
            ("Profile. ", "Profile", "Profil von Brave "),
            ("beta", "Profile", "benutzt schon Brave Beta"),
            ("Neu", "Profile Beta", "benutzt schon Brave Beta"),
            ("Neu", r"Beta\x", "App-Ordner von Brave Beta"),
            (r"..\Edge\App", "Profile", "benutzt schon Edge"),
        ] {
            let got = ok(app, profile);
            assert!(got.as_deref().is_some_and(|t| t.contains(text)), "{app} {profile}: {got:?}");
        }
    }

    #[test]
    fn guest_folders_are_taboo() {
        let base = testdir("folders_guest");
        let said = |f: Folders| (problem(&entries(&base, f.clone()), 0), check(&entries(&base, f), 0, Place::Typed));
        for dir in [r"..\LibreOffice", r"..\libreoffice\App", r"..\LibreOffice\Profile\x"] {
            for folders in [f(dir, "Profile"), f("App", dir)] {
                let (slow, quick) = said(folders);
                assert_eq!((slow.as_deref(), quick.as_deref()), (Some("Dieser Ordner gehört LibreOffice."), Some("Dieser Ordner gehört LibreOffice.")), "{dir}");
            }
        }
        assert_eq!(said(f(r"..\LibreOffice2", r"..\LibreOffice Profil")), (None, None));
        // Von Hand eingetragen fällt es vor dem Austausch auf
        let root = BRAVE.app_dir(&base);
        save(&BRAVE, &root, &f(r"..\LibreOffice\App", "Profile")).unwrap();
        assert!(check_target(&BRAVE, &root).unwrap_err().0.contains("gehört LibreOffice"));
    }

    #[test]
    fn belegte_namen() {
        let base = testdir("folders_reserved");
        let bad = |app: &str, profile: &str| problem(&entries(&base, f(app, profile)), 0).is_some();
        for (app, profile) in [("App", "App.alt"), ("App", "App.neu"), ("App", ".tmp"), ("App", r".tmp\x"), ("App", ".tmp Beta"), ("App", "Beta.alt"), ("Beta.alt", "Profile"), (r".tmp\x", "Profile")] {
            assert!(bad(app, profile), "{app} {profile}");
        }
        assert!(!bad("App2", "Profile2"));
    }

    /// Ein Tippfehler im Pfad darf die Sicherung nicht in den Ordner selbst legen.
    #[test]
    fn schreibweisen_des_ordners() {
        let root = testdir("folders_tidy").join("Brave");
        for text in ["Neu", r"Neu\", "Neu/", r"Neu\.", r"x\..\Neu"] {
            save(&BRAVE, &root, &f(text, "Profile")).unwrap();
            assert_eq!(backup_dir(&app_dir(&BRAVE, &root)).as_os_str(), root.join("Neu.alt").as_os_str(), "{text}");
        }
    }

    #[test]
    fn nothing_foreign_in_a_chosen_main_folder() {
        let base = testdir("folders_chosen");
        let put = |dir: &Path, name: &str| {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(name), "wichtig").unwrap();
        };
        let near = base.join("Eigenes");
        put(&near.join("App"), "a.txt");
        assert_eq!(check_target(&BRAVE, &near), Ok(()), "von Hand umbenannt, wie immer");
        places::save(&base, "Brave", "Eigenes").unwrap();
        assert!(check_target(&BRAVE, &near).unwrap_err().0.contains("andere Dateien"), "auch direkt neben Portaject");
        std::fs::remove_dir_all(near.join("App")).unwrap();
        put(&near.join(".tmp"), "a.txt");
        assert!(check_target(&BRAVE, &near).unwrap_err().0.contains(".tmp"));
        put(&near.join(".tmp"), TEMP_MARK);
        assert_eq!(check_target(&BRAVE, &near), Ok(()), "Rest einer abgebrochenen Installation");
        // Der Ordner einer anderen Anwendung, auch wenn die umgezogen ist
        let main = |name: &'static str, dir: &str| Main { name, dir: dir.into() };
        let says = |dir: &str| main_problem(&[main("Brave", dir), main("Chrome", "Weg")], 0, &base, Place::Typed);
        assert_eq!(says("chrome").as_deref(), Some("Dieser Ordner gehört Chrome."));
        put(&base.join("Dort"), "Portable Edge Updater.exe");
        assert_eq!(says("Dort").as_deref(), Some("Dieser Ordner gehört Edge."));
        assert_eq!(says("Frei"), None);
        assert!(!Place::Typed.may_look(Path::new(r"\\server")) && Place::Typed.may_look(Path::new(r"D:\x")));
        // Gezeigt wird der ganze Pfad
        let far = base.with_file_name("folders_chosen_weit");
        places::save(&base, "Brave", &far.to_string_lossy()).unwrap();
        assert_eq!((Main::load("Brave", &base).dir.as_str(), Main::load("Edge", &base).dir.as_str()), (far.to_string_lossy().as_ref(), "Edge"));
    }

    /// Bis 2.3.1 gehörten die Kanalnamen dem Benutzer.
    #[test]
    fn eigener_ordner_mit_kanalnamen() {
        let base = testdir("folders_channel_name");
        let root = base.join("Brave");
        std::fs::create_dir_all(root.join("Beta").join("Profile")).unwrap();
        std::fs::write(root.join("Beta").join("brave.exe"), b"x").unwrap();
        assert!(check_target(&BRAVE_BETA, &root).unwrap_err().0.contains("andere Dateien"));
        std::fs::create_dir_all(root.join("App")).unwrap();
        std::fs::write(root.join("App").join("brave.exe"), b"x").unwrap();
        assert_eq!(check_target(&BRAVE, &root), Ok(()), "App war schon immer unser");
    }

    #[test]
    fn profile_der_anderen_zaehlen() {
        let base = testdir("folders_profiles");
        let root = base.join("Brave");
        std::fs::create_dir_all(&root).unwrap();
        let config = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
        config("launcher.json", r#"{"user_data_dir":"Beta"}"#);
        assert!(check_target(&BRAVE_BETA, &root).is_err());
        config("launcher.json", r#"{"user_data_dir":"App\\User Data"}"#);
        assert!(check_target(&BRAVE, &root).is_err());
        config("launcher.json", r#"{"user_data_dir":"Profile"}"#);
        config("launcher Beta.json", r#"{"app_dir":"Profile"}"#);
        assert!(check_target(&BRAVE_BETA, &root).is_err());
        // Gemeinsames Profil ist unklug, verloren geht beim Aktualisieren aber nichts
        config("launcher Beta.json", r#"{"user_data_dir":"Profile"}"#);
        assert_eq!(check_target(&BRAVE_BETA, &root), Ok(()));
    }

    #[test]
    fn junctions_werden_erkannt() {
        let base = testdir("folders_junction");
        let root = base.join("Brave");
        std::fs::create_dir_all(root.join("App")).unwrap();
        let link = base.join("Link");
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&root).output().unwrap();
        assert!(made.status.success(), "{made:?}");
        let all = entries(&base, f("App", &link.join(r"App\Profil").to_string_lossy()));
        assert!(check(&all, 0, Place::Typed).is_none(), "nur beim Tippen");
        assert!(problem(&all, 0).is_some_and(|t| t.contains("Profil von Brave ")));
        std::fs::remove_dir(&link).unwrap();
    }

    #[test]
    fn fremde_dateien_bleiben() {
        let base = testdir("folders_foreign");
        let root = base.join("Brave");
        let dir = base.join("Daten");
        std::fs::create_dir_all(&dir).unwrap();
        save(&BRAVE, &root, &f(r"..\Daten", "Profile")).unwrap();
        assert_eq!(check_target(&BRAVE, &root), Ok(()), "leer");
        // Ein fest installierter Browser hat zwar die exe, gehört uns aber nicht
        std::fs::write(dir.join("brave.exe"), b"x").unwrap();
        assert!(check_target(&BRAVE, &root).unwrap_err().0.contains("andere Dateien"));
        std::fs::write(dir.join("brave-portable.json"), r#"{"app":"brave-beta"}"#).unwrap();
        assert!(check_target(&BRAVE, &root).is_err(), "gehört der Beta");
        std::fs::write(dir.join("brave-portable.json"), r#"{"app":"brave"}"#).unwrap();
        assert_eq!(check_target(&BRAVE, &root), Ok(()));
        std::fs::create_dir_all(base.join("Daten.alt")).unwrap();
        std::fs::write(base.join("Daten.alt").join("wichtig.txt"), b"x").unwrap();
        assert!(check_target(&BRAVE, &root).is_err(), "auch die Sicherung daneben");
    }
}
