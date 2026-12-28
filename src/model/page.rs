//! La hoja: tamaño, márgenes, encabezado y pie. Es la misma para todo el documento.

use super::format::Length;
use super::spelling::Language;
use super::text::Text;

/// Las partes de un documento en las que se puede escribir.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Part {
    #[default]
    Body,
    Header,
    Footer,
}

impl Part {
    pub const ALL: [Self; 3] = [Self::Body, Self::Header, Self::Footer];
}

/// Encabezado o pie.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Band {
    pub on: bool,
    /// Lo que lo separa del texto.
    pub gap: Length,
    /// Alto mínimo, contando esa separación.
    pub min: Length,
}

impl Default for Band {
    fn default() -> Self {
        Self {
            on: false,
            gap: Length::from_cm(0.5),
            min: Length::ZERO,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Page {
    pub width: Length,
    pub height: Length,
    /// Márgenes. El encabezado y el pie van adentro, y le sacan lugar al texto.
    pub top: Length,
    pub bottom: Length,
    pub left: Length,
    pub right: Length,
    pub header: Band,
    pub footer: Band,
    /// La primera hoja va sin encabezado ni pie.
    pub skip_first: bool,
    /// Idioma del texto, para el corrector.
    pub language: Language,
}

impl Default for Page {
    /// A4 con 2 cm de margen.
    fn default() -> Self {
        let margin = Length::from_cm(2.0);
        Self {
            width: Length::from_cm(21.0),
            height: Length::from_cm(29.7),
            top: margin,
            bottom: margin,
            left: margin,
            right: margin,
            header: Band::default(),
            footer: Band::default(),
            skip_first: false,
            language: Language::default(),
        }
    }
}

/// Un tamaño de hoja conocido, en centímetros y vertical.
pub struct Paper {
    pub name: &'static str,
    pub width: f32,
    pub height: f32,
}

pub const PAPERS: [Paper; 6] = [
    paper("A4", 21.0, 29.7),
    paper("Carta", 21.59, 27.94),
    paper("Oficio (Legal)", 21.59, 35.56),
    paper("A3", 29.7, 42.0),
    paper("A5", 14.8, 21.0),
    paper("B5", 17.6, 25.0),
];

const fn paper(name: &'static str, width: f32, height: f32) -> Paper {
    Paper {
        name,
        width,
        height,
    }
}

/// Entre qué valores puede estar cada lado de la hoja.
pub const SIDES: std::ops::RangeInclusive<f32> = 5.0..=100.0;
/// Lo que siempre queda libre entre los márgenes, en centímetros.
const ROOM: f32 = 3.0;

impl Page {
    pub fn is_landscape(&self) -> bool {
        self.width > self.height
    }

    /// La misma hoja, acostada o parada.
    pub fn turned(self, landscape: bool) -> Self {
        if self.is_landscape() == landscape {
            return self;
        }
        Self {
            width: self.height,
            height: self.width,
            ..self
        }
        .fitted()
    }

    /// Con ese tamaño, en la posición en que está.
    pub fn with_paper(self, paper: &Paper) -> Self {
        let landscape = self.is_landscape();
        Self {
            width: Length::from_cm(paper.width),
            height: Length::from_cm(paper.height),
            ..self
        }
        .fitted()
        .turned(landscape)
    }

    /// Qué tamaño conocido es, con un milímetro de tolerancia.
    pub fn paper(&self) -> Option<&'static Paper> {
        let upright = self.turned(false);
        let near = |a: Length, b: f32| (a.cm() - b).abs() <= 0.1;
        PAPERS
            .iter()
            .find(|p| near(upright.width, p.width) && near(upright.height, p.height))
    }

    /// Con los márgenes achicados, si hace falta, para que quede lugar para el texto.
    pub fn fitted(mut self) -> Self {
        let side = |l: Length| Length::from_cm(l.cm().clamp(*SIDES.start(), *SIDES.end()));
        (self.width, self.height) = (side(self.width), side(self.height));
        for (total, a, b) in [
            (self.width, &mut self.left, &mut self.right),
            (self.height, &mut self.top, &mut self.bottom),
        ] {
            *a = (*a).max(Length::ZERO);
            *b = (*b).max(Length::ZERO);
            let (used, most) = (a.cm() + b.cm(), total.cm() - ROOM);
            if used > most {
                *a = Length::from_cm(a.cm() * most / used);
                *b = Length::from_cm(b.cm() * most / used);
            }
        }
        self
    }

    /// Encabezado o pie; el texto principal no es ninguno de los dos.
    pub fn band(&self, part: Part) -> Option<&Band> {
        match part {
            Part::Body => None,
            Part::Header => Some(&self.header),
            Part::Footer => Some(&self.footer),
        }
    }

    pub fn band_mut(&mut self, part: Part) -> Option<&mut Band> {
        match part {
            Part::Body => None,
            Part::Header => Some(&mut self.header),
            Part::Footer => Some(&mut self.footer),
        }
    }

    /// Si esa parte existe.
    pub fn has(&self, part: Part) -> bool {
        self.band(part).is_none_or(|b| b.on)
    }
}

/// Todo lo que se guarda en un archivo.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Document {
    pub body: Text,
    pub header: Text,
    pub footer: Text,
    pub page: Page,
}

impl From<Text> for Document {
    fn from(body: Text) -> Self {
        Self {
            body,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tamaños_y_orientación() {
        let a4 = Page::default();
        assert_eq!(a4.paper().map(|p| p.name), Some("A4"));
        let wide = a4.turned(true);
        assert_eq!((wide.width.cm(), wide.height.cm()), (29.7, 21.0));
        assert_eq!(wide.paper().map(|p| p.name), Some("A4"));
        assert_eq!(wide.turned(false), a4);
        let letter = wide.with_paper(&PAPERS[1]);
        assert!(letter.is_landscape());
        assert_eq!(letter.paper().map(|p| p.name), Some("Carta"));
        let odd = Page {
            width: Length::from_cm(20.0),
            ..a4
        };
        assert!(odd.paper().is_none());
    }

    #[test]
    fn siempre_queda_lugar() {
        let huge = Length::from_cm(80.0);
        let page = Page {
            left: huge,
            right: huge,
            top: huge,
            width: Length::from_cm(1.0),
            ..Page::default()
        }
        .fitted();
        assert_eq!(page.width.cm(), 5.0);
        assert!((page.left.cm() + page.right.cm() - 2.0).abs() < 0.01);
        assert!((page.top.cm() + page.bottom.cm() - 26.7).abs() < 0.01);
        assert_eq!(Page::default().fitted(), Page::default());
    }
}
