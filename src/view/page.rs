//! Las hojas: dibuja el texto, la selección y el cursor, y atiende el puntero.

use super::letters::{INK, Letters};
use super::pictures::Pictures;
use super::{Follow, View, icons, theme};
use crate::controller::{Command, Commands};
use crate::model::Model;
use crate::model::color::Color;
use crate::model::document::OpenDocument;
use crate::model::editor::{Editor, TableChange};
use crate::model::format::Length;
use crate::model::layout::{Bar, Layout, Line, Point, rise};
use crate::model::page::Part;
use crate::model::spelling::Language;
use crate::model::text::{Attribute, LINE_BREAK, Paragraph, Position, Style, Text};
use eframe::egui::{
    self, Color32, CursorIcon, EventFilter, Id, Pos2, Rect, Sense, Vec2, pos2, vec2,
};

/// Al 100 %, un punto del documento (1/72 de pulgada) en puntos de la pantalla (1/96).
const UNITS: f32 = 96.0 / 72.0;
/// Espacio alrededor de las hojas, en puntos del documento.
const GAP: f32 = 12.0;
/// Las hojas son blancas con cualquier tema, como en el PDF.
const PAPER: Color32 = Color32::WHITE;
/// Transparente, para que se vea el resaltado que tenga debajo.
const SELECTION: Color32 = Color32::from_rgba_premultiplied(45, 78, 122, 128);
/// Segundos que el cursor está visible, y otros tantos oculto.
const BLINK: f64 = 0.53;

/// Lo que marca las apariciones de lo que se busca.
const FOUND: Color32 = Color32::from_rgba_premultiplied(140, 105, 0, 140);
/// Las palabras mal escritas.
const MISTAKE: Color32 = Color32::from_rgb(220, 40, 40);
/// Lo que rodea a una imagen seleccionada y al encabezado.
pub(super) const ACCENT: Color32 = Color32::from_rgb(70, 120, 200);
/// Los espacios y los saltos, cuando se los muestra.
const MARK: Color32 = Color32::from_rgb(70, 130, 200);
/// Medio lado de los cuadraditos que cambian el tamaño de una imagen.
const HANDLE: f32 = 4.5;

/// Lo que se está arrastrando, si no es para seleccionar.
#[derive(Clone, Copy)]
pub(super) enum Drag {
    /// Un cuadradito de la imagen seleccionada: hacia qué lado agranda, desde dónde y con qué
    /// tamaño empezó.
    Picture { side: Vec2, start: Pos2, size: Vec2 },
    /// El borde derecho de una columna: un párrafo de la tabla y la columna.
    Edge { paragraph: usize, column: usize },
}

/// Lo que se propone para una palabra.
pub(super) type Suggestions = (String, Language, Vec<String>);

/// Lo que se terminó viendo en un cuadro.
#[derive(Clone, Copy)]
pub(super) struct Shown {
    document: Id,
    zoom: f32,
    offset: Vec2,
    size: Vec2,
    sheet: Vec2,
    page: usize,
}

/// Pasa de lugares del documento a lugares de la pantalla y al revés.
#[derive(Clone, Copy)]
pub(super) struct Placement {
    /// Esquina de la primera hoja.
    origin: Pos2,
    /// Tamaño de cada una, en puntos del documento.
    sheet: Vec2,
    pub scale: f32,
    pub pages: usize,
}

impl Placement {
    pub fn page(&self, page: usize) -> Rect {
        let y = page as f32 * (self.sheet.y + GAP) * self.scale;
        Rect::from_min_size(self.origin + vec2(0.0, y), self.sheet * self.scale)
    }

    fn to_screen(self, p: Point) -> Pos2 {
        self.page(p.page).min + vec2(p.x, p.y) * self.scale
    }

    /// El punto de la hoja más cercana.
    fn to_document(self, pos: Pos2) -> Point {
        let v = (pos - self.origin) / self.scale;
        let step = self.sheet.y + GAP;
        let page = ((v.y + GAP / 2.0) / step).max(0.0) as usize;
        let page = page.min(self.pages - 1);
        Point {
            page,
            x: v.x,
            y: v.y - page as f32 * step,
        }
    }
}

/// Tamaño de todas las hojas juntas, con sus márgenes.
fn content_size(sheet: Vec2, pages: usize, scale: f32) -> Vec2 {
    let height = pages as f32 * (sheet.y + GAP) + GAP;
    vec2(sheet.x + 2.0 * GAP, height) * scale
}

fn sheet_size(editor: &Editor) -> Vec2 {
    let frame = editor.body_layout().frame();
    vec2(frame.page_width, frame.page_height)
}

impl View {
    /// Zoom con el que la hoja ocupa todo el ancho.
    pub fn zoom_to_width(&self) -> f32 {
        self.shown
            .map_or(1.0, |s| s.size.x / ((s.sheet.x + 2.0 * GAP) * UNITS))
    }

    /// Qué parte del documento se ve: dónde empieza y cuánto, en puntos de la pantalla.
    #[cfg(test)]
    pub fn visible(&self) -> Option<(f32, f32)> {
        self.shown.map(|s| (s.offset.y, s.size.y))
    }

    /// Página que se está viendo.
    pub fn page(&self) -> usize {
        self.shown.map_or(0, |s| s.page)
    }

    /// Alto de la ventana del documento, en puntos del documento al 100 %.
    pub fn height(&self) -> f32 {
        self.shown.map_or(800.0, |s| s.size.y / UNITS)
    }

    pub(super) fn pages(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        document: &OpenDocument,
        out: &mut Commands,
    ) -> Placement {
        let view = ui.available_rect_before_wrap();
        let zoom = model.preferences.zoom;
        let editor = &document.editor;
        let pages = editor.page_count();
        let sheet = sheet_size(editor);

        // Ctrl+rueda o pellizco.
        let (delta, pointer) = ui.input(|i| (i.zoom_delta(), i.pointer.latest_pos()));
        let over = pointer.filter(|p| view.contains(*p));
        if delta != 1.0 && over.is_some() {
            out.push(Command::SetZoom(zoom * delta));
        }

        let scale = zoom * UNITS;
        let content = content_size(sheet, pages, scale);
        let mut area = egui::ScrollArea::both()
            .id_salt(document.id())
            .auto_shrink(false)
            .content_margin(0.0);
        // Con el botón apretado la hoja no se corre: movería la selección.
        let still = ui.input(|i| i.pointer.any_down());
        if let Some(offset) = self.offset(document, view, zoom, content, over, still) {
            area = area.scroll_offset(offset);
        }
        // Sin el difuminado de los bordes, que taparía parte del documento.
        ui.spacing_mut().scroll.fade.strength = 0.0;
        // Ni el rebote en las puntas, que frenaría al ir a una hoja recién agregada.
        ui.spacing_mut().scroll.kinetic.rubber_band = false;
        let output = area.show_viewport(ui, |ui, visible| {
            let corner = ui.max_rect().min;
            // Más angosta que la ventana, la hoja queda en el centro.
            let size = content.max(vec2(view.width(), 0.0));
            ui.allocate_rect(Rect::from_min_size(corner, size), Sense::empty());
            let left = (size.x - sheet.x * scale) / 2.0;
            let placement = Placement {
                origin: corner + vec2(left, GAP * scale),
                sheet,
                scale,
                pages,
            };
            self.interact(ui, model, editor, placement, view, out);
            for page in 0..pages {
                let rect = placement.page(page);
                if rect.max.y >= view.min.y && rect.min.y <= view.max.y {
                    self.draw_page(ui, model, document, placement, page, view);
                }
            }
            self.caret(ui, model, editor, placement, view);
            let middle = visible.min.y + visible.height() * 0.35;
            let page = middle / ((sheet.y + GAP) * scale);
            ((page.max(0.0) as usize).min(pages - 1), placement)
        });
        self.letters.finish(ui.ctx());
        self.pictures.finish();
        self.shown = Some(Shown {
            document: document.id(),
            zoom,
            offset: output.state.clamped_offset(),
            size: view.size(),
            sheet,
            page: output.inner.0,
        });
        output.inner.1
    }

    /// Desplazamiento que hace falta por un cambio de zoom o para que algo se vea.
    fn offset(
        &mut self,
        document: &OpenDocument,
        view: Rect,
        zoom: f32,
        content: Vec2,
        pointer: Option<Pos2>,
        still: bool,
    ) -> Option<Vec2> {
        let shown = self.shown.filter(|s| s.document == document.id());
        let before = shown.map_or(Vec2::ZERO, |s| s.offset);
        let mut offset = before;
        if let Some(shown) = shown
            && shown.zoom != zoom
        {
            // Lo que está bajo el puntero, o en el centro, se queda en su lugar.
            let fixed = pointer.map_or(view.size() / 2.0, |p| p - view.min);
            offset = (offset + fixed) * (zoom / shown.zoom) - fixed;
        }
        let scale = zoom * UNITS;
        let sheet = sheet_size(&document.editor);
        match self.follow.take() {
            Some(Follow::Page(page)) => {
                offset.y = page as f32 * (sheet.y + GAP) * scale;
            }
            // De un documento que recién aparece no se sabe dónde quedó.
            Some(Follow::Caret) if shown.is_some() => {
                let (caret, height) = document.editor.caret();
                let left = (content.x.max(view.width()) - sheet.x * scale) / 2.0;
                let x = left + caret.x * scale;
                let y = (GAP + caret.page as f32 * (sheet.y + GAP) + caret.y) * scale;
                let room = vec2(24.0, 9.0 * scale);
                // Desde el primer renglón de una hoja se ve también su principio.
                let editor = &document.editor;
                let start = editor.body_layout().frame().top + 1.0;
                let at_top = editor.part() == Part::Body && caret.y <= start && !still;
                let above = if at_top {
                    (caret.y + GAP) * scale
                } else {
                    room.y
                };
                offset.x = offset.x.min(x - room.x).max(x + room.x - view.width());
                let bottom = y + height * scale + room.y;
                offset.y = offset.y.max(bottom - view.height()).min(y - above);
            }
            _ => {}
        }
        let limit = (content - view.size()).max(Vec2::ZERO);
        offset = offset.clamp(Vec2::ZERO, limit);
        (offset != before).then_some(offset)
    }

    fn interact(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        editor: &Editor,
        placement: Placement,
        view: Rect,
        out: &mut Commands,
    ) {
        let id = Id::unique("hojas");
        let response = ui.interact(view, id, Sense::click_and_drag());
        // Siempre se puede escribir, salvo que haya un diálogo o un menú abierto.
        if !model.is_asking() && !egui::Popup::is_any_open(ui.ctx()) {
            let typing = self.is_typing();
            ui.memory_mut(|m| {
                if typing {
                    return;
                }
                if !m.has_focus(id) {
                    m.request_focus(id);
                }
                // Que las flechas, Tab y Esc no pasen a los botones.
                m.set_focus_lock_filter(
                    id,
                    EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                );
            });
        }

        let hit = |pos: Pos2| editor.hit(editor.part(), placement.to_document(pos));
        let target = |pos| grab(editor, placement, pos);
        if let Some(pos) = response.hover_pos() {
            let over = (0..placement.pages).any(|p| placement.page(p).contains(pos));
            let icon = match self.drag.or_else(|| target(pos)) {
                Some(Drag::Edge { .. }) => Some(CursorIcon::ResizeColumn),
                Some(Drag::Picture { side, .. }) => Some(match (side.x, side.y) {
                    (0.0, _) => CursorIcon::ResizeVertical,
                    (_, 0.0) => CursorIcon::ResizeHorizontal,
                    (x, y) if x == y => CursorIcon::ResizeNwSe,
                    _ => CursorIcon::ResizeNeSw,
                }),
                None => over.then_some(CursorIcon::Text),
            };
            if let Some(icon) = icon {
                ui.set_cursor_icon(icon);
            }
            if model.brush.is_some() && over {
                let place = Rect::from_min_size(pos + vec2(10.0, 8.0), vec2(16.0, 16.0));
                let layer = egui::LayerId::new(egui::Order::Tooltip, Id::unique("pincel"));
                let painter = ui.ctx().layer_painter(layer);
                painter.rect_filled(place.expand(3.0), 4.0, ACCENT);
                icons::brush(&painter, place.shrink2(vec2(0.0, 1.0)), Color32::WHITE);
            }
        }
        if let Some(pos) = response.interact_pointer_pos() {
            let shift = ui.input(|i| i.modifiers.shift);
            let pressed = ui.input(|i| i.pointer.primary_pressed());
            if pressed && let Some(drag) = target(pos) {
                self.drag = Some(drag);
                out.push(Command::Seal);
            }
            let point = placement.to_document(pos);
            let picture = || {
                let layout = editor.layout();
                let own = editor.part_at(point) == editor.part();
                let on_page = match editor.part() {
                    Part::Body => point,
                    _ => Point { page: 0, ..point },
                };
                own.then(|| layout.picture_at(on_page)).flatten()
            };
            if let Some(drag) = self.drag {
                self.follow_drag(ui, editor, placement, drag, pos, out);
            } else if (pressed || response.secondary_clicked())
                && !shift
                && let Some(at) = picture()
            {
                // Un clic en una imagen la selecciona.
                out.push(Command::Place(at, false));
                let after = Position::new(at.paragraph, at.offset + 1);
                out.push(Command::Place(after, true));
                self.on_picture = true;
            } else if response.triple_clicked() {
                out.push(Command::SelectParagraph(hit(pos)));
            } else if response.double_clicked() {
                out.push(Command::SelectWord(hit(pos)));
            } else if pressed || response.secondary_clicked() && !editor.has_selection() {
                // Un clic en el encabezado o en el pie pasa a escribir ahí, y al revés.
                let point = placement.to_document(pos);
                let part = editor.part_at(point);
                let moves = part != editor.part() || part != Part::Body;
                if moves {
                    out.push(Command::Enter(part, point.page));
                }
                let place = editor.hit(part, point);
                out.push(Command::Place(place, shift && part == editor.part()));
            } else if response.dragged_by(egui::PointerButton::Primary) && !self.on_picture {
                // Fuera de la ventana, la selección avanza y el documento la sigue.
                let near = view.expand(24.0);
                let to = hit(near.clamp(pos));
                if to != editor.cursor() {
                    out.push(Command::Place(to, true));
                }
                if !view.contains(pos) {
                    ui.request_repaint();
                }
            }
        }
        let released = response.clicked() || response.drag_stopped_by(egui::PointerButton::Primary);
        if released && model.brush.is_some() && self.drag.is_none() && !self.on_picture {
            out.push(Command::ApplyBrush);
        }
        if !ui.input(|i| i.pointer.any_down()) {
            self.on_picture = false;
            if self.drag.take().is_some() {
                out.push(Command::Seal);
            }
        }
        response.context_menu(|ui| self.context_menu(ui, model, editor, out));
    }

    /// Cambia el tamaño de la imagen o de la columna según dónde está el puntero.
    fn follow_drag(
        &self,
        ui: &egui::Ui,
        editor: &Editor,
        placement: Placement,
        drag: Drag,
        pos: Pos2,
        out: &mut Commands,
    ) {
        if !ui.input(|i| i.pointer.is_moving()) {
            return;
        }
        match drag {
            Drag::Picture { side, start, size } => {
                let grown = size + (pos - start) * side / placement.scale;
                let size = if side.x == 0.0 || side.y == 0.0 {
                    grown
                } else {
                    // Desde una esquina no se deforma.
                    let scale = (grown.x / size.x + grown.y / size.y) / 2.0;
                    size * scale.max(0.01)
                };
                let cm = |points: f32| Length::from_cm(points * 2.54 / 72.0);
                out.push(Command::ResizePicture(cm(size.x), cm(size.y), true));
            }
            Drag::Edge { paragraph, column } => {
                let frame = editor.layout().frame();
                let to = (placement.to_document(pos).x - frame.left) / frame.width;
                out.push(Command::MoveEdge(paragraph, column, to));
            }
        }
    }

    fn caret(
        &mut self,
        ui: &egui::Ui,
        model: &Model,
        editor: &Editor,
        placement: Placement,
        view: Rect,
    ) {
        let scale = placement.scale;
        let (caret, height) = editor.caret();
        let mut top = placement.to_screen(caret);
        let height = height * scale;
        let painter = ui.painter().with_clip_rect(view);

        // Lo que se está componiendo se muestra en el lugar, subrayado.
        if !model.composing.is_empty() {
            let style = editor.style();
            let baseline = Point {
                page: caret.page,
                ..editor.layout().baseline(editor.cursor())
            };
            let baseline = placement.to_screen(baseline);
            let baseline = baseline - vec2(0.0, rise(style) * scale);
            let paper = painter.add(egui::Shape::Noop);
            let text = &model.composing;
            let width = self.letters.draw(&painter, baseline, text, style, scale);
            let rect = Rect::from_min_size(top, vec2(width, height));
            painter.set(paper, egui::Shape::rect_filled(rect, 0.0, PAPER));
            let line = egui::Stroke::new(1.0, INK);
            painter.hline(rect.x_range(), rect.max.y - 1.0, line);
            top.x = rect.max.x;
        }

        let caret = Rect::from_min_size(top, vec2(0.0, height));
        let (now, focused) = ui.input(|i| (i.time, i.focused));
        let id = Id::unique("caret");
        let moved = ui.data_mut(|d| d.get_temp::<Position>(id) != Some(editor.cursor()));
        let typed = ui.input(|i| !i.events.is_empty() && i.keys_down.iter().next().is_some());
        if moved || typed {
            ui.data_mut(|d| d.insert_temp(id, editor.cursor()));
            self.caret_moved = now;
        }
        if !focused || model.is_asking() || self.is_typing() {
            return;
        }
        let phase = (now - self.caret_moved) % (2.0 * BLINK);
        if phase < BLINK {
            // Entero y alineado a los píxeles, para que se vea nítido.
            let ppp = ui.pixels_per_point();
            let width = (1.4 * scale / UNITS).max(1.0);
            let width = (width * ppp).round() / ppp;
            let x = (top.x * ppp).round() / ppp;
            let rect = Rect::from_min_size(pos2(x, top.y), vec2(width, height));
            painter.rect_filled(rect, 0.0, INK);
        }
        ui.request_repaint_after_secs((BLINK - phase % BLINK) as f32 + 0.01);
        // Para que el teclado del sistema arme los acentos y muestre su ventana cerca.
        ui.output_mut(|o| {
            o.ime = Some(egui::output::IMEOutput {
                purpose: egui::IMEPurpose::Normal,
                rect: view,
                cursor_rect: caret,
                should_interrupt_composition: false,
            });
        });
    }
}

/// Qué se arrastra desde ese lugar: un cuadradito de la imagen seleccionada o el borde de una
/// columna.
fn grab(editor: &Editor, placement: Placement, pos: Pos2) -> Option<Drag> {
    if let Some(rect) = picture_rect(editor, placement) {
        for (side, center) in handles(rect) {
            if Rect::from_center_size(center, Vec2::splat(HANDLE * 2.0 + 6.0)).contains(pos) {
                return Some(Drag::Picture {
                    side,
                    start: pos,
                    size: rect.size() / placement.scale,
                });
            }
        }
    }
    let point = placement.to_document(pos);
    let (layout, page) = match editor.part() {
        Part::Body => (editor.layout(), point.page),
        _ if point.page == editor.caret().0.page => (editor.layout(), 0),
        _ => return None,
    };
    let frame = layout.frame();
    let near = 3.0 / placement.scale;
    let (x, y) = (point.x - frame.left, point.y - frame.top);
    let mut rows = layout.page_rows(page);
    let row = rows.find(|r| (r.top..r.bottom).contains(&y))?;
    let edge = row.edges.iter().rposition(|e| (e - x).abs() <= near)?;
    Some(Drag::Edge {
        paragraph: row.cells[0].start,
        column: edge.checked_sub(1)?,
    })
}

/// Dónde está en la pantalla la imagen seleccionada.
fn picture_rect(editor: &Editor, placement: Placement) -> Option<Rect> {
    let picture = editor.picture()?;
    let base = Point {
        page: editor.caret().0.page,
        ..editor.layout().baseline(editor.selection().start)
    };
    let size = vec2(picture.width.points(), picture.height.points()) * placement.scale;
    let corner = placement.to_screen(base) - vec2(0.0, size.y);
    Some(Rect::from_min_size(corner, size))
}

/// Los cuadraditos de alrededor de una imagen, y hacia dónde la agranda cada uno.
fn handles(rect: Rect) -> impl Iterator<Item = (Vec2, Pos2)> {
    let steps = [-1.0, 0.0, 1.0];
    let all = steps
        .into_iter()
        .flat_map(move |x| steps.map(|y| vec2(x, y)));
    all.filter(|side| *side != Vec2::ZERO)
        .map(move |side| (side, rect.center() + side * rect.size() / 2.0))
}

impl View {
    fn context_menu(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        editor: &Editor,
        out: &mut Commands,
    ) {
        if model.preferences.spelling.on {
            self.corrections(ui, model, editor, out);
        }
        let selected = editor.has_selection();
        let mut option = |ui: &mut egui::Ui, enabled: bool, label: &str, command: Command| {
            if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                out.push(command);
                ui.close();
            }
        };
        option(ui, selected, "Cortar", Command::Cut);
        option(ui, selected, "Copiar", Command::Copy);
        option(ui, true, "Pegar", Command::AskPaste(true));
        option(ui, true, "Pegar sin formato", Command::AskPaste(false));
        ui.separator();
        if let Some(picture) = editor.picture() {
            let (width, height) = picture.natural_size();
            let natural = Command::ResizePicture(width, height, false);
            option(ui, true, "Tamaño original", natural);
        } else {
            for (label, attribute) in [
                ("Negrita", Attribute::Bold),
                ("Cursiva", Attribute::Italic),
                ("Subrayado", Attribute::Underline),
            ] {
                option(ui, true, label, Command::Toggle(attribute));
            }
            option(ui, true, "Borrar el formato", Command::ClearFormat);
        }
        if editor.table_cell().is_some() {
            ui.menu_button("Tabla", |ui| {
                for (label, change) in TABLE_CHANGES {
                    if ui.button(label).clicked() {
                        out.push(Command::Table(change));
                        ui.close();
                    }
                }
            });
        }
        ui.separator();
        if ui.button("Seleccionar todo").clicked() {
            out.push(Command::SelectAll);
            ui.close();
        }
    }

    /// Las propuestas para la palabra en la que está el cursor, si está mal escrita.
    fn corrections(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        editor: &Editor,
        out: &mut Commands,
    ) {
        let Some((range, word)) = mistake_at(ui.ctx(), model, editor) else {
            return;
        };
        let suggestions = self.suggestions(model, &word, editor.page().language);
        if suggestions.is_empty() {
            ui.weak("Sin sugerencias");
        }
        for suggestion in suggestions {
            if ui
                .button(egui::RichText::new(suggestion).strong())
                .clicked()
            {
                out.push(Command::Correct(range.clone(), suggestion.clone()));
                ui.close();
            }
        }
        ui.separator();
        for (label, always) in [("Agregar al diccionario", true), ("Ignorar", false)] {
            if ui.button(label).clicked() {
                out.push(Command::AcceptWord(word.clone(), always));
                ui.close();
            }
        }
        ui.separator();
    }

    /// Lo que se propone para una palabra. Buscarlo tarda: se guarda lo último.
    pub(super) fn suggestions(
        &mut self,
        model: &Model,
        word: &str,
        language: Language,
    ) -> &[String] {
        let known = self.suggested.as_ref();
        if known.is_none_or(|(w, l, _)| w != word || *l != language) {
            let found = model.preferences.spelling.suggest(word, language);
            self.suggested = Some((word.to_owned(), language, found));
        }
        self.suggested.as_ref().map_or(&[], |(_, _, found)| found)
    }
}

/// Lo que se puede hacer con una tabla.
pub(super) const TABLE_CHANGES: [(&str, TableChange); 8] = [
    ("Fila arriba", TableChange::Row(false)),
    ("Fila abajo", TableChange::Row(true)),
    ("Columna a la izquierda", TableChange::Column(false)),
    ("Columna a la derecha", TableChange::Column(true)),
    ("Quitar la fila", TableChange::RemoveRows),
    ("Quitar la columna", TableChange::RemoveColumns),
    ("Quitar la tabla", TableChange::Remove),
    ("Columnas iguales", TableChange::EvenColumns),
];

/// La palabra mal escrita que está seleccionada o en la que está el cursor.
pub(super) fn mistake_at(
    ctx: &egui::Context,
    model: &Model,
    editor: &Editor,
) -> Option<(std::ops::Range<Position>, String)> {
    let selection = editor.selection();
    let paragraph = selection.start.paragraph;
    let chars = &editor.text().paragraphs()[paragraph].chars;
    let repaint = ctx.clone();
    let language = editor.page().language;
    let found = model
        .preferences
        .spelling
        .mistakes(chars, language, move || repaint.request_repaint());
    let range = found.into_iter().find(|r| {
        let start = selection.start.offset;
        if editor.has_selection() {
            selection.end == Position::new(paragraph, r.end) && start == r.start
        } else {
            (r.start..=r.end).contains(&start)
        }
    })?;
    let word = chars[range.clone()].iter().map(|c| c.ch).collect();
    let place = |offset| Position::new(paragraph, offset);
    Some((place(range.start)..place(range.end), word))
}

impl View {
    fn draw_page(
        &mut self,
        ui: &egui::Ui,
        model: &Model,
        document: &OpenDocument,
        placement: Placement,
        page: usize,
        view: Rect,
    ) {
        let editor = &document.editor;
        let rect = placement.page(page);
        let painter = ui.painter();
        let shadow = egui::epaint::Shadow {
            offset: [0, 1],
            blur: 6,
            spread: 0,
            color: Color32::from_black_alpha(70),
        };
        painter.add(shadow.as_shape(rect, 0.0));
        painter.rect_filled(rect, 0.0, PAPER);

        // La palabra que se está escribiendo todavía no se marca.
        let now = (document.id(), editor.revision());
        if self
            .typed
            .is_none_or(|(id, revision, _)| (id, revision) != now)
        {
            self.typed = Some((now.0, now.1, editor.cursor()));
        }
        let typing = self
            .typed
            .map(|(_, _, at)| at)
            .filter(|at| editor.can_undo() && *at == editor.cursor());
        let mut pen = Pen {
            painter,
            letters: &mut self.letters,
            pictures: &mut self.pictures,
            view,
            scale: placement.scale,
            model,
            language: editor.page().language,
            typing,
        };
        let part = editor.part();
        let caret = editor.caret().0.page;
        let chosen =
            |of: Part| (part == of && (of == Part::Body || caret == page)).then_some(editor);
        let text = |of| (editor.text_of(of), chosen(of));
        pen.text(editor.body_layout(), page, rect.min, text(Part::Body));
        if part != Part::Body {
            // El texto principal se aclara, para que se note que no se está escribiendo ahí.
            let frame = editor.body_layout().frame();
            let size = vec2(frame.page_width, frame.height);
            let body = Rect::from_min_size(pos2(0.0, frame.top), size);
            let place = |p: Pos2| rect.min + p.to_vec2() * placement.scale;
            let body = Rect::from_min_max(place(body.min), place(body.max));
            painter.rect_filled(body, 0.0, PAPER.gamma_multiply(0.6));
        }
        for band in [Part::Header, Part::Footer] {
            let Some(layout) = editor.band(band, page) else {
                continue;
            };
            pen.text(&layout, 0, rect.min, text(band));
            if part == band && caret == page {
                outline(painter, editor, band, rect, placement.scale);
            }
        }
        if caret == page
            && let Some(rect) = picture_rect(editor, placement)
        {
            let line = egui::Stroke::new(1.5, ACCENT);
            let painter = painter.with_clip_rect(view);
            painter.rect_stroke(rect, 0.0, line, egui::StrokeKind::Middle);
            for (_, center) in handles(rect) {
                let handle = Rect::from_center_size(center, Vec2::splat(HANDLE * 2.0));
                painter.rect(handle, 1.0, PAPER, line, egui::StrokeKind::Middle);
            }
        }
    }
}

/// Marca el límite del encabezado o del pie mientras se lo está escribiendo. El cartel va en
/// el espacio que lo separa del texto, para no tapar nada.
fn outline(painter: &egui::Painter, editor: &Editor, part: Part, sheet: Rect, scale: f32) {
    let color = ACCENT;
    let frame = editor.body_layout().frame();
    let (y, name, align) = match part {
        Part::Header => (frame.top, "Encabezado", egui::Align2::LEFT_BOTTOM),
        _ => (
            frame.top + frame.height,
            "Pie de página",
            egui::Align2::LEFT_TOP,
        ),
    };
    let y = sheet.min.y + y * scale;
    let ends = [pos2(sheet.min.x, y), pos2(sheet.max.x, y)];
    let line = egui::Stroke::new(1.0, color);
    painter.extend(egui::Shape::dashed_line(&ends, line, 5.0, 4.0));
    let font = egui::FontId::proportional(11.5);
    let text = format!("{name} — Esc para volver al texto");
    let galley = painter.layout_no_wrap(text, font, Color32::WHITE);
    let corner = pos2(sheet.min.x, y);
    let tag = align.anchor_size(corner, galley.size() + vec2(12.0, 6.0));
    painter.rect_filled(tag, 0.0, color);
    painter.galley(tag.min + vec2(6.0, 3.0), galley, Color32::WHITE);
}

/// Con qué se dibuja el texto en una hoja.
struct Pen<'a> {
    painter: &'a egui::Painter,
    letters: &'a mut Letters,
    pictures: &'a mut Pictures,
    view: Rect,
    scale: f32,
    model: &'a Model,
    language: Language,
    /// Dónde termina la palabra que se está escribiendo.
    typing: Option<Position>,
}

impl Pen<'_> {
    /// Los renglones de una página, con lo seleccionado si es el texto de `editor`.
    fn text(
        &mut self,
        layout: &Layout,
        page: usize,
        sheet: Pos2,
        (text, editor): (&Text, Option<&Editor>),
    ) {
        let (painter, scale) = (self.painter, self.scale);
        // Las palabras mal escritas del último párrafo que se dibujó.
        let mut mistakes = (usize::MAX, Vec::new());
        for (paragraph, line, x, y) in layout.page_lines(page) {
            let corner = sheet + vec2(x, y) * scale;
            let height = line.height * scale;
            if corner.y + height < self.view.min.y || corner.y > self.view.max.y {
                continue;
            }
            // Todas las letras se apoyan en la misma línea de base.
            let base = corner + vec2(0.0, line.above * scale);
            draw_bars(painter, &line.highlights(), base, scale, 0.0);
            if let Some(editor) = editor {
                self.found(paragraph, line, corner);
                if editor.picture().is_none() {
                    draw_selection(painter, editor, paragraph, line, corner, scale);
                }
            }
            for piece in line.drawn() {
                if let Some(picture) = piece.picture {
                    let size = vec2(picture.width.points(), picture.height.points()) * scale;
                    let corner = base + vec2(piece.x * scale, -size.y);
                    let rect = Rect::from_min_size(corner, size);
                    self.pictures.draw(painter, picture, rect);
                }
                if !piece.glyphs.is_empty() && !piece.text.trim().is_empty() {
                    let pos = base + vec2(piece.x, -piece.rise) * scale;
                    self.letters
                        .draw(painter, pos, &piece.text, piece.style, scale);
                }
            }
            draw_bars(painter, &line.strokes(), base, scale, 1.0);
            if self.model.preferences.marks
                && let Some(own) = text.paragraphs().get(paragraph)
            {
                let starts = editor.is_some() && own.format.page_break;
                if starts && line.range.start == 0 && own.format.cell.is_none() {
                    let ends = [sheet.x + x * scale, sheet.x + (x + line.limit) * scale];
                    self.page_break(corner.y, ends);
                }
                self.marks(own, line, base);
            }
            if self.model.preferences.spelling.on {
                if mistakes.0 != paragraph {
                    mistakes = (paragraph, self.mistakes(text, paragraph));
                }
                for range in &mistakes.1 {
                    let end = Position::new(paragraph, range.end);
                    if editor.is_none() || self.typing != Some(end) {
                        wave(painter, line, range, base, scale);
                    }
                }
            }
        }
        self.borders(layout, page, sheet);
    }

    fn mistakes(&self, text: &Text, paragraph: usize) -> Vec<std::ops::Range<usize>> {
        let Some(paragraph) = text.paragraphs().get(paragraph) else {
            return Vec::new();
        };
        let ctx = self.painter.ctx().clone();
        let spelling = &self.model.preferences.spelling;
        spelling.mistakes(&paragraph.chars, self.language, move || {
            ctx.request_repaint();
        })
    }

    /// Los espacios, las tabulaciones y los saltos, que en el papel no se ven.
    fn marks(&mut self, paragraph: &Paragraph, line: &Line, base: Pos2) {
        let (painter, scale) = (self.painter, self.scale);
        let stroke = egui::Stroke::new((0.7 * scale).clamp(1.0, 2.0), MARK);
        for offset in line.range.clone() {
            let c = paragraph.chars[offset];
            let size = c.style.points();
            let (from, to) = (line.x(offset), line.x(offset + 1));
            // Los espacios que quedan afuera del margen se amontonarían.
            if from > line.limit + size {
                break;
            }
            let at = |x: f32, up: f32| base + vec2(x, -up * size) * scale;
            let middle = at((from + to) / 2.0, 0.25);
            let dot = (0.055 * size * scale).max(0.9);
            match c.ch {
                '\t' => {
                    let start = at(from, 0.25) + vec2(2.0, 0.0);
                    let end = at(to, 0.25) - vec2(2.0, 0.0);
                    if end.x > start.x + 2.0 {
                        let head = (0.18 * size * scale).min(end.x - start.x);
                        painter.line_segment([start, end], stroke);
                        for side in [-0.6, 0.6] {
                            let back = end + vec2(-head, head * side);
                            painter.line_segment([end, back], stroke);
                        }
                    }
                }
                LINE_BREAK => {
                    // Una flecha que baja y vuelve.
                    let corner = at(from, 0.12) + vec2(0.62 * size * scale, 0.0);
                    let end = at(from, 0.12) + vec2(0.15 * size * scale, 0.0);
                    let top = corner - vec2(0.0, 0.3 * size * scale);
                    painter.line_segment([top, corner], stroke);
                    painter.line_segment([corner, end], stroke);
                    let head = 0.14 * size * scale;
                    for side in [-0.7, 0.7] {
                        painter.line_segment([end, end + vec2(head, head * side)], stroke);
                    }
                }
                // Los que no cortan el renglón.
                '\u{a0}' | '\u{202f}' | '\u{2007}' => {
                    painter.circle_stroke(middle, dot * 1.7, stroke);
                }
                ch if ch.is_whitespace() => {
                    painter.circle_filled(middle, dot, MARK);
                }
                _ => {}
            }
        }
        let end = paragraph.chars.len();
        if line.range.end == end && line.last_offset() == end {
            let last = paragraph.chars.last().map_or(paragraph.mark, |c| c.style);
            let [r, g, b, _] = MARK.to_array();
            let style = Style {
                size: last.size,
                color: Some(Color([r, g, b])),
                ..Style::default()
            };
            let pos = base + vec2(line.x(end) + 0.08 * style.points(), 0.0) * scale;
            self.letters.draw(painter, pos, "¶", style, scale);
        }
    }

    /// Avisa que el párrafo que sigue empieza en otra hoja porque se lo pidió. Va en el margen.
    fn page_break(&self, top: f32, [from, to]: [f32; 2]) {
        let y = top - 5.0;
        let font = egui::FontId::proportional(11.0);
        let text = "Salto de página".to_owned();
        let galley = self.painter.layout_no_wrap(text, font, MARK);
        let middle = (from + to) / 2.0;
        let half = galley.size().x / 2.0 + 6.0;
        let stroke = egui::Stroke::new(1.0, MARK);
        for ends in [(from, middle - half), (middle + half, to)] {
            let ends = [pos2(ends.0, y), pos2(ends.1, y)];
            let line = egui::Shape::dashed_line(&ends, stroke, 4.0, 3.0);
            self.painter.extend(line);
        }
        let corner = pos2(middle, y) - galley.size() / 2.0;
        self.painter.galley(corner, galley, MARK);
    }

    /// Marca lo que se busca.
    fn found(&self, paragraph: usize, line: &Line, corner: Pos2) {
        let found = &self.model.search.found;
        let first = found.partition_point(|r| r.end.paragraph < paragraph);
        for range in found[first..]
            .iter()
            .take_while(|r| r.start.paragraph == paragraph)
        {
            if let Some((from, to)) = part_of(line, &(range.start.offset..range.end.offset)) {
                let rect = Rect::from_min_max(
                    corner + vec2(from * self.scale, 0.0),
                    corner + vec2(to, line.height) * self.scale,
                );
                self.painter.rect_filled(rect, 2.0, FOUND);
            }
        }
    }

    /// Los bordes de las tablas. Las que no tienen se marcan apenas, para poder ubicarse.
    fn borders(&self, layout: &Layout, page: usize, sheet: Pos2) {
        let frame = layout.frame();
        let corner = sheet + vec2(frame.left, frame.top) * self.scale;
        for row in layout.page_rows(page) {
            let (top, bottom) = (row.top * self.scale, row.bottom * self.scale);
            let line = if row.borders {
                egui::Stroke::new((0.5 * self.scale).max(1.0), INK)
            } else {
                egui::Stroke::new(1.0, Color32::from_gray(205))
            };
            let last = row.edges[row.edges.len() - 1];
            let across = (corner.x + row.edges[0] * self.scale)..=(corner.x + last * self.scale);
            for edge in &row.edges {
                let down = (corner.y + top)..=(corner.y + bottom);
                self.painter.vline(corner.x + edge * self.scale, down, line);
            }
            for y in [top, bottom] {
                self.painter.hline(across.clone(), corner.y + y, line);
            }
        }
    }
}

/// Dónde empieza y termina, en un renglón, un pedazo del párrafo.
fn part_of(line: &Line, range: &std::ops::Range<usize>) -> Option<(f32, f32)> {
    let start = range.start.max(line.range.start);
    let end = range.end.min(line.range.end);
    (start < end).then(|| (line.x(start), line.x(end)))
}

/// La línea ondulada de debajo de una palabra mal escrita.
fn wave(
    painter: &egui::Painter,
    line: &Line,
    range: &std::ops::Range<usize>,
    base: Pos2,
    scale: f32,
) {
    let Some((from, to)) = part_of(line, range) else {
        return;
    };
    let step = (1.6 * scale).max(2.0);
    let y = base.y + 2.2 * scale;
    let (from, to) = (base.x + from * scale, base.x + to * scale);
    let count = ((to - from) / step).ceil().max(1.0) as usize;
    let points = (0..=count).map(|i| {
        let up = if i % 2 == 0 { 0.0 } else { step * 0.7 };
        pos2((from + step * i as f32).min(to), y + up)
    });
    let line = egui::Stroke::new((0.7 * scale).clamp(1.0, 2.0), MISTAKE);
    painter.add(egui::Shape::line(points.collect(), line));
}

fn draw_selection(
    painter: &egui::Painter,
    editor: &Editor,
    paragraph: usize,
    line: &Line,
    corner: Pos2,
    scale: f32,
) {
    let selection = editor.selection();
    let start = Position::new(paragraph, line.range.start);
    let end = Position::new(paragraph, line.range.end);
    if selection.start == selection.end || selection.end < start || selection.start > end {
        return;
    }
    let from = line.x(selection.start.max(start).offset);
    let mut to = line.x(selection.end.min(end).offset).min(line.limit + 4.0);
    if selection.end > end && line.last_offset() == line.range.end {
        to += 4.0; // el salto de párrafo también está seleccionado
    }
    if to > from {
        let rect = Rect::from_min_max(
            corner + vec2(from * scale, 0.0),
            corner + vec2(to, line.height) * scale,
        );
        painter.rect_filled(rect, 0.0, SELECTION);
    }
}

/// Resaltados, subrayados y tachados, con por lo menos `thinnest` de alto en la pantalla.
fn draw_bars(painter: &egui::Painter, bars: &[Bar], base: Pos2, scale: f32, thinnest: f32) {
    for bar in bars {
        let center = base + vec2((bar.from + bar.to) / 2.0, bar.top + bar.height / 2.0) * scale;
        let size = vec2(bar.to - bar.from, bar.height) * scale;
        let size = vec2(size.x, size.y.max(thinnest));
        let rect = Rect::from_center_size(center, size);
        painter.rect_filled(rect, 0.0, theme::color(bar.color.0));
    }
}
