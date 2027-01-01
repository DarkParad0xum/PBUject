//! Fenster "In Windows einbinden": Startmenü, Desktop und Taskleiste für alle Anwendungen. Haken wirken sofort. Die
//! Verknüpfungen selbst legt `office::integrate` an, für LibreOffice sind es dieselben wie in dessen Fenster.

use super::guest::Program;
use super::model::{Line, Model};
use crate::error::Result;
use crate::spec::{AppSpec, ProfileStyle};
use egui::{pos2, vec2, Align2, Rect, RichText, Sense, Stroke, TextureHandle, Ui};
use frameject::dialog;
use frameject::i18n::{t, tf};
use frameject::look::Art;
use frameject::theme;
use frameject::ui::{icon_button, icon_button_w};
use office::integrate::shortcuts::{self, Entry, Place};
use office::integrate::{pin, Status};
use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

const ROW_H: f32 = 26.0;
const PLACES: [Place; 2] = [Place::StartMenu, Place::Desktop];
/// Breite je Spalte: Startmenü, Desktop, Taskleiste
const COLUMNS: [f32; 3] = [84.0, 84.0, 124.0];
/// Kennung von Portaject selbst, auch für `--pin`
const SELF: &str = "portaject";

pub fn title() -> &'static str {
    t("In Windows einbinden", "Integrate into Windows")
}

/// Was sich einbinden lässt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Portaject,
    /// Zeile des Modells
    App(usize),
    Part(usize, Program),
}

/// Die Verknüpfungen einer Zeile.
#[derive(Clone)]
struct Link {
    entry: Entry,
    /// Bei LibreOffice deren Ordner, dort zählen auch Verknüpfungen von Liboject
    office: Option<(PathBuf, Program)>,
}

struct Item {
    what: What,
    /// Name in der Liste
    name: &'static str,
    /// Für Vorlesen und Meldungen, `Firefox Beta`
    full: String,
    channel: bool,
    present: bool,
    link: Link,
    /// Name für `--pin`
    key: String,
    /// Startmenü und Desktop
    status: [Status; 2],
    pinned: bool,
}

/// Name des Starters ohne ` Portable.exe`, eindeutig über alle Kanäle.
fn starter_title(spec: &AppSpec) -> &'static str {
    spec.starters.first().map_or(spec.folder_name, |s| s.trim_end_matches(" Portable.exe"))
}

/// Immer der Starter und nie die exe des Browsers, sonst fehlt das portable Profil.
fn app_entry(spec: &AppSpec, root: &Path) -> Entry {
    let title = starter_title(spec);
    Entry::new(title, root.join(format!("{title} Portable.exe")), root, crate::taskbar::app_id(spec, root))
}

fn own_entry(root: &Path) -> Entry {
    let exe = std::env::current_exe().unwrap_or_else(|_| root.join("Portaject.exe"));
    Entry { name: super::app::NAME.into(), exe, dir: root.into(), app_id: Some(super::app::NAME.into()) }
}

impl Link {
    fn read(&self, place: Place) -> Status {
        match &self.office {
            Some((root, p)) => shortcuts::program_status(place, *p, root),
            None => shortcuts::entry_status(place, &self.entry),
        }
    }

    fn set(&self, place: Place, on: bool) -> Result<()> {
        match &self.office {
            Some((root, p)) => shortcuts::set_program(place, *p, root, on),
            None => shortcuts::set_entry(place, &self.entry, on),
        }
    }

}

impl Item {
    /// Kanäle nur, wenn es sie gibt oder etwas von ihnen übrig ist. Alles andere bleibt ausgegraut stehen.
    fn listed(&self) -> bool {
        !self.channel || self.present || self.linked()
    }

    fn linked(&self) -> bool {
        self.status.iter().any(|s| *s != Status::Off)
    }
}

/// Alles aus der Übersicht, in deren Reihenfolge. Der Einzel-Updater kennt nur seine Anwendung.
fn items(model: &Model, root: &Path) -> Vec<Item> {
    let item = |what, name, full: String, key: &str, present, entry| Item { what, name, full, key: key.into(), channel: false, present, link: Link { entry, office: None }, status: [Status::Off; 2], pinned: false };
    let mut all = Vec::new();
    if !model.single {
        all.push(item(What::Portaject, super::app::NAME, super::app::NAME.into(), SELF, true, own_entry(root)));
    }
    for (i, row) in model.rows.iter().enumerate() {
        let entry = app_entry(row.spec, &row.root);
        let present = row.present && (entry.exe.is_file() || model.demo);
        all.push(Item { channel: row.parent.is_some(), ..item(What::App(i), row.spec.short_name, starter_title(row.spec).into(), row.spec.key, present, entry) });
    }
    for (g, row) in model.guests.iter().enumerate() {
        for p in Program::ALL {
            let present = row.present() && row.stand.programs.contains(&p);
            let mut one = item(What::Part(g, p), p.title(), format!("LibreOffice {}", p.title()), &p.title().to_lowercase(), present, Entry::of(p, &row.root));
            one.link.office = Some((row.root.clone(), p));
            all.push(one);
        }
    }
    all
}

/// Einträge, die auf einen Ordner zeigen, den es nicht mehr gibt, und deren Anwendung hier installiert ist. Läuft nebenher:
/// ein Netzlaufwerk, das gerade fehlt, hielte sonst das Fenster auf.
pub struct Moved {
    links: Vec<Link>,
    guests: Vec<PathBuf>,
    /// Programmordner der Browser, die sich selbst ins Startmenü legen, mit ihrer exe
    mozilla: Vec<PathBuf>,
}

/// Bis 2.5.2 durften Firefox und Verwandte sich selbst ins Startmenü legen, siehe `policy`. Diese Einträge starten ohne das portable
/// Profil. Erkannt werden sie an Ziel und Kennung, eine von Hand angelegte Verknüpfung hat die nicht.
fn is_stray(f: &shortcuts::Found, exe: &Path) -> bool {
    let Some(dir) = exe.parent() else { return false };
    let same = |a: &Path, b: &Path| a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy());
    let id = crate::taskbar::mozilla_id(dir);
    f.args.is_empty() && (same(&f.exe, exe) && f.app_id == id || same(&f.exe, &dir.join("private_browsing.exe")) && f.app_id.starts_with(&id))
}

impl Moved {
    pub fn new(model: &Model, root: &Path) -> Moved {
        let mozilla = model.rows.iter().filter(|r| r.spec.profile_style == ProfileStyle::Mozilla).map(|r| r.spec.exe_path(&r.root)).collect();
        Moved { links: items(model, root).into_iter().filter(|i| i.present && i.link.office.is_none()).map(|i| i.link).collect(), guests: model.guests.iter().filter(|g| g.present()).map(|g| g.root.clone()).collect(), mozilla }
    }

    pub fn remove_strays(&self) {
        shortcuts::remove_strays(|f| self.mozilla.iter().any(|exe| is_stray(f, exe)));
    }

    pub fn any(&self) -> bool {
        self.links.iter().any(|i| PLACES.iter().any(|p| i.read(*p) == Status::Moved)) || self.guests.iter().any(|g| office::integrate::state(g).moved())
    }

    /// Die Kennung hängt an Programmordner und Profil. Stimmt sie nicht mehr, zeigte die Taskleiste zwei Symbole.
    pub fn renew_ids(&self) {
        for i in &self.links {
            for p in PLACES.into_iter().filter(|p| i.read(*p) == Status::On) {
                let _ = i.set(p, true);
            }
        }
    }

    /// Zieht nur nach, was es schon gab.
    pub fn repair(&self) -> Result<()> {
        for i in &self.links {
            for p in PLACES {
                if i.read(p) == Status::Moved {
                    i.set(p, true)?;
                }
            }
        }
        self.guests.iter().try_for_each(|g| office::integrate::repair(g))
    }
}

pub struct IntegrateDialog {
    items: Vec<Item>,
    can_pin: bool,
    demo: bool,
    /// Noch anzuheften. Windows fragt für jede Anwendung einzeln, das nächste Fenster kommt nach dem vorigen.
    queue: VecDeque<String>,
    /// Name für Meldungen und das kleine Fenster
    asking: Option<(String, Child)>,
    /// Der Stand wird nebenher gelesen, ein fehlendes Netzlaufwerk hielte sonst das Fenster auf
    reading: Option<Receiver<Vec<[Status; 2]>>>,
    /// Was zuletzt schiefging
    error: Option<String>,
}

impl IntegrateDialog {
    pub fn new(model: &Model, root: &Path) -> IntegrateDialog {
        let mut d = IntegrateDialog { items: items(model, root), can_pin: model.demo || pin::available(), demo: model.demo, queue: VecDeque::new(), asking: None, reading: None, error: None };
        d.refresh_pinned();
        if !d.demo {
            let (tx, rx) = channel();
            let links: Vec<Link> = d.items.iter().map(|i| i.link.clone()).collect();
            std::thread::spawn(move || tx.send(links.iter().map(|l| PLACES.map(|p| l.read(p))).collect()));
            d.reading = Some(rx);
        }
        d
    }

    fn refresh_pinned(&mut self) {
        let pinned = if self.demo { BTreeSet::new() } else { shortcuts::pinned() };
        for (n, i) in self.items.iter_mut().enumerate() {
            if self.demo {
                // Fotos lesen nichts von diesem Rechner
                let on = |yes: bool| if i.present && yes { Status::On } else { Status::Off };
                (i.status, i.pinned) = ([on(n % 5 != 3), on(n % 4 == 0)], i.present && n == 0);
            } else {
                i.pinned = pinned.contains(&i.link.entry.exe.to_string_lossy().to_lowercase());
            }
        }
    }

    fn set(&mut self, column: usize, which: &[usize], on: bool) {
        self.error = None;
        for &n in which {
            let item = &mut self.items[n];
            match item.link.set(PLACES[column], on) {
                Ok(()) => item.status[column] = if on { Status::On } else { Status::Off },
                Err(e) => drop(self.error.get_or_insert(format!("{}: {}", item.full, e.0))),
            }
        }
    }

    /// Weiter mit der nächsten Anwendung, sobald das vorige Fenster zu ist. Wer es schließt, bricht den Rest ab.
    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.reading {
            match rx.try_recv() {
                Ok(all) => {
                    self.items.iter_mut().zip(all).for_each(|(i, s)| i.status = s);
                    self.reading = None;
                }
                Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
                Err(TryRecvError::Disconnected) => self.reading = None,
            }
        }
        if let Some((name, child)) = &mut self.asking {
            match child.try_wait() {
                Ok(None) => return ctx.request_repaint_after(std::time::Duration::from_millis(150)),
                Ok(Some(code)) if [Some(pin::PINNED), Some(pin::DECLINED)].contains(&code.code()) => {}
                other => {
                    self.queue.clear();
                    if !matches!(other, Ok(Some(code)) if code.code() == Some(1)) {
                        self.error = Some(tf("{}: Anheften war nicht möglich.", "{}: Pinning was not possible.", &[name]));
                    }
                }
            }
            self.asking = None;
            self.refresh_pinned();
        }
        if let Some(name) = self.queue.pop_front() {
            match pin::request(&name) {
                Ok(child) => {
                    let full = self.items.iter().find(|i| i.key == name).map_or(name, |i| i.full.clone());
                    self.asking = Some((full, child));
                }
                Err(e) => {
                    self.queue.clear();
                    self.error = Some(e.to_string());
                }
            }
            ctx.request_repaint();
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, open: &mut bool, model: &Model, icons: &Icons) {
        self.poll(ctx);
        let mut close = false;
        dialog::dialog_window(ctx, "einbinden", Art::AppWindow, title(), vec2(620.0, 440.0), open, |ui| close = self.content(ui, model, icons));
        *open &= !close;
    }

    fn content(&mut self, ui: &mut Ui, model: &Model, icons: &Icons) -> bool {
        let pal = theme::current(ui.ctx());
        ui.add(egui::Label::new(t("Nur für dein Benutzerkonto und ohne Adminrechte. Haken weg heißt wieder entfernt.", "Only for your user account and without admin rights. Untick to remove it again.")).wrap());
        ui.add_space(6.0);
        let body = egui::TextStyle::Body.resolve(ui.style());
        let small = egui::FontId::proportional(11.5);
        // Hinweis, Knopf und Abstände. Zu knapp gerechnet, wüchse das Fenster mit jedem Bild
        let below = 24.0 + 20.0 + 8.0 + 4.0 * ui.spacing().item_spacing.y + if self.error.is_some() { 40.0 } else { 0.0 };
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), (ui.available_height() - below).max(ROW_H * 4.0)), Sense::hover());
        ui.painter().rect(area, 0.0, pal.tree_bg, Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
        let head = Rect::from_min_size(area.min + vec2(1.0, 1.0), vec2(area.width() - 2.0, 22.0));
        ui.painter().rect_filled(head, 0.0, pal.grid_header);
        let right = area.right() - 14.0;
        let columns = {
            let mut x = right - COLUMNS.iter().sum::<f32>();
            COLUMNS.map(|w| {
                x += w;
                x - w..=x
            })
        };
        for (x, text) in columns.iter().zip([t("Startmenü", "Start menu"), "Desktop", t("Taskleiste", "Taskbar")]) {
            super::app::line(ui, Rect::from_x_y_ranges(x.clone(), head.y_range()), Align2::CENTER_CENTER, text, small.clone(), pal.text_weak);
        }
        let mut set: Option<(usize, Vec<usize>, bool)> = None;
        let mut pin: Option<Vec<usize>> = None;
        let list = Rect::from_min_max(pos2(head.left(), head.bottom() + 1.0), area.max - vec2(1.0, 1.0));
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(list).layout(egui::Layout::top_down(egui::Align::Min)));
        egui::ScrollArea::vertical().id_salt("einbinden").auto_shrink([false, false]).show(&mut inner, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let known = self.reading.is_none();
            let here: Vec<usize> = (0..self.items.len()).filter(|&n| self.items[n].present).collect();
            // Haken weg gilt auch für Reste von Anwendungen, die es nicht mehr gibt
            let linked = |c: usize| (0..self.items.len()).filter(|&n| self.items[n].status[c] != Status::Off).collect::<Vec<_>>();
            let row = |ui: &mut Ui| {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                ui.painter().hline(list.x_range(), r.bottom(), Stroke::new(1.0, pal.grid_line));
                r
            };
            let r = row(ui);
            super::app::line(ui, Rect::from_x_y_ranges(r.left() + 8.0..=*columns[0].start(), r.y_range()), Align2::LEFT_CENTER, t("Alle installierten", "All installed"), theme::bold(body.size), pal.text);
            for c in 0..PLACES.len() {
                let on = here.iter().filter(|&&n| self.items[n].status[c] != Status::Off).count();
                let name = format!("{}: {}", t("Alle installierten", "All installed"), place_name(c));
                if let Some(yes) = tick(ui, &columns[c], r, &name, on == here.len() && on > 0, on > 0 && on < here.len(), known && !here.is_empty()) {
                    set = Some((c, if yes { here.clone() } else { linked(c) }, yes));
                }
            }
            let open: Vec<usize> = here.iter().copied().filter(|&n| !self.items[n].pinned).collect();
            let free = self.can_pin && self.asking.is_none() && known;
            if pin_button(ui, &columns[2], r, Art::Add, t("Alle anheften", "Pin all"), t("Alle installierten anheften", "Pin all installed"), free && !open.is_empty()) {
                pin = Some(open);
            }
            let mut group = None;
            for (n, item) in self.items.iter().enumerate().filter(|(_, i)| i.listed()) {
                let now = match item.what {
                    What::Portaject => None,
                    What::App(i) => Some(model.category(Line::App(i))),
                    What::Part(g, p) => Some(model.category(Line::Part(g, p))),
                };
                if now != group && !model.single {
                    group = now;
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                    let title = now.map_or("", |c| c.title());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, title));
                    ui.painter().rect_filled(Rect::from_x_y_ranges(list.x_range(), r.y_range()), 0.0, pal.grid_header);
                    super::app::line(ui, r.with_min_x(r.left() + 8.0), Align2::LEFT_CENTER, title, theme::bold(body.size), pal.text);
                }
                let r = row(ui);
                let shift = if item.channel { 16.0 } else { 0.0 };
                let color = if item.present { pal.text } else { pal.text_weak };
                let at = Rect::from_center_size(pos2(r.left() + 18.0 + shift, r.center().y), vec2(18.0, 18.0));
                if let What::Part(_, program) = item.what {
                    office::ui::tiles::draw(ui.painter(), program, at, (!item.present).then_some(pal.tree_bg));
                } else if let Some(icon) = icons.of(item.what) {
                    let tint = if item.present { egui::Color32::WHITE } else { egui::Color32::WHITE.gamma_multiply(0.4) };
                    ui.painter().image(icon.id(), at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
                }
                let text = if item.present { item.name.to_string() } else { format!("{}  ({})", item.name, t("nicht installiert", "not installed")) };
                super::app::line(ui, Rect::from_x_y_ranges(r.left() + 36.0 + shift..=*columns[0].start(), r.y_range()), Align2::LEFT_CENTER, &text, body.clone(), color);
                for c in 0..PLACES.len() {
                    let on = item.status[c] != Status::Off;
                    if let Some(yes) = tick(ui, &columns[c], r, &format!("{}: {}", item.full, place_name(c)), on, false, known && (item.present || on)) {
                        set = Some((c, vec![n], yes));
                    }
                }
                let (label, spoken) = if item.pinned {
                    (t("Angeheftet", "Pinned"), tf("{}: angeheftet", "{}: pinned", &[&item.full]))
                } else {
                    (t("Anheften", "Pin"), tf("{} anheften", "Pin {}", &[&item.full]))
                };
                if pin_button(ui, &columns[2], r, if item.pinned { Art::Check } else { Art::Add }, label, &spoken, free && item.present && !item.pinned) {
                    pin = Some(vec![n]);
                }
            }
        });
        if let Some((column, which, on)) = set {
            self.set(column, &which, on);
        }
        if let Some(which) = pin {
            // Alle Einträge vorab, Windows braucht nach dem Anlegen eine Weile, bis es sie kennt
            self.set(0, &which, true);
            self.queue = which.iter().map(|&n| self.items[n].key.clone()).collect();
            ui.ctx().request_repaint();
        }
        ui.add_space(4.0);
        let hint = if self.can_pin {
            t("Taskleiste: Windows fragt bei jeder Anwendung nach. Dazu entsteht ein Eintrag im Startmenü.", "Taskbar: Windows asks for each application. This also creates an entry in the start menu.")
        } else {
            t("Taskleiste: Windows bietet das Anheften hier nicht an.", "Taskbar: Windows does not offer pinning here.")
        };
        ui.add(egui::Label::new(RichText::new(hint).color(pal.text_weak)).truncate());
        if let Some(e) = &self.error {
            ui.add(egui::Label::new(RichText::new(e).color(pal.danger)).wrap());
        }
        ui.add_space((ui.available_height() - 26.0).max(4.0));
        dialog::footer_row(ui, |ui| icon_button(ui, Art::Check, t("Schließen", "Close"), true).clicked())
    }
}

fn place_name(column: usize) -> &'static str {
    [t("Startmenü", "Start menu"), "Desktop"][column]
}

/// Haken ohne Beschriftung in einer Spalte, vorgelesen wird `name`. `Some`: umgeschaltet.
fn tick(ui: &mut Ui, x: &std::ops::RangeInclusive<f32>, row: Rect, name: &str, on: bool, partly: bool, enabled: bool) -> Option<bool> {
    let size = ui.spacing().icon_width;
    let at = Rect::from_center_size(pos2((x.start() + x.end()) / 2.0, row.center().y), vec2(size, ROW_H - 2.0));
    let mut ui = ui.new_child(egui::UiBuilder::new().id_salt(name).max_rect(at).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let mut now = on;
    let resp = ui.add_enabled(enabled, egui::Checkbox::without_text(&mut now).indeterminate(partly));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, now, name));
    resp.changed().then_some(now)
}

fn pin_button(ui: &mut Ui, x: &std::ops::RangeInclusive<f32>, row: Rect, art: Art, label: &str, spoken: &str, enabled: bool) -> bool {
    let w = x.end() - x.start() - 8.0;
    let at = Rect::from_min_size(pos2(x.start() + 4.0, row.center().y - 11.0), vec2(w, 22.0));
    let mut ui = ui.new_child(egui::UiBuilder::new().id_salt(("anheften", spoken)).max_rect(at));
    let resp = icon_button_w(&mut ui, art, label, enabled, w);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, spoken));
    resp.clicked()
}

/// Symbole der Zeilen, wie in der Übersicht. Die der Office-Programme werden gezeichnet.
pub struct Icons<'a> {
    pub own: &'a TextureHandle,
    pub apps: &'a [TextureHandle],
}

impl Icons<'_> {
    fn of(&self, what: What) -> Option<&TextureHandle> {
        match what {
            What::Portaject => Some(self.own),
            What::App(i) => self.apps.get(i),
            What::Part(..) => None,
        }
    }
}

/// `--pin <Kennung>`: das kleine Fenster zum Anheften. `spec` ist die Anwendung des Einzel-Updaters.
pub fn run_pin(name: &str, spec: Option<&'static AppSpec>, root: &Path, s: super::settings::Settings, shot: Option<frameject::shot::Shot>) -> i32 {
    use office::ui::integrate::{run_pin, Pin};
    let (title, entry, icon) = if name == SELF {
        (super::app::NAME.to_string(), own_entry(root), super::icon())
    } else if let Some(app) = crate::apps::all().find(|a| a.key == name) {
        let root = if spec.is_some() { root.into() } else { app.app_dir(root) };
        (starter_title(app).into(), app_entry(app, &root), super::app::image_of(app.key))
    } else if let Some(p) = pin::from_arg(name) {
        (format!("LibreOffice {}", p.title()), Entry::of(p, &office::places::root(root, crate::folders::GUESTS[0])), office::ui::icon())
    } else {
        return 2;
    };
    run_pin(Pin { title, entry, icon, look: s.look, font: s.font, size: s.size }, shot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{all, BRAVE, BRAVE_BETA, FIREFOX, FIREFOX_BETA};
    use crate::testutil::testdir;

    fn put(spec: &AppSpec, root: &Path) {
        std::fs::create_dir_all(spec.install_dir(root)).unwrap();
        std::fs::write(spec.exe_path(root), b"x").unwrap();
        std::fs::write(app_entry(spec, root).exe, b"x").unwrap();
    }

    /// Jede Verknüpfung zeigt auf eine Datei, die das Paket oder die Installation wirklich hinlegt.
    #[test]
    fn every_entry_is_a_packed_starter() {
        let script = include_str!("../../build.ps1");
        let mut names = BTreeSet::new();
        for spec in all() {
            let e = app_entry(spec, Path::new(r"C:\x"));
            let exe = e.exe.file_name().unwrap().to_string_lossy().into_owned();
            assert!(script.contains(&format!("Exe = '{exe}'")), "{exe}");
            assert!(e.name.ends_with(" (Portaject)") && names.insert(e.name.clone()), "{}", e.name);
        }
    }

    #[test]
    fn what_is_listed() {
        let base = testdir("einbinden_liste");
        put(&BRAVE, &BRAVE.app_dir(&base));
        put(&FIREFOX_BETA, &FIREFOX_BETA.app_dir(&base));
        let mut m = Model::overview(&base, &[&BRAVE, &BRAVE_BETA, &FIREFOX, &FIREFOX_BETA], || {});
        m.rows[0].present = true;
        m.rows[3].present = true;
        let list = |all: &[Item]| all.iter().filter(|i| i.listed()).map(|i| (i.full.clone(), i.present)).collect::<Vec<_>>();
        let mut all = items(&m, &base);
        let want = |names: &[(&str, bool)]| names.iter().map(|(n, p)| (n.to_string(), *p)).collect::<Vec<_>>();
        assert_eq!(list(&all), want(&[("Portaject", true), ("Brave", true), ("Firefox", false), ("Firefox Beta", true)]));
        // Ein Rest bleibt sichtbar, sonst ließe er sich nicht entfernen
        all[2].status[1] = Status::Moved;
        assert_eq!(list(&all)[2], ("Brave Beta".to_string(), false));
        assert_eq!(all.iter().map(|i| i.key.as_str()).collect::<Vec<_>>(), ["portaject", "brave", "brave-beta", "firefox", "firefox-beta"]);
        // Fehlt der Starter, gäbe es nichts zu verknüpfen
        std::fs::remove_file(app_entry(&BRAVE, &BRAVE.app_dir(&base)).exe).unwrap();
        assert!(!items(&m, &base)[1].present);
        let single = Model::single(&FIREFOX.app_dir(&base), &FIREFOX, || {});
        assert!(items(&single, &base).iter().all(|i| i.what != What::Portaject));
    }

    #[test]
    fn only_what_the_browser_put_there_itself() {
        let exe = Path::new(r"C:\t2\Zen\App\zen.exe");
        let f = |exe: &str, args: &str, id: &str| shortcuts::Found { exe: exe.into(), args: args.into(), app_id: id.into() };
        // So lagen sie am 31.12.2026 im Startmenü
        assert!(is_stray(&f(r"C:\t2\Zen\App\zen.exe", "", "5BED42521CFF42C4"), exe));
        assert!(is_stray(&f(r"C:\t2\Zen\App\private_browsing.exe", "", "5BED42521CFF42C4;PrivateBrowsingAUMID"), exe));
        for own in [f(r"C:\t2\Zen\App\zen.exe", "", ""), f(r"C:\t2\Zen\App\zen.exe", "-P x", "5BED42521CFF42C4"), f(r"C:\t2\Zen\Zen Portable.exe", "", "5BED42521CFF42C4"), f(r"C:\Zen\zen.exe", "", "5BED42521CFF42C4")] {
            assert!(!is_stray(&own, exe), "{} {}", own.exe.display(), own.args);
        }
    }

    #[test]
    fn unknown_names_open_nothing() {
        for name in ["", "quatsch", "base"] {
            assert_eq!(run_pin(name, None, Path::new("gibtsnicht"), Default::default(), None), 2, "{name}");
        }
    }
}
