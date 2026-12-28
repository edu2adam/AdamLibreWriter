//! El texto con formato: párrafos hechos de letras, cada una con su estilo.

use std::ops::Range;
use unicode_normalization::UnicodeNormalization;

/// Salto de renglón dentro de un párrafo (Mayús+Entrar).
pub const LINE_BREAK: char = '\n';

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

/// Cada formato que se puede poner o quitar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Attribute {
    Bold,
    Italic,
    Underline,
}

impl Style {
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

pub type Paragraph = Vec<Char>;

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
            paragraphs: vec![Vec::new()],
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
            line.nfc()
                .filter_map(clean)
                .map(|ch| Char { ch, style })
                .collect()
        };
        Self::new(text.split('\n').map(paragraph).collect())
    }

    /// Un salto de párrafo.
    pub fn paragraph_break() -> Self {
        Self::new(vec![Vec::new(), Vec::new()])
    }

    pub fn paragraphs(&self) -> &[Paragraph] {
        &self.paragraphs
    }

    pub fn is_empty(&self) -> bool {
        self.paragraphs.len() == 1 && self.paragraphs[0].is_empty()
    }

    pub fn end(&self) -> Position {
        let last = self.paragraphs.len() - 1;
        Position::new(last, self.paragraphs[last].len())
    }

    /// El lugar válido más cercano.
    pub fn clamp(&self, p: Position) -> Position {
        let paragraph = p.paragraph.min(self.paragraphs.len() - 1);
        Position::new(paragraph, p.offset.min(self.paragraphs[paragraph].len()))
    }

    /// Sin formato, para el portapapeles.
    pub fn to_plain(&self) -> String {
        let lines = self.paragraphs.iter();
        let lines: Vec<String> = lines.map(|p| p.iter().map(|c| c.ch).collect()).collect();
        lines.join("\n")
    }

    pub fn slice(&self, range: Range<Position>) -> Self {
        let (start, end) = (range.start, range.end);
        if start.paragraph == end.paragraph {
            let paragraph = &self.paragraphs[start.paragraph];
            return Self::new(vec![paragraph[start.offset..end.offset].to_vec()]);
        }
        let mut paragraphs = vec![self.paragraphs[start.paragraph][start.offset..].to_vec()];
        paragraphs.extend_from_slice(&self.paragraphs[start.paragraph + 1..end.paragraph]);
        paragraphs.push(self.paragraphs[end.paragraph][..end.offset].to_vec());
        Self::new(paragraphs)
    }

    /// Cambia un pedazo por otro. Todas las ediciones pasan por acá.
    pub fn replace(&mut self, range: Range<Position>, new: &Text) {
        let (start, end) = (range.start, range.end);
        if start.paragraph == end.paragraph && new.paragraphs.len() == 1 {
            let paragraph = &mut self.paragraphs[start.paragraph];
            paragraph.splice(start.offset..end.offset, new.paragraphs[0].iter().copied());
            return;
        }
        let head = &self.paragraphs[start.paragraph][..start.offset];
        let tail = &self.paragraphs[end.paragraph][end.offset..];
        let mut paragraphs = new.paragraphs.clone();
        paragraphs[0].splice(0..0, head.iter().copied());
        let last = paragraphs.len() - 1;
        paragraphs[last].extend_from_slice(tail);
        self.paragraphs
            .splice(start.paragraph..=end.paragraph, paragraphs);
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
        self.paragraphs.iter().flatten()
    }

    /// Una copia con un formato puesto o quitado en todas las letras.
    pub fn with(&self, attribute: Attribute, on: bool) -> Self {
        let mut copy = self.clone();
        for c in copy.paragraphs.iter_mut().flatten() {
            c.style = c.style.with(attribute, on);
        }
        copy
    }

    pub fn words(&self) -> usize {
        let count = |p: &Paragraph| {
            p.split(|c| c.ch.is_whitespace())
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
        assert_eq!(text.paragraphs()[1].len(), 5);
    }
}
