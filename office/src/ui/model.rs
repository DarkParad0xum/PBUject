//! Ablauf der Oberfläche ohne Fenster: was installiert ist, was angeboten wird, und die Arbeit im Hintergrund.
//!
//! Der Stand auf der Platte wird nur in `read_disk` gelesen, nie beim Zeichnen und nie während einer Installation.

use crate::config::{self, installed, load_wish, save_wish, Installed, Wish};
use crate::integrate;
use crate::install::{self, app_dir, Step};
pub use crate::overview::{action, Action};
use crate::{help, packages};
use crate::parts::Part;
use crate::programs::{start_center, Program};
use crate::source::{self, Found, Release, Track};
use frameject::i18n::{t, tf};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// Was sich ohne neues Paket umstellen lässt.
///
/// Passen die Dateien nicht, bleibt es bis zum Neueinrichten bei der Sprache, die schon da ist.
fn effective(installed: &Installed, wish: &Wish, files_fit: bool) -> Wish {
    let mut wish = wish.clone();
    if !files_fit && !installed.language.is_empty() {
        wish.language = Some(installed.language.clone());
    }
    wish
}

#[derive(Debug)]
pub enum Event {
    /// Durchgang der Abfrage davor, ältere Antworten verfallen
    Found(u32, crate::Result<(Found, Vec<String>)>),
    Step(Step),
    Installed(crate::Result<()>),
    DefaultsChanged(crate::Result<()>),
}

/// Briefkasten für Arbeitsthreads, weckt nach jedem Ereignis die Oberfläche.
#[derive(Clone)]
struct Sink {
    tx: Sender<Event>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Sink {
    fn post(&self, e: Event) {
        // Ohne Empfänger ist das Fenster schon zu
        let _ = self.tx.send(e);
        (self.wake)();
    }
}

pub struct Notice {
    pub error: bool,
    pub text: String,
}

pub struct Model {
    root: PathBuf,
    file: PathBuf,
    /// Sprache von Windows
    windows: String,
    pub wish: Wish,
    pub installed: Option<Installed>,
    /// Vorhandene Programme
    pub present: Vec<Program>,
    pub release: Option<Release>,
    /// Zur Auswahl stehende Zweige, neuester zuerst
    pub branches: Vec<String>,
    /// Woran die letzte Abfrage scheiterte
    pub error: Option<String>,
    /// Gewählter Zweig, den es nicht mehr gibt
    pub gone: Option<String>,
    pub checking: bool,
    /// Es wird installiert oder umgestellt
    pub busy: bool,
    pub status: String,
    pub detail: String,
    /// Anteil 0..1, `None` ohne messbaren Vorgang
    pub progress: Option<f32>,
    pub notices: VecDeque<Notice>,
    /// Gerade zum ersten Mal installiert: jetzt die Einbindung in Windows anbieten
    pub first_time: bool,
    /// Auswahl vor der laufenden Umstellung, falls sie scheitert
    before: Option<Wish>,
    run: u32,
    sink: Sink,
    rx: Receiver<Event>,
}

fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes / 1_000_000)
}

impl Model {
    pub fn new(root: &Path, windows: String, wake: impl Fn() + Send + Sync + 'static) -> Model {
        let (tx, rx) = channel();
        let file = root.join(config::FILE);
        Model {
            wish: load_wish(&file),
            root: root.into(),
            file,
            windows,
            installed: None,
            present: Vec::new(),
            release: None,
            branches: Vec::new(),
            error: None,
            gone: None,
            checking: false,
            busy: false,
            status: String::new(),
            detail: String::new(),
            progress: None,
            notices: VecDeque::new(),
            first_time: false,
            before: None,
            run: 0,
            sink: Sink { tx, wake: Arc::new(wake) },
            rx,
        }
    }

    /// Einmal beim Start: Unterbrochenes zurückholen, Reste wegräumen, nachsehen, was es Neues gibt.
    pub fn begin(&mut self) {
        install::restore(&self.root);
        self.read_disk();
        let root = self.root.clone();
        std::thread::spawn(move || install::clean(&root));
        self.check();
    }

    fn read_disk(&mut self) {
        self.installed = installed(&app_dir(&self.root));
        self.present = Program::ALL.into_iter().filter(|p| p.exe(&self.root).is_file()).collect();
    }

    /// Sprache, in der LibreOffice laufen soll.
    pub fn language(&self) -> String {
        self.wish.target_language(&self.windows)
    }

    pub fn in_language(&self, language: Option<String>) -> Wish {
        self.wish.in_language(language, &self.windows)
    }

    /// Sprache, die "Wie Windows" gerade bedeutet.
    pub fn windows_language(&self) -> String {
        Wish::default().target_language(&self.windows)
    }

    pub fn action(&self) -> Action {
        action(self.installed.as_ref(), self.release.as_ref().map(|r| r.version.as_str()), &self.wish, &self.windows)
    }

    pub fn check(&mut self) {
        if self.busy {
            return;
        }
        self.run += 1;
        (self.checking, self.release, self.error, self.gone) = (true, None, None, None);
        self.refresh_status();
        let (run, sink) = (self.run, self.sink.clone());
        let (url, track) = (self.wish.url.clone(), self.wish.track.clone());
        std::thread::spawn(move || sink.post(Event::Found(run, source::fetch(url.as_deref().unwrap_or(source::DEFAULT_URL), &track))));
    }

    /// Lädt und richtet ein, was `action` anbietet.
    pub fn run(&mut self) {
        let Some(release) = self.release.clone().filter(|_| !self.busy) else { return };
        // Übersicht oder ein zweites Fenster können seit der Anzeige etwas geändert haben. Dann erst zeigen, was jetzt gilt.
        let (had, wish) = (self.installed.clone(), load_wish(&self.file));
        self.read_disk();
        if had != self.installed || self.file.exists() && wish != self.wish {
            self.wish = wish;
            self.notices.push_back(Notice { error: false, text: install::changed().0 });
            self.check();
            return;
        }
        // Der gewählte Zweig ist weg, mit diesem Klick gilt wieder die neueste Version
        if self.gone.take().is_some() {
            self.wish.track = Track::Newest;
            self.save();
        }
        self.busy = true;
        let (root, wish, windows, sink) = (self.root.clone(), self.wish.clone(), self.windows.clone(), self.sink.clone());
        let only_help = self.action() == Action::Help;
        std::thread::spawn(move || {
            let steps = sink.clone();
            let mut last = None;
            let mut report = move |s: Step| {
                // Höchstens jede volle Promille, sonst zeichnet das Fenster tausende Male
                let key = match s {
                    Step::Downloading(a, b) | Step::Help(a, b) | Step::Unpacking(a, b) => (std::mem::discriminant(&s), a.saturating_mul(1000).checked_div(b)),
                    _ => (std::mem::discriminant(&s), None),
                };
                if last.replace(key) != Some(key) {
                    steps.post(Event::Step(s));
                }
            };
            let act = if only_help { help::add } else { install::install };
            sink.post(Event::Installed(act(&root, &release, &wish, &windows, &mut report)));
        });
    }

    fn save(&mut self) {
        if let Err(e) = save_wish(&self.file, &self.wish) {
            self.notices.push_back(Notice { error: true, text: tf("Die Auswahl konnte nicht gespeichert werden:\n\n{}", "The selection could not be saved:\n\n{}", &[&e.0]) });
        }
    }

    /// Übernimmt eine neue Auswahl. Was ohne Download geht, geschieht sofort, alles andere bietet der Knopf an.
    pub fn set_wish(&mut self, wish: Wish) {
        if self.busy || wish == self.wish {
            return;
        }
        let old = std::mem::replace(&mut self.wish, wish);
        self.save();
        if (&old.track, &old.url) != (&self.wish.track, &self.wish.url) {
            self.check();
        }
        if old.keep_package && !self.wish.keep_package {
            packages::clear(&self.root);
        }
        let (defaults, language) = (old.defaults != self.wish.defaults, old.language != self.wish.language);
        if let Some(i) = &self.installed {
            let files_fit = i.dropped.same_files(&i.language, &self.wish.dropped, &self.language());
            // Mit einer Sprache, deren Dateien fehlen, muss ohnehin neu eingerichtet werden
            let change = defaults && !language || files_fit && language;
            let drop_help = i.help.is_some() && !self.wish.offline_help;
            if change || drop_help {
                let (root, wish, sink) = (self.root.clone(), effective(i, &self.wish, files_fit), self.sink.clone());
                self.busy = true;
                self.status = t("LibreOffice wird umgestellt ...", "LibreOffice is being adjusted ...").into();
                self.before = Some(old);
                std::thread::spawn(move || {
                    let gone = if drop_help { help::remove(&root) } else { Ok(()) };
                    sink.post(Event::DefaultsChanged(gone.and_then(|()| if change { install::change_defaults(&root, &wish) } else { Ok(()) })));
                });
                return;
            }
        }
        self.refresh_status();
    }

    /// `None`: das Startcenter.
    pub fn start(&mut self, p: Option<Program>) {
        if let Err(e) = p.map_or_else(|| start_center(&self.root), |p| p.start(&self.root)) {
            self.notices.push_back(Notice { error: true, text: tf("{} konnte nicht gestartet werden:\n\n{}", "{} could not be started:\n\n{}", &[p.map_or("LibreOffice", Program::title), &e.to_string()]) });
        }
    }

    // -- Ereignisse

    /// Einmal je Bild: alles abholen, was Arbeitsthreads geschickt haben.
    pub fn poll(&mut self) {
        while let Ok(e) = self.rx.try_recv() {
            self.handle(e);
        }
    }

    pub fn handle(&mut self, event: Event) {
        match event {
            Event::Found(run, _) if run != self.run => {}
            Event::Found(_, result) => {
                self.checking = false;
                match result {
                    Ok((found, branches)) => {
                        self.error = None;
                        self.branches = branches;
                        self.release = Some(match found {
                            Found::Release(r) => r,
                            Found::BranchGone { branch, newest } => {
                                self.gone = Some(branch);
                                newest
                            }
                        });
                    }
                    Err(e) => self.error = Some(e.0),
                }
                self.refresh_status();
            }
            Event::Step(step) => self.show_step(step),
            Event::Installed(result) => {
                let before = self.installed.is_some();
                if result.is_ok() {
                    integrate::drop_missing(&self.root);
                    if let Err(e) = integrate::beside::after_install(&self.root, !before) {
                        self.notices.push_back(Notice { error: true, text: tf("Die Verknüpfungen konnten nicht angelegt werden:\n\n{}", "The shortcuts could not be created:\n\n{}", &[&e.0]) });
                    }
                }
                self.finish(result);
                self.first_time = !before && self.installed.is_some();
            }
            Event::DefaultsChanged(result) => {
                let before = self.before.take().filter(|_| result.is_err());
                self.finish(result);
                if let Some(old) = before {
                    self.wish.defaults = old.defaults;
                    // Liegt die Hilfe noch da, ließ sie sich nicht entfernen
                    self.wish.offline_help |= old.offline_help && self.installed.as_ref().is_some_and(|i| i.help.is_some());
                    // Eine neue Sprache bringt womöglich eine neue Auswahl mit, ohne sie bleibt der Umfang wie gewählt
                    if self.wish.language != old.language {
                        (self.wish.language, self.wish.dropped) = (old.language, old.dropped);
                    }
                    self.save();
                    self.refresh_status();
                }
            }
        }
    }

    fn finish(&mut self, result: crate::Result<()>) {
        (self.busy, self.progress) = (false, None);
        self.detail.clear();
        self.read_disk();
        if let Err(e) = result {
            self.notices.push_back(Notice { error: true, text: e.0 });
        }
        self.refresh_status();
    }

    fn show_step(&mut self, step: Step) {
        self.progress = None;
        self.detail.clear();
        self.status = step.text().into();
        if let Some((done, total)) = step.amount() {
            self.progress = Some(done as f32 / total as f32);
            self.detail = format!("{} / {}", megabytes(done), megabytes(total));
        }
    }

    /// Statuszeile nach Prüfung, Auswahl und Installation, auch nach einem Wechsel der Sprache.
    pub fn refresh_status(&mut self) {
        if self.busy {
            return;
        }
        let size = self.release.as_ref().map(|r| megabytes(r.file.size)).unwrap_or_default();
        let kept = self.release.as_ref().is_some_and(|r| packages::kept(&self.root, &r.file));
        self.status = if self.checking {
            t("Suche nach Updates ...", "Checking for updates ...").into()
        } else if let Some(e) = &self.error {
            e.clone()
        } else if let (Some(branch), Some(r)) = (&self.gone, &self.release) {
            tf("Den Zweig {} gibt es nicht mehr. Angeboten wird {}.", "Branch {} is no longer available. {} is offered instead.", &[branch, &r.version])
        } else {
            match self.action() {
                Action::None => t("LibreOffice ist aktuell.", "LibreOffice is up to date.").into(),
                Action::Install if kept => t("Noch nicht installiert, das Paket liegt schon bereit.", "Not installed yet, the package is already here.").into(),
                Action::Update if kept => t("Update verfügbar, das Paket liegt schon bereit.", "Update available, the package is already here.").into(),
                Action::Rearrange if kept => t("Die Auswahl passt nicht zur Installation. Neu einrichten nimmt das vorhandene Paket.", "The selection does not match the installation. Setting up again uses the package that is already here.").into(),
                Action::Help => t("Es fehlt nur die Offline-Hilfe, etwa 4 MB.", "Only the offline help is missing, about 4 MB.").into(),
                Action::Install => tf("Noch nicht installiert, der Download hat {}.", "Not installed yet, the download is {}.", &[&size]),
                Action::Update => tf("Update verfügbar, {}.", "Update available, {}.", &[&size]),
                Action::Rearrange => tf("Die Auswahl passt nicht zur Installation. Neu einrichten lädt das Paket noch einmal, {}.", "The selection does not match the installation. Setting up again downloads the package once more, {}.", &[&size]),
                Action::StepBack => t("Installiert ist eine neuere Version. Vor dem Zurückgehen wird das Profil kopiert.", "A newer version is installed. The profile is copied before going back.").into(),
            }
        };
    }

    // -- Fotos

    /// Beispieldaten nach Namen (`--stand`), ohne Netz und ohne Platte.
    pub fn demo(&mut self, name: &str) {
        let version = |v: &str| Installed { version: v.into(), dropped: self.wish.dropped.clone(), language: "de".into(), help: None };
        self.installed = match name {
            "leer" | "laden" => None,
            "aktuell" => Some(version("26.8.4")),
            _ => Some(version("26.8.3")),
        };
        if self.installed.is_some() {
            self.present = Program::ALL.into_iter().filter(|p| *p != Program::Base || !self.wish.dropped.parts.contains(&Part::Base)).collect();
        }
        self.branches = ["26.8", "26.2", "25.8"].map(String::from).into();
        self.release = Some(Release { version: "26.8.4".into(), preview: false, file: crate::download::RemoteFile { url: String::new(), size: 376_360_960, sha256: String::new() } });
        if name == "vorab" {
            self.wish.track = Track::Preview;
            self.release = Some(Release { version: "27.2.0.1".into(), preview: true, file: crate::download::RemoteFile { url: String::new(), size: 383_299_584, sha256: String::new() } });
        }
        match name {
            "laden" => {
                self.busy = true;
                self.show_step(Step::Downloading(143_000_000, 376_360_960));
            }
            "fehler" => {
                self.release = None;
                self.error = Some(t("Die Versionsliste ist nicht erreichbar:\nZeitlimit überschritten (Fehler 12002)", "The version list cannot be reached:\nThe operation timed out (error 12002)").into());
            }
            _ => {}
        }
        self.refresh_status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::{Dropped, Preset};
    use crate::testutil::testdir;
    use crate::PortableError;

    fn have(version: &str, dropped: Dropped) -> Installed {
        Installed { version: version.into(), dropped, language: "de".into(), help: None }
    }

    fn release(version: &str) -> Release {
        Release { version: version.into(), preview: false, file: crate::download::RemoteFile { url: String::new(), size: 376_000_000, sha256: "x".into() } }
    }

    #[test]
    fn was_der_knopf_tut() {
        let full = have("26.8.4", Dropped::default());
        let reduced = have("26.8.4", Dropped::preset(Preset::Reduced, "de"));
        let wish = |d: &Dropped, l: Option<&str>| Wish { dropped: d.clone(), language: l.map(String::from), ..Default::default() };
        let all = wish(&Dropped::default(), None);
        assert_eq!(action(None, Some("26.8.4"), &all, "de-DE"), Action::Install);
        assert_eq!(action(None, None, &all, "de-DE"), Action::None);
        assert_eq!(action(Some(&have("26.8.3", Dropped::default())), Some("26.8.4"), &all, "de-DE"), Action::Update);
        assert_eq!(action(Some(&full), Some("26.2.7"), &all, "de-DE"), Action::StepBack);
        assert_eq!(action(Some(&full), Some("26.8.4"), &all, "de-DE"), Action::None);
        assert_eq!(action(Some(&full), Some("26.8.4"), &wish(&full.dropped, Some("fr")), "de-DE"), Action::None, "alle Sprachen sind da");
        assert_eq!(action(Some(&reduced), Some("26.8.4"), &wish(&reduced.dropped, Some("fr")), "de-DE"), Action::Rearrange);
        assert_eq!(action(Some(&full), Some("26.8.4"), &wish(&reduced.dropped, None), "de-DE"), Action::Rearrange);
        assert_eq!(action(Some(&reduced), Some("26.8.4"), &wish(&reduced.dropped, None), "de-DE"), Action::None);
        assert_eq!(action(Some(&have("27.2.0.1", Dropped::default())), Some("27.2.0"), &all, "de-DE"), Action::Update, "von der Vorabversion zur fertigen");
        assert_eq!(action(Some(&have("27.2.0.1", Dropped::default())), Some("26.8.4"), &all, "de-DE"), Action::StepBack);
        // Ein neues Windows in anderer Sprache
        assert_eq!(action(Some(&reduced), Some("26.8.4"), &wish(&reduced.dropped, None), "fr-FR"), Action::Rearrange);
        // Von Hand hineinkopiert, Version unbekannt
        assert_eq!(action(Some(&have("", Dropped::default())), Some("26.8.4"), &all, "de-DE"), Action::Update);
    }

    #[test]
    fn die_hilfe_allein_braucht_kein_neues_libreoffice() {
        let with = |d: Dropped, l: Option<&str>| Wish { dropped: d, language: l.map(String::from), offline_help: true, ..Default::default() };
        let reduced = || Dropped::preset(Preset::Reduced, "de");
        let act = |i: &Installed, w: &Wish| action(Some(i), Some("26.8.4"), w, "de-DE");
        let full = have("26.8.4", Dropped::default());
        assert_eq!(act(&full, &with(Dropped::default(), None)), Action::Help);
        assert_eq!(act(&have("26.8.4", reduced()), &with(reduced(), None)), Action::Rearrange, "der gemeinsame Teil fehlt");
        let helped = Installed { help: Some("de".into()), ..full };
        assert_eq!(act(&helped, &with(Dropped::default(), None)), Action::None);
        assert_eq!(act(&helped, &with(Dropped::default(), Some("fr"))), Action::Help, "die Hilfe folgt der Sprache");
        assert_eq!(act(&helped, &Wish::default()), Action::None);
        assert_eq!(action(Some(&Installed { version: "26.8.3".into(), ..helped }), Some("26.8.4"), &with(Dropped::default(), None), "de-DE"), Action::Update);
    }

    #[test]
    fn a_stale_window_asks_again() {
        // Die Übersicht hat inzwischen 26.8.4 eingerichtet, hier steht noch 26.8.3 als Angebot und Stand
        let mut m = model("model_veraltet");
        m.release = Some(release("26.8.3"));
        crate::config::write_installed(&app_dir(&m.root), &have("26.8.4", Dropped::default())).unwrap();
        m.run();
        assert!(!m.busy && m.checking && m.notices.pop_front().unwrap().text.contains("inzwischen geändert"));
        assert_eq!(m.installed.as_ref().unwrap().version, "26.8.4");
        // Oder ein zweites Fenster hat etwas anderes gewählt
        let mut m = model("model_veraltet_wahl");
        m.release = Some(release("26.8.4"));
        let other = Wish { track: Track::Branch("26.2".into()), ..Default::default() };
        save_wish(&m.file, &other).unwrap();
        m.run();
        assert!(!m.busy && m.notices.len() == 1 && m.wish == other);
    }

    #[test]
    fn haken_weg_raeumt_sofort_auf() {
        let mut m = model("model_haken");
        let on = Wish { keep_package: true, offline_help: true, ..Default::default() };
        m.set_wish(on.clone());
        assert!(!m.busy);
        let app = app_dir(&m.root);
        let kept = packages::dir(&m.root).join("LibreOffice_26.8.3_Win_x86-64.msi");
        for f in [app.join("help/de/langnames.js"), app.join("help/index.html"), kept.clone()] {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "x").unwrap();
        }
        std::fs::write(app.join("help/de/liboject-dateien.txt"), "de/langnames.js").unwrap();
        crate::config::write_installed(&app, &Installed { help: Some("de".into()), ..have("26.8.3", Dropped::default()) }).unwrap();
        m.read_disk();
        m.set_wish(Wish { offline_help: true, ..Default::default() });
        assert!(!m.busy && !kept.exists() && app.join("help/de").exists());
        m.set_wish(Wish::default());
        assert!(m.busy);
        let e = m.rx.recv().unwrap();
        m.handle(e);
        assert!(!m.busy && m.notices.is_empty() && !app.join("help/de").exists() && app.join("help/index.html").is_file());
        assert_eq!((m.installed.as_ref().unwrap().help.as_ref(), m.wish.offline_help), (None, false));
    }

    #[test]
    fn behaltenes_paket_steht_in_der_statuszeile() {
        let mut m = model("model_paket");
        let name = "LibreOffice_26.8.3_Win_x86-64.msi";
        m.release = Some(Release { file: crate::download::RemoteFile { url: format!("https://x/{name}"), size: 3, sha256: "x".into() }, ..release("26.8.3") });
        std::fs::create_dir_all(packages::dir(&m.root)).unwrap();
        std::fs::write(packages::dir(&m.root).join(name), "abc").unwrap();
        m.set_wish(Wish { dropped: Dropped::preset(Preset::Reduced, "de"), keep_package: true, ..Default::default() });
        assert!(m.status.contains("nimmt das vorhandene Paket"), "{}", m.status);
        std::fs::write(packages::dir(&m.root).join(name), "zu lang").unwrap();
        m.refresh_status();
        assert!(m.status.contains("lädt das Paket noch einmal"));
    }

    fn model(name: &str) -> Model {
        let root = testdir(name);
        std::fs::create_dir_all(root.join("App/program")).unwrap();
        for f in ["soffice.bin", "swriter.exe", "scalc.exe"] {
            std::fs::write(root.join("App/program").join(f), "x").unwrap();
        }
        crate::config::write_installed(&root.join("App"), &have("26.8.3", Dropped::default())).unwrap();
        let mut m = Model::new(&root, "de-DE".into(), || {});
        m.read_disk();
        m
    }

    #[test]
    fn ohne_netz_bleiben_die_programme_startbar() {
        let mut m = model("model_netz");
        m.run = 3;
        m.handle(Event::Found(2, Ok((Found::Release(release("99.9.9")), vec![]))));
        assert!(m.release.is_none(), "Antwort einer alten Abfrage");
        m.handle(Event::Found(3, Err(PortableError("Netz weg".into()))));
        assert_eq!((m.present.as_slice(), m.action(), m.status.as_str(), m.busy), (&[Program::Writer, Program::Calc][..], Action::None, "Netz weg", false));
        assert!(m.notices.is_empty(), "kein Fenster im Weg");
        m.handle(Event::Found(3, Ok((Found::Release(release("26.8.4")), vec!["26.8".into()]))));
        assert_eq!((m.action(), m.status.as_str()), (Action::Update, "Update verfügbar, 376 MB."));
    }

    #[test]
    fn verschwundener_zweig_wird_gemeldet() {
        let mut m = model("model_zweig");
        m.wish.track = Track::Branch("25.2".into());
        m.handle(Event::Found(0, Ok((Found::BranchGone { branch: "25.2".into(), newest: release("26.8.4") }, vec!["26.8".into()]))));
        assert!(m.status.contains("25.2") && m.status.contains("26.8.4"));
        assert_eq!(m.wish.track, Track::Branch("25.2".into()), "wechselt nicht von selbst");
    }

    #[test]
    fn fortschritt_und_fehler() {
        let mut m = model("model_fortschritt");
        m.busy = true;
        m.handle(Event::Step(Step::Downloading(94_000_000, 376_000_000)));
        assert_eq!((m.progress, m.detail.as_str()), (Some(0.25), "94 MB / 376 MB"));
        m.handle(Event::Step(Step::Testing));
        assert!(m.progress.is_none() && m.detail.is_empty());
        m.handle(Event::Installed(Err(PortableError("startet nicht".into()))));
        assert!(!m.busy && !m.first_time && m.notices[0].text == "startet nicht");
        assert_eq!(m.installed.as_ref().unwrap().version, "26.8.3");
    }

    #[test]
    fn gescheiterte_umstellung_gilt_nicht_als_gewaehlt() {
        let mut m = model("model_umstellung");
        let old = Wish { track: Track::Branch("26.8".into()), ..Default::default() };
        m.set_wish(old.clone());
        let mut new = old.clone();
        new.defaults.no_tips = true;
        m.set_wish(new.clone());
        assert!(m.busy);
        m.handle(Event::DefaultsChanged(Err(PortableError("LibreOffice läuft noch".into()))));
        assert_eq!((&m.wish, &load_wish(&m.file)), (&old, &old), "sonst stünde ein Haken da, der nicht wirkt");
        m.set_wish(new.clone());
        m.handle(Event::DefaultsChanged(Ok(())));
        assert_eq!((&m.wish, &load_wish(&m.file)), (&new, &new));
    }

    #[test]
    fn voreinstellung_schreibt_keine_fehlende_sprache() {
        let i = have("26.8.4", Dropped::preset(Preset::Reduced, "de"));
        let french = Wish { dropped: Dropped::preset(Preset::Reduced, "fr"), language: Some("fr".into()), ..Default::default() };
        assert_eq!(effective(&i, &french, false).language.as_deref(), Some("de"), "Französisch kommt erst mit dem Neueinrichten");
        assert_eq!(effective(&i, &french, true), french);
        let mut foreign = i.clone();
        foreign.language.clear();
        assert_eq!(effective(&foreign, &french, false), french, "Sprache unbekannt");
    }

    #[test]
    fn gescheiterte_umstellung_behaelt_den_umfang() {
        let mut m = model("model_umfang");
        let mut new = Wish { dropped: Dropped::preset(Preset::Reduced, "de"), ..Default::default() };
        new.defaults.no_tips = true;
        m.set_wish(new.clone());
        assert!(m.busy);
        m.handle(Event::DefaultsChanged(Err(PortableError("LibreOffice läuft noch".into()))));
        assert_eq!(m.wish.dropped, new.dropped);
        assert_eq!(m.wish.defaults, Wish::default().defaults);
    }

    #[test]
    fn auswahl_wird_gespeichert() {
        let mut m = model("model_auswahl");
        m.release = Some(release("26.8.3"));
        let wish = Wish { dropped: Dropped::preset(Preset::Reduced, "de"), ..Default::default() };
        m.set_wish(wish.clone());
        assert_eq!(load_wish(&m.file), wish);
        assert!(!m.busy && m.action() == Action::Rearrange && m.status.contains("Neu einrichten"));
        // Nur Voreinstellungen: geht ohne Download, wenn die Dateien passen
        m.set_wish(Wish::default());
        let mut other = Wish::default();
        other.defaults.no_tips = true;
        m.set_wish(other);
        assert!(m.busy);
    }

    #[test]
    fn a_failed_start_is_reported() {
        let mut m = Model::new(&testdir("model_start"), "de-DE".into(), || {});
        m.start(None);
        m.start(Some(Program::Calc));
        let said: Vec<String> = m.notices.iter().map(|n| n.text.lines().next().unwrap().into()).collect();
        assert_eq!(said, ["LibreOffice konnte nicht gestartet werden:", "Calc konnte nicht gestartet werden:"]);
    }
}
