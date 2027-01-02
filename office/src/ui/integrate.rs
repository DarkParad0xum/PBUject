//! Fenster "In Windows einbinden" und das kleine Fenster zum Anheften. Jeder Haken wirkt sofort und lässt sich zurücknehmen.

use super::settings::Settings;
use crate::integrate::{self, beside, filetypes, pin, shortcuts, shortcuts::{Entry, Place}, Status};
use crate::programs::Program;
use egui::{vec2, RichText, Ui};
use frameject::dialog;
use frameject::i18n::{t, tf};
use frameject::look::Art;
use frameject::settings::section;
use frameject::theme;
use frameject::ui::{icon_button, icon_button_w};
use frameject::window::{self, WindowOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

pub fn title() -> &'static str {
    t("In Windows einbinden", "Integrate into Windows")
}

pub struct IntegrateDialog {
    root: PathBuf,
    state: integrate::State,
    can_pin: bool,
    /// Was sich anheften lässt
    programs: Vec<Program>,
    /// Was zuletzt schiefging
    error: Option<String>,
}

impl IntegrateDialog {
    /// Mit `demo` wird nichts von diesem Rechner gelesen.
    pub fn new(root: &Path, demo: bool) -> IntegrateDialog {
        let state = if demo { integrate::State { start_menu: Status::On, beside: Status::On, ..Default::default() } } else { integrate::state(root) };
        let programs = Program::ALL.into_iter().filter(|p| demo || p.exe(root).is_file()).collect();
        IntegrateDialog { root: root.into(), state, can_pin: demo || pin::available(), programs, error: None }
    }

    fn done(&mut self, result: crate::Result<()>) {
        self.error = result.err().map(|e| e.0);
        self.state = integrate::state(&self.root);
    }

    pub fn show(&mut self, ctx: &egui::Context, open: &mut bool) {
        let mut close = false;
        dialog::dialog_window(ctx, "einbinden", Art::AppWindow, title(), vec2(560.0, 406.0), open, |ui| close = self.content(ui));
        *open &= !close;
    }

    fn content(&mut self, ui: &mut Ui) -> bool {
        let weak = theme::current(ui.ctx()).text_weak;
        let hint = |ui: &mut Ui, text: &str| ui.add(egui::Label::new(RichText::new(text).color(weak)).wrap());
        ui.add(egui::Label::new(t("Alles nur für dein Benutzerkonto und ohne Adminrechte. Haken weg heißt wieder entfernt.", "Only for your user account and without admin rights. Untick to remove it again.")).wrap());
        section(ui, t("Verknüpfungen", "Shortcuts"));
        for (place, status, text) in [
            (Place::Desktop, self.state.desktop, t("Writer, Calc und die anderen auf dem Desktop", "Writer, Calc and the others on the desktop")),
            (Place::StartMenu, self.state.start_menu, t("Writer, Calc und die anderen im Startmenü", "Writer, Calc and the others in the start menu")),
        ] {
            let mut on = status != Status::Off;
            if ui.checkbox(&mut on, text).changed() {
                let result = shortcuts::set(place, &self.root, on);
                self.done(result);
            }
        }
        let mut on = self.state.beside != Status::Off;
        if ui.checkbox(&mut on, t("LibreOffice, Writer, Calc und die anderen im Ordner von LibreOffice", "LibreOffice, Writer, Calc and the others in the folder of LibreOffice")).changed() {
            let result = beside::set(&self.root, on);
            self.done(result);
        }
        section(ui, t("Dateitypen", "File types"));
        let mut on = self.state.file_types != Status::Off;
        if ui.checkbox(&mut on, t("LibreOffice für Office-Dokumente anbieten", "Offer LibreOffice for office documents")).changed() {
            let result = filetypes::set(&self.root, on);
            self.done(result);
        }
        hint(ui, t("Womit ein Doppelklick öffnet, legst du danach in Windows selbst fest.", "You then choose in Windows itself what a double click opens."));
        if icon_button(ui, Art::Gear, t("Standard-Apps öffnen", "Open default apps"), self.state.file_types == Status::On).clicked() {
            filetypes::open_windows_settings();
        }
        section(ui, t("Taskleiste", "Taskbar"));
        if self.can_pin {
            ui.horizontal(|ui| {
                let gap = ui.spacing().item_spacing.x;
                let w = ((ui.available_width() + gap) / Program::ALL.len() as f32 - gap).floor();
                for &p in &self.programs {
                    if icon_button_w(ui, Art::Add, p.title(), true, w).clicked() {
                        self.error = pin::request(&p.title().to_lowercase()).err().map(|e| e.to_string());
                    }
                }
            });
            hint(ui, t("Windows fragt bei jedem Programm nach. Dazu entsteht ein Eintrag im Startmenü.", "Windows asks for each program. This also creates an entry in the start menu."));
        } else {
            hint(ui, t("Windows bietet das hier nicht an. Rechtsklick auf das laufende Programm in der Taskleiste, dann \"An Taskleiste anheften\".", "Windows does not offer this here. Right-click the running program in the taskbar, then \"Pin to taskbar\"."));
        }
        if let Some(e) = &self.error {
            ui.add(egui::Label::new(RichText::new(e).color(theme::current(ui.ctx()).danger)).wrap());
        }
        ui.add_space((ui.available_height() - 26.0).max(6.0));
        dialog::footer_row(ui, |ui| icon_button(ui, Art::Check, t("Schließen", "Close"), true).clicked())
    }
}

/// So schnell drückt niemand auf Nein, dann hat Windows gar nicht erst gefragt
const NO_HUMAN: std::time::Duration = std::time::Duration::from_millis(900);
const RETRY: std::time::Duration = std::time::Duration::from_millis(1000);
/// So lange kann es dauern, bis Windows einen eben angelegten Eintrag im Startmenü kennt, gemessen waren bis zu 17 Sekunden
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(45);

/// Kleines Fenster in einem eigenen Prozess: nur so darf eine Anwendung um das Anheften bitten, und nur im Vordergrund.
struct PinWindow {
    title: String,
    icon: egui::TextureHandle,
    /// Gleich beim ersten Mal im Vordergrund fragen, der Knopf ist für einen zweiten Versuch
    asked: Option<std::time::Instant>,
    /// Seit wann Windows ablehnt, ohne überhaupt zu fragen
    refused: Option<std::time::Instant>,
    hwnd: isize,
    /// Wie oft und wann zuletzt versucht wurde, in den Vordergrund zu kommen
    fronted: (u32, Option<std::time::Instant>),
    waiting: bool,
    text: String,
    answer: Option<Receiver<crate::Result<bool>>>,
    outcome: Arc<AtomicI32>,
    shot: Option<frameject::shot::Shot>,
}

impl PinWindow {
    fn give_up(&mut self) {
        self.refused = None;
        self.text = t("Windows hat nicht nachgefragt. Versuch es später noch einmal.", "Windows did not ask. Try again later.").into();
    }

    fn ask(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let wake = ctx.clone();
        let started = pin::ask_windows(move |r| {
            let _ = tx.send(r);
            wake.request_repaint();
        });
        self.asked = Some(std::time::Instant::now());
        match started {
            Ok(()) => {
                (self.answer, self.waiting) = (Some(rx), true);
                if self.refused.is_none() {
                    self.text = t("Windows fragt gleich nach ...", "Windows is about to ask ...").into();
                }
            }
            Err(e) => (self.refused, self.text) = (None, tf("Windows hat das abgelehnt:\n{}", "Windows refused:\n{}", &[&e.0])),
        }
    }
}

impl window::WindowApp for PinWindow {
    fn logic(&mut self, ctx: &egui::Context) {
        let pause = self.asked.map_or(RETRY, |t| RETRY.saturating_sub(t.elapsed()));
        let again = self.refused.is_some() && !self.waiting && pause.is_zero();
        if self.refused.is_some() && !self.waiting && !again {
            // egui weckt gern etwas zu früh, dann muss es noch einmal wecken
            ctx.request_repaint_after(pause);
        }
        if (self.asked.is_none() || again) && self.shot.is_none() {
            if ctx.input(|i| i.viewport().focused == Some(true)) {
                self.ask(ctx);
            } else if again && self.refused.is_some_and(|t| t.elapsed() > PATIENCE) {
                self.give_up();
            } else if again {
                // Der Benutzer ist woanders, dort bleibt er. Weiter geht es, sobald er zurückkommt
                ctx.request_repaint_after(RETRY);
            } else if self.fronted.0 < 6 && self.fronted.1.is_none_or(|t| t.elapsed().as_millis() > 400) {
                self.fronted = (self.fronted.0 + 1, Some(std::time::Instant::now()));
                crate::sys::to_front(self.hwnd);
                ctx.request_repaint_after(std::time::Duration::from_millis(450));
            }
        }
        // Keine schnelle Ablehnung: jetzt steht die Frage von Windows da
        if let (true, Some(_), Some(t0)) = (self.waiting, self.refused, self.asked) {
            if t0.elapsed() < NO_HUMAN {
                ctx.request_repaint_after(NO_HUMAN - t0.elapsed());
            } else {
                self.refused = None;
                self.text = t("Windows fragt gleich nach ...", "Windows is about to ask ...").into();
            }
        }
        let Some(result) = self.answer.as_ref().and_then(|a| a.try_recv().ok()) else { return };
        self.waiting = false;
        if result != Ok(true) && self.asked.is_some_and(|t| t.elapsed() < NO_HUMAN) {
            if self.refused.get_or_insert_with(std::time::Instant::now).elapsed() < PATIENCE {
                self.text = t("Windows kennt den neuen Eintrag noch nicht, das kann etwas dauern ...", "Windows does not know the new entry yet, this may take a moment ...").into();
                return ctx.request_repaint_after(RETRY);
            }
            self.give_up();
            if result == Ok(false) {
                return;
            }
        }
        self.refused = None;
        match result {
            Ok(yes) => {
                self.outcome.store(if yes { pin::PINNED } else { pin::DECLINED }, Ordering::Relaxed);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => self.text = tf("Windows hat das abgelehnt:\n{}", "Windows refused:\n{}", &[&e.0]),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let pal = theme::current(&ctx);
        egui::CentralPanel::default().frame(egui::Frame::new().fill(pal.bg).inner_margin(12.0)).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add(egui::Image::new(&self.icon).fit_to_exact_size(vec2(40.0, 40.0)));
                ui.add(egui::Label::new(tf("{} an die Taskleiste anheften?", "Pin {} to the taskbar?", &[&self.title])).wrap());
                ui.add_space(6.0);
                if icon_button_w(ui, Art::Add, t("Anheften", "Pin"), !self.waiting && self.refused.is_none(), 140.0).clicked() {
                    self.ask(&ctx);
                }
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(&self.text).color(pal.text_weak)).wrap());
            });
        });
        if let Some(s) = &mut self.shot {
            s.tick(&ctx);
        }
    }

    fn on_exit(&mut self) {
        frameject::crash::exiting();
    }
}

/// Was an die Taskleiste soll und wie das kleine Fenster aussieht.
pub struct Pin {
    pub title: String,
    pub entry: Entry,
    pub icon: egui::IconData,
    pub look: theme::Choice,
    pub font: String,
    pub size: u32,
}

/// Fragt den Benutzer. Rückgabe ist `PINNED`, `DECLINED`, 1 für abgebrochen oder 2 für nicht möglich.
pub fn run_pin(p: Pin, shot: Option<frameject::shot::Shot>) -> i32 {
    if shot.is_none() {
        if !pin::available() || !p.entry.exe.is_file() {
            return 2;
        }
        if let Err(e) = pin::become_app(&p.entry) {
            crate::sys::message_box(super::app::NAME, &e.0, crate::sys::MbKind::Error);
            return 2;
        }
    }
    let size = [360.0, 190.0];
    let options = WindowOptions { title: tf("{} anheften", "Pin {}", &[&p.title]), size, min_size: size, text_size: p.size, icon: Some(p.icon.clone()), screenshot_mode: shot.is_some(), dark: Some(p.look.palette().dark), ..Default::default() };
    let outcome = Arc::new(AtomicI32::new(1));
    let result = outcome.clone();
    let shown = window::run(options, move |ctx, hwnd| {
        frameject::fonts::install(ctx, &p.font);
        p.look.apply(ctx);
        let image = egui::ColorImage::from_rgba_unmultiplied([p.icon.width as usize, p.icon.height as usize], &p.icon.rgba);
        let icon = ctx.load_texture("symbol", image, egui::TextureOptions::LINEAR);
        Box::new(PinWindow { title: p.title, icon, asked: None, refused: None, hwnd, fronted: (0, None), waiting: false, text: String::new(), answer: None, outcome, shot })
    });
    match shown {
        Ok(()) => result.load(Ordering::Relaxed),
        Err(_) => 2,
    }
}

/// `--pin <programm>`
pub fn pin_program(name: &str, root: &Path, s: Settings, shot: Option<frameject::shot::Shot>) -> i32 {
    let Some(p) = pin::from_arg(name) else { return 2 };
    run_pin(Pin { title: format!("LibreOffice {}", p.title()), entry: Entry::of(p, root), icon: super::icon(), look: s.look, font: s.font, size: s.size }, shot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unbekannte_programme_oeffnen_kein_fenster() {
        for name in ["", "quatsch"] {
            assert_eq!(pin_program(name, Path::new("gibtsnicht"), Settings::default(), None), 2);
        }
        assert_eq!(pin_program("writer", Path::new("gibtsnicht"), Settings::default(), None), 2, "ohne LibreOffice");
    }

    /// Weckt egui das Fenster zu früh, muss es sich noch einmal wecken lassen. Sonst fragt es nie wieder.
    #[test]
    fn asks_again_after_a_refusal() {
        use std::time::{Duration, Instant};
        let ctx = egui::Context::default();
        let icon = ctx.load_texture("symbol", egui::ColorImage::filled([1, 1], egui::Color32::WHITE), egui::TextureOptions::LINEAR);
        let (tx, rx) = channel();
        ctx.set_request_repaint_callback(move |i| {
            let _ = tx.send(i.delay);
        });
        let now = Instant::now();
        let mut w = PinWindow { title: "x".into(), icon, asked: Some(now - RETRY / 2), refused: Some(now), hwnd: 0, fronted: (0, None), waiting: false, text: String::new(), answer: None, outcome: Arc::default(), shot: None };
        while rx.try_recv().is_ok() {}
        window::WindowApp::logic(&mut w, &ctx);
        let woken: Vec<Duration> = rx.try_iter().collect();
        assert!(woken.iter().any(|d| *d <= RETRY / 2), "{woken:?}");
        // Auch ein sofortiger Fehler ist nur ein "noch nicht", eine späte Antwort dagegen gilt
        for (ago, again) in [(0, true), (2, false)] {
            let (tx, rx) = channel();
            tx.send(Err(crate::error::PortableError("x".into()))).unwrap();
            (w.asked, w.refused, w.waiting, w.answer) = (now.checked_sub(Duration::from_secs(ago)).or(Some(now)), None, true, Some(rx));
            window::WindowApp::logic(&mut w, &ctx);
            assert_eq!((w.refused.is_some(), w.waiting), (again, false), "{ago}");
        }
        // Ohne Fokus drängt es sich nicht vor und hört irgendwann auf
        if let Some(long) = now.checked_sub(PATIENCE + RETRY) {
            (w.asked, w.refused) = (Some(long), Some(long));
            window::WindowApp::logic(&mut w, &ctx);
            assert!(w.refused.is_none() && !w.text.is_empty() && w.fronted.0 == 0);
        }
    }
}
