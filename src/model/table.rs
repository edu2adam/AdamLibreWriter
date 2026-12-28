//! Tablas. En el texto, los párrafos de una tabla van seguidos, celda por celda, y cada uno
//! dice en cuál está: así se escribe, se busca y se deshace igual que en cualquier otro. Acá
//! se los agrupa para agregar o quitar filas y columnas.

use super::format::Format;
use super::text::{Paragraph, Style};
use std::ops::Range;

/// La suma de los anchos de una tabla que ocupa todo el renglón.
pub const WHOLE: u16 = 10_000;
/// Lo menos que mide una columna.
const LEAST: u16 = 300;
pub const MAX_COLUMNS: usize = 30;

/// Lugar de un párrafo en una tabla, y lo que hace falta saber de ella.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Cell {
    /// Distingue a dos tablas pegadas.
    pub table: u32,
    pub row: u16,
    pub column: u16,
    /// Cuántas columnas tiene la tabla.
    pub columns: u16,
    /// Ancho de esta columna, en relación a [`WHOLE`].
    pub share: u16,
    pub borders: bool,
}

impl Cell {
    /// Si es la misma celda.
    pub fn is(self, other: Self) -> bool {
        (self.table, self.row, self.column) == (other.table, other.row, other.column)
    }
}

/// Si dos párrafos seguidos están en la misma celda, o los dos fuera de las tablas.
pub fn same_cell(a: &Format, b: &Format) -> bool {
    match (a.cell, b.cell) {
        (Some(a), Some(b)) => a.is(b),
        (None, None) => true,
        _ => false,
    }
}

/// Una tabla, con los párrafos de cada celda.
#[derive(Clone, Debug)]
pub struct Table {
    pub rows: Vec<Vec<Vec<Paragraph>>>,
    /// Ancho de cada columna.
    pub shares: Vec<u16>,
    pub borders: bool,
}

/// Reparte un ancho en partes iguales, sin perder el resto.
fn even(total: u16, count: usize) -> Vec<u16> {
    let count = count as u16;
    let extra = |i| u16::from(i < total % count);
    (0..count).map(|i| total / count + extra(i)).collect()
}

fn empty(format: Format, mark: Style) -> Vec<Paragraph> {
    vec![Paragraph {
        format,
        ..Paragraph::new(Vec::new(), mark)
    }]
}

impl Table {
    pub fn new(rows: usize, columns: usize, mark: Style) -> Self {
        let columns = columns.clamp(1, MAX_COLUMNS);
        let row = vec![empty(Format::default(), mark); columns];
        Self {
            rows: vec![row; rows.max(1)],
            shares: even(WHOLE, columns),
            borders: true,
        }
    }

    /// La que está en esos párrafos, si está completa.
    pub fn read(paragraphs: &[Paragraph]) -> Option<Self> {
        let first = paragraphs.first()?.format.cell?;
        let columns = usize::from(first.columns);
        let mut table = Self {
            rows: Vec::new(),
            shares: vec![0; columns],
            borders: first.borders,
        };
        for paragraph in paragraphs {
            let cell = paragraph.format.cell?;
            let (row, column) = (usize::from(cell.row), usize::from(cell.column));
            if column >= columns {
                return None;
            }
            while table.rows.len() <= row {
                table.rows.push(vec![Vec::new(); columns]);
            }
            table.shares[column] = cell.share;
            table.rows[row][column].push(paragraph.clone());
        }
        Some(table)
    }

    /// Los párrafos, en el orden del texto. Las celdas sin ninguno quedan con uno vacío.
    pub fn write(mut self, id: u32) -> Vec<Paragraph> {
        let columns = self.shares.len();
        let mut result = Vec::new();
        for (r, row) in self.rows.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                if cell.is_empty() {
                    *cell = empty(Format::default(), Style::default());
                }
                let place = Cell {
                    table: id,
                    row: r as u16,
                    column: c as u16,
                    columns: columns as u16,
                    share: self.shares[c],
                    borders: self.borders,
                };
                for mut paragraph in cell.drain(..) {
                    paragraph.format.cell = Some(place);
                    result.push(paragraph);
                }
            }
        }
        result
    }

    /// Una fila vacía, con el aspecto de otra.
    pub fn insert_row(&mut self, at: usize, like: usize) {
        let row = self.rows[like].iter().map(|cell| blank(cell)).collect();
        self.rows.insert(at, row);
    }

    /// Una columna vacía, con el aspecto de otra. Las demás le hacen lugar.
    pub fn insert_column(&mut self, at: usize, like: usize) {
        let count = self.shares.len();
        if count >= MAX_COLUMNS {
            return;
        }
        for row in &mut self.rows {
            let cell = blank(&row[like]);
            row.insert(at, cell);
        }
        let total: u16 = self.shares.iter().sum();
        self.shares.insert(at, total / count as u16);
        self.fit(total);
    }

    pub fn remove_column(&mut self, at: usize) {
        let total: u16 = self.shares.iter().sum();
        for row in &mut self.rows {
            row.remove(at);
        }
        self.shares.remove(at);
        self.fit(total);
    }

    /// Lleva los anchos a que sumen un total, conservando la proporción.
    fn fit(&mut self, total: u16) {
        let sum: u32 = self.shares.iter().map(|s| u32::from(*s)).sum();
        if sum == 0 {
            self.shares = even(total, self.shares.len());
            return;
        }
        for share in &mut self.shares {
            *share = (u32::from(*share) * u32::from(total) / sum) as u16;
        }
        // Lo que se pierde al redondear.
        let rest = total - self.shares.iter().sum::<u16>();
        for share in self.shares.iter_mut().take(rest.into()) {
            *share += 1;
        }
    }

    pub fn even_columns(&mut self) {
        let total = self.shares.iter().sum();
        self.shares = even(total, self.shares.len());
    }

    /// Corre el borde que está a la derecha de una columna. La que sigue compensa; si es la
    /// última, cambia el ancho de toda la tabla.
    pub fn move_edge(&mut self, column: usize, to: i32) {
        let before: i32 = self.shares[..column].iter().map(|s| i32::from(*s)).sum();
        let own = i32::from(self.shares[column]);
        let least = i32::from(LEAST);
        let most = match self.shares.get(column + 1) {
            Some(next) => own + i32::from(*next) - least,
            None => i32::from(WHOLE) - before,
        };
        if most < least {
            return; // No hay lugar para mover nada.
        }
        let new = (to - before).clamp(least, most);
        self.shares[column] = new as u16;
        if let Some(next) = self.shares.get_mut(column + 1) {
            *next = (i32::from(*next) + own - new) as u16;
        }
    }
}

/// Una celda vacía con el formato de otra.
fn blank(cell: &[Paragraph]) -> Vec<Paragraph> {
    let Some(first) = cell.first() else {
        return empty(Format::default(), Style::default());
    };
    let mark = first.chars.first().map_or(first.mark, |c| c.style);
    let format = Format {
        list: None,
        page_break: false,
        ..first.format
    };
    empty(format, mark)
}

/// Los párrafos de la tabla en la que está uno, si está en alguna.
pub fn around(paragraphs: &[Paragraph], at: usize) -> Option<Range<usize>> {
    let table = paragraphs.get(at)?.format.cell?.table;
    let same = |p: &&Paragraph| p.format.cell.is_some_and(|c| c.table == table);
    let before = paragraphs[..at].iter().rev().take_while(same).count();
    let after = paragraphs[at..].iter().take_while(same).count();
    Some(at - before..at + after)
}

/// Deja bien las tablas de un pedazo de texto, que puede tener solo una parte de alguna:
/// completa las celdas que falten y le da un número distinto a cada una, a partir de `next`.
pub fn repair(paragraphs: Vec<Paragraph>, next: &mut u32) -> Vec<Paragraph> {
    if paragraphs.iter().all(|p| p.format.cell.is_none()) {
        return paragraphs;
    }
    let mut result = Vec::with_capacity(paragraphs.len());
    let table = |p: &Paragraph| p.format.cell.map(|c| c.table);
    for run in paragraphs.chunk_by(|a, b| table(a) == table(b)) {
        let first = run
            .iter()
            .filter_map(|p| p.format.cell)
            .map(|c| c.row)
            .min();
        let Some(first) = first else {
            result.extend_from_slice(run);
            continue;
        };
        let mut run = run.to_vec();
        for paragraph in &mut run {
            if let Some(cell) = &mut paragraph.format.cell {
                cell.row -= first;
            }
        }
        match Table::read(&run) {
            Some(mut table) => {
                let known = table.shares.iter().filter(|s| **s > 0);
                let (count, sum) =
                    known.fold((0, 0u16), |(n, sum), s| (n + 1, sum.saturating_add(*s)));
                // Las columnas de las que no vino ninguna celda.
                let left = table.shares.len() as u16 - count;
                for share in table.shares.iter_mut().filter(|s| **s == 0) {
                    *share = (WHOLE.saturating_sub(sum) / left).max(LEAST);
                }
                if table.shares.iter().map(|s| u32::from(*s)).sum::<u32>() > WHOLE.into() {
                    table.fit(WHOLE);
                }
                result.extend(table.write(*next));
                *next += 1;
            }
            None => result.extend(run.into_iter().map(|mut p| {
                p.format.cell = None;
                p
            })),
        }
    }
    result
}

/// Un número que no usa ninguna tabla del texto.
pub fn next_id(paragraphs: &[Paragraph]) -> u32 {
    let used = paragraphs.iter().filter_map(|p| p.format.cell);
    used.map(|c| c.table).max().unwrap_or(0) + 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::text::Text;

    #[test]
    fn filas_y_columnas() {
        let mut table = Table::new(2, 3, Style::default());
        assert_eq!(table.shares.iter().sum::<u16>(), WHOLE);
        table.rows[1][2] = Text::plain("hola\nchau", Style::default())
            .paragraphs()
            .to_vec();
        table.insert_row(0, 1);
        table.insert_column(1, 0);
        assert_eq!((table.rows.len(), table.shares.len()), (3, 4));
        assert_eq!(table.shares.iter().sum::<u16>(), WHOLE);
        assert_eq!(table.rows[2][3].len(), 2);
        let paragraphs = table.clone().write(7);
        assert_eq!(paragraphs.len(), 13);
        assert_eq!(around(&paragraphs, 5), Some(0..13));
        let again = Table::read(&paragraphs).unwrap();
        assert_eq!(again.shares, table.shares);
        assert_eq!(again.write(7), paragraphs);
        table.remove_column(0);
        assert_eq!(table.shares.iter().sum::<u16>(), WHOLE);
    }

    #[test]
    fn mover_un_borde() {
        let mut table = Table::new(1, 2, Style::default());
        table.move_edge(0, 7000);
        assert_eq!(table.shares, [7000, 3000]);
        table.move_edge(0, -50);
        assert_eq!(table.shares, [LEAST, WHOLE - LEAST]);
        // El último cambia el ancho de la tabla, sin pasarse.
        table.move_edge(1, 5000);
        assert_eq!(table.shares, [LEAST, 5000 - LEAST]);
        table.move_edge(1, 20_000);
        assert_eq!(table.shares, [LEAST, WHOLE - LEAST]);
    }

    #[test]
    fn completar_un_pedazo() {
        let whole = Table::new(3, 2, Style::default()).write(4);
        let mut next = 9;
        // Desde la segunda celda de una fila hasta la primera de la siguiente.
        let part = repair(whole[1..3].to_vec(), &mut next);
        assert_eq!((part.len(), next), (4, 10));
        assert!(part.iter().all(|p| p.format.cell.unwrap().table == 9));
        assert_eq!(Table::read(&part).unwrap().rows.len(), 2);
        // Lo que no es de una tabla queda igual.
        let text = Text::plain("a\nb", Style::default());
        assert_eq!(
            repair(text.paragraphs().to_vec(), &mut next),
            text.paragraphs()
        );
    }
}
