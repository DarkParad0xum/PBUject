//! Das Fenster. Der Ablauf dahinter steht in `model.rs`.

use super::integrate::{self as windows, IntegrateDialog};
use super::model::{Action, Model};
use super::parts::PartsDialog;
use super::settings::Settings;
use super::source::{self, SourceDialog};
use super::tiles::Tiles;
use crate::integrate;
use crate::config::Wish;
use crate::language;
use crate::parts::LANGUAGES;
use crate::programs::Program;
use crate::source::Track;
use egui::{vec2, Align, Layout, RichText, Sense, Stroke, Ui};
use frameject::about::{About, Facts};
use frameject::dialog::{Answer, Message};
use frameject::i18n::{self, t, tf, Lang};
use frameject::look::Art;
use frameject::menu::{self, hamburger, item, Item};
use frameject::shot::Shot;
use frameject::theme::{self, Palette};
use frameject::titlebar::TitleBar;
use frameject::ui::{combo, icon_button, icon_button_sized, icon_button_w, paint_mark, Mark};
use frameject::{dialog, fonts, placement, view};
use std::path::PathBuf;

pub const NAME: &str = "LibreOffice Portable Updater";
/// Ende des Vorspanns der Lizenzen, danach kommt die Liste der Pakete
const LICENSES_START: &str = "their texts follow below:";

/// Was nach einem "Ja" geschieht
#[derive(Clone, Copy, PartialEq)]
enum Then {
    Nothing,
    Run,
    Repair,
}

pub struct App {
    pub model: Model,
    settings: Settings,
    /// So stehen sie in der Datei
    stored: Settings,
    file: PathBuf,
    /// Ordner der exe
    root: PathBuf,
    title_bar: TitleBar,
    hwnd: isize,
    about: About,
    show_about: bool,
    open_menu: bool,
    /// Sobald feststeht, was es zu laden gibt, die Auswahl zeigen
    pub ask_scope: bool,
    message: Option<(Message, Then)>,
    /// Offenes Fenster "Umfang", `true`: danach installieren
    parts: Option<(PartsDialog, bool)>,
    integrate: Option<IntegrateDialog>,
    source: Option<SourceDialog>,
    /// Code und Name aller Sprachen, nach dem Namen sortiert
    languages: Vec<(String, String)>,
    tiles: Tiles,
    shot: Option<Shot>,
}

/// Der englische Vorspann steht schon in der Datei, der deutsche kommt an seine Stelle.
fn licenses() -> String {
    let all = include_str!("../../../assets/LIZENZEN.txt");
    match all.split_once(LICENSES_START).filter(|_| i18n::lang() == Lang::De) {
        Some((_, packages)) => include_str!("../../../assets/lizenzen-kopf-de.txt").trim_end().to_string() + packages,
        None => all.into(),
    }
}

/// Der englische Name steht dabei: gesucht wird der Punkt von jemandem, der die eingestellte Sprache nicht spricht.
fn language_label() -> &'static str {
    t("Sprache (Language)", "Language (Sprache)")
}

fn busy_text() -> &'static str {
    t(
        "LibreOffice wird gerade eingerichtet.\n\nBitte warten, bis der Vorgang abgeschlossen ist.",
        "LibreOffice is being set up.\n\nPlease wait until this has finished.",
    )
}

/// Zeichen und Farbe zum Stand, dazu der Text für Maus und Vorlesen.
fn mark(model: &Model, pal: &Palette) -> (Mark, egui::Color32, &'static str) {
    match model.action() {
        _ if model.error.is_some() => (Mark::Bad, pal.danger, t("Prüfung fehlgeschlagen", "Check failed")),
        _ if model.release.is_none() => (Mark::Off, pal.text_weak, t("Stand unbekannt", "Status unknown")),
        Action::None => (Mark::On, pal.ok, t("Aktuell", "Up to date")),
        Action::Install => (Mark::Off, pal.warn, t("Noch nicht installiert", "Not installed yet")),
        Action::Update => (Mark::Half, pal.danger, t("Update verfügbar", "Update available")),
        Action::Rearrange | Action::Help => (Mark::Half, pal.warn, t("Auswahl geändert", "Selection changed")),
        Action::StepBack => (Mark::Off, pal.text_weak, t("Neuer als angeboten", "Newer than offered")),
    }
}

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new(hwnd: isize, icon: egui::IconData, model: Model, settings: Settings, file: PathBuf, root: PathBuf, shot: Option<Shot>) -> App {
        let languages = language::named(LANGUAGES.iter().map(|l| l.to_string()).collect());
        App { model, parts: None, integrate: None, source: None, languages, stored: settings.clone(), settings, file, root, title_bar: TitleBar::new(hwnd, icon.clone()), hwnd, about: About::new(icon), show_about: false, open_menu: false, ask_scope: false, message: None, tiles: Tiles::default(), shot }
    }

    /// Einen Dialog nach Namen öffnen (`--dialog`, für Fotos).
    pub fn open(&mut self, ctx: &egui::Context, name: &str) {
        match name {
            "ueber" => self.show_about = true,
            "menue" => self.open_menu = true,
            "sprache" => {
                self.open_menu = true;
                menu::hold_open(ctx, language_label());
            }
            "umfang" | "sprachen" | "buecher" | "vorgaben" => {
                self.open_parts(self.model.installed.is_none());
                if let Some((d, _)) = &mut self.parts {
                    d.select(["umfang", "sprachen", "buecher", "vorgaben"].iter().position(|n| *n == name).unwrap_or(0));
                }
            }
            "einbinden" => self.integrate = Some(IntegrateDialog::new(&self.root, true)),
            "quelle" => self.source = Some(SourceDialog::new(None)),
            "beenden" => self.message = Some((Message::info(NAME, busy_text()).icon(Art::Warning), Then::Nothing)),
            _ => {}
        }
    }

    pub fn say(&mut self, text: String) {
        self.message = Some((Message::error(NAME, text), Then::Nothing));
    }

    /// Wurde der Ordner verschoben, zeigen Verknüpfungen und Dateitypen noch auf den alten.
    pub fn look_after_move(&mut self) {
        integrate::beside::follow(&self.root);
        if self.message.is_none() && self.model.installed.is_some() && integrate::state(&self.root).moved() {
            let text = t(
                "Verknüpfungen oder Dateitypen zeigen noch auf einen Ordner, den es nicht mehr gibt.\n\nAuf diesen Ordner umstellen?",
                "Shortcuts or file types still point to a folder that no longer exists.\n\nPoint them to this folder?",
            );
            self.message = Some((Message::ask(NAME, text), Then::Repair));
        }
    }

    fn open_parts(&mut self, first: bool) {
        self.parts = Some((PartsDialog::new(&self.model.wish, &self.model.language(), first, self.model.release.as_ref().map(|r| r.file.size)), first));
    }

    /// Der Knopf neben der Version.
    fn act(&mut self) {
        match self.model.action() {
            Action::None => {}
            Action::Install => self.open_parts(true),
            Action::Update | Action::Rearrange | Action::Help => self.model.run(),
            Action::StepBack => {
                let old = self.model.installed.as_ref().map(|i| i.version.clone()).unwrap_or_default();
                let new = self.model.release.as_ref().map(|r| r.version.clone()).unwrap_or_default();
                let text = tf(
                    "LibreOffice {} wird durch die ältere Version {} ersetzt.\n\nEin älteres LibreOffice versteht das Profil des neueren vielleicht nicht ganz. Das jetzige bleibt als Kopie im Ordner \"Profile {}\".\n\nZurückgehen?",
                    "LibreOffice {} is replaced by the older version {}.\n\nAn older LibreOffice may not fully understand the profile of the newer one. The current profile is kept as a copy in the folder \"Profile {}\".\n\nGo back?",
                    &[&old, &new, &old],
                );
                self.message = Some((Message::ask(NAME, text), Then::Run));
            }
        }
    }

    /// Ein schreibgeschützter Datenträger ist kein Fehler, dann bleibt es beim Aussehen ab Werk.
    fn save(&mut self) {
        if self.shot.is_none() && self.settings.save(&self.file, &self.stored).is_ok() {
            self.stored = self.settings.clone();
        }
    }

    fn modal_open(&self) -> bool {
        self.show_about || self.message.is_some() || self.parts.is_some() || self.integrate.is_some() || self.source.is_some() || !self.model.notices.is_empty()
    }

    fn menu(&mut self, ui: &mut Ui) {
        let before = self.settings.clone();
        let s = &mut self.settings;
        view::themes_menu(ui, &mut s.look);
        view::font_menu(ui, &mut s.font, &fonts::UI_FONTS);
        view::size_menu(ui, &mut s.size);
        menu::submenu(ui, Art::Language, language_label(), true, |ui| {
            for (lang, name) in [(Lang::De, "Deutsch"), (Lang::En, "English")] {
                let icon = (i18n::lang() == lang).then_some(Art::Check);
                if Item::new(icon, name).show(ui) {
                    s.language = Some(lang);
                }
            }
        });
        ui.separator();
        if Item::new(Some(Art::AppWindow), windows::title()).enabled(self.model.installed.is_some() && !self.model.busy).show(ui) {
            self.integrate = Some(IntegrateDialog::new(&self.root, false));
        }
        if Item::new(Some(Art::Globe), source::title()).enabled(!self.model.busy).show(ui) {
            self.source = Some(SourceDialog::new(self.model.wish.url.as_deref()));
        }
        ui.separator();
        if item(ui, Art::Info, t("Über Portaject", "About Portaject")) {
            self.show_about = true;
        }
        if self.settings != before {
            self.save();
        }
        if let Some(lang) = self.settings.language.filter(|_| self.settings.language != before.language) {
            i18n::set_lang(lang);
            self.model.refresh_status();
        }
    }

    // -- Inhalt

    fn version(&mut self, ui: &mut Ui) {
        let pal = theme::current(ui.ctx());
        frameject::ui::group_box(ui, "LibreOffice", |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                let (r, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                let (form, color, text) = mark(&self.model, &pal);
                paint_mark(ui.painter(), r.center(), 6.0, form, color);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
                resp.on_hover_text(text);
                let nothing = || "-".to_string();
                let have = self.model.installed.as_ref().map_or_else(nothing, |i| if i.version.is_empty() { t("unbekannt", "unknown").into() } else { i.version.clone() });
                let offer = self.model.release.as_ref().map_or_else(nothing, |r| r.version.clone());
                for (label, value) in [(t("installiert", "installed"), have), (t("verfügbar", "available"), offer)] {
                    ui.label(RichText::new(label).color(pal.text_weak));
                    ui.label(RichText::new(value).size(17.0));
                    ui.add_space(14.0);
                }
                if self.model.release.as_ref().is_some_and(|r| r.preview) {
                    ui.label(RichText::new(t("Vorabversion", "Preview")).color(pal.warn));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let action = self.model.action();
                    let version = self.model.release.as_ref().map(|r| r.version.as_str()).unwrap_or_default();
                    let (art, text) = match action {
                        Action::None if self.model.release.is_none() && self.model.installed.is_none() => (Art::Download, t("Installieren", "Install").into()),
                        Action::None if self.model.release.is_none() => (Art::Download, t("Aktualisieren", "Update").into()),
                        Action::None => (Art::Check, t("Aktuell", "Up to date").into()),
                        Action::Install => (Art::Download, t("Installieren", "Install").into()),
                        Action::Update => (Art::Download, t("Aktualisieren", "Update").into()),
                        Action::Rearrange => (Art::Download, t("Neu einrichten", "Set up again").into()),
                        Action::Help => (Art::Download, t("Hilfe laden", "Get help files").into()),
                        Action::StepBack => (Art::History, tf("Auf {} zurückgehen", "Go back to {}", &[version])),
                    };
                    if icon_button_sized(ui, art, &text, action != Action::None && !self.model.busy, vec2(150.0, 28.0)).clicked() {
                        self.act();
                    }
                });
            });
        });
    }

    fn choices(&mut self, ui: &mut Ui) {
        let mut wish = self.model.wish.clone();
        let free = !self.model.busy;
        frameject::ui::group_box(ui, t("Auswahl", "Selection"), |ui| {
            ui.set_width(ui.available_width());
            ui.add_enabled_ui(free, |ui| {
                egui::Grid::new("auswahl").num_columns(2).min_col_width(70.0).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label(t("Umfang", "Scope"));
                    ui.horizontal(|ui| {
                        let language = self.model.language();
                        let name = wish.dropped.as_preset(&language).map_or(t("Eigene Auswahl", "Custom selection"), |p| p.title());
                        let size = (wish.estimate(&language) / 1_000_000).to_string();
                        if icon_button_w(ui, Art::Tree, t("Ändern", "Change"), free, 90.0).clicked() {
                            self.open_parts(false);
                        }
                        ui.label(tf("{}, auf der Platte etwa {} MB", "{}, about {} MB on disk", &[name, &size]));
                    });
                    ui.end_row();
                    ui.label(t("Sprache", "Language"));
                    let mut chosen = wish.language.clone();
                    let mut all = vec![(None, tf("Wie Windows: {}", "Same as Windows: {}", &[&language::name(&self.model.windows_language())]))];
                    all.extend(self.languages.iter().map(|(c, n)| (Some(c.clone()), n.clone())));
                    if combo(ui, "sprache", 300.0, &mut chosen, &all) {
                        wish = self.model.in_language(chosen);
                    }
                    ui.end_row();
                    ui.label(t("Version", "Version"));
                    let mut tracks = vec![(Track::Newest, t("Immer die neueste", "Always the latest").to_string()), (Track::Preview, t("Auch Vorabversionen", "Preview versions too").into())];
                    let own = match &wish.track {
                        Track::Branch(b) if !self.model.branches.contains(b) => Some(b.clone()),
                        _ => None,
                    };
                    tracks.extend(self.model.branches.iter().cloned().chain(own).map(|b| (Track::Branch(b.clone()), tf("Bei {} bleiben", "Stay with {}", &[&b]))));
                    ui.horizontal(|ui| {
                        combo(ui, "version", 300.0, &mut wish.track, &tracks);
                        if wish.track == Track::Preview {
                            let text = t("Zum Testen gedacht, nicht für wichtige Arbeit.", "Meant for testing, not for important work.");
                            ui.add(egui::Label::new(RichText::new(text).color(theme::current(ui.ctx()).warn)).truncate()).on_hover_text(text);
                        }
                    });
                    ui.end_row();
                });
            });
        });
        self.model.set_wish(wish);
    }

    fn programs(&mut self, ui: &mut Ui) {
        // Abgewählte Programme fehlen ganz, vor der ersten Installation sind alle zu sehen
        let shown: Vec<Program> = Program::ALL.into_iter().filter(|p| self.model.installed.is_none() || self.model.present.contains(p)).collect();
        let gap = ui.spacing().item_spacing.x;
        let count = shown.len().max(1);
        let w = ((ui.available_width() - gap * (count - 1) as f32) / count as f32).floor();
        let wide = |n: usize| w * n as f32 + gap * (n - 1) as f32;
        ui.horizontal(|ui| {
            // Mittig über den anderen, bei gerader Anzahl so breit wie die beiden in der Mitte
            let own = wide(2 - count % 2);
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space((wide(count) - own) / 2.0);
            if self.tiles.wide(ui, "LibreOffice", self.model.installed.is_some() && !self.model.busy, own).clicked() {
                self.model.start(None);
            }
        });
        ui.horizontal(|ui| {
            for p in shown {
                let on = self.model.present.contains(&p) && !self.model.busy;
                if Tiles::tall(ui, p, on, w).clicked() {
                    self.model.start(Some(p));
                }
            }
        });
    }

    /// Statuszeile, Balken und Größe. Der Platz bleibt reserviert, damit nichts springt.
    fn status(&self, ui: &mut Ui) {
        let pal = theme::current(ui.ctx());
        ui.horizontal(|ui| {
            ui.set_height(18.0);
            // Erst die Größe rechts, dann der Text: der wird bei Bedarf gekürzt
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.model.detail.is_empty() {
                    ui.label(RichText::new(&self.model.detail).color(pal.text_weak));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(self.model.status.replace('\n', " ")).truncate()).on_hover_text(&self.model.status));
            });
        });
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
        if let Some(part) = self.model.progress {
            ui.painter().rect(r, 2.0, pal.input_bg, Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
            let mut done = r.shrink(1.0);
            done.set_width(done.width() * part.clamp(0.0, 1.0));
            ui.painter().rect_filled(done, 1.0, pal.accent);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, format!("{:.0} %", part * 100.0)));
        }
    }

    fn content(&mut self, ui: &mut Ui) {
        self.version(ui);
        ui.add_space(4.0);
        self.choices(ui);
        ui.add_space(8.0);
        self.programs(ui);
        ui.add_space(12.0);
        self.status(ui);
        // Knöpfe am unteren Rand
        ui.add_space((ui.available_height() - 24.0).max(4.0));
        ui.horizontal(|ui| {
            if icon_button(ui, Art::Refresh, t("Neu prüfen", "Check again"), !self.model.busy && !self.model.checking).clicked() {
                self.model.check();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let pal = theme::current(ui.ctx());
                ui.add(egui::Label::new(RichText::new(env!("CARGO_PKG_VERSION")).small().color(pal.text_weak)).selectable(false));
                ui.add_space(6.0);
                let path = self.root.display().to_string();
                ui.add(egui::Label::new(RichText::new(&path).color(pal.text_weak)).truncate().selectable(false)).on_hover_text(&path);
            });
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.show_about {
            let root = self.root.display().to_string();
            let facts = Facts {
                name: "Portaject".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                lines: vec![t("LibreOffice portabel starten und aktuell halten", "Start LibreOffice portably and keep it up to date").into(), t("Nicht von The Document Foundation", "Not made by The Document Foundation").into()],
                details: vec![tf("Ordner: {}", "Folder: {}", &[&root]), tf("Einstellungen: {}", "Settings: {}", &[&self.file.display().to_string()])],
                licenses: licenses(),
                ..Default::default()
            };
            self.about.show(ctx, &mut self.show_about, &facts, |ui| {
                ui.add_space(8.0);
                ui.label(t("Nach einer Idee von PorLibOfficeUpd (UndertakerBen) und Holgis Shrink-Skript aus dem Deskmodder-Forum.", "Based on an idea from PorLibOfficeUpd (UndertakerBen) and Holgi's shrink script from the Deskmodder forum."));
                ui.add_space(8.0);
                ui.label(RichText::new(tf("Ordner: {}", "Folder: {}", &[&root])).color(theme::current(ui.ctx()).text_weak));
            });
        }
        if let Some((mut parts, install)) = self.parts.take() {
            let mut open = true;
            let changed = parts.show(ctx, &mut open);
            if let Some(wish) = changed {
                self.model.set_wish(wish);
                if install {
                    self.model.run();
                }
            }
            if open {
                self.parts = Some((parts, install));
            }
        }
        // Nach der ersten Installation einmal anbieten
        if std::mem::take(&mut self.model.first_time) {
            self.integrate = Some(IntegrateDialog::new(&self.root, false));
        }
        if let Some(mut d) = self.integrate.take() {
            let mut open = true;
            d.show(ctx, &mut open);
            self.integrate = open.then_some(d);
        }
        if let Some(mut d) = self.source.take() {
            let mut open = true;
            if let Some(url) = d.show(ctx, &mut open) {
                self.model.set_wish(Wish { url, ..self.model.wish.clone() });
            }
            self.source = open.then_some(d);
        }
        if self.message.is_none() {
            if let Some(n) = self.model.notices.pop_front() {
                let m = Message::error(NAME, n.text);
                self.message = Some((if n.error { m } else { m.icon(Art::Warning) }, Then::Nothing));
            }
        }
        if let Some((message, then)) = self.message.take() {
            match message.show(ctx) {
                None => self.message = Some((message, then)),
                Some(Answer::Yes) if then == Then::Run => self.model.run(),
                Some(Answer::Yes) if then == Then::Repair => {
                    if let Err(e) = integrate::repair(&self.root) {
                        self.say(e.0);
                    }
                }
                Some(_) => {}
            }
        }
        dialog::block_behind(ctx);
    }
}

impl frameject::window::WindowApp for App {
    fn logic(&mut self, ctx: &egui::Context) {
        self.settings.look.follow_system(ctx);
        self.model.poll();
        if self.ask_scope && !self.model.checking {
            self.ask_scope = false;
            if self.model.action() == Action::Install {
                self.open_parts(true);
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            // Nicht mitten in einer Installation, außer Windows meldet sich ab
            if self.model.busy && self.shot.is_none() && !frameject::window::session_ending() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.message = Some((Message::info(NAME, busy_text()).icon(Art::Warning), Then::Nothing));
                return;
            }
            // Hier merken: bei `on_exit` ist das Fenster schon auf dem Weg nach draußen
            if let Some((p, _)) = placement::read(self.hwnd) {
                self.settings.place = Some(p);
                self.save();
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let pal = theme::current(&ctx);
        // Aus dem Feld nehmen, solange das Menü `self` braucht
        let mut bar = std::mem::take(&mut self.title_bar);
        let menu = |ui: &mut Ui| {
            let button = hamburger(ui, |ui| self.menu(ui));
            if std::mem::take(&mut self.open_menu) {
                egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&button));
            }
        };
        bar.show(ui, true, NAME, menu, |_| None);
        self.title_bar = bar;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(pal.bg).inner_margin(8.0)).show(ui, |ui| {
            ui.add_enabled_ui(!self.modal_open(), |ui| self.content(ui));
        });
        self.dialogs(&ctx);
        self.title_bar.publish(&ctx);
        if let Some(s) = &mut self.shot {
            s.tick(&ctx);
        }
    }

    fn on_exit(&mut self) {
        frameject::crash::exiting();
    }
}
