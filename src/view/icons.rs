//! Botones con un dibujo, para lo que no tiene una letra que lo represente.

use crate::model::format::Align;
use eframe::egui::{self, Button, Color32, Pos2, Rect, Response, Stroke, Vec2, pos2, vec2};

/// Lugar del dibujo dentro del botón.
const SIZE: Vec2 = vec2(16.0, 14.0);

/// Un botón de ese ancho; `paint` lo dibuja, con el color que le toca. `name` es lo que dicen
/// los lectores de pantalla.
pub fn button(
    ui: &mut egui::Ui,
    on: bool,
    width: f32,
    name: &str,
    paint: impl FnOnce(&egui::Painter, Rect, Color32),
) -> Response {
    let height = ui.spacing().interact_size.y;
    let button = Button::selectable(on, "").min_size(vec2(width, height));
    let response = ui.add(button);
    over(ui, &response, on, name, paint);
    response
}

/// Dibuja sobre un botón ya puesto.
pub fn over(
    ui: &egui::Ui,
    response: &Response,
    on: bool,
    name: &str,
    paint: impl FnOnce(&egui::Painter, Rect, Color32),
) {
    let color = ui.style().interact_selectable(response, on).text_color();
    paint(
        ui.painter(),
        Rect::from_center_size(response.rect.center(), SIZE),
        color,
    );
    let kind = egui::Role::Button;
    response.widget_info(|| egui::WidgetInfo::selected(kind, true, on, name));
}

fn line(painter: &egui::Painter, from: Pos2, to: Pos2, color: Color32) {
    painter.line_segment([from, to], Stroke::new(1.5, color));
}

/// Una flecha que termina en `to`.
fn arrow(painter: &egui::Painter, from: Pos2, to: Pos2, color: Color32) {
    line(painter, from, to, color);
    let back = (from - to).normalized() * 3.0;
    for side in [back.rot90(), -back.rot90()] {
        line(painter, to, to + back + side, color);
    }
}

/// Renglones: `ends` da el principio y el fin de cada uno, de 0 a 1.
fn rows(painter: &egui::Painter, rect: Rect, ends: &[(f32, f32)], color: Color32) {
    let step = rect.height() / (ends.len() - 1) as f32;
    for (i, (from, to)) in ends.iter().enumerate() {
        let y = rect.min.y + step * i as f32;
        let x = |part: f32| rect.min.x + rect.width() * part;
        line(painter, pos2(x(*from), y), pos2(x(*to), y), color);
    }
}

pub fn align(align: Align) -> impl FnOnce(&egui::Painter, Rect, Color32) {
    let short = match align {
        Align::Left => (0.0, 0.6),
        Align::Center => (0.2, 0.8),
        Align::Right => (0.4, 1.0),
        Align::Justify => (0.0, 1.0),
    };
    move |painter, rect, color| {
        let full = (0.0, 1.0);
        rows(painter, rect, &[full, short, full, short], color);
    }
}

/// Renglones con viñetas o con números adelante.
pub fn list(numbers: bool) -> impl FnOnce(&egui::Painter, Rect, Color32) {
    move |painter, rect, color| {
        let step = rect.height() / 2.0;
        for (i, number) in ["1", "2", "3"].into_iter().enumerate() {
            let y = rect.min.y + step * i as f32;
            line(
                painter,
                pos2(rect.min.x + 6.5, y),
                pos2(rect.max.x, y),
                color,
            );
            let mark = pos2(rect.min.x + 1.5, y);
            if numbers {
                let font = egui::FontId::proportional(8.0);
                painter.text(mark, egui::Align2::CENTER_CENTER, number, font, color);
            } else {
                painter.circle_filled(mark, 1.8, color);
            }
        }
    }
}

/// Una letra tachada: sin formato.
pub fn clear(painter: &egui::Painter, rect: Rect, color: Color32) {
    let font = egui::FontId::proportional(15.0);
    let center = rect.center() - vec2(2.0, 0.0);
    painter.text(center, egui::Align2::CENTER_CENTER, "A", font, color);
    let corner = rect.right_bottom() - vec2(3.0, 2.0);
    for (x, y) in [(3.0, 3.0), (3.0, -3.0)] {
        line(painter, corner - vec2(x, y), corner + vec2(x, y), color);
    }
}

/// Renglones con una flecha que los corre hacia un lado.
pub fn indent(more: bool) -> impl FnOnce(&egui::Painter, Rect, Color32) {
    move |painter, rect, color| {
        let short = (0.5, 1.0);
        rows(
            painter,
            rect,
            &[(0.0, 1.0), short, short, (0.0, 1.0)],
            color,
        );
        let y = rect.center().y;
        let (left, right) = (pos2(rect.min.x, y), pos2(rect.min.x + 6.0, y));
        let (from, to) = if more { (left, right) } else { (right, left) };
        arrow(painter, from, to, color);
    }
}

/// Renglones con flechas hacia arriba y hacia abajo, y la marca de que abre un menú.
pub fn spacing(painter: &egui::Painter, rect: Rect, color: Color32) {
    let text = Rect::from_min_max(rect.min + vec2(3.0, 0.0), rect.max + vec2(-3.0, 0.0));
    rows(painter, text, &[(0.0, 1.0); 3], color);
    let x = rect.min.x - 3.0;
    let middle = pos2(x, rect.center().y);
    arrow(painter, middle, pos2(x, rect.min.y), color);
    arrow(painter, middle, pos2(x, rect.max.y), color);
    let tip = pos2(rect.max.x + 3.0, rect.center().y + 2.0);
    let corners = [tip + vec2(-3.5, -4.0), tip + vec2(3.5, -4.0), tip];
    painter.add(egui::Shape::convex_polygon(
        corners.to_vec(),
        color,
        Stroke::NONE,
    ));
}

/// Un pincel, en diagonal.
pub fn brush(painter: &egui::Painter, rect: Rect, color: Color32) {
    let at = |x: f32, y: f32| rect.min + vec2(x * rect.width(), y * rect.height());
    painter.line_segment([at(0.95, 0.0), at(0.55, 0.5)], Stroke::new(2.5, color));
    let head = [
        at(0.38, 0.42),
        at(0.68, 0.72),
        at(0.4, 0.98),
        at(0.02, 1.0),
        at(0.16, 0.66),
    ];
    painter.add(egui::Shape::convex_polygon(
        head.to_vec(),
        color,
        Stroke::NONE,
    ));
}

/// Una regla con sus marcas.
pub fn ruler(painter: &egui::Painter, rect: Rect, color: Color32) {
    let body = Rect::from_center_size(rect.center(), vec2(18.0, 9.0));
    let line = Stroke::new(1.3, color);
    painter.rect_stroke(body, 1.0, line, egui::StrokeKind::Inside);
    for (i, length) in [3.0, 5.0, 3.0].into_iter().enumerate() {
        let x = body.min.x + body.width() * (i + 1) as f32 / 4.0;
        painter.line_segment([pos2(x, body.min.y), pos2(x, body.min.y + length)], line);
    }
}

/// Un portapapeles con una hoja.
pub fn paste(painter: &egui::Painter, rect: Rect, color: Color32) {
    let line = Stroke::new(1.4, color);
    let board = Rect::from_min_size(rect.min + vec2(1.0, 1.0), vec2(12.0, 13.0));
    painter.rect_stroke(board, 1.5, line, egui::StrokeKind::Inside);
    let clip = Rect::from_center_size(board.center_top(), vec2(6.0, 3.0));
    painter.rect_filled(clip, 1.0, color);
    for y in [5.0, 7.5, 10.0] {
        let (left, right) = (board.min.x + 3.0, board.max.x - 3.0);
        painter.hline(left..=right, board.min.y + y, Stroke::new(1.0, color));
    }
}

/// El signo de los párrafos.
pub fn pilcrow(painter: &egui::Painter, rect: Rect, color: Color32) {
    let font = egui::FontId::proportional(17.0);
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, "¶", font, color);
}

/// Una omega: los símbolos.
pub fn omega(painter: &egui::Painter, rect: Rect, color: Color32) {
    let font = egui::FontId::proportional(17.0);
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, "Ω", font, color);
}
