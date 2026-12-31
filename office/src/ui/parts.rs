//! Fenster "Umfang": was von LibreOffice auf die Platte kommt und womit es startet. Haken gesetzt heißt, es bleibt.

use crate::config::Wish;
use crate::defaults::Appearance;
use crate::language;
use crate::parts::{dictionary_size, language_size, part_size, Dropped, Part, Preset, DICTIONARIES, ENGLISH, LANGUAGES};
use egui::{pos2, vec2, Align, Layout, Rect, RichText, Sense, Ui};
use frameject::dialog::{self, Answer, Message};
use frameject::i18n::{t, tf};
use frameject::look::Art;
use frameject::settings::{self as frame, Page};
use frameject::theme;
use frameject::ui::{combo, icon_button};

const PRESETS_H: f32 = 24.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Topic {
    Parts,
    Languages,
    Dictionaries,
    Defaults,
}

const TOPICS: [Topic; 4] = [Topic::Parts, Topic::Languages, Topic::Dictionaries, Topic::Defaults];

impl Topic {
    fn title(self) -> &'static str {
        match self {
            Topic::Parts => t("Bestandteile", "Components"),
            Topic::Languages => t("Sprachen", "Languages"),
            Topic::Dictionaries => t("Wörterbücher", "Dictionaries"),
            Topic::Defaults => t("Voreinstellungen", "Default settings"),
        }
    }

    fn icon(self) -> &'static Art {
        match self {
            Topic::Parts => &Art::Tree,
            Topic::Languages => &Art::Language,
            Topic::Dictionaries => &Art::Edit,
            Topic::Defaults => &Art::Gear,
        }
    }
}

pub struct PartsDialog {
    wish: Wish,
    /// Sprache, in der LibreOffice laufen soll
    language: String,
    /// Vor der ersten Installation: der Knopf installiert
    first: bool,
    page: usize,
    search: String,
    /// Code und Name, nach dem Namen sortiert
    languages: Vec<(String, String)>,
    dictionaries: Vec<(String, String)>,
    ask_math: Option<Message>,
    /// Größe des Installationspakets, ohne Netz unbekannt
    package: Option<u64>,
}

fn megabytes(bytes: u64) -> String {
    match bytes / 100_000 {
        n if n < 10 => format!("0,{n} MB").replace(',', t(",", ".")),
        n => format!("{} MB", n.div_ceil(10)),
    }
}

/// Haken mit Name, rechts die Größe. Gesperrt mit Grund.
fn check_row(ui: &mut Ui, on: &mut bool, text: &str, size: u64, locked: Option<&str>) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let resp = ui.add_enabled(locked.is_none(), egui::Checkbox::new(on, text));
        changed = resp.changed();
        frameject::ui::why(resp, locked);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(megabytes(size)).color(theme::current(ui.ctx()).text_weak)));
    });
    changed
}

/// Erklärung unter einem Haken.
fn explain(ui: &mut Ui, text: &str, danger: bool) {
    let pal = theme::current(ui.ctx());
    ui.horizontal(|ui| {
        // Sonst stünden einzeilige Erklärungen in einer Zeile so hoch wie ein Knopf
        ui.spacing_mut().interact_size.y = 0.0;
        ui.add_space(22.0);
        ui.add(egui::Label::new(RichText::new(text).small().color(if danger { pal.danger } else { pal.text_weak })).wrap());
    });
}

impl PartsDialog {
    pub fn new(wish: &Wish, language: &str, first: bool, package: Option<u64>) -> PartsDialog {
        let named = |l: &[&str]| language::named(l.iter().map(|s| s.to_string()).collect());
        PartsDialog { wish: wish.clone(), language: language.into(), first, page: 0, search: String::new(), languages: named(LANGUAGES), dictionaries: named(DICTIONARIES), ask_math: None, package }
    }

    pub fn select(&mut self, page: usize) {
        self.page = page.min(TOPICS.len() - 1);
    }

    fn preset(&self) -> Option<Preset> {
        self.wish.dropped.as_preset(&self.language)
    }

    fn set_preset(&mut self, p: Preset) {
        self.wish.dropped = Dropped::preset(p, &self.language);
    }

    fn set_part(&mut self, p: Part, keep: bool) {
        if keep {
            self.wish.dropped.parts.remove(&p);
        } else if p == Part::Math {
            self.ask_math = Some(Message::ask(p.title(), t("Dokumente mit Formeln verlieren diese beim Speichern, auch fremde Word-Dateien.\n\nMath trotzdem weglassen?", "Documents with formulas lose them when saved, including Word files from others.\n\nLeave out Math anyway?")).icon(Art::Warning));
        } else {
            self.wish.dropped.parts.insert(p);
        }
    }

    /// Alle oder keine, die gesperrten Sprachen bleiben.
    fn set_all(&mut self, topic: Topic, keep: bool) {
        let all = |l: &[&str]| if keep { Default::default() } else { l.iter().map(|s| s.to_string()).collect() };
        match topic {
            Topic::Languages => {
                self.wish.dropped.ui = all(LANGUAGES);
                // So wie in den Vorgaben, sonst hieße dieselbe Auswahl "Eigene Auswahl"
                self.wish.dropped.ui.retain(|l| *l != self.language && l != ENGLISH);
            }
            _ => self.wish.dropped.dicts = all(DICTIONARIES),
        }
    }

    pub fn size_mb(&self) -> u64 {
        (self.wish.estimate(&self.language) + self.package.filter(|_| self.wish.keep_package).unwrap_or(0)) / 1_000_000
    }

    /// `Some`: übernommen.
    pub fn show(&mut self, ctx: &egui::Context, open: &mut bool) -> Option<Wish> {
        let screen = ctx.content_rect().size();
        let size = vec2((screen.x - 32.0).clamp(420.0, 860.0), (screen.y - 116.0).clamp(240.0, 620.0));
        let title = t("Umfang", "Scope");
        let window = egui::Window::new(title).id(egui::Id::unique("umfang")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0));
        let mut done = None;
        dialog::titled(ctx, window, Art::Tree, title, Some(open), |ui| done = self.content(ui, size));
        if let Some(answer) = self.ask_math.as_ref().and_then(|m| m.show(ctx)) {
            self.ask_math = None;
            if answer == Answer::Yes {
                self.wish.dropped.parts.insert(Part::Math);
            }
        }
        let ok = done?;
        *open = false;
        ok.then(|| self.wish.clone())
    }

    /// `Some(true)`: übernehmen, `Some(false)`: abbrechen
    fn content(&mut self, ui: &mut Ui, size: egui::Vec2) -> Option<bool> {
        let (all, _) = ui.allocate_exact_size(size, Sense::hover());
        let top = Rect::from_min_size(all.min, vec2(all.width(), PRESETS_H));
        let row = Rect::from_min_max(pos2(all.left(), all.bottom() - frame::BUTTON_H), all.max);
        let body = Rect::from_min_max(pos2(all.left(), top.bottom() + frame::GAP), pos2(all.right(), row.top() - frame::GAP));
        self.presets(ui, top);
        let titles = TOPICS.map(|p| Page { title: p.title(), icon: p.icon(), child: false });
        let (tree, page) = frame::split(ui, body, 170.0, &mut Default::default());
        frame::tree(ui, tree, |ui| {
            for (i, p) in titles.iter().enumerate() {
                let line = frame::TreeRow { title: p.title, icon: p.icon, indent: 0.0, selected: i == self.page, open: None };
                if frame::tree_row(ui, &line).0.clicked() {
                    self.page = i;
                    self.search.clear();
                }
            }
        });
        let topic = TOPICS[self.page];
        frame::page_frame(ui, page, topic.title(), self.page, |ui| match topic {
            Topic::Parts => self.parts_page(ui),
            Topic::Languages | Topic::Dictionaries => self.list_page(ui, topic),
            Topic::Defaults => self.defaults_page(ui),
        });
        let main = if self.first { (&Art::Download, t("Installieren", "Install"), true) } else { (&Art::Check, "OK", true) };
        let total = tf("Auf der Platte etwa {} MB", "About {} MB on disk", &[&self.size_mb().to_string()]);
        let answers = frame::buttons(ui, row, &[main, (&Art::Cancel, t("Abbrechen", "Cancel"), true)], |ui| {
            let size = self.package.map(|n| format!(" ({} MB)", n / 1_000_000)).unwrap_or_default();
            let text = tf("Installationsdatei behalten{}", "Keep installation file{}", &[&size]);
            ui.checkbox(&mut self.wish.keep_package, text).on_hover_text(t("Solange die Version gleich bleibt, braucht eine andere Auswahl dann keinen Download.", "As long as the version stays the same, a different selection then needs no download."));
            ui.add_space(12.0);
            ui.label(total);
        });
        answers.iter().position(|r| r.clicked()).map(|i| i == 0)
    }

    fn presets(&mut self, ui: &mut Ui, r: Rect) {
        let current = self.preset();
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(Layout::left_to_right(Align::Center)));
        for p in Preset::ALL {
            if icon_button(&mut ui, (current == Some(p)).then_some(Art::Check), p.title(), true).clicked() {
                self.set_preset(p);
            }
        }
        ui.add_space(6.0);
        let text = match current {
            Some(Preset::Full) => t("Das LibreOffice des Herstellers, es fehlt nichts.", "LibreOffice as its maker ships it, nothing is missing."),
            Some(Preset::Reduced) => t("Nur eine Sprache und Englisch, ohne Symbolsätze und Beiwerk.", "One language and English only, no icon sets or extras."),
            Some(Preset::Minimal) => t("Das Nötigste für Texte, Tabellen und Präsentationen.", "The essentials for documents, spreadsheets and presentations."),
            None => t("Eigene Auswahl", "Custom selection"),
        };
        ui.add(egui::Label::new(RichText::new(text).color(theme::current(ui.ctx()).text_weak)).truncate());
    }

    fn parts_page(&mut self, ui: &mut Ui) {
        ui.label(t("Ohne Haken fehlt, was darunter steht.", "Without a tick, what is described below is missing."));
        let help_size = Wish { offline_help: true, ..self.wish.clone() }.help_size();
        check_row(ui, &mut self.wish.offline_help, t("Offline-Hilfe", "Offline help"), help_size, None);
        explain(ui, t("Die Hilfe von LibreOffice auf der Platte, in der gewählten Sprache. Sonst öffnet F1 sie im Netz.", "The help of LibreOffice on disk, in the chosen language. Otherwise F1 opens it online."), false);
        for p in Part::ALL {
            let mut keep = !self.wish.dropped.parts.contains(&p);
            if check_row(ui, &mut keep, p.title(), part_size(p), None) {
                self.set_part(p, keep);
            }
            explain(ui, p.missing(), p == Part::Math);
        }
    }

    fn list_page(&mut self, ui: &mut Ui, topic: Topic) {
        let mut set = None;
        ui.horizontal(|ui| {
            let search = ui.available_width() - 190.0;
            ui.allocate_ui(vec2(search, frame::FIELD_H), |ui| frame::search_field(ui, &mut self.search));
            if icon_button(ui, Art::Check, t("Alle", "All"), true).clicked() {
                set = Some(true);
            }
            if icon_button(ui, Art::Cancel, t("Keine", "None"), true).clicked() {
                set = Some(false);
            }
        });
        if let Some(keep) = set {
            self.set_all(topic, keep);
        }
        let query = self.search.trim().to_lowercase();
        let languages = topic == Topic::Languages;
        let (list, dropped) = if languages { (&self.languages, &mut self.wish.dropped.ui) } else { (&self.dictionaries, &mut self.wish.dropped.dicts) };
        let mut any = false;
        for (code, name) in list.iter().filter(|(_, n)| n.to_lowercase().contains(&query)) {
            any = true;
            let locked = match code.as_str() {
                _ if !languages => None,
                ENGLISH => Some(t("Englisch steckt im Programm und lässt sich nicht abwählen.", "English is part of the program and cannot be left out.")),
                c if c == self.language => Some(t("In dieser Sprache läuft LibreOffice.", "LibreOffice runs in this language.")),
                _ => None,
            };
            let mut keep = locked.is_some() || !dropped.contains(code);
            let size = if languages { language_size(code) } else { dictionary_size(code) };
            if check_row(ui, &mut keep, name, size, locked) {
                if keep {
                    dropped.remove(code);
                } else {
                    dropped.insert(code.clone());
                }
            }
        }
        if !any {
            frame::nothing_found(ui);
        }
    }

    fn defaults_page(&mut self, ui: &mut Ui) {
        ui.add(egui::Label::new(t("Was du später in LibreOffice selbst einstellst, geht vor.", "Whatever you set in LibreOffice later takes precedence.")).wrap());
        let d = &mut self.wish.defaults;
        frame::section(ui, t("Meldungen", "Messages"));
        ui.label(t("Ohne Haken ist es abgeschaltet.", "Without a tick it is turned off."));
        for (off, text) in [
            (&mut d.no_update_check, t("Updateprüfung von LibreOffice, unnötig, das macht Portaject", "LibreOffice update check, not needed, Portaject does that")),
            (&mut d.no_welcome, t("Willkommensfenster beim ersten Start", "Welcome window at first start")),
            (&mut d.no_tips, t("Tipp des Tages", "Tip of the day")),
            (&mut d.no_donate, t("Hinweise auf Spenden und Mitarbeit", "Notes about donating and getting involved")),
            (&mut d.no_crash_report, t("Absturzberichte", "Crash reports")),
            (&mut d.no_alien_warning, t("Rückfrage beim Speichern in Formaten von Word und Excel", "Question when saving in Word and Excel formats")),
            (&mut d.no_splash, t("Startbild", "Splash screen")),
        ] {
            // Gemerkt wird, was aus ist. Ein Haken heißt wie auf den anderen Seiten: ist da.
            let mut on = !*off;
            if ui.checkbox(&mut on, text).changed() {
                *off = !on;
            }
        }
        frame::section(ui, t("Aussehen", "Appearance"));
        egui::Grid::new("aussehen").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label(t("Farben", "Colors"));
            combo(ui, "farben", 170.0, &mut d.appearance, &[(Appearance::Windows, t("Wie Windows", "Same as Windows").into()), (Appearance::Light, t("Hell", "Light").into()), (Appearance::Dark, t("Dunkel", "Dark").into())]);
            ui.end_row();
            ui.label(t("Zoom in Writer", "Zoom in Writer"));
            let mut zooms = vec![(None, t("Unverändert", "Unchanged").to_string())];
            let own = d.zoom.filter(|z| ![90, 100, 110, 120, 140, 160, 200].contains(z));
            zooms.extend([90, 100, 110, 120, 140, 160, 200].into_iter().chain(own).map(|z| (Some(z), format!("{z} %"))));
            combo(ui, "zoom", 170.0, &mut d.zoom, &zooms);
            ui.end_row();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unveraendert_kommt_dasselbe_zurueck() {
        let wish = Wish::default();
        let d = PartsDialog::new(&wish, "de", true, None);
        assert_eq!((d.wish.clone(), d.preset()), (wish, Some(Preset::Full)));
        assert!((1_550..1_650).contains(&d.size_mb()));
    }

    #[test]
    fn vorgaben_und_eigene_auswahl() {
        let mut d = PartsDialog::new(&Wish::default(), "de", false, None);
        d.set_preset(Preset::Reduced);
        assert!((700..800).contains(&d.size_mb()) && d.preset() == Some(Preset::Reduced));
        d.set_part(Part::Gallery, false);
        assert_eq!(d.preset(), None);
        d.set_part(Part::Gallery, true);
        assert_eq!(d.preset(), Some(Preset::Reduced));
    }

    #[test]
    fn haken_zaehlen_in_der_groesse() {
        let mut d = PartsDialog::new(&Wish::default(), "de", true, Some(376_000_000));
        let before = d.size_mb();
        (d.wish.keep_package, d.wish.offline_help) = (true, true);
        assert_eq!((d.size_mb() - before, d.preset()), (410, Some(Preset::Full)));
        d.set_preset(Preset::Reduced);
        assert!(d.wish.keep_package && d.wish.offline_help, "eine Vorgabe ändert die Haken nicht");
        assert_eq!(d.wish.help_size(), 45_000_000);
    }

    #[test]
    fn math_fragt_erst_nach() {
        let mut d = PartsDialog::new(&Wish::default(), "de", false, None);
        d.set_part(Part::Math, false);
        assert!(d.ask_math.is_some() && d.wish.dropped.parts.is_empty());
    }

    #[test]
    fn alle_und_keine() {
        let mut d = PartsDialog::new(&Wish::default(), "de", false, None);
        d.set_all(Topic::Languages, false);
        assert!(!d.wish.dropped.ui.contains("de") && !d.wish.dropped.ui.contains(ENGLISH) && d.wish.dropped.ui.contains("fr"));
        assert_eq!(d.wish.dropped.ui, Dropped::preset(Preset::Reduced, "de").ui);
        d.set_all(Topic::Languages, true);
        assert_eq!(d.preset(), Some(Preset::Full));
        d.set_all(Topic::Dictionaries, false);
        assert_eq!(d.wish.dropped.dicts.len(), DICTIONARIES.len());
    }

    #[test]
    fn groessen_als_text() {
        assert_eq!([798_000, 1_266_422, 85_582_733].map(megabytes), ["0,7 MB", "2 MB", "86 MB"]);
    }
}
