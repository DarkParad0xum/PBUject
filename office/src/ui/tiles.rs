//! Die Startknöpfe: Symbol und Name wie bei einer Verknüpfung. Die Symbole sind eigene, keines stammt von LibreOffice.

use crate::programs::Program;
use egui::{pos2, vec2, Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2};

/// Kantenlänge der Symbole, im breiten Knopf und in den Kacheln
const WIDE: f32 = 32.0;
const TALL: f32 = 40.0;
/// Was von einer Farbe ausgegraut übrig bleibt
const FADED: f32 = 0.4;
const WIDE_HEIGHT: f32 = 46.0;
const TALL_HEIGHT: f32 = 78.0;

/// Merkt sich das Bild für das Startcenter.
#[derive(Default)]
pub struct Tiles {
    center: Option<TextureHandle>,
}

impl Tiles {
    /// Das Startcenter als breiter Knopf, das Symbol links vom Namen.
    pub fn wide(&mut self, ui: &mut Ui, name: &str, on: bool, width: f32) -> Response {
        let (r, resp, color, faded) = frame(ui, name, on, vec2(width, WIDE_HEIGHT));
        let text = ui.painter().layout_no_wrap(name.into(), FontId::proportional(17.0), color);
        let left = r.center().x - (WIDE + 10.0 + text.size().x) / 2.0;
        let icon = self.center.get_or_insert_with(|| {
            let i = super::icon();
            let image = egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba);
            ui.ctx().load_texture("startcenter", image, TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR })
        });
        let place = Rect::from_center_size(pos2(left + WIDE / 2.0, r.center().y), Vec2::splat(WIDE));
        let tint = if faded.is_some() { Color32::WHITE.gamma_multiply(FADED) } else { Color32::WHITE };
        ui.painter().image(icon.id(), place, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), tint);
        ui.painter().galley(pos2(left + WIDE + 10.0, r.center().y - text.size().y / 2.0), text, color);
        resp
    }

    /// Ein Programm als Kachel, der Name unter dem Symbol.
    pub fn tall(ui: &mut Ui, program: Program, on: bool, width: f32) -> Response {
        let (r, resp, color, faded) = frame(ui, program.title(), on, vec2(width, TALL_HEIGHT));
        draw(ui.painter(), program, Rect::from_center_size(pos2(r.center().x, r.top() + 9.0 + TALL / 2.0), Vec2::splat(TALL)), faded);
        ui.painter().text(pos2(r.center().x, r.bottom() - 15.0), Align2::CENTER_CENTER, program.title(), egui::TextStyle::Button.resolve(ui.style()), color);
        resp
    }
}

/// Grund und Rand wie bei den anderen Knöpfen, dazu die Farbe der Schrift. Ausgegraut kommt auch die Farbe des Grunds zurück, in
/// der der Inhalt verblasst.
fn frame(ui: &mut Ui, name: &str, on: bool, size: Vec2) -> (Rect, Response, Color32, Option<Color32>) {
    let on = on && ui.is_enabled();
    let (r, resp) = ui.allocate_exact_size(size, if on { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, name));
    let all = &ui.visuals().widgets;
    let (fill, edge) = if on { (ui.style().interact(&resp).weak_bg_fill, ui.style().interact(&resp).bg_stroke) } else { (all.inactive.weak_bg_fill, all.noninteractive.bg_stroke) };
    ui.painter().rect(r, 3.0, fill, edge, StrokeKind::Inside);
    let color = if on { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
    (r, if on { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }, color, (!on).then_some(fill))
}

/// Ein Blatt in der Farbe des Programms mit einem Zeichen darauf, auch klein in den Listen der Übersicht. `faded`: ausgegraut, mit
/// der Farbe des Grunds.
/// Die Teile liegen übereinander, deshalb verblassen die Farben und nicht das fertige Bild.
pub fn draw(painter: &Painter, program: Program, r: Rect, faded: Option<Color32>) {
    let u = r.width() / 40.0;
    let at = |x: f32, y: f32| r.min + vec2(x, y) * u;
    let area = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at(x, y), vec2(w, h) * u);
    let (red, green, blue) = match program {
        Program::Writer => (0x1f, 0x7a, 0xc4),
        Program::Calc => (0x2c, 0x9c, 0x4b),
        Program::Impress => (0xd4, 0x5b, 0x2a),
        Program::Draw => (0xcf, 0x97, 0x12),
        Program::Base => (0x8a, 0x4b, 0xa6),
        Program::Math => (0x5c, 0x6a, 0x78),
    };
    let shade = |c: Color32| faded.map_or(c, |ground| ground.lerp_to_gamma(c, FADED));
    let color = shade(Color32::from_rgb(red, green, blue));
    let white = shade(Color32::WHITE);
    let line = Stroke::new(2.2 * u, white);
    // Blatt mit umgeknickter Ecke
    painter.rect_filled(area(5.0, 11.0, 30.0, 27.0), 2.5 * u, color);
    painter.rect_filled(area(5.0, 2.0, 21.0, 20.0), 2.5 * u, color);
    painter.add(Shape::convex_polygon(vec![at(23.0, 2.0), at(26.0, 2.0), at(35.0, 11.0), at(35.0, 14.0), at(23.0, 14.0)], color, Stroke::NONE));
    painter.add(Shape::convex_polygon(vec![at(25.5, 2.0), at(35.0, 11.5), at(25.5, 11.5)], color.lerp_to_gamma(white, 0.55), Stroke::NONE));
    match program {
        Program::Writer => {
            for (y, to) in [(17.0, 29.0), (22.0, 29.0), (27.0, 29.0), (32.0, 21.0)] {
                painter.line_segment([at(11.0, y), at(to, y)], line);
            }
        }
        Program::Calc => {
            for y in [16.0, 22.5, 29.0] {
                for x in [10.5, 20.8] {
                    painter.rect_filled(area(x, y, 8.7, 5.0), 0.8 * u, white);
                }
            }
        }
        Program::Impress => {
            painter.rect_stroke(area(10.0, 16.0, 20.0, 13.0), 1.2 * u, line, StrokeKind::Inside);
            painter.line_segment([at(20.0, 29.0), at(20.0, 33.0)], line);
            painter.line_segment([at(14.5, 34.0), at(25.5, 34.0)], line);
        }
        Program::Draw => {
            painter.circle_stroke(at(16.5, 21.0), 5.5 * u, line);
            painter.rect_filled(area(18.5, 22.5, 11.5, 11.0), 1.0 * u, white);
        }
        Program::Base => {
            for y in [17.0, 23.5, 30.0] {
                painter.rect_filled(area(11.0, y - 1.5, 18.0, 5.0), 2.4 * u, white);
            }
        }
        Program::Math => {
            painter.add(Shape::line(vec![at(9.5, 25.5), at(12.5, 24.0), at(16.5, 33.0), at(21.0, 16.5), at(30.5, 16.5)], line));
            painter.line_segment([at(22.0, 22.5), at(29.0, 31.5)], line);
            painter.line_segment([at(29.0, 22.5), at(22.0, 31.5)], line);
        }
    }
}
