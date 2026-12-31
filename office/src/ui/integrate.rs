//! Fenster "In Windows einbinden" und das kleine Fenster zum Anheften. Jeder Haken wirkt sofort und lässt sich zurücknehmen.

use super::settings::Settings;
use crate::integrate::{self, filetypes, pin, shortcuts, shortcuts::Place, Status};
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
use std::sync::mpsc::{channel, Receiver};

pub fn title() -> &'static str {
    t("In Windows einbinden", "Integrate into Windows")
}

pub struct IntegrateDialog {
    root: PathBuf,
    state: integrate::State,
    can_pin: bool,
    /// Was zuletzt schiefging
    error: Option<String>,
}

impl IntegrateDialog {
    /// Mit `demo` wird nichts von diesem Rechner gelesen.
    pub fn new(root: &Path, demo: bool) -> IntegrateDialog {
        let state = if demo { integrate::State { start_menu: Status::On, ..Default::default() } } else { integrate::state(root) };
        IntegrateDialog { root: root.into(), state, can_pin: demo || pin::available(), error: None }
    }

    fn done(&mut self, result: crate::Result<()>) {
        self.error = result.err().map(|e| e.0);
        self.state = integrate::state(&self.root);
    }

    pub fn show(&mut self, ctx: &egui::Context, open: &mut bool) {
        let mut close = false;
        dialog::dialog_window(ctx, "einbinden", Art::AppWindow, title(), vec2(560.0, 380.0), open, |ui| close = self.content(ui));
        *open &= !close;
    }

    fn content(&mut self, ui: &mut Ui) -> bool {
        let weak = theme::current(ui.ctx()).text_weak;
        let hint = |ui: &mut Ui, text: &str| ui.add(egui::Label::new(RichText::new(text).color(weak)).wrap());
        ui.add(egui::Label::new(t("Alles nur für dein Benutzerkonto und ohne Adminrechte. Haken weg heißt wieder entfernt.", "Only for your user account and without admin rights. Untick to remove it again.")).wrap());
        section(ui, t("Verknüpfungen", "Shortcuts"));
        for (place, status, text) in [
            (Place::Desktop, self.state.desktop, t("Writer, Calc, Impress und Draw auf dem Desktop", "Writer, Calc, Impress and Draw on the desktop")),
            (Place::StartMenu, self.state.start_menu, t("Writer, Calc, Impress und Draw im Startmenü", "Writer, Calc, Impress and Draw in the start menu")),
        ] {
            let mut on = status != Status::Off;
            if ui.checkbox(&mut on, text).changed() {
                let result = shortcuts::set(place, &self.root, on);
                self.done(result);
            }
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
                for p in Program::MAIN {
                    if icon_button_w(ui, Art::Add, p.title(), true, 100.0).clicked() {
                        self.error = pin::request(p).err().map(|e| e.to_string());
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

/// Kleines Fenster in einem eigenen Prozess: nur so darf ein Programm um das Anheften bitten, und nur nach einem Klick.
struct PinWindow {
    program: Program,
    icon: Option<egui::TextureHandle>,
    waiting: bool,
    text: String,
    answer: Option<Receiver<crate::Result<bool>>>,
    shot: Option<frameject::shot::Shot>,
}

impl window::WindowApp for PinWindow {
    fn logic(&mut self, ctx: &egui::Context) {
        let Some(result) = self.answer.as_ref().and_then(|a| a.try_recv().ok()) else { return };
        self.waiting = false;
        match result {
            Ok(true) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Ok(false) => self.text = t("Nicht angeheftet.", "Not pinned.").into(),
            Err(e) => self.text = tf("Windows hat das abgelehnt:\n{}", "Windows refused:\n{}", &[&e.0]),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let pal = theme::current(&ctx);
        egui::CentralPanel::default().frame(egui::Frame::new().fill(pal.bg).inner_margin(12.0)).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                if let Some(icon) = &self.icon {
                    ui.add(egui::Image::new(icon).fit_to_exact_size(vec2(40.0, 40.0)));
                }
                ui.add(egui::Label::new(tf("LibreOffice {} an die Taskleiste anheften?", "Pin LibreOffice {} to the taskbar?", &[self.program.title()])).wrap());
                ui.add_space(6.0);
                if icon_button_w(ui, Art::Add, t("Anheften", "Pin"), !self.waiting, 140.0).clicked() {
                    let (tx, rx) = channel();
                    let wake = ctx.clone();
                    let started = pin::ask_windows(move |r| {
                        let _ = tx.send(r);
                        wake.request_repaint();
                    });
                    match started {
                        Ok(()) => (self.answer, self.waiting, self.text) = (Some(rx), true, t("Windows fragt gleich nach ...", "Windows is about to ask ...").into()),
                        Err(e) => self.text = tf("Windows hat das abgelehnt:\n{}", "Windows refused:\n{}", &[&e.0]),
                    }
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

/// `--pin <programm>`: 0 heißt gezeigt, 2 heißt nicht möglich.
pub fn run_pin(name: &str, root: &Path, settings: Settings, shot: Option<frameject::shot::Shot>) -> i32 {
    let Some(program) = pin::from_arg(name) else { return 2 };
    if shot.is_none() {
        if !pin::available() || !program.exe(root).is_file() {
            return 2;
        }
        if let Err(e) = pin::become_program(program, root) {
            crate::sys::message_box(super::app::NAME, &e.0, crate::sys::MbKind::Error);
            return 2;
        }
    }
    let size = [360.0, 190.0];
    let options = WindowOptions { title: tf("{} anheften", "Pin {}", &[program.title()]), size, min_size: size, text_size: settings.size, icon: Some(super::icon()), screenshot_mode: shot.is_some(), dark: Some(settings.look.palette().dark), ..Default::default() };
    let shown = window::run(options, move |ctx, _| {
        frameject::fonts::install(ctx, &settings.font);
        settings.look.apply(ctx);
        let i = super::icon();
        let image = egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba);
        let icon = Some(ctx.load_texture("symbol", image, egui::TextureOptions::LINEAR));
        Box::new(PinWindow { program, icon, waiting: false, text: String::new(), answer: None, shot })
    });
    if shown.is_ok() { 0 } else { 2 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unbekannte_programme_oeffnen_kein_fenster() {
        for name in ["", "quatsch", "base"] {
            assert_eq!(run_pin(name, Path::new("gibtsnicht"), Settings::default(), None), 2);
        }
        assert_eq!(run_pin("writer", Path::new("gibtsnicht"), Settings::default(), None), 2, "ohne LibreOffice");
    }
}
