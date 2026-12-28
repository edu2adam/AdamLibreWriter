//! Estilos de párrafo: para qué sirve cada uno y qué aspecto le corresponde. Son los mismos
//! de LibreOffice Writer, que así puede armar el índice con ellos.

use super::fonts::Family;
use super::format::{Align, Format, Length};
use super::text::{Size, Style};

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Role {
    #[default]
    Text,
    Title,
    Subtitle,
    /// Del 1 al 4.
    Heading(u8),
}

impl Role {
    pub const HEADINGS: u8 = 4;
    pub const ALL: [Self; 7] = [
        Self::Text,
        Self::Title,
        Self::Subtitle,
        Self::Heading(1),
        Self::Heading(2),
        Self::Heading(3),
        Self::Heading(4),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "Texto normal",
            Self::Title => "Título principal",
            Self::Subtitle => "Subtítulo",
            Self::Heading(1) => "Título 1",
            Self::Heading(2) => "Título 2",
            Self::Heading(3) => "Título 3",
            Self::Heading(_) => "Título 4",
        }
    }

    /// Cómo son sus letras.
    pub fn style(self) -> Style {
        let (points, bold, italic) = match self {
            Self::Text => return Style::default(),
            Self::Title => (28.0, true, false),
            Self::Subtitle => (18.0, false, false),
            Self::Heading(1) => (18.0, true, false),
            Self::Heading(2) => (16.0, true, false),
            Self::Heading(3) => (14.0, true, false),
            Self::Heading(_) => (13.0, true, true),
        };
        Style {
            bold,
            italic,
            size: Size::from_points(points),
            family: Family::new("Arial"),
            ..Style::default()
        }
    }

    /// Cómo es el párrafo.
    pub fn format(self) -> Format {
        let (before, after) = match self {
            Self::Text => (0.0, 0.0),
            Self::Title | Self::Heading(1) => (0.42, 0.21),
            Self::Subtitle => (0.11, 0.21),
            Self::Heading(2) => (0.35, 0.21),
            Self::Heading(3) => (0.25, 0.21),
            Self::Heading(_) => (0.21, 0.21),
        };
        let centered = matches!(self, Self::Title | Self::Subtitle);
        Format {
            role: self,
            align: if centered { Align::Center } else { Align::Left },
            before: Length::from_cm(before),
            after: Length::from_cm(after),
            ..Format::default()
        }
    }
}
