//! El texto con formato: párrafos hechos de letras, cada una con su estilo.

use super::fonts::Family;
use std::ops::Range;
use unicode_normalization::UnicodeNormalization;

/// Salto de renglón dentro de un párrafo (Mayús+Entrar).
pub const LINE_BREAK: char = '\n';

/// Tamaño de letra, en décimas de punto: así «10,5» es exacto.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Size(u16);

impl Size {
    pub const MIN: Self = Self(20);
    pub const MAX: Self = Self(4000);
    /// Los que ofrece la lista, y por los que pasan los botones de agrandar y achicar.
    pub const COMMON: [Self; 21] = [
        Self(80),
        Self(90),
        Self(100),
        Self(105),
        Self(110),
        Self(120),
        Self(140),
        Self(160),
        Self(180),
        Self(200),
        Self(220),
        Self(240),
        Self(260),
        Self(280),
        Self(320),
        Self(360),
        Self(400),
        Self(480),
        Self(600),
        Self(720),
        Self(960),
    ];

    /// El más cercano que se puede usar.
    pub fn from_points(points: f32) -> Self {
        let tenths = (points * 10.0).round();
        Self(tenths.clamp(f32::from(Self::MIN.0), f32::from(Self::MAX.0)) as u16)
    }

    pub fn points(self) -> f32 {
        f32::from(self.0) / 10.0
    }

    /// Lo que escribió el usuario: «14», «10,5» o «12 pt». `None` si no es un tamaño.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().trim_end_matches("pt").trim_end();
        let points: f32 = text.replace(',', ".").parse().ok()?;
        (points.is_finite() && points > 0.0).then(|| Self::from_points(points))
    }

    /// El siguiente de la lista, más grande o más chico. Después de 96, de a 10 puntos.
    pub fn step(self, bigger: bool) -> Self {
        let last = Self::COMMON[Self::COMMON.len() - 1];
        let next = if bigger {
            let next = Self::COMMON.into_iter().find(|s| *s > self);
            next.unwrap_or(Self(self.0 + 100))
        } else if self > last {
            Self(self.0 - 100).max(last)
        } else {
            let next = Self::COMMON.into_iter().rev().find(|s| *s < self);
            next.unwrap_or(Self(self.0.saturating_sub(10)))
        };
        next.clamp(Self::MIN, Self::MAX)
    }
}

impl Default for Size {
    fn default() -> Self {
        Self(120)
    }
}

/// Con coma, como se escribe en castellano.
impl std::fmt::Display for Size {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = self.points().to_string();
        f.write_str(&text.replace('.', ","))
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub size: Size,
    pub family: Family,
}

/// Cada formato que se puede poner o quitar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Attribute {
    Bold,
    Italic,
    Underline,
}

impl Style {
    /// El subrayado (o su ausencia) sigue igual de una letra a la otra.
    pub fn same_line(self, other: Self) -> bool {
        self.underline == other.underline && self.size == other.size && self.family == other.family
    }

    pub fn has(self, attribute: Attribute) -> bool {
        match attribute {
            Attribute::Bold => self.bold,
            Attribute::Italic => self.italic,
            Attribute::Underline => self.underline,
        }
    }

    pub fn with(mut self, attribute: Attribute, on: bool) -> Self {
        match attribute {
            Attribute::Bold => self.bold = on,
            Attribute::Italic => self.italic = on,
            Attribute::Underline => self.underline = on,
        }
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Char {
    pub ch: char,
    pub style: Style,
}

#[derive(Clone, Default, Debug)]
pub struct Paragraph {
    pub chars: Vec<Char>,
    /// Formato de un párrafo sin letras: da la altura del renglón y el estilo de lo que se
    /// escriba. Si tiene letras no se usa.
    pub mark: Style,
}

impl Paragraph {
    pub fn new(chars: Vec<Char>, mark: Style) -> Self {
        Self { chars, mark }
    }
}

/// Dos párrafos son iguales si se ven iguales.
impl PartialEq for Paragraph {
    fn eq(&self, other: &Self) -> bool {
        self.chars == other.chars && (!self.chars.is_empty() || self.mark == other.mark)
    }
}

/// Un lugar entre dos letras.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Position {
    pub paragraph: usize,
    /// Cuántas letras del párrafo quedan antes.
    pub offset: usize,
}

impl Position {
    pub fn new(paragraph: usize, offset: usize) -> Self {
        Self { paragraph, offset }
    }
}

/// Uno o más párrafos: un documento entero o un pedazo. Nunca está sin párrafos.
#[derive(Clone, PartialEq, Debug)]
pub struct Text {
    paragraphs: Vec<Paragraph>,
}

impl Default for Text {
    fn default() -> Self {
        Self {
            paragraphs: vec![Paragraph::default()],
        }
    }
}

impl Text {
    pub fn new(paragraphs: Vec<Paragraph>) -> Self {
        if paragraphs.is_empty() {
            Self::default()
        } else {
            Self { paragraphs }
        }
    }

    /// Texto escrito o pegado: cada renglón es un párrafo, todos con el mismo estilo.
    pub fn plain(text: &str, style: Style) -> Self {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let paragraph = |line: &str| {
            // Los acentos sueltos se unen a su letra: así cada letra es una sola.
            let chars = line.nfc().filter_map(clean);
            let chars = chars.map(|ch| Char { ch, style }).collect();
            Paragraph::new(chars, style)
        };
        Self::new(text.split('\n').map(paragraph).collect())
    }

    /// Un salto de párrafo.
    pub fn paragraph_break(style: Style) -> Self {
        Self::new(vec![Paragraph::new(Vec::new(), style); 2])
    }

    pub fn paragraphs(&self) -> &[Paragraph] {
        &self.paragraphs
    }

    pub fn is_empty(&self) -> bool {
        self.paragraphs.len() == 1 && self.paragraphs[0].chars.is_empty()
    }

    pub fn end(&self) -> Position {
        let last = self.paragraphs.len() - 1;
        Position::new(last, self.paragraphs[last].chars.len())
    }

    /// El lugar válido más cercano.
    pub fn clamp(&self, p: Position) -> Position {
        let paragraph = p.paragraph.min(self.paragraphs.len() - 1);
        let length = self.paragraphs[paragraph].chars.len();
        Position::new(paragraph, p.offset.min(length))
    }

    /// Sin formato, para el portapapeles.
    pub fn to_plain(&self) -> String {
        let lines = self.paragraphs.iter();
        let lines: Vec<String> = lines
            .map(|p| p.chars.iter().map(|c| c.ch).collect())
            .collect();
        lines.join("\n")
    }

    pub fn slice(&self, range: Range<Position>) -> Self {
        let (start, end) = (range.start, range.end);
        let part = |paragraph: usize, chars: Range<usize>| {
            let Paragraph { chars: all, mark } = &self.paragraphs[paragraph];
            Paragraph::new(all[chars].to_vec(), *mark)
        };
        if start.paragraph == end.paragraph {
            return Self::new(vec![part(start.paragraph, start.offset..end.offset)]);
        }
        let first = self.paragraphs[start.paragraph].chars.len();
        let mut paragraphs = vec![part(start.paragraph, start.offset..first)];
        paragraphs.extend_from_slice(&self.paragraphs[start.paragraph + 1..end.paragraph]);
        paragraphs.push(part(end.paragraph, 0..end.offset));
        Self::new(paragraphs)
    }

    /// Cambia un pedazo por otro. Todas las ediciones pasan por acá. El párrafo en el que
    /// termina conserva su marca.
    pub fn replace(&mut self, range: Range<Position>, new: &Text) {
        let (start, end) = (range.start, range.end);
        if start.paragraph == end.paragraph && new.paragraphs.len() == 1 {
            let chars = &mut self.paragraphs[start.paragraph].chars;
            let new = new.paragraphs[0].chars.iter().copied();
            chars.splice(start.offset..end.offset, new);
            return;
        }
        let head = &self.paragraphs[start.paragraph].chars[..start.offset];
        let tail = &self.paragraphs[end.paragraph];
        let mut paragraphs = new.paragraphs.clone();
        paragraphs[0].chars.splice(0..0, head.iter().copied());
        let last = paragraphs.len() - 1;
        paragraphs[last]
            .chars
            .extend_from_slice(&tail.chars[end.offset..]);
        paragraphs[last].mark = tail.mark;
        self.paragraphs
            .splice(start.paragraph..=end.paragraph, paragraphs);
    }

    pub fn set_mark(&mut self, paragraph: usize, mark: Style) {
        self.paragraphs[paragraph].mark = mark;
    }

    /// Dónde termina este pedazo si se lo pone en `start`.
    pub fn end_from(&self, start: Position) -> Position {
        let end = self.end();
        if end.paragraph == 0 {
            Position::new(start.paragraph, start.offset + end.offset)
        } else {
            Position::new(start.paragraph + end.paragraph, end.offset)
        }
    }

    pub fn chars(&self) -> impl Iterator<Item = &Char> {
        self.paragraphs.iter().flat_map(|p| &p.chars)
    }

    /// Una copia con el estilo de cada letra y de cada marca cambiado.
    pub fn restyled(&self, change: impl Fn(Style) -> Style) -> Self {
        let mut copy = self.clone();
        for paragraph in &mut copy.paragraphs {
            paragraph.mark = change(paragraph.mark);
            for c in &mut paragraph.chars {
                c.style = change(c.style);
            }
        }
        copy
    }

    pub fn words(&self) -> usize {
        let count = |p: &Paragraph| {
            p.chars
                .split(|c| c.ch.is_whitespace())
                .filter(|w| w.iter().any(|c| c.ch.is_alphanumeric()))
                .count()
        };
        self.paragraphs.iter().map(count).sum()
    }
}

/// Deja pasar solo lo que puede ser parte de un párrafo y guardarse en un archivo.
pub fn clean(ch: char) -> Option<char> {
    match ch {
        '\t' | LINE_BREAK => Some(ch),
        // Así escriben el salto de renglón Word y Unicode.
        '\u{b}' | '\u{2028}' => Some(LINE_BREAK),
        '\u{fffe}' | '\u{ffff}' | '\u{feff}' => None,
        c if c.is_control() => None,
        c => Some(c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(paragraph: usize, offset: usize) -> Position {
        Position { paragraph, offset }
    }

    #[test]
    fn cambiar_y_volver_atras() {
        let original = Text::plain("uno\ndos\ntres", Style::default());
        for (range, new) in [
            (at(0, 1)..at(0, 1), "XY"),
            (at(0, 1)..at(2, 2), "a\nb\nc"),
            (at(0, 3)..at(1, 0), ""),
            (at(0, 0)..at(2, 4), ""),
            (at(1, 3)..at(1, 3), "\n"),
        ] {
            let new = Text::plain(new, Style::default());
            let mut text = original.clone();
            let removed = text.slice(range.clone());
            text.replace(range.clone(), &new);
            let end = new.end_from(range.start);
            assert_eq!(text.slice(range.start..end), new);
            text.replace(range.start..end, &removed);
            assert_eq!(text, original);
        }
    }

    #[test]
    fn limpia_lo_que_no_es_texto() {
        let text = Text::plain("a\u{0}b\r\nn\u{303}\tx\u{b}y", Style::default());
        assert_eq!(text.to_plain(), "ab\nñ\tx\ny");
        assert_eq!(text.paragraphs().len(), 2);
        assert_eq!(text.paragraphs()[1].chars.len(), 5);
    }

    #[test]
    fn tamaños() {
        for (text, expected) in [
            ("14", Some(14.0)),
            (" 10,5 ", Some(10.5)),
            ("10.5", Some(10.5)),
            ("12 pt", Some(12.0)),
            ("1", Some(2.0)),
            ("9999", Some(400.0)),
            ("0", None),
            ("-3", None),
            ("grande", None),
            ("inf", None),
            ("", None),
        ] {
            assert_eq!(Size::parse(text).map(Size::points), expected, "{text:?}");
        }
        assert_eq!(Size::from_points(10.5).to_string(), "10,5");
        assert_eq!(Size::default().to_string(), "12");
        assert!(Size::COMMON.is_sorted());
        for (from, bigger, to) in [
            (12.0, true, 14.0),
            (12.0, false, 11.0),
            (13.0, true, 14.0),
            (96.0, true, 106.0),
            (100.0, false, 96.0),
            (8.0, false, 7.0),
            (2.0, false, 2.0),
            (400.0, true, 400.0),
        ] {
            let stepped = Size::from_points(from).step(bigger);
            assert_eq!(stepped.points(), to, "{from} {bigger}");
        }
    }
}
