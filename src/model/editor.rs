//! Edición: cursor, selección, escribir, borrar, dar formato y deshacer.

use super::fonts::Family;
use super::history::{Change, History, Kind};
use super::layout::{Extent, Layout, Point};
use super::text::{Attribute, Char, LINE_BREAK, Paragraph, Position, Size, Style, Text};
use std::ops::Range;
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

pub struct Editor {
    text: Text,
    layout: Layout,
    cursor: Position,
    /// La otra punta de la selección; sin selección es igual al cursor.
    anchor: Position,
    /// Formato elegido para lo próximo que se escriba.
    typing: Option<Style>,
    /// Columna que se intenta mantener al subir y bajar.
    column: Option<f32>,
    history: History,
}

impl Editor {
    pub fn new(text: Text) -> Self {
        Self {
            layout: Layout::new(&text),
            text,
            cursor: Position::default(),
            anchor: Position::default(),
            typing: None,
            column: None,
            history: History::default(),
        }
    }

    pub fn text(&self) -> &Text {
        &self.text
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn cursor(&self) -> Position {
        self.cursor
    }

    /// Lo seleccionado, en orden. Vacío si no hay nada.
    pub fn selection(&self) -> Range<Position> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }

    pub fn has_selection(&self) -> bool {
        self.cursor != self.anchor
    }

    pub fn selected(&self) -> Text {
        self.text.slice(self.selection())
    }

    pub fn is_modified(&self) -> bool {
        self.history.is_modified()
    }

    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    // --- Cambios ---------------------------------------------------------------------------

    /// Pone un texto en un lugar y rehace solo los renglones que hagan falta. `mark` es la
    /// marca nueva del párrafo en el que termina.
    fn put(&mut self, range: Range<Position>, new: &Text, mark: Option<Style>) {
        self.text.replace(range.clone(), new);
        if let Some(mark) = mark {
            let end = new.end_from(range.start);
            self.text.set_mark(end.paragraph, mark);
        }
        let old = range.start.paragraph..range.end.paragraph + 1;
        self.layout.update(&self.text, old, new.paragraphs().len());
    }

    /// Un cambio que se puede deshacer. `caret` es dónde quedan el cursor y la otra punta.
    fn change(
        &mut self,
        range: Range<Position>,
        new: Text,
        kind: Kind,
        caret: Option<(Position, Position)>,
        mark: Option<Style>,
    ) {
        let removed = self.text.slice(range.clone());
        let old = self.text.paragraphs()[range.end.paragraph].mark;
        let mark = mark.filter(|m| *m != old).map(|m| (old, m));
        let end = new.end_from(range.start);
        let after = caret.unwrap_or((end, end));
        if removed != new || mark.is_some() {
            self.put(range.clone(), &new, mark.map(|m| m.1));
            self.history.push(Change {
                start: range.start,
                removed,
                inserted: new,
                mark,
                before: (self.cursor, self.anchor),
                after,
                kind,
            });
        }
        (self.cursor, self.anchor) = after;
        self.column = None;
    }

    pub fn undo(&mut self) {
        if let Some(change) = self.history.undo() {
            let range = change.start..change.inserted.end_from(change.start);
            let (new, caret) = (change.removed.clone(), change.before);
            let mark = change.mark.map(|m| m.0);
            self.put(range, &new, mark);
            self.jump(caret);
        }
    }

    pub fn redo(&mut self) {
        if let Some(change) = self.history.redo() {
            let range = change.start..change.removed.end_from(change.start);
            let (new, caret) = (change.inserted.clone(), change.after);
            let mark = change.mark.map(|m| m.1);
            self.put(range, &new, mark);
            self.jump(caret);
        }
    }

    fn jump(&mut self, (cursor, anchor): (Position, Position)) {
        (self.cursor, self.anchor) = (cursor, anchor);
        self.typing = None;
        self.column = None;
    }

    /// Escribe reemplazando lo seleccionado, con el formato actual.
    pub fn insert(&mut self, text: &str) {
        let new = Text::plain(text, self.style());
        let one_line = new.paragraphs().len() == 1 && !text.contains(LINE_BREAK);
        if new.is_empty() && !self.has_selection() {
            return;
        }
        let kind = if one_line && !self.has_selection() {
            Kind::Typing
        } else {
            Kind::Single
        };
        self.change(self.selection(), new, kind, None, None);
    }

    /// Pega texto. Se deshace en un solo paso.
    pub fn paste(&mut self, new: Text) {
        if new.is_empty() {
            return;
        }
        let end_style = new.chars().last().map(|c| c.style);
        self.change(self.selection(), new, Kind::Single, None, None);
        self.typing = end_style;
    }

    pub fn paste_plain(&mut self, text: &str) {
        let new = Text::plain(text, self.style());
        self.paste(new);
    }

    /// Empieza otro párrafo, que sigue con el mismo formato.
    pub fn new_paragraph(&mut self) {
        let style = self.style();
        let new = Text::paragraph_break(style);
        self.change(self.selection(), new, Kind::Single, None, Some(style));
        self.typing = Some(style);
    }

    /// Pasa al renglón de abajo sin cambiar de párrafo.
    pub fn line_break(&mut self) {
        let style = self.style();
        let line_break = Char {
            ch: LINE_BREAK,
            style,
        };
        let new = Text::new(vec![Paragraph::new(vec![line_break], style)]);
        self.change(self.selection(), new, Kind::Single, None, None);
    }

    /// Borra lo seleccionado o, si no hay nada, hasta donde llevaría ese movimiento.
    pub fn erase(&mut self, motion: Motion) {
        let (range, kind) = if self.has_selection() {
            (self.selection(), Kind::Single)
        } else {
            let to = self.target(motion);
            let range = self.cursor.min(to)..self.cursor.max(to);
            (range, Kind::Erasing)
        };
        if range.start == range.end {
            return;
        }
        // Que lo próximo que se escriba siga con el formato de lo que se borró.
        let removed = self.text.slice(range.clone());
        let style = removed.chars().next().map(|c| c.style);
        // Si el párrafo queda vacío, ese formato pasa a ser el suyo.
        let paragraphs = self.text.paragraphs();
        let rest = paragraphs[range.end.paragraph].chars.len() - range.end.offset;
        let empty = range.start.offset == 0 && rest == 0;
        let first = paragraphs[range.start.paragraph].mark;
        let mark = empty.then(|| style.unwrap_or(first));
        self.change(range, Text::default(), kind, None, mark);
        self.typing = style;
    }

    // --- Formato ---------------------------------------------------------------------------

    /// Formato con el que se va a escribir.
    pub fn style(&self) -> Style {
        if let Some(style) = self.typing {
            return style;
        }
        let start = self.selection().start;
        let paragraph = &self.text.paragraphs()[start.paragraph];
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
        let paragraphs = self.text.paragraphs()[start.paragraph..=end.paragraph].iter();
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

    /// Cambia el estilo de lo seleccionado o, si no hay nada, de lo que se escriba.
    fn restyle(&mut self, change: impl Fn(Style) -> Style) {
        let range = self.selection();
        let last = &self.text.paragraphs()[range.end.paragraph];
        let (empty, mark) = (last.chars.is_empty(), last.mark);
        if self.has_selection() {
            let new = self.text.slice(range.clone()).restyled(&change);
            let caret = Some((self.cursor, self.anchor));
            let mark = empty.then(|| change(mark));
            self.change(range, new, Kind::Single, caret, mark);
            self.typing = None;
        } else if empty {
            let mark = change(self.style());
            self.change(range, Text::default(), Kind::Single, None, Some(mark));
            self.typing = None;
        } else {
            self.typing = Some(change(self.style()));
        }
    }

    /// Pone o quita un formato.
    pub fn toggle(&mut self, attribute: Attribute) {
        let on = !self.is_on(attribute);
        self.restyle(|style| style.with(attribute, on));
    }

    pub fn set_family(&mut self, family: Family) {
        self.restyle(|style| Style { family, ..style });
    }

    pub fn set_size(&mut self, size: Size) {
        self.restyle(|style| Style { size, ..style });
    }

    /// Agranda o achica. Si hay varios tamaños, cada uno cambia al que le sigue.
    pub fn step_size(&mut self, bigger: bool) {
        self.restyle(|style| Style {
            size: style.size.step(bigger),
            ..style
        });
    }

    /// Lugar del cursor (la punta de arriba) y su alto: el de lo que se escriba, sin pasarse
    /// del renglón.
    pub fn caret(&self) -> (Point, f32) {
        let line = self.layout.line_extent(self.cursor);
        let extent = Extent::of(self.style()).within(line);
        let mut point = self.layout.baseline(self.cursor);
        point.y -= extent.ascent;
        (point, extent.height())
    }

    // --- Cursor ----------------------------------------------------------------------------

    /// Lleva el cursor a un lugar; con `select`, la selección se extiende hasta ahí.
    pub fn place(&mut self, to: Position, select: bool) {
        let to = self.text.clamp(to);
        let anchor = if select { self.anchor } else { to };
        if (to, anchor) != (self.cursor, self.anchor) {
            self.history.seal();
            self.typing = None;
        }
        (self.cursor, self.anchor) = (to, anchor);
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
        let column = match motion {
            Motion::Lines(_) | Motion::Distance(_) => Some(
                self.column
                    .unwrap_or_else(|| self.layout.baseline(self.cursor).x),
            ),
            _ => None,
        };
        self.column = column;
        let to = self.target(motion);
        self.place(to, select);
        self.column = column;
    }

    /// A dónde lleva un movimiento.
    fn target(&self, motion: Motion) -> Position {
        let Position { paragraph, offset } = self.cursor;
        let chars = &self.text.paragraphs()[paragraph].chars;
        let count = self.text.paragraphs().len();
        match motion {
            Motion::Left | Motion::WordLeft if offset == 0 => {
                if paragraph == 0 {
                    return self.cursor;
                }
                let previous = &self.text.paragraphs()[paragraph - 1];
                Position::new(paragraph - 1, previous.chars.len())
            }
            Motion::Right | Motion::WordRight if offset == chars.len() => {
                if paragraph + 1 == count {
                    return self.cursor;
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
            Motion::Lines(_) | Motion::Distance(_) => {
                let line = self.layout.line_of(self.cursor);
                let last = self.layout.line_count() - 1;
                let delta = match motion {
                    Motion::Distance(d) => match self.layout.line_at_distance(line, d) {
                        // Ya está en la punta.
                        to if to == line => d.signum() as isize,
                        to => to as isize - line as isize,
                    },
                    Motion::Lines(delta) => delta,
                    _ => 0,
                };
                match line.checked_add_signed(delta) {
                    // En la primera línea, subir lleva al principio; en la última, bajar
                    // lleva al final.
                    None if line == 0 => Position::default(),
                    Some(_) if line == last && delta > 0 => self.text.end(),
                    to => {
                        let x = self
                            .column
                            .unwrap_or_else(|| self.layout.baseline(self.cursor).x);
                        self.layout.at_line(to.unwrap_or(0).min(last), x)
                    }
                }
            }
            Motion::LineStart => self.layout.line_bounds(self.cursor).0,
            Motion::LineEnd => self.layout.line_bounds(self.cursor).1,
            Motion::ParagraphUp => {
                let up = usize::from(offset == 0);
                Position::new(paragraph.saturating_sub(up), 0)
            }
            Motion::ParagraphDown => {
                if paragraph + 1 == count {
                    self.text.end()
                } else {
                    Position::new(paragraph + 1, 0)
                }
            }
            Motion::Start => Position::default(),
            Motion::End => self.text.end(),
        }
    }

    pub fn select_all(&mut self) {
        self.place(Position::default(), false);
        self.place(self.text.end(), true);
    }

    pub fn select_word(&mut self, at: Position) {
        let at = self.text.clamp(at);
        let chars = &self.text.paragraphs()[at.paragraph].chars;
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
        let at = self.text.clamp(at);
        let end = self.text.paragraphs()[at.paragraph].chars.len();
        self.place(Position::new(at.paragraph, 0), false);
        self.place(Position::new(at.paragraph, end), true);
    }

    pub fn hit(&self, point: Point) -> Position {
        self.layout.hit(point)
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
mod tests {
    use super::*;

    fn editor(text: &str) -> Editor {
        Editor::new(Text::plain(text, Style::default()))
    }

    fn at(paragraph: usize, offset: usize) -> Position {
        Position::new(paragraph, offset)
    }

    #[test]
    fn escribir_y_deshacer_de_a_palabras() {
        let mut e = editor("");
        for c in "hola qué tal".chars() {
            e.insert(&c.to_string());
        }
        assert!(e.is_modified());
        e.undo();
        assert_eq!(e.text().to_plain(), "hola qué ");
        e.undo();
        e.undo();
        assert_eq!(e.text().to_plain(), "");
        assert!(!e.is_modified() && !e.can_undo());
        e.redo();
        e.redo();
        e.redo();
        assert_eq!(e.text().to_plain(), "hola qué tal");
        assert!(!e.can_redo());
    }

    #[test]
    fn borrar_se_junta_y_se_deshace() {
        let mut e = editor("uno\ndos");
        e.place(at(1, 1), false);
        for _ in 0..3 {
            e.erase(Motion::Left);
        }
        assert_eq!(e.text().to_plain(), "unos");
        e.undo();
        assert_eq!(e.text().to_plain(), "uno\ndos");
        assert_eq!(e.cursor(), at(1, 1));
        e.place(at(0, 1), false);
        for _ in 0..3 {
            e.erase(Motion::Right);
        }
        assert_eq!(e.text().to_plain(), "udos");
        e.undo();
        assert_eq!(e.text().to_plain(), "uno\ndos");
        e.place(at(1, 3), false);
        e.erase(Motion::WordLeft);
        assert_eq!(e.text().to_plain(), "uno\n");
    }

    #[test]
    fn formato_a_lo_seleccionado() {
        let mut e = editor("uno dos tres");
        e.select_word(at(0, 5));
        e.toggle(Attribute::Bold);
        assert!(e.is_on(Attribute::Bold));
        let bold: String = e
            .text()
            .chars()
            .filter(|c| c.style.bold)
            .map(|c| c.ch)
            .collect();
        assert_eq!(bold, "dos");
        // Con una parte sin negrita, primero la pone en todo.
        e.select_all();
        assert!(!e.is_on(Attribute::Bold));
        e.toggle(Attribute::Bold);
        assert!(e.is_on(Attribute::Bold));
        e.toggle(Attribute::Bold);
        assert!(e.text().chars().all(|c| !c.style.bold));
        e.undo();
        e.undo();
        e.undo();
        assert!(!e.is_modified());
        assert_eq!(e.selection(), at(0, 4)..at(0, 7));
    }

    #[test]
    fn formato_a_lo_que_se_escribe() {
        let mut e = editor("");
        e.insert("a");
        e.toggle(Attribute::Italic);
        e.toggle(Attribute::Underline);
        e.insert("b");
        e.new_paragraph();
        assert!(e.is_on(Attribute::Italic), "sigue en el párrafo nuevo");
        e.insert("c");
        e.toggle(Attribute::Italic);
        e.insert("d");
        let styles: Vec<_> = e
            .text()
            .chars()
            .map(|c| (c.ch, c.style.italic, c.style.underline))
            .collect();
        assert_eq!(
            styles,
            [
                ('a', false, false),
                ('b', true, true),
                ('c', true, true),
                ('d', false, true)
            ]
        );
    }

    #[test]
    fn mover_el_cursor() {
        let mut e = editor("uno, dos\ntres");
        e.move_cursor(Motion::WordRight, false);
        assert_eq!(e.cursor(), at(0, 3));
        e.move_cursor(Motion::WordRight, false);
        assert_eq!(e.cursor(), at(0, 5));
        e.move_cursor(Motion::LineEnd, true);
        assert_eq!(e.selected().to_plain(), "dos");
        e.move_cursor(Motion::Left, false);
        assert_eq!(e.cursor(), at(0, 5));
        e.move_cursor(Motion::Lines(1), false);
        assert_eq!(e.cursor().paragraph, 1);
        e.move_cursor(Motion::Lines(1), false);
        assert_eq!(e.cursor(), at(1, 4));
        e.move_cursor(Motion::Lines(-5), false);
        assert_eq!(e.cursor().paragraph, 0);
        let mut e = editor("a👨‍👩‍👧b");
        e.move_cursor(Motion::Right, false);
        e.move_cursor(Motion::Right, false);
        assert_eq!(e.cursor(), at(0, 6), "una familia es un solo paso");
    }

    #[test]
    fn guardar_marca_el_punto() {
        let mut e = editor("");
        e.insert("a");
        e.mark_saved();
        assert!(!e.is_modified());
        e.insert("b");
        assert!(e.is_modified());
        e.undo();
        assert!(!e.is_modified());
        assert_eq!(e.text().to_plain(), "a");
    }

    /// Muchas ediciones al azar: el paginado siempre coincide y todo se puede deshacer.
    #[test]
    fn ediciones_al_azar() {
        let start = "Primero uno.\nDespués dos con más texto.\n\nY tres.";
        let mut e = editor(start);
        let mut seed = 7u64;
        let mut random = |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        for _ in 0..3000 {
            let p = at(random(6), random(60));
            match random(11) {
                0 | 1 => e.place(p, random(2) == 0),
                2 => e.insert(["x", " ", "palabra larga ", "ñ"][random(4)]),
                3 => e.new_paragraph(),
                4 => e.erase([Motion::Left, Motion::WordRight][random(2)]),
                5 => e.toggle([Attribute::Bold, Attribute::Italic][random(2)]),
                9 => e.set_size(Size::from_points([8.0, 12.0, 60.0][random(3)])),
                10 => e.step_size(random(2) == 0),
                6 => e.undo(),
                7 => e.redo(),
                _ => e.move_cursor(Motion::Lines(random(5) as isize - 2), false),
            }
            assert_eq!(e.text().clamp(e.cursor()), e.cursor());
            assert!(
                *e.layout() == Layout::new(e.text()),
                "el paginado no coincide"
            );
        }
        let last = e.text().clone();
        let mut steps = 0;
        while e.can_undo() {
            e.undo();
            steps += 1;
        }
        assert_eq!(*e.text(), Text::plain(start, Style::default()));
        for _ in 0..steps {
            e.redo();
        }
        assert_eq!(*e.text(), last);
        while e.can_undo() {
            e.undo();
        }
        assert!(!e.is_modified());
    }

    #[test]
    fn tamaño_de_letra() {
        let points = |e: &Editor| e.size().map(Size::points);
        let mut e = editor("uno dos\n\ntres");
        e.select_word(at(0, 1));
        e.set_size(Size::from_points(20.0));
        assert_eq!(points(&e), Some(20.0));
        e.select_all();
        assert_eq!(points(&e), None, "hay varios");
        e.step_size(true);
        let sizes: Vec<f32> = e.text().chars().map(|c| c.style.size.points()).collect();
        assert_eq!(sizes[..5], [22.0, 22.0, 22.0, 14.0, 14.0]);
        e.set_size(Size::from_points(30.0));
        assert_eq!(points(&e), Some(30.0), "también el párrafo vacío");
        e.place(at(1, 0), false);
        assert_eq!(points(&e), Some(30.0));
        for _ in 0..3 {
            e.undo();
        }
        assert!(!e.is_modified());
        assert_eq!(*e.text(), Text::plain("uno dos\n\ntres", Style::default()));
    }

    #[test]
    fn el_tamaño_sigue_en_los_párrafos_vacíos() {
        let points = |e: &Editor| e.size().map(Size::points);
        let mut e = editor("");
        e.set_size(Size::from_points(24.0));
        let tall = e.caret().1;
        assert!(tall > 27.0 && tall < 28.0);
        e.insert("a");
        e.new_paragraph();
        e.new_paragraph();
        assert_eq!(e.caret().1, tall);
        e.place(at(0, 0), false);
        e.place(at(1, 0), false);
        assert_eq!(points(&e), Some(24.0), "aunque se vaya y se vuelva");
        // Al vaciar un párrafo tampoco se pierde.
        let mut e = editor("abc");
        e.select_all();
        e.set_size(Size::from_points(40.0));
        e.erase(Motion::Left);
        assert_eq!(points(&e), Some(40.0));
        e.undo();
        e.undo();
        assert_eq!(
            (e.text().to_plain().as_str(), points(&e)),
            ("abc", Some(12.0))
        );
        // Elegir el mismo tamaño no es un cambio.
        e.select_all();
        e.set_size(Size::default());
        assert!(!e.is_modified());
    }

    #[test]
    fn escribir_lo_mismo_que_estaba_seleccionado() {
        let mut e = editor("abc");
        e.select_all();
        e.insert("abc");
        assert!(!e.has_selection() && e.cursor() == at(0, 3));
    }
}
