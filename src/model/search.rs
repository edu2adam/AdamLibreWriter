//! Buscar en el texto.

use super::text::{Paragraph, Position, Text};
use std::ops::Range;
use unicode_normalization::UnicodeNormalization;

/// Qué se busca, y cómo.
#[derive(Clone, PartialEq, Debug)]
pub struct Query {
    pub text: String,
    /// Distinguir mayúsculas de minúsculas.
    pub case: bool,
    /// Distinguir las letras con acento de las que no tienen.
    pub accents: bool,
    /// Solo palabras completas.
    pub whole: bool,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            text: String::new(),
            case: false,
            accents: true,
            whole: false,
        }
    }
}

impl Query {
    /// Lleva una letra a la forma en la que se la compara.
    fn fold(&self, ch: char) -> char {
        let ch = if self.case {
            ch
        } else {
            ch.to_lowercase().next().unwrap_or(ch)
        };
        // La ñ es otra letra, no una n con acento.
        if self.accents || matches!(ch, 'ñ' | 'Ñ') {
            ch
        } else {
            ch.nfd().next().unwrap_or(ch)
        }
    }

    fn wanted(&self) -> Vec<char> {
        self.text.nfc().map(|c| self.fold(c)).collect()
    }

    /// Dónde aparece en un párrafo.
    pub fn find_in(&self, paragraph: &Paragraph) -> Vec<Range<usize>> {
        self.search(&self.wanted(), paragraph)
    }

    fn search(&self, wanted: &[char], paragraph: &Paragraph) -> Vec<Range<usize>> {
        let chars = &paragraph.chars;
        let mut found = Vec::new();
        if wanted.is_empty() || wanted.len() > chars.len() {
            return found;
        }
        let folded: Vec<char> = chars.iter().map(|c| self.fold(c.ch)).collect();
        let is_word = |i: Option<usize>| {
            let c = i.and_then(|i| chars.get(i));
            c.is_some_and(|c| c.ch.is_alphanumeric() || c.ch == '_')
        };
        let mut i = 0;
        while i + wanted.len() <= folded.len() {
            let end = i + wanted.len();
            // En una palabra completa, la de al lado no puede ser también una letra.
            let edges = !self.whole
                || !(is_word(Some(i)) && is_word(i.checked_sub(1)))
                    && !(is_word(Some(end - 1)) && is_word(Some(end)));
            if edges && folded[i..end] == *wanted {
                found.push(i..end);
                i = end;
            } else {
                i += 1;
            }
        }
        found
    }

    /// Todos los lugares en los que aparece, en orden.
    pub fn find(&self, text: &Text) -> Vec<Range<Position>> {
        let wanted = self.wanted();
        let paragraphs = text.paragraphs().iter().enumerate();
        let found = paragraphs.flat_map(|(i, paragraph)| {
            let found = self.search(&wanted, paragraph).into_iter();
            found.map(move |r| Position::new(i, r.start)..Position::new(i, r.end))
        });
        found.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::text::Style;

    #[test]
    fn buscar() {
        let text = Text::plain(
            "La canción, la CANCION y canciones\nñandú nandu aaaa",
            Style::default(),
        );
        let find = |wanted: &str, case, accents, whole| -> Vec<(usize, usize)> {
            let query = Query {
                text: wanted.into(),
                case,
                accents,
                whole,
            };
            let found = query.find(&text).into_iter();
            found.map(|r| (r.start.paragraph, r.start.offset)).collect()
        };
        assert_eq!(find("canción", false, true, false), [(0, 3)]);
        assert_eq!(
            find("cancion", false, false, false),
            [(0, 3), (0, 15), (0, 25)]
        );
        assert_eq!(find("cancion", false, false, true), [(0, 3), (0, 15)]);
        assert_eq!(find("CANCION", true, false, false), [(0, 15)]);
        assert_eq!(find("la", false, true, true), [(0, 0), (0, 12)]);
        assert_eq!(
            find("nandu", false, false, false),
            [(1, 6)],
            "la ñ es otra letra"
        );
        assert_eq!(find("aa", false, true, false), [(1, 12), (1, 14)]);
        assert_eq!(find("", false, true, false), []);
        assert_eq!(find("no está", false, true, false), []);
    }
}
