//! Reparte el texto en renglones y páginas. Todas las medidas son en puntos (1/72 de
//! pulgada). La pantalla y el PDF usan este mismo resultado, así que siempre coinciden.

use super::color::Color;
use super::fonts::{self, Glyph, face, shape};
use super::format::{Align, Format};
use super::list::Numbering;
use super::picture::Picture;
use super::stops::{Kind, Leader, Stop};
use super::table::{Cell, WHOLE};
use super::text::{
    Char, LINE_BREAK, PAGE_NUMBER, Paragraph, Position, Script, Style, Text, is_field,
};
use std::ops::Range;

/// El lugar de la hoja en el que se reparte un texto.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Frame {
    /// Tamaño de la hoja.
    pub page_width: f32,
    pub page_height: f32,
    /// Esquina de arriba a la izquierda, desde la de la hoja.
    pub left: f32,
    pub top: f32,
    pub width: f32,
    /// Infinito en el encabezado y el pie, que crecen lo que haga falta.
    pub height: f32,
    /// Lo que muestran los campos: número de página y total.
    pub fields: (usize, usize),
}

impl Frame {
    /// Lo que separa al texto del borde derecho de la hoja.
    fn right_margin(&self) -> f32 {
        self.page_width - self.left - self.width
    }
}

/// Distancia entre tabulaciones: 1,25 cm.
const TAB: f32 = 35.43;
/// Ancho que le queda al texto aunque las sangrías no dejen lugar.
const MIN_WIDTH: f32 = 20.0;
/// Grosor de los bordes de una tabla, y lo que los separa del texto (1 mm).
pub const BORDER: f32 = 0.5;
const PADDING: f32 = 2.835;
/// Tolerancia para los redondeos.
const SLACK: f32 = 0.01;

/// Letras seguidas del mismo estilo: una palabra, espacios o una tabulación.
#[derive(Clone, PartialEq, Debug)]
pub struct Piece {
    pub x: f32,
    pub width: f32,
    pub style: Style,
    /// Cuánto se levanta sobre la línea de base.
    pub rise: f32,
    pub text: String,
    /// Vacío en las tabulaciones, los saltos y las imágenes.
    pub glyphs: Vec<Glyph>,
    /// Se apoya en la línea de base.
    pub picture: Option<Picture>,
    /// Cuántas letras del párrafo representa. Un número de página es una sola.
    pub count: usize,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    /// Letras del párrafo que tiene.
    pub range: Range<usize>,
    /// La viñeta o el número, en el primer renglón de un párrafo de una lista.
    pub label: Option<Piece>,
    pub pieces: Vec<Piece>,
    /// Los puntos o las rayas que rellenan las tabulaciones. No son letras del texto.
    pub leaders: Vec<Piece>,
    /// Medidas de su letra más alta. Todas se apoyan en la misma línea de base.
    pub extent: Extent,
    /// Alto total, con el interlineado, y qué parte queda sobre la línea de base.
    pub height: f32,
    pub above: f32,
    /// Hasta dónde puede llegar el texto, desde el margen izquierdo.
    pub limit: f32,
    /// Distancia al margen de cada lugar entre letras, incluidas las dos puntas.
    pub stops: Vec<f32>,
    /// Si es el último del párrafo.
    last: bool,
}

impl Line {
    /// Todo lo que lleva dibujos o letras.
    pub fn drawn(&self) -> impl Iterator<Item = &Piece> {
        self.label.iter().chain(&self.leaders).chain(&self.pieces)
    }

    /// Último lugar en el que se ve el cursor. El que sigue ya es del renglón de abajo.
    pub fn last_offset(&self) -> usize {
        if self.last {
            self.range.end
        } else {
            self.range.end - 1
        }
    }

    pub fn x(&self, offset: usize) -> f32 {
        self.stops[offset - self.range.start]
    }

    /// El lugar entre letras más cercano.
    fn nearest(&self, x: f32) -> usize {
        let count = self.last_offset() - self.range.start;
        let distance = |i: &usize| (self.stops[*i] - x).abs();
        let nearest = (0..=count).min_by(|a, b| distance(a).total_cmp(&distance(b)));
        self.range.start + nearest.unwrap_or(0)
    }
}

/// Una franja de color a lo largo del renglón: un resaltado, un subrayado o un tachado.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bar {
    /// Desde el margen izquierdo.
    pub from: f32,
    pub to: f32,
    /// Borde de arriba, desde la línea de base y hacia abajo.
    pub top: f32,
    pub height: f32,
    pub color: Color,
}

impl Line {
    /// Junta las letras seguidas que comparten `key` y arma la franja que diga `bar`: borde
    /// de arriba, alto y color.
    fn bars<K: PartialEq>(
        &self,
        key: impl Fn(Style) -> Option<K>,
        bar: impl Fn(Style) -> (f32, f32, Color),
    ) -> Vec<Bar> {
        // Las imágenes no llevan nada.
        let key = |p: &Piece| key(p.style).filter(|_| p.picture.is_none());
        let runs = self.pieces.chunk_by(|a, b| key(a) == key(b));
        let bars = runs.filter(|run| key(&run[0]).is_some()).map(|run| {
            let last = &run[run.len() - 1];
            let (top, height, color) = bar(run[0].style);
            Bar {
                from: run[0].x,
                // Los espacios que quedan fuera del margen no llevan nada.
                to: (last.x + last.width).min(self.limit),
                top,
                height,
                color,
            }
        });
        bars.filter(|b| b.to > b.from).collect()
    }

    /// Los resaltados, que van por detrás de las letras.
    pub fn highlights(&self) -> Vec<Bar> {
        self.bars(
            |s| s.highlight.map(|color| (color, s.size, s.family)),
            |s| {
                let extent = Extent::of(s);
                let color = s.highlight.unwrap_or(Color::BLACK);
                (-extent.ascent, extent.height(), color)
            },
        )
    }

    /// Los subrayados y tachados, que van por encima. Son continuos mientras el estilo no
    /// cambie: la negrita y la cursiva no los cortan.
    pub fn strokes(&self) -> Vec<Bar> {
        let ink = |s: Style| s.color.unwrap_or(Color::BLACK);
        let mut bars = self.bars(
            |s| s.underline.then_some((s.color, s.size, s.family)),
            |s| {
                let (offset, thickness) = fonts::underline(s);
                (offset - thickness / 2.0, thickness, ink(s))
            },
        );
        bars.extend(self.bars(
            |s| s.strike.then_some((s.color, s.size, s.family, s.script)),
            |s| {
                let (height, thickness) = fonts::strike(s);
                (-rise(s) - height - thickness / 2.0, thickness, ink(s))
            },
        ));
        bars
    }
}

/// Cuánto se levanta una letra sobre la línea de base, en puntos.
pub fn rise(style: Style) -> f32 {
    style.script.rise() * Extent::of(style).height()
}

/// Un lugar de una página, desde su esquina de arriba a la izquierda.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Point {
    pub page: usize,
    pub x: f32,
    pub y: f32,
}

/// Dónde quedó un renglón.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Place {
    page: usize,
    /// Esquina de arriba a la izquierda, desde la del lugar para el texto.
    x: f32,
    y: f32,
}

/// Una fila de una tabla, o la parte que entra en una hoja si es muy alta. Las medidas son
/// desde la esquina del lugar para el texto.
#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    pub page: usize,
    pub top: f32,
    pub bottom: f32,
    /// Bordes de las columnas, de izquierda a derecha.
    pub edges: Vec<f32>,
    /// Párrafos de cada celda.
    pub cells: Vec<Range<usize>>,
    pub borders: bool,
}

impl Row {
    /// Columna que corresponde a un lugar; las de las puntas llegan hasta el borde de la hoja.
    fn column_at(&self, x: f32) -> usize {
        let inner = &self.edges[1..self.edges.len() - 1];
        inner.partition_point(|e| *e <= x)
    }
}

/// Un párrafo ya repartido en renglones.
#[derive(PartialEq)]
struct Block {
    lines: Vec<Line>,
    /// Espacio antes y después.
    before: f32,
    after: f32,
    page_break: bool,
    cell: Option<Cell>,
    label: Option<String>,
    /// Dónde empieza el texto del primer renglón, después de la marca.
    first: f32,
}

impl Block {
    /// El mismo con otro número, si no hace falta repartir de nuevo los renglones.
    fn relabeled(
        mut self,
        paragraph: &Paragraph,
        label: &Option<String>,
        frame: &Frame,
    ) -> Option<Self> {
        if self.cell != paragraph.format.cell {
            return None;
        }
        if self.label == *label {
            return Some(self);
        }
        let new = label.as_deref()?;
        let mut room = Room::new(&paragraph.format, frame);
        let mut piece = place_label(paragraph, new, &mut room);
        let old = self.lines.first_mut()?.label.as_mut()?;
        if room.first != self.first {
            return None;
        }
        piece.x = old.x;
        *old = piece;
        self.label.clone_from(label);
        Some(self)
    }
}

#[derive(PartialEq)]
pub struct Layout {
    frame: Frame,
    paragraphs: Vec<Block>,
    /// Cuántos renglones hay antes de cada párrafo, y al final el total.
    before: Vec<usize>,
    /// Lugar de cada renglón, contando desde el principio del documento.
    places: Vec<Place>,
    /// Los renglones de cada página.
    pages: Vec<Vec<usize>>,
    rows: Vec<Row>,
    /// Hasta dónde llega el texto en la última página.
    bottom: f32,
}

/// Lo que ocupa una letra, o un renglón, por encima y por debajo de su línea de base.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Extent {
    pub ascent: f32,
    pub descent: f32,
}

impl Extent {
    pub fn of(style: Style) -> Self {
        let metrics = face(style).metrics;
        Self {
            ascent: metrics.ascent * style.size.points(),
            descent: metrics.descent * style.size.points(),
        }
    }

    pub fn height(self) -> f32 {
        self.ascent + self.descent
    }

    fn max(self, other: Self) -> Self {
        Self {
            ascent: self.ascent.max(other.ascent),
            descent: self.descent.max(other.descent),
        }
    }

    /// Recortado para no salirse de otro.
    pub fn within(self, other: Self) -> Self {
        Self {
            ascent: self.ascent.min(other.ascent),
            descent: self.descent.min(other.descent),
        }
    }
}

impl Layout {
    pub fn new(text: &Text, frame: Frame) -> Self {
        let mut layout = Self {
            frame,
            paragraphs: Vec::new(),
            before: Vec::new(),
            places: Vec::new(),
            pages: Vec::new(),
            rows: Vec::new(),
            bottom: 0.0,
        };
        layout.update(text, 0..0, text.paragraphs().len());
        layout
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// Rehace los párrafos que cambiaron: los de `old` ahora son `count`.
    pub fn update(&mut self, text: &Text, old: Range<usize>, count: usize) {
        let changed = old.start..old.start + count;
        // Los números de las listas dependen de todo lo anterior.
        let mut numbering = Numbering::default();
        let mut previous = std::mem::take(&mut self.paragraphs).into_iter();
        let mut blocks = Vec::with_capacity(text.paragraphs().len());
        for (i, paragraph) in text.paragraphs().iter().enumerate() {
            let counters = numbering.next(&paragraph.format);
            let label = paragraph
                .format
                .list
                .zip(counters)
                .map(|(l, c)| l.label(&c));
            if i == changed.start {
                previous.by_ref().take(old.len()).for_each(drop);
            }
            let kept = if changed.contains(&i) {
                None
            } else {
                let block = previous.next();
                block.and_then(|b| {
                    let frame = cell_frame(&self.frame, paragraph.format.cell);
                    b.relabeled(paragraph, &label, &frame)
                })
            };
            let frame = cell_frame(&self.frame, paragraph.format.cell);
            blocks.push(kept.unwrap_or_else(|| block(paragraph, label, &frame)));
        }
        self.paragraphs = blocks;
        self.paginate();
    }

    /// Cambia el lugar disponible.
    pub fn set_frame(&mut self, text: &Text, frame: Frame) {
        let old = std::mem::replace(&mut self.frame, frame);
        let same_lines = old.width == frame.width
            && old.left == frame.left
            && old.page_width == frame.page_width
            && (old.fields == frame.fields || !text.has_fields());
        if !same_lines {
            let count = text.paragraphs().len();
            self.update(text, 0..count, count);
        } else if old.height != frame.height {
            self.paginate();
        }
    }

    /// Alto de todo el texto, si entra en una página.
    pub fn height(&self) -> f32 {
        self.bottom
    }

    /// Reparte los renglones en páginas: cada uno va debajo del anterior mientras entre.
    fn paginate(&mut self) {
        self.before.clear();
        self.rows.clear();
        let mut count = 0;
        self.before.push(0);
        for block in &self.paragraphs {
            count += block.lines.len();
            self.before.push(count);
        }
        let mut flow = Flow {
            places: Vec::with_capacity(count),
            height: self.frame.height,
            page: 0,
            y: 0.0,
        };
        let mut after = 0.0;
        let mut i = 0;
        while let Some(block) = self.paragraphs.get(i) {
            let breaks = block.page_break && i > 0 && flow.height.is_finite();
            if let Some(cell) = block.cell {
                // Una fila completa.
                let same = |b: &&Block| {
                    b.cell
                        .is_some_and(|c| (c.table, c.row) == (cell.table, cell.row))
                };
                let end = i + self.paragraphs[i..].iter().take_while(same).count();
                flow.y += std::mem::take(&mut after);
                if breaks {
                    flow.next_page();
                }
                flow.row(&self.paragraphs, i..end, self.frame.width, &mut self.rows);
                i = end;
                continue;
            }
            flow.y += after + block.before;
            after = block.after;
            for (n, line) in block.lines.iter().enumerate() {
                let first = i == 0 && n == 0;
                if n == 0 && breaks {
                    flow.next_page();
                    flow.y = block.before;
                } else if !first && flow.y > 0.0 && flow.y + line.height > flow.height + SLACK {
                    // Arriba de una hoja no hace falta el espacio que separa los párrafos.
                    flow.next_page();
                }
                flow.place(0.0, line);
            }
            i += 1;
        }
        self.bottom = flow.y + after;
        self.places = flow.places;
        self.pages = vec![Vec::new(); flow.page + 1];
        for (i, place) in self.places.iter().enumerate() {
            self.pages[place.page].push(i);
        }
    }

    pub fn line_count(&self) -> usize {
        self.places.len()
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Los renglones de una página: párrafo, renglón y su esquina en la hoja.
    pub fn page_lines(&self, page: usize) -> impl Iterator<Item = (usize, &Line, f32, f32)> {
        self.pages[page].iter().map(|index| {
            let (paragraph, line) = self.line(*index);
            let place = self.places[*index];
            let (x, y) = (self.frame.left + place.x, self.frame.top + place.y);
            (paragraph, line, x, y)
        })
    }

    /// Las filas de tablas de una página.
    pub fn page_rows(&self, page: usize) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(move |r| r.page == page)
    }

    /// Dónde empieza el lugar de un párrafo, desde el margen, y su ancho: todo el del texto o el
    /// de su celda.
    pub fn column(&self, paragraph: usize) -> (f32, f32) {
        let cell = self.paragraphs[paragraph].cell;
        match (cell, self.row_of(paragraph)) {
            (Some(cell), Some(row)) => {
                let left = row.edges[usize::from(cell.column)] + insets(cell).0;
                (left, cell_frame(&self.frame, Some(cell)).width)
            }
            _ => (0.0, self.frame.width),
        }
    }

    /// La fila en la que está un párrafo, si es de una tabla.
    fn row_of(&self, paragraph: usize) -> Option<&Row> {
        self.paragraphs[paragraph].cell?;
        let next = self.rows.partition_point(|r| r.cells[0].start <= paragraph);
        // Si está partida, la primera parte.
        let start = self.rows[..next].last()?.cells[0].start;
        let first = self.rows.partition_point(|r| r.cells[0].start < start);
        self.rows.get(first)
    }

    /// Párrafo al que pertenece un renglón.
    fn paragraph_of(&self, line: usize) -> usize {
        // El último párrafo que empieza en ese renglón o antes.
        self.before.partition_point(|&b| b <= line).max(1) - 1
    }

    /// Número de renglón, contando desde el principio del documento.
    pub fn line_of(&self, p: Position) -> usize {
        let lines = &self.paragraphs[p.paragraph].lines;
        let line = lines.partition_point(|l| l.range.start <= p.offset).max(1) - 1;
        self.before[p.paragraph] + line
    }

    fn line(&self, index: usize) -> (usize, &Line) {
        let paragraph = self.paragraph_of(index);
        let line = &self.paragraphs[paragraph].lines[index - self.before[paragraph]];
        (paragraph, line)
    }

    /// Dónde se apoya el cursor: un punto sobre la línea de base.
    pub fn baseline(&self, p: Position) -> Point {
        let index = self.line_of(p);
        let line = self.line(index).1;
        let Place { page, x, y } = self.places[index];
        Point {
            page,
            x: self.frame.left + x + line.x(p.offset),
            y: self.frame.top + y + line.above,
        }
    }

    /// Medidas del renglón en el que está.
    pub fn line_extent(&self, p: Position) -> Extent {
        self.line(self.line_of(p)).1.extent
    }

    /// El lugar del texto más cercano a un punto.
    pub fn hit(&self, point: Point) -> Position {
        let page = point.page.min(self.page_count() - 1);
        let (x, y) = (point.x - self.frame.left, point.y - self.frame.top);
        let lines = &self.pages[page];
        // Lo último de la página que empieza más arriba que el punto: un renglón o una fila.
        let row = |index: usize| {
            let paragraph = self.paragraph_of(index);
            self.paragraphs[paragraph].cell?;
            let has = |r: &&Row| {
                r.cells[0].start <= paragraph && r.cells[r.cells.len() - 1].end > paragraph
            };
            self.page_rows(page).find(has)
        };
        let top = |index: usize| row(index).map_or(self.places[index].y, |r| r.top);
        let found = lines.iter().rev().find(|i| top(**i) <= y);
        let index = *found.or(lines.first()).unwrap_or(&0);
        let Some(row) = row(index) else {
            return self.at_line(index, x);
        };
        let cell = &row.cells[row.column_at(x)];
        let inside = lines
            .iter()
            .filter(|i| cell.contains(&self.paragraph_of(**i)));
        let above = inside.clone().rev().find(|i| self.places[**i].y <= y);
        match above.or(inside.clone().next()) {
            Some(index) => self.at_line(*index, x),
            // Esa celda terminó en una hoja anterior.
            None => self.at_line(self.before[cell.end] - 1, x),
        }
    }

    /// El lugar de un renglón más cercano a `x`, que es desde el margen.
    fn at_line(&self, index: usize, x: f32) -> Position {
        let (paragraph, line) = self.line(index);
        Position::new(paragraph, line.nearest(x - self.places[index].x))
    }

    /// El lugar que está un renglón más abajo, o más arriba, a esa distancia del borde de la
    /// hoja. En una tabla pasa a la fila de al lado, en la misma columna. `None` si no hay.
    pub fn step(&self, from: Position, down: bool, x: f32) -> Option<Position> {
        let x = x - self.frame.left;
        let index = self.line_of(from);
        let paragraph = from.paragraph;
        let cell = |p: usize| self.paragraphs[p].cell;
        // Los párrafos entre los que se puede ir de renglón en renglón.
        let row = self.row_of(paragraph);
        let own = match (row, cell(paragraph)) {
            (Some(row), Some(cell)) => row.cells[usize::from(cell.column)].clone(),
            _ => 0..self.paragraphs.len(),
        };
        let next = if down {
            Some(index + 1).filter(|i| *i < self.line_count())
        } else {
            index.checked_sub(1)
        };
        let next = match next {
            Some(next) if own.contains(&self.paragraph_of(next)) => next,
            _ => {
                // Sale de la celda: lo que hay después de toda la fila, o antes.
                let row = row?;
                if down {
                    let end = row.cells[row.cells.len() - 1].end;
                    (end < self.paragraphs.len()).then(|| self.before[end])?
                } else {
                    self.before[row.cells[0].start].checked_sub(1)?
                }
            }
        };
        // Si llegó a otra celda, la de la columna que corresponde.
        let to = self.paragraph_of(next);
        let next = match self.row_of(to) {
            Some(row) if !own.contains(&to) || cell(paragraph).is_none() => {
                let cell = &row.cells[row.column_at(x)];
                if down {
                    self.before[cell.start]
                } else {
                    self.before[cell.end] - 1
                }
            }
            _ => next,
        };
        Some(self.at_line(next, x))
    }

    /// El lugar que está a esa distancia hacia abajo, o hacia arriba si es negativa.
    pub fn jump(&self, from: Position, distance: f32, x: f32) -> Position {
        let height = self.frame.page_height;
        let start = self.baseline(from);
        let y = start.page as f32 * height + start.y + distance;
        let page = (y / height).clamp(0.0, (self.page_count() - 1) as f32) as usize;
        self.hit(Point {
            page,
            x,
            y: y - page as f32 * height,
        })
    }

    /// La imagen que está en un punto, y su rectángulo en la hoja: esquina y tamaño.
    pub fn picture_at(&self, point: Point) -> Option<Position> {
        let lines = self.page_lines(point.page.min(self.page_count() - 1));
        for (paragraph, line, x, y) in lines {
            let mut offset = line.range.start;
            for piece in &line.pieces {
                if let Some(picture) = piece.picture {
                    let (left, base) = (x + piece.x, y + line.above);
                    let inside = (left..left + piece.width).contains(&point.x)
                        && (base - picture.height.points()..base).contains(&point.y);
                    if inside {
                        return Some(Position::new(paragraph, offset));
                    }
                }
                offset += piece.count;
            }
        }
        None
    }

    /// Principio y fin del renglón en el que está.
    pub fn line_bounds(&self, p: Position) -> (Position, Position) {
        let (paragraph, line) = self.line(self.line_of(p));
        (
            Position::new(paragraph, line.range.start),
            Position::new(paragraph, line.last_offset()),
        )
    }
}

/// Un espacio común, que al final de un renglón puede quedar fuera del margen.
fn is_space(ch: char) -> bool {
    ch.is_whitespace() && !matches!(ch, '\u{a0}' | '\u{202f}' | '\u{2007}' | '\t' | LINE_BREAK)
}

/// Divide en palabras, espacios y tabulaciones, cortando donde cambia el estilo.
fn split(chars: &[Char], start: usize) -> impl Iterator<Item = Range<usize>> {
    let kind = |c: &Char| match c.ch {
        '\t' | LINE_BREAK => 2,
        ch if is_field(ch) => 2,
        _ if c.picture.is_some() => 2,
        ch if is_space(ch) => 1,
        _ => 0,
    };
    let mut from = 0;
    std::iter::from_fn(move || {
        let first = chars.get(from)?;
        let mut to = from + 1;
        while let Some(c) = chars.get(to)
            && kind(first) != 2
            && kind(c) == kind(first)
            && c.style == first.style
        {
            to += 1;
        }
        let range = start + from..start + to;
        from = to;
        Some(range)
    })
}

/// Convierte en figuras un pedazo y anota cuánto ocupa cada letra.
fn piece(chars: &[Char], fields: (usize, usize), widths: &mut Vec<f32>) -> Piece {
    let style = chars[0].style;
    if let Some(picture) = chars[0].picture {
        let width = picture.width.points();
        widths.push(width);
        return Piece {
            x: 0.0,
            width,
            style,
            rise: 0.0,
            text: String::new(),
            glyphs: Vec::new(),
            picture: Some(picture),
            count: 1,
        };
    }
    if is_field(chars[0].ch) {
        // Todo el número es una sola letra del texto.
        let (page, count) = fields;
        let number = if chars[0].ch == PAGE_NUMBER {
            page
        } else {
            count
        };
        let digits = number.to_string();
        let digits: Vec<Char> = digits.chars().map(|ch| Char::new(ch, style)).collect();
        let piece = piece(&digits, fields, &mut Vec::new());
        widths.push(piece.width);
        return Piece { count: 1, ..piece };
    }
    let text: String = chars.iter().map(|c| c.ch).collect();
    if matches!(chars[0].ch, '\t' | LINE_BREAK) {
        widths.push(0.0); // depende de dónde caiga
        return Piece {
            x: 0.0,
            width: 0.0,
            style,
            rise: 0.0,
            text,
            glyphs: Vec::new(),
            picture: None,
            count: 1,
        };
    }
    let glyphs = shape(&text, face(style));
    // Lo que ocupan las figuras de un grupo se reparte entre sus letras: en la ligadura
    // «fi», por ejemplo, el cursor puede pararse en el medio.
    let first = widths.len();
    widths.resize(first + chars.len(), 0.0);
    let index = |byte: usize| text[..byte].chars().count();
    let mut total = 0.0;
    let mut i = 0;
    while i < glyphs.len() {
        let cluster = glyphs[i].cluster;
        let mut advance = 0.0;
        while i < glyphs.len() && glyphs[i].cluster == cluster {
            advance += glyphs[i].advance * style.points();
            i += 1;
        }
        let end = glyphs.get(i).map_or(text.len(), |g| g.cluster);
        let (from, to) = (index(cluster), index(end));
        for width in &mut widths[first + from..first + to] {
            *width = advance / (to - from) as f32;
        }
        total += advance;
    }
    Piece {
        x: 0.0,
        width: total,
        style,
        rise: rise(style),
        text,
        glyphs,
        picture: None,
        count: chars.len(),
    }
}

/// Hasta dónde llega la parte entera de un número, o todo si no tiene decimales: `chars` es lo
/// que sigue a una tabulación decimal.
fn whole_part(chars: &[Char]) -> usize {
    let is_digit = |i: usize| chars.get(i).is_some_and(|c| c.ch.is_ascii_digit());
    let is_point = |i: usize| matches!(chars[i].ch, ',' | '.') && is_digit(i + 1);
    // El primer número que haya.
    let Some(start) = (0..chars.len()).find(|i| is_digit(*i) || is_point(*i)) else {
        return chars.len();
    };
    let inside = (start..chars.len()).take_while(|i| is_digit(*i) || is_point(*i));
    let end = start + inside.count();
    match (start..end).rev().find(|i| is_point(*i)) {
        // «1.234» son mil doscientos treinta y cuatro, y no uno y pico.
        Some(point) if chars[point].ch == '.' && end - point == 4 => end,
        Some(point) => point,
        None => end,
    }
}

/// Los puntos o las rayas que rellenan una tabulación. Quedan alineados de un renglón a otro.
fn fill(leader: Leader, style: Style, from: f32, to: f32) -> Option<Piece> {
    let char = Char::new(leader.char()?, style);
    let step = piece(&[char], (0, 0), &mut Vec::new()).width;
    if step <= 0.0 {
        return None;
    }
    let first = ((from + step * 0.5) / step).ceil();
    let count = ((to - step * 0.5) / step).floor() - first;
    if count < 1.0 {
        return None;
    }
    let chars = vec![char; count as usize];
    Some(Piece {
        x: first * step,
        ..piece(&chars, (0, 0), &mut Vec::new())
    })
}

/// Lo que separa al texto de los bordes de su celda: izquierda, derecha, arriba y abajo. Cada
/// línea se dibuja una sola vez: la comparten las celdas de los dos lados.
fn insets(cell: Cell) -> (f32, f32, f32, f32) {
    let border = |on: bool| if on && cell.borders { BORDER } else { 0.0 };
    (
        PADDING + border(true),
        PADDING + border(cell.column + 1 == cell.columns),
        PADDING + border(cell.row == 0),
        PADDING + border(true),
    )
}

/// El lugar para un párrafo: todo el ancho, o el de su celda.
fn cell_frame(frame: &Frame, cell: Option<Cell>) -> Frame {
    let Some(cell) = cell else {
        return *frame;
    };
    let width = frame.width * f32::from(cell.share) / f32::from(WHOLE);
    let (left, right, ..) = insets(cell);
    let width = (width - left - right).max(MIN_WIDTH);
    Frame {
        left: 0.0,
        width,
        page_width: width,
        ..*frame
    }
}

/// Va ubicando los renglones, uno debajo del otro.
struct Flow {
    places: Vec<Place>,
    /// Alto de cada página.
    height: f32,
    page: usize,
    y: f32,
}

impl Flow {
    fn next_page(&mut self) {
        self.page += 1;
        self.y = 0.0;
    }

    fn place(&mut self, x: f32, line: &Line) {
        self.places.push(Place {
            page: self.page,
            x,
            y: self.y,
        });
        self.y += line.height;
    }

    /// Ubica una fila de una tabla. Va entera en una hoja, salvo que no entre en ninguna.
    fn row(&mut self, blocks: &[Block], range: Range<usize>, width: f32, rows: &mut Vec<Row>) {
        let first = blocks[range.start].cell.expect("es de una tabla");
        let mut cells: Vec<Range<usize>> = Vec::new();
        let mut edges = vec![0.0];
        for i in range {
            let Some(cell) = blocks[i].cell else {
                continue;
            };
            match cells.last_mut() {
                Some(last) if blocks[last.start].cell.is_some_and(|c| c.is(cell)) => {
                    last.end = i + 1;
                }
                _ => {
                    cells.push(i..i + 1);
                    let last = edges[edges.len() - 1];
                    edges.push(last + width * f32::from(cell.share) / f32::from(WHOLE));
                }
            }
        }
        let (left, _, above, below) = insets(first);
        let content = |cell: &Range<usize>| -> f32 {
            let mut total = 0.0;
            for block in &blocks[cell.clone()] {
                let lines: f32 = block.lines.iter().map(|l| l.height).sum();
                total += block.before + lines + block.after;
            }
            total
        };
        let tallest = cells.iter().map(content).fold(0.0, f32::max);
        let total = above + tallest + below;
        if self.y > 0.0 && self.y + total > self.height + SLACK {
            self.next_page();
        }
        let (page, top) = (self.page, self.y);
        // Hasta dónde llega la celda más larga.
        let mut end = (page, top + total);
        let splits = top + total > self.height + SLACK;
        if splits {
            end = (page, top);
        }
        for (column, cell) in cells.iter().enumerate() {
            (self.page, self.y) = (page, top + above);
            let x = edges[column] + left;
            for block in &blocks[cell.clone()] {
                self.y += block.before;
                for line in &block.lines {
                    let start = self.y > above + SLACK;
                    if splits && start && self.y + line.height + below > self.height + SLACK {
                        self.next_page();
                        self.y = above;
                    }
                    self.place(x, line);
                }
                self.y += block.after;
            }
            if splits && (self.page, self.y + below) > end {
                end = (self.page, self.y + below);
            }
        }
        for part in page..=end.0 {
            rows.push(Row {
                page: part,
                top: if part == page { top } else { 0.0 },
                bottom: if part == end.0 { end.1 } else { self.height },
                edges: edges.clone(),
                cells: cells.clone(),
                borders: first.borders,
            });
        }
        (self.page, self.y) = end;
    }
}

fn block(paragraph: &Paragraph, label: Option<String>, frame: &Frame) -> Block {
    let mut room = Room::new(&paragraph.format, frame);
    let piece = label
        .as_deref()
        .map(|text| place_label(paragraph, text, &mut room));
    Block {
        lines: break_lines(paragraph, piece, &room, frame.fields),
        before: paragraph.format.before.points(),
        after: paragraph.format.after.points(),
        page_break: paragraph.format.page_break,
        cell: paragraph.format.cell,
        label,
        first: room.first,
    }
}

/// Ubica la viñeta o el número, y corre el principio del texto para que no lo pise.
fn place_label(paragraph: &Paragraph, text: &str, room: &mut Room) -> Piece {
    let style = label_style(paragraph);
    let chars: Vec<Char> = text.chars().map(|ch| Char::new(ch, style)).collect();
    let label = Piece {
        x: room.first,
        ..piece(&chars, (0, 0), &mut Vec::new())
    };
    // El texto empieza en la sangría o, si la marca no entra, en la tabulación que sigue.
    let end = label.x + label.width;
    room.first = if end < room.left {
        room.left
    } else {
        room.next_stop(end).0
    };
    label
}

/// Lugar disponible para los renglones de un párrafo, desde el margen izquierdo.
struct Room {
    /// Dónde empieza el primer renglón, y dónde los demás.
    first: f32,
    left: f32,
    right: f32,
    stops: &'static [Stop],
}

impl Room {
    fn new(format: &Format, frame: &Frame) -> Self {
        // Con sangrías exageradas queda algo de lugar igual, y siempre dentro de la hoja.
        let (left, first) = format.indents();
        let left = left.points().clamp(-frame.left, frame.width - MIN_WIDTH);
        let first = left + first.points();
        let first = first.clamp(-frame.left, frame.width - MIN_WIDTH);
        let right = frame.width - format.right.points();
        let most = (frame.width + frame.right_margin()).max(first.max(left) + MIN_WIDTH);
        Self {
            first,
            left,
            right: right.clamp(first.max(left) + MIN_WIDTH, most),
            stops: format.stops.all(),
        }
    }

    /// La tabulación que sigue a `x`: dónde está, y cómo es.
    fn next_stop(&self, x: f32) -> (f32, Kind, Leader) {
        let place = |stop: &Stop| match stop.kind {
            Kind::Left => stop.at.points(),
            // Lo que termina en el margen, o un poco después, termina en el margen.
            _ => stop.at.points().min(self.right),
        };
        let own = self.stops.iter().filter(|s| place(s) <= self.right + SLACK);
        let last = own.clone().map(place).next_back();
        let own = own.clone().find(|s| place(s) > x + SLACK);
        let common = |at| (at, Kind::Left, Leader::None);
        match own {
            // La sangría hace de tabulación para el primer renglón, si empieza antes.
            Some(own) if x + SLACK < self.left && self.left < place(own) => common(self.left),
            Some(own) => (place(own), own.kind, own.leader),
            None => {
                let from = last.map_or(x, |last| last.max(x)) - self.left;
                common(self.left + ((from + SLACK) / TAB).floor() * TAB + TAB)
            }
        }
    }

    /// Cuánto avanza una tabulación que empieza en `x`, según lo que viene después.
    fn tab(&self, x: f32, after: &[Char], widths: &[f32]) -> f32 {
        let (at, kind, _) = self.next_stop(x);
        let start = if kind == Kind::Left {
            at
        } else {
            let ends = |c: &Char| matches!(c.ch, '\t' | LINE_BREAK);
            let count = after.iter().position(ends).unwrap_or(after.len());
            let width: f32 = widths[..count].iter().sum();
            let start = match kind {
                Kind::Left | Kind::Right => at - width,
                Kind::Center => at - width / 2.0,
                Kind::Decimal => {
                    let whole = whole_part(&after[..count]);
                    at - widths[..whole].iter().sum::<f32>()
                }
            };
            start.min(self.right - width).max(x)
        };
        start - x
    }

    fn start(&self, line: usize) -> f32 {
        if line == 0 { self.first } else { self.left }
    }
}

/// Aspecto de la viñeta o del número: el de la primera letra del párrafo. Las viñetas usan
/// siempre la misma tipografía, porque muchas no las tienen.
pub fn label_style(paragraph: &Paragraph) -> Style {
    let style = paragraph.chars.first().map_or(paragraph.mark, |c| c.style);
    let style = Style {
        underline: false,
        strike: false,
        script: Script::Normal,
        highlight: None,
        ..style
    };
    match paragraph.format.list {
        Some(list) if list.marker.is_bullet() => Style {
            size: style.size,
            color: style.color,
            ..Style::default()
        },
        _ => style,
    }
}

fn break_lines(
    paragraph: &Paragraph,
    mut label: Option<Piece>,
    room: &Room,
    fields: (usize, usize),
) -> Vec<Line> {
    let chars = &paragraph.chars[..];
    let mut widths = Vec::with_capacity(chars.len());
    let pieces: Vec<(Range<usize>, Piece)> = split(chars, 0)
        .map(|r| (r.clone(), piece(&chars[r], fields, &mut widths)))
        .collect();

    // Letras antes de las que se puede cortar.
    let mut allowed = vec![false; chars.len() + 1];
    if !chars.is_empty() {
        let text: String = chars.iter().map(|c| c.ch).collect();
        let mut breaks = unicode_linebreak::linebreaks(&text).peekable();
        for (i, (byte, _)) in text.char_indices().enumerate() {
            while breaks.next_if(|(b, _)| *b < byte).is_some() {}
            allowed[i] = breaks.peek().is_some_and(|(b, _)| *b == byte);
        }
    }

    let mut ranges = Vec::new();
    let (mut start, mut x) = (0, room.first);
    let mut last_break = None;
    let mut i = 0;
    while i < chars.len() {
        if allowed[i] && i > start {
            last_break = Some(i);
        }
        let ch = chars[i].ch;
        let width = if ch == '\t' {
            widths[i] = room.tab(x, &chars[i + 1..], &widths[i + 1..]);
            widths[i]
        } else {
            widths[i]
        };
        if x + width > room.right + SLACK && i > start && !is_space(ch) && ch != LINE_BREAK {
            // Una palabra más larga que el renglón se corta donde haga falta.
            let end = last_break.take().unwrap_or(i);
            ranges.push(start..end);
            (start, x, i) = (end, room.left, end);
            continue;
        }
        x += width;
        i += 1;
        if ch == LINE_BREAK {
            ranges.push(start..i);
            (start, x) = (i, room.left);
            last_break = None;
        }
    }
    ranges.push(start..chars.len());

    let count = ranges.len();
    let mut pieces = pieces.into_iter().peekable();
    let mut lines = Vec::with_capacity(count);
    for (n, range) in ranges.into_iter().enumerate() {
        // Un renglón vacío tiene la altura de lo que lo precede: el salto de renglón o, en
        // un párrafo sin letras, su marca.
        let previous = range.start.checked_sub(1).map(|i| chars[i].style);
        let own = &chars[range.clone()];
        let letters = own.chunk_by(|a, b| a.style == b.style && a.picture == b.picture);
        let letters = letters.filter(|run| run[0].picture.is_none());
        let letters = letters
            .map(|run| Extent::of(run[0].style))
            .reduce(Extent::max);
        let pictures = own.iter().filter_map(|c| c.picture);
        let pictures = pictures
            .map(|p| Extent {
                ascent: p.height.points(),
                descent: 0.0,
            })
            .reduce(Extent::max);
        let extent = match (letters, pictures) {
            (Some(a), Some(b)) => a.max(b),
            (Some(one), None) | (None, Some(one)) => one,
            (None, None) => Extent::of(previous.unwrap_or(paragraph.mark)),
        };
        let label = label.take();
        let extent = label
            .as_ref()
            .map_or(extent, |l| extent.max(Extent::of(l.style)));
        // Más de 100 % agrega lugar por debajo; menos, lo quita por encima.
        let natural = extent.height();
        let spacing = f32::from(paragraph.format.spacing) / 100.0;
        let height = match pictures {
            None => natural * spacing,
            // Con una imagen, el interlineado cuenta solo para las letras.
            Some(_) => {
                let letters = letters.map_or(0.0, Extent::height);
                natural + letters * (spacing - 1.0).max(0.0)
            }
        };
        let mut line = Line {
            stops: Vec::with_capacity(range.len() + 1),
            label,
            pieces: Vec::new(),
            leaders: Vec::new(),
            last: n + 1 == count,
            range: range.clone(),
            extent,
            height,
            above: extent.ascent - (natural - height).max(0.0),
            limit: room.right,
        };
        let mut x = room.start(n);
        line.stops.push(x);
        let mut add = |mut piece: Piece, widths: &[f32]| {
            if piece.text == "\t" {
                piece.width = widths[0];
                let leader = room.next_stop(x).2;
                let filled = fill(leader, piece.style, x, x + piece.width);
                line.leaders.extend(filled);
            }
            piece.x = x;
            for width in widths {
                line.stops.push(line.stops[line.stops.len() - 1] + width);
            }
            x += piece.width;
            line.pieces.push(piece);
        };
        while let Some((whole, _)) = pieces.peek()
            && whole.start < range.end
        {
            let whole = whole.clone();
            if range.start <= whole.start && whole.end <= range.end {
                let (_, piece) = pieces.next().expect("recién se vio");
                add(piece, &widths[whole]);
            } else {
                // Un corte en el medio (un guion, una palabra larguísima): se rehace la
                // parte que le toca a este renglón.
                let part = whole.start.max(range.start)..whole.end.min(range.end);
                let mut own = Vec::new();
                let piece = piece(&chars[part], fields, &mut own);
                add(piece, &own);
                if whole.end > range.end {
                    break; // lo que falta es del renglón siguiente
                }
                pieces.next();
            }
        }
        arrange(&mut line, paragraph.format.align);
        lines.push(line);
    }
    lines
}

/// Acomoda un renglón según la alineación.
fn arrange(line: &mut Line, align: Align) {
    // Los espacios del final no cuentan: quedan fuera. En el último renglón sí, porque se
    // pueden estar escribiendo.
    let is_last = line.last;
    let is_blank = |p: &Piece, line_break: bool| {
        let blank = |c| is_space(c) || line_break && c == LINE_BREAK;
        p.picture.is_none() && p.text.chars().all(blank)
    };
    let trailing = |p: &&Piece| !is_last && is_blank(p, true);
    let count = line.pieces.len() - line.pieces.iter().rev().take_while(trailing).count();
    let end = line.pieces[..count].last().map(|p| p.x + p.width);
    let spare = (line.limit - end.unwrap_or(line.stops[0])).max(0.0);
    match align {
        Align::Left => {}
        Align::Center => shift(line, spare / 2.0),
        Align::Right => shift(line, spare),
        // El último renglón del párrafo queda como está.
        Align::Justify if line.last => {}
        Align::Justify => {
            // Se reparte entre los espacios que siguen a la última tabulación.
            let tab = line.pieces[..count].iter().rposition(|p| p.text == "\t");
            let from = tab.map_or(0, |i| i + 1);
            let is_gap = |p: &Piece| is_blank(p, false);
            let gaps = line.pieces[from..count].iter().filter(|p| is_gap(p));
            let spaces: usize = gaps.map(|p| p.count).sum();
            if spaces == 0 {
                return;
            }
            let extra = spare / spaces as f32;
            let (mut moved, mut stop) = (0.0, 0);
            for (i, piece) in line.pieces.iter_mut().enumerate() {
                piece.x += moved;
                let wider = i >= from && i < count && is_gap(piece);
                for _ in 0..piece.count {
                    if wider {
                        moved += extra;
                        piece.width += extra;
                    }
                    stop += 1;
                    line.stops[stop] += moved;
                }
            }
        }
    }
}

fn shift(line: &mut Line, distance: f32) {
    let marks = line.label.iter_mut().chain(&mut line.leaders);
    for piece in marks.chain(&mut line.pieces) {
        piece.x += distance;
    }
    for stop in &mut line.stops {
        *stop += distance;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::list::{List, Marker};

    const MARGIN: f32 = 56.69;
    const PAGE_WIDTH: f32 = 595.28;
    const PAGE_HEIGHT: f32 = 841.89;
    const TEXT_WIDTH: f32 = PAGE_WIDTH - 2.0 * MARGIN;
    const TEXT_HEIGHT: f32 = PAGE_HEIGHT - 2.0 * MARGIN;
    const A4: Frame = Frame {
        page_width: PAGE_WIDTH,
        page_height: PAGE_HEIGHT,
        left: MARGIN,
        top: MARGIN,
        width: TEXT_WIDTH,
        height: TEXT_HEIGHT,
        fields: (3, 12),
    };
    use crate::model::format::Length;
    use crate::model::text::{Script, Size};

    fn line_height(size: Size) -> f32 {
        Extent::of(Style {
            size,
            ..Style::default()
        })
        .height()
    }

    fn layout(text: &str) -> (Text, Layout) {
        let text = Text::plain(text, Style::default());
        let layout = Layout::new(&text, A4);
        (text, layout)
    }

    /// Lo que tiene que cumplir cualquier paginado.
    fn check(text: &Text, layout: &Layout) {
        for (paragraph, lines) in text.paragraphs().iter().zip(&layout.paragraphs) {
            let mut next = 0;
            for line in &lines.lines {
                assert_eq!(line.range.start, next);
                next = line.range.end;
                assert_eq!(line.stops.len(), line.range.len() + 1);
                let written: String = line.pieces.iter().map(|p| p.text.as_str()).collect();
                let expected: String = paragraph.chars[line.range.clone()]
                    .iter()
                    .map(|c| c.ch)
                    .collect();
                assert_eq!(written, expected);
                assert!(line.stops.is_sorted());
                // Los espacios del final pueden pasarse del margen; el resto, no.
                let visible = written.trim_end().chars().count();
                assert!(line.stops[visible] <= line.limit + 0.1, "{written:?}");
            }
            assert_eq!(next, paragraph.chars.len());
        }
    }

    #[test]
    fn corta_entre_palabras() {
        let words = "El veloz murciélago hindú comía feliz cardillo y kiwi. ".repeat(20);
        let (text, layout) = layout(&words);
        check(&text, &layout);
        assert!(layout.line_count() > 5);
        for line in &layout.paragraphs[0].lines[1..] {
            let first = text.paragraphs()[0].chars[line.range.start].ch;
            let previous = text.paragraphs()[0].chars[line.range.start - 1].ch;
            assert!(first != ' ' && previous == ' ');
        }
    }

    #[test]
    fn casos_raros() {
        for sample in [
            "",
            "\n\n",
            &"a".repeat(1000),
            &"casi-palabra-con-guiones-".repeat(40),
            &" ".repeat(900),
            &"\t".repeat(60),
            "a\tb\u{b}c\u{b}",
            &"oficina 😀 日本語 e\u{301}́ ".repeat(50),
        ] {
            let (text, layout) = layout(sample);
            check(&text, &layout);
        }
    }

    #[test]
    fn el_cursor_vuelve_al_mismo_lugar() {
        let sample =
            "Una oficina con fi y fl.\n\tTabulado, y un renglón bastante largo. ".repeat(60);
        let (text, layout) = layout(&sample);
        assert!(layout.page_count() > 1);
        for (paragraph, chars) in text.paragraphs().iter().enumerate() {
            for offset in 0..=chars.chars.len() {
                let p = Position::new(paragraph, offset);
                assert_eq!(layout.hit(layout.baseline(p)), p);
            }
        }
    }

    #[test]
    fn rehacer_una_parte_da_lo_mismo() {
        let (mut text, mut layout) = layout("uno\ndos\ntres\ncuatro");
        let new = Text::plain("x\ny\nz", Style::default());
        text.replace(Position::new(1, 1)..Position::new(2, 2), &new);
        layout.update(&text, 1..3, 3);
        let fresh = Layout::new(&text, A4);
        assert!(layout == fresh);
    }

    #[test]
    fn paginas() {
        // Los mismos que entran en LibreOffice con 12 puntos.
        let per_page = 52;
        let (_, one) = layout(&"\n".repeat(per_page - 1));
        assert_eq!(one.page_count(), 1);
        let (_, two) = layout(&"\n".repeat(per_page));
        assert_eq!(two.page_count(), 2);
        assert_eq!(two.page_lines(0).count(), per_page);
        assert_eq!(two.page_lines(1).count(), 1);
    }

    #[test]
    fn el_renglon_se_agranda_con_su_letra_mas_grande() {
        let mut text = Text::plain("chico GRANDE chico\notro", Style::default());
        let big = Style {
            size: Size::from_points(48.0),
            ..Style::default()
        };
        let range = Position::new(0, 6)..Position::new(0, 12);
        let new = text.slice(range.clone()).restyled(|_| big);
        text.replace(range, &new);
        text.set_mark(1, big);
        let layout = Layout::new(&text, A4);
        let lines: Vec<_> = layout.page_lines(0).collect();
        assert_eq!(lines[0].1.extent.height(), line_height(big.size));
        assert_eq!(
            lines[1].1.extent.height(),
            line_height(Size::default()),
            "tiene letras"
        );
        assert_eq!(lines[1].3, MARGIN + line_height(big.size));
        // Un párrafo vacío mide lo que diga su marca.
        let mut empty = Text::default();
        empty.set_mark(0, big);
        let layout = Layout::new(&empty, A4);
        assert_eq!(
            layout.page_lines(0).next().unwrap().1.extent.height(),
            line_height(big.size)
        );
    }

    #[test]
    fn letras_enormes() {
        let huge = Style {
            size: Size::MAX,
            ..Style::default()
        };
        let text = Text::plain("W😀W\nW\n", huge);
        let layout = Layout::new(&text, A4);
        check(&text, &layout);
        // No entran dos en una hoja, pero todas quedan en alguna.
        assert_eq!(layout.page_count(), layout.line_count());
        let (_, normal) = super::tests::layout(&"a\n".repeat(300));
        let jump = |from, distance| {
            let to = normal.jump(Position::new(from, 0), distance, MARGIN);
            to.paragraph
        };
        assert_eq!(jump(0, 1e6), 300);
        assert_eq!(jump(300, -1e6), 0);
        assert!((30..40).contains(&jump(0, 500.0)));
        assert!((160..170).contains(&jump(200, -500.0)));
    }

    const LONG: &str = "El veloz murciélago hindú comía feliz cardillo y kiwi. ";

    fn formatted(text: &str, format: Format) -> (Text, Layout) {
        let text = Text::plain(text, Style::default()).formatted(format);
        let layout = Layout::new(&text, A4);
        check(&text, &layout);
        (text, layout)
    }

    /// Principio y fin de las letras de cada renglón, sin los espacios del final.
    fn edges(layout: &Layout) -> Vec<(f32, f32)> {
        let lines = layout.paragraphs.iter().flat_map(|b| &b.lines);
        lines
            .map(|l| {
                let text: String = l.pieces.iter().map(|p| p.text.as_str()).collect();
                (l.stops[0], l.stops[text.trim_end().chars().count()])
            })
            .collect()
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.05
    }

    #[test]
    fn alineaciones() {
        let align = |align| Format {
            align,
            ..Format::default()
        };
        let sample = LONG.repeat(4) + "\u{b}corto";
        let left = edges(&formatted(&sample, align(Align::Left)).1);
        let count = left.len();
        assert!(count >= 4);
        for (from, to) in edges(&formatted(&sample, align(Align::Right)).1) {
            assert!(near(to, TEXT_WIDTH) && from > 0.0);
        }
        // Un espacio al final del párrafo sí ocupa lugar: se está escribiendo.
        let (_, open) = formatted("uno ", align(Align::Right));
        assert!(near(open.paragraphs[0].lines[0].x(4), TEXT_WIDTH));
        for (from, to) in edges(&formatted(&sample, align(Align::Center)).1) {
            assert!(near(from, TEXT_WIDTH - to));
        }
        let justified = edges(&formatted(&sample, align(Align::Justify)).1);
        assert_eq!(justified.len(), count, "no cambia dónde se corta");
        for (from, to) in &justified[..count - 1] {
            assert!(near(*from, 0.0) && near(*to, TEXT_WIDTH));
        }
        assert_eq!(justified[count - 1], left[count - 1]);
        // Un renglón vacío centrado tiene el cursor en el medio.
        let (_, empty) = formatted("", align(Align::Center));
        assert!(near(
            empty.baseline(Position::default()).x,
            PAGE_WIDTH / 2.0
        ));
    }

    #[test]
    fn tabulaciones_puestas_a_mano() {
        use crate::model::stops::Stops;
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.05, "{a} {b}");
        let cm = |cm: f32| cm * 72.0 / 2.54;
        let stop = |at, kind, leader| Stop {
            at: Length::from_cm(at),
            kind,
            leader,
        };
        let stops = Stops::new([
            stop(2.0, Kind::Left, Leader::None),
            stop(6.0, Kind::Center, Leader::None),
            stop(10.0, Kind::Right, Leader::Dots),
            stop(14.0, Kind::Decimal, Leader::None),
        ]);
        let lines = |text: &str, format: Format| {
            let mut text = Text::plain(text, Style::default());
            text.edit(|_, p| p.format = format);
            let layout = Layout::new(&text, A4);
            check(&text, &layout);
            layout.paragraphs.into_iter().next().unwrap().lines
        };
        let format = Format {
            stops,
            ..Format::default()
        };
        let line = &lines("a\tb\tcasa\tfin\t1.234,56 kg\tz", format)[0];
        near(line.x(2), cm(2.0));
        near((line.x(4) + line.x(8)) / 2.0, cm(6.0));
        near(line.x(12), cm(10.0));
        near(line.x(18), cm(14.0));
        // Después de la última siguen las comunes, y siempre queda lugar.
        near((line.x(25) / TAB).round() * TAB, line.x(25));
        assert!(line.x(25) > line.x(24));
        // Los puntos van en el hueco, alineados de un renglón a otro.
        let [dots] = &line.leaders[..] else {
            panic!("{:?}", line.leaders);
        };
        assert!(dots.x >= line.x(8) && dots.x + dots.width <= line.x(9) + 0.1);
        let step = dots.width / dots.text.len() as f32;
        near((dots.x / step).round() * step, dots.x);
        // Los que no tienen coma terminan donde los otros la tienen.
        for (text, end) in [
            ("\t\t\t\t1.234", 9),
            ("\t\t\t\t15 kg", 6),
            ("\t\t\t\tab", 6),
        ] {
            near(lines(text, format)[0].x(end), cm(14.0));
        }
        // Lo que no entra empuja, sin pisar lo anterior.
        let phrase = "una frase bastante más larga que esos seis centímetros";
        let end = phrase.chars().count();
        let long = &lines(&format!("{phrase}\tx"), format)[0];
        assert!(long.x(end) > cm(6.0) && long.x(end + 1) >= long.x(end));
        near(long.x(end + 2), cm(10.0));
        // Una a la derecha pasada del margen termina en el margen.
        let far = Format {
            stops: Stops::new([stop(30.0, Kind::Right, Leader::Line)]),
            ..Format::default()
        };
        let far = &lines("a\t12", far);
        assert_eq!(far.len(), 1);
        near(far[0].x(4), TEXT_WIDTH);
        // Con el primer renglón salido, la sangría cuenta como una más.
        let hanging = Format {
            left: Length::from_cm(1.5),
            first: Length::from_cm(-1.5),
            stops,
            ..Format::default()
        };
        near(lines("a\tb", hanging)[0].x(2), cm(1.5));
    }

    #[test]
    fn justificar_solo_después_de_la_tabulación() {
        let format = Format {
            align: Align::Justify,
            ..Format::default()
        };
        let (_, layout) = formatted("uno dos\ttres cuatro\u{b}fin", format);
        let line = &layout.paragraphs[0].lines[0];
        // La misma cuenta que LibreOffice: «tres» queda en la segunda tabulación.
        assert!(near(line.x(8), 2.0 * TAB), "{}", line.x(8));
        assert!(near(line.x(19), TEXT_WIDTH));
    }

    #[test]
    fn sangrias() {
        let format = Format {
            left: Length::from_cm(2.0),
            right: Length::from_cm(3.0),
            first: Length::from_cm(-1.0),
            ..Format::default()
        };
        let (_, layout) = formatted(&LONG.repeat(4), format);
        let cm = |cm| Length::from_cm(cm).points();
        for (i, (from, to)) in edges(&layout).into_iter().enumerate() {
            assert!(near(from, if i == 0 { cm(1.0) } else { cm(2.0) }));
            assert!(to <= TEXT_WIDTH - cm(3.0) + 0.05);
        }
        // Con el primer renglón salido, la primera tabulación lleva a la sangría.
        let (_, layout) = formatted("a\tb", format);
        assert!(near(layout.paragraphs[0].lines[0].x(2), cm(2.0)));
        // Aunque no dejen lugar, el texto entra en la hoja.
        for (left, right, first) in [
            (50.0, 50.0, 50.0),
            (-50.0, -50.0, -50.0),
            (17.0, 0.0, -90.0),
        ] {
            let format = Format {
                left: Length::from_cm(left),
                right: Length::from_cm(right),
                first: Length::from_cm(first),
                ..Format::default()
            };
            for (from, _) in edges(&formatted(LONG, format).1) {
                assert!((-MARGIN..=TEXT_WIDTH).contains(&from));
            }
        }
    }

    #[test]
    fn interlineado_y_espacio_entre_párrafos() {
        let tops = |format| -> Vec<(usize, f32)> {
            let (_, layout) = formatted("a\u{b}b\nc", format);
            layout.places.iter().map(|p| (p.page, p.y)).collect()
        };
        let line = line_height(Size::default());
        let format = Format {
            spacing: 150,
            before: Length::from_cm(1.0),
            after: Length::from_cm(0.5),
            ..Format::default()
        };
        let gap = Length::from_cm(1.0).points();
        let expected = [gap, gap + 1.5 * line, gap + 3.0 * line + 1.5 * gap];
        for ((page, y), expected) in tops(format).into_iter().zip(expected) {
            assert!(page == 0 && near(y, expected), "{y} {expected}");
        }
        // Con menos de 100 % las letras suben, para no dejar lugar de más.
        let (_, tight) = formatted(
            "a",
            Format {
                spacing: 80,
                ..Format::default()
            },
        );
        let above = Extent::of(Style::default()).ascent - 0.2 * line;
        assert!(near(tight.baseline(Position::default()).y, MARGIN + above));
        // Al empezar una hoja, el espacio de antes no se pone.
        let (_, long) = formatted(&"x\n".repeat(60), format);
        assert!(long.page_count() > 1);
        for page in 1..long.page_count() {
            assert_eq!(long.page_lines(page).next().unwrap().3, MARGIN);
        }
    }

    #[test]
    fn franjas() {
        let style = Style {
            underline: true,
            highlight: Some(Color([255, 255, 0])),
            ..Style::default()
        };
        let mut text = Text::plain("uno dos tres", style);
        let range = Position::new(0, 4)..Position::new(0, 7);
        let new = text.slice(range.clone()).restyled(|s| Style {
            bold: true,
            strike: true,
            script: Script::Super,
            ..s
        });
        text.replace(range, &new);
        let layout = Layout::new(&text, A4);
        let line = &layout.paragraphs[0].lines[0];
        assert_eq!(
            line.highlights().len(),
            1,
            "seguido aunque cambie la negrita"
        );
        let strokes = line.strokes();
        assert_eq!(strokes.len(), 2, "un subrayado y un tachado");
        assert_eq!(strokes[0].from, 0.0);
        assert!(near(strokes[0].to, line.x(12)));
        assert!(near(strokes[1].from, line.x(4)) && near(strokes[1].to, line.x(7)));
        assert!(strokes[1].top < -4.0, "sube con la letra");
        assert_eq!(
            line.height,
            line_height(Size::default()),
            "no cambia el renglón"
        );
    }

    #[test]
    fn listas() {
        let list = |marker, level| Format {
            list: Some(List {
                level,
                ..List::new(marker)
            }),
            ..Format::default()
        };
        let cm = |cm| Length::from_cm(cm).points();
        let (_, layout) = formatted(&LONG.repeat(3), list(Marker::NUMBERS[0], 0));
        let lines = &layout.paragraphs[0].lines;
        let label = lines[0].label.as_ref().unwrap();
        assert_eq!(label.text, "1.");
        assert!(near(label.x, cm(0.635)));
        // Las mismas medidas que en LibreOffice.
        for line in lines {
            assert!(near(line.stops[0], cm(1.27)));
        }
        assert!(lines[1].label.is_none());
        // Una marca que no entra empuja el texto a la tabulación que sigue.
        let mut text = Text::plain("a", Style::default()).formatted(list(Marker::NUMBERS[0], 0));
        text.edit(|_, p| {
            if let Some(list) = &mut p.format.list {
                list.start = crate::model::list::Start::At(1888);
            }
        });
        let layout = Layout::new(&text, A4);
        assert!(near(layout.paragraphs[0].lines[0].stops[0], cm(1.27) + TAB));
        // Centrada, la marca va con el texto.
        let centered = Format {
            align: Align::Center,
            ..list(Marker::BULLETS[0], 0)
        };
        let (_, layout) = formatted("centro", centered);
        let line = &layout.paragraphs[0].lines[0];
        let label = line.label.as_ref().unwrap();
        assert!(near(line.stops[0] - label.x, cm(0.635)));
        assert!(near(label.x - cm(0.635), TEXT_WIDTH - line.x(6)));
    }

    #[test]
    fn cambiar_una_lista_rehace_las_que_siguen() {
        let format = Format {
            list: Some(List::new(Marker::NUMBERS[0])),
            ..Format::default()
        };
        let mut text = Text::plain("a\nb\nc", Style::default()).formatted(format);
        let mut layout = Layout::new(&text, A4);
        text.set_format(0, Format::default());
        layout.update(&text, 0..1, 1);
        assert!(layout == Layout::new(&text, A4));
        assert_eq!(layout.paragraphs[2].label.as_deref(), Some("2."));
        // También cuando el número nuevo no entra en el mismo lugar.
        for start in [7, 95, 1500] {
            text.edit(|i, p| {
                if let (1, Some(list)) = (i, &mut p.format.list) {
                    list.start = crate::model::list::Start::At(start);
                }
            });
            layout.update(&text, 1..2, 1);
            assert!(layout == Layout::new(&text, A4));
        }
    }

    #[test]
    fn salto_de_página_con_espacio_antes() {
        let format = Format {
            before: Length::from_cm(1.0),
            page_break: true,
            ..Format::default()
        };
        let mut text = Text::plain("a\nb", Style::default());
        text.set_format(1, format);
        let layout = Layout::new(&text, A4);
        // Después de un salto puesto a mano, el espacio sí se respeta.
        let place = layout.places[1];
        assert!(place.page == 1 && near(place.y, Length::from_cm(1.0).points()));
        // En el primer párrafo no deja una hoja vacía.
        text.set_format(0, format);
        assert_eq!(Layout::new(&text, A4).page_count(), 2);
    }

    #[test]
    fn campos() {
        use crate::model::text::PAGE_COUNT;
        let style = Style::default();
        let chars = [PAGE_NUMBER, 'x', PAGE_COUNT].map(|ch| Char::new(ch, style));
        let text = Text::new(vec![Paragraph::new(chars.to_vec(), style)]);
        let layout = Layout::new(&text, A4);
        let line = &layout.paragraphs[0].lines[0];
        let shown: String = line.pieces.iter().map(|p| p.text.as_str()).collect();
        assert_eq!((shown.as_str(), line.stops.len()), ("3x12", 4));
        assert!(near(line.x(3) - line.x(2), 2.0 * line.x(1)));
    }
}
