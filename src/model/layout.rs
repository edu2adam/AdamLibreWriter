//! Reparte el texto en renglones y páginas. Todas las medidas son en puntos (1/72 de
//! pulgada). La pantalla y el PDF usan este mismo resultado, así que siempre coinciden.

use super::fonts::{Glyph, face, shape};
use super::text::{Char, LINE_BREAK, Paragraph, Position, Style, Text};
use std::ops::Range;

/// Hoja A4.
pub const PAGE_WIDTH: f32 = 595.28;
pub const PAGE_HEIGHT: f32 = 841.89;
/// Dos centímetros.
pub const MARGIN: f32 = 56.69;
pub const TEXT_WIDTH: f32 = PAGE_WIDTH - 2.0 * MARGIN;
/// Alto disponible para el texto.
const TEXT_HEIGHT: f32 = PAGE_HEIGHT - 2.0 * MARGIN;
/// Distancia entre tabulaciones: 1,25 cm.
const TAB: f32 = 35.43;
/// Tolerancia para los redondeos.
const SLACK: f32 = 0.01;

/// Letras seguidas del mismo estilo: una palabra, espacios o una tabulación.
#[derive(Clone, PartialEq, Debug)]
pub struct Piece {
    pub x: f32,
    pub width: f32,
    pub style: Style,
    pub text: String,
    /// Vacío en las tabulaciones y saltos.
    pub glyphs: Vec<Glyph>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    /// Letras del párrafo que tiene.
    pub range: Range<usize>,
    pub pieces: Vec<Piece>,
    /// Medidas de su letra más alta. Todas se apoyan en la misma línea de base.
    pub extent: Extent,
    /// Distancia al margen de cada lugar entre letras, incluidas las dos puntas.
    pub stops: Vec<f32>,
    /// Si es el último del párrafo.
    last: bool,
}

impl Line {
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
    /// Borde de arriba, desde el de la hoja.
    y: f32,
}

#[derive(Default, PartialEq)]
pub struct Layout {
    /// Renglones de cada párrafo.
    paragraphs: Vec<Vec<Line>>,
    /// Cuántos renglones hay antes de cada párrafo, y al final el total.
    before: Vec<usize>,
    /// Lugar de cada renglón, contando desde el principio del documento.
    places: Vec<Place>,
    /// Primer renglón de cada página, y al final el total.
    pages: Vec<usize>,
}

/// Lo que ocupa una letra, o un renglón, por encima y por debajo de su línea de base.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Extent {
    pub ascent: f32,
    /// Incluye el espacio hasta el renglón siguiente.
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
    pub fn new(text: &Text) -> Self {
        let mut layout = Self::default();
        layout.update(text, 0..0, text.paragraphs().len());
        layout
    }

    /// Rehace los párrafos que cambiaron: los de `old` ahora son `count`.
    pub fn update(&mut self, text: &Text, old: Range<usize>, count: usize) {
        let new = &text.paragraphs()[old.start..old.start + count];
        self.paragraphs.splice(old, new.iter().map(break_lines));
        self.paginate();
    }

    /// Reparte los renglones en páginas: cada uno va debajo del anterior mientras entre.
    fn paginate(&mut self) {
        self.before.clear();
        self.places.clear();
        self.pages.clear();
        self.before.push(0);
        self.pages.push(0);
        let mut y = 0.0;
        for lines in &self.paragraphs {
            for line in lines {
                if y > 0.0 && y + line.extent.height() > TEXT_HEIGHT + SLACK {
                    self.pages.push(self.places.len());
                    y = 0.0;
                }
                self.places.push(Place {
                    page: self.pages.len() - 1,
                    y: MARGIN + y,
                });
                y += line.extent.height();
            }
            self.before.push(self.places.len());
        }
        self.pages.push(self.places.len());
    }

    pub fn line_count(&self) -> usize {
        self.places.len()
    }

    pub fn page_count(&self) -> usize {
        self.pages.len() - 1
    }

    /// Los renglones de una página: párrafo, renglón y dónde empieza (hacia abajo).
    pub fn page_lines(&self, page: usize) -> impl Iterator<Item = (usize, &Line, f32)> {
        let (first, last) = (self.pages[page], self.pages[page + 1]);
        let mut paragraph = self.paragraph_of(first);
        (first..last).map(move |index| {
            while self.before[paragraph + 1] <= index {
                paragraph += 1;
            }
            let line = &self.paragraphs[paragraph][index - self.before[paragraph]];
            (paragraph, line, self.places[index].y)
        })
    }

    /// Párrafo al que pertenece un renglón.
    fn paragraph_of(&self, line: usize) -> usize {
        // El último párrafo que empieza en ese renglón o antes.
        self.before.partition_point(|&b| b <= line).max(1) - 1
    }

    /// Número de renglón, contando desde el principio del documento.
    pub fn line_of(&self, p: Position) -> usize {
        let lines = &self.paragraphs[p.paragraph];
        let line = lines.partition_point(|l| l.range.start <= p.offset).max(1) - 1;
        self.before[p.paragraph] + line
    }

    fn line(&self, index: usize) -> (usize, &Line) {
        let paragraph = self.paragraph_of(index);
        let line = &self.paragraphs[paragraph][index - self.before[paragraph]];
        (paragraph, line)
    }

    /// Dónde se apoya el cursor: un punto sobre la línea de base.
    pub fn baseline(&self, p: Position) -> Point {
        let index = self.line_of(p);
        let line = self.line(index).1;
        let Place { page, y } = self.places[index];
        Point {
            page,
            x: MARGIN + line.x(p.offset),
            y: y + line.extent.ascent,
        }
    }

    /// Medidas del renglón en el que está.
    pub fn line_extent(&self, p: Position) -> Extent {
        self.line(self.line_of(p)).1.extent
    }

    /// El lugar del texto más cercano a un punto.
    pub fn hit(&self, point: Point) -> Position {
        let page = point.page.min(self.page_count() - 1);
        let (first, last) = (self.pages[page], self.pages[page + 1]);
        // El último renglón de la página que empieza más arriba que el punto.
        let above = self.places[first..last].partition_point(|p| p.y <= point.y);
        self.at_line(first + above.max(1) - 1, point.x)
    }

    /// El lugar más cercano a `x` en un renglón (o en el último, si no hay tantos).
    pub fn at_line(&self, index: usize, x: f32) -> Position {
        let (paragraph, line) = self.line(index.min(self.line_count() - 1));
        Position::new(paragraph, line.nearest(x - MARGIN))
    }

    /// Renglón que está a esa distancia hacia abajo, o hacia arriba si es negativa. Siempre
    /// avanza por lo menos uno, si lo hay.
    pub fn line_at_distance(&self, from: usize, distance: f32) -> usize {
        let height = |p: &Place| p.page as f32 * PAGE_HEIGHT + p.y;
        let target = height(&self.places[from]) + distance;
        let found = self.places.partition_point(|p| height(p) <= target);
        let found = found.max(1) - 1;
        if distance > 0.0 {
            found.max(from + 1).min(self.line_count() - 1)
        } else {
            found.min(from.saturating_sub(1))
        }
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
fn piece(chars: &[Char], widths: &mut Vec<f32>) -> Piece {
    let style = chars[0].style;
    let text: String = chars.iter().map(|c| c.ch).collect();
    if matches!(chars[0].ch, '\t' | LINE_BREAK) {
        widths.push(0.0); // depende de dónde caiga
        return Piece {
            x: 0.0,
            width: 0.0,
            style,
            text,
            glyphs: Vec::new(),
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
            advance += glyphs[i].advance * style.size.points();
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
        text,
        glyphs,
    }
}

/// Lo que avanza una tabulación que empieza en `x`.
fn tab(x: f32) -> f32 {
    ((x + SLACK) / TAB).floor() * TAB + TAB - x
}

fn break_lines(paragraph: &Paragraph) -> Vec<Line> {
    let chars = &paragraph.chars[..];
    let mut widths = Vec::with_capacity(chars.len());
    let pieces: Vec<(Range<usize>, Piece)> = split(chars, 0)
        .map(|r| (r.clone(), piece(&chars[r], &mut widths)))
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
    let (mut start, mut x) = (0, 0.0);
    let mut last_break = None;
    let mut i = 0;
    while i < chars.len() {
        if allowed[i] && i > start {
            last_break = Some(i);
        }
        let ch = chars[i].ch;
        let width = if ch == '\t' { tab(x) } else { widths[i] };
        if x + width > TEXT_WIDTH + SLACK && i > start && !is_space(ch) && ch != LINE_BREAK {
            // Una palabra más larga que el renglón se corta donde haga falta.
            let end = last_break.take().unwrap_or(i);
            ranges.push(start..end);
            (start, x, i) = (end, 0.0, end);
            continue;
        }
        x += width;
        i += 1;
        if ch == LINE_BREAK {
            ranges.push(start..i);
            (start, x) = (i, 0.0);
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
        let runs = chars[range.clone()].chunk_by(|a, b| a.style == b.style);
        let extents = runs.map(|run| Extent::of(run[0].style));
        let extent = extents
            .reduce(Extent::max)
            .unwrap_or_else(|| Extent::of(previous.unwrap_or(paragraph.mark)));
        let mut line = Line {
            stops: Vec::with_capacity(range.len() + 1),
            pieces: Vec::new(),
            last: n + 1 == count,
            range: range.clone(),
            extent,
        };
        let mut x = 0.0;
        line.stops.push(x);
        let mut add = |mut piece: Piece, widths: &[f32]| {
            if piece.text == "\t" {
                piece.width = tab(x);
            }
            piece.x = x;
            for width in widths {
                line.stops.push(if piece.text == "\t" {
                    x + piece.width
                } else {
                    line.stops[line.stops.len() - 1] + width
                });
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
                let piece = piece(&chars[part], &mut own);
                add(piece, &own);
                if whole.end > range.end {
                    break; // lo que falta es del renglón siguiente
                }
                pieces.next();
            }
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::text::Size;

    fn line_height(size: Size) -> f32 {
        Extent::of(Style {
            size,
            ..Style::default()
        })
        .height()
    }

    fn layout(text: &str) -> (Text, Layout) {
        let text = Text::plain(text, Style::default());
        let layout = Layout::new(&text);
        (text, layout)
    }

    /// Lo que tiene que cumplir cualquier paginado.
    fn check(text: &Text, layout: &Layout) {
        for (paragraph, lines) in text.paragraphs().iter().zip(&layout.paragraphs) {
            let mut next = 0;
            for line in lines {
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
                assert!(line.stops[visible] <= TEXT_WIDTH + 0.1, "{written:?}");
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
        for line in &layout.paragraphs[0][1..] {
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
        let fresh = Layout::new(&text);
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
        let layout = Layout::new(&text);
        let lines: Vec<_> = layout.page_lines(0).collect();
        assert_eq!(lines[0].1.extent.height(), line_height(big.size));
        assert_eq!(
            lines[1].1.extent.height(),
            line_height(Size::default()),
            "tiene letras"
        );
        assert_eq!(lines[1].2, MARGIN + line_height(big.size));
        // Un párrafo vacío mide lo que diga su marca.
        let mut empty = Text::default();
        empty.set_mark(0, big);
        let layout = Layout::new(&empty);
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
        let layout = Layout::new(&text);
        check(&text, &layout);
        // No entran dos en una hoja, pero todas quedan en alguna.
        assert_eq!(layout.page_count(), layout.line_count());
        let (_, normal) = super::tests::layout(&"a\n".repeat(300));
        for (from, distance) in [(0, 1.0), (0, 500.0), (200, -500.0), (200, -1.0), (0, 1e6)] {
            let to = normal.line_at_distance(from, distance);
            assert!((to > from) == (distance > 0.0) && to < normal.line_count());
        }
        assert_eq!(normal.line_at_distance(0, -10.0), 0);
        assert_eq!(normal.line_at_distance(300, 10.0), 300);
    }
}
