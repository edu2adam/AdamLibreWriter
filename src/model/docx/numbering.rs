//! Las listas de un .docx. En Word cada párrafo dice de qué numeración es y en qué nivel está,
//! y los números salen de contar los párrafos anteriores de esa misma numeración.

use super::twips;
use crate::model::format::Length;
use crate::model::import::bullet_like;
use crate::model::list::{Bullet, Counters, Digits, LEVELS, List, Marker, Start};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

const COUNT: usize = LEVELS as usize;

// --- Escribir ------------------------------------------------------------------------------

/// Una numeración: cómo es cada nivel, por dónde empieza, y por cuánto va.
#[derive(Clone, Default)]
struct Sequence {
    markers: [Option<Marker>; COUNT],
    starts: [u32; COUNT],
    counters: [Option<u32>; COUNT],
}

impl Sequence {
    /// Los números que daría Word a un párrafo de ese nivel.
    fn next(&self, level: usize) -> [Option<u32>; COUNT] {
        let mut counters = self.counters;
        counters[level] = Some(counters[level].map_or(self.starts[level], |n| n + 1));
        counters[level + 1..].fill(None);
        counters
    }

    /// Si a ese párrafo le tocaría la marca que tiene.
    fn fits(&self, list: List, wanted: &Counters) -> bool {
        let level = usize::from(list.level);
        if self.markers[level].is_some_and(|m| m != list.marker) {
            return false;
        }
        let next = self.next(level);
        let number = |i: usize| next[i].unwrap_or(self.starts[i]);
        match list.marker {
            Marker::Bullet(_) => true,
            Marker::Number { .. } => number(level) == wanted[level],
            Marker::Outline => (0..=level).all(|i| number(i) == wanted[i].max(1)),
        }
    }
}

/// Las numeraciones que va usando un documento.
#[derive(Default)]
pub(super) struct Used {
    sequences: Vec<Sequence>,
    /// Desde cuál son las de esta lista: antes hubo un párrafo sin marca.
    open: usize,
    /// Desde cuál son las de este texto.
    text: usize,
}

impl Used {
    /// Empieza otro texto: el encabezado, el pie o el principal.
    pub fn start_text(&mut self) {
        self.text = self.sequences.len();
        self.open = self.text;
    }

    pub fn interrupt(&mut self) {
        self.open = self.sequences.len();
    }

    /// En qué numeración va un párrafo para que le toquen esos números.
    pub fn place(&mut self, list: List, counters: &Counters) -> u32 {
        // Si sigue a otra lista, puede ser cualquiera de las anteriores.
        let from = if list.start == Start::Continue {
            self.text
        } else {
            self.open
        };
        let found = (from..self.sequences.len())
            .rev()
            .find(|i| self.sequences[*i].fits(list, counters));
        let index = found.unwrap_or_else(|| {
            let mut starts = [1; COUNT];
            let level = usize::from(list.level);
            for (start, counter) in starts.iter_mut().zip(counters).take(level + 1) {
                *start = (*counter).max(1);
            }
            starts[level] = counters[level];
            self.sequences.push(Sequence {
                starts,
                ..Sequence::default()
            });
            self.sequences.len() - 1
        });
        let level = usize::from(list.level);
        let sequence = &mut self.sequences[index];
        sequence.markers[level] = Some(list.marker);
        sequence.counters = sequence.next(level);
        index as u32 + 1
    }
}

pub(super) fn write_numbering(used: &Used, namespaces: &str) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering {namespaces}>"
    );
    for (i, sequence) in used.sequences.iter().enumerate() {
        let id = i + 1;
        let _ = write!(
            out,
            r#"<w:abstractNum w:abstractNumId="{id}"><w:multiLevelType w:val="multilevel"/>"#
        );
        // Los niveles que no se usaron, como quedarían al bajar desde el anterior.
        let first = sequence.markers.iter().flatten().next();
        let mut previous = *first.unwrap_or(&Marker::NUMBERS[0]);
        for (level, marker) in sequence.markers.iter().enumerate() {
            let marker = marker.unwrap_or_else(|| {
                let list = List {
                    level: 0,
                    ..List::new(previous)
                };
                let deeper = list.moved(true).filter(|_| level > 0);
                deeper.map_or(previous, |l| l.marker)
            });
            previous = marker;
            let list = List {
                level: level as u8,
                ..List::new(marker)
            };
            write_level(&mut out, list, sequence.starts[level]);
        }
        out += "</w:abstractNum>";
    }
    for i in 0..used.sequences.len() {
        let id = i + 1;
        let _ = write!(
            out,
            r#"<w:num w:numId="{id}"><w:abstractNumId w:val="{id}"/></w:num>"#
        );
    }
    out + "</w:numbering>"
}

fn write_level(out: &mut String, list: List, start: u32) {
    let own = usize::from(list.level) + 1;
    let (format, text) = match list.marker {
        Marker::Bullet(_) => ("bullet", list.label(&Counters::default())),
        Marker::Number { digits, paren } => {
            let format = match digits {
                Digits::Arabic => "decimal",
                Digits::Lower => "lowerLetter",
                Digits::Upper => "upperLetter",
                Digits::LowerRoman => "lowerRoman",
                Digits::UpperRoman => "upperRoman",
            };
            (format, format!("%{own}{}", if paren { ')' } else { '.' }))
        }
        Marker::Outline => ("decimal", (1..=own).map(|i| format!("%{i}.")).collect()),
    };
    let _ = write!(
        out,
        r#"<w:lvl w:ilvl="{}"><w:start w:val="{start}"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{}" w:hanging="{}"/></w:pPr></w:lvl>"#,
        list.level,
        twips(list.left()),
        twips(list.hang()),
    );
}

// --- Leer ----------------------------------------------------------------------------------

/// Un nivel de una lista de Word.
#[derive(Clone, Debug)]
pub(super) struct Level {
    pub start: u32,
    pub format: String,
    pub text: String,
    pub left: Option<Length>,
    pub first: Option<Length>,
    /// Alineado a la derecha o al centro, o con una imagen en lugar de la marca.
    pub odd: bool,
}

impl Default for Level {
    fn default() -> Self {
        Self {
            start: 1,
            format: "decimal".into(),
            text: String::new(),
            left: None,
            first: None,
            odd: false,
        }
    }
}

impl Level {
    /// La marca de este programa que le corresponde, y si es igual. `None` si no lleva.
    pub fn marker(&self, level: u8) -> Option<(Marker, bool)> {
        if self.format == "none" || (self.text.trim().is_empty() && self.format != "bullet") {
            return None;
        }
        if self.format == "bullet" {
            if self.text.is_empty() {
                return None;
            }
            let (bullet, exact) = bullet_like(&self.text);
            return Some((Marker::Bullet(bullet), exact && !self.odd));
        }
        let (digits, known) = match self.format.as_str() {
            "decimal" => (Digits::Arabic, true),
            "lowerLetter" => (Digits::Lower, true),
            "upperLetter" => (Digits::Upper, true),
            "lowerRoman" => (Digits::LowerRoman, true),
            "upperRoman" => (Digits::UpperRoman, true),
            _ => (Digits::Arabic, false),
        };
        let own = usize::from(level) + 1;
        let text = self.text.trim();
        let all: String = (1..=own).map(|i| format!("%{i}.")).collect();
        if own > 1
            && digits == Digits::Arabic
            && text.trim_end_matches('.') == &all[..all.len() - 1]
        {
            return Some((Marker::Outline, known && text == all && !self.odd));
        }
        let paren = text.ends_with(')');
        let exact = text == format!("%{own}{}", if paren { ')' } else { '.' });
        let marker = Marker::Number { digits, paren };
        Some((marker, known && exact && !self.odd))
    }
}

#[derive(Default)]
pub(super) struct Definitions {
    /// Los niveles de cada definición, y el estilo en el que están si no los tiene ella.
    pub abstracts: HashMap<String, (HashMap<u8, Level>, Option<String>)>,
    pub numbers: HashMap<String, Number>,
}

/// Una numeración: de qué definición es, y lo que cambia de ella.
#[derive(Clone, Default)]
pub(super) struct Number {
    pub definition: String,
    pub starts: HashMap<u8, u32>,
    pub levels: HashMap<u8, Level>,
}

impl Definitions {
    /// Un nivel de una numeración. `style` busca la que usa un estilo de lista.
    pub fn level(
        &self,
        number: &str,
        level: u8,
        style: &impl Fn(&str) -> Option<String>,
    ) -> Option<Level> {
        let mut number = self.numbers.get(number)?;
        let changed = number.levels.get(&level).cloned();
        let start = number.starts.get(&level).copied();
        // La definición puede estar en un estilo de lista, y ese en otro.
        for _ in 0..10 {
            let (levels, link) = self.abstracts.get(&number.definition)?;
            let found = changed.clone().or_else(|| levels.get(&level).cloned());
            if let Some(mut found) = found {
                found.start = start.unwrap_or(found.start);
                return Some(found);
            }
            number = self.numbers.get(&style(link.as_deref()?)?)?;
        }
        None
    }
}

/// Cuenta los párrafos de cada numeración, como lo hace Word: las que tienen la misma
/// definición siguen una a la otra, salvo que digan por dónde empezar.
#[derive(Default)]
pub(super) struct Counting {
    counters: HashMap<String, [Option<u32>; COUNT]>,
    /// Las numeraciones que ya aparecieron, por nivel.
    seen: HashSet<(String, usize)>,
}

impl Counting {
    /// El número que le toca a un párrafo.
    pub fn next(&mut self, id: &str, number: &Number, level: u8, starts: &[u32; COUNT]) -> u32 {
        let level = usize::from(level);
        let counters = self.counters.entry(number.definition.clone()).or_default();
        let first = self.seen.insert((id.to_owned(), level));
        let restarts = first && number.starts.contains_key(&(level as u8));
        let value = match counters[level] {
            Some(n) if !restarts => n + 1,
            _ => starts[level],
        };
        counters[level] = Some(value);
        counters[level + 1..].fill(None);
        value
    }
}

/// Lo que se usa si el archivo no dice cómo es una lista.
pub(super) fn common_level() -> Level {
    Level {
        format: "bullet".into(),
        text: List::new(Marker::Bullet(Bullet::Disc)).label(&Counters::default()),
        ..Level::default()
    }
}
