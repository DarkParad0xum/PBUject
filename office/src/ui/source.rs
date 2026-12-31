//! Fenster "Downloadquelle": ein eigener Spiegel statt der Document Foundation.

use crate::source::{normal_url, DEFAULT_URL};
use egui::{vec2, RichText, Ui};
use frameject::dialog;
use frameject::i18n::t;
use frameject::look::Art;
use frameject::theme;
use frameject::ui::icon_button;

pub fn title() -> &'static str {
    t("Downloadquelle", "Download source")
}

pub struct SourceDialog {
    text: String,
}

/// Leer und die eingebaute Adresse heißen: keine eigene.
fn chosen(text: &str) -> crate::Result<Option<String>> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    normal_url(text).map(|u| Some(u).filter(|u| u != DEFAULT_URL))
}

impl SourceDialog {
    pub fn new(url: Option<&str>) -> SourceDialog {
        SourceDialog { text: url.unwrap_or(DEFAULT_URL).into() }
    }

    /// `Some`: übernommen, darin die eigene Adresse oder `None`.
    pub fn show(&mut self, ctx: &egui::Context, open: &mut bool) -> Option<Option<String>> {
        let mut done = None;
        dialog::dialog_window(ctx, "quelle", Art::Globe, title(), vec2(620.0, 210.0), open, |ui| done = self.content(ui));
        let result = done?;
        *open = false;
        result
    }

    fn content(&mut self, ui: &mut Ui) -> Option<Option<Option<String>>> {
        let pal = theme::current(ui.ctx());
        let text = t(
            "Ordner mit den Versionen, aufgebaut wie der von The Document Foundation. Auch die Prüfsumme kommt von dort, nimm also nur eine Quelle, der du vertraust. Vorabversionen gibt es nur, wenn der Ordner stable heißt und testing daneben liegt.",
            "Folder with the versions, laid out like the one of The Document Foundation. The checksum comes from there too, so only use a source you trust. Preview versions need a folder called stable with testing next to it.",
        );
        ui.add(egui::Label::new(text).wrap());
        ui.add_space(6.0);
        ui.add(egui::TextEdit::singleline(&mut self.text).desired_width(f32::INFINITY));
        let result = chosen(&self.text);
        ui.label(RichText::new(result.as_ref().err().map_or("", |e| &e.0)).color(pal.danger));
        ui.add_space((ui.available_height() - 26.0).max(4.0));
        let mut done = None;
        ui.horizontal(|ui| {
            if icon_button(ui, Art::Home, t("Zurücksetzen", "Reset"), true).clicked() {
                self.text = DEFAULT_URL.into();
            }
            dialog::footer_row(ui, |ui| {
                let (ok, cancel) = dialog::main_and_cancel(ui, "OK", result.is_ok(), t("Abbrechen", "Cancel"));
                if ok.clicked() {
                    done = result.ok().map(Some);
                } else if cancel.clicked() {
                    done = Some(None);
                }
            });
        });
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eigene_quelle_oder_keine() {
        assert_eq!(chosen(" ").unwrap(), None);
        assert_eq!(chosen(DEFAULT_URL.trim_end_matches('/')).unwrap(), None);
        assert_eq!(chosen("https://spiegel.example/lo/stable").unwrap().as_deref(), Some("https://spiegel.example/lo/stable/"));
        assert!(chosen("http://spiegel.example/").is_err());
    }
}
