//! Listas con viñetas y numeradas: qué marca lleva cada párrafo y qué número le toca.

use super::format::{Format, Length};
use super::table::same_cell;
use std::collections::HashMap;

/// Cuántos niveles puede tener una lista.
pub const LEVELS: u8 = 9;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Bullet {
    Disc,
    Circle,
    Square,
    Dash,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Digits {
    Arabic,
    Lower,
    Upper,
    LowerRoman,
    UpperRoman,
}

/// Lo que va delante de cada párrafo de una lista.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Marker {
    Bullet(Bullet),
    /// «1.» o, con paréntesis, «1)».
    Number {
        digits: Digits,
        paren: bool,
    },
    /// Con los números de todos los niveles: «1.2.3.».
    Outline,
}

const fn number(digits: Digits, paren: bool) -> Marker {
    Marker::Number { digits, paren }
}

impl Marker {
    pub const BULLETS: [Self; 4] = [
        Self::Bullet(Bullet::Disc),
        Self::Bullet(Bullet::Circle),
        Self::Bullet(Bullet::Square),
        Self::Bullet(Bullet::Dash),
    ];
    pub const NUMBERS: [Self; 6] = [
        number(Digits::Arabic, false),
        number(Digits::Arabic, true),
        number(Digits::Lower, true),
        number(Digits::Upper, false),
        number(Digits::UpperRoman, false),
        Self::Outline,
    ];

    pub fn is_bullet(self) -> bool {
        matches!(self, Self::Bullet(_))
    }

    /// La que se usa al pasar a un nivel más adentro.
    fn deeper(self) -> Self {
        match self {
            Self::Bullet(Bullet::Disc) => Self::Bullet(Bullet::Circle),
            Self::Bullet(Bullet::Circle) => Self::Bullet(Bullet::Square),
            Self::Bullet(Bullet::Square) => Self::Bullet(Bullet::Disc),
            Self::Bullet(Bullet::Dash) | Self::Outline => self,
            Self::Number { digits, .. } => match digits {
                Digits::Arabic => number(Digits::Lower, true),
                Digits::Lower => number(Digits::LowerRoman, false),
                Digits::LowerRoman | Digits::Upper => number(Digits::Arabic, false),
                Digits::UpperRoman => number(Digits::Upper, false),
            },
        }
    }

    /// La que corresponde al volver un nivel, si no hay otra de ese nivel cerca.
    fn shallower(self) -> Self {
        match self {
            Self::Bullet(Bullet::Disc) => Self::Bullet(Bullet::Square),
            Self::Bullet(Bullet::Circle) => Self::Bullet(Bullet::Disc),
            Self::Bullet(Bullet::Square) => Self::Bullet(Bullet::Circle),
            Self::Bullet(Bullet::Dash) | Self::Outline => self,
            Self::Number { digits, .. } => match digits {
                Digits::Arabic => number(Digits::LowerRoman, false),
                Digits::Lower => number(Digits::Arabic, false),
                Digits::LowerRoman => number(Digits::Lower, true),
                Digits::Upper | Digits::UpperRoman => number(Digits::UpperRoman, false),
            },
        }
    }
}

/// De dónde sale el número de un párrafo.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Start {
    /// El que sigue al anterior; 1 si en el medio hubo un párrafo sin lista.
    #[default]
    Auto,
    /// Sigue a la última lista igual, aunque haya otros párrafos en el medio.
    Continue,
    At(u16),
}

/// Lugar de un párrafo en una lista.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct List {
    pub marker: Marker,
    /// Desde 0.
    pub level: u8,
    pub start: Start,
}

impl List {
    pub fn new(marker: Marker) -> Self {
        Self {
            marker,
            level: 0,
            start: Start::Auto,
        }
    }

    /// Lo que ocupa la marca: el texto empieza después.
    pub fn hang(self) -> Length {
        let level = f32::from(self.level);
        Length::from_cm(match self.marker {
            // «1.2.3.» necesita más lugar en cada nivel.
            Marker::Outline => 0.635 + 0.4 * level,
            _ => 0.635,
        })
    }

    /// Dónde empieza el texto, desde el margen.
    pub fn left(self) -> Length {
        let start = Length::from_cm(0.635 * f32::from(self.level + 1));
        start + self.hang()
    }

    /// Un nivel más adentro o más afuera; `None` si no hay más.
    pub fn moved(self, deeper: bool) -> Option<Self> {
        let level = if deeper {
            (self.level + 1 < LEVELS).then(|| self.level + 1)
        } else {
            self.level.checked_sub(1)
        }?;
        Some(Self {
            marker: if deeper {
                self.marker.deeper()
            } else {
                self.marker.shallower()
            },
            level,
            start: Start::Auto,
        })
    }

    /// Lo que lleva escrito, con los números que dio [`Numbering`].
    pub fn label(self, counters: &Counters) -> String {
        match self.marker {
            Marker::Bullet(bullet) => match bullet {
                Bullet::Disc => "•",
                Bullet::Circle => "◦",
                Bullet::Square => "▪",
                Bullet::Dash => "–",
            }
            .into(),
            Marker::Number { digits, paren } => {
                let mut text = digits.write(counters[usize::from(self.level)]);
                text.push(if paren { ')' } else { '.' });
                text
            }
            Marker::Outline => {
                let own = &counters[..=usize::from(self.level)];
                own.iter().map(|n| format!("{}.", (*n).max(1))).collect()
            }
        }
    }
}

impl Digits {
    pub fn write(self, n: u32) -> String {
        match self {
            Self::Arabic => n.to_string(),
            Self::Lower => letters(n),
            Self::Upper => letters(n).to_uppercase(),
            Self::LowerRoman => roman(n),
            Self::UpperRoman => roman(n).to_uppercase(),
        }
    }
}

/// a, b… z, aa, ab…
fn letters(mut n: u32) -> String {
    let mut text = Vec::new();
    while n > 0 {
        n -= 1;
        text.push(char::from(b'a' + (n % 26) as u8));
        n /= 26;
    }
    text.iter().rev().collect()
}

fn roman(mut n: u32) -> String {
    const VALUES: [(u32, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    if n > 9999 {
        return n.to_string();
    }
    let mut text = String::new();
    for (value, letters) in VALUES {
        while n >= value {
            text += letters;
            n -= value;
        }
    }
    text
}

/// El número actual de cada nivel.
pub type Counters = [u32; LEVELS as usize];

/// Numera los párrafos de a uno, en el orden del documento.
#[derive(Clone, Default)]
pub struct Numbering {
    counters: Counters,
    markers: [Option<Marker>; LEVELS as usize],
    /// Hubo un párrafo sin lista después del último.
    interrupted: bool,
    /// El último, para saber si cambió de celda.
    previous: Option<Format>,
    /// Por dónde iba la última lista con cada marca, para poder seguirla.
    last: HashMap<(u8, Marker), Counters>,
}

impl Numbering {
    /// Los números que le tocan a un párrafo, si está en una lista. En una tabla, cada celda
    /// empieza de nuevo.
    pub fn next(&mut self, format: &Format) -> Option<Counters> {
        let previous = self.previous.replace(*format);
        self.interrupted |= previous.is_some_and(|p| !same_cell(&p, format));
        let Some(list) = format.list else {
            self.interrupted = true;
            return None;
        };
        if std::mem::take(&mut self.interrupted) {
            self.counters = Counters::default();
            self.markers = Default::default();
        }
        let level = usize::from(list.level);
        if self.markers[level] != Some(list.marker) {
            self.counters[level] = 0;
            self.markers[level] = Some(list.marker);
        }
        let key = (list.level, list.marker);
        match list.start {
            Start::Auto => self.counters[level] += 1,
            Start::At(n) => self.counters[level] = n.into(),
            Start::Continue => {
                if let Some(last) = self.last.get(&key) {
                    self.counters = *last;
                }
                self.counters[level] += 1;
            }
        }
        // Lo que esté más adentro empieza de nuevo.
        self.counters[level + 1..].fill(0);
        self.markers[level + 1..].fill(None);
        if !list.marker.is_bullet() {
            self.last.insert(key, self.counters);
        }
        Some(self.counters)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: Marker = Marker::NUMBERS[0];
    const LETTER: Marker = Marker::NUMBERS[2];
    const DISC: Marker = Marker::BULLETS[0];

    fn labels(items: &[Option<(Marker, u8, Start)>]) -> Vec<String> {
        let mut numbering = Numbering::default();
        let label = |item: &Option<(Marker, u8, Start)>| {
            let list = item.map(|(marker, level, start)| List {
                marker,
                level,
                start,
            });
            let format = Format {
                list,
                ..Format::default()
            };
            let counters = numbering.next(&format);
            let both = list.zip(counters);
            both.map_or("-".into(), |(l, c)| l.label(&c))
        };
        items.iter().map(label).collect()
    }

    #[test]
    fn numerar() {
        use Start::{At, Auto, Continue};
        let one = |start| Some((ONE, 0, start));
        assert_eq!(
            labels(&[
                one(Auto),
                Some((LETTER, 1, Auto)),
                Some((LETTER, 1, Auto)),
                one(Auto),
                Some((LETTER, 1, Auto)),
                None,
                one(Auto),
                None,
                Some((DISC, 0, Auto)),
                None,
                one(Continue),
                one(At(7)),
                one(Auto),
                Some((DISC, 0, Auto)),
                one(Auto),
            ]),
            [
                "1.", "a)", "b)", "2.", "a)", "-", "1.", "-", "•", "-", "2.", "7.", "8.", "•", "1."
            ]
        );
        let outline = |level| Some((Marker::Outline, level, Auto));
        assert_eq!(
            labels(&[outline(0), outline(1), outline(1), outline(2), outline(0)]),
            ["1.", "1.1.", "1.2.", "1.2.1.", "2."]
        );
    }

    #[test]
    fn letras_y_romanos() {
        for (n, letter, number) in [
            (1, "a", "i"),
            (4, "d", "iv"),
            (26, "z", "xxvi"),
            (27, "aa", "xxvii"),
            (53, "ba", "liii"),
            (1994, "bxr", "mcmxciv"),
        ] {
            assert_eq!(Digits::Lower.write(n), letter);
            assert_eq!(Digits::LowerRoman.write(n), number);
        }
    }

    #[test]
    fn niveles() {
        for marker in Marker::BULLETS.into_iter().chain(Marker::NUMBERS) {
            let mut list = List::new(marker);
            assert_eq!(list.left().cm(), 1.27);
            assert_eq!(list.moved(false), None);
            let mut count = 1;
            while let Some(next) = list.moved(true) {
                assert!(next.left() > list.left());
                list = next;
                count += 1;
            }
            assert_eq!(count, LEVELS);
        }
        let list = List::new(ONE).moved(true).unwrap();
        assert_eq!(list.marker, LETTER);
        assert_eq!(list.moved(false), Some(List::new(ONE)));
    }
}
