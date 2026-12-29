//! Edición: cursor, selección, escribir, borrar, dar formato y deshacer. Lo de la hoja, el
//! encabezado y el pie va en `sheet`, y lo de las tablas en `table`.

mod brush;
mod sheet;
mod table;

pub use brush::Brush;
pub use table::TableChange;

use super::color::Color;
use super::fonts::{self, Family};
use super::format::{Align, Format, Length, Reformat};
use super::history::{Change, History, Kind, Tail};
use super::layout::{Extent, Frame, Layout, Point};
use super::list::Marker;
use super::page::{Document, Page, Part};
use super::picture::Picture;
use super::role::Role;
use super::stops::Stops;
use super::table::{next_id, repair, same_cell};
use super::text::{
    Attribute, Char, LINE_BREAK, PAGE_COUNT, PAGE_NUMBER, Paragraph, Position, Size, Style, Text,
    is_field,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;
use unicode_segmentation::UnicodeSegmentation;

/// Hacia dónde se mueve el cursor.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    /// Renglones hacia abajo, o hacia arriba si es negativo.
    Lines(isize),
    /// Esa distancia hacia abajo, o hacia arriba si es negativa. Es para Re Pág y Av Pág.
    Distance(f32),
    LineStart,
    LineEnd,
    ParagraphUp,
    ParagraphDown,
    Start,
    End,
}

/// Uno de los textos del documento, con su cursor.
struct Story {
    text: Text,
    /// En el encabezado y el pie, es el de la hoja en la que se los está escribiendo.
    layout: Layout,
    cursor: Position,
    /// La otra punta de la selección; sin selección es igual al cursor.
    anchor: Position,
}

pub struct Editor {
    /// En el orden de [`Part::ALL`].
    stories: [Story; 3],
    /// En cuál se está escribiendo.
    part: Part,
    /// En qué hoja se está escribiendo el encabezado o el pie.
    band_page: usize,
    page: Page,
    /// Encabezados y pies de cada hoja, a medida que hacen falta. Si no tienen número de
    /// página son todos iguales, y alcanza con el primero.
    bands: RefCell<BTreeMap<(Part, usize), Rc<Layout>>>,
    /// Formato elegido para lo próximo que se escriba.
    typing: Option<Style>,
    /// Columna que se intenta mantener al subir y bajar.
    column: Option<f32>,
    history: History,
    /// Cambia cada vez que cambia algún texto.
    revision: u64,
}

/// Un cambio que se puede deshacer.
struct Edit {
    range: Range<Position>,
    new: Text,
    kind: Kind,
    /// Dónde quedan el cursor y la otra punta, si no es al final de lo nuevo.
    caret: Option<(Position, Position)>,
    /// Marca y formato del párrafo en el que termina, si cambian.
    mark: Option<Style>,
    format: Option<Format>,
    /// La hoja, si cambia.
    page: Option<Page>,
}

impl Edit {
    fn new(range: Range<Position>, new: Text, kind: Kind) -> Self {
        Self {
            range,
            new,
            kind,
            caret: None,
            mark: None,
            format: None,
            page: None,
        }
    }
}

impl Editor {
    pub fn new(document: impl Into<Document>) -> Self {
        let Document {
            body,
            header,
            footer,
            page,
        } = document.into();
        let frame = sheet::body_frame(&page, 0.0, 0.0);
        let story = |text: Text| Story {
            layout: Layout::new(&text, frame),
            text,
            cursor: Position::default(),
            anchor: Position::default(),
        };
        let mut editor = Self {
            stories: [body, header, footer].map(story),
            part: Part::Body,
            band_page: 0,
            page,
            bands: RefCell::default(),
            typing: None,
            column: None,
            history: History::default(),
            revision: 0,
        };
        editor.reflow();
        editor
    }

    fn story(&self, part: Part) -> &Story {
        &self.stories[part as usize]
    }

    fn story_mut(&mut self, part: Part) -> &mut Story {
        &mut self.stories[part as usize]
    }

    /// El texto en el que se está escribiendo.
    pub fn text(&self) -> &Text {
        &self.story(self.part).text
    }

    pub fn layout(&self) -> &Layout {
        &self.story(self.part).layout
    }

    pub fn cursor(&self) -> Position {
        self.story(self.part).cursor
    }

    fn anchor(&self) -> Position {
        self.story(self.part).anchor
    }

    fn set_caret(&mut self, cursor: Position, anchor: Position) {
        let story = self.story_mut(self.part);
        (story.cursor, story.anchor) = (cursor, anchor);
    }

    fn caret_ends(&self) -> (Position, Position) {
        (self.cursor(), self.anchor())
    }

    /// Lo seleccionado, en orden. Vacío si no hay nada.
    pub fn selection(&self) -> Range<Position> {
        self.cursor().min(self.anchor())..self.cursor().max(self.anchor())
    }

    pub fn has_selection(&self) -> bool {
        self.cursor() != self.anchor()
    }

    /// Una copia de lo seleccionado. Una parte de una sola celda es texto común; si abarca
    /// varias, es una tabla.
    pub fn selected(&self) -> Text {
        let mut text = self.text().slice(self.selection());
        let first = text.paragraphs()[0].format;
        if text
            .paragraphs()
            .iter()
            .all(|p| same_cell(&p.format, &first))
        {
            text.edit(|_, p| p.format.cell = None);
        }
        text
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_modified(&self) -> bool {
        self.history.is_modified()
    }

    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
    }

    /// No está guardado: se recuperó después de un cierre inesperado.
    pub fn mark_changed(&mut self) {
        self.history.mark_changed();
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    // --- Cambios ---------------------------------------------------------------------------

    /// Pone un texto en un lugar y rehace solo los renglones que hagan falta. `tail` es la
    /// marca y el formato nuevos del párrafo en el que termina.
    fn put(&mut self, part: Part, range: Range<Position>, new: &Text, tail: Option<Tail>) {
        self.revision += 1;
        let story = self.story_mut(part);
        story.text.replace(range.clone(), new);
        if let Some(Tail { mark, format }) = tail {
            let end = new.end_from(range.start);
            story.text.set_mark(end.paragraph, mark);
            story.text.set_format(end.paragraph, format);
        }
        let old = range.start.paragraph..range.end.paragraph + 1;
        let pages = story.layout.page_count();
        story
            .layout
            .update(&story.text, old, new.paragraphs().len());
        if part != Part::Body {
            self.reflow();
        } else if self.story(part).layout.page_count() != pages {
            self.update_fields();
        }
    }

    fn change(&mut self, edit: Edit) {
        let edit = self.keep_cells(edit);
        self.change_in(self.part, edit);
    }

    /// Un cambio que conserva los párrafos: solo su aspecto, o sus letras.
    fn change_look(&mut self, edit: Edit) {
        self.change_in(self.part, edit);
    }

    /// Hace un cambio en cualquiera de los textos. El cursor solo se mueve si es en el que se
    /// está escribiendo.
    fn change_in(&mut self, part: Part, edit: Edit) {
        let Edit { range, new, .. } = edit;
        let story = self.story(part);
        let removed = story.text.slice(range.clone());
        let first = &story.text.paragraphs()[range.start.paragraph];
        let last = &story.text.paragraphs()[range.end.paragraph];
        // Al unir dos párrafos queda el formato del primero, salvo que estuviera vacío.
        let joins = range.start.paragraph != range.end.paragraph && new.paragraphs().len() == 1;
        let joined = joins.then_some(Format {
            page_break: first.format.page_break,
            ..if first.chars.is_empty() {
                last.format
            } else {
                first.format
            }
        });
        let old = Tail {
            mark: last.mark,
            format: last.format,
        };
        let tail = Tail {
            mark: edit.mark.unwrap_or(old.mark),
            format: edit.format.or(joined).unwrap_or(old.format),
        };
        let tail = (tail != old).then_some((old, tail));
        let page = edit
            .page
            .filter(|p| *p != self.page)
            .map(|p| (self.page, p));
        let end = new.end_from(range.start);
        let after = edit.caret.unwrap_or((end, end));
        if removed != new || tail.is_some() || page.is_some() {
            let before = (story.cursor, story.anchor);
            if let Some((_, page)) = page {
                self.page = page;
            }
            self.put(part, range.clone(), &new, tail.map(|t| t.1));
            if page.is_some() {
                self.reflow();
            }
            self.history.push(Change {
                part,
                home: self.part,
                start: range.start,
                removed,
                inserted: new,
                tail,
                page,
                before,
                after,
                kind: edit.kind,
            });
        }
        let story = self.story_mut(part);
        (story.cursor, story.anchor) = after;
        self.column = None;
    }

    /// Los próximos ajustes se deshacen aparte de los que ya se hicieron.
    pub fn seal(&mut self) {
        self.history.seal();
    }

    pub fn undo(&mut self) {
        if let Some(change) = self.history.undo() {
            let range = change.start..change.inserted.end_from(change.start);
            let (new, caret) = (change.removed.clone(), change.before);
            let (tail, page) = (change.tail.map(|t| t.0), change.page.map(|p| p.0));
            let (part, home) = (change.part, change.home);
            self.apply(part, range, &new, tail, page);
            self.jump(part, home, caret);
        }
    }

    pub fn redo(&mut self) {
        if let Some(change) = self.history.redo() {
            let range = change.start..change.removed.end_from(change.start);
            let (new, caret) = (change.inserted.clone(), change.after);
            let (tail, page) = (change.tail.map(|t| t.1), change.page.map(|p| p.1));
            let (part, home) = (change.part, change.home);
            self.apply(part, range, &new, tail, page);
            self.jump(part, home, caret);
        }
    }

    fn apply(
        &mut self,
        part: Part,
        range: Range<Position>,
        new: &Text,
        tail: Option<Tail>,
        page: Option<Page>,
    ) {
        if let Some(page) = page {
            self.page = page;
        }
        self.put(part, range, new, tail);
        if page.is_some() {
            self.reflow();
        }
    }

    /// Lleva el cursor a donde se hizo un cambio.
    fn jump(&mut self, part: Part, home: Part, (cursor, anchor): (Position, Position)) {
        let story = self.story_mut(part);
        (story.cursor, story.anchor) = (cursor, anchor);
        let home = if self.page.has(home) {
            home
        } else {
            Part::Body
        };
        if home != self.part {
            self.part = home;
            self.update_fields();
        }
        self.typing = None;
        self.column = None;
    }

    /// Escribe reemplazando lo seleccionado, con el formato actual.
    pub fn insert(&mut self, text: &str) {
        let new = Text::plain(text, self.style()).formatted(self.start_format());
        let one_line = new.paragraphs().len() == 1 && !text.contains(LINE_BREAK);
        if new.is_empty() && !self.has_selection() {
            return;
        }
        let kind = if one_line && !self.has_selection() {
            Kind::Typing
        } else {
            Kind::Single
        };
        self.change(Edit::new(self.selection(), new, kind));
    }

    /// Pone un símbolo. Si la tipografía del texto no lo tiene, va con otra, y lo que se escriba
    /// después sigue como estaba.
    pub fn insert_symbol(&mut self, ch: char) {
        let style = self.style();
        let family = if fonts::has(style, ch) {
            style.family
        } else {
            fonts::family_with(ch).unwrap_or(style.family)
        };
        let own = Style { family, ..style };
        let text = Text::plain(ch.encode_utf8(&mut [0; 4]), own);
        let new = text.formatted(self.start_format());
        if new.is_empty() {
            return;
        }
        self.change(Edit::new(self.selection(), new, Kind::Single));
        self.typing = Some(style);
    }

    /// Pega texto. Se deshace en un solo paso.
    pub fn paste(&mut self, mut new: Text) {
        if new.is_empty() {
            return;
        }
        // Los campos solo sirven en el encabezado y el pie.
        if self.part == Part::Body && new.has_fields() {
            new.edit(|_, p| p.chars.retain(|c| !is_field(c.ch)));
        }
        let start = self.selection().start;
        let own = self.start_format();
        if own.cell.is_some() {
            // Una tabla no puede ir adentro de otra: quedan sus párrafos.
            new.edit(|_, p| p.format.cell = own.cell);
        } else {
            let mut paragraphs = new.paragraphs().to_vec();
            let is_cell = |p: Option<&Paragraph>| p.is_some_and(|p| p.format.cell.is_some());
            let plain = |format| Paragraph {
                format,
                ..Paragraph::new(Vec::new(), self.style())
            };
            // Las letras que hay antes y después quedan afuera de la tabla.
            if is_cell(paragraphs.first()) && start.offset > 0 {
                paragraphs.insert(0, plain(own));
            }
            if is_cell(paragraphs.last()) {
                paragraphs.push(plain(own.following()));
            }
            let mut next = next_id(self.text().paragraphs());
            new = Text::new(repair(paragraphs, &mut next));
        }
        // En medio de un párrafo, lo que quede en él conserva su formato.
        if start.offset > 0 {
            new.set_format(0, own);
        }
        let end_style = new.chars().last().map(|c| c.style);
        self.change(Edit::new(self.selection(), new, Kind::Single));
        self.typing = end_style;
    }

    /// Pone una imagen, achicada si no entra en la hoja, y la deja seleccionada.
    pub fn insert_picture(&mut self, picture: Picture) {
        let (width, height) = self.room();
        let char = Char::picture(picture.within(width, height), self.style());
        let new = Paragraph {
            format: self.start_format(),
            ..Paragraph::new(vec![char], self.style())
        };
        let start = self.selection().start;
        self.change(Edit::new(
            self.selection(),
            Text::new(vec![new]),
            Kind::Single,
        ));
        self.place(start, false);
        self.place(Position::new(start.paragraph, start.offset + 1), true);
    }

    /// La imagen seleccionada, si no hay nada más.
    pub fn picture(&self) -> Option<Picture> {
        let Range { start, end } = self.selection();
        if start.paragraph != end.paragraph || start.offset + 1 != end.offset {
            return None;
        }
        self.text().paragraphs()[start.paragraph].chars[start.offset].picture
    }

    pub fn resize_picture(&mut self, width: Length, height: Length, adjusting: bool) {
        if let Some(picture) = self.picture() {
            let range = self.selection();
            let mut new = self.text().slice(range.clone());
            new.edit(|_, p| p.chars[0].picture = Some(picture.sized(width, height)));
            self.change_look(Edit {
                caret: Some(self.caret_ends()),
                ..Edit::new(range, new, adjusting_kind(adjusting))
            });
        }
    }

    pub fn paste_plain(&mut self, text: &str) {
        let new = Text::plain(text, self.style()).formatted(self.start_format());
        self.paste(new);
    }

    /// Empieza otro párrafo, que sigue con el mismo formato. Después de un título viene texto
    /// normal, y en un renglón vacío de una lista, la lista termina.
    pub fn new_paragraph(&mut self) {
        let Range { start, end } = self.selection();
        let first = &self.text().paragraphs()[start.paragraph];
        let (format, empty) = (first.format, first.chars.is_empty());
        if let Some(list) = format.list
            && empty
            && !self.has_selection()
        {
            return if list.level > 0 {
                self.reformat(Reformat::Indent(false), false);
            } else {
                self.reformat(Reformat::List(None), false);
            };
        }
        if self.starts_table(start) && !self.has_selection() {
            // Delante de una tabla no habría otra forma de escribir.
            let text = self.text().paragraphs()[start.paragraph].clone();
            let new = Text::new(vec![
                Paragraph::default(),
                Paragraph {
                    chars: Vec::new(),
                    ..text
                },
            ]);
            self.change(Edit {
                caret: Some((start, start)),
                ..Edit::new(start..start, new, Kind::Single)
            });
            return;
        }
        let mut style = self.style();
        let mut next = format.following();
        let at_end = end == Position::new(end.paragraph, self.length(end.paragraph));
        if format.role != Role::Text && at_end && start.offset > 0 {
            let place = next;
            (style, next) = self.body_look(start.paragraph);
            next = next.placed_as(place);
        }
        let new = Text::new(vec![
            Paragraph {
                format,
                ..Paragraph::new(Vec::new(), self.style())
            },
            Paragraph {
                format: next,
                ..Paragraph::new(Vec::new(), style)
            },
        ]);
        self.change(Edit {
            mark: Some(style),
            format: Some(next),
            ..Edit::new(start..end, new, Kind::Single)
        });
        self.typing = Some(style);
    }

    fn length(&self, paragraph: usize) -> usize {
        self.text().paragraphs()[paragraph].chars.len()
    }

    /// Cómo es el texto normal de este documento: como el del párrafo más cercano.
    fn body_look(&self, near: usize) -> (Style, Format) {
        let paragraphs = self.text().paragraphs();
        let common = |p: &&Paragraph| {
            p.format.role == Role::Text && p.format.list.is_none() && !p.chars.is_empty()
        };
        let before = paragraphs[..near].iter().rev().find(common);
        let after = || paragraphs[near + 1..].iter().find(common);
        let Some(found) = before.or_else(after) else {
            return (Role::Text.style(), Role::Text.format());
        };
        let (letter, format) = (found.chars[0].style, found.format);
        let style = Style {
            size: letter.size,
            family: letter.family,
            ..Style::default()
        };
        // Una frase centrada o corrida es una excepción; lo demás es del documento.
        let format = Format {
            align: match format.align {
                Align::Center | Align::Right => Align::Left,
                align => align,
            },
            left: Length::ZERO,
            right: Length::ZERO,
            stops: Stops::default(),
            ..format.following()
        };
        (style, format)
    }

    /// Tab, o Mayús+Tab si no es `forward`. Al principio de un lugar de una lista, o con varios
    /// párrafos seleccionados, cambia de nivel; si no, es una tabulación.
    pub fn tab(&mut self, forward: bool) {
        let Range { start, end } = self.selection();
        let listed = self.common_format(|f| f.list.is_some()) == Some(true);
        let several = start.paragraph != end.paragraph;
        if self.start_format().cell.is_some() && !(listed && start.offset == 0) {
            self.next_cell(forward);
        } else if several || listed && (start.offset == 0 || !forward) {
            self.reformat(Reformat::Indent(forward), false);
        } else if forward {
            self.insert("\t");
        }
    }

    /// Pasa al renglón de abajo sin cambiar de párrafo.
    pub fn line_break(&mut self) {
        let style = self.style();
        let line_break = Char::new(LINE_BREAK, style);
        let new = Text::new(vec![Paragraph::new(vec![line_break], style)]);
        self.change(Edit::new(self.selection(), new, Kind::Single));
    }

    /// Borra lo seleccionado o, si no hay nada, hasta donde llevaría ese movimiento.
    pub fn erase(&mut self, motion: Motion) {
        let (range, kind) = if self.has_selection() {
            (self.selection(), Kind::Single)
        } else {
            let format = self.start_format();
            if matches!(motion, Motion::Left | Motion::WordLeft) && self.cursor().offset == 0 {
                // Antes de unirlo al anterior, le saca lo que tenga adelante.
                if format.list.is_some() {
                    return self.reformat(Reformat::List(None), false);
                }
                if format.page_break {
                    return self.reformat(Reformat::PageBreak(false), false);
                }
            }
            let to = self.target(motion);
            let range = self.cursor().min(to)..self.cursor().max(to);
            if !self.can_join(&range) {
                return;
            }
            (range, Kind::Erasing)
        };
        if range.start == range.end {
            return;
        }
        // Que lo próximo que se escriba siga con el formato de lo que se borró.
        let removed = self.text().slice(range.clone());
        let style = removed.chars().next().map(|c| c.style);
        // Si el párrafo queda vacío, ese formato pasa a ser el suyo.
        let paragraphs = self.text().paragraphs();
        let rest = paragraphs[range.end.paragraph].chars.len() - range.end.offset;
        let empty = range.start.offset == 0 && rest == 0;
        let first = paragraphs[range.start.paragraph].mark;
        let crosses = self.crosses_cells(&range);
        let mark = (empty && !crosses).then(|| style.unwrap_or(first));
        self.change(Edit {
            mark,
            ..Edit::new(range, Text::default(), kind)
        });
        self.typing = style;
    }

    // --- Formato ---------------------------------------------------------------------------

    /// Formato con el que se va a escribir.
    pub fn style(&self) -> Style {
        if let Some(style) = self.typing {
            return style;
        }
        let start = self.selection().start;
        let paragraph = &self.text().paragraphs()[start.paragraph];
        // Al reemplazar una selección se conserva su formato; si no, sigue el de la letra
        // anterior o, al principio del párrafo, el de la que está después.
        let index = if self.has_selection() && start.offset < paragraph.chars.len() {
            start.offset
        } else {
            start.offset.saturating_sub(1)
        };
        let found = paragraph.chars.get(index).map(|c| c.style);
        found.unwrap_or(paragraph.mark)
    }

    /// Estilos de lo seleccionado: los de sus letras y los de los párrafos vacíos.
    fn selected_styles(&self) -> impl Iterator<Item = Style> {
        let Range { start, end } = self.selection();
        let paragraphs = self.text().paragraphs()[start.paragraph..=end.paragraph].iter();
        paragraphs.enumerate().flat_map(move |(i, paragraph)| {
            let count = paragraph.chars.len();
            let from = if i == 0 { start.offset } else { 0 };
            let last = start.paragraph + i == end.paragraph;
            let to = if last { end.offset } else { count };
            let mark = (count == 0).then_some(paragraph.mark);
            let chars = paragraph.chars[from..to].iter();
            chars.map(|c| c.style).chain(mark)
        })
    }

    /// Si el botón de ese formato va marcado.
    pub fn is_on(&self, attribute: Attribute) -> bool {
        if self.has_selection() {
            let mut styles = self.selected_styles().peekable();
            styles.peek().is_some() && styles.all(|s| s.has(attribute))
        } else {
            self.style().has(attribute)
        }
    }

    /// Lo que tienen en común los estilos de lo seleccionado; `None` si no coinciden.
    fn common<T: PartialEq>(&self, part: impl Fn(Style) -> T) -> Option<T> {
        let own = part(self.style());
        if !self.has_selection() {
            return Some(own);
        }
        let mut parts = self.selected_styles().map(part);
        let first = parts.next().unwrap_or(own);
        parts.all(|p| p == first).then_some(first)
    }

    /// Tamaño de la letra; `None` si en lo seleccionado hay varios.
    pub fn size(&self) -> Option<Size> {
        self.common(|s| s.size)
    }

    /// Tipografía; `None` si en lo seleccionado hay varias.
    pub fn family(&self) -> Option<Family> {
        self.common(|s| s.family)
    }

    /// Color de la letra, que puede ser el automático (`Some(None)`); `None` si hay varios.
    pub fn color(&self) -> Option<Option<Color>> {
        self.common(|s| s.color)
    }

    pub fn highlight(&self) -> Option<Option<Color>> {
        self.common(|s| s.highlight)
    }

    /// Cambia el estilo de lo seleccionado o, si no hay nada, de lo que se escriba.
    fn restyle(&mut self, kind: Kind, change: impl Fn(Style) -> Style) {
        let range = self.selection();
        let last = &self.text().paragraphs()[range.end.paragraph];
        let (empty, mark) = (last.chars.is_empty(), last.mark);
        let new = self.text().slice(range.clone());
        if self.has_selection() {
            self.change_look(Edit {
                caret: Some(self.caret_ends()),
                mark: empty.then(|| change(mark)),
                ..Edit::new(range, new.restyled(&change), kind)
            });
            self.typing = None;
        } else if empty {
            self.change_look(Edit {
                mark: Some(change(self.style())),
                ..Edit::new(range, new, kind)
            });
            self.typing = None;
        } else {
            self.typing = Some(change(self.style()));
        }
    }

    /// Pone o quita un formato.
    pub fn toggle(&mut self, attribute: Attribute) {
        let on = !self.is_on(attribute);
        self.restyle(Kind::Single, |style| style.with(attribute, on));
    }

    pub fn set_family(&mut self, family: Family) {
        self.restyle(Kind::Single, |style| Style { family, ..style });
    }

    pub fn set_size(&mut self, size: Size) {
        self.restyle(Kind::Single, |style| Style { size, ..style });
    }

    /// `adjusting`: se está probando, por ejemplo al arrastrar en una paleta.
    pub fn set_color(&mut self, color: Option<Color>, adjusting: bool) {
        self.restyle(adjusting_kind(adjusting), |style| Style { color, ..style });
    }

    pub fn set_highlight(&mut self, highlight: Option<Color>, adjusting: bool) {
        self.restyle(adjusting_kind(adjusting), |style| Style {
            highlight,
            ..style
        });
    }

    /// Agranda o achica. Si hay varios tamaños, cada uno cambia al que le sigue.
    pub fn step_size(&mut self, bigger: bool) {
        self.restyle(Kind::Single, |style| Style {
            size: style.size.step(bigger),
            ..style
        });
    }

    // --- Formato de los párrafos -------------------------------------------------------------

    /// El del primer párrafo seleccionado, o el del cursor.
    pub fn start_format(&self) -> Format {
        self.text().paragraphs()[self.selection().start.paragraph].format
    }

    /// Lo que tienen en común los párrafos seleccionados; `None` si no coinciden.
    pub fn common_format<T: PartialEq>(&self, part: impl Fn(Format) -> T) -> Option<T> {
        let Range { start, end } = self.selection();
        let selected = &self.text().paragraphs()[start.paragraph..=end.paragraph];
        let mut parts = selected.iter().map(|p| part(p.format));
        let first = parts.next()?;
        parts.all(|p| p == first).then_some(first)
    }

    /// Cambia el formato de los párrafos seleccionados, o del que tiene el cursor.
    pub fn reformat(&mut self, change: Reformat, adjusting: bool) {
        let Range { start, end } = self.selection();
        // Alcanza con el principio de cada uno: las letras no cambian.
        let range = Position::new(start.paragraph, 0)..Position::new(end.paragraph, 0);
        let mut new = self.text().slice(range.clone());
        // Un salto de página o un número para empezar valen solo para el primero.
        let only_first = matches!(change, Reformat::PageBreak(_) | Reformat::Start(_));
        // El último, de la misma forma que los demás: su formato va aparte.
        let mut previous: Vec<Format> = Vec::new();
        for (i, paragraph) in self.text().paragraphs().iter().enumerate() {
            if i > end.paragraph {
                break;
            }
            let mut format = paragraph.format;
            if i == start.paragraph || i > start.paragraph && !only_first {
                format = change.apply(format);
                if let (Reformat::Indent(_), Some(list)) = (change, &mut format.list) {
                    // Con la misma marca que los que ya están en ese nivel.
                    let above = previous.iter().rev().map_while(|f| f.list);
                    let same = above
                        .take_while(|l| l.level >= list.level)
                        .find(|l| l.level == list.level);
                    if let Some(same) = same {
                        list.marker = same.marker;
                    }
                }
            }
            previous.push(format);
        }
        new.edit(|i, p| p.format = previous[start.paragraph + i]);
        self.change_look(Edit {
            caret: Some(self.caret_ends()),
            format: Some(previous[end.paragraph]),
            ..Edit::new(range, new, adjusting_kind(adjusting))
        });
    }

    /// Pone los párrafos seleccionados en una lista o, si ya están en una igual, los saca.
    pub fn toggle_list(&mut self, marker: Marker) {
        let on = self.common_format(|f| f.list.map(|l| l.marker)) == Some(Some(marker));
        self.reformat(Reformat::List((!on).then_some(marker)), false);
    }

    /// Cambia los párrafos enteros que toca la selección, letras incluidas.
    fn rewrite(&mut self, change: impl Fn(usize, &mut Paragraph)) {
        let Range { start, end } = self.selection();
        let count = self.length(end.paragraph);
        let range = Position::new(start.paragraph, 0)..Position::new(end.paragraph, count);
        let mut new = self.text().slice(range.clone());
        new.edit(|i, paragraph| change(start.paragraph + i, paragraph));
        let last = &new.paragraphs()[end.paragraph - start.paragraph];
        let (mark, format) = (last.mark, last.format);
        self.change_look(Edit {
            caret: Some(self.caret_ends()),
            mark: Some(mark),
            format: Some(format),
            ..Edit::new(range, new, Kind::Single)
        });
        self.typing = None;
    }

    /// Le da un estilo a los párrafos seleccionados. Se conserva lo que se haya marcado a
    /// mano, como una palabra en cursiva o resaltada.
    pub fn set_role(&mut self, role: Role) {
        let looks: Vec<(Style, Format)> = if role == Role::Text {
            let Range { start, end } = self.selection();
            let look = |i| self.body_look(i);
            (start.paragraph..=end.paragraph).map(look).collect()
        } else {
            vec![(role.style(), role.format()); 1]
        };
        let first = self.selection().start.paragraph;
        self.rewrite(|i, paragraph| {
            let old = paragraph.format.role;
            if old == role && role == Role::Text {
                return;
            }
            let (style, format) = looks[(i - first).min(looks.len() - 1)];
            let was = old.style();
            let change = |s: Style| Style {
                size: style.size,
                family: style.family,
                color: style.color,
                bold: if was.bold == style.bold {
                    s.bold
                } else {
                    style.bold
                },
                italic: if was.italic == style.italic {
                    s.italic
                } else {
                    style.italic
                },
                ..s
            };
            paragraph.mark = change(paragraph.mark);
            for c in &mut paragraph.chars {
                c.style = change(c.style);
            }
            paragraph.format = format.placed_as(paragraph.format);
        });
    }

    /// Deja las letras seleccionadas como corresponde al estilo de su párrafo. Los párrafos
    /// que quedan enteros adentro, o el del cursor si no hay nada seleccionado, vuelven también
    /// a su alineación, espacios y sangrías.
    pub fn clear_format(&mut self) {
        let Range { start, end } = self.selection();
        let whole = !self.has_selection();
        let last = self.length(end.paragraph);
        let (caret, multiple) = (self.caret_ends(), start.paragraph != end.paragraph);
        self.rewrite(|i, paragraph| {
            let style = paragraph.format.role.style();
            let from = if whole || i > start.paragraph {
                0
            } else {
                start.offset
            };
            let count = paragraph.chars.len();
            let to = if whole || i < end.paragraph {
                count
            } else {
                end.offset
            };
            for c in &mut paragraph.chars[from..to] {
                c.style = style;
            }
            let entire = from == 0 && (to == count && (i < end.paragraph || end.offset == last));
            if whole || entire && (count > 0 || multiple) {
                paragraph.mark = style;
                let common = paragraph.format.role.format();
                paragraph.format = common.placed_as(paragraph.format);
            }
        });
        self.set_caret(caret.0, caret.1);
    }

    /// Lo que se escriba desde acá va en una hoja nueva.
    pub fn page_break(&mut self) {
        if self.part != Part::Body || self.start_format().cell.is_some() {
            return;
        }
        let Range { start, end } = self.selection();
        let style = self.style();
        let format = self.start_format();
        let next = Format {
            page_break: true,
            ..format.following()
        };
        let new = Text::new(vec![Paragraph::new(Vec::new(), style); 2]).formatted(format);
        self.change(Edit {
            mark: Some(style),
            format: Some(next),
            ..Edit::new(start..end, new, Kind::Single)
        });
        self.typing = Some(style);
    }

    /// Lugar del cursor (la punta de arriba) y su alto: el de lo que se escriba, sin pasarse
    /// del renglón.
    pub fn caret(&self) -> (Point, f32) {
        let line = self.layout().line_extent(self.cursor());
        let extent = Extent::of(self.style()).within(line);
        let mut point = self.layout().baseline(self.cursor());
        point.y -= extent.ascent;
        if self.part != Part::Body {
            point.page = self.band_page;
        }
        (point, extent.height())
    }

    // --- Cursor ----------------------------------------------------------------------------

    /// Lleva el cursor a un lugar; con `select`, la selección se extiende hasta ahí.
    pub fn place(&mut self, to: Position, select: bool) {
        let to = self.text().clamp(to);
        let anchor = if select { self.anchor() } else { to };
        if (to, anchor) != self.caret_ends() {
            self.history.seal();
            self.typing = None;
        }
        self.set_caret(to, anchor);
        self.column = None;
    }

    pub fn move_cursor(&mut self, motion: Motion, select: bool) {
        // Con algo seleccionado, las flechas van a la punta de ese lado.
        if self.has_selection() && !select {
            let Range { start, end } = self.selection();
            match motion {
                Motion::Left => return self.place(start, false),
                Motion::Right => return self.place(end, false),
                _ => {}
            }
        }
        let vertical = matches!(motion, Motion::Lines(_) | Motion::Distance(_));
        let column = vertical.then(|| self.current_column());
        self.column = column;
        let to = self.target(motion);
        self.place(to, select);
        self.column = column;
    }

    fn current_column(&self) -> f32 {
        self.column
            .unwrap_or_else(|| self.layout().baseline(self.cursor()).x)
    }

    /// A dónde lleva un movimiento.
    fn target(&self, motion: Motion) -> Position {
        let Position { paragraph, offset } = self.cursor();
        let chars = &self.text().paragraphs()[paragraph].chars;
        let count = self.text().paragraphs().len();
        match motion {
            Motion::Left | Motion::WordLeft if offset == 0 => {
                if paragraph == 0 {
                    return self.cursor();
                }
                let previous = &self.text().paragraphs()[paragraph - 1];
                Position::new(paragraph - 1, previous.chars.len())
            }
            Motion::Right | Motion::WordRight if offset == chars.len() => {
                if paragraph + 1 == count {
                    return self.cursor();
                }
                Position::new(paragraph + 1, 0)
            }
            Motion::Left => {
                let boundaries = boundaries(chars);
                let previous = boundaries.into_iter().rev().find(|&b| b < offset);
                Position::new(paragraph, previous.unwrap_or(0))
            }
            Motion::Right => {
                let next = boundaries(chars).into_iter().find(|&b| b > offset);
                Position::new(paragraph, next.unwrap_or(chars.len()))
            }
            Motion::WordLeft => {
                let mut i = offset;
                while i > 0 && class(chars[i - 1]) == Class::Space {
                    i -= 1;
                }
                let kind = i.checked_sub(1).map(|i| class(chars[i]));
                while i > 0 && Some(class(chars[i - 1])) == kind {
                    i -= 1;
                }
                Position::new(paragraph, i)
            }
            Motion::WordRight => {
                let mut i = offset;
                let kind = class(chars[i]);
                while i < chars.len() && class(chars[i]) == kind {
                    i += 1;
                }
                while i < chars.len() && class(chars[i]) == Class::Space {
                    i += 1;
                }
                Position::new(paragraph, i)
            }
            Motion::Lines(delta) => {
                let x = self.current_column();
                let mut to = self.cursor();
                for _ in 0..delta.unsigned_abs() {
                    match self.layout().step(to, delta > 0, x) {
                        Some(next) => to = next,
                        // En el primer renglón, subir lleva al principio; en el último, bajar
                        // lleva al final.
                        None if delta < 0 => return Position::default(),
                        None => return self.text().end(),
                    }
                }
                to
            }
            Motion::Distance(distance) => {
                let x = self.current_column();
                let to = self.layout().jump(self.cursor(), distance, x);
                if self.layout().line_of(to) == self.layout().line_of(self.cursor()) {
                    // Ya está en la punta, o el renglón es más alto que la pantalla.
                    self.target(Motion::Lines(distance.signum() as isize))
                } else {
                    to
                }
            }
            Motion::LineStart => self.layout().line_bounds(self.cursor()).0,
            Motion::LineEnd => self.layout().line_bounds(self.cursor()).1,
            Motion::ParagraphUp => {
                let up = usize::from(offset == 0);
                Position::new(paragraph.saturating_sub(up), 0)
            }
            Motion::ParagraphDown => {
                if paragraph + 1 == count {
                    self.text().end()
                } else {
                    Position::new(paragraph + 1, 0)
                }
            }
            Motion::Start => Position::default(),
            Motion::End => self.text().end(),
        }
    }

    /// Selecciona todo. En una tabla, primero lo que hay en la celda.
    pub fn select_all(&mut self) {
        let cell = self.cell_range(self.cursor().paragraph);
        let all = Position::default()..self.text().end();
        let range = cell.filter(|c| *c != self.selection()).unwrap_or(all);
        self.place(range.start, false);
        self.place(range.end, true);
    }

    pub fn select(&mut self, range: Range<Position>) {
        self.place(range.start, false);
        self.place(range.end, true);
    }

    /// Reemplaza todos esos pedazos, que van en orden, por el mismo texto. Cada uno conserva
    /// el aspecto que tenía, y se deshace todo junto.
    pub fn replace_all(&mut self, found: &[Range<Position>], text: &str) {
        let (Some(first), Some(last)) = (found.first(), found.last()) else {
            return;
        };
        let (start, end) = (first.start, last.end);
        let mut new = self.text().slice(start..end);
        let plain = Text::plain(text, Style::default());
        let letters: Vec<char> = plain.chars().map(|c| c.ch).collect();
        new.edit(|i, paragraph| {
            let i = i + start.paragraph;
            // El primero empieza en la primera aparición, y no en su principio.
            let skipped = if i == start.paragraph {
                start.offset
            } else {
                0
            };
            let from = found.partition_point(|r| r.start.paragraph < i);
            let to = found.partition_point(|r| r.start.paragraph <= i);
            for range in found[from..to].iter().rev() {
                let range = range.start.offset - skipped..range.end.offset - skipped;
                let style = paragraph.chars[range.start].style;
                let letters = letters.iter().map(|ch| Char::new(*ch, style));
                paragraph.chars.splice(range, letters);
            }
        });
        self.change_look(Edit {
            caret: Some((start, start)),
            ..Edit::new(start..end, new, Kind::Single)
        });
        self.typing = None;
    }

    pub fn select_word(&mut self, at: Position) {
        let at = self.text().clamp(at);
        let chars = &self.text().paragraphs()[at.paragraph].chars;
        // En el borde de una palabra se prefiere la palabra, no el espacio.
        let is_word = |i: usize| chars.get(i).is_some_and(|c| class(*c) == Class::Word);
        let index = if !is_word(at.offset) && at.offset > 0 && is_word(at.offset - 1) {
            at.offset - 1
        } else {
            at.offset
        };
        let Some(&c) = chars.get(index) else {
            return self.place(at, false);
        };
        let kind = class(c);
        let (mut start, mut end) = (index, index);
        while start > 0 && class(chars[start - 1]) == kind {
            start -= 1;
        }
        while end < chars.len() && class(chars[end]) == kind {
            end += 1;
        }
        self.place(Position::new(at.paragraph, start), false);
        self.place(Position::new(at.paragraph, end), true);
    }

    pub fn select_paragraph(&mut self, at: Position) {
        let at = self.text().clamp(at);
        let end = self.text().paragraphs()[at.paragraph].chars.len();
        self.place(Position::new(at.paragraph, 0), false);
        self.place(Position::new(at.paragraph, end), true);
    }
}

fn adjusting_kind(adjusting: bool) -> Kind {
    if adjusting {
        Kind::Adjusting
    } else {
        Kind::Single
    }
}

/// Lugares en los que puede parar el cursor: nunca en medio de un emoji compuesto.
fn boundaries(chars: &[Char]) -> Vec<usize> {
    let text: String = chars.iter().map(|c| c.ch).collect();
    let mut offset = 0;
    let mut result = vec![0];
    for grapheme in text.graphemes(true) {
        offset += grapheme.chars().count();
        result.push(offset);
    }
    result
}

#[derive(Clone, Copy, PartialEq)]
enum Class {
    Word,
    Space,
    Other,
}

fn class(c: Char) -> Class {
    if c.ch.is_whitespace() {
        Class::Space
    } else if c.ch.is_alphanumeric() || c.ch == '_' {
        Class::Word
    } else {
        Class::Other
    }
}

#[cfg(test)]
mod tests;
