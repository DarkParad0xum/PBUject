//! Das Fenster: eine Zeile je Anwendung und Kanal, beim Einzel-Updater nur die seiner Anwendung.
//! Der Ablauf dahinter steht in `model.rs`.

use super::editor::{Change, Editor, Topic};
use super::format::shorten_path;
use super::guest::{GuestRow, Program};
use super::integrate::{self, Icons, IntegrateDialog, Moved};
use super::model::{Line, Model, Notice, Row};
use super::rows::{Action, Light, RowView};
use super::settings::Settings;
use crate::install::foreign_hint;
use crate::language;
use crate::sources::{Changes, Overrides};
use crate::spec::AppSpec;
use egui::{pos2, vec2, Align, Align2, Layout, Rect, RichText, Sense, Stroke, TextureHandle, Ui};
use frameject::about::{About, Facts};
use frameject::dialog::{Answer, Message};
use frameject::i18n::{self, t, tf, Lang};
use frameject::look::Art;
use frameject::menu::{self, hamburger, item, Item};
use frameject::settings::TreeWidth;
use frameject::shot::Shot;
use frameject::theme::{self, Palette};
use frameject::titlebar::TitleBar;
use frameject::ui::{icon_button, icon_button_w, name_button, paint_mark, Mark};
use frameject::{dialog, fonts, placement, view};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub const NAME: &str = "Portaject";
const ROW_H: f32 = 30.0;
/// Überschrift einer Gruppe
const GROUP_H: f32 = 28.0;
/// Breite von "Start" und der Aktion rechts in der Zeile
const START_W: f32 = 74.0;
const ACTION_W: f32 = 136.0;
/// Pfeil links vor den Zeilen mit Kanälen, Kanäle stehen so weit eingerückt
const ARROW_W: f32 = 16.0;
/// Platz für "Ungoogled Chromium"
const NAME_W: f32 = 132.0;
/// Kopfzeile der Liste
const HEAD_H: f32 = 24.0;
/// Statuszeile, Balken und Knöpfe unter der Liste
const BELOW_H: f32 = 78.0;
/// Zeile mit einer neuen Ausgabe von Portaject
const NEWS_H: f32 = 34.0;
/// Ende des Vorspanns der Lizenzen, danach kommt die Liste der Pakete
const LICENSES_START: &str = "their texts follow below:";

pub struct App {
    pub model: Model,
    settings: Settings,
    /// Wie zuletzt gelesen oder geschrieben, siehe `Settings::save`
    stored: Settings,
    file: PathBuf,
    /// Ordner der exe
    root: PathBuf,
    /// Ihr Name beim Start, sie darf anders heißen als im Paket
    program: String,
    title: String,
    /// Name in `Portaject.json` für den Fensterplatz
    window: &'static str,
    title_bar: TitleBar,
    hwnd: isize,
    about: About,
    show_about: bool,
    open_menu: bool,
    message: Option<Message>,
    /// Offenes Fenster "Downloadquellen" oder "Ordner"
    editor: Option<Editor>,
    integrate: Option<IntegrateDialog>,
    /// Verknüpfungen, die nach einem Umzug des Ordners ins Leere zeigen: die Suche, dann die Frage
    searching: Option<Receiver<Moved>>,
    /// Meldet nur, was beim Umstellen schiefging
    repairing: Option<Receiver<String>>,
    moved: Option<(Message, Moved)>,
    /// Programmsymbole der Zeilen
    icons: Vec<TextureHandle>,
    guest_icons: Vec<TextureHandle>,
    own_icon: TextureHandle,
    /// Für Fotos vom Ende der Liste
    at_end: bool,
    shot: Option<Shot>,
}

fn app_icon(key: &str) -> &'static [u8] {
    match key {
        "brave" => include_bytes!("../../assets/apps/brave.png"),
        "brave-beta" => include_bytes!("../../assets/apps/brave-beta.png"),
        "brave-nightly" => include_bytes!("../../assets/apps/brave-nightly.png"),
        "chrome" => include_bytes!("../../assets/apps/chrome.png"),
        "chrome-beta" => include_bytes!("../../assets/apps/chrome-beta.png"),
        "chrome-dev" => include_bytes!("../../assets/apps/chrome-dev.png"),
        "chrome-canary" => include_bytes!("../../assets/apps/chrome-canary.png"),
        "edge" => include_bytes!("../../assets/apps/edge.png"),
        "edge-beta" => include_bytes!("../../assets/apps/edge-beta.png"),
        "edge-dev" => include_bytes!("../../assets/apps/edge-dev.png"),
        "edge-canary" => include_bytes!("../../assets/apps/edge-canary.png"),
        "opera" => include_bytes!("../../assets/apps/opera.png"),
        "opera-gx" => include_bytes!("../../assets/apps/opera-gx.png"),
        "opera-developer" => include_bytes!("../../assets/apps/opera-developer.png"),
        "firefox" => include_bytes!("../../assets/apps/firefox.png"),
        "firefox-beta" => include_bytes!("../../assets/apps/firefox-beta.png"),
        "firefox-devedition" => include_bytes!("../../assets/apps/firefox-devedition.png"),
        "firefox-nightly" => include_bytes!("../../assets/apps/firefox-nightly.png"),
        "firefox-esr" => include_bytes!("../../assets/apps/firefox-esr.png"),
        "librewolf" => include_bytes!("../../assets/apps/librewolf.png"),
        "vivaldi" => include_bytes!("../../assets/apps/vivaldi.png"),
        "vivaldi-snapshot" => include_bytes!("../../assets/apps/vivaldi-snapshot.png"),
        "waterfox" => include_bytes!("../../assets/apps/waterfox.png"),
        "zen" => include_bytes!("../../assets/apps/zen.png"),
        "floorp" => include_bytes!("../../assets/apps/floorp.png"),
        "floorp-daylight" => include_bytes!("../../assets/apps/floorp-daylight.png"),
        "zen-twilight" => include_bytes!("../../assets/apps/zen-twilight.png"),
        "iron" => include_bytes!("../../assets/apps/iron.png"),
        "thunderbird" => include_bytes!("../../assets/apps/thunderbird.png"),
        "thunderbird-beta" => include_bytes!("../../assets/apps/thunderbird-beta.png"),
        "thunderbird-daily" => include_bytes!("../../assets/apps/thunderbird-daily.png"),
        "thunderbird-esr" => include_bytes!("../../assets/apps/thunderbird-esr.png"),
        "chromium" | "chromium-stable" => include_bytes!("../../assets/apps/chromium.png"),
        "libreoffice" => include_bytes!("../../office/assets/libreoffice.png"),
        _ => &[],
    }
}

fn busy_text() -> &'static str {
    t(
        "Es läuft noch eine Installation.\n\nBitte warten, bis der Vorgang abgeschlossen ist. Ein Abbruch könnte eine unvollständige Installation hinterlassen.",
        "An installation is still running.\n\nPlease wait until it has finished. Interrupting it could leave an incomplete installation behind.",
    )
}

/// Der englische Vorspann steht schon in der Datei, der deutsche kommt an seine Stelle.
fn licenses() -> String {
    let all = include_str!("../../assets/LIZENZEN.txt");
    match all.split_once(LICENSES_START).filter(|_| i18n::lang() == Lang::De) {
        Some((_, packages)) => include_str!("../../assets/lizenzen-kopf-de.txt").trim_end().to_string() + packages,
        None => all.into(),
    }
}

fn program_name() -> String {
    let exe = std::env::current_exe().ok();
    exe.and_then(|e| Some(e.file_name()?.to_string_lossy().into_owned())).unwrap_or_else(|| "Portaject.exe".into())
}

/// Öffnet eine Seite im Standardbrowser.
fn open_page(url: &str) {
    let url = crate::sys::wide(url);
    // SAFETY: Text endet mit null, alles andere ist nicht nötig.
    unsafe { ShellExecuteW(std::ptr::null_mut(), std::ptr::null(), url.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
}

/// Zeichen und Farbe zum Stand.
fn mark(light: Light, pal: &Palette) -> (Mark, egui::Color32) {
    match light {
        Light::Unknown => (Mark::Off, pal.text_weak),
        Light::Current => (Mark::On, pal.ok),
        Light::Outdated => (Mark::Half, pal.danger),
        Light::Changed => (Mark::Half, pal.warn),
        Light::Missing => (Mark::Off, pal.warn),
        Light::Failed => (Mark::Bad, pal.danger),
        Light::Foreign => (Mark::Bad, pal.warn),
    }
}

/// Dasselbe für Maus und Vorlesen.
fn mark_text(light: Light) -> &'static str {
    match light {
        Light::Unknown => t("Stand unbekannt oder neuer als angeboten", "Status unknown or newer than offered"),
        Light::Current => t("Aktuell", "Up to date"),
        Light::Outdated => t("Update verfügbar", "Update available"),
        Light::Changed => t("Auswahl geändert", "Selection changed"),
        Light::Missing => t("Noch nicht installiert", "Not installed yet"),
        Light::Failed => t("Prüfung fehlgeschlagen", "Check failed"),
        Light::Foreign => t("Im Ordner liegt noch Ungoogled Chromium", "The folder still contains Ungoogled Chromium"),
    }
}

/// Der englische Name steht dabei: gesucht wird der Punkt von jemandem, der die eingestellte Sprache nicht spricht.
fn language_label() -> &'static str {
    t("Sprache (Language)", "Language (Sprache)")
}

fn action_art(view: RowView) -> Art {
    match (view.action, view.light) {
        (Action::SetUp, _) => Art::Gear,
        (Action::StepBack, _) => Art::History,
        (_, Light::Current) => Art::Check,
        (_, Light::Missing) => Art::Add,
        _ => Art::Download,
    }
}

/// Was in einer Zeile steht, gleich für Anwendungen, Gäste und deren Programme.
struct Cells {
    /// Zum Aufklappen: offen, Beschriftung
    arrow: Option<(bool, String)>,
    indent: bool,
    /// Stand und Text für Maus und Vorlesen. Einzelne Programme haben keinen eigenen.
    state: Option<(Light, String, String)>,
    icon: Option<egui::TextureId>,
    /// Statt `icon`, das Symbol wird gezeichnet
    program: Option<Program>,
    name: &'static str,
    installed: String,
    available: String,
    /// Das Angebot verdient Aufmerksamkeit
    news: bool,
    start: bool,
    action: Option<(Art, &'static str, bool)>,
}

impl Cells {
    /// Text für Maus und Vorlesen. `head` steht nur an der Maus darüber.
    fn state(light: Light, note: Option<&String>, name: &str, head: &str, installed: &str, available: &str) -> (Light, String, String) {
        let text = mark_text(light);
        let text = note.map_or(text.to_string(), |n| format!("{text}. {n}"));
        let spoken = tf("{}: {}, installiert {}, verfügbar {}", "{}: {}, installed {}, available {}", &[name, text.trim_end_matches('.'), installed, available]);
        (light, format!("{head}\n{text}"), spoken)
    }

    fn app(row: &Row, arrow: Option<bool>, icon: Option<egui::TextureId>, busy: bool) -> Cells {
        let available = if row.view.light == Light::Failed { t("Fehler", "Error").into() } else { row.available.clone() };
        let mut state = Cells::state(row.view.light, row.error.as_ref(), row.spec.app_name, row.spec.heading, &row.installed, &available);
        if row.view.light == Light::Foreign {
            state.1 = foreign_hint(row.spec);
        } else if row.view.action == Action::SwitchLanguage {
            let name = |code: Option<&String>| code.map(|c| language::name(c)).unwrap_or_default();
            state.1 = tf("Installiert: {}\nGewünscht: {}", "Installed: {}\nWanted: {}", &[&name(row.lang.as_ref()), &name(row.release.as_ref().and_then(|r| r.lang.as_ref()))]);
        }
        let name = row.spec.short_name;
        let arrow = arrow.map(|open| (open, if open { tf("{}: Kanäle ausblenden", "{}: hide channels", &[name]) } else { tf("{}: Kanäle anzeigen", "{}: show channels", &[name]) }));
        Cells {
            arrow,
            indent: row.parent.is_some(),
            state: Some(state),
            icon,
            program: None,
            name,
            installed: row.installed.clone(),
            available,
            news: row.view.needs_update,
            start: row.present && !busy,
            action: Some((action_art(row.view), row.view.action.text(), row.view.action_enabled && !busy)),
        }
    }

    fn guest(row: &GuestRow, open: bool, icon: Option<egui::TextureId>, busy: bool) -> Cells {
        let name = row.guest.name();
        let available = if row.view.light == Light::Failed { t("Fehler", "Error").into() } else { row.available.clone() };
        let arrow = (!row.stand.programs.is_empty()).then(|| (open, if open { tf("{}: Programme ausblenden", "{}: hide programs", &[name]) } else { tf("{}: Programme anzeigen", "{}: show programs", &[name]) }));
        Cells {
            arrow,
            indent: false,
            state: Some(Cells::state(row.view.light, row.note.as_ref(), name, name, &row.installed, &available)),
            icon,
            program: None,
            name,
            installed: row.installed.clone(),
            available,
            news: row.view.needs_update,
            start: row.present() && !busy,
            action: Some((action_art(row.view), row.view.action.text(), row.view.action_enabled && !row.window && !busy)),
        }
    }

    fn part(program: Program, busy: bool) -> Cells {
        Cells { arrow: None, indent: true, state: None, icon: None, program: Some(program), name: program.title(), installed: String::new(), available: String::new(), news: false, start: !busy, action: None }
    }
}

/// Symbol einer Anwendung in voller Größe.
pub fn image_of(key: &str) -> egui::IconData {
    let img = image::load_from_memory(app_icon(key)).map(|i| i.to_rgba8()).unwrap_or_default();
    egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() }
}

/// Einzeiliger Text in `r`, gekürzt, falls er nicht passt.
pub fn line(ui: &Ui, r: Rect, align: Align2, text: &str, font: egui::FontId, color: egui::Color32) {
    ui.painter().with_clip_rect(r).text(align.pos_in_rect(&r), align, text, font, color);
}

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new(ctx: &egui::Context, hwnd: isize, icon: egui::IconData, model: Model, settings: Settings, file: PathBuf, root: PathBuf, shot: Option<Shot>) -> App {
        let (title, window) = match model.rows.first() {
            Some(row) if model.single => (row.spec.app_title.to_string(), row.spec.key),
            _ => (NAME.to_string(), "uebersicht"),
        };
        let small = |key: &str, i: egui::IconData| {
            let size = (18.0 * ctx.pixels_per_point()).round() as u32;
            let img = image::RgbaImage::from_raw(i.width, i.height, i.rgba).unwrap_or_default();
            let img = image::imageops::resize(&img, size, size, image::imageops::FilterType::Lanczos3);
            ctx.load_texture(key, egui::ColorImage::from_rgba_unmultiplied([size as usize; 2], img.as_raw()), egui::TextureOptions::LINEAR)
        };
        let texture = |key: &str| small(key, image_of(key));
        let own_icon = small("portaject", icon.clone());
        let icons = model.rows.iter().map(|row| texture(row.spec.key)).collect();
        let guest_icons = model.guests.iter().map(|row| texture(row.guest.key())).collect();
        App {
            model,
            stored: settings.clone(),
            settings,
            file,
            root,
            program: program_name(),
            title,
            window,
            title_bar: TitleBar::new(hwnd, icon.clone()),
            hwnd,
            about: About::new(icon),
            show_about: false,
            open_menu: false,
            message: None,
            editor: None,
            integrate: None,
            searching: None,
            repairing: None,
            moved: None,
            icons,
            guest_icons,
            own_icon,
            at_end: false,
            shot,
        }
    }

    /// Einen Dialog nach Namen öffnen (`--dialog`, für Fotos).
    pub fn open(&mut self, ctx: &egui::Context, name: &str) {
        match name {
            "ueber" => self.show_about = true,
            "theme" | "groesse" => {
                self.open_menu = true;
                frameject::menu::hold_open(ctx, if name == "theme" { "Themes" } else { t("Schriftgröße", "Font size") });
            }
            "menue" => self.open_menu = true,
            "unten" => self.at_end = true,
            "sprache" => {
                self.open_menu = true;
                frameject::menu::hold_open(ctx, language_label());
            }
            "quellen" | "ordner" | "browsersprache" => {
                self.open_editor(match name {
                    "quellen" => Topic::Sources,
                    "ordner" => Topic::Folders,
                    _ => Topic::Languages,
                });
                if let Some(e) = &mut self.editor {
                    e.select(super::arg("--zeile").parse().unwrap_or(1));
                }
            }
            "einbinden" => self.integrate = Some(IntegrateDialog::new(&self.model, &self.root)),
            "fehler" => self.model.notices.push_back(Notice { error: true, text: t("Opera:\n\nDie Prüfsumme der heruntergeladenen Datei stimmt nicht.", "Opera:\n\nThe checksum of the downloaded file does not match.").into() }),
            "beenden" => self.message = Some(Message::info(self.title.as_str(), busy_text()).icon(Art::Warning)),
            _ => {}
        }
    }

    pub fn say(&mut self, text: String) {
        self.message = Some(Message::error(self.title.as_str(), text));
    }

    /// Wurde der Ordner verschoben, zeigen seine Verknüpfungen noch auf den alten.
    pub fn look_after_move(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let (moved, wake) = (Moved::new(&self.model, &self.root), ctx.clone());
        std::thread::spawn(move || {
            moved.remove_strays();
            moved.renew_ids();
            if moved.any() {
                let _ = tx.send(moved);
                wake.request_repaint();
            }
        });
        self.searching = Some(rx);
    }

    fn open_editor(&mut self, topic: Topic) {
        // Übersicht und Einzel-Updater teilen sich die Datei, der andere kann sie inzwischen geändert haben
        if self.shot.is_none() {
            self.model.set_overrides(Overrides::load(&self.file));
        }
        self.editor = Some(Editor::new(topic, &self.model));
    }

    /// Auf dem frischen Stand der Datei, sie gehört auch den anderen Fenstern. Erst speichern, dann
    /// übernehmen: was nicht in der Datei steht, gälte nur bis zum Schließen.
    fn save_sources(&mut self, changes: Vec<(&'static AppSpec, Changes)>) -> bool {
        let mut all = Overrides::load(&self.file);
        for (spec, c) in changes {
            all.set(spec, c);
        }
        let result = all.save(&self.file);
        match &result {
            Ok(()) => self.model.set_overrides(all),
            Err(e) => self.model.notices.push_back(Notice { error: true, text: tf("Die Downloadquellen konnten nicht gespeichert werden:\n\n{}", "The download sources could not be saved:\n\n{}", &[&e.to_string()]) }),
        }
        result.is_ok()
    }

    /// Ein schreibgeschützter Datenträger ist kein Fehler, dann bleibt es beim Aussehen ab Werk.
    fn save(&mut self) {
        if self.shot.is_none() && self.settings.save(&self.file, self.window, &self.stored).is_ok() {
            self.stored = self.settings.clone();
        }
    }

    /// Nach dem Austausch: erst Platz und Einstellungen, der neue Lauf liest sie gleich.
    fn restart(&mut self, ctx: &egui::Context) {
        if let Some((p, _)) = placement::read(self.hwnd) {
            self.settings.place = Some(p);
        }
        self.save();
        match std::process::Command::new(self.root.join(&self.program)).current_dir(&self.root).spawn() {
            Ok(_) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => self.say(tf("Portaject ist aktualisiert, ließ sich aber nicht neu starten:\n\n{}", "Portaject has been updated but could not be restarted:\n\n{}", &[&e.to_string()])),
        }
    }

    fn modal_open(&self) -> bool {
        self.show_about || self.editor.is_some() || self.integrate.is_some() || self.moved.is_some() || self.message.is_some() || !self.model.notices.is_empty()
    }

    // -- Menü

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
        let wait = self.model.busy.then_some(t("Erst die laufende Installation abwarten.", "Wait for the running installation first."));
        for topic in [Topic::Languages, Topic::Sources, Topic::Folders] {
            if Item::new(topic.art(), topic.title()).why(wait).show(ui) {
                self.open_editor(topic);
            }
        }
        if Item::new(Art::AppWindow, integrate::title()).why(wait).show(ui) {
            self.integrate = Some(IntegrateDialog::new(&self.model, &self.root));
        }
        ui.separator();
        if !self.model.single {
            let wait = wait.or(self.model.own_check.then_some(t("Die Suche läuft schon.", "Already checking.")));
            if Item::new(Art::Refresh, t("Nach neuem Portaject suchen", "Check for a new Portaject")).why(wait).show(ui) {
                self.model.check_own(true);
            }
            if Item::new(self.settings.updates.then_some(Art::Check), t("Beim Start nach neuem Portaject suchen", "Check for a new Portaject at startup")).stay().show(ui) {
                self.settings.updates = !self.settings.updates;
            }
        }
        if item(ui, Art::Info, t("Über Portaject", "About Portaject")) {
            self.show_about = true;
        }
        if self.settings != before {
            self.save();
        }
        // Erst speichern: Browser und Starter lesen die Wahl aus der Datei
        if let Some(lang) = self.settings.language.filter(|_| self.settings.language != before.language) {
            i18n::set_lang(lang);
            self.model.ui_language_changed();
        }
    }

    // -- Inhalt

    /// Hinweis auf eine neue Ausgabe von Portaject, über der Liste.
    fn news(&mut self, ui: &mut Ui) {
        let Some((info, writable)) = self.model.own_update.clone() else { return };
        let pal = theme::current(ui.ctx());
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), NEWS_H), Sense::hover());
        ui.painter().rect(area, 0.0, pal.select_weak, Stroke::new(1.0, pal.accent), egui::StrokeKind::Inside);
        ui.scope_builder(egui::UiBuilder::new().max_rect(area.shrink2(vec2(8.0, 4.0))).layout(Layout::right_to_left(Align::Center)), |ui| {
            let free = !self.model.busy;
            if writable {
                if icon_button(ui, Art::Download, t("Aktualisieren", "Update"), free).clicked() {
                    self.model.update_own(self.program.clone());
                }
            } else {
                let page = icon_button(ui, Art::Globe, t("Downloadseite", "Download page"), true);
                if page.on_hover_text(t("In diesem Ordner fehlen die Schreibrechte. Neues Paket laden und von Hand ersetzen.", "This folder is read-only. Download the new package and replace it by hand.")).clicked() {
                    open_page(&info.page());
                }
            }
            if writable && icon_button(ui, Art::Globe, t("Was ist neu", "What's new"), true).clicked() {
                open_page(&info.page());
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(tf("Portaject {} ist da", "Portaject {} is available", &[&info.version])).strong()).truncate().selectable(false));
            });
        });
        ui.add_space(6.0);
    }

    fn overview(&mut self, ui: &mut Ui) {
        let pal = theme::current(ui.ctx());
        let (body, small) = (egui::TextStyle::Body.resolve(ui.style()), egui::FontId::proportional(11.5));
        let lines = self.model.lines();
        // Immer bis nach unten, dann steht die Statuszeile fest über den Knöpfen
        let rows_h = (ui.available_height() - BELOW_H - HEAD_H - 4.0).max(ROW_H);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEAD_H + rows_h + 4.0), Sense::hover());
        ui.painter().rect(area, 0.0, pal.tree_bg, Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
        // Platz für den Rollbalken nur, wenn er gebraucht wird
        let groups = (0..lines.len()).filter(|&n| self.model.group_title(&lines, n).is_some()).count();
        let content = ROW_H * lines.len() as f32 + GROUP_H * groups as f32;
        let bar = if content > rows_h + 0.5 { 10.0 } else { 0.0 };
        // Spalten: Pfeil, Stand, Symbol, Name, installiert, verfügbar, Start, Aktion
        let right = area.right() - 6.0 - bar;
        let x_action = right - ACTION_W;
        let x_start = x_action - 6.0 - START_W;
        let x_name = area.left() + 52.0 + ARROW_W;
        let x_available = x_start - 14.0;
        let value_w = ((x_available - x_name - NAME_W) / 2.0).max(80.0);
        let x_installed = x_available - value_w;
        let head = Rect::from_min_size(area.min + vec2(1.0, 1.0), vec2(area.width() - 2.0, HEAD_H - 1.0));
        ui.painter().rect_filled(head, 0.0, pal.grid_header);
        ui.painter().hline(head.x_range(), head.bottom(), Stroke::new(1.0, pal.grid_line));
        line(ui, Rect::from_x_y_ranges(x_name..=x_installed - value_w, head.y_range()), Align2::LEFT_CENTER, t("Anwendung", "Application"), small.clone(), pal.text_weak);
        line(ui, Rect::from_x_y_ranges(x_installed - value_w..=x_installed, head.y_range()), Align2::RIGHT_CENTER, t("installiert", "installed"), small.clone(), pal.text_weak);
        line(ui, Rect::from_x_y_ranges(x_installed..=x_available, head.y_range()), Align2::RIGHT_CENTER, t("verfügbar", "available"), small, pal.text_weak);

        let (mut start, mut act, mut toggle) = (None, None, None);
        let list = Rect::from_min_max(pos2(head.left(), head.bottom() + 1.0), area.max - vec2(1.0, 1.0));
        let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list).layout(Layout::top_down(Align::Min)));
        let mut scroll = egui::ScrollArea::vertical().id_salt("zeilen").auto_shrink([false, false]);
        if self.at_end {
            scroll = scroll.vertical_scroll_offset((content - rows_h).max(0.0));
        }
        scroll.show(&mut list_ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (n, &which) in lines.iter().enumerate() {
                let cells = self.cells(which);
                if let Some(title) = self.model.group_title(&lines, n) {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), GROUP_H), Sense::hover());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, title));
                    ui.painter().rect_filled(Rect::from_x_y_ranges(list.x_range(), r.y_range()), 0.0, pal.grid_header);
                    ui.painter().hline(list.x_range(), r.top(), Stroke::new(1.0, pal.grid_line));
                    line(ui, r.with_min_x(r.left() + 8.0), Align2::LEFT_CENTER, title, theme::bold(body.size), pal.text);
                }
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                if n > 0 {
                    ui.painter().hline(list.x_range(), r.top(), Stroke::new(1.0, pal.grid_line));
                }
                if n + 1 == lines.len() {
                    ui.painter().hline(list.x_range(), r.bottom(), Stroke::new(1.0, pal.grid_line));
                }
                if let Some((open, label)) = &cells.arrow {
                    let at = Rect::from_min_size(r.min, vec2(ARROW_W + 4.0, ROW_H));
                    let resp = ui.interact(at, ui.scope_id().with(("pfeil", which)), Sense::click()).on_hover_text(label);
                    name_button(&resp, label);
                    let color = if resp.hovered() || resp.has_focus() { pal.text } else { pal.text_weak };
                    let c = at.center();
                    let points = if *open { [vec2(-4.0, -2.0), vec2(4.0, -2.0), vec2(0.0, 3.0)] } else { [vec2(-2.0, -4.0), vec2(3.0, 0.0), vec2(-2.0, 4.0)] };
                    ui.painter().add(egui::Shape::convex_polygon(points.map(|p| c + p).to_vec(), color, Stroke::NONE));
                    if resp.clicked() {
                        toggle = Some(which);
                    }
                }
                let shift = if cells.indent { ARROW_W } else { 0.0 };
                let left = r.left() + ARROW_W + shift;
                let at = Rect::from_center_size(pos2(left + 35.0, r.center().y), vec2(18.0, 18.0));
                if let Some(program) = cells.program {
                    office::ui::tiles::draw(ui.painter(), program, at, None);
                }
                if let Some(icon) = cells.icon {
                    ui.painter().image(icon, at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
                }
                line(ui, Rect::from_x_y_ranges(x_name + shift..=x_installed - value_w + 12.0, r.y_range()), Align2::LEFT_CENTER, cells.name, body.clone(), pal.text);
                line(ui, Rect::from_x_y_ranges(x_installed - value_w..=x_installed, r.y_range()), Align2::RIGHT_CENTER, &cells.installed, body.clone(), pal.text);
                let offer = if cells.news { pal.text } else { pal.text_weak };
                line(ui, Rect::from_x_y_ranges(x_installed..=x_available, r.y_range()), Align2::RIGHT_CENTER, &cells.available, body.clone(), offer);
                let info = ui.interact(Rect::from_x_y_ranges(r.left() + ARROW_W + 4.0..=x_start - 8.0, r.y_range()), ui.scope_id().with(("zeile", which)), Sense::hover());
                let spoken = cells.state.as_ref().map_or(cells.name, |(_, _, spoken)| spoken);
                info.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, spoken));
                if let Some((light, hover, _)) = &cells.state {
                    let (form, color) = mark(*light, &pal);
                    paint_mark(ui.painter(), pos2(left + 14.0, r.center().y), 5.0, form, color);
                    info.on_hover_text(hover);
                }

                let button = |ui: &mut Ui, x: f32, w: f32, art: Art, label: &str, on: bool| {
                    let at = Rect::from_min_size(pos2(x, r.center().y - 11.0), vec2(w, 22.0));
                    // Eigenes Kind, ein Bereich in `ui` rückte die nächste Zeile hoch
                    let mut ui = ui.new_child(egui::UiBuilder::new().id_salt((which, x as i32)).max_rect(at));
                    icon_button_w(&mut ui, art, label, on, w).clicked()
                };
                if button(ui, x_start, START_W, Art::Play, "Start", cells.start) {
                    start = Some(which);
                }
                if let Some((art, label, on)) = cells.action {
                    if button(ui, x_action, ACTION_W, art, label, on) {
                        act = Some(which);
                    }
                }
            }
        });
        if let Some(which) = toggle {
            self.model.toggle(which);
            self.settings.open = self.model.open_keys();
            self.save();
        }
        match start {
            Some(Line::App(i)) => self.model.start(i),
            Some(Line::Guest(g)) => self.model.start_guest(g, None),
            Some(Line::Part(g, p)) => self.model.start_guest(g, Some(p)),
            None => {}
        }
        match act {
            Some(Line::App(i)) => self.model.install_one(i),
            Some(Line::Guest(g)) => self.model.guest_action(g),
            Some(Line::Part(..)) | None => {}
        }
    }

    fn cells(&self, which: Line) -> Cells {
        let (m, busy) = (&self.model, self.model.busy);
        match which {
            Line::App(i) => Cells::app(&m.rows[i], m.has_channels(i).then(|| m.is_open(i)), self.icons.get(i).map(|t| t.id()), busy),
            Line::Guest(g) => Cells::guest(&m.guests[g], m.is_guest_open(g), self.guest_icons.get(g).map(|t| t.id()), busy),
            Line::Part(_, p) => Cells::part(p, busy),
        }
    }

    /// Statuszeile, Balken und Größe. Der Platz bleibt reserviert, damit nichts springt.
    fn status(&self, ui: &mut Ui) {
        let pal = theme::current(ui.ctx());
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.set_height(18.0);
            // Erst die Größe rechts, dann der Text: der wird bei Bedarf gekürzt
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.model.detail.is_empty() {
                    ui.label(RichText::new(&self.model.detail).color(pal.text_weak));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(self.model.status.replace('\n', " ")).truncate()));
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

    fn buttons(&mut self, ui: &mut Ui) {
        let pal = theme::current(ui.ctx());
        let free = !self.model.busy;
        ui.horizontal(|ui| {
            if icon_button(ui, Art::Refresh, t("Neu prüfen", "Check again"), free).clicked() {
                self.model.check();
            }
            let several = !self.model.single || self.model.has_channels(0);
            if several && icon_button(ui, Art::Download, t("Alle aktualisieren", "Update all"), free && self.model.pending() > 0).clicked() {
                self.model.update_all();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(env!("CARGO_PKG_VERSION")).small().color(pal.text_weak)).selectable(false));
                if !self.model.single {
                    let path = self.root.to_string_lossy();
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(RichText::new(shorten_path(&path)).color(pal.text_weak)).truncate().selectable(false)).on_hover_text(path.as_ref());
                }
            });
        });
    }

    // -- Dialoge

    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.show_about {
            let single = self.model.rows.first().filter(|_| self.model.single).map(|r| r.spec.app_name);
            let what = single.map_or(t("Portable Programme starten und aktuell halten", "Start portable applications and keep them up to date").into(), |n| tf("Hält {} in diesem Ordner aktuell", "Keeps {} in this folder up to date", &[n]));
            let facts = Facts {
                name: NAME.into(),
                version: env!("CARGO_PKG_VERSION").into(),
                lines: vec![what],
                details: vec![tf("Ordner: {}", "Folder: {}", &[&self.root.display().to_string()]), tf("Einstellungen: {}", "Settings: {}", &[&self.file.display().to_string()])],
                licenses: licenses(),
                ..Default::default()
            };
            let status = self.model.status.clone();
            let root = self.root.display().to_string();
            self.about.show(ctx, &mut self.show_about, &facts, |ui| {
                ui.add_space(8.0);
                ui.label(status);
                ui.add_space(8.0);
                ui.label(RichText::new(tf("Ordner: {}", "Folder: {}", &[&root])).color(theme::current(ui.ctx()).text_weak));
            });
        }
        if let Some(mut editor) = self.editor.take() {
            let mut open = true;
            let mut tree = TreeWidth::saved(self.settings.tree);
            let change = editor.show(ctx, &mut open, &self.icons, self.guest_icons.first(), &mut tree);
            self.settings.tree = tree.own;
            if tree.changed {
                self.save();
            }
            let applied = change.is_some();
            let saved = match change {
                Some(Change::Sources(new, office)) => (new.is_empty() || self.save_sources(new)) && office.is_none_or(|url| self.model.set_guest_url(url)),
                Some(Change::Folders(mains, new)) => {
                    // Erst die Hauptordner, die übrigen Angaben stehen darin
                    let saved = self.model.set_mains(&mains) && self.model.set_folders(&new);
                    self.look_after_move(ctx);
                    saved
                }
                Some(Change::Languages(new)) => self.model.set_languages(&new),
                None => true,
            };
            if applied && saved {
                editor.saved();
            } else if applied {
                editor.partly_saved(&self.model);
            }
            // Nach einem Fehler offen lassen, sonst wären die Eingaben weg
            open |= !saved;
            if open {
                self.editor = Some(editor);
            }
        }
        if let Some(mut d) = self.integrate.take() {
            let mut open = true;
            d.show(ctx, &mut open, &self.model, &Icons { own: &self.own_icon, apps: &self.icons });
            if open {
                self.integrate = Some(d);
            }
        }
        if let Some(moved) = self.searching.as_ref().and_then(|s| s.try_recv().ok()) {
            let text = t(
                "Verknüpfungen oder Dateitypen zeigen noch auf einen Ordner, den es nicht mehr gibt.\n\nAuf diesen Ordner umstellen?",
                "Shortcuts or file types still point to a folder that no longer exists.\n\nPoint them to this folder?",
            );
            self.moved = Some((Message::ask(self.title.as_str(), text), moved));
        }
        if let Some(text) = self.repairing.as_ref().and_then(|r| r.try_recv().ok()) {
            self.say(text);
        }
        if let Some((message, moved)) = self.moved.take_if(|_| self.message.is_none()) {
            match message.show(ctx) {
                None => self.moved = Some((message, moved)),
                Some(Answer::Yes) => {
                    let ((tx, rx), wake) = (channel(), ctx.clone());
                    std::thread::spawn(move || {
                        if let Err(e) = moved.repair() {
                            let _ = tx.send(e.0);
                            wake.request_repaint();
                        }
                    });
                    self.repairing = Some(rx);
                }
                Some(Answer::No) => {}
            }
        }
        if self.message.is_none() {
            self.message = self.model.told.take().map(|text| Message::info(self.title.as_str(), text));
        }
        if self.message.is_none() {
            if let Some(n) = self.model.notices.pop_front() {
                let m = Message::error(self.title.as_str(), n.text);
                self.message = Some(if n.error { m } else { m.icon(Art::Warning) });
            }
        }
        if self.message.as_ref().is_some_and(|m| m.show(ctx).is_some()) {
            self.message = None;
        }
        dialog::block_behind(ctx);
    }
}

impl frameject::window::WindowApp for App {
    fn logic(&mut self, ctx: &egui::Context) {
        self.settings.look.follow_system(ctx);
        self.model.poll();
        if std::mem::take(&mut self.model.restart) {
            self.restart(ctx);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            // Nicht mitten in einer Installation, außer Windows meldet sich ab
            if self.model.busy && self.shot.is_none() && !frameject::window::session_ending() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.message = Some(Message::info(self.title.as_str(), busy_text()).icon(Art::Warning));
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
        let title = self.title.clone();
        let menu = |ui: &mut Ui| {
            let button = hamburger(ui, |ui| self.menu(ui));
            if std::mem::take(&mut self.open_menu) {
                egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&button));
            }
        };
        bar.show(ui, true, &title, menu, |_| None);
        self.title_bar = bar;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(pal.bg).inner_margin(8.0)).show(ui, |ui| {
            ui.add_enabled_ui(!self.modal_open(), |ui| {
                self.news(ui);
                self.overview(ui);
                self.status(ui);
                // Knöpfe am unteren Rand
                ui.add_space((ui.available_height() - 24.0).max(4.0));
                self.buttons(ui);
            });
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

#[cfg(test)]
mod tests {
    #[test]
    fn every_row_has_an_icon() {
        for spec in crate::apps::all() {
            assert!(image::load_from_memory(super::app_icon(spec.key)).is_ok(), "{}", spec.key);
        }
        for key in crate::ui::guest::KEYS {
            assert!(image::load_from_memory(super::app_icon(key)).is_ok(), "{key}");
        }
    }
}
