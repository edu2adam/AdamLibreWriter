//! Formato de los párrafos: estilo, alineación, interlineado, espacios, sangrías y listas.

use super::list::{List, Marker, Start};
use super::role::Role;
use super::stops::Stops;
use super::table::Cell;

/// Una medida, en milésimas de centímetro: así las que se escriben con decimales son exactas.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Length(i32);

impl Length {
    pub const ZERO: Self = Self(0);
    /// Lo que avanza una tabulación, y lo que agregan los botones de sangría.
    pub const STEP: Self = Self(1250);

    pub fn from_cm(cm: f32) -> Self {
        Self((cm.clamp(-100.0, 100.0) * 1000.0).round() as i32)
    }

    pub fn cm(self) -> f32 {
        self.0 as f32 / 1000.0
    }

    pub fn points(self) -> f32 {
        self.cm() * 72.0 / 2.54
    }

    /// Como puede venir en un archivo: «1.25cm», «12pt», «0.5in».
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let split = text.find(|c: char| c.is_alphabetic() || c == '%')?;
        let (number, unit) = text.split_at(split);
        let number: f32 = number.trim().parse().ok()?;
        let cm = match unit {
            "cm" => 1.0,
            "mm" => 0.1,
            "in" => 2.54,
            "pt" => 2.54 / 72.0,
            "pc" => 2.54 / 6.0,
            "px" => 2.54 / 96.0,
            _ => return None,
        };
        Some(Self::from_cm(number * cm))
    }

    /// El múltiplo de [`Length::STEP`] que sigue, o el anterior (nunca menos que cero).
    fn step(self, more: bool) -> Self {
        let Self(step) = Self::STEP;
        // Otros programas redondean: 1,251 cm ya está en el paso.
        let slack = step / 50;
        let next = if more {
            ((self.0 + slack).div_euclid(step) + 1) * step
        } else {
            (self.0 - slack).div_euclid(step) * step
        };
        Self(next.max(0))
    }
}

impl std::ops::Add for Length {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

impl std::ops::Sub for Length {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(self.0 - other.0)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Format {
    pub role: Role,
    pub align: Align,
    /// Interlineado, en porcentaje del alto del renglón.
    pub spacing: u16,
    /// Espacio antes y después del párrafo.
    pub before: Length,
    pub after: Length,
    /// Sangrías: distancia del texto a cada margen. En una lista, además de la que le da su
    /// nivel.
    pub left: Length,
    pub right: Length,
    /// Lo que se corre el primer renglón respecto de los demás; negativo, hacia la izquierda.
    pub first: Length,
    /// Tabulaciones puestas a mano. Después de la última siguen las comunes.
    pub stops: Stops,
    pub list: Option<List>,
    /// Empieza en una hoja nueva.
    pub page_break: bool,
    /// En qué celda está, si es de una tabla.
    pub cell: Option<Cell>,
}

impl Default for Format {
    fn default() -> Self {
        Self {
            role: Role::Text,
            align: Align::default(),
            spacing: 100,
            before: Length::ZERO,
            after: Length::ZERO,
            left: Length::ZERO,
            right: Length::ZERO,
            first: Length::ZERO,
            stops: Stops::default(),
            list: None,
            page_break: false,
            cell: None,
        }
    }
}

impl Format {
    /// Dónde empieza el texto, desde el margen, y cuánto se corre el primer renglón (o la
    /// marca, en una lista).
    pub fn indents(&self) -> (Length, Length) {
        match self.list {
            Some(list) => (list.left() + self.left, self.first - list.hang()),
            None => (self.left, self.first),
        }
    }

    /// Con lo que depende de dónde está el párrafo, y no de su aspecto, como en `other`.
    pub fn placed_as(self, other: Self) -> Self {
        Self {
            list: other.list,
            page_break: other.page_break,
            cell: other.cell,
            ..self
        }
    }

    /// El del párrafo que sigue a uno con este: igual, salvo lo que vale una sola vez.
    pub fn following(self) -> Self {
        Self {
            list: self.list.map(|list| List {
                start: Start::Auto,
                ..list
            }),
            page_break: false,
            ..self
        }
    }
}

/// Entre qué valores puede estar el interlineado.
pub const SPACING: std::ops::RangeInclusive<u16> = 50..=500;

/// Un cambio en el formato de los párrafos.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reformat {
    Align(Align),
    Spacing(u16),
    Before(Length),
    After(Length),
    Left(Length),
    Right(Length),
    First(Length),
    /// Lo que se mueve en la regla, medido desde el margen y contando lo que corre una lista.
    /// Todo el párrafo, conservando lo que se corre el primer renglón.
    MoveLeft(Length),
    /// Todos los renglones menos el primero, que queda donde estaba.
    MoveRest(Length),
    /// Solo el primero.
    MoveFirst(Length),
    Stops(Stops),
    /// Aumenta (`true`) o disminuye la sangría izquierda un paso. En una lista, cambia de
    /// nivel.
    Indent(bool),
    /// Lo pone en una lista, o lo saca.
    List(Option<Marker>),
    /// De dónde sale el número; solo vale para el primer párrafo.
    Start(Start),
    PageBreak(bool),
}

impl Reformat {
    pub fn apply(self, mut format: Format) -> Format {
        match self {
            Self::Align(align) => format.align = align,
            Self::Spacing(percent) => {
                format.spacing = percent.clamp(*SPACING.start(), *SPACING.end());
            }
            Self::Before(length) => format.before = length.max(Length::ZERO),
            Self::After(length) => format.after = length.max(Length::ZERO),
            Self::Left(length) => format.left = length,
            Self::Right(length) => format.right = length,
            Self::First(length) => format.first = length,
            Self::MoveLeft(to) => format.left = format.left + (to - format.indents().0),
            Self::MoveRest(to) => {
                let moved = to - format.indents().0;
                format.left = format.left + moved;
                format.first = format.first - moved;
            }
            Self::MoveFirst(to) => {
                let (left, first) = format.indents();
                format.first = format.first + (to - left - first);
            }
            Self::Stops(stops) => format.stops = stops,
            Self::Indent(more) => match format.list {
                Some(list) => format.list = list.moved(more).or(format.list),
                None => format.left = format.left.step(more),
            },
            Self::List(marker) => {
                // Las sangrías pasan a ser las de la lista.
                (format.left, format.first) = (Length::ZERO, Length::ZERO);
                format.list = marker.map(|marker| {
                    let list = format.list.unwrap_or(List::new(marker));
                    List { marker, ..list }
                });
            }
            Self::Start(start) => {
                if let Some(list) = &mut format.list {
                    list.start = start;
                }
            }
            Self::PageBreak(on) => format.page_break = on,
        }
        format
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn medidas() {
        for (text, cm) in [
            ("1.25cm", Some(1.25)),
            ("12mm", Some(1.2)),
            ("1in", Some(2.54)),
            ("72pt", Some(2.54)),
            ("-0.5cm", Some(-0.5)),
            ("0cm", Some(0.0)),
            ("10%", None),
            ("5", None),
            ("", None),
            ("cm", None),
        ] {
            assert_eq!(Length::parse(text).map(Length::cm), cm, "{text:?}");
        }
        assert!((Length::from_cm(2.54).points() - 72.0).abs() < 0.001);
    }

    #[test]
    fn mover_en_la_regla() {
        let cm = Length::from_cm;
        for list in [None, Some(List::new(Marker::NUMBERS[0]))] {
            let start = Format {
                left: cm(1.0),
                first: cm(0.5),
                list,
                ..Format::default()
            };
            let (_, hang) = start.indents();
            let places = |change: Reformat| {
                let (left, first) = change.apply(start).indents();
                (left, left + first)
            };
            assert_eq!(
                places(Reformat::MoveLeft(cm(3.0))),
                (cm(3.0), cm(3.0) + hang)
            );
            let (left, first) = start.indents();
            assert_eq!(places(Reformat::MoveRest(cm(3.0))), (cm(3.0), left + first));
            assert_eq!(places(Reformat::MoveFirst(cm(3.0))), (left, cm(3.0)));
        }
    }

    #[test]
    fn sangrar_va_de_a_pasos() {
        let left = |f: Format| f.left.cm();
        let start = Format::default();
        let one = Reformat::Indent(true).apply(start);
        assert_eq!(left(one), 1.25);
        assert_eq!(left(Reformat::Indent(true).apply(one)), 2.5);
        assert_eq!(Reformat::Indent(false).apply(one), start);
        assert_eq!(Reformat::Indent(false).apply(start), start);
        // Desde una medida cualquiera, va al paso más cercano de ese lado.
        let odd = Reformat::Left(Length::from_cm(2.0)).apply(start);
        assert_eq!(left(Reformat::Indent(true).apply(odd)), 2.5);
        assert_eq!(left(Reformat::Indent(false).apply(odd)), 1.25);
        let rounded = |cm| Reformat::Left(Length::from_cm(cm)).apply(start);
        assert_eq!(left(Reformat::Indent(false).apply(rounded(1.251))), 0.0);
        assert_eq!(left(Reformat::Indent(true).apply(rounded(1.249))), 2.5);
    }
}
