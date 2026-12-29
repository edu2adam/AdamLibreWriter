//! Tabulaciones que se ponen a mano: hasta dónde lleva cada una y cómo queda lo que sigue.

use super::format::Length;
use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};

/// Cómo se acomoda en una tabulación lo que viene después.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Kind {
    /// Empieza ahí.
    #[default]
    Left,
    Center,
    /// Termina ahí.
    Right,
    /// Los números quedan con la coma ahí.
    Decimal,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Left, Self::Center, Self::Right, Self::Decimal];

    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "A la izquierda",
            Self::Center => "Centrada",
            Self::Right => "A la derecha",
            Self::Decimal => "Decimal",
        }
    }
}

/// Lo que se ve en el espacio que deja una tabulación.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Leader {
    #[default]
    None,
    Dots,
    Dashes,
    Line,
}

impl Leader {
    pub const ALL: [Self; 4] = [Self::None, Self::Dots, Self::Dashes, Self::Line];

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "Sin relleno",
            Self::Dots => "Puntos ......",
            Self::Dashes => "Guiones ------",
            Self::Line => "Línea ______",
        }
    }

    pub fn char(self) -> Option<char> {
        match self {
            Self::None => None,
            Self::Dots => Some('.'),
            Self::Dashes => Some('-'),
            Self::Line => Some('_'),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Stop {
    /// Distancia al margen izquierdo (o al borde de la celda), y no a la sangría.
    pub at: Length,
    pub kind: Kind,
    pub leader: Leader,
}

impl Stop {
    pub fn new(at: Length, kind: Kind) -> Self {
        Self {
            at,
            kind,
            leader: Leader::None,
        }
    }
}

/// Las de un párrafo, de izquierda a derecha y sin repetir el lugar.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Stops(&'static [Stop]);

/// Las que puede tener un párrafo.
const MOST: usize = 60;

impl Stops {
    /// Las ordena. Cada juego distinto se guarda una sola vez, y para siempre: así un formato se
    /// copia tan fácil como si no las tuviera.
    pub fn new(stops: impl IntoIterator<Item = Stop>) -> Self {
        static KNOWN: Mutex<Option<HashSet<&'static [Stop]>>> = Mutex::new(None);
        let mut own: Vec<Stop> = Vec::new();
        for stop in stops {
            // Si hay dos en el mismo lugar, vale la última.
            own.retain(|s| s.at != stop.at);
            own.push(stop);
        }
        own.sort_by_key(|s| s.at);
        own.truncate(MOST);
        if own.is_empty() {
            return Self::default();
        }
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        let known = known.get_or_insert_default();
        if let Some(same) = known.get(&own[..]) {
            return Self(same);
        }
        let own: &'static [Stop] = own.leak();
        known.insert(own);
        Self(own)
    }

    pub fn all(self) -> &'static [Stop] {
        self.0
    }

    pub fn is_empty(self) -> bool {
        self.0.is_empty()
    }

    /// Con una más, que reemplaza a la que hubiera en su lugar.
    pub fn with(self, stop: Stop) -> Self {
        Self::new(self.0.iter().copied().chain([stop]))
    }

    /// Sin la que está ahí.
    pub fn without(self, at: Length) -> Self {
        Self::new(self.0.iter().copied().filter(|s| s.at != at))
    }

    /// Todas corridas esa distancia.
    pub fn shifted(self, distance: Length) -> Self {
        if distance == Length::ZERO {
            return self;
        }
        Self::new(self.0.iter().map(|s| Stop {
            at: s.at + distance,
            ..*s
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordenadas_y_sin_repetir() {
        let at = |cm, kind| Stop::new(Length::from_cm(cm), kind);
        let stops = Stops::new([
            at(5.0, Kind::Left),
            at(2.0, Kind::Right),
            at(5.0, Kind::Center),
        ]);
        assert_eq!(
            stops.all(),
            [at(2.0, Kind::Right), at(5.0, Kind::Center)],
            "vale la última"
        );
        let other = Stops::default()
            .with(at(5.0, Kind::Center))
            .with(at(2.0, Kind::Right));
        assert_eq!(stops, other);
        assert!(std::ptr::eq(stops.all(), other.all()));
        let one = stops.without(Length::from_cm(2.0));
        assert_eq!(one.all(), [at(5.0, Kind::Center)]);
        assert!(one.without(Length::from_cm(5.0)).is_empty());
        let moved = one.shifted(Length::from_cm(-1.0));
        assert_eq!(moved.all(), [at(4.0, Kind::Center)]);
    }
}
