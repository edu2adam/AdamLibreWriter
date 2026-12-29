//! El pincel: toma el aspecto de un texto y se lo da a otro.

use super::*;
use crate::model::list::{List, Start};

/// El aspecto que lleva el pincel.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Brush {
    style: Style,
    /// El del párrafo, si se lo tomó de uno entero.
    format: Option<Format>,
}

impl Editor {
    /// Toma el aspecto de lo seleccionado o, si no hay nada, de donde está el cursor.
    pub fn pick_brush(&self) -> Brush {
        let Range { start, end } = self.selection();
        let paragraph = &self.text().paragraphs()[start.paragraph];
        let whole = if self.has_selection() {
            let to_end = end.paragraph > start.paragraph || end.offset == paragraph.chars.len();
            start.offset == 0 && to_end
        } else {
            // Si todas sus letras son iguales, el aspecto es el del párrafo; si no, el de esa
            // palabra.
            let mut styles = paragraph.chars.iter().filter(|c| c.picture.is_none());
            let first = styles.next().map(|c| c.style);
            styles.all(|c| Some(c.style) == first)
        };
        Brush {
            style: self.style(),
            format: whole.then_some(paragraph.format),
        }
    }

    /// Le da ese aspecto a lo seleccionado. Sin nada seleccionado, al párrafo del cursor o, si
    /// el pincel lleva solo el de unas letras, a la palabra.
    pub fn apply_brush(&mut self, brush: Brush) {
        let caret = self.caret_ends();
        let whole = !self.has_selection() && brush.format.is_some();
        if whole {
            self.select_paragraph(caret.0);
        } else if !self.has_selection() {
            self.select_word(caret.0);
            let word = self.selected().chars().any(|c| !c.ch.is_whitespace());
            if !word {
                // No hay ninguna: es para lo que se escriba.
                self.set_caret(caret.0, caret.1);
                return self.restyle(Kind::Single, |_| brush.style);
            }
        }
        let Range { start, end } = self.selection();
        let several = start.paragraph != end.paragraph;
        self.rewrite(|i, paragraph| {
            let count = paragraph.chars.len();
            let from = if i == start.paragraph {
                start.offset
            } else {
                0
            };
            let to = if i == end.paragraph {
                end.offset
            } else {
                count
            };
            for c in &mut paragraph.chars[from..to] {
                if c.picture.is_none() {
                    c.style = brush.style;
                }
            }
            let entire = from == 0 && to == count;
            if entire {
                paragraph.mark = brush.style;
            }
            // Los que se tocan apenas, al seleccionar varios, también.
            let touched = entire || several && from < to;
            if let Some(format) = brush.format.filter(|_| whole || touched) {
                paragraph.format = Format {
                    list: format.list.map(|list| List {
                        start: Start::Auto,
                        ..list
                    }),
                    page_break: paragraph.format.page_break,
                    cell: paragraph.format.cell,
                    ..format
                };
            }
        });
        self.set_caret(caret.0, caret.1);
    }
}
