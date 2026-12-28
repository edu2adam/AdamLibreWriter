//! Reparte el texto en renglones y páginas. Todas las medidas son en puntos (1/72 de
//! pulgada). La pantalla y el PDF usan este mismo resultado, así que siempre coinciden.

use super::fonts::{Face, Glyph, shape};
use super::text::{Char, LINE_BREAK, Paragraph, Position, Style, Text};
use std::ops::Range;

/// Hoja A4.
pub const PAGE_WIDTH: f32 = 595.28;
pub const PAGE_HEIGHT: f32 = 841.89;
/// Dos centímetros.
pub const MARGIN: f32 = 56.69;
pub const TEXT_WIDTH: f32 = PAGE_WIDTH - 2.0 * MARGIN;
pub const FONT_SIZE: f32 = 12.0;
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

#[derive(Default)]
pub struct Layout {
    /// Renglones de cada párrafo.
    paragraphs: Vec<Vec<Line>>,
    /// Cuántos renglones hay antes de cada párrafo, y al final el total.
    before: Vec<usize>,
}

pub fn line_height() -> f32 {
    Face::Regular.metrics().line_height * FONT_SIZE
}

fn lines_per_page() -> usize {
    ((PAGE_HEIGHT - 2.0 * MARGIN) / line_height()) as usize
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
        self.before.clear();
        let mut total = 0;
        self.before.push(0);
        for lines in &self.paragraphs {
            total += lines.len();
            self.before.push(total);
        }
    }

    pub fn line_count(&self) -> usize {
        self.before.last().copied().unwrap_or(0)
    }

    pub fn page_count(&self) -> usize {
        self.line_count().div_ceil(lines_per_page()).max(1)
    }

    /// Los renglones de una página: párrafo, renglón y dónde empieza (hacia abajo).
    pub fn page_lines(&self, page: usize) -> impl Iterator<Item = (usize, &Line, f32)> {
        let first = page * lines_per_page();
        let last = (first + lines_per_page()).min(self.line_count());
        let mut paragraph = self.paragraph_of(first);
        (first..last).map(move |index| {
            while self.before[paragraph + 1] <= index {
                paragraph += 1;
            }
            let line = &self.paragraphs[paragraph][index - self.before[paragraph]];
            (paragraph, line, top(index).1)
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

    /// Dónde se dibuja el cursor: la punta de arriba.
    pub fn caret(&self, p: Position) -> Point {
        let index = self.line_of(p);
        let (page, y) = top(index);
        let x = MARGIN + self.line(index).1.x(p.offset);
        Point { page, x, y }
    }

    /// El lugar del texto más cercano a un punto.
    pub fn hit(&self, point: Point) -> Position {
        let count = lines_per_page();
        let row = ((point.y - MARGIN) / line_height()).max(0.0) as usize;
        let index = point.page * count + row.min(count - 1);
        self.at_line(index, point.x)
    }

    /// El lugar más cercano a `x` en un renglón (o en el último, si no hay tantos).
    pub fn at_line(&self, index: usize, x: f32) -> Position {
        let (paragraph, line) = self.line(index.min(self.line_count() - 1));
        Position::new(paragraph, line.nearest(x - MARGIN))
    }

    /// Principio y fin del renglón en el que está.
    pub fn line_bounds(&self, p: Position) -> (Position, Position) {
        let (paragraph, line) = self.line(self.line_of(p));
        (
            Position::new(paragraph, line.range.start),
            Position::new(paragraph, line.last_offset()),
        )
    }

    /// Principio de una página, o de la última si no hay tantas.
    pub fn page_start(&self, page: usize) -> Position {
        let page = page.min(self.page_count() - 1);
        let (paragraph, line) = self.line(page * lines_per_page());
        Position::new(paragraph, line.range.start)
    }

    /// Renglones que entran en una pantalla de esa altura.
    pub fn lines_in(height: f32) -> usize {
        ((height / line_height()) as usize).max(1)
    }
}

/// Página de un renglón y a qué altura empieza.
fn top(line: usize) -> (usize, f32) {
    let count = lines_per_page();
    let y = MARGIN + (line % count) as f32 * line_height();
    (line / count, y)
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
    let glyphs = shape(&text, Face::of(style));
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
            advance += glyphs[i].advance * FONT_SIZE;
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

fn break_lines(chars: &Paragraph) -> Vec<Line> {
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
        let mut line = Line {
            stops: Vec::with_capacity(range.len() + 1),
            pieces: Vec::new(),
            last: n + 1 == count,
            range: range.clone(),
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
                let expected: String = paragraph[line.range.clone()].iter().map(|c| c.ch).collect();
                assert_eq!(written, expected);
                assert!(line.stops.is_sorted());
                // Los espacios del final pueden pasarse del margen; el resto, no.
                let visible = written.trim_end().chars().count();
                assert!(line.stops[visible] <= TEXT_WIDTH + 0.1, "{written:?}");
            }
            assert_eq!(next, paragraph.len());
        }
    }

    #[test]
    fn corta_entre_palabras() {
        let words = "El veloz murciélago hindú comía feliz cardillo y kiwi. ".repeat(20);
        let (text, layout) = layout(&words);
        check(&text, &layout);
        assert!(layout.line_count() > 5);
        for line in &layout.paragraphs[0][1..] {
            let first = text.paragraphs()[0][line.range.start].ch;
            let previous = text.paragraphs()[0][line.range.start - 1].ch;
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
            for offset in 0..=chars.len() {
                let p = Position::new(paragraph, offset);
                let mut point = layout.caret(p);
                point.y += line_height() / 2.0;
                assert_eq!(layout.hit(point), p);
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
        assert_eq!(layout.paragraphs, fresh.paragraphs);
        assert_eq!(layout.before, fresh.before);
    }

    #[test]
    fn paginas() {
        let per_page = lines_per_page();
        let (_, one) = layout(&"\n".repeat(per_page - 1));
        assert_eq!(one.page_count(), 1);
        let (_, two) = layout(&"\n".repeat(per_page));
        assert_eq!(two.page_count(), 2);
        assert_eq!(two.page_lines(0).count(), per_page);
        assert_eq!(two.page_lines(1).count(), 1);
        assert_eq!(two.page_start(1), Position::new(per_page, 0));
    }
}
