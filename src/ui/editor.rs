//! Die Fenster "Downloadquellen", "Ordner" und "Browsersprache": links alle Anwendungen und Kanäle, rechts die Angaben
//! der gewählten Zeile. Geändert wird ein Entwurf, übernommen erst mit OK oder Anwenden.

use super::model::Model;
use crate::error::Result;
use crate::folders::{self, Folders, Main, Place};
use crate::language::{self, Support, Wanted};
use crate::sources::{fixed_language, takes_language, Changes};
use crate::spec::AppSpec;
use egui::{pos2, vec2, Rect, RichText, Sense, TextureHandle, Ui};
use frameject::i18n::{t, tf};
use frameject::icon::Icon;
use frameject::look::Art;
use frameject::settings::{self as frame, TreeRow, TreeWidth};
use frameject::theme;
use frameject::ui::{icon_button, icon_button_w, why};
use office::source::{own_url, Found, Track, DEFAULT_URL};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    Sources,
    Folders,
    Languages,
}

impl Topic {
    pub fn title(self) -> &'static str {
        match self {
            Topic::Sources => t("Downloadquellen", "Download sources"),
            Topic::Folders => t("Ordner", "Folders"),
            Topic::Languages => t("Browsersprache", "Browser language"),
        }
    }

    pub fn art(self) -> Art {
        match self {
            Topic::Sources => Art::Globe,
            Topic::Folders => Art::Folder,
            Topic::Languages => Art::Language,
        }
    }
}

/// Was der Aufrufer übernehmen soll.
pub enum Change {
    /// Nur geänderte Zeilen, dahinter die Quelle von LibreOffice, wenn sie geändert ist. Darin heißt `None` wieder die eingebaute
    Sources(Vec<(&'static AppSpec, Changes)>, Option<Option<String>>),
    /// Hauptordner und die Ordner je Zeile
    Folders(Vec<Main>, Vec<(usize, Folders)>),
    /// `None`: "Automatisch"
    Languages(Vec<(usize, Option<String>)>),
}

/// Was "Prüfen" gefunden hat.
struct Hit {
    version: String,
    size: u64,
    url: String,
}

/// Ergebnis von "Prüfen".
enum Probe {
    None,
    Running,
    Done(Result<Hit>),
}

pub struct Editor {
    pub topic: Topic,
    /// Zeilen des Modells mit den Ordnern im Entwurf. Dahinter, was der Einzel-Updater nicht zeigt, aber
    /// beim Prüfen und Speichern kennen muss. `parents` und `open` gibt es nur für die gezeigten.
    rows: Vec<folders::Entry>,
    parents: Vec<Option<usize>>,
    open: Vec<bool>,
    /// Gewählte Zeile. `rows.len()` steht für LibreOffice, das nur einen Hauptordner hat
    current: usize,
    /// Hauptordner, im Einzel-Updater keine
    mains: Vec<Main>,
    saved_mains: Vec<Main>,
    /// Downloadquelle von LibreOffice, wie im Feld
    url: String,
    saved_url: String,
    /// Ordner der Übersicht
    base: PathBuf,
    /// Zeilen, deren Ordner hier von Hand geändert wurden
    touched: BTreeSet<usize>,
    /// Je Zeile alle Felder, auch unveränderte
    sources: Vec<Changes>,
    saved_sources: Vec<Changes>,
    saved_folders: Vec<Folders>,
    /// Was am Hauptordner im Fenster gelten wird, wenn hier niemand etwas ändert
    there: Vec<Folders>,
    /// Eigene Sprache je Zeile
    languages: Vec<Option<String>>,
    saved_languages: Vec<Option<String>>,
    /// Auswahl der gezeigten Zeile, einmal von der Platte gelesen
    choice: Option<(usize, Choice)>,
    /// Erste ungültige Zeile und was ihr fehlt
    problem: Option<(usize, String)>,
    probe: Probe,
    /// Zählt mit, damit das Ergebnis einer früheren Prüfung verfällt
    run: u32,
    tx: Sender<(u32, Result<Hit>)>,
    rx: Receiver<(u32, Result<Hit>)>,
}

struct Choice {
    /// Was "Automatisch" gerade ergibt
    automatic: String,
    /// Code und Name
    all: Vec<(String, String)>,
}

impl Choice {
    fn new(e: &folders::Entry) -> Choice {
        let now = match language::automatic(&e.root) {
            Wanted::Windows if language::support(e.spec) == Support::Switch => t("wie Windows", "same as Windows").into(),
            w => language::name(&language::package(e.spec, &w, &language::windows())),
        };
        Choice { automatic: tf("Automatisch: {}", "Automatic: {}", &[&now]), all: language::named(language::offered(e.spec, &e.root)) }
    }
}

struct Tex<'a>(Option<&'a TextureHandle>);

impl Icon for Tex<'_> {
    fn paint(&self, p: &egui::Painter, r: Rect, _: bool, enabled: bool) {
        if let Some(t) = self.0 {
            let tint = if enabled { egui::Color32::WHITE } else { egui::Color32::WHITE.gamma_multiply(0.5) };
            p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
        }
    }
}

impl Editor {
    pub fn new(topic: Topic, model: &Model) -> Editor {
        let rows = model.folders();
        let full = |e: &folders::Entry| {
            let changes = model.overrides.of(e.spec.key);
            e.spec.source.fields.iter().map(|f| (f.id.to_string(), e.spec.source.value(&changes, f.id).to_string())).collect()
        };
        let sources: Vec<Changes> = rows.iter().map(full).collect();
        let url = model.guest_url().unwrap_or_else(|| DEFAULT_URL.into());
        let (tx, rx) = channel();
        let languages: Vec<Option<String>> = rows.iter().map(|e| language::own(e.spec, &e.root)).collect();
        Editor {
            topic,
            parents: model.rows.iter().map(|r| r.parent).collect(),
            open: (0..model.rows.len()).map(|i| model.is_open(i)).collect(),
            current: 0,
            saved_mains: model.mains(),
            mains: model.mains(),
            url: url.clone(),
            saved_url: url,
            base: model.base().into(),
            touched: BTreeSet::new(),
            saved_sources: sources.clone(),
            sources,
            saved_folders: rows.iter().map(|e| e.folders.clone()).collect(),
            there: rows.iter().map(|e| e.folders.clone()).collect(),
            rows,
            saved_languages: languages.clone(),
            languages,
            choice: None,
            problem: None,
            probe: Probe::None,
            run: 0,
            tx,
            rx,
        }
    }

    pub fn select(&mut self, i: usize) {
        if i != self.current && (i < self.parents.len() || i == self.rows.len() && self.has_guest()) {
            self.current = i;
            self.forget_probe();
        }
        if let Some(p) = self.parent(self.current) {
            self.open[p] = true;
        }
    }

    fn parent(&self, i: usize) -> Option<usize> {
        self.parents.get(i).copied().flatten()
    }

    /// Die Zeile LibreOffice hinter allen anderen. Seine Sprache wählt man in dessen eigenem Fenster.
    fn has_guest(&self) -> bool {
        !self.mains.is_empty() && self.topic != Topic::Languages
    }

    fn url_changed(&self) -> bool {
        self.topic == Topic::Sources && self.url != self.saved_url
    }

    /// LibreOffice unter den Hauptordnern, nur im Fenster "Ordner".
    fn guest(&self) -> Option<usize> {
        self.mains.iter().position(|m| self.topic == Topic::Folders && folders::GUESTS.contains(&m.name))
    }

    /// Hauptordner der Zeile `i`.
    fn main_of(&self, i: usize) -> Option<usize> {
        match self.rows.get(i) {
            Some(e) => self.mains.iter().position(|m| m.name == e.spec.folder_name),
            None => self.guest(),
        }
    }

    fn name(&self, i: usize) -> &'static str {
        self.rows.get(i).map_or(folders::GUESTS[0], |e| e.spec.short_name)
    }

    fn main_changed(&self, i: usize) -> bool {
        self.main_of(i).is_some_and(|m| self.mains[m] != self.saved_mains[m])
    }

    /// Nach einer Eingabe im Hauptordner `m`: App und Profil folgen. Liegt am neuen Ort schon eine Startkonfiguration, gilt sie.
    fn follow_main(&mut self, m: usize, place: Place) {
        let path = self.mains[m].path(&self.base);
        if Some(m) == self.guest() {
            self.rows.iter_mut().for_each(|e| e.guest = path.clone());
        }
        for (i, e) in self.rows.iter_mut().enumerate().filter(|(_, e)| e.spec.folder_name == self.mains[m].name) {
            e.settle(path.clone());
            let config = place.may_look(&path) && path.join(e.spec.config_filename).is_file();
            self.there[i] = if config { folders::load(e.spec, &path) } else { self.saved_folders[i].clone() };
            if !self.touched.contains(&i) {
                e.folders = self.there[i].clone();
            }
        }
    }

    fn forget_probe(&mut self) {
        self.run += 1;
        self.probe = Probe::None;
    }

    fn changed(&self, i: usize) -> bool {
        match self.topic {
            Topic::Sources => self.sources[i] != self.saved_sources[i],
            Topic::Folders => self.rows[i].folders != self.there[i],
            Topic::Languages => self.languages[i] != self.saved_languages[i],
        }
    }

    /// Nach jeder Änderung. Bestehende Angaben zählen nicht, sonst sperrten sie das Fenster.
    fn edited(&mut self) {
        self.forget_probe();
        self.find_problem(Place::Typed);
    }

    fn find_problem(&mut self, place: Place) {
        let new_main = (0..self.mains.len()).filter(|&m| self.topic == Topic::Folders && self.mains[m] != self.saved_mains[m]).find_map(|m| {
            let row = self.rows.iter().position(|e| e.spec.folder_name == self.mains[m].name).unwrap_or(self.rows.len());
            folders::main_problem(&self.mains, m, &self.base, place).map(|text| (row, text))
        });
        let guest = self.guest().filter(|&g| self.mains[g] != self.saved_mains[g]).and_then(|_| self.rows.iter().enumerate().find_map(|(i, e)| Some((i, folders::guest_problem(e, place)?))));
        self.problem = new_main.or(guest).or_else(|| (0..self.rows.len()).filter(|&i| self.changed(i) || self.topic == Topic::Folders && self.main_changed(i)).find_map(|i| {
            let text = match self.topic {
                Topic::Sources => self.rows[i].spec.source.problem(&self.sources[i]),
                Topic::Folders => folders::check(&self.rows, i, place),
                Topic::Languages => None,
            };
            text.map(|t| (i, t))
        }));
        if self.problem.is_none() && self.url_changed() {
            self.problem = own_url(&self.url).err().map(|e| (self.rows.len(), e.0));
        }
    }

    /// Was zu übernehmen ist, `None` ohne Änderung.
    fn change(&self) -> Option<Change> {
        let changed: Vec<usize> = (0..self.rows.len()).filter(|&i| self.changed(i)).collect();
        let mains: Vec<Main> = self.mains.iter().zip(&self.saved_mains).filter(|(m, s)| self.topic == Topic::Folders && m != s).map(|(m, _)| m.clone()).collect();
        if changed.is_empty() && mains.is_empty() && !self.url_changed() {
            return None;
        }
        Some(match self.topic {
            Topic::Sources => Change::Sources(changed.into_iter().map(|i| (self.rows[i].spec, self.sources[i].clone())).collect(), self.url_changed().then(|| own_url(&self.url).unwrap_or_default())),
            Topic::Folders => Change::Folders(mains, changed.into_iter().map(|i| (i, self.rows[i].folders.clone())).collect()),
            Topic::Languages => Change::Languages(changed.into_iter().map(|i| (i, self.languages[i].clone())).collect()),
        })
    }

    /// Der Entwurf steht jetzt auf der Platte.
    pub fn saved(&mut self) {
        self.saved_sources = self.sources.clone();
        self.saved_folders = self.rows.iter().map(|e| e.folders.clone()).collect();
        self.there = self.saved_folders.clone();
        self.saved_languages = self.languages.clone();
        self.saved_mains = self.mains.clone();
        self.saved_url = self.url.clone();
        self.touched.clear();
    }

    /// Nur ein Teil steht auf der Platte. Der Entwurf bleibt, verglichen wird mit dem, was jetzt gilt.
    pub fn partly_saved(&mut self, model: &Model) {
        let now = Editor::new(self.topic, model);
        (self.saved_sources, self.saved_folders, self.saved_languages) = (now.saved_sources, now.saved_folders, now.saved_languages);
        (self.saved_mains, self.saved_url) = (now.saved_mains, now.saved_url);
        (0..self.mains.len()).for_each(|m| self.follow_main(m, Place::Real));
    }

    /// Fragt mit den Werten im Fenster ab, auch ungespeichert.
    fn start_probe(&mut self, ctx: &egui::Context) {
        self.forget_probe();
        self.probe = Probe::Running;
        let (run, tx, ctx) = (self.run, self.tx.clone(), ctx.clone());
        let query: Box<dyn FnOnce() -> Result<Hit> + Send> = match self.rows.get(self.current) {
            Some(entry) => {
                let (source, values) = (entry.spec.source, self.sources[self.current].clone());
                let lang = crate::language::for_package(entry.spec, &entry.root);
                Box::new(move || source.fetch(&values, &lang).map(|r| Hit { version: r.display, size: r.size, url: r.urls.into_iter().next().unwrap_or_default() }))
            }
            None => {
                let url = self.url.clone();
                Box::new(move || {
                    let url = own_url(&url)?.unwrap_or_else(|| DEFAULT_URL.into());
                    let (Found::Release(r) | Found::BranchGone { newest: r, .. }) = office::source::fetch(&url, &Track::Newest)?.0;
                    Ok(Hit { version: r.version, size: r.file.size, url: r.file.url })
                })
            }
        };
        let started = std::thread::Builder::new().spawn(move || {
            let _ = tx.send((run, query()));
            ctx.request_repaint();
        });
        if let Err(e) = started {
            self.probe = Probe::Done(Err(e.into()));
        }
    }

    fn poll(&mut self) {
        while let Ok((run, result)) = self.rx.try_recv() {
            if run == self.run {
                self.probe = Probe::Done(result);
            }
        }
    }

    /// Je Bild einmal, solange das Fenster offen ist. `open` wird beim Schließen false.
    pub fn show(&mut self, ctx: &egui::Context, open: &mut bool, icons: &[TextureHandle], guest: Option<&TextureHandle>, width: &mut TreeWidth) -> Option<Change> {
        self.poll();
        let screen = ctx.content_rect().size();
        let size = vec2((screen.x - 32.0).clamp(420.0, 860.0), (screen.y - 116.0).clamp(240.0, 560.0));
        let window = egui::Window::new(self.topic.title())
            .id(egui::Id::unique(("editor", format!("{:?}", self.topic))))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0));
        let mut pressed = None;
        frameject::dialog::titled(ctx, window, self.topic.art(), self.topic.title(), Some(open), |ui| pressed = self.content(ui, size, icons, guest, width));
        match pressed? {
            frame::Button::Cancel => {
                *open = false;
                None
            }
            button => {
                // Auf der Platte kann sich seit der letzten Eingabe etwas geändert haben
                (0..self.mains.len()).filter(|&m| self.mains[m] != self.saved_mains[m]).collect::<Vec<_>>().into_iter().for_each(|m| self.follow_main(m, Place::Real));
                self.find_problem(Place::Real);
                if self.problem.is_some() {
                    return None;
                }
                *open = button == frame::Button::Apply;
                self.change()
            }
        }
    }

    fn content(&mut self, ui: &mut Ui, size: egui::Vec2, icons: &[TextureHandle], guest: Option<&TextureHandle>, width: &mut TreeWidth) -> Option<frame::Button> {
        let (all, _) = ui.allocate_exact_size(size, Sense::hover());
        let row = Rect::from_min_max(pos2(all.left(), all.bottom() - frame::BUTTON_H), all.max);
        let body = Rect::from_min_max(all.min, pos2(all.right(), row.top() - frame::GAP));
        let (tree, page) = frame::split(ui, body, 200.0, width);
        self.tree(ui, tree, icons, guest);
        let title = match self.parent(self.current) {
            Some(p) => format!("{} > {}", self.name(p), self.name(self.current)),
            None => self.name(self.current).to_string(),
        };
        frame::page_frame(ui, page, &title, (self.topic.title(), self.current), |ui| match self.topic {
            Topic::Sources => self.sources_page(ui),
            Topic::Folders => self.folders_page(ui),
            Topic::Languages => self.languages_page(ui),
        });
        let free = self.problem.is_none();
        let known = [(frame::Button::Ok, Art::Check, "OK", free), (frame::Button::Cancel, Art::Cancel, t("Abbrechen", "Cancel"), true), (frame::Button::Apply, Art::Check, t("Anwenden", "Apply"), free)];
        let reason = self.problem.as_ref().map(|(i, t)| format!("{}: {t}", self.rows.get(*i).map_or(folders::GUESTS[0], |e| e.spec.app_name)));
        let mut jump = false;
        let answers = frame::buttons(ui, row, &known.map(|(_, icon, text, on)| (icon, text, on)), |ui| {
            if let Some(text) = &reason {
                let warn = theme::current(ui.ctx()).danger;
                let label = egui::Label::new(RichText::new(text).color(warn)).truncate().sense(Sense::click());
                jump = ui.add(label).on_hover_text(text).clicked();
            }
        });
        if let Some(i) = self.problem.as_ref().map(|p| p.0).filter(|_| jump) {
            self.select(i);
        }
        let hit = answers.into_iter().map(|r| why(r, reason.as_deref()).clicked()).position(|c| c);
        hit.map(|i| known[i].0)
    }

    fn tree(&mut self, ui: &mut Ui, r: Rect, icons: &[TextureHandle], guest: Option<&TextureHandle>) {
        let (mut pick, mut flip) = (None, None);
        frame::tree(ui, r, |ui| {
            for (i, (e, &parent)) in self.rows.iter().zip(&self.parents).enumerate() {
                if parent.is_some_and(|p| !self.open[p]) {
                    continue;
                }
                let arrow = self.parents.contains(&Some(i)).then_some(self.open[i]);
                let title = if self.changed(i) || self.topic == Topic::Folders && parent.is_none() && self.main_changed(i) { format!("{} *", e.spec.short_name) } else { e.spec.short_name.to_string() };
                let indent = if parent.is_some() { 2.0 * frame::ARROW } else { frame::ARROW };
                let (resp, toggle) = frame::tree_row(ui, &TreeRow { title: &title, icon: &Tex(icons.get(i)), indent, selected: i == self.current, open: arrow });
                if toggle {
                    flip = Some(i);
                } else if resp.clicked() {
                    pick = Some(i);
                }
            }
            if self.has_guest() {
                let i = self.rows.len();
                let title = if self.topic == Topic::Folders && self.main_changed(i) || self.url_changed() { format!("{} *", self.name(i)) } else { self.name(i).to_string() };
                if frame::tree_row(ui, &TreeRow { title: &title, icon: &Tex(guest), indent: frame::ARROW, selected: i == self.current, open: None }).0.clicked() {
                    pick = Some(i);
                }
            }
        });
        if let Some(i) = flip {
            self.open[i] = !self.open[i];
            // Die gewählte Zeile darf nicht im Zugeklappten verschwinden
            if self.parent(self.current) == Some(i) {
                self.current = i;
                self.forget_probe();
            }
        }
        if let Some(i) = pick {
            self.select(i);
        }
    }

    /// Beschriftung und Eingabefeld in voller Breite. `true`: geändert.
    fn field(ui: &mut Ui, label: &str, value: &mut String, room: f32) -> bool {
        let name = ui.label(label);
        ui.add(egui::TextEdit::singleline(value).desired_width((ui.available_width() - room).max(80.0))).labelled_by(name.id).changed()
    }

    fn sources_page(&mut self, ui: &mut Ui) {
        let pal = theme::current(ui.ctx());
        let i = self.current;
        let Some(e) = self.rows.get(i) else { return self.guest_source(ui) };
        let fields = e.spec.source.fields;
        ui.label(RichText::new(t("Hier fragt Portaject nach der neuesten Version. Den Link zur Datei nennt die Antwort.", "Portaject asks for the latest version here. The answer contains the link to the file.")).color(pal.text_weak));
        let mut edited = false;
        for f in fields {
            if let Some(value) = self.sources[i].get_mut(f.id) {
                edited |= Editor::field(ui, f.label(), value, 0.0);
            }
        }
        let standard = fields.iter().all(|f| self.sources[i].get(f.id).is_some_and(|v| v == f.default));
        let mut probe = false;
        ui.horizontal(|ui| {
            let valid = self.rows[i].spec.source.problem(&self.sources[i]).is_none();
            probe = icon_button(ui, Art::Refresh, t("Prüfen", "Check"), valid && !matches!(self.probe, Probe::Running)).clicked();
            if icon_button(ui, Art::Undo, t("Standard", "Default"), !standard).clicked() {
                self.sources[i] = fields.iter().map(|f| (f.id.to_string(), f.default.to_string())).collect();
                edited = true;
            }
        });
        if edited {
            self.edited();
        }
        if probe {
            self.start_probe(ui.ctx());
        }
        self.probe_result(ui);
    }

    /// Dieselbe Angabe wie unter "Downloadquelle" im Fenster von LibreOffice.
    fn guest_source(&mut self, ui: &mut Ui) {
        let pal = theme::current(ui.ctx());
        ui.label(RichText::new(office::source::hint()).color(pal.text_weak));
        let mut edited = Editor::field(ui, t("Adresse", "Address"), &mut self.url, 0.0);
        let mut probe = false;
        ui.horizontal(|ui| {
            probe = icon_button(ui, Art::Refresh, t("Prüfen", "Check"), own_url(&self.url).is_ok() && !matches!(self.probe, Probe::Running)).clicked();
            if icon_button(ui, Art::Undo, t("Standard", "Default"), self.url != DEFAULT_URL).clicked() {
                self.url = DEFAULT_URL.into();
                edited = true;
            }
        });
        if edited {
            self.edited();
        }
        if probe {
            self.start_probe(ui.ctx());
        }
        self.probe_result(ui);
    }

    fn probe_result(&self, ui: &mut Ui) {
        let pal = theme::current(ui.ctx());
        match &self.probe {
            Probe::None => {}
            Probe::Running => {
                ui.label(t("Frage ab …", "Checking …"));
            }
            Probe::Done(Err(e)) => {
                ui.label(RichText::new(&e.0).color(pal.danger));
            }
            Probe::Done(Ok(r)) => {
                frame::section(ui, t("Gefunden", "Found"));
                ui.label(tf("Version {}, {} MB, SHA-256 vorhanden", "Version {}, {} MB, SHA-256 available", &[&r.version, &r.size.div_ceil(1024 * 1024).to_string()]));
                let url = r.url.as_str();
                ui.horizontal(|ui| {
                    if icon_button(ui, Art::Copy, t("Link kopieren", "Copy link"), !url.is_empty()).clicked() {
                        ui.ctx().copy_text(url.to_string());
                    }
                    ui.add(egui::Label::new(RichText::new(url).color(pal.text_weak)).truncate()).on_hover_text(url);
                });
            }
        }
    }

    /// Eingabefeld mit "Durchsuchen". Ein Ordner unterhalb von `near` wird relativ eingetragen. `true`: geändert.
    fn folder_field(ui: &mut Ui, label: &str, title: &str, value: &mut String, near: &Path) -> bool {
        const BROWSE_W: f32 = 116.0;
        let name = ui.label(label);
        let mut edited = false;
        ui.horizontal(|ui| {
            let edit = egui::TextEdit::singleline(value).desired_width((ui.available_width() - BROWSE_W).max(80.0));
            edited = ui.add(edit).labelled_by(name.id).changed();
            if icon_button_w(ui, Art::Folder, t("Durchsuchen", "Browse"), true, BROWSE_W - 8.0).clicked() {
                let start = near.join(value.trim());
                let start = start.ancestors().find(|p| p.is_dir()).unwrap_or(near).to_path_buf();
                if let Some(p) = rfd::FileDialog::new().set_title(title).set_directory(start).pick_folder() {
                    *value = p.strip_prefix(near).unwrap_or(&p).to_string_lossy().into_owned();
                    edited = true;
                }
            }
        });
        edited
    }

    fn folders_page(&mut self, ui: &mut Ui) {
        let pal = theme::current(ui.ctx());
        let weak = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).color(pal.text_weak));
        let i = self.current;
        let main = self.main_of(i);
        let mut edited = false;
        let mut reset = main.is_some_and(|m| self.parent(i).is_none() && self.mains[m].dir != self.mains[m].name);
        if let Some(m) = main.filter(|_| self.parent(i).is_none()) {
            weak(ui, &tf("Hier liegt alles zusammen, auch Starter und Updater. Gilt ab {} oder als ganzer Pfad.", "Everything is kept here, including starters and updater. Relative to {} or a full path.", &[&self.base.display().to_string()]));
            if Editor::folder_field(ui, t("Hauptordner", "Main folder"), t("Hauptordner wählen", "Choose main folder"), &mut self.mains[m].dir, &self.base) {
                self.follow_main(m, Place::Typed);
                edited = true;
            }
            ui.add_space(4.0);
        }
        if let Some(e) = self.rows.get_mut(i) {
            weak(ui, &tf("App und Profil gelten ab {} oder als ganzer Pfad.", "App and profile are relative to {} or full paths.", &[&e.root.display().to_string()]));
            let app = Editor::folder_field(ui, t("App-Ordner", "App folder"), t("App-Ordner wählen", "Choose app folder"), &mut e.folders.app, &e.root);
            if Editor::folder_field(ui, t("Profilordner", "Profile folder"), t("Profilordner wählen", "Choose profile folder"), &mut e.folders.profile, &e.root) || app {
                self.touched.insert(i);
                edited = true;
            }
            reset |= e.folders != Folders::standard(e.spec);
        }
        if icon_button(ui, Art::Undo, t("Standard", "Default"), reset).clicked() {
            if let Some(m) = main.filter(|_| self.parent(i).is_none()) {
                self.mains[m].dir = self.mains[m].name.into();
                self.follow_main(m, Place::Typed);
            }
            if let Some(e) = self.rows.get_mut(i) {
                e.folders = Folders::standard(e.spec);
                self.touched.insert(i);
            }
            edited = true;
        }
        ui.add_space(6.0);
        weak(ui, t(
            "Installation und Profil verschiebt Portaject nicht, das machst du bei Bedarf selbst.",
            "Portaject does not move the installation or the profile, do that yourself if needed.",
        ));
        if self.rows.get(i).is_some() {
            weak(ui, t("Der App-Ordner wird bei jeder Aktualisierung komplett ersetzt. Er muss leer sein oder diese Anwendung schon enthalten.", "The app folder is replaced completely with every update. It must be empty or already contain this application."));
            weak(ui, t("Ohne Profilordner nimmt die Anwendung ihr eigenes Profil in Windows.", "Without a profile folder, the application uses its own profile in Windows."));
        }
        if edited {
            self.edited();
        }
    }

    fn languages_page(&mut self, ui: &mut Ui) {
        let pal = theme::current(ui.ctx());
        let i = self.current;
        let e = &self.rows[i];
        let weak = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).color(pal.text_weak));
        if language::support(e.spec) == Support::EnglishOnly {
            weak(ui, t(
                "LibreWolf gibt es nur auf Englisch. Weitere Sprachen lassen sich in LibreWolf selbst in den Einstellungen als Sprachpaket hinzufügen.",
                "LibreWolf is only available in English. You can add other languages as language packs in the settings of LibreWolf itself.",
            ));
            return;
        }
        if let Some(code) = fixed_language(&e.spec.source, &self.saved_sources[i]) {
            ui.label(language::name(&code));
            weak(ui, t(
                "Diese Sprache steht fest in der Adresse unter \"Downloadquellen\". Mit \"Standard\" lässt sie sich dort wieder lösen.",
                "This language is fixed in the address under \"Download sources\". Use \"Default\" there to release it.",
            ));
            return;
        }
        if !takes_language(&e.spec.source, &self.saved_sources[i]) {
            weak(ui, t(
                "Die eigene Adresse unter \"Downloadquellen\" enthält keinen Platz für die Sprache. Mit \"Standard\" lässt sie sich dort zurückstellen.",
                "Your own address under \"Download sources\" has no place for the language. Use \"Default\" there to reset it.",
            ));
            return;
        }
        if self.choice.as_ref().is_none_or(|c| c.0 != i) {
            self.choice = Some((i, Choice::new(e)));
        }
        let Some((_, choice)) = &self.choice else { return };
        let own = &mut self.languages[i];
        let shown = own.as_ref().map_or(choice.automatic.clone(), |c| language::name(c));
        let name = ui.label(t("Sprache", "Language"));
        let mut picked = None;
        let combo = egui::ComboBox::from_id_salt(("browser_language", i)).width(ui.available_width().min(360.0)).height(300.0).truncate().selected_text(shown);
        combo.show_ui(ui, |ui| {
            if ui.selectable_label(own.is_none(), &choice.automatic).clicked() {
                picked = Some(None);
            }
            for (code, name) in &choice.all {
                if ui.selectable_label(own.as_ref() == Some(code), name).clicked() {
                    picked = Some(Some(code.clone()));
                }
            }
        }).response.labelled_by(name.id);
        ui.add_space(6.0);
        weak(ui, t("Automatisch folgt der Sprache, die im Menü für Portaject gewählt ist, sonst der von Windows.", "Automatic follows the language chosen for Portaject in the menu, otherwise that of Windows."));
        weak(ui, if language::support(e.spec) == Support::Package {
            t(
                "Jede Sprache ist hier ein eigenes Paket. Nach dem Umstellen bietet die Übersicht \"Sprache wechseln\" an, das Profil bleibt erhalten.",
                "Each language is a separate package. After changing it, the overview offers \"Change language\". The profile is kept.",
            )
        } else {
            t("Gilt ab dem nächsten Start des Browsers.", "Takes effect the next time the browser starts.")
        });
        if let Some(new) = picked {
            *own = new;
            self.edited();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{BRAVE, BRAVE_BETA, EDGE};
    use crate::testutil::testdir;

    fn editor(name: &str, topic: Topic) -> (Model, Editor) {
        let m = Model::overview(&testdir(name), &[&BRAVE, &BRAVE_BETA, &EDGE], || {});
        let e = Editor::new(topic, &m);
        (m, e)
    }

    #[test]
    fn only_real_changes_are_taken() {
        let (_, mut e) = editor("editor_sources", Topic::Sources);
        assert!(e.change().is_none());
        e.sources[1].insert("kanal".into(), "neu".into());
        e.edited();
        let Some(Change::Sources(o, None)) = e.change() else { panic!("Änderung fehlt") };
        assert_eq!((o.len(), o[0].0.key, o[0].1["kanal"].as_str()), (1, "brave-beta", "neu"));
        assert!(e.change().is_some(), "noch nicht gespeichert");
        e.saved();
        assert!(e.change().is_none());
    }

    #[test]
    fn problems_name_the_row() {
        let (_, mut e) = editor("editor_problem", Topic::Sources);
        e.sources[2].insert("adresse".into(), "http://x".into());
        e.edited();
        assert_eq!(e.problem.as_ref().map(|p| p.0), Some(2));
        let (_, mut e) = editor("editor_problem_folders", Topic::Folders);
        e.rows[0].folders.app = "Beta".into();
        e.edited();
        assert_eq!(e.problem.as_ref().map(|p| p.0), Some(0));
        e.rows[0].folders.app = "Programm".into();
        e.edited();
        assert!(e.problem.is_none());
        let Some(Change::Folders(_, f)) = e.change() else { panic!("Änderung fehlt") };
        assert_eq!((f.len(), f[0].0, f[0].1.app.as_str()), (1, 0, "Programm"));
    }

    #[test]
    fn app_and_profile_follow_the_main_folder() {
        let (m, mut e) = editor("editor_main", Topic::Folders);
        let at = |e: &Editor, name: &str| e.mains.iter().position(|m| m.name == name).unwrap();
        let (brave, office) = (at(&e, "Brave"), at(&e, "LibreOffice"));
        let far = m.base().parent().unwrap().join("editor_main_weit");
        let _ = std::fs::remove_dir_all(&far);
        let set = |e: &mut Editor, i: usize, dir: &str| {
            e.mains[i].dir = dir.into();
            e.follow_main(i, Place::Typed);
            e.edited();
        };
        set(&mut e, brave, &far.to_string_lossy());
        assert_eq!((&e.rows[0].root, &e.rows[1].root, e.rows[0].folders.app.as_str()), (&far, &far, "App"));
        let Some(Change::Folders(mains, rows)) = e.change() else { panic!("Änderung fehlt") };
        assert_eq!((mains, rows.len()), (vec![Main { name: "Brave", dir: far.to_string_lossy().into() }], 0));
        // Eine Startkonfiguration dort gilt, eine Eingabe hier geht vor
        std::fs::create_dir_all(&far).unwrap();
        std::fs::write(far.join("launcher.json"), r#"{"user_data_dir": "Mein Profil"}"#).unwrap();
        set(&mut e, brave, &far.to_string_lossy());
        assert_eq!(e.rows[0].folders.profile, "Mein Profil");
        e.rows[0].folders.profile = "Anderes".into();
        e.touched.insert(0);
        set(&mut e, brave, &far.to_string_lossy());
        assert_eq!(e.rows[0].folders.profile, "Anderes");
        // Auch "Standard" ist eine Eingabe: am neuen Ort gälte sonst still die Startkonfiguration dort
        e.rows[0].folders = Folders::standard(&BRAVE);
        assert!(matches!(e.change(), Some(Change::Folders(_, rows)) if rows == [(0, Folders::standard(&BRAVE))]));
        // Nichts darf sich in die Quere kommen
        for (dir, says) in [("", "fehlt"), ("Edge", "von Edge"), (r"Edge\Brave", "von Edge"), (".", "Portaject selbst"), ("..", "Portaject selbst"), ("Bin", "Portaject selbst"), (r"C:\", "Laufwerk"), ("a?b", "gültiger Pfad"), (r"LibreOffice\x", "von LibreOffice")] {
            set(&mut e, brave, dir);
            assert!(e.problem.as_ref().is_some_and(|p| p.0 == 0 && p.1.contains(says)), "{dir}: {:?}", e.problem);
        }
        set(&mut e, brave, "Internet\\Brave");
        assert!(e.problem.is_none(), "{:?}", e.problem);
        // LibreOffice auf einen Ordner, in dem schon ein Profil liegt
        e.rows[2].folders.profile = far.join("Edge").to_string_lossy().into();
        e.select(e.rows.len());
        assert_eq!((e.current, e.name(e.current)), (e.rows.len(), "LibreOffice"));
        set(&mut e, office, &far.to_string_lossy());
        assert!(e.problem.as_ref().is_some_and(|p| p.0 == 2 && p.1.contains("LibreOffice")), "{:?}", e.problem);
        set(&mut e, office, "LibreOffice");
        assert!(e.problem.is_none());
        e.saved();
        assert!(e.change().is_none());
    }

    #[test]
    fn languages_only_when_chosen() {
        let (m, mut e) = editor("editor_language", Topic::Languages);
        assert!(e.change().is_none());
        e.languages[1] = Some("fr".into());
        e.edited();
        let Some(Change::Languages(l)) = e.change() else { panic!("Änderung fehlt") };
        assert_eq!(l, [(1, Some("fr".to_string()))]);
        e.saved();
        assert!(e.change().is_none());
        language::save(&BRAVE_BETA, &m.rows[1].root, Some("pl")).unwrap();
        let mut e = Editor::new(Topic::Languages, &m);
        assert_eq!(e.languages, [None, Some("pl".into()), None]);
        e.languages[1] = None;
        assert!(matches!(e.change(), Some(Change::Languages(l)) if l == [(1, None)]));
    }

    /// Der Einzel-Updater zeigt nur seine Anwendung, verliert und übersieht aber nichts von den anderen.
    #[test]
    fn single_respects_the_others() {
        let root = testdir("editor_single").join("Brave");
        let mut m = Model::single(&root, &BRAVE, || {});
        m.overrides.set(&EDGE, Changes::from([("adresse".into(), "https://edge.example".into())]));
        let mut e = Editor::new(Topic::Sources, &m);
        assert_eq!((e.parents.len(), e.open.len(), e.rows.len()), (3, 3, crate::apps::all().count()));
        e.sources[0].insert("adresse".into(), "https://brave.example".into());
        let Some(Change::Sources(o, None)) = e.change() else { panic!("Änderung fehlt") };
        assert_eq!(o.iter().map(|c| c.0.key).collect::<Vec<_>>(), ["brave"], "Edge bleibt, wie es in der Datei steht");
        let mut e = Editor::new(Topic::Folders, &m);
        assert!(e.mains.is_empty() && e.guest().is_none(), "er liegt selbst im Hauptordner");
        e.rows[0].folders.app = r"..\Edge\App".into();
        e.edited();
        assert!(e.problem.as_ref().is_some_and(|p| p.1.contains("Edge")), "{:?}", e.problem);
    }

    /// Brave ging, LibreOffice nicht: beides muss sich danach noch zurücknehmen lassen.
    #[test]
    fn half_saved_can_be_taken_back() {
        let (mut m, mut e) = editor("editor_half", Topic::Folders);
        let i = e.mains.iter().position(|m| m.name == "Brave").unwrap();
        e.mains[i].dir = "Weit".into();
        e.follow_main(i, Place::Typed);
        let Some(Change::Folders(mains, _)) = e.change() else { panic!("Änderung fehlt") };
        assert!(m.set_mains(&mains));
        e.partly_saved(&m);
        assert!(e.change().is_none(), "steht schon da");
        e.mains[i].dir = "Brave".into();
        e.follow_main(i, Place::Typed);
        assert!(matches!(e.change(), Some(Change::Folders(mains, _)) if mains == [Main { name: "Brave", dir: "Brave".into() }]));
    }

    /// Beide Fenster schreiben an dieselbe Stelle, die übrige Auswahl von LibreOffice bleibt.
    #[test]
    fn libreoffice_source_is_shared_with_its_window() {
        let base = testdir("editor_office_source");
        let mut m = Model::overview(&base, &[&BRAVE], || {});
        m.add_guests(&base, vec![std::sync::Arc::new(super::super::guest::LibreOffice)]);
        let root = base.join("LibreOffice");
        let file = root.join(office::config::FILE);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&file, r#"{"sprache": "de", "quelle": "https://spiegel.example/lo/"}"#).unwrap();
        let mut e = Editor::new(Topic::Sources, &m);
        assert_eq!((e.url.as_str(), e.change().is_none()), ("https://spiegel.example/lo/", true));
        e.select(e.rows.len());
        e.url = "http://unsicher/".into();
        e.edited();
        assert!(e.problem.as_ref().is_some_and(|p| p.0 == e.rows.len() && p.1.contains("https://")));
        e.url = " https://anders.example/x ".into();
        e.edited();
        let Some(Change::Sources(rows, Some(url))) = e.change() else { panic!("Änderung fehlt") };
        assert!(rows.is_empty() && m.set_guest_url(url));
        let wish = office::config::load_wish(&file);
        assert_eq!((wish.url.as_deref(), wish.language.as_deref()), (Some("https://anders.example/x/"), Some("de")));
        e.saved();
        e.url = DEFAULT_URL.into();
        assert!(matches!(e.change(), Some(Change::Sources(_, Some(None)))));
        assert!(m.set_guest_url(None) && m.guest_url().is_none());
        m.guests[0].window = true;
        assert!(!m.set_guest_url(None) && m.notices.pop_front().is_some(), "das offene Fenster schriebe seine Auswahl darüber");
        assert!(!Editor::new(Topic::Languages, &m).has_guest());
    }

    /// Antwort einer Prüfung, nachdem die Zeile gewechselt oder ein Feld geändert wurde.
    #[test]
    fn stale_probe_is_dropped() {
        let (_, mut e) = editor("editor_probe", Topic::Sources);
        let error = || Err(crate::error::PortableError("alt".into()));
        for change in [(|e: &mut Editor| e.select(1)) as fn(&mut Editor), |e| e.edited()] {
            let run = e.run;
            e.probe = Probe::Running;
            change(&mut e);
            e.tx.send((run, error())).unwrap();
            e.poll();
            assert!(matches!(e.probe, Probe::None));
        }
        e.tx.send((e.run, error())).unwrap();
        e.poll();
        assert!(matches!(e.probe, Probe::Done(Err(_))));
        assert!(e.open[0], "die Beta ist gewählt, also ist Brave offen");
    }
}
