//! Las hojas: dibuja el texto, la selección y el cursor, y atiende el puntero.

use super::{Follow, View, family};
use crate::controller::{Command, Commands};
use crate::model::Model;
use crate::model::document::OpenDocument;
use crate::model::editor::Editor;
use crate::model::fonts::Face;
use crate::model::layout::{
    Layout, Line, MARGIN, PAGE_HEIGHT, PAGE_WIDTH, Point, TEXT_WIDTH, ascent,
};
use crate::model::text::{Attribute, Position, Style};
use eframe::egui::emath::TSTransform;
use eframe::egui::epaint::TextShape;
use eframe::egui::{
    self, Color32, CursorIcon, EventFilter, FontId, Id, Pos2, Rect, Sense, Vec2, pos2, vec2,
};

/// Al 100 %, un punto del documento (1/72 de pulgada) en puntos de la pantalla (1/96).
const UNITS: f32 = 96.0 / 72.0;
/// Espacio alrededor de las hojas, en puntos del documento.
const GAP: f32 = 12.0;
/// Las hojas son blancas y la tinta negra con cualquier tema, como en el PDF.
const PAPER: Color32 = Color32::WHITE;
const INK: Color32 = Color32::BLACK;
const SELECTION: Color32 = Color32::from_rgb(173, 206, 250);
/// Segundos que el cursor está visible, y otros tantos oculto.
const BLINK: f64 = 0.53;
/// Tamaño, en píxeles, hasta el que egui dibuja bien cada letra. Las más grandes se dibujan
/// con este y se amplían: si no, no aparecerían.
const MAX_PIXELS: f32 = 256.0;

/// Lo que se terminó viendo en un cuadro.
#[derive(Clone, Copy)]
pub(super) struct Shown {
    document: Id,
    zoom: f32,
    offset: Vec2,
    size: Vec2,
    page: usize,
}

/// Pasa de lugares del documento a lugares de la pantalla y al revés.
#[derive(Clone, Copy)]
struct Placement {
    /// Esquina de la primera hoja.
    origin: Pos2,
    scale: f32,
    pages: usize,
}

impl Placement {
    fn page(&self, page: usize) -> Rect {
        let y = page as f32 * (PAGE_HEIGHT + GAP) * self.scale;
        let size = vec2(PAGE_WIDTH, PAGE_HEIGHT) * self.scale;
        Rect::from_min_size(self.origin + vec2(0.0, y), size)
    }

    fn to_screen(self, p: Point) -> Pos2 {
        self.page(p.page).min + vec2(p.x, p.y) * self.scale
    }

    /// El punto de la hoja más cercana.
    fn to_document(self, pos: Pos2) -> Point {
        let v = (pos - self.origin) / self.scale;
        let page = ((v.y + GAP / 2.0) / (PAGE_HEIGHT + GAP)).max(0.0) as usize;
        let page = page.min(self.pages - 1);
        Point {
            page,
            x: v.x,
            y: v.y - page as f32 * (PAGE_HEIGHT + GAP),
        }
    }
}

/// Tamaño de todas las hojas juntas, con sus márgenes.
fn content_size(pages: usize, scale: f32) -> Vec2 {
    let height = pages as f32 * (PAGE_HEIGHT + GAP) + GAP;
    vec2(PAGE_WIDTH + 2.0 * GAP, height) * scale
}

impl View {
    /// Zoom con el que la hoja ocupa todo el ancho.
    pub fn zoom_to_width(&self) -> f32 {
        self.shown
            .map_or(1.0, |s| s.size.x / ((PAGE_WIDTH + 2.0 * GAP) * UNITS))
    }

    /// Página que se está viendo.
    pub fn page(&self) -> usize {
        self.shown.map_or(0, |s| s.page)
    }

    /// Alto de la ventana del documento, en puntos del documento al 100 %.
    pub fn height(&self) -> f32 {
        self.shown.map_or(PAGE_HEIGHT, |s| s.size.y / UNITS)
    }

    pub(super) fn pages(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        document: &OpenDocument,
        out: &mut Commands,
    ) {
        let view = ui.available_rect_before_wrap();
        let zoom = model.preferences.zoom;
        let editor = &document.editor;
        let pages = editor.layout().page_count();

        // Ctrl+rueda o pellizco.
        let (delta, pointer) = ui.input(|i| (i.zoom_delta(), i.pointer.latest_pos()));
        let over = pointer.filter(|p| view.contains(*p));
        if delta != 1.0 && over.is_some() {
            out.push(Command::SetZoom(zoom * delta));
        }

        let scale = zoom * UNITS;
        let content = content_size(pages, scale);
        let mut area = egui::ScrollArea::both()
            .id_salt(document.id())
            .auto_shrink(false)
            .content_margin(0.0);
        if let Some(offset) = self.offset(document, view, zoom, content, over) {
            area = area.scroll_offset(offset);
        }
        // Sin el difuminado de los bordes, que taparía parte del documento.
        ui.spacing_mut().scroll.fade.strength = 0.0;
        let output = area.show_viewport(ui, |ui, visible| {
            let corner = ui.max_rect().min;
            // Más angosta que la ventana, la hoja queda en el centro.
            let size = content.max(vec2(view.width(), 0.0));
            ui.allocate_rect(Rect::from_min_size(corner, size), Sense::empty());
            let left = (size.x - PAGE_WIDTH * scale) / 2.0;
            let placement = Placement {
                origin: corner + vec2(left, GAP * scale),
                scale,
                pages,
            };
            self.interact(ui, model, editor, placement, view, out);
            for page in 0..pages {
                let rect = placement.page(page);
                if rect.max.y >= view.min.y && rect.min.y <= view.max.y {
                    draw_page(ui, editor, placement, page, view);
                }
            }
            self.caret(ui, model, editor, placement, view);
            let middle = visible.min.y + visible.height() * 0.35;
            let page = middle / ((PAGE_HEIGHT + GAP) * scale);
            (page.max(0.0) as usize).min(pages - 1)
        });
        self.shown = Some(Shown {
            document: document.id(),
            zoom,
            offset: output.state.clamped_offset(),
            size: view.size(),
            page: output.inner,
        });
    }

    /// Desplazamiento que hace falta por un cambio de zoom o para que algo se vea.
    fn offset(
        &mut self,
        document: &OpenDocument,
        view: Rect,
        zoom: f32,
        content: Vec2,
        pointer: Option<Pos2>,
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
        match self.follow.take() {
            Some(Follow::Page(page)) => {
                offset.y = page as f32 * (PAGE_HEIGHT + GAP) * scale;
            }
            // De un documento que recién aparece no se sabe dónde quedó.
            Some(Follow::Caret) if shown.is_some() => {
                let (caret, height) = document.editor.caret();
                let left = (content.x.max(view.width()) - PAGE_WIDTH * scale) / 2.0;
                let x = left + caret.x * scale;
                let y = (GAP + caret.page as f32 * (PAGE_HEIGHT + GAP) + caret.y) * scale;
                let room = vec2(24.0, 9.0 * scale);
                offset.x = offset.x.min(x - room.x).max(x + room.x - view.width());
                let bottom = y + height * scale + room.y;
                offset.y = offset.y.max(bottom - view.height()).min(y - room.y);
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
            let typing_size = self.is_typing_size();
            ui.memory_mut(|m| {
                if typing_size {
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

        let hit = |pos: Pos2| editor.hit(placement.to_document(pos));
        if let Some(pos) = response.hover_pos() {
            let over = (0..placement.pages).any(|p| placement.page(p).contains(pos));
            if over {
                ui.set_cursor_icon(CursorIcon::Text);
            }
        }
        if let Some(pos) = response.interact_pointer_pos() {
            let shift = ui.input(|i| i.modifiers.shift);
            let pressed = ui.input(|i| i.pointer.primary_pressed());
            if response.triple_clicked() {
                out.push(Command::SelectParagraph(hit(pos)));
            } else if response.double_clicked() {
                out.push(Command::SelectWord(hit(pos)));
            } else if pressed {
                out.push(Command::Place(hit(pos), shift));
            } else if response.dragged_by(egui::PointerButton::Primary) {
                // Fuera de la ventana, la selección avanza y el documento la sigue.
                let near = view.expand(24.0);
                let to = hit(near.clamp(pos));
                if to != editor.cursor() {
                    out.push(Command::Place(to, true));
                }
                if !view.contains(pos) {
                    ui.request_repaint();
                }
            } else if response.secondary_clicked() && !editor.has_selection() {
                out.push(Command::Place(hit(pos), false));
            }
        }
        response.context_menu(|ui| context_menu(ui, editor, out));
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
            let shape = text_shape(&painter, top, &model.composing, style, scale);
            let rect = Rect::from_min_size(top, vec2(shape.galley.size().x, height));
            painter.rect_filled(rect, 0.0, PAPER);
            painter.add(shape);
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
        if !focused || model.is_asking() || self.is_typing_size() {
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

fn context_menu(ui: &mut egui::Ui, editor: &Editor, out: &mut Commands) {
    let selected = editor.has_selection();
    let mut option = |ui: &mut egui::Ui, enabled: bool, label: &str, command: Command| {
        if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
            out.push(command);
            ui.close();
        }
    };
    option(ui, selected, "Cortar", Command::Cut);
    option(ui, selected, "Copiar", Command::Copy);
    option(ui, true, "Pegar", Command::AskPaste);
    ui.separator();
    for (label, attribute) in [
        ("Negrita", Attribute::Bold),
        ("Cursiva", Attribute::Italic),
        ("Subrayado", Attribute::Underline),
    ] {
        option(ui, true, label, Command::Toggle(attribute));
    }
    ui.separator();
    option(ui, true, "Seleccionar todo", Command::SelectAll);
}

fn draw_page(ui: &egui::Ui, editor: &Editor, placement: Placement, page: usize, view: Rect) {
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

    let layout: &Layout = editor.layout();
    for (paragraph, line, y) in layout.page_lines(page) {
        let corner = rect.min + vec2(MARGIN, y) * placement.scale;
        let height = line.height * placement.scale;
        if corner.y + height < view.min.y || corner.y > view.max.y {
            continue;
        }
        draw_selection(painter, editor, paragraph, line, corner, placement.scale);
        draw_line(painter, line, corner, placement.scale);
    }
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
    let mut to = line.x(selection.end.min(end).offset).min(TEXT_WIDTH + 4.0);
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

/// Un texto con su esquina de arriba a la izquierda en `pos`.
fn text_shape(
    painter: &egui::Painter,
    pos: Pos2,
    text: &str,
    style: Style,
    scale: f32,
) -> TextShape {
    let size = style.size.points() * scale;
    let limit = MAX_PIXELS / painter.pixels_per_point();
    let font = FontId::new(size.min(limit), family(Face::of(style)));
    let galley = painter.layout_no_wrap(text.to_owned(), font, INK);
    let mut shape = TextShape::new(Pos2::ZERO, galley, INK);
    if size > limit {
        shape.transform(TSTransform::from_scaling(size / limit));
    }
    shape.pos = pos;
    shape
}

fn draw_line(painter: &egui::Painter, line: &Line, corner: Pos2, scale: f32) {
    for piece in &line.pieces {
        if !piece.glyphs.is_empty() && !piece.text.trim().is_empty() {
            // Todas se apoyan en la misma línea de base.
            let down = line.ascent - ascent(piece.style.size);
            let pos = corner + vec2(piece.x, down) * scale;
            painter.add(text_shape(painter, pos, &piece.text, piece.style, scale));
        }
    }
    // Una sola línea por debajo de todo lo subrayado que esté seguido, como en el PDF.
    let (offset, thickness) = Face::Regular.metrics().underline;
    for run in line
        .pieces
        .chunk_by(|a, b| a.style.underline == b.style.underline && a.style.size == b.style.size)
    {
        if !run[0].style.underline {
            continue;
        }
        let size = run[0].style.size.points();
        let last = &run[run.len() - 1];
        let end = (last.x + last.width).min(TEXT_WIDTH);
        if end > run[0].x {
            let y = (line.ascent + offset * size) * scale;
            let stroke = egui::Stroke::new((thickness * size * scale).max(1.0), INK);
            let from = corner.x + run[0].x * scale;
            painter.hline(from..=corner.x + end * scale, corner.y + y, stroke);
        }
    }
}
