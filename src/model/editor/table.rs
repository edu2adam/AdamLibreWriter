//! Escribir en las tablas, y agregarles o quitarles filas y columnas.

use super::*;
use crate::model::table::{Cell, Table, WHOLE, around};

/// Un cambio en la tabla en la que está el cursor.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TableChange {
    /// Agrega una fila debajo (`true`) o encima.
    Row(bool),
    /// Agrega una columna a la derecha (`true`) o a la izquierda.
    Column(bool),
    /// Quita las filas o columnas que toca la selección.
    RemoveRows,
    RemoveColumns,
    Remove,
    Borders(bool),
    EvenColumns,
}

impl Editor {
    fn cell(&self, paragraph: usize) -> Option<Cell> {
        self.text().paragraphs()[paragraph].format.cell
    }

    /// Si un cambio en ese pedazo uniría celdas distintas, o una celda con lo de afuera. Las
    /// tablas que quedan enteras adentro no cuentan: se van con lo demás.
    pub(super) fn crosses_cells(&self, range: &Range<Position>) -> bool {
        let (start, end) = (range.start.paragraph, range.end.paragraph);
        if self.takes_first_table(range) {
            return self.cell(end).is_some();
        }
        let paragraphs = &self.text().paragraphs()[start..=end];
        let same = |p: &Paragraph| same_cell(&p.format, &paragraphs[0].format);
        let outside = self.cell(start).is_none() && self.cell(end).is_none();
        !outside && !paragraphs.iter().all(same)
    }

    /// Si empieza justo con una tabla y la incluye entera: se va con lo demás.
    fn takes_first_table(&self, range: &Range<Position>) -> bool {
        let start = range.start;
        let table = around(self.text().paragraphs(), start.paragraph);
        table.is_some_and(|t| start == Position::new(t.start, 0) && range.end.paragraph >= t.end)
    }

    /// Si Retroceso o Suprimir pueden borrar ese pedazo sin nada seleccionado.
    pub(super) fn can_join(&self, range: &Range<Position>) -> bool {
        // Un párrafo vacío delante de una tabla sí se puede borrar.
        let next = range.start.paragraph + 1 == range.end.paragraph && range.end.offset == 0;
        let removes = next
            && self.cursor() == range.start
            && self.length(range.start.paragraph) == 0
            && self.cell(range.start.paragraph).is_none();
        removes || !self.crosses_cells(range)
    }

    /// Un cambio que pasa de una celda a otra vacía lo que toca, pero conserva las celdas.
    pub(super) fn keep_cells(&self, edit: Edit) -> Edit {
        let Range { start, end } = edit.range.clone();
        let removes_first = start.offset == 0
            && end == Position::new(start.paragraph + 1, 0)
            && self.length(start.paragraph) == 0
            && self.cell(start.paragraph).is_none()
            && edit.new.is_empty();
        if self.takes_first_table(&edit.range) && !self.crosses_cells(&edit.range) {
            // Queda el formato de lo que sigue, y no el de la celda.
            let after = self.text().paragraphs()[end.paragraph].format;
            let mut new = edit.new;
            new.edit(|_, p| {
                if p.format.cell == self.cell(start.paragraph) {
                    p.format.cell = None;
                }
            });
            return Edit {
                format: edit.format.filter(|f| f.cell.is_none()).or(Some(after)),
                new,
                ..edit
            };
        }
        if removes_first || !self.crosses_cells(&edit.range) {
            return edit;
        }
        let table = |p: usize| self.cell(p).map(|c| c.table);
        let kept = [table(start.paragraph), table(end.paragraph)];
        let mut paragraphs = edit.new.paragraphs().to_vec();
        let old = self.text().paragraphs();
        if edit.new.is_empty() {
            // Al borrar, el primero sigue siendo como era.
            paragraphs[0] = Paragraph {
                chars: Vec::new(),
                ..old[start.paragraph].clone()
            };
        }
        for i in start.paragraph + 1..=end.paragraph {
            // La primera de cada celda, menos en las tablas que quedan enteras adentro.
            let begins = !same_cell(&old[i].format, &old[i - 1].format);
            let inside = i < end.paragraph && !kept.contains(&table(i));
            let outside = i < end.paragraph && table(i).is_none();
            let last_begins = i == end.paragraph
                && !same_cell(&old[i].format, &paragraphs[paragraphs.len() - 1].format);
            if (begins && !inside && !outside) || last_begins {
                paragraphs.push(Paragraph {
                    chars: Vec::new(),
                    ..old[i].clone()
                });
            }
        }
        let caret = edit.new.end_from(start);
        Edit {
            new: Text::new(paragraphs),
            caret: Some(edit.caret.unwrap_or((caret, caret))),
            mark: None,
            format: None,
            ..edit
        }
    }

    /// Si está al principio de una tabla que no tiene un párrafo antes.
    pub(super) fn starts_table(&self, at: Position) -> bool {
        let first = |c: Cell| c.row == 0 && c.column == 0 && at.offset == 0;
        let before = at.paragraph.checked_sub(1).map(|p| self.cell(p));
        self.cell(at.paragraph).is_some_and(|cell| {
            let same = before.flatten().is_some_and(|c| c.table == cell.table);
            first(cell) && !same && before != Some(None)
        })
    }

    /// Todo lo que hay en la celda de un párrafo.
    pub(super) fn cell_range(&self, paragraph: usize) -> Option<Range<Position>> {
        let cell = self.cell(paragraph)?;
        let table = around(self.text().paragraphs(), paragraph)?;
        let is = |p: &usize| self.cell(*p).is_some_and(|c| c.is(cell));
        let first = table.clone().find(is)?;
        let last = table.rev().find(is)?;
        Some(Position::new(first, 0)..Position::new(last, self.length(last)))
    }

    /// Dónde está el cursor, si es en una tabla.
    pub fn table_cell(&self) -> Option<Cell> {
        self.cell(self.cursor().paragraph)
    }

    /// Ancho del texto donde está el cursor.
    pub fn text_width(&self) -> Length {
        self.room().0
    }

    /// Ancho y alto disponibles para una imagen, donde está el cursor.
    pub(super) fn room(&self) -> (Length, Length) {
        let page = &self.page;
        let least = Length::from_cm(1.0);
        let mut width = page.width - page.left - page.right;
        if let Some(cell) = self.cell(self.selection().start.paragraph) {
            let share = f32::from(cell.share) / f32::from(WHOLE);
            width = Length::from_cm(width.cm() * share - 0.25);
        }
        let frame = self.body_layout().frame();
        // Con un poco menos, para que entre también en una celda.
        let height = Length::from_cm(frame.height * 2.54 / 72.0 - 0.3);
        (width.max(least), height.max(least))
    }

    /// Crea una tabla donde está el cursor. En una celda no se puede.
    pub fn insert_table(&mut self, rows: usize, columns: usize) {
        let format = self.start_format();
        if format.cell.is_some() {
            return;
        }
        let Range { start, end } = self.selection();
        let style = self.style();
        let id = next_id(self.text().paragraphs());
        let mut paragraphs = Table::new(rows, columns, style).write(id);
        let first = if start.offset > 0 {
            // Lo que está antes del cursor queda arriba.
            let before = Paragraph {
                format,
                ..Paragraph::new(Vec::new(), style)
            };
            paragraphs.insert(0, before);
            start.paragraph + 1
        } else {
            paragraphs[0].format.page_break = format.page_break;
            start.paragraph
        };
        let next = format.following();
        paragraphs.push(Paragraph {
            format: next,
            ..Paragraph::new(Vec::new(), style)
        });
        let caret = Position::new(first, 0);
        self.change(Edit {
            caret: Some((caret, caret)),
            mark: Some(style),
            format: Some(next),
            ..Edit::new(start..end, Text::new(paragraphs), Kind::Single)
        });
        self.typing = None;
    }

    /// Reemplaza la tabla de un párrafo por otra, y pone el cursor en esa celda.
    fn replace_table(
        &mut self,
        range: Range<usize>,
        table: Table,
        (row, column): (usize, usize),
        adjusting: bool,
    ) {
        let id = self.cell(range.start).map_or(1, |c| c.table);
        let new = table.write(id);
        let is = |p: &Paragraph| {
            p.format
                .cell
                .is_some_and(|c| (usize::from(c.row), usize::from(c.column)) == (row, column))
        };
        let place = new.iter().position(is).unwrap_or(0);
        let caret = Position::new(range.start + place, 0);
        let last = &new[new.len() - 1];
        let (mark, format) = (last.mark, last.format);
        let end = Position::new(range.end - 1, self.length(range.end - 1));
        let keeps = adjusting || new.len() == range.len();
        let edit = Edit {
            caret: Some(if keeps {
                self.caret_ends()
            } else {
                (caret, caret)
            }),
            mark: Some(mark),
            format: Some(format),
            ..Edit::new(
                Position::new(range.start, 0)..end,
                Text::new(new),
                adjusting_kind(adjusting),
            )
        };
        self.change_in(self.part, edit);
        self.typing = None;
    }

    pub fn change_table(&mut self, change: TableChange) {
        let Range { start, end } = self.selection();
        let Some(range) = around(self.text().paragraphs(), self.cursor().paragraph) else {
            return;
        };
        let Some(mut table) = Table::read(&self.text().paragraphs()[range.clone()]) else {
            return;
        };
        // Las celdas que toca la selección, sin salirse de la tabla.
        let within = |p: usize| self.cell(p.clamp(range.start, range.end - 1));
        let (Some(a), Some(b)) = (within(start.paragraph), within(end.paragraph)) else {
            return;
        };
        let (first, last) = (usize::from(a.row), usize::from(b.row));
        let columns = usize::from(a.column).min(b.column.into())
            ..usize::from(a.column).max(b.column.into()) + 1;
        let (row, column) = self
            .table_cell()
            .map_or((0, 0), |c| (usize::from(c.row), usize::from(c.column)));
        let place = match change {
            TableChange::Row(below) => {
                let like = if below { last } else { first };
                let at = like + usize::from(below);
                table.insert_row(at, like);
                (at, column)
            }
            TableChange::Column(after) => {
                let like = if after {
                    columns.end - 1
                } else {
                    columns.start
                };
                let at = like + usize::from(after);
                table.insert_column(at, like);
                (row, at)
            }
            TableChange::RemoveRows if last + 1 - first < table.rows.len() => {
                table.rows.drain(first..=last);
                (first.min(table.rows.len() - 1), column)
            }
            TableChange::RemoveColumns if columns.len() < table.shares.len() => {
                for at in columns.clone().rev() {
                    table.remove_column(at);
                }
                (row, columns.start.min(table.shares.len() - 1))
            }
            TableChange::RemoveRows | TableChange::RemoveColumns | TableChange::Remove => {
                return self.remove_table(range);
            }
            TableChange::Borders(on) => {
                table.borders = on;
                (row, column)
            }
            TableChange::EvenColumns => {
                table.even_columns();
                (row, column)
            }
        };
        self.replace_table(range, table, place, false);
    }

    fn remove_table(&mut self, range: Range<usize>) {
        // Siempre hay un párrafo después.
        let Some(after) = self.text().paragraphs().get(range.end) else {
            return;
        };
        let (mark, format) = (after.mark, after.format);
        let start = Position::new(range.start, 0);
        let edit = Edit {
            mark: Some(mark),
            format: Some(format),
            ..Edit::new(
                start..Position::new(range.end, 0),
                Text::default(),
                Kind::Single,
            )
        };
        self.change_in(self.part, edit);
        self.typing = None;
    }

    /// Lleva el borde derecho de una columna a ese lugar, en relación al ancho del texto. La
    /// tabla es la de ese párrafo.
    pub fn move_edge(&mut self, paragraph: usize, column: usize, to: f32) {
        let Some(range) = around(self.text().paragraphs(), paragraph) else {
            return;
        };
        if let Some(mut table) = Table::read(&self.text().paragraphs()[range.clone()])
            && column < table.shares.len()
        {
            table.move_edge(column, (to * f32::from(WHOLE)).round() as i32);
            self.replace_table(range, table, (0, 0), true);
        }
    }

    /// Pasa a la celda que sigue, o a la anterior. Después de la última agrega una fila.
    pub(super) fn next_cell(&mut self, forward: bool) {
        let here = self.cursor().paragraph;
        let (Some(cell), Some(table)) = (self.table_cell(), around(self.text().paragraphs(), here))
        else {
            return;
        };
        let other = |p: &usize| self.cell(*p).is_some_and(|c| !c.is(cell));
        let to = if forward {
            (here..table.end).find(other)
        } else {
            (table.start..here).rev().find(other)
        };
        match to.and_then(|p| self.cell_range(p)) {
            Some(range) => {
                // Con todo seleccionado, para reemplazarlo.
                self.place(range.start, false);
                self.place(range.end, true);
            }
            None if forward => {
                self.place(self.cursor(), false);
                self.change_table(TableChange::Row(true));
                // En la primera celda de la fila nueva.
                let row = self.table_cell().map(|c| c.row);
                let start = around(self.text().paragraphs(), self.cursor().paragraph)
                    .into_iter()
                    .flatten()
                    .find(|p| self.cell(*p).map(|c| c.row) == row);
                if let Some(start) = start {
                    self.place(Position::new(start, 0), false);
                }
            }
            None => {}
        }
    }
}
