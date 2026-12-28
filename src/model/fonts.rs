//! La tipografía de los documentos: Liberation Serif, la misma que usa LibreOffice Writer
//! por defecto. Va incluida en el programa para que un documento se vea igual en la
//! pantalla, en el PDF y en cualquier computadora.

use super::text::Style;
use std::cell::RefCell;
use std::sync::LazyLock;

/// Nombre con el que se guarda en los .odt.
pub const FAMILY: &str = "Liberation Serif";

/// Cada variante de la tipografía.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Face {
    Regular,
    Bold,
    Italic,
    BoldItalic,
}

impl Face {
    pub const ALL: [Self; 4] = [Self::Regular, Self::Bold, Self::Italic, Self::BoldItalic];

    pub fn of(style: Style) -> Self {
        match (style.bold, style.italic) {
            (false, false) => Self::Regular,
            (true, false) => Self::Bold,
            (false, true) => Self::Italic,
            (true, true) => Self::BoldItalic,
        }
    }

    /// Nombre interno, el que lleva en el PDF.
    pub fn name(self) -> &'static str {
        match self {
            Self::Regular => "LiberationSerif",
            Self::Bold => "LiberationSerif-Bold",
            Self::Italic => "LiberationSerif-Italic",
            Self::BoldItalic => "LiberationSerif-BoldItalic",
        }
    }

    /// El archivo de la tipografía.
    pub fn data(self) -> &'static [u8] {
        match self {
            Self::Regular => include_bytes!("../../assets/fuentes/LiberationSerif-Regular.ttf"),
            Self::Bold => include_bytes!("../../assets/fuentes/LiberationSerif-Bold.ttf"),
            Self::Italic => include_bytes!("../../assets/fuentes/LiberationSerif-Italic.ttf"),
            Self::BoldItalic => {
                include_bytes!("../../assets/fuentes/LiberationSerif-BoldItalic.ttf")
            }
        }
    }

    pub fn metrics(self) -> &'static Metrics {
        &LOADED[self as usize].metrics
    }
}

/// Medidas en relación al tamaño de la letra.
pub struct Metrics {
    pub ascent: f32,
    /// Del comienzo de un renglón al del siguiente.
    pub line_height: f32,
    /// Distancia del subrayado (su centro) a la línea de base, hacia abajo, y su grosor.
    pub underline: (f32, f32),
}

struct Loaded {
    metrics: Metrics,
    units: f32,
    font: harfrust::Font,
}

static LOADED: LazyLock<[Loaded; 4]> = LazyLock::new(|| {
    Face::ALL.map(|face| {
        // Los archivos van dentro del programa: si no sirvieran, fallarían las pruebas.
        let parsed = ttf_parser::Face::parse(face.data(), 0).expect("tipografía incluida");
        let units = f32::from(parsed.units_per_em());
        let scale = |v: i16| f32::from(v) / units;
        let line = parsed.underline_metrics();
        Loaded {
            metrics: Metrics {
                ascent: scale(parsed.ascender()),
                line_height: scale(parsed.ascender()) - scale(parsed.descender())
                    + scale(parsed.line_gap()),
                underline: line.map_or((0.1, 0.05), |l| (-scale(l.position), scale(l.thickness))),
            },
            units,
            font: harfrust::Font::new(harfrust::font::Blob::from(face.data()), 0)
                .expect("tipografía incluida"),
        }
    })
});

/// Una figura de la tipografía ya ubicada. Las medidas son en relación al tamaño.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Glyph {
    /// 0: la tipografía no tiene esa letra.
    pub id: u16,
    pub advance: f32,
    /// Corrimiento, por ejemplo de un acento sobre su letra.
    pub shift: (f32, f32),
    /// Byte del texto donde empiezan las letras que representa.
    pub cluster: usize,
}

/// Lugar que se deja para una letra que la tipografía no tiene.
const MISSING_ADVANCE: f32 = 1.0;

/// Convierte letras en figuras, con el espaciado entre pares y las ligaduras (como «fi»)
/// de la tipografía. La interfaz hace la misma cuenta, así que lo que se ve coincide.
pub fn shape(text: &str, face: Face) -> Vec<Glyph> {
    thread_local! {
        static BUFFER: RefCell<harfrust::Buffer> = RefCell::new(harfrust::Buffer::new());
    }
    let loaded = &LOADED[face as usize];
    BUFFER.with_borrow_mut(|buffer| {
        buffer.reset();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        buffer.set_direction(harfrust::Direction::LeftToRight);
        let font = harfrust::ShaperFont::new(&loaded.font);
        if harfrust::shape(&font, buffer, harfrust::ShapeOptions::new()).is_err() {
            return Vec::new();
        }
        let scale = |v: i32| v as f32 / loaded.units;
        buffer
            .glyph_infos()
            .iter()
            .zip(buffer.glyph_positions())
            .map(|(info, position)| Glyph {
                id: info.glyph_id as u16,
                advance: if info.glyph_id == 0 {
                    MISSING_ADVANCE
                } else {
                    scale(position.x_advance)
                },
                shift: (scale(position.x_offset), scale(position.y_offset)),
                cluster: info.cluster as usize,
            })
            .collect()
    })
}
