//! Ablauf der Oberfläche ohne Fenster: Stand je Anwendung, Versionsprüfung und Installation in
//! Arbeitsthreads, Meldungen. Übersicht und Einzel-Updater unterscheiden sich nur in den Texten.
//!
//! `is_installed` holt eine liegengebliebene Sicherung (`App.alt`) zurück. Das darf nie mitten in
//! einen Austausch fallen: der Stand auf der Platte wird deshalb nur in `read_disk` gelesen, nie
//! beim Zeichnen und nie für eine Zeile, an der gerade gearbeitet wird.

use frameject::i18n::{t, tf};
use super::format::{installed_text, progress_detail};
use super::guest::{self, guest_view, Guest, GuestRow, Offer, Program};
use super::rows::{row_view, summary, Action, Light, RowView};
use crate::folders::{self, Folders, Main};
use crate::install::{install_release, renew_starters};
use crate::launch::launch;
use crate::selfupdate::{self, Info};
use crate::language;
use crate::sources::{language_before, Changes, Overrides};
use crate::apps::Category;
use crate::spec::{AppSpec, Release};
use crate::state::{app_in_use, foreign_install, installed_language, installed_release, is_installed};
use office::places;
use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// Was ein Arbeitsthread mitteilt. `usize` ist die Zeile, bei Prüfungen steht deren Durchgang davor.
#[derive(Debug)]
pub enum Event {
    Release(u32, usize, Release),
    CheckFailed(u32, usize, String),
    Status(String),
    Progress(u64, u64),
    Installed(usize, Release),
    Warning(String),
    InstallFailed(usize, String),
    InstallDone,
    /// Dasselbe für die Gäste, `usize` zählt in `guests`
    GuestOffer(u32, usize, Offer),
    GuestCheckFailed(u32, usize, String),
    GuestUpdated(usize),
    GuestFailed(usize, String),
    /// Das eigene Fenster ist wieder zu
    GuestClosed(usize),
    /// Neuere Ausgabe von Portaject selbst und ob sie sich hier austauschen lässt. `bool`: jemand hat danach gefragt.
    OwnUpdate(bool, Option<(Info, bool)>),
    OwnCheckFailed(bool, String),
    OwnDone(std::result::Result<(), String>),
}

/// Eine sichtbare Zeile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Line {
    App(usize),
    Guest(usize),
    /// Einzelnes Programm eines Gastes
    Part(usize, Program),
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

pub struct Row {
    pub spec: &'static AppSpec,
    pub root: PathBuf,
    /// Hauptzeile dieses Kanals
    pub parent: Option<usize>,
    /// Durchgang der letzten Abfrage, 0 heißt noch keine. Ergebnisse älterer Durchgänge verfallen.
    run: u32,
    pub release: Option<Release>,
    build: Option<String>,
    /// Sprache des installierten Pakets, siehe `installed_language`
    pub lang: Option<String>,
    pub present: bool,
    /// Spalten "installiert" und "verfügbar"
    pub installed: String,
    pub available: String,
    /// Woran die letzte Abfrage scheiterte
    pub error: Option<String>,
    pub view: RowView,
}

const PENDING: RowView = RowView { light: Light::Unknown, action: Action::Pending, action_enabled: false, needs_update: false, newer_than_offered: false };

/// Meldung für den Benutzer.
#[derive(Debug, PartialEq)]
pub struct Notice {
    pub error: bool,
    pub text: String,
}

pub struct Model {
    pub rows: Vec<Row>,
    /// Anwendungen mit eigenem Fenster, im Einzel-Updater keine
    pub guests: Vec<GuestRow>,
    /// Einzel-Updater: nur eine Anwendung mit ihren Kanälen
    pub single: bool,
    /// Ordner der Übersicht
    base: PathBuf,
    /// Beispieldaten für Fotos
    pub demo: bool,
    pub busy: bool,
    pub status: String,
    /// Anteil 0..1, `None` ohne laufenden Vorgang
    pub progress: Option<f32>,
    pub detail: String,
    pub notices: VecDeque<Notice>,
    /// Geänderte Abfrage-Adressen
    pub overrides: Overrides,
    /// Aufgeklappte Hauptzeilen, je `AppSpec::key`
    open: BTreeSet<&'static str>,
    run: u32,
    /// Im laufenden Vorgang ist etwas gescheitert
    failed: bool,
    /// Während einer Installation wurde die Sprache der Oberfläche gewechselt
    language_waits: bool,
    /// Neuere Ausgabe von Portaject. `false`: hier fehlen die Schreibrechte.
    pub own_update: Option<(Info, bool)>,
    /// Die Suche danach läuft
    pub own_check: bool,
    /// Antwort für ein Fenster, das weder Fehler noch Warnung ist
    pub told: Option<String>,
    /// Ausgetauscht, jetzt muss das Fenster neu starten
    pub restart: bool,
    sink: Sink,
    rx: Receiver<Event>,
}

fn close_first() -> String {
    t("Bitte zuerst alle Fenster davon schließen.", "Please close all of its windows first.").into()
}

impl Model {
    /// Alle `specs` unterhalb von `base`, Kanäle hinter ihrer Hauptzeile.
    pub fn overview(base: &Path, specs: &[&'static AppSpec], wake: impl Fn() + Send + Sync + 'static) -> Model {
        Model::new(specs.iter().map(|s| (*s, s.app_dir(base))).collect(), false, base.into(), wake)
    }

    /// Nur `spec` und seine Kanäle, installiert in `root`.
    pub fn single(root: &Path, spec: &'static AppSpec, wake: impl Fn() + Send + Sync + 'static) -> Model {
        Model::new(crate::apps::family(spec).map(|s| (s, root.to_path_buf())).collect(), true, places::base(root), wake)
    }

    fn new(apps: Vec<(&'static AppSpec, PathBuf)>, single: bool, base: PathBuf, wake: impl Fn() + Send + Sync + 'static) -> Model {
        let (tx, rx) = channel();
        let mut main = None;
        let row = |(i, (spec, root)): (usize, (&'static AppSpec, PathBuf))| {
            if spec.channel.is_none() {
                main = Some(i);
            }
            let parent = main.filter(|_| spec.channel.is_some());
            Row { spec, root, parent, run: 0, release: None, build: None, lang: None, present: false, installed: "—".into(), available: "—".into(), error: None, view: PENDING }
        };
        Model {
            rows: apps.into_iter().enumerate().map(row).collect(),
            guests: Vec::new(),
            single,
            base,
            demo: false,
            busy: false,
            status: String::new(),
            progress: None,
            detail: String::new(),
            notices: VecDeque::new(),
            overrides: Overrides::default(),
            open: BTreeSet::new(),
            run: 0,
            failed: false,
            language_waits: false,
            own_update: None,
            own_check: false,
            told: None,
            restart: false,
            sink: Sink { tx, wake: Arc::new(wake) },
            rx,
        }
    }

    /// Hängt Anwendungen mit eigenem Fenster an, ihre Ordner liegen in `base`.
    pub fn add_guests(&mut self, base: &Path, guests: Vec<Arc<dyn Guest>>) {
        self.guests.extend(guests.into_iter().map(|guest| GuestRow {
            root: places::root(base, guest.dir()),
            guest,
            run: 0,
            stand: Default::default(),
            offer: None,
            installed: "—".into(),
            available: "—".into(),
            note: None,
            view: PENDING,
            window: false,
        }));
    }

    /// Einzel-Updater mit nur einer Zeile, dann sind die Texte ausführlicher.
    fn alone(&self) -> bool {
        self.single && self.visible().len() == 1
    }

    /// Anzahl für "Alle aktualisieren".
    pub fn pending(&self) -> usize {
        self.rows.iter().filter(|r| r.view.needs_update).count() + self.guests.iter().filter(|g| g.wants_update()).count()
    }

    // -- Kanäle auf- und zuklappen

    pub fn has_channels(&self, i: usize) -> bool {
        self.rows.iter().any(|r| r.parent == Some(i))
    }

    pub fn is_open(&self, i: usize) -> bool {
        self.rows.get(i).is_some_and(|r| self.open.contains(r.spec.key))
    }

    /// Hauptzeilen immer, Kanäle aufgeklappt oder installiert: ein veralteter darf nicht verborgen sein.
    fn shows(&self, i: usize) -> bool {
        self.rows.get(i).is_some_and(|r| r.present || r.parent.is_none_or(|p| self.is_open(p)))
    }

    pub fn visible(&self) -> Vec<usize> {
        (0..self.rows.len()).filter(|&i| self.shows(i)).collect()
    }

    /// Alles, was die Übersicht zeigt: erst die Browser und Mailprogramme, dahinter die Gäste mit ihren Programmen.
    pub fn lines(&self) -> Vec<Line> {
        let mut all: Vec<Line> = self.visible().into_iter().map(Line::App).collect();
        for (g, row) in self.guests.iter().enumerate() {
            all.push(Line::Guest(g));
            if self.open.contains(row.guest.key()) {
                all.extend(row.stand.programs.iter().map(|&p| Line::Part(g, p)));
            }
        }
        all
    }

    pub fn category(&self, line: Line) -> Category {
        match line {
            Line::App(i) => self.rows[i].spec.category,
            Line::Guest(g) | Line::Part(g, _) => self.guests[g].guest.category(),
        }
    }

    /// Überschrift über der Zeile `n` von `lines`. Im Einzel-Updater gibt es keine.
    pub fn group_title(&self, lines: &[Line], n: usize) -> Option<&'static str> {
        let category = |n: usize| self.category(lines[n]);
        (!self.single && (n == 0 || category(n) != category(n - 1))).then(|| category(n).title())
    }

    pub fn toggle(&mut self, line: Line) {
        let key = match line {
            Line::App(i) => self.rows.get(i).map(|r| r.spec.key),
            Line::Guest(g) => self.guests.get(g).map(|g| g.guest.key()),
            Line::Part(..) => None,
        };
        let Some(key) = key else { return };
        if !self.open.remove(key) {
            self.open.insert(key);
        }
        self.check_new();
    }

    /// Aufgeklappte Zeilen für die Einstellungen, mit Komma getrennt. Ein Einzel-Updater reicht die der
    /// anderen Anwendungen durch, er teilt sich die Datei mit der Übersicht.
    pub fn open_keys(&self) -> String {
        self.open.iter().copied().collect::<Vec<_>>().join(",")
    }

    pub fn set_open(&mut self, keys: &str) {
        self.open = keys.split(',').filter_map(|k| crate::apps::all().map(|s| s.key).chain(guest::KEYS).find(|key| *key == k)).collect();
    }

    pub fn is_guest_open(&self, g: usize) -> bool {
        self.guests.get(g).is_some_and(|g| self.open.contains(g.guest.key()))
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
            // Ergebnis einer Prüfung, die inzwischen neu gestartet wurde
            Event::Release(run, i, _) | Event::CheckFailed(run, i, _) if self.rows.get(i).is_none_or(|r| r.run != run) => {}
            Event::GuestOffer(run, g, _) | Event::GuestCheckFailed(run, g, _) if self.guests.get(g).is_none_or(|r| r.run != run) => {}
            Event::GuestOffer(_, g, offer) => {
                let row = &mut self.guests[g];
                row.available = offer.release.version.clone();
                (row.view, row.note) = guest_view(&offer);
                row.offer = Some(offer);
                if !self.busy {
                    self.read_guest(g);
                    self.summarize(None);
                }
            }
            Event::GuestCheckFailed(_, g, message) => {
                let row = &mut self.guests[g];
                row.available = "—".into();
                row.note = Some(message);
                // Das Fenster bleibt erreichbar, dort steht die Downloadquelle
                row.view = RowView { light: Light::Failed, action: Action::SetUp, action_enabled: true, ..PENDING };
                if !self.busy {
                    self.status = tf("{}: Versionsprüfung fehlgeschlagen.", "{}: version check failed.", &[row.guest.name()]);
                }
            }
            // Was jetzt gilt, sagt die nächste Abfrage
            Event::GuestUpdated(g) => self.guests[g].run = 0,
            Event::GuestFailed(g, message) => {
                self.failed = true;
                let row = &mut self.guests[g];
                self.notices.push_back(Notice { error: true, text: format!("{}:\n\n{message}", row.guest.name()) });
                // Vielleicht lag es am Stand von vorhin
                row.run = 0;
            }
            Event::GuestClosed(g) => {
                self.guests[g].window = false;
                self.guests[g].run = 0;
                if !self.busy {
                    self.read_guest(g);
                    self.check_new();
                }
            }
            Event::Release(_, i, release) => {
                self.offer(i, release);
                // Während einer Installation nur merken, `InstallDone` wertet aus
                if !self.busy {
                    self.read_disk(i);
                    self.summarize(None);
                }
            }
            Event::CheckFailed(_, i, message) => {
                let alone = self.alone();
                let Some(row) = self.rows.get_mut(i) else { return };
                row.available = "—".into();
                row.error = Some(message.clone());
                row.view = RowView { light: Light::Failed, action: Action::None, ..PENDING };
                if alone {
                    self.status = t("Die Versionsprüfung ist fehlgeschlagen.", "The version check failed.").into();
                    self.notices.push_back(Notice { error: true, text: message });
                } else {
                    self.status = tf("{}: Versionsprüfung fehlgeschlagen.", "{}: version check failed.", &[row.spec.short_name]);
                }
            }
            Event::OwnUpdate(asked, found) => {
                self.own_check = false;
                if asked && found.is_none() {
                    self.told = Some(tf("Portaject {} ist aktuell.", "Portaject {} is up to date.", &[env!("CARGO_PKG_VERSION")]));
                }
                self.own_update = found;
            }
            Event::OwnCheckFailed(asked, message) => {
                self.own_check = false;
                // Beim Start stört es niemanden, die Browser melden ein fehlendes Netz selbst
                if asked {
                    self.notices.push_back(Notice { error: true, text: tf("Nach einer neuen Version von Portaject konnte nicht gesucht werden:\n\n{}", "Could not check for a new version of Portaject:\n\n{}", &[&message]) });
                }
            }
            Event::OwnDone(result) => {
                match result {
                    Ok(()) => self.restart = true,
                    Err(text) => self.notices.push_back(Notice { error: true, text }),
                }
                self.handle(Event::InstallDone);
            }
            Event::Status(text) => self.status = text,
            Event::Progress(done, total) => {
                self.progress = Some(if total > 0 { (done as f64 / total as f64) as f32 } else { 0.0 });
                self.detail = progress_detail(done, total);
            }
            Event::Installed(i, release) => {
                self.offer(i, release);
                self.read_disk(i);
            }
            Event::Warning(text) => self.notices.push_back(Notice { error: false, text }),
            Event::InstallFailed(i, message) => {
                self.failed = true;
                self.read_disk(i);
                let Some(row) = self.rows.get(i) else { return };
                let text = if self.alone() { message } else { format!("{}:\n\n{}", row.spec.app_name, message) };
                self.notices.push_back(Notice { error: true, text });
            }
            Event::InstallDone => {
                self.busy = false;
                (self.progress, self.detail) = (None, String::new());
                for i in 0..self.rows.len() {
                    self.read_disk(i);
                }
                for g in 0..self.guests.len() {
                    self.read_guest(g);
                }
                let failed = std::mem::take(&mut self.failed);
                let done = self.rows.first().filter(|r| self.alone() && r.present).and_then(|r| Some(tf("{} {} wurde installiert.", "{} {} has been installed.", &[r.spec.app_name, &r.release.as_ref()?.display])));
                match (self.alone(), failed) {
                    (true, true) => self.status = t("Der Vorgang wurde abgebrochen.", "The operation was cancelled.").into(),
                    (true, false) => self.summarize(done),
                    _ => self.summarize(None),
                }
                if std::mem::take(&mut self.language_waits) {
                    self.ui_language_changed();
                }
                // Während der Installation aufgeklappt
                self.check_new();
            }
        }
    }

    fn offer(&mut self, i: usize, release: Release) {
        if let Some(row) = self.rows.get_mut(i) {
            row.available = release.display.clone();
            row.release = Some(release);
        }
    }

    /// Stand einer Zeile von der Platte lesen und bewerten. Nie während an ihr gearbeitet wird.
    fn read_disk(&mut self, i: usize) {
        let Some(row) = self.rows.get_mut(i) else { return };
        row.lang = installed_language(row.spec, &row.root, language_before(&row.spec.source, &self.overrides.of(row.spec.key)).as_deref());
        let (build, display) = installed_release(row.spec, &row.root);
        row.present = is_installed(row.spec, &row.root);
        row.installed = installed_text(build.as_deref(), display, row.present);
        row.build = build;
        // Ohne Angebot bleibt die Bewertung, wie sie ist, etwa nach einer fehlgeschlagenen Prüfung
        if row.release.is_some() {
            row.view = row_view(row.present, row.build.as_deref(), row.lang.as_deref(), row.release.as_ref());
        }
        if foreign_install(row.spec, &row.root) {
            row.present = false;
            row.installed = "Ungoogled".into();
            row.view = RowView { light: Light::Foreign, ..PENDING };
        }
    }

    /// Stand eines Gastes. Solange sein Fenster offen ist, kann dort gerade ausgetauscht werden.
    fn read_guest(&mut self, g: usize) {
        let row = &mut self.guests[g];
        if row.window {
            return;
        }
        row.stand = row.guest.read(&row.root);
        let version = row.stand.version.as_deref();
        row.installed = installed_text(version.filter(|v| !v.is_empty()), None, version.is_some());
    }

    /// Statuszeile nach Prüfung oder Installation; `own` geht vor.
    fn summarize(&mut self, own: Option<String>) {
        let text = own.or_else(|| if self.alone() { self.single_status() } else {
            let ahead = self.rows.iter().map(|r| r.view).chain(self.guests.iter().map(|g| g.view)).filter(|v| v.newer_than_offered).count();
            let installed = self.rows.iter().filter(|r| r.present).count() + self.guests.iter().filter(|g| g.present()).count();
            summary(self.pending(), ahead, installed, self.rows.iter().any(|r| r.release.is_some()) || self.guests.iter().any(|g| g.offer.is_some()))
        });
        if let Some(text) = text {
            self.status = text;
        }
    }

    fn single_status(&self) -> Option<String> {
        let row = self.rows.first()?;
        let name = row.spec.app_name;
        row.release.as_ref()?;
        Some(match row.view.action {
            Action::Install => tf("{} ist noch nicht installiert.", "{} is not installed yet.", &[name]),
            Action::Current => tf("{} ist aktuell.", "{} is up to date.", &[name]),
            Action::Update => t("Ein Update ist verfügbar.", "An update is available.").into(),
            Action::SwitchLanguage => tf("{} ist in einer anderen Sprache installiert.", "{} is installed in a different language.", &[name]),
            // Etwa weil die Bezugsquelle eine Ausgabe zurückgezogen hat. Kein Fehler, aber kein Update.
            Action::Downgrade => t("Installiert ist neuer als angeboten.", "The installed version is newer than the one offered.").into(),
            // Die übrigen gibt es nur bei Gästen
            Action::None | Action::Pending | Action::SetUp | Action::Rearrange | Action::StepBack => return None,
        })
    }

    // -- Versionsprüfung

    /// Fragt alle sichtbaren Zeilen neu ab.
    pub fn check(&mut self) {
        if self.busy {
            return;
        }
        // Erst der Stand auf der Platte, er entscheidet, welche Kanäle zu sehen sind
        for i in 0..self.rows.len() {
            self.rows[i].run = 0;
            self.rows[i].release = None;
            self.rows[i].available = "—".into();
            self.rows[i].view = PENDING;
            self.read_disk(i);
        }
        for g in 0..self.guests.len() {
            self.guests[g].run = 0;
            self.read_guest(g);
        }
        self.check_new();
    }

    /// Fragt ab, was zu sehen, aber noch nicht abgefragt ist, ein Thread je Zeile.
    fn check_new(&mut self) {
        if self.busy {
            return;
        }
        for i in 0..self.rows.len() {
            if self.rows[i].run == 0 && self.shows(i) {
                self.ask(i);
            }
        }
        for g in 0..self.guests.len() {
            // Nach dem Schließen des Fensters gilt ohnehin eine neue Auswahl
            if self.guests[g].run == 0 && !self.guests[g].window {
                self.ask_guest(g);
            }
        }
    }

    fn ask_guest(&mut self, g: usize) {
        self.run += 1;
        let run = self.run;
        self.status = t("Suche nach Updates …", "Checking for updates …").into();
        let row = &mut self.guests[g];
        (row.run, row.offer, row.note, row.view) = (run, None, None, PENDING);
        row.available = "…".into();
        let (guest, root, sink) = (row.guest.clone(), row.root.clone(), self.sink.clone());
        let started = std::thread::Builder::new().spawn(move || {
            sink.post(match guest.fetch(&root) {
                Ok(offer) => Event::GuestOffer(run, g, offer),
                Err(e) => Event::GuestCheckFailed(run, g, e.0),
            })
        });
        if let Err(e) = started {
            self.handle(Event::GuestCheckFailed(run, g, e.to_string()));
        }
    }

    fn ask(&mut self, i: usize) {
        self.run += 1;
        let run = self.run;
        self.status = t("Suche nach Updates …", "Checking for updates …").into();
        let row = &mut self.rows[i];
        row.run = run;
        row.release = None;
        row.available = "…".into();
        row.error = None;
        row.view = PENDING;
        let (source, changes, sink) = (row.spec.source, self.overrides.of(row.spec.key), self.sink.clone());
        let wanted = language::wanted(row.spec, &row.root);
        let lang = language::package(row.spec, &wanted, &language::windows());
        self.read_disk(i);
        let started = std::thread::Builder::new().spawn(move || {
            let found = if wanted == language::Wanted::Windows { source.fetch_automatic(&changes, &lang) } else { source.fetch(&changes, &lang) };
            sink.post(match found {
                Ok(release) => Event::Release(run, i, release),
                Err(e) => Event::CheckFailed(run, i, e.0),
            })
        });
        if let Err(e) = started {
            self.handle(Event::CheckFailed(run, i, e.to_string()));
        }
    }

    // -- Downloadquellen und Ordner

    /// Übernimmt geänderte Adressen und fragt nur die betroffenen Zeilen neu ab.
    pub fn set_overrides(&mut self, new: Overrides) {
        let old = std::mem::replace(&mut self.overrides, new);
        for row in &mut self.rows {
            if old.of(row.spec.key) != self.overrides.of(row.spec.key) {
                row.run = 0;
            }
        }
        self.check_new();
    }

    /// Alle Zeilen, beim Einzel-Updater dahinter die übrigen Anwendungen: auch deren Ordner sind tabu.
    pub fn folders(&self) -> Vec<folders::Entry> {
        let mut all: Vec<_> = self.rows.iter().map(|r| folders::Entry::new(r.spec, r.root.clone(), &self.base)).collect();
        if self.single {
            all.extend(crate::apps::all().filter(|s| self.rows.iter().all(|r| r.spec.key != s.key)).map(|s| folders::Entry::new(s, s.app_dir(&self.base), &self.base)));
        }
        all
    }

    /// Hauptordner aller Anwendungen. Der Einzel-Updater liegt selbst darin und stellt keine um.
    pub fn mains(&self) -> Vec<Main> {
        if self.single { Vec::new() } else { crate::moving::names().map(|n| Main::load(n, &self.base)).collect() }
    }

    /// Eigene Downloadquelle von LibreOffice. Sie steht bei dessen übriger Auswahl, damit beide Fenster dieselbe zeigen.
    pub fn guest_url(&self) -> Option<String> {
        let root = &self.guests.first().filter(|_| !self.demo)?.root;
        office::config::load_wish(&root.join(office::config::FILE)).url
    }

    pub fn set_guest_url(&mut self, url: Option<String>) -> bool {
        let Some(row) = self.guests.first_mut().filter(|_| !self.busy) else { return false };
        let result = if row.window || office::install::locked(&row.root) {
            Err(close_first())
        } else {
            office::config::save_url(&row.root, url).map_err(|e| e.0)
        };
        match result {
            Ok(()) => row.run = 0,
            Err(e) => {
                self.notices.push_back(Notice { error: true, text: format!("LibreOffice:\n\n{e}") });
                return false;
            }
        }
        self.check_new();
        true
    }

    pub fn base(&self) -> &Path {
        &self.base
    }

    /// Stellt Hauptordner um. Starter, Einzel-Updater und Startkonfiguration kommen mit, sonst nichts. `true`: alles gespeichert.
    pub fn set_mains(&mut self, new: &[Main]) -> bool {
        if self.busy {
            return false;
        }
        let mut saved = true;
        for m in new {
            if let Err(text) = self.set_main(m) {
                saved = false;
                self.notices.push_back(Notice { error: true, text: format!("{}:\n\n{text}", m.name) });
            }
        }
        self.summarize(None);
        self.check_new();
        saved
    }

    fn set_main(&mut self, m: &Main) -> std::result::Result<(), String> {
        let (old, root) = (places::root(&self.base, m.name), m.path(&self.base));
        let guest = self.guests.iter().position(|g| g.guest.dir() == m.name);
        if guest.is_some_and(|g| self.guests[g].window || self.guests[g].guest.in_use(&old)) {
            return Err(close_first());
        }
        let text = |e: std::io::Error| e.to_string();
        let _one = crate::moving::lock();
        crate::moving::bring(m.name, &old, &root).map_err(text)?;
        // Erst der Rückverweis: ohne Eintrag gilt er nicht, ein Eintrag ohne ihn ließe die Starter im Dunkeln
        if !places::same(&root, &self.base.join(m.name)) {
            places::link_back(&self.base, &root).map_err(text)?;
        }
        places::save(&self.base, m.name, &m.dir).map_err(text)?;
        let root = places::root(&self.base, m.name);
        crate::moving::finish(m.name, &old, &root);
        for i in 0..self.rows.len() {
            if self.rows[i].spec.folder_name == m.name {
                self.rows[i].root = root.clone();
                self.read_disk(i);
                self.rows[i].run = 0;
            }
        }
        if let Some(g) = guest {
            let row = &mut self.guests[g];
            row.root = root;
            row.guest.begin(&row.root);
            row.run = 0;
            self.read_guest(g);
        }
        Ok(())
    }

    /// Speichert geänderte Ordner und liest den Stand dort neu. Verschoben wird nichts. `true`: alles gespeichert.
    pub fn set_folders(&mut self, new: &[(usize, Folders)]) -> bool {
        if self.busy {
            return false;
        }
        let mut saved = true;
        for (i, f) in new {
            let Some(row) = self.rows.get(*i) else { continue };
            if let Err(e) = folders::save(row.spec, &row.root, f) {
                saved = false;
                self.notices.push_back(Notice { error: true, text: format!("{}:\n\n{}", row.spec.app_name, e.0) });
            }
            self.read_disk(*i);
        }
        self.summarize(None);
        self.check_new();
        saved
    }

    // -- Sprachen

    /// Speichert die Sprache einzelner Einträge, `None` heißt "Automatisch". `true`: alles gespeichert.
    pub fn set_languages(&mut self, new: &[(usize, Option<String>)]) -> bool {
        if self.busy {
            return false;
        }
        let mut done = Vec::new();
        for (i, code) in new {
            let Some(row) = self.rows.get(*i) else { continue };
            match language::save(row.spec, &row.root, code.as_deref()) {
                Ok(()) => done.push(*i),
                Err(e) => self.notices.push_back(Notice { error: true, text: format!("{}:\n\n{}", row.spec.app_name, e.0) }),
            }
        }
        self.languages_changed(&done);
        done.len() == new.len()
    }

    /// Die Sprache der Oberfläche steht neu in der Datei: Einträge ohne eigene Wahl ziehen mit.
    pub fn ui_language_changed(&mut self) {
        if self.busy {
            self.language_waits = true;
            return;
        }
        let follow: Vec<usize> = (0..self.rows.len()).filter(|&i| language::own(self.rows[i].spec, &self.rows[i].root).is_none()).collect();
        for i in 0..self.rows.len() {
            self.read_disk(i);
            // Die Fehlertexte stehen noch in der alten Sprache da
            if self.rows[i].error.is_some() {
                self.rows[i].run = 0;
            }
        }
        for g in self.guests.iter_mut().filter(|g| g.note.is_some()) {
            g.run = 0;
        }
        self.renew_neighbours();
        self.languages_changed(&follow);
    }

    /// Im Einzel-Updater gilt die Wahl über die gemeinsame `Portaject.json` auch für die übrigen Browser. Ohne
    /// `is_installed`: dort kann gerade ein anderes Fenster installieren.
    fn renew_neighbours(&mut self) {
        let base = self.base.clone();
        if !self.single || !base.join("Portaject.json").is_file() {
            return;
        }
        for spec in crate::apps::all().filter(|s| self.rows.iter().all(|r| r.spec.key != s.key)) {
            let root = spec.app_dir(&base);
            if spec.exe_path(&root).is_file() {
                self.notices.extend(renew_starters(spec, &root).into_iter().map(|text| Notice { error: false, text }));
            }
        }
    }

    fn languages_changed(&mut self, rows: &[usize]) {
        for &i in rows {
            let row = &mut self.rows[i];
            if row.present {
                self.notices.extend(renew_starters(row.spec, &row.root).into_iter().map(|text| Notice { error: false, text }));
            }
            if language::support(row.spec) == language::Support::Package {
                row.run = 0;
            }
        }
        self.summarize(None);
        self.check_new();
    }

    // -- Portaject selbst

    /// Sucht nach einer neuen Ausgabe von Portaject. `asked`: auf Wunsch, dann gibt es immer eine Antwort.
    pub fn check_own(&mut self, asked: bool) {
        if self.own_check || self.busy || self.demo {
            return;
        }
        self.own_check = true;
        let (base, sink) = (self.base.clone(), self.sink.clone());
        let started = std::thread::Builder::new().spawn(move || {
            sink.post(match selfupdate::check() {
                Ok(found) => Event::OwnUpdate(asked, found.map(|info| (info, selfupdate::writable(&base)))),
                Err(e) => Event::OwnCheckFailed(asked, e.0),
            })
        });
        if let Err(e) = started {
            self.handle(Event::OwnCheckFailed(asked, e.to_string()));
        }
    }

    /// Tauscht Portaject aus, `program` ist der Name der laufenden exe.
    pub fn update_own(&mut self, program: String) {
        let Some((info, _)) = self.own_update.clone().filter(|(_, writable)| *writable && !self.busy && !self.demo) else { return };
        self.busy = true;
        self.progress = Some(0.0);
        let (base, sink) = (self.base.clone(), self.sink.clone());
        let started = std::thread::Builder::new().spawn(move || {
            let result = selfupdate::install(&base, &program, &info, &mut |text| sink.post(Event::Status(text.into())), &mut |done, total| sink.post(Event::Progress(done, total)));
            sink.post(Event::OwnDone(result.map_err(|e| e.0)));
        });
        if let Err(e) = started {
            self.handle(Event::OwnDone(Err(e.to_string())));
        }
    }

    // -- Installation

    pub fn update_all(&mut self) {
        let all = (0..self.rows.len()).filter(|&i| self.rows[i].view.needs_update).collect::<Vec<_>>();
        let guests = (0..self.guests.len()).filter(|&g| self.guests[g].wants_update()).collect::<Vec<_>>();
        self.install(&all, &guests);
    }

    pub fn install_one(&mut self, i: usize) {
        if self.rows.get(i).is_some_and(|r| r.view.action_enabled) {
            self.install(&[i], &[]);
        }
    }

    /// Der rechte Knopf eines Gastes.
    pub fn guest_action(&mut self, g: usize) {
        let Some(row) = self.guests.get(g).filter(|r| r.view.action_enabled && !r.window && !self.busy) else { return };
        match row.view.action {
            Action::Update => self.install(&[], &[g]),
            action => self.open_window(g, action == Action::Install),
        }
    }

    fn open_window(&mut self, g: usize, choose: bool) {
        let row = &mut self.guests[g];
        let opened = row.guest.open(&row.root, choose).and_then(|closed| {
            let sink = self.sink.clone();
            std::thread::Builder::new().spawn(move || {
                closed();
                sink.post(Event::GuestClosed(g));
            })?;
            Ok(())
        });
        match opened {
            Ok(()) => row.window = true,
            Err(e) => self.notices.push_back(Notice { error: true, text: e.0 }),
        }
    }

    pub fn start_guest(&mut self, g: usize, program: Option<Program>) {
        let Some(row) = self.guests.get(g).filter(|_| !self.busy) else { return };
        if let Err(e) = row.guest.start(&row.root, program) {
            let name = program.map_or(row.guest.name(), Program::title);
            self.notices.push_back(Notice { error: true, text: tf("{} ließ sich nicht starten:\n\n{}", "{} could not be started:\n\n{}", &[name, &e.to_string()]) });
        }
    }

    fn install(&mut self, indices: &[usize], guests: &[usize]) {
        if self.busy || indices.is_empty() && guests.is_empty() {
            return;
        }
        let blocked: Vec<&str> = indices.iter().map(|&i| &self.rows[i]).filter(|r| app_in_use(r.spec, &r.root)).map(|r| r.spec.app_name).collect();
        if !blocked.is_empty() {
            let text = if indices.len() == 1 {
                tf("{} läuft noch.\n\nBitte das Programm vollständig schließen und den Vorgang erneut starten.", "{} is still running.\n\nPlease close it completely and try again.", &[blocked[0]])
            } else {
                tf("Diese Anwendung läuft noch: {}\n\nBitte vollständig schließen und den Vorgang erneut starten.", "Still running: {}\n\nPlease close completely and try again.", &[&blocked.join(", ")])
            };
            self.notices.push_back(Notice { error: false, text });
            return;
        }
        // Ein laufender Gast hält die anderen nicht auf
        let (running, guests): (Vec<usize>, Vec<usize>) = guests.iter().partition(|&&g| self.guests[g].guest.in_use(&self.guests[g].root));
        for g in running {
            let row = &mut self.guests[g];
            row.note = Some(t("Läuft noch und wurde ausgelassen", "Still running and was skipped").into());
            self.notices.push_back(Notice { error: false, text: tf("{} läuft noch.\n\nBitte das Programm vollständig schließen und den Vorgang erneut starten.", "{} is still running.\n\nPlease close it completely and try again.", &[row.guest.name()]) });
        }
        let guest_jobs: Vec<GuestJob> = guests.iter().filter_map(|&g| self.guests.get(g).and_then(|r| Some((g, r.guest.clone(), r.root.clone(), r.offer.clone()?)))).collect();
        if indices.is_empty() && guest_jobs.is_empty() {
            return;
        }
        let jobs: Vec<Job> = indices.iter().filter_map(|&i| self.rows.get(i).and_then(|r| Some((i, r.spec, r.root.clone(), r.release.clone()?, self.overrides.of(r.spec.key))))).collect();
        self.busy = true;
        self.progress = Some(0.0);
        let sink = self.sink.clone();
        if let Err(e) = std::thread::Builder::new().spawn(move || install_worker(sink, jobs, guest_jobs)) {
            self.notices.push_back(Notice { error: true, text: e.to_string() });
            self.handle(Event::InstallDone);
        }
    }

    pub fn start(&mut self, i: usize) {
        let Some(row) = self.rows.get(i).filter(|_| !self.busy) else { return };
        if let Err(e) = launch(row.spec, &row.root, &[]) {
            self.notices.push_back(Notice { error: true, text: e.0 });
        }
    }

    /// Bildschirmfoto: feste Beispieldaten, ohne Netz und ohne Platte. `state`: `laden`, `download`, `aktuell`, `offen`.
    pub fn demo(&mut self, state: &str) {
        self.demo = true;
        if state == "neu" || state == "neu-gesperrt" {
            self.own_update = Some((Info { version: "3.0.1".into(), size: 0, sha256: String::new(), signature: String::new() }, state == "neu"));
        }
        if state == "offen" || state == "sprache" {
            self.set_open("brave,opera,firefox,libreoffice");
            if self.single {
                self.open.extend(self.rows.first().map(|r| r.spec.key));
            }
        }
        for row in &mut self.rows {
            let (have, offer) = match row.spec.key {
                "brave" => ("1.101.68", "1.101.68"),
                "brave-beta" => ("1.103.40", "1.103.53"),
                "brave-nightly" => ("", "1.104.26"),
                "chrome" => ("159.0.8154.113", "159.0.8154.113"),
                "chromium-stable" => ("", "159.0.8154.113"),
                "chromium" => ("159.0.8154.112-1.1", "159.0.8154.112-1.1"),
                "iron" => ("", "159.0.8350.0"),
                "librewolf" => ("162.0.1-1", "162.0.1-1"),
                "vivaldi" => ("8.3.4191.69", "8.3.4191.69"),
                "vivaldi-snapshot" => ("", "8.4.4255.6"),
                "waterfox" => ("", "6.7.11"),
                "zen" => ("1.27.1b", "1.28b"),
                "zen-twilight" => ("", "1.29t (30.12. 00:16)"),
                "floorp" => ("12.21.6", "12.21.6"),
                "floorp-daylight" => ("", "12.21.6-daylight.1"),
                "edge" => ("158.0.4370.45", "159.0.4402.78"),
                "edge-beta" => ("160.0.4443.35", "160.0.4443.35"),
                "edge-dev" => ("", "161.0.4465.0"),
                "edge-canary" => ("", "162.0.4482.0"),
                "opera" => ("142.0.6098.63", "142.0.6098.63"),
                "opera-gx" => ("", "142.0.6098.68"),
                "opera-developer" => ("", "144.0.6123.0"),
                "firefox" => ("162.0.2", "162.0.2"),
                "firefox-beta" | "firefox-devedition" => ("", "163.0b7"),
                "firefox-nightly" => ("", "164.0a1 (26.12. 12:30)"),
                "firefox-esr" => ("", "153.9.0esr"),
                "thunderbird" => ("162.0", "162.0"),
                _ => ("", "—"),
            };
            let have = if state == "aktuell" { offer } else { have };
            let release = Release { build: offer.into(), display: offer.into(), filename: String::new(), size: 0, checksum: String::new(), urls: Vec::new(), lang: Some("en-US".into()) };
            row.present = !have.is_empty();
            row.build = row.present.then(|| have.to_string());
            row.installed = installed_text(row.build.as_deref(), None, row.present);
            if state == "sprache" && row.spec.key == "firefox" {
                row.lang = Some("de".into());
            }
            if state == "laden" {
                row.available = "…".into();
            } else {
                row.view = row_view(row.present, row.build.as_deref(), row.lang.as_deref(), Some(&release));
                row.available = offer.into();
                row.release = Some(release);
            }
        }
        for row in &mut self.guests {
            let have = if state == "aktuell" { "26.8.4" } else { "26.8.3" };
            row.stand = guest::Stand { version: Some(have.into()), programs: Program::ALL.into() };
            row.installed = have.into();
            row.available = "…".into();
            if state != "laden" {
                let release = office::source::Release { version: "26.8.4".into(), preview: false, file: office::download::RemoteFile { url: String::new(), size: 0, sha256: String::new() } };
                let offer = Offer { release, action: if state == "aktuell" { office::overview::Action::None } else { office::overview::Action::Update }, gone: false, wish: Default::default() };
                (row.view, row.note) = guest_view(&offer);
                row.available = offer.release.version.clone();
                row.offer = Some(offer);
            }
        }
        self.status = t("Suche nach Updates …", "Checking for updates …").into();
        self.summarize(None);
        if state == "download" {
            self.busy = true;
            let prefix = if self.alone() { "" } else { "[1/2] " };
            self.handle(Event::Status(prefix.to_string() + &tf("Lade {} {} herunter …", "Downloading {} {} …", &["Edge", "159.0.4402.78"])));
            self.handle(Event::Progress(78_643_200, 188_743_680));
        }
    }
}

type Job = (usize, &'static AppSpec, PathBuf, Release, Changes);
type GuestJob = (usize, Arc<dyn Guest>, PathBuf, Offer);

/// Arbeitet die Anwendungen der Reihe nach ab, ein Balken, ein Vorgang.
fn install_worker(sink: Sink, jobs: Vec<Job>, guests: Vec<GuestJob>) {
    let (apps, count) = (jobs.len(), jobs.len() + guests.len());
    let prefix = |n: usize| if count > 1 { format!("[{}/{}] ", n + 1, count) } else { String::new() };
    for (n, (i, spec, root, mut release, changes)) in jobs.into_iter().enumerate() {
        let prefix = prefix(n);
        if spec.source.kind.overwritten() {
            match spec.source.fetch(&changes, release.lang.as_deref().unwrap_or_default()) {
                Ok(fresh) => release = fresh,
                Err(e) => {
                    sink.post(Event::InstallFailed(i, e.0));
                    continue;
                }
            }
        }
        let result = install_release(
            spec,
            &root,
            &release,
            &mut |text| sink.post(Event::Status(format!("{prefix}{text}"))),
            &mut |done, total| sink.post(Event::Progress(done, total)),
        );
        sink.post(match result {
            Ok(warnings) => {
                warnings.into_iter().for_each(|w| sink.post(Event::Warning(w)));
                Event::Installed(i, release)
            }
            Err(e) => Event::InstallFailed(i, e.0),
        });
    }
    for (n, (g, guest, root, offer)) in guests.into_iter().enumerate() {
        let prefix = prefix(apps + n);
        let result = guest.update(&root, &offer, &mut |step| {
            // Die meisten Texte nennen ihn schon
            let (name, text) = (guest.name(), step.text());
            sink.post(Event::Status(if text.contains(name) { format!("{prefix}{text}") } else { format!("{prefix}{name}: {text}") }));
            let (done, total) = step.amount().unwrap_or_default();
            sink.post(Event::Progress(done, total));
        });
        sink.post(result.map_or_else(|e| Event::GuestFailed(g, e.0), |()| Event::GuestUpdated(g)));
    }
    sink.post(Event::InstallDone);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{BRAVE, BRAVE_BETA, BRAVE_NIGHTLY, CHROMIUM, EDGE, OPERA};
    use crate::state::write_state;
    use crate::testutil::testdir;

    fn release(build: &str) -> Release {
        Release { build: build.into(), display: build.into(), filename: String::new(), size: 0, checksum: String::new(), urls: Vec::new(), lang: None }
    }

    /// Installation vortäuschen: Programmdatei und gemerkter Stand.
    fn put(spec: &AppSpec, root: &Path, build: &str) {
        std::fs::create_dir_all(spec.install_dir(root)).unwrap();
        std::fs::write(spec.exe_path(root), b"x").unwrap();
        write_state(spec, &spec.install_dir(root), &release(build)).unwrap();
    }

    /// Als wäre jede Zeile einmal abgefragt, ohne Netz.
    fn asked_once(m: &mut Model) {
        m.run = 1;
        m.rows.iter_mut().for_each(|r| r.run = 1);
    }

    /// Brave aktuell, Edge veraltet, Opera fehlt.
    fn three(name: &str) -> Model {
        let base = testdir(name);
        put(&BRAVE, &BRAVE.app_dir(&base), "2.0");
        put(&EDGE, &EDGE.app_dir(&base), "1.0");
        std::fs::create_dir_all(OPERA.app_dir(&base)).unwrap();
        let mut m = Model::overview(&base, &[&BRAVE, &EDGE, &OPERA], || {});
        asked_once(&mut m);
        for i in 0..3 {
            m.handle(Event::Release(1, i, release("2.0")));
        }
        m
    }

    #[test]
    fn overview_after_check() {
        let m = three("model_check");
        let seen: Vec<_> = m.rows.iter().map(|r| (r.installed.as_str(), r.present, r.view.light, r.view.action)).collect();
        assert_eq!(seen, [("2.0", true, Light::Current, Action::Current), ("1.0", true, Light::Outdated, Action::Update), ("—", false, Light::Missing, Action::Install)]);
        assert_eq!(m.pending(), 1, "Fehlendes zählt nicht");
        assert_eq!(m.status, "1 Anwendung mit verfügbarem Update.");
    }

    /// Beim Start schweigt die Suche, auf Wunsch antwortet sie immer.
    #[test]
    fn own_update_speaks_only_when_asked() {
        let mut m = three("model_own");
        let info = Info { version: "99.0.1".into(), size: 1, sha256: String::new(), signature: String::new() };
        m.handle(Event::OwnUpdate(false, None));
        m.handle(Event::OwnCheckFailed(false, "kein Netz".into()));
        assert!(m.notices.is_empty() && m.told.is_none() && m.own_update.is_none());
        m.handle(Event::OwnUpdate(true, None));
        m.handle(Event::OwnCheckFailed(true, "kein Netz".into()));
        assert!(m.told.take().unwrap().contains("ist aktuell"));
        let said = m.notices.pop_front().unwrap();
        assert!(said.error && said.text.contains("kein Netz") && m.notices.is_empty());
        m.handle(Event::OwnUpdate(false, Some((info.clone(), true))));
        m.handle(Event::OwnCheckFailed(false, "kein Netz".into()));
        assert_eq!(m.own_update, Some((info, true)), "ein Fehler danach ändert nichts daran");
    }

    #[test]
    fn own_update_ends_like_an_installation() {
        let mut m = three("model_own_done");
        (m.busy, m.progress) = (true, Some(0.5));
        m.handle(Event::OwnDone(Err("gesperrt".into())));
        assert!(!m.busy && m.progress.is_none() && !m.restart);
        assert_eq!(m.notices.pop_front(), Some(Notice { error: true, text: "gesperrt".into() }));
        m.busy = true;
        m.handle(Event::OwnDone(Ok(())));
        assert!(!m.busy && m.restart && m.notices.is_empty());
        // Ohne Schreibrechte und während einer Installation passiert nichts
        m.own_update = Some((Info { version: "99.0.1".into(), size: 1, sha256: String::new(), signature: String::new() }, false));
        m.update_own("Portaject.exe".into());
        assert!(!m.busy);
    }

    #[test]
    fn old_check_results_are_dropped() {
        let mut m = three("model_run");
        m.rows[0].run = 2;
        m.rows[1].run = 2;
        m.handle(Event::Release(1, 0, release("9.9")));
        m.handle(Event::CheckFailed(1, 1, "x".into()));
        assert_eq!((m.rows[0].available.as_str(), m.rows[1].view.light), ("2.0", Light::Outdated));
    }

    #[test]
    fn failed_check_marks_the_row() {
        let mut m = three("model_failed");
        m.handle(Event::CheckFailed(1, 1, "kein Netz".into()));
        assert_eq!((m.rows[1].view.light, m.rows[1].view.action_enabled), (Light::Failed, false));
        assert_eq!(m.status, "Edge: Versionsprüfung fehlgeschlagen.");
        assert!(m.notices.is_empty(), "in der Übersicht ohne Dialog");
        assert_eq!(m.rows[1].error.as_deref(), Some("kein Netz"), "steht an der Zeile");
        assert_eq!(m.pending(), 0);
    }

    /// Mitten im Austausch liegt nur `App.alt` da. Wer dann nachsieht, holt sie zurück und stört die Installation.
    #[test]
    fn nothing_touches_the_disk_while_busy() {
        let mut m = three("model_busy");
        let edge = m.rows[1].root.clone();
        std::fs::rename(edge.join("App"), edge.join("App.alt")).unwrap();
        m.busy = true;
        m.handle(Event::Release(1, 1, release("3.0")));
        m.handle(Event::Progress(5, 10));
        m.check();
        m.update_all();
        m.start(1);
        assert!(edge.join("App.alt").exists() && !edge.join("App").exists(), "Sicherung unberührt");
        assert_eq!(m.progress, Some(0.5));
        m.handle(Event::InstallDone);
        assert!(edge.join("App").exists(), "danach wird sie zurückgeholt");
        assert!(!m.busy && m.progress.is_none());
        assert_eq!(m.rows[1].available, "3.0");
    }

    #[test]
    fn installed_and_failed_rows() {
        let mut m = three("model_install");
        m.busy = true;
        put(&EDGE, &m.rows[1].root.clone(), "2.0");
        m.handle(Event::Installed(1, release("2.0")));
        m.handle(Event::InstallFailed(2, "Prüfsumme falsch".into()));
        m.handle(Event::InstallDone);
        assert_eq!(m.rows[1].view.light, Light::Current);
        assert_eq!(m.rows[2].view.light, Light::Missing);
        assert_eq!(m.notices, [Notice { error: true, text: "Opera:\n\nPrüfsumme falsch".into() }]);
        assert_eq!(m.status, "Alle installierten Anwendungen sind aktuell.");
    }

    #[test]
    fn single_texts() {
        let root = testdir("model_single");
        let mut m = Model::single(&root, &BRAVE, || {});
        asked_once(&mut m);
        m.handle(Event::Release(1, 0, release("2.0")));
        assert_eq!((m.status.as_str(), m.rows[0].installed.as_str()), ("Brave ist noch nicht installiert.", "—"));
        for (build, text) in [("1.0", "Ein Update ist verfügbar."), ("2.0", "Brave ist aktuell."), ("3.0", "Installiert ist neuer als angeboten.")] {
            put(&BRAVE, &root, build);
            m.handle(Event::Release(1, 0, release("2.0")));
            assert_eq!(m.status, text);
        }
        m.busy = true;
        put(&BRAVE, &root, "2.0");
        m.handle(Event::Installed(0, release("2.0")));
        m.handle(Event::InstallDone);
        assert_eq!(m.status, "Brave 2.0 wurde installiert.");
        m.busy = true;
        m.handle(Event::InstallFailed(0, "kaputt".into()));
        m.handle(Event::InstallDone);
        assert_eq!((m.status.as_str(), m.notices.len()), ("Der Vorgang wurde abgebrochen.", 1));
        m.handle(Event::CheckFailed(1, 0, "kein Netz".into()));
        assert_eq!((m.status.as_str(), m.notices.len()), ("Die Versionsprüfung ist fehlgeschlagen.", 2));
    }

    /// Mit einem installierten Kanal gelten die Texte der Übersicht.
    #[test]
    fn single_with_channels() {
        let root = testdir("model_single_channels").join("Brave");
        put(&BRAVE, &root, "2.0");
        put(&BRAVE_BETA, &root, "1.0");
        let mut m = Model::single(&root, &BRAVE, || {});
        asked_once(&mut m);
        m.set_open("edge");
        for i in 0..2 {
            m.handle(Event::Release(1, i, release("2.0")));
        }
        assert_eq!((m.rows.len(), m.visible(), m.pending()), (3, vec![0, 1], 1));
        assert_eq!(m.status, "1 Anwendung mit verfügbarem Update.");
        m.handle(Event::CheckFailed(1, 1, "kein Netz".into()));
        assert_eq!((m.status.as_str(), m.notices.len()), ("Beta: Versionsprüfung fehlgeschlagen.", 0));
        m.toggle(Line::App(0));
        assert_eq!(m.open_keys(), "brave,edge", "Edge gehört der Übersicht");
    }

    /// Brave mit Beta (installiert) und Nightly, ohne dass eine Abfrage ins Netz geht.
    fn family(name: &str) -> Model {
        let base = testdir(name);
        put(&BRAVE, &BRAVE.app_dir(&base), "2.0");
        put(&BRAVE_BETA, &BRAVE_BETA.app_dir(&base), "1.0");
        let mut m = Model::overview(&base, &[&BRAVE, &BRAVE_BETA, &BRAVE_NIGHTLY, &EDGE], || {});
        // Eine ungültige Adresse scheitert vor dem Netz
        let bad = |id: &str| Changes::from([(id.to_string(), "http://x".to_string())]);
        for spec in [&BRAVE, &BRAVE_BETA, &BRAVE_NIGHTLY, &EDGE] {
            m.overrides.set(spec, bad("adresse"));
        }
        m
    }

    fn asked(m: &Model) -> Vec<bool> {
        m.rows.iter().map(|r| r.run > 0).collect()
    }

    #[test]
    fn only_installed_channels_show_when_closed() {
        let mut m = family("model_channels");
        assert_eq!(m.rows.iter().map(|r| r.parent).collect::<Vec<_>>(), [None, Some(0), Some(0), None]);
        assert!(m.has_channels(0) && !m.has_channels(3));
        m.check();
        assert_eq!((m.visible(), asked(&m)), (vec![0, 1, 3], vec![true, true, false, true]));
        let run = m.rows[0].run;
        m.toggle(Line::App(0));
        assert_eq!((m.visible(), asked(&m)), (vec![0, 1, 2, 3], vec![true; 4]));
        assert_eq!(m.rows[0].run, run, "nur das Neue wird abgefragt");
        assert_eq!(m.open_keys(), "brave");
        m.toggle(Line::App(0));
        assert_eq!(m.visible(), [0, 1, 3]);
        m.set_open("edge,gibtsnicht,brave");
        assert_eq!(m.open_keys(), "brave,edge");
    }

    #[test]
    fn opening_while_busy_waits() {
        let mut m = family("model_channels_busy");
        m.check();
        m.busy = true;
        m.toggle(Line::App(0));
        assert_eq!((m.visible(), m.rows[2].run), (vec![0, 1, 2, 3], 0));
        m.handle(Event::InstallDone);
        assert!(m.rows[2].run > 0);
    }

    #[test]
    fn changed_addresses_are_asked_again() {
        let mut m = family("model_overrides");
        m.check();
        let runs: Vec<u32> = m.rows.iter().map(|r| r.run).collect();
        let mut new = m.overrides.clone();
        new.set(&BRAVE, Changes::from([("adresse".into(), "http://y".into())]));
        m.set_overrides(new);
        let now: Vec<u32> = m.rows.iter().map(|r| r.run).collect();
        assert!(now[0] > runs[0] && now[1..] == runs[1..]);
        m.handle(Event::Release(runs[0], 0, release("9.0")));
        assert!(m.rows[0].release.is_none(), "Antwort der alten Adresse");
    }

    /// Ein Ordner von 2.4.1 kennt keine Sprache, auf einem deutschen Windows darf sich daran nichts ändern.
    #[test]
    fn german_install_before_languages() {
        use crate::apps::FIREFOX;
        let base = testdir("model_language_old");
        let root = FIREFOX.app_dir(&base);
        put(&FIREFOX, &root, "162.0.2");
        let mut m = Model::overview(&base, &[&FIREFOX], || {});
        asked_once(&mut m);
        let offer = |lang: &str| Release { lang: Some(lang.into()), ..release("162.0.2") };
        m.handle(Event::Release(1, 0, offer("de")));
        assert_eq!((m.rows[0].view.action, m.pending()), (Action::Current, 0));
        m.handle(Event::Release(1, 0, offer("en-US")));
        assert_eq!((m.rows[0].view.action, m.pending()), (Action::SwitchLanguage, 1));
        m.overrides.set(&FIREFOX, Changes::from([("adresse".into(), "https://x/?lang=fr".into())]));
        m.handle(Event::Release(1, 0, offer("fr")));
        assert_eq!(m.rows[0].view.action, Action::Current, "Sprache stand in der eigenen Adresse");
    }

    /// Brave, installierte Beta und Firefox, Abfragen scheitern vor dem Netz.
    fn with_firefox(name: &str) -> (PathBuf, Model) {
        use crate::apps::FIREFOX;
        let base = testdir(name);
        for spec in [&BRAVE, &BRAVE_BETA, &FIREFOX] {
            put(spec, &spec.app_dir(&base), "2.0");
        }
        std::fs::create_dir_all(base.join("Bin").join("Starter")).unwrap();
        std::fs::write(base.join("Bin").join("Starter").join("Brave Beta Portable.exe"), b"neu").unwrap();
        std::fs::write(BRAVE.app_dir(&base).join("Brave Beta Portable.exe"), b"alt").unwrap();
        let mut m = Model::overview(&base, &[&BRAVE, &BRAVE_BETA, &FIREFOX], || {});
        for spec in [&BRAVE, &BRAVE_BETA, &FIREFOX] {
            m.overrides.set(spec, Changes::from([("adresse".to_string(), "http://x".to_string())]));
        }
        m.check();
        for i in 0..3 {
            let run = m.rows[i].run;
            m.handle(Event::Release(run, i, release("2.0")));
        }
        (base, m)
    }

    fn runs(m: &Model) -> Vec<u32> {
        m.rows.iter().map(|r| r.run).collect()
    }

    #[test]
    fn groups_have_one_title_each() {
        use crate::apps::THUNDERBIRD;
        let base = testdir("model_groups");
        let mut m = Model::overview(&base, &[&BRAVE, &BRAVE_BETA, &THUNDERBIRD], || {});
        let titles = |m: &Model| {
            let v = m.lines();
            (0..v.len()).map(|n| m.group_title(&v, n)).collect::<Vec<_>>()
        };
        assert_eq!(titles(&m), [Some("Browser Apps (Chromium)"), Some("Mail Apps")]);
        m.set_open("brave");
        assert_eq!(titles(&m), [Some("Browser Apps (Chromium)"), None, Some("Mail Apps")]);
        assert_eq!(titles(&Model::single(&base, &THUNDERBIRD, || {})), [None]);
    }

    #[test]
    fn only_packages_are_asked_again() {
        let (base, mut m) = with_firefox("model_language");
        let before = runs(&m);
        assert!(m.set_languages(&[(0, Some("fr".into())), (1, Some("fr".into())), (2, Some("fr".into()))]));
        let now = runs(&m);
        assert!(now[..2] == before[..2] && now[2] > before[2]);
        assert_eq!(m.rows[0].view.action, Action::Current, "Brave bleibt bewertet");
        assert_eq!(std::fs::read(BRAVE.app_dir(&base).join("Brave Beta Portable.exe")).unwrap(), b"neu", "älterer Starter kennt die Sprache nicht");
        // Alle haben eine eigene Wahl, dann zieht keiner mehr mit
        m.ui_language_changed();
        assert_eq!(runs(&m), now);
        assert!(m.set_languages(&[(2, None)]));
        m.ui_language_changed();
        assert!(runs(&m)[2] > now[2] + 1);
    }

    #[test]
    fn language_waits_for_the_installation() {
        let (base, mut m) = with_firefox("model_language_busy");
        let beta = BRAVE.app_dir(&base).join("Brave Beta Portable.exe");
        let before = runs(&m);
        m.busy = true;
        m.ui_language_changed();
        assert!(!m.set_languages(&[(0, Some("fr".into()))]));
        assert_eq!((runs(&m), std::fs::read(&beta).unwrap()), (before.clone(), b"alt".to_vec()));
        m.handle(Event::InstallDone);
        assert!(runs(&m)[2] > before[2]);
        assert_eq!(std::fs::read(&beta).unwrap(), b"neu");
    }

    /// Fehlertexte entstehen beim Abfragen, nach dem Umschalten stünden sie noch in der alten Sprache da.
    #[test]
    fn failed_rows_are_asked_again() {
        let (_, mut m) = with_firefox("model_language_failed");
        let run = m.rows[0].run;
        m.handle(Event::CheckFailed(run, 0, "kein Netz".into()));
        let before = runs(&m);
        m.ui_language_changed();
        assert!(runs(&m)[0] > before[0] && runs(&m)[1] == before[1]);
    }

    /// Die Sprache in `Portaject.json` gilt für alle Browser, also brauchen auch die übrigen neue Starter.
    #[test]
    fn single_renews_the_starters_of_all() {
        let (base, _) = with_firefox("model_language_single");
        std::fs::write(base.join("Portaject.json"), "{}").unwrap();
        let mut m = Model::single(&crate::apps::FIREFOX.app_dir(&base), &crate::apps::FIREFOX, || {});
        m.ui_language_changed();
        assert_eq!(std::fs::read(BRAVE.app_dir(&base).join("Brave Beta Portable.exe")).unwrap(), b"neu");
        assert!(!BRAVE.app_dir(&base).join("Brave Nightly Portable.exe").exists(), "nicht installiert");
        assert!(m.notices.is_empty());
    }

    #[test]
    fn locked_starter_is_a_warning() {
        use std::os::windows::fs::OpenOptionsExt;
        let (base, mut m) = with_firefox("model_language_locked");
        let _held = std::fs::OpenOptions::new().read(true).share_mode(1).open(BRAVE.app_dir(&base).join("Brave Beta Portable.exe")).unwrap();
        assert!(m.set_languages(&[(1, Some("fr".into()))]));
        assert!(matches!(m.notices.pop_front(), Some(Notice { error: false, .. })));
    }

    #[test]
    fn old_ungoogled_is_left_alone() {
        let base = testdir("model_foreign");
        let root = CHROMIUM.app_dir(&base);
        put(&crate::apps::UNGOOGLED, &root, "1.0-1.1");
        let mut m = Model::overview(&base, &[&CHROMIUM], || {});
        asked_once(&mut m);
        m.handle(Event::Release(1, 0, release("2.0")));
        assert_eq!((m.rows[0].view.light, m.rows[0].view.action_enabled, m.rows[0].present), (Light::Foreign, false, false));
        m.update_all();
        m.install_one(0);
        assert!(!m.busy && m.pending() == 0);
    }

    #[test]
    fn folders_change_what_a_row_shows() {
        let mut m = three("model_folders");
        let elsewhere = Folders { app: "Anderswo".into(), profile: "Profile".into() };
        m.set_folders(&[(0, elsewhere.clone())]);
        assert_eq!((m.rows[0].present, m.rows[0].view.light), (false, Light::Missing));
        assert_eq!(m.folders()[0].folders, elsewhere);
        assert!(m.rows[0].root.join("App").join("brave.exe").is_file(), "nichts verschoben");
        m.set_folders(&[(0, Folders::standard(&BRAVE))]);
        assert_eq!(m.rows[0].view.light, Light::Current);
    }

    #[test]
    fn main_folder_takes_starters_along() {
        let mut m = three("model_main");
        let (base, far) = (m.base().to_path_buf(), m.base().join("Internet").join("Brave"));
        let old = m.rows[0].root.clone();
        std::fs::write(old.join("Brave Portable.exe"), b"starter").unwrap();
        std::fs::write(old.join("launcher.json"), r#"{"app_dir": "Programm", "user_data_dir": "Profile"}"#).unwrap();
        let main = |dir: &str| [Main { name: "Brave", dir: dir.into() }];
        assert!(m.set_mains(&main(r"Internet\Brave")));
        assert_eq!((&m.rows[0].root, &m.folders()[0].folders.app, m.rows[0].present), (&far, &"Programm".to_string(), false));
        assert!(far.join("Brave Portable.exe").is_file() && old.join("App").join("brave.exe").is_file(), "nichts verschoben");
        assert_eq!((BRAVE.app_dir(&base), places::base(&far)), (far.clone(), base.clone()));
        // Der eigene Ordner folgt dem Hauptordner, ein fremder Inhalt bleibt geschützt
        std::fs::create_dir_all(far.join("App")).unwrap();
        std::fs::write(far.join("App").join("wichtig.txt"), b"x").unwrap();
        folders::save(&BRAVE, &far, &Folders::standard(&BRAVE)).unwrap();
        assert!(folders::check_target(&BRAVE, &far).unwrap_err().0.contains("andere Dateien"));
        assert!(m.set_mains(&main("Brave")));
        assert_eq!((&m.rows[0].root, m.rows[0].present), (&old, false), "dort gilt noch Programm");
        m.busy = true;
        assert!(!m.set_mains(&main("x")));
    }

    #[test]
    fn starter_warning_is_no_failure() {
        let mut m = three("model_warning");
        m.busy = true;
        m.handle(Event::Warning("Starter gesperrt".into()));
        m.handle(Event::Installed(0, release("2.0")));
        m.handle(Event::InstallDone);
        assert_eq!(m.notices, [Notice { error: false, text: "Starter gesperrt".into() }]);
        assert_eq!(m.rows[0].view.light, Light::Current);
    }

    // -- Gäste

    use crate::error::{PortableError, Result};
    use crate::ui::guest::{Closed, Stand};
    use office::overview::Action as Todo;
    use std::sync::Mutex;

    /// Gestellter Gast: schreibt mit, was von ihm verlangt wird.
    #[derive(Default)]
    struct Fake {
        version: Mutex<Option<&'static str>>,
        todo: Mutex<Option<Todo>>,
        running: bool,
        broken: bool,
        no_window: bool,
        log: Mutex<Vec<String>>,
    }

    fn guest_offer(action: Todo) -> Offer {
        let release = office::source::Release { version: "26.8.4".into(), preview: false, file: office::download::RemoteFile { url: String::new(), size: 0, sha256: String::new() } };
        Offer { release, action, gone: false, wish: Default::default() }
    }

    impl Fake {
        fn new(version: Option<&'static str>, todo: Todo) -> Fake {
            Fake { version: Mutex::new(version), todo: Mutex::new(Some(todo)), ..Default::default() }
        }

        fn say(&self, text: impl Into<String>) {
            self.log.lock().unwrap().push(text.into());
        }

        /// Was seit dem letzten Mal passiert ist.
        fn log(&self) -> Vec<String> {
            std::mem::take(&mut *self.log.lock().unwrap())
        }
    }

    impl Guest for Fake {
        fn key(&self) -> &'static str {
            "libreoffice"
        }
        fn name(&self) -> &'static str {
            "LibreOffice"
        }
        fn category(&self) -> Category {
            Category::Office
        }
        fn dir(&self) -> &'static str {
            "LibreOffice"
        }
        fn begin(&self, _: &Path) {}
        fn read(&self, _: &Path) -> Stand {
            let version = self.version.lock().unwrap().map(String::from);
            Stand { programs: if version.is_some() { vec![Program::Writer, Program::Calc] } else { Vec::new() }, version }
        }
        fn in_use(&self, _: &Path) -> bool {
            self.running
        }
        fn fetch(&self, _: &Path) -> Result<Offer> {
            self.say("fetch");
            self.todo.lock().unwrap().map(guest_offer).ok_or_else(|| PortableError("kein Netz".into()))
        }
        fn update(&self, _: &Path, offer: &Offer, on_step: &mut dyn FnMut(office::install::Step)) -> Result<()> {
            self.say("update");
            on_step(office::install::Step::Downloading(5, 10));
            if self.broken {
                return Err(PortableError("Platte voll".into()));
            }
            assert_eq!(offer.release.version, "26.8.4");
            *self.version.lock().unwrap() = Some("26.8.4");
            *self.todo.lock().unwrap() = Some(Todo::None);
            Ok(())
        }
        fn start(&self, _: &Path, program: Option<Program>) -> std::io::Result<()> {
            self.say(format!("start {}", program.map_or("alles", Program::title)));
            Ok(())
        }
        fn open(&self, _: &Path, choose: bool) -> Result<Closed> {
            if self.no_window {
                return Err(PortableError("fehlt".into()));
            }
            self.say(format!("open {choose}"));
            Ok(Box::new(|| {}))
        }
    }

    /// Wartet, bis die Arbeitsthreads genau dieses Ergebnis geliefert haben.
    fn until(m: &mut Model, done: impl Fn(&Model) -> bool) {
        while !done(m) {
            let e = m.rx.recv_timeout(std::time::Duration::from_secs(10)).expect("es kommt nichts mehr");
            m.handle(e);
        }
    }

    /// Übersicht ohne Browser, einmal geprüft.
    fn with_guest(name: &str, fake: Fake) -> (Model, Arc<Fake>) {
        let (base, fake) = (testdir(name), Arc::new(fake));
        let mut m = Model::overview(&base, &[], || {});
        m.add_guests(&base, vec![fake.clone()]);
        m.check();
        until(&mut m, |m| m.guests[0].view.action != Action::Pending);
        assert_eq!(fake.log(), ["fetch"]);
        (m, fake)
    }

    #[test]
    fn guests_follow_the_apps() {
        use crate::apps::THUNDERBIRD;
        let base = testdir("model_guest_order");
        let mut m = Model::overview(&base, &[&BRAVE, &THUNDERBIRD], || {});
        m.add_guests(&base, vec![Arc::new(Fake::new(Some("26.8.3"), Todo::Update))]);
        m.read_guest(0);
        let lines = m.lines();
        assert_eq!(lines, [Line::App(0), Line::App(1), Line::Guest(0)]);
        let titles = |m: &Model| (0..m.lines().len()).map(|n| m.group_title(&m.lines(), n)).collect::<Vec<_>>();
        assert_eq!(titles(&m), [Some("Browser Apps (Chromium)"), Some("Mail Apps"), Some("Office Apps")]);
        m.set_open("libreoffice");
        assert_eq!(titles(&m), [Some("Browser Apps (Chromium)"), Some("Mail Apps"), Some("Office Apps"), None, None]);
    }

    #[test]
    fn parts_unfold() {
        let (mut m, fake) = with_guest("model_guest_parts", Fake::new(Some("26.8.4"), Todo::None));
        assert_eq!(m.lines(), [Line::Guest(0)]);
        m.toggle(Line::Guest(0));
        assert_eq!((m.lines(), m.open_keys()), (vec![Line::Guest(0), Line::Part(0, Program::Writer), Line::Part(0, Program::Calc)], "libreoffice".into()));
        m.start_guest(0, None);
        m.start_guest(0, Some(Program::Calc));
        assert_eq!(fake.log(), ["start alles", "start Calc"]);
        // Ein Einzel-Updater kennt den Gast nicht, darf ihn aber nicht zuklappen
        let mut single = Model::single(&testdir("model_guest_single").join("Brave"), &BRAVE, || {});
        single.set_open("libreoffice");
        assert_eq!((single.open_keys().as_str(), single.lines().len()), ("libreoffice", 1));
    }

    #[test]
    fn buttons_of_a_guest() {
        let cases = [
            (None, Todo::Install, Light::Missing, "Installieren", "open true"),
            (Some("26.8.3"), Todo::Update, Light::Outdated, "Aktualisieren", "update"),
            (Some("26.8.4"), Todo::Rearrange, Light::Changed, "Neu einrichten", "open false"),
            (Some("26.8.4"), Todo::Help, Light::Changed, "Einrichten", "open false"),
            (Some("27.2.0"), Todo::StepBack, Light::Unknown, "Zurückgehen", "open false"),
            (Some("26.8.4"), Todo::None, Light::Current, "Einrichten", "open false"),
        ];
        for (n, (have, todo, light, label, does)) in cases.into_iter().enumerate() {
            let (mut m, fake) = with_guest(&format!("model_guest_button{n}"), Fake::new(have, todo));
            let view = m.guests[0].view;
            assert_eq!((view.light, view.action.text(), view.action_enabled), (light, label, true));
            m.guest_action(0);
            until(&mut m, |m| !m.busy && !m.guests[0].window && m.guests[0].offer.is_some());
            assert_eq!(fake.log(), [does, "fetch"], "{label}: danach neu gefragt");
        }
        // Ohne Netz bleibt das Fenster erreichbar, dort steht die Downloadquelle
        let (mut m, fake) = with_guest("model_guest_offline", Fake { version: Mutex::new(Some("26.8.3")), ..Default::default() });
        assert_eq!((m.guests[0].view.light, m.guests[0].note.as_deref(), m.notices.len()), (Light::Failed, Some("kein Netz"), 0));
        assert_eq!(m.status, "LibreOffice: Versionsprüfung fehlgeschlagen.");
        m.guest_action(0);
        assert_eq!(fake.log(), ["open false"]);
    }

    #[test]
    fn a_gone_branch_needs_a_decision() {
        for action in [Todo::Update, Todo::StepBack, Todo::None] {
            let (view, note) = guest_view(&Offer { gone: true, ..guest_offer(action) });
            assert_eq!((view.action, view.needs_update), (Action::SetUp, false));
            assert!(note.unwrap().contains("Zweig"));
        }
        assert_eq!(guest_view(&Offer { gone: true, ..guest_offer(Todo::Install) }).0.action, Action::Install);
    }

    #[test]
    fn an_open_window_is_left_alone() {
        let (mut m, fake) = with_guest("model_guest_window", Fake::new(Some("26.8.3"), Todo::Update));
        m.guests[0].window = true;
        *fake.version.lock().unwrap() = None;
        assert_eq!(m.pending(), 0);
        m.check();
        m.update_all();
        m.guest_action(0);
        assert_eq!((m.guests[0].installed.as_str(), fake.log().len()), ("26.8.3", 0), "dort wird vielleicht gerade ausgetauscht");
        m.handle(Event::GuestClosed(0));
        assert_eq!((m.guests[0].installed.as_str(), m.guests[0].view.action), ("—", Action::Pending));
    }

    #[test]
    fn a_missing_window_is_said() {
        let (mut m, _) = with_guest("model_guest_exe", Fake { no_window: true, ..Fake::new(None, Todo::Install) });
        m.guest_action(0);
        assert_eq!((m.notices.len(), m.guests[0].window), (1, false));
        // Die echte Meldung nennt Ordner und Datei
        let root = testdir("model_guest_exe").join("LibreOffice");
        let text = guest::LibreOffice.open(&root, true).err().unwrap().0;
        assert!(text.contains("Portable LibreOffice Updater.exe") && text.contains("Ordner LibreOffice"), "{text}");
        // Lässt sie sich nicht starten, auch
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("Portable LibreOffice Updater.exe"), "kein Programm").unwrap();
        let text = guest::LibreOffice.open(&root, true).err().unwrap().0;
        assert!(text.contains("Portable LibreOffice Updater.exe ließ sich nicht öffnen"), "{text}");
    }

    #[test]
    fn update_all_leaves_missing_guests_alone() {
        let (mut m, fake) = with_guest("model_guest_missing", Fake::new(None, Todo::Install));
        assert_eq!((m.pending(), m.status.as_str()), (0, "Noch keine Anwendung installiert."));
        m.update_all();
        assert!(!m.busy && fake.log().is_empty());
    }

    /// Edge ist veraltet, sein Download scheitert sofort: es geht nur darum, dass beide drankommen.
    fn edge_and_guest(name: &str, fake: Fake) -> (Model, Arc<Fake>) {
        let (base, fake) = (testdir(name), Arc::new(fake));
        put(&EDGE, &EDGE.app_dir(&base), "1.0");
        let mut m = Model::overview(&base, &[&EDGE], || {});
        m.add_guests(&base, vec![fake.clone()]);
        asked_once(&mut m);
        m.guests[0].run = 2;
        m.handle(Event::Release(1, 0, release("2.0")));
        m.handle(Event::GuestOffer(2, 0, guest_offer(Todo::Update)));
        assert_eq!((m.pending(), m.status.as_str()), (2, "2 Anwendungen mit verfügbarem Update."));
        (m, fake)
    }

    #[test]
    fn a_running_guest_is_skipped() {
        let (mut m, fake) = edge_and_guest("model_guest_running", Fake { running: true, ..Fake::new(Some("26.8.3"), Todo::Update) });
        m.update_all();
        assert!(m.busy, "Edge läuft trotzdem durch");
        assert!(m.notices[0].text.contains("LibreOffice läuft noch") && m.guests[0].note.as_deref().unwrap().contains("ausgelassen"));
        until(&mut m, |m| !m.busy);
        assert!(fake.log().is_empty() && m.notices[1].text.contains("Edge"));
        // Allein angeklickt fängt erst gar nichts an
        m.guest_action(0);
        assert!(!m.busy && fake.log().is_empty());
    }

    #[test]
    fn a_failed_guest_says_so() {
        let (mut m, fake) = edge_and_guest("model_guest_broken", Fake { broken: true, ..Fake::new(Some("26.8.3"), Todo::Update) });
        m.update_all();
        until(&mut m, |m| m.status.contains("LibreOffice"));
        assert!(m.status.starts_with("[2/2] ") && m.status.matches("LibreOffice").count() == 1, "{}", m.status);
        until(&mut m, |m| !m.busy);
        until(&mut m, |m| m.guests[0].offer.is_some());
        assert_eq!((fake.log(), m.notices.len()), (vec!["update".to_string(), "fetch".into()], 2), "danach neu gefragt");
        assert_eq!(m.notices[1].text, "LibreOffice:\n\nPlatte voll");
        assert_eq!((m.guests[0].view.action, m.guests[0].installed.as_str()), (Action::Update, "26.8.3"), "noch einmal versuchen geht");
    }

    #[test]
    fn old_guest_results_are_dropped() {
        let (mut m, _) = with_guest("model_guest_run", Fake::new(Some("26.8.4"), Todo::None));
        let run = m.guests[0].run;
        m.guests[0].run = run + 1;
        m.handle(Event::GuestOffer(run, 0, guest_offer(Todo::Update)));
        m.handle(Event::GuestCheckFailed(run, 0, "x".into()));
        assert_eq!(m.guests[0].view.light, Light::Current);
    }
}
