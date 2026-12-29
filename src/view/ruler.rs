//! Las reglas de arriba y del costado: muestran la hoja en centímetros, y con el puntero se
//! mueven los márgenes, las sangrías y las tabulaciones.

use super::page::{ACCENT, Placement};
use super::paragraph_bar::decimal;
use super::{View, icons, theme};
use crate::controller::{Command, Commands};
use crate::model::Model;
use crate::model::editor::Editor;
use crate::model::format::{Length, Reformat};
use crate::model::page::Page;
use crate::model::stops::{Kind, Leader, Stop, Stops};
use eframe::egui::{self, Color32, CursorIcon, Id, Pos2, Rect, Sense, Stroke, pos2, vec2};

/// Alto de la de arriba, y ancho de la del costado.
pub(super) const THICKNESS: f32 = 24.0;
/// Puntos por centímetro.
const CM: f32 = 72.0 / 2.54;
/// Medio ancho de las marcas de las sangrías.
const MARK: f32 = 5.0;
/// Lo que siempre queda libre entre los márgenes.
const ROOM: f32 = 3.0;

/// Uno de los márgenes de la hoja.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// Lo que se puede arrastrar en una regla.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Grip {
    /// El primer renglón, los demás, todo el párrafo y el borde derecho.
    First,
    Rest,
    Left,
    Right,
    /// Una tabulación, y las demás del párrafo.
    Stop(Stop, Stops),
    Margin(Side),
}

impl Grip {
    fn help(self) -> &'static str {
        match self {
            Self::First => "Sangría del primer renglón",
            Self::Rest => "Sangría de los demás renglones",
            Self::Left => "Sangría izquierda",
            Self::Right => "Sangría derecha",
            Self::Stop(stop, _) => match stop.kind {
                Kind::Left => "Tabulación a la izquierda",
                Kind::Center => "Tabulación centrada",
                Kind::Right => "Tabulación a la derecha",
                Kind::Decimal => "Tabulación decimal",
            },
            Self::Margin(Side::Left) => "Margen izquierdo",
            Self::Margin(Side::Right) => "Margen derecho",
            Self::Margin(Side::Top) => "Margen de arriba",
            Self::Margin(Side::Bottom) => "Margen de abajo",
        }
    }

    fn cursor(self) -> CursorIcon {
        match self {
            Self::Margin(Side::Top | Side::Bottom) => CursorIcon::ResizeVertical,
            Self::Margin(_) => CursorIcon::ResizeHorizontal,
            _ => CursorIcon::Grab,
        }
    }
}

/// Pasa las medidas del párrafo a lugares de la regla y al revés.
#[derive(Clone, Copy)]
struct Scale {
    /// Dónde está en la pantalla el principio del texto (o de su celda).
    origin: f32,
    /// Puntos de la pantalla por centímetro.
    cm: f32,
}

impl Scale {
    fn at(self, length: Length) -> f32 {
        self.origin + length.cm() * self.cm
    }

    /// La medida más cercana, de a cuartos de centímetro. Con Alt, sin saltos.
    fn length(self, at: f32, free: bool) -> Length {
        let cm = (at - self.origin) / self.cm;
        let step = if free { 100.0 } else { 4.0 };
        Length::from_cm((cm * step).round() / step)
    }
}

/// Lo que muestra la regla de arriba, del párrafo en el que está el cursor.
struct Marks {
    scale: Scale,
    left: Length,
    /// Dónde empieza el primer renglón, y no cuánto se corre.
    first: Length,
    /// Dónde termina el texto.
    right: Length,
    width: Length,
    /// Hasta dónde se puede salir hacia la izquierda.
    least: Length,
    stops: Stops,
}

impl Marks {
    fn new(editor: &Editor, placement: &Placement) -> Self {
        let paragraph = editor.selection().start.paragraph;
        let format = editor.start_format();
        let layout = editor.layout();
        let (from, width) = layout.column(paragraph);
        let sheet = placement.page(0);
        let origin = sheet.min.x + (layout.frame().left + from) * placement.scale;
        let (left, first) = format.indents();
        let width = Length::from_cm(width / CM);
        Self {
            scale: Scale {
                origin,
                cm: CM * placement.scale,
            },
            left,
            first: left + first,
            right: width - format.right,
            width,
            least: match format.cell {
                Some(_) => Length::ZERO,
                None => Length::ZERO - editor.page().left,
            },
            stops: format.stops,
        }
    }

    /// Qué hay en ese lugar de la regla.
    fn grip(&self, pos: Pos2, bar: Rect, sheet: Rect, page: &Page) -> Option<Grip> {
        let near = |at: Length| (self.scale.at(at) - pos.x).abs() <= MARK + 1.0;
        let y = pos.y - bar.min.y;
        if near(self.first) && y < 9.0 {
            return Some(Grip::First);
        }
        if near(self.left) && y >= 9.0 {
            return Some(if y < 18.0 { Grip::Rest } else { Grip::Left });
        }
        if near(self.right) && y >= 9.0 {
            return Some(Grip::Right);
        }
        let stop = self.stops.all().iter().find(|s| near(s.at) && y >= 9.0);
        if let Some(stop) = stop {
            return Some(Grip::Stop(*stop, self.stops.without(stop.at)));
        }
        let left = sheet.min.x + page.left.cm() * self.scale.cm;
        let right = sheet.max.x - page.right.cm() * self.scale.cm;
        if (left - 10.0..=left + 3.0).contains(&pos.x) {
            return Some(Grip::Margin(Side::Left));
        }
        (right - 3.0..=right + 10.0)
            .contains(&pos.x)
            .then_some(Grip::Margin(Side::Right))
    }
}

impl View {
    /// Dónde está la de arriba.
    #[cfg(test)]
    pub fn ruler_top(&self) -> f32 {
        self.ruler_top
    }

    /// Dibuja las dos reglas y atiende el puntero. `placement` es dónde quedaron las hojas.
    pub(super) fn rulers(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        editor: &Editor,
        area: Rect,
        placement: &Placement,
        out: &mut Commands,
    ) {
        let corner = Rect::from_min_size(area.min, egui::Vec2::splat(THICKNESS));
        let top = Rect::from_min_max(corner.right_top(), pos2(area.max.x, corner.max.y));
        let side = Rect::from_min_max(corner.left_bottom(), pos2(corner.max.x, area.max.y));
        #[cfg(test)]
        {
            self.ruler_top = area.min.y;
        }
        let colors = Colors::new(ui, model);
        ui.painter().rect_filled(top, 0.0, colors.back);
        ui.painter().rect_filled(side, 0.0, colors.back);
        self.kind_button(ui, corner, &colors);
        self.top_ruler(ui, editor, top, area, placement, &colors, out);
        self.side_ruler(ui, editor, side, area, placement, &colors, out);
        if !ui.input(|i| i.pointer.any_down()) && self.grip.take().is_some() {
            out.push(Command::Seal);
        }
    }

    /// En la esquina: qué clase de tabulación se agrega.
    fn kind_button(&mut self, ui: &mut egui::Ui, corner: Rect, colors: &Colors) {
        let response = ui.interact(corner, Id::unique("clase de tabulación"), Sense::click());
        ui.painter().rect_filled(corner, 0.0, colors.back);
        let button = corner.shrink(3.0);
        let fill = if response.hovered() {
            ui.visuals().widgets.hovered.weak_bg_fill
        } else {
            ui.visuals().widgets.inactive.weak_bg_fill
        };
        ui.painter().rect_filled(button, 3.0, fill);
        let center = button.center() + vec2(0.0, 3.0);
        draw_stop(ui.painter(), center, self.stop_kind, colors.text);
        if response.clicked() {
            let all = Kind::ALL;
            let next = all.iter().position(|k| *k == self.stop_kind).unwrap_or(0) + 1;
            self.stop_kind = all[next % all.len()];
        }
        response.on_hover_text(format!(
            "Tabulación que se agrega al hacer clic en la regla: {}. Tocá para cambiarla",
            self.stop_kind.name().to_lowercase()
        ));
    }

    #[expect(clippy::too_many_arguments)]
    fn top_ruler(
        &mut self,
        ui: &mut egui::Ui,
        editor: &Editor,
        bar: Rect,
        area: Rect,
        placement: &Placement,
        colors: &Colors,
        out: &mut Commands,
    ) {
        let page = *editor.page();
        let sheet = placement.page(0);
        let marks = Marks::new(editor, placement);
        let response = ui.interact(bar, Id::unique("regla"), Sense::click_and_drag());
        let free = ui.input(|i| i.modifiers.alt);
        let find = |pos| marks.grip(pos, bar, sheet, &page);
        if let Some(pos) = response.interact_pointer_pos() {
            if ui.input(|i| i.pointer.primary_pressed()) {
                self.grip = find(pos).or_else(|| {
                    let at = marks.scale.length(pos.x, free);
                    let inside = at > Length::ZERO && at < marks.width;
                    let stop = Stop::new(at, self.stop_kind);
                    inside.then(|| {
                        out.push(Command::Reformat(
                            Reformat::Stops(marks.stops.with(stop)),
                            false,
                        ));
                        Grip::Stop(stop, marks.stops.without(at))
                    })
                });
                if self.grip.is_some() {
                    out.push(Command::Seal);
                }
            }
            if let Some(grip) = self.grip
                && ui.input(|i| i.pointer.primary_down() && i.pointer.delta() != egui::Vec2::ZERO)
            {
                follow(&marks, &page, sheet, bar, grip, pos, free, out);
            }
        }
        let over = response.hover_pos();
        let grip = self.grip.or_else(|| over.and_then(find));
        if let Some(grip) = grip.filter(|_| over.is_some() || self.grip.is_some()) {
            ui.set_cursor_icon(match self.grip {
                Some(Grip::Margin(_)) | None => grip.cursor(),
                Some(_) => CursorIcon::Grabbing,
            });
        }

        // --- El dibujo -----------------------------------------------------------------------
        let painter = ui.painter().with_clip_rect(bar);
        let scale = marks.scale;
        let left = sheet.min.x + page.left.cm() * scale.cm;
        let right = sheet.max.x - page.right.cm() * scale.cm;
        let band = |from: f32, to: f32| {
            Rect::from_min_max(pos2(from, bar.min.y + 4.0), pos2(to, bar.max.y - 4.0))
        };
        painter.rect_filled(band(sheet.min.x, sheet.max.x), 0.0, colors.margin);
        painter.rect_filled(band(left, right), 0.0, colors.paper);
        let inside = painter.with_clip_rect(bar.intersect(band(sheet.min.x, sheet.max.x)));
        ticks(ui, scale, (sheet.min.x, sheet.max.x), |at, tick| {
            let center = pos2(at, bar.center().y);
            draw_tick(&inside, center, false, tick, colors);
        });
        for stop in marks.stops.all() {
            let at = pos2(scale.at(stop.at), bar.max.y - 4.0);
            draw_stop(&painter, at, stop.kind, colors.mark);
        }
        let (above, below) = (bar.min.y + 1.0, bar.max.y - 1.0);
        let at = |x: Length| scale.at(x);
        let down =
            |x: f32, y: f32| [(-MARK, 0.0), (MARK, 0.0), (0.0, 7.0)].map(|p| (x + p.0, y + p.1));
        let up =
            |x: f32, y: f32| [(0.0, -7.0), (MARK, 0.0), (-MARK, 0.0)].map(|p| (x + p.0, y + p.1));
        let shape = |points: [(f32, f32); 3]| {
            let points = points.map(|(x, y)| pos2(x, y)).to_vec();
            egui::Shape::convex_polygon(points, colors.mark, Stroke::new(1.0, colors.back))
        };
        painter.add(shape(down(at(marks.first), above)));
        painter.add(shape(up(at(marks.left), below - 5.0)));
        let foot = Rect::from_min_max(
            pos2(at(marks.left) - MARK, below - 5.0),
            pos2(at(marks.left) + MARK, below),
        );
        painter.rect(
            foot,
            0.0,
            colors.mark,
            Stroke::new(1.0, colors.back),
            egui::StrokeKind::Middle,
        );
        painter.add(shape(up(at(marks.right), below)));

        // Por dónde pasa lo que se arrastra, y cuánto mide.
        if let Some(grip) = self.grip {
            let place = match grip {
                Grip::First => Some((marks.first, at(marks.first))),
                Grip::Rest | Grip::Left => Some((marks.left, at(marks.left))),
                Grip::Right => Some((marks.width - marks.right, at(marks.right))),
                Grip::Stop(_, rest) => {
                    let mut own = marks.stops.all().iter();
                    let own = own.find(|s| !rest.all().contains(s));
                    own.map(|s| (s.at, at(s.at)))
                }
                Grip::Margin(Side::Left) => Some((page.left, left)),
                Grip::Margin(Side::Right) => Some((page.right, right)),
                Grip::Margin(_) => None,
            };
            if let Some((length, x)) = place {
                let line = [pos2(x, bar.max.y), pos2(x, area.max.y)];
                guide(ui, area, line);
                label(ui, area, pos2(x + 8.0, bar.max.y + 4.0), length, colors);
            }
        } else if let Some(grip) = over.and_then(find) {
            let more = if matches!(grip, Grip::Stop(..)) {
                ". Arrastrala para moverla, o fuera de la regla para quitarla. Con el botón derecho \
                 se cambia"
            } else {
                ""
            };
            response
                .clone()
                .on_hover_text(format!("{}{more}", grip.help()));
        }
        if response.secondary_clicked() {
            let grip = response.interact_pointer_pos().and_then(find);
            self.clicked_stop = grip.and_then(|grip| match grip {
                Grip::Stop(stop, _) => Some(stop),
                _ => None,
            });
        }
        response.context_menu(|ui| self.stop_menu(ui, marks.stops, out));
    }

    /// Lo que se puede hacer con una tabulación, o con todas.
    fn stop_menu(&mut self, ui: &mut egui::Ui, stops: Stops, out: &mut Commands) {
        let mut set = |stops| out.push(Command::Reformat(Reformat::Stops(stops), false));
        let own = self.clicked_stop.filter(|s| stops.all().contains(s));
        if let Some(stop) = own {
            ui.weak(format!("Tabulación a {} cm", decimal(stop.at.cm().into())));
            for kind in Kind::ALL {
                if ui.radio(stop.kind == kind, kind.name()).clicked() {
                    let changed = Stop { kind, ..stop };
                    set(stops.with(changed));
                    ui.close();
                }
            }
            ui.separator();
            for leader in Leader::ALL {
                if ui.radio(stop.leader == leader, leader.name()).clicked() {
                    let changed = Stop { leader, ..stop };
                    set(stops.with(changed));
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Quitar la tabulación").clicked() {
                set(stops.without(stop.at));
                ui.close();
            }
        }
        let some = !stops.is_empty();
        let all = egui::Button::new("Quitar todas las tabulaciones");
        if ui.add_enabled(some, all).clicked() {
            set(Stops::default());
            ui.close();
        }
        ui.separator();
        if ui.button("Ocultar las reglas").clicked() {
            out.push(Command::SetRuler(false));
            ui.close();
        }
    }

    #[expect(clippy::too_many_arguments)]
    fn side_ruler(
        &mut self,
        ui: &mut egui::Ui,
        editor: &Editor,
        bar: Rect,
        area: Rect,
        placement: &Placement,
        colors: &Colors,
        out: &mut Commands,
    ) {
        let page = *editor.page();
        let cm = CM * placement.scale;
        let edges = |sheet: Rect| {
            let top = sheet.min.y + page.top.cm() * cm;
            (top, sheet.max.y - page.bottom.cm() * cm)
        };
        let shown = |sheet: &Rect| sheet.max.y >= bar.min.y && sheet.min.y <= bar.max.y;
        let sheets: Vec<Rect> = (0..placement.pages)
            .map(|p| placement.page(p))
            .filter(shown)
            .collect();
        let response = ui.interact(
            bar,
            Id::unique("regla del costado"),
            Sense::click_and_drag(),
        );
        // La hoja y el margen que hay en un lugar.
        let find = |pos: Pos2| {
            sheets.iter().find_map(|sheet| {
                let (top, bottom) = edges(*sheet);
                let near = |at: f32| (at - pos.y).abs() <= 5.0;
                let side = if near(top) {
                    Side::Top
                } else if near(bottom) {
                    Side::Bottom
                } else {
                    return None;
                };
                Some(Grip::Margin(side))
            })
        };
        if let Some(pos) = response.interact_pointer_pos() {
            if ui.input(|i| i.pointer.primary_pressed()) {
                self.grip = find(pos);
                // Con varias hojas a la vista, la que se tocó.
                self.grip_sheet = sheets
                    .iter()
                    .position(|s| s.y_range().contains(pos.y))
                    .unwrap_or(0);
                if self.grip.is_some() {
                    out.push(Command::Seal);
                }
            }
            if let (Some(Grip::Margin(side)), Some(sheet)) =
                (self.grip, sheets.get(self.grip_sheet))
                && ui.input(|i| i.pointer.primary_down() && i.pointer.delta() != egui::Vec2::ZERO)
            {
                let free = ui.input(|i| i.modifiers.alt);
                let from = Scale {
                    origin: sheet.min.y,
                    cm,
                };
                let at = from.length(pos.y, free);
                move_margin(page, side, at, out);
            }
        }
        let over = response.hover_pos().and_then(find);
        let side_grip = |g: &Grip| matches!(g, Grip::Margin(Side::Top | Side::Bottom));
        let own = self.grip.filter(side_grip);
        if let Some(grip) = own.or(over) {
            ui.set_cursor_icon(grip.cursor());
        }

        let painter = ui.painter().with_clip_rect(bar);
        for sheet in &sheets {
            let (top, bottom) = edges(*sheet);
            let band = |from: f32, to: f32| {
                Rect::from_min_max(pos2(bar.min.x + 4.0, from), pos2(bar.max.x - 4.0, to))
            };
            painter.rect_filled(band(sheet.min.y, sheet.max.y), 0.0, colors.margin);
            painter.rect_filled(band(top, bottom), 0.0, colors.paper);
            let scale = Scale { origin: top, cm };
            let inside = painter.with_clip_rect(bar.intersect(band(sheet.min.y, sheet.max.y)));
            ticks(ui, scale, (sheet.min.y, sheet.max.y), |at, tick| {
                let center = pos2(bar.center().x, at);
                draw_tick(&inside, center, true, tick, colors);
            });
        }
        if let (Some(Grip::Margin(side)), Some(sheet)) = (own, sheets.get(self.grip_sheet)) {
            let (top, bottom) = edges(*sheet);
            let (y, length) = if side == Side::Top {
                (top, page.top)
            } else {
                (bottom, page.bottom)
            };
            guide(ui, area, [pos2(bar.max.x, y), pos2(area.max.x, y)]);
            label(ui, area, pos2(bar.max.x + 8.0, y + 4.0), length, colors);
        } else if let Some(grip) = over {
            response.on_hover_text_at_pointer(grip.help());
        }
    }
}

/// Mueve lo que se está arrastrando en la regla de arriba.
#[expect(clippy::too_many_arguments)]
fn follow(
    marks: &Marks,
    page: &Page,
    sheet: Rect,
    bar: Rect,
    grip: Grip,
    pos: Pos2,
    free: bool,
    out: &mut Commands,
) {
    let at = marks.scale.length(pos.x, free);
    // Siempre queda algo de lugar para el texto.
    let gap = Length::from_cm(1.0);
    let left = at.max(marks.least).min(marks.right - gap);
    let change = match grip {
        Grip::First => Reformat::MoveFirst(left),
        Grip::Rest => Reformat::MoveRest(left),
        Grip::Left => Reformat::MoveLeft(left),
        Grip::Right => {
            let most = marks.left.max(marks.first) + gap;
            Reformat::Right(marks.width - at.max(most))
        }
        Grip::Stop(stop, rest) => {
            // Fuera de la regla, se quita.
            let away = pos.y > bar.max.y + 24.0 || pos.y < bar.min.y - 24.0;
            let at = at.max(Length::from_cm(0.05)).min(marks.width);
            Reformat::Stops(if away {
                rest
            } else {
                rest.with(Stop { at, ..stop })
            })
        }
        Grip::Margin(side) => {
            let from = Scale {
                origin: sheet.min.x,
                ..marks.scale
            };
            return move_margin(*page, side, from.length(pos.x, free), out);
        }
    };
    out.push(Command::Reformat(change, true));
}

/// `at` es desde el borde de arriba o de la izquierda de la hoja.
fn move_margin(page: Page, side: Side, at: Length, out: &mut Commands) {
    let across = matches!(side, Side::Left | Side::Right);
    let (whole, other) = match side {
        Side::Left => (page.width, page.right),
        Side::Right => (page.width, page.left),
        Side::Top => (page.height, page.bottom),
        Side::Bottom => (page.height, page.top),
    };
    let own = if matches!(side, Side::Left | Side::Top) {
        at
    } else {
        whole - at
    };
    let room = Length::from_cm(if across { ROOM } else { 2.0 * ROOM });
    let own = own.min(whole - other - room).max(Length::ZERO);
    let mut page = page;
    *match side {
        Side::Left => &mut page.left,
        Side::Right => &mut page.right,
        Side::Top => &mut page.top,
        Side::Bottom => &mut page.bottom,
    } = own;
    out.push(Command::SetPage(page, true));
}

struct Colors {
    back: Color32,
    /// Lo que ocupan los márgenes, y lo que queda para el texto.
    margin: Color32,
    paper: Color32,
    text: Color32,
    mark: Color32,
}

impl Colors {
    fn new(ui: &egui::Ui, model: &Model) -> Self {
        let theme = theme::current(model.preferences.theme, ui);
        // El lugar del texto es siempre lo más claro.
        let (margin, paper) = if theme.dark {
            (theme.page, theme.button)
        } else {
            (theme.button_open, theme.field)
        };
        Self {
            back: theme::color(theme.bar),
            margin: theme::color(margin),
            paper: theme::color(paper),
            text: theme::color(theme.text),
            mark: theme::color(theme.accent),
        }
    }
}

/// Lo que va en cada lugar de la regla.
enum Tick {
    Number(i32),
    Half,
    Quarter,
}

/// Recorre las marcas entre dos lugares: los números cada uno o más centímetros, según el zoom.
fn ticks(ui: &egui::Ui, scale: Scale, (from, to): (f32, f32), mut draw: impl FnMut(f32, Tick)) {
    // Cada cuántos centímetros va un número, para que no se pisen.
    let every = [1, 2, 5, 10]
        .into_iter()
        .find(|n| *n as f32 * scale.cm >= 24.0)
        .unwrap_or(10);
    let step = scale.cm * every as f32 / 4.0;
    let clip = ui.clip_rect();
    // Un número cortado por el borde de la hoja no se entiende.
    let whole = (from + 7.0)..(to - 7.0);
    let (from, to) = (
        from.max(clip.min.x.min(clip.min.y) - step),
        to.min(clip.max.x.max(clip.max.y) + step),
    );
    let first = ((from - scale.origin) / step).ceil() as i32;
    let last = ((to - scale.origin) / step).floor() as i32;
    for i in first..=last {
        let tick = match i.rem_euclid(4) {
            0 if i == 0 => continue,
            0 => Tick::Number((i / 4 * every).abs()),
            2 => Tick::Half,
            _ => Tick::Quarter,
        };
        let at = scale.origin + i as f32 * step;
        if !matches!(tick, Tick::Number(_)) || whole.contains(&at) {
            draw(at, tick);
        }
    }
}

/// En la del costado los números van parados igual, que se leen mejor.
fn draw_tick(painter: &egui::Painter, center: Pos2, side: bool, tick: Tick, colors: &Colors) {
    let length = match tick {
        Tick::Number(n) => {
            let font = egui::FontId::proportional(10.0);
            let color = colors.text.gamma_multiply(0.8);
            painter.text(center, egui::Align2::CENTER_CENTER, n, font, color);
            return;
        }
        Tick::Half => 3.0,
        Tick::Quarter => 1.5,
    };
    let along = if side {
        vec2(length, 0.0)
    } else {
        vec2(0.0, length)
    };
    let line = Stroke::new(1.0, colors.text.gamma_multiply(0.45));
    painter.line_segment([center - along, center + along], line);
}

/// La marca de una tabulación; `foot` es el lugar en el que se apoya.
fn draw_stop(painter: &egui::Painter, foot: Pos2, kind: Kind, color: Color32) {
    let line = Stroke::new(2.0, color);
    let (from, to) = match kind {
        Kind::Left => (0.0, 5.0),
        Kind::Right => (-5.0, 0.0),
        Kind::Center | Kind::Decimal => (-4.0, 4.0),
    };
    painter.line_segment([foot, foot - vec2(0.0, 8.0)], line);
    painter.line_segment([foot + vec2(from, 0.0), foot + vec2(to, 0.0)], line);
    if kind == Kind::Decimal {
        painter.circle_filled(foot + vec2(4.0, -4.0), 1.3, color);
    }
}

/// La línea que muestra sobre la hoja por dónde pasa lo que se mueve.
fn guide(ui: &egui::Ui, area: Rect, line: [Pos2; 2]) {
    let painter = ui.painter().with_clip_rect(area);
    let stroke = Stroke::new(1.0, ACCENT);
    painter.extend(egui::Shape::dashed_line(&line, stroke, 4.0, 3.0));
}

fn label(ui: &egui::Ui, area: Rect, at: Pos2, length: Length, colors: &Colors) {
    let painter = ui.painter().with_clip_rect(area);
    let text = format!("{} cm", decimal(length.cm().into()));
    let font = egui::FontId::proportional(12.0);
    let galley = painter.layout_no_wrap(text, font, colors.text);
    let size = galley.size() + vec2(10.0, 6.0);
    // Contra el borde de la ventana, del otro lado.
    let x = at.x.min(area.max.x - size.x - 4.0);
    let y = at.y.min(area.max.y - size.y - 4.0);
    let tag = Rect::from_min_size(pos2(x, y), size);
    painter.rect(
        tag,
        3.0,
        colors.back,
        Stroke::new(1.0, colors.mark),
        egui::StrokeKind::Inside,
    );
    painter.galley(tag.min + vec2(5.0, 3.0), galley, colors.text);
}

/// El botón que las muestra o las oculta.
pub(super) fn ruler_button(ui: &mut egui::Ui, on: bool, out: &mut Commands) {
    let help = if on {
        "Ocultar las reglas (Ctrl+Mayús+R)"
    } else {
        "Mostrar las reglas (Ctrl+Mayús+R)"
    };
    let button = icons::button(ui, on, 30.0, help, icons::ruler);
    if button.on_hover_text(help).clicked() {
        out.push(Command::SetRuler(!on));
    }
}
