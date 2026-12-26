//! Die Fenster "Downloadquellen" und "Ordner": links alle Anwendungen und Kanäle, rechts die Angaben
//! der gewählten Zeile. Geändert wird ein Entwurf, übernommen erst mit OK oder Anwenden.

use super::model::Model;
use crate::error::Result;
use crate::folders::{self, Folders};
use crate::sources::Changes;
use crate::spec::{AppSpec, Release};
use egui::{pos2, vec2, Rect, RichText, Sense, TextureHandle, Ui};
use frameject::icon::Icon;
use frameject::look::Art;
use frameject::settings::{self as frame, TreeRow, TreeWidth};
use frameject::theme;
use frameject::ui::{icon_button, why};
use std::sync::mpsc::{channel, Receiver, Sender};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    Sources,
    Folders,
}

impl Topic {
    pub fn title(self) -> &'static str {
        match self {
            Topic::Sources => "Downloadquellen",
            Topic::Folders => "Ordner",
        }
    }

    pub fn art(self) -> Art {
        match self {
            Topic::Sources => Art::Globe,
            Topic::Folders => Art::Folder,
        }
    }
}

/// Was der Aufrufer übernehmen soll.
pub enum Change {
    /// Nur geänderte Zeilen
    Sources(Vec<(&'static AppSpec, Changes)>),
    Folders(Vec<(usize, Folders)>),
}

/// Ergebnis von "Prüfen".
enum Probe {
    None,
    Running,
    Done(Result<Release>),
}

pub struct Editor {
    pub topic: Topic,
    /// Zeilen des Modells mit den Ordnern im Entwurf. Dahinter, was der Einzel-Updater nicht zeigt, aber
    /// beim Prüfen und Speichern kennen muss. `parents` und `open` gibt es nur für die gezeigten.
    rows: Vec<folders::Entry>,
    parents: Vec<Option<usize>>,
    open: Vec<bool>,
    current: usize,
    /// Je Zeile alle Felder, auch unveränderte
    sources: Vec<Changes>,
    saved_sources: Vec<Changes>,
    saved_folders: Vec<Folders>,
    /// Erste ungültige Zeile und was ihr fehlt
    problem: Option<(usize, String)>,
    probe: Probe,
    /// Zählt mit, damit das Ergebnis einer früheren Prüfung verfällt
    run: u32,
    tx: Sender<(u32, Result<Release>)>,
    rx: Receiver<(u32, Result<Release>)>,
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
        let (tx, rx) = channel();
        Editor {
            topic,
            parents: model.rows.iter().map(|r| r.parent).collect(),
            open: (0..model.rows.len()).map(|i| model.is_open(i)).collect(),
            current: 0,
            saved_sources: sources.clone(),
            sources,
            saved_folders: rows.iter().map(|e| e.folders.clone()).collect(),
            rows,
            problem: None,
            probe: Probe::None,
            run: 0,
            tx,
            rx,
        }
    }

    pub fn select(&mut self, i: usize) {
        if i != self.current && i < self.parents.len() {
            self.current = i;
            self.forget_probe();
        }
        if let Some(p) = self.parents[self.current] {
            self.open[p] = true;
        }
    }

    fn forget_probe(&mut self) {
        self.run += 1;
        self.probe = Probe::None;
    }

    fn changed(&self, i: usize) -> bool {
        match self.topic {
            Topic::Sources => self.sources[i] != self.saved_sources[i],
            Topic::Folders => self.rows[i].folders != self.saved_folders[i],
        }
    }

    /// Nach jeder Änderung. Bestehende Angaben zählen nicht, sonst sperrten sie das Fenster.
    fn edited(&mut self) {
        self.forget_probe();
        self.find_problem(folders::quick_problem);
    }

    fn find_problem(&mut self, folder_problem: fn(&[folders::Entry], usize) -> Option<String>) {
        self.problem = (0..self.rows.len()).filter(|&i| self.changed(i)).find_map(|i| {
            let text = match self.topic {
                Topic::Sources => self.rows[i].spec.source.problem(&self.sources[i]),
                Topic::Folders => folder_problem(&self.rows, i),
            };
            text.map(|t| (i, t))
        });
    }

    /// Was zu übernehmen ist, `None` ohne Änderung.
    fn change(&self) -> Option<Change> {
        let changed: Vec<usize> = (0..self.rows.len()).filter(|&i| self.changed(i)).collect();
        if changed.is_empty() {
            return None;
        }
        Some(match self.topic {
            Topic::Sources => Change::Sources(changed.into_iter().map(|i| (self.rows[i].spec, self.sources[i].clone())).collect()),
            Topic::Folders => Change::Folders(changed.into_iter().map(|i| (i, self.rows[i].folders.clone())).collect()),
        })
    }

    /// Der Entwurf steht jetzt auf der Platte.
    pub fn saved(&mut self) {
        self.saved_sources = self.sources.clone();
        self.saved_folders = self.rows.iter().map(|e| e.folders.clone()).collect();
    }

    /// Fragt mit den Werten im Fenster ab, auch ungespeichert.
    fn start_probe(&mut self, ctx: &egui::Context) {
        self.forget_probe();
        self.probe = Probe::Running;
        let (run, tx, ctx) = (self.run, self.tx.clone(), ctx.clone());
        let (source, values) = (self.rows[self.current].spec.source, self.sources[self.current].clone());
        let started = std::thread::Builder::new().spawn(move || {
            let _ = tx.send((run, source.fetch(&values)));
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
    pub fn show(&mut self, ctx: &egui::Context, open: &mut bool, icons: &[TextureHandle], width: &mut TreeWidth) -> Option<Change> {
        self.poll();
        let screen = ctx.content_rect().size();
        let size = vec2((screen.x - 32.0).clamp(420.0, 860.0), (screen.y - 116.0).clamp(240.0, 560.0));
        let window = egui::Window::new(self.topic.title())
            .id(egui::Id::unique(("editor", self.topic.title())))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0));
        let mut pressed = None;
        frameject::dialog::titled(ctx, window, self.topic.art(), self.topic.title(), Some(open), |ui| pressed = self.content(ui, size, icons, width));
        match pressed? {
            frame::Button::Cancel => {
                *open = false;
                None
            }
            button => {
                // Auf der Platte kann sich seit der letzten Eingabe etwas geändert haben
                self.find_problem(folders::problem);
                if self.problem.is_some() {
                    return None;
                }
                *open = button == frame::Button::Apply;
                self.change()
            }
        }
    }

    fn content(&mut self, ui: &mut Ui, size: egui::Vec2, icons: &[TextureHandle], width: &mut TreeWidth) -> Option<frame::Button> {
        let (all, _) = ui.allocate_exact_size(size, Sense::hover());
        let row = Rect::from_min_max(pos2(all.left(), all.bottom() - frame::BUTTON_H), all.max);
        let body = Rect::from_min_max(all.min, pos2(all.right(), row.top() - frame::GAP));
        let (tree, page) = frame::split(ui, body, 200.0, width);
        self.tree(ui, tree, icons);
        let title = match self.parents[self.current] {
            Some(p) => format!("{} > {}", self.rows[p].spec.short_name, self.rows[self.current].spec.short_name),
            None => self.rows[self.current].spec.short_name.to_string(),
        };
        frame::page_frame(ui, page, &title, (self.topic.title(), self.current), |ui| match self.topic {
            Topic::Sources => self.sources_page(ui),
            Topic::Folders => self.folders_page(ui),
        });
        let free = self.problem.is_none();
        let known = [(frame::Button::Ok, Art::Check, "OK", free), (frame::Button::Cancel, Art::Cancel, "Abbrechen", true), (frame::Button::Apply, Art::Check, "Anwenden", free)];
        let reason = self.problem.as_ref().map(|(i, t)| format!("{}: {t}", self.rows[*i].spec.app_name));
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

    fn tree(&mut self, ui: &mut Ui, r: Rect, icons: &[TextureHandle]) {
        let (mut pick, mut flip) = (None, None);
        frame::tree(ui, r, |ui| {
            for (i, (e, &parent)) in self.rows.iter().zip(&self.parents).enumerate() {
                if parent.is_some_and(|p| !self.open[p]) {
                    continue;
                }
                let arrow = self.parents.contains(&Some(i)).then_some(self.open[i]);
                let title = if self.changed(i) { format!("{} *", e.spec.short_name) } else { e.spec.short_name.to_string() };
                let indent = if parent.is_some() { 2.0 * frame::ARROW } else { frame::ARROW };
                let (resp, toggle) = frame::tree_row(ui, &TreeRow { title: &title, icon: &Tex(icons.get(i)), indent, selected: i == self.current, open: arrow });
                if toggle {
                    flip = Some(i);
                } else if resp.clicked() {
                    pick = Some(i);
                }
            }
        });
        if let Some(i) = flip {
            self.open[i] = !self.open[i];
            // Die gewählte Zeile darf nicht im Zugeklappten verschwinden
            if self.parents[self.current] == Some(i) {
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
        let fields = self.rows[i].spec.source.fields;
        ui.label(RichText::new("Hier fragt PBUject nach der neuesten Version. Den Link zur Datei nennt die Antwort.").color(pal.text_weak));
        let mut edited = false;
        for f in fields {
            if let Some(value) = self.sources[i].get_mut(f.id) {
                edited |= Editor::field(ui, f.label, value, 0.0);
            }
        }
        let standard = fields.iter().all(|f| self.sources[i].get(f.id).is_some_and(|v| v == f.default));
        let mut probe = false;
        ui.horizontal(|ui| {
            let valid = self.rows[i].spec.source.problem(&self.sources[i]).is_none();
            probe = icon_button(ui, Art::Refresh, "Prüfen", valid && !matches!(self.probe, Probe::Running)).clicked();
            if icon_button(ui, Art::Undo, "Standard", !standard).clicked() {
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
        match &self.probe {
            Probe::None => {}
            Probe::Running => {
                ui.label("Frage ab …");
            }
            Probe::Done(Err(e)) => {
                ui.label(RichText::new(&e.0).color(pal.danger));
            }
            Probe::Done(Ok(r)) => {
                frame::section(ui, "Gefunden");
                ui.label(format!("Version {}, {} MB, SHA-256 vorhanden", r.display, r.size.div_ceil(1024 * 1024)));
                let url = r.urls.first().map(String::as_str).unwrap_or_default();
                ui.horizontal(|ui| {
                    if icon_button(ui, Art::Copy, "Link kopieren", !url.is_empty()).clicked() {
                        ui.ctx().copy_text(url.to_string());
                    }
                    ui.add(egui::Label::new(RichText::new(url).color(pal.text_weak)).truncate()).on_hover_text(url);
                });
            }
        }
    }

    fn folders_page(&mut self, ui: &mut Ui) {
        const BROWSE_W: f32 = 116.0;
        let pal = theme::current(ui.ctx());
        let e = &mut self.rows[self.current];
        let mut edited = false;
        ui.label(RichText::new(format!("Gilt ab {} oder als ganzer Pfad.", e.root.display())).color(pal.text_weak));
        for (label, title) in [("App-Ordner", "App-Ordner wählen"), ("Profilordner", "Profilordner wählen")] {
            let value = if label == "App-Ordner" { &mut e.folders.app } else { &mut e.folders.profile };
            let name = ui.label(label);
            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(value).desired_width((ui.available_width() - BROWSE_W).max(80.0));
                edited |= ui.add(edit).labelled_by(name.id).changed();
                if icon_button(ui, Art::Folder, "Durchsuchen", true).clicked() {
                    let start = e.root.join(value.trim());
                    let start = start.ancestors().find(|p| p.is_dir()).unwrap_or(&e.root).to_path_buf();
                    if let Some(p) = rfd::FileDialog::new().set_title(title).set_directory(start).pick_folder() {
                        *value = p.strip_prefix(&e.root).unwrap_or(&p).to_string_lossy().into_owned();
                        edited = true;
                    }
                }
            });
        }
        let standard = Folders::standard(e.spec);
        if icon_button(ui, Art::Undo, "Standard", e.folders != standard).clicked() {
            e.folders = standard;
            edited = true;
        }
        ui.add_space(6.0);
        for text in [
            "Vorhandenes wird nicht verschoben. Nach dem Umstellen zeigt die Übersicht, was am neuen Ort liegt.",
            "Der App-Ordner wird bei jeder Aktualisierung komplett ersetzt. Er muss leer sein oder diese Anwendung schon enthalten.",
            "Ohne Profilordner nimmt die Anwendung ihr eigenes Profil in Windows.",
        ] {
            ui.label(RichText::new(text).color(pal.text_weak));
        }
        if edited {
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
        let Some(Change::Sources(o)) = e.change() else { panic!("Änderung fehlt") };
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
        let Some(Change::Folders(f)) = e.change() else { panic!("Änderung fehlt") };
        assert_eq!((f.len(), f[0].0, f[0].1.app.as_str()), (1, 0, "Programm"));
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
        let Some(Change::Sources(o)) = e.change() else { panic!("Änderung fehlt") };
        assert_eq!(o.iter().map(|c| c.0.key).collect::<Vec<_>>(), ["brave"], "Edge bleibt, wie es in der Datei steht");
        let mut e = Editor::new(Topic::Folders, &m);
        e.rows[0].folders.app = r"..\Edge\App".into();
        e.edited();
        assert!(e.problem.as_ref().is_some_and(|p| p.1.contains("Edge")), "{:?}", e.problem);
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
