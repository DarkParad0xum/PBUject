//! Das Fenster: eine Zeile je Anwendung und Kanal, beim Einzel-Updater nur die seiner Anwendung.
//! Der Ablauf dahinter steht in `model.rs`.

use super::editor::{Change, Editor, Topic};
use super::format::shorten_path;
use super::model::{Model, Notice, Row};
use super::rows::{Action, Light};
use super::settings::Settings;
use crate::install::foreign_hint;
use crate::language;
use crate::sources::{Changes, Overrides};
use crate::spec::AppSpec;
use egui::{pos2, vec2, Align, Align2, Layout, Rect, RichText, Sense, Stroke, TextureHandle, Ui};
use frameject::about::{About, Facts};
use frameject::dialog::Message;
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

pub const NAME: &str = "PBUject";
const ROW_H: f32 = 30.0;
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
    title: String,
    /// Name in `PBUject.json` für den Fensterplatz
    window: &'static str,
    title_bar: TitleBar,
    hwnd: isize,
    about: About,
    show_about: bool,
    open_menu: bool,
    message: Option<Message>,
    /// Offenes Fenster "Downloadquellen" oder "Ordner"
    editor: Option<Editor>,
    /// Programmsymbole der Zeilen
    icons: Vec<TextureHandle>,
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
        "iron" => include_bytes!("../../assets/apps/iron.png"),
        "thunderbird" => include_bytes!("../../assets/apps/thunderbird.png"),
        "thunderbird-beta" => include_bytes!("../../assets/apps/thunderbird-beta.png"),
        "thunderbird-daily" => include_bytes!("../../assets/apps/thunderbird-daily.png"),
        "thunderbird-esr" => include_bytes!("../../assets/apps/thunderbird-esr.png"),
        "chromium" | "chromium-stable" => include_bytes!("../../assets/apps/chromium.png"),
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

/// Zeichen und Farbe zum Stand, dazu der Text für Maus und Vorlesen.
fn mark(light: Light, pal: &Palette) -> (Mark, egui::Color32, &'static str) {
    match light {
        Light::Unknown => (Mark::Off, pal.text_weak, t("Stand unbekannt oder neuer als angeboten", "Status unknown or newer than offered")),
        Light::Current => (Mark::On, pal.ok, t("Aktuell", "Up to date")),
        Light::Outdated => (Mark::Half, pal.danger, t("Update verfügbar", "Update available")),
        Light::Missing => (Mark::Off, pal.warn, t("Noch nicht installiert", "Not installed yet")),
        Light::Failed => (Mark::Bad, pal.danger, t("Prüfung fehlgeschlagen", "Check failed")),
        Light::Foreign => (Mark::Bad, pal.warn, t("Im Ordner liegt noch Ungoogled Chromium", "The folder still contains Ungoogled Chromium")),
    }
}

/// Der englische Name steht dabei: gesucht wird der Punkt von jemandem, der die eingestellte Sprache nicht spricht.
fn language_label() -> &'static str {
    t("Sprache (Language)", "Language (Sprache)")
}

fn action_art(row: &Row) -> Art {
    match row.view.light {
        Light::Current => Art::Check,
        Light::Missing => Art::Add,
        _ => Art::Download,
    }
}

/// Einzeiliger Text in `r`, gekürzt, falls er nicht passt.
fn line(ui: &Ui, r: Rect, align: Align2, text: &str, font: egui::FontId, color: egui::Color32) {
    ui.painter().with_clip_rect(r).text(align.pos_in_rect(&r), align, text, font, color);
}

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new(ctx: &egui::Context, hwnd: isize, icon: egui::IconData, model: Model, settings: Settings, file: PathBuf, root: PathBuf, shot: Option<Shot>) -> App {
        let (title, window) = match model.rows.first() {
            Some(row) if model.single => (row.spec.app_title.to_string(), row.spec.key),
            _ => (NAME.to_string(), "uebersicht"),
        };
        let icons = model
            .rows
            .iter()
            .map(|row| {
                let size = (18.0 * ctx.pixels_per_point()).round() as u32;
                let img = image::load_from_memory(app_icon(row.spec.key)).map(|i| i.to_rgba8()).unwrap_or_default();
                let img = image::imageops::resize(&img, size, size, image::imageops::FilterType::Lanczos3);
                ctx.load_texture(row.spec.key, egui::ColorImage::from_rgba_unmultiplied([size as usize; 2], img.as_raw()), egui::TextureOptions::LINEAR)
            })
            .collect();
        App {
            model,
            stored: settings.clone(),
            settings,
            file,
            root,
            title,
            window,
            title_bar: TitleBar::new(hwnd, icon.clone()),
            hwnd,
            about: About::new(icon),
            show_about: false,
            open_menu: false,
            message: None,
            editor: None,
            icons,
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
            "fehler" => self.model.notices.push_back(Notice { error: true, text: t("Opera:\n\nDie Prüfsumme der heruntergeladenen Datei stimmt nicht.", "Opera:\n\nThe checksum of the downloaded file does not match.").into() }),
            "beenden" => self.message = Some(Message::info(self.title.as_str(), busy_text()).icon(Art::Warning)),
            _ => {}
        }
    }

    pub fn say(&mut self, text: String) {
        self.message = Some(Message::error(self.title.as_str(), text));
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

    fn modal_open(&self) -> bool {
        self.show_about || self.editor.is_some() || self.message.is_some() || !self.model.notices.is_empty()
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
        ui.separator();
        if item(ui, Art::Info, t("Über PBUject", "About PBUject")) {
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

    fn overview(&mut self, ui: &mut Ui) {
        let pal = theme::current(ui.ctx());
        let (body, small) = (egui::TextStyle::Body.resolve(ui.style()), egui::FontId::proportional(11.5));
        let visible = self.model.visible();
        // Immer bis nach unten, dann steht die Statuszeile fest über den Knöpfen
        let rows_h = (ui.available_height() - BELOW_H - HEAD_H - 4.0).max(ROW_H);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEAD_H + rows_h + 4.0), Sense::hover());
        ui.painter().rect(area, 0.0, pal.tree_bg, Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
        // Platz für den Rollbalken nur, wenn er gebraucht wird
        let bar = if ROW_H * visible.len() as f32 > rows_h + 0.5 { 10.0 } else { 0.0 };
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
        egui::ScrollArea::vertical().id_salt("zeilen").auto_shrink([false, false]).show(&mut list_ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (n, &i) in visible.iter().enumerate() {
                let row = &self.model.rows[i];
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                if n > 0 {
                    ui.painter().hline(list.x_range(), r.top(), Stroke::new(1.0, pal.grid_line));
                }
                if n + 1 == visible.len() {
                    ui.painter().hline(list.x_range(), r.bottom(), Stroke::new(1.0, pal.grid_line));
                }
                if self.model.has_channels(i) {
                    let open = self.model.is_open(i);
                    let at = Rect::from_min_size(r.min, vec2(ARROW_W + 4.0, ROW_H));
                    let label = if open { tf("{}: Kanäle ausblenden", "{}: hide channels", &[row.spec.short_name]) } else { tf("{}: Kanäle anzeigen", "{}: show channels", &[row.spec.short_name]) };
                    let resp = ui.interact(at, ui.scope_id().with(("pfeil", i)), Sense::click()).on_hover_text(&label);
                    name_button(&resp, &label);
                    let color = if resp.hovered() || resp.has_focus() { pal.text } else { pal.text_weak };
                    let c = at.center();
                    let points = if open { [vec2(-4.0, -2.0), vec2(4.0, -2.0), vec2(0.0, 3.0)] } else { [vec2(-2.0, -4.0), vec2(3.0, 0.0), vec2(-2.0, 4.0)] };
                    ui.painter().add(egui::Shape::convex_polygon(points.map(|p| c + p).to_vec(), color, Stroke::NONE));
                    if resp.clicked() {
                        toggle = Some(i);
                    }
                }
                let shift = if row.parent.is_some() { ARROW_W } else { 0.0 };
                let left = r.left() + ARROW_W + shift;
                let (form, color, text) = mark(row.view.light, &pal);
                paint_mark(ui.painter(), pos2(left + 14.0, r.center().y), 5.0, form, color);
                if let Some(tex) = self.icons.get(i) {
                    let at = Rect::from_center_size(pos2(left + 35.0, r.center().y), vec2(18.0, 18.0));
                    ui.painter().image(tex.id(), at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
                }
                line(ui, Rect::from_x_y_ranges(x_name + shift..=x_installed - value_w + 12.0, r.y_range()), Align2::LEFT_CENTER, row.spec.short_name, body.clone(), pal.text);
                line(ui, Rect::from_x_y_ranges(x_installed - value_w..=x_installed, r.y_range()), Align2::RIGHT_CENTER, &row.installed, body.clone(), pal.text);
                let offer = if row.view.needs_update { pal.text } else { pal.text_weak };
                let available = if row.view.light == Light::Failed { t("Fehler", "Error") } else { &row.available };
                line(ui, Rect::from_x_y_ranges(x_installed..=x_available, r.y_range()), Align2::RIGHT_CENTER, available, body.clone(), offer);
                let info = ui.interact(Rect::from_x_y_ranges(r.left() + ARROW_W + 4.0..=x_start - 8.0, r.y_range()), ui.scope_id().with(("zeile", i)), Sense::hover());
                let text = row.error.as_ref().map_or(text.to_string(), |e| format!("{text}. {e}"));
                let spoken = tf("{}: {}, installiert {}, verfügbar {}", "{}: {}, installed {}, available {}", &[row.spec.app_name, text.trim_end_matches('.'), &row.installed, available]);
                info.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &spoken));
                info.on_hover_text(match row.view.light {
                    Light::Foreign => foreign_hint(row.spec),
                    _ if row.view.action == Action::SwitchLanguage => {
                        let name = |code: Option<&String>| code.map(|c| language::name(c)).unwrap_or_default();
                        tf("Installiert: {}\nGewünscht: {}", "Installed: {}\nWanted: {}", &[&name(row.lang.as_ref()), &name(row.release.as_ref().and_then(|r| r.lang.as_ref()))])
                    }
                    _ => format!("{}\n{text}", row.spec.heading),
                });

                let button = |ui: &mut Ui, x: f32, w: f32, art: Art, label: &str, on: bool| {
                    let at = Rect::from_min_size(pos2(x, r.center().y - 11.0), vec2(w, 22.0));
                    // Eigenes Kind, ein Bereich in `ui` rückte die nächste Zeile hoch
                    let mut ui = ui.new_child(egui::UiBuilder::new().id_salt((i, x as i32)).max_rect(at));
                    icon_button_w(&mut ui, art, label, on, w).clicked()
                };
                if button(ui, x_start, START_W, Art::Play, "Start", row.present && !self.model.busy) {
                    start = Some(i);
                }
                if button(ui, x_action, ACTION_W, action_art(row), row.view.action.text(), row.view.action_enabled && !self.model.busy) {
                    act = Some(i);
                }
            }
        });
        if let Some(i) = toggle {
            self.model.toggle(i);
            self.settings.open = self.model.open_keys();
            self.save();
        }
        if let Some(i) = start {
            self.model.start(i);
        }
        if let Some(i) = act {
            self.model.install_one(i);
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
            let what = single.map_or(t("Portable Browser starten und aktuell halten", "Start portable browsers and keep them up to date").into(), |n| tf("Hält {} in diesem Ordner aktuell", "Keeps {} in this folder up to date", &[n]));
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
            let change = editor.show(ctx, &mut open, &self.icons, &mut tree);
            self.settings.tree = tree.own;
            if tree.changed {
                self.save();
            }
            let applied = change.is_some();
            let saved = match change {
                Some(Change::Sources(new)) => self.save_sources(new),
                Some(Change::Folders(new)) => self.model.set_folders(&new),
                Some(Change::Languages(new)) => self.model.set_languages(&new),
                None => true,
            };
            if applied && saved {
                editor.saved();
            }
            // Nach einem Fehler offen lassen, sonst wären die Eingaben weg
            open |= !saved;
            if open {
                self.editor = Some(editor);
            }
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
    }
}
