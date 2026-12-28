//! Las imágenes de los documentos. El texto lleva una letra especial por cada una, con su
//! tamaño; el archivo se guarda una sola vez, aunque se repita.

use super::format::Length;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, metadata::Orientation};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Cursor;
use std::sync::{PoisonError, RwLock};

/// El archivo de una imagen.
pub struct Source {
    pub data: Vec<u8>,
    pub format: ImageFormat,
    /// Tamaño, en píxeles.
    pub width: u32,
    pub height: u32,
    hash: u64,
}

/// Los archivos usados desde que arrancó el programa. Quedan todos: deshacer, o pegar en otro
/// documento, puede volver a necesitarlos.
static SOURCES: RwLock<Vec<&'static Source>> = RwLock::new(Vec::new());

/// Una imagen en el texto.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Picture {
    source: usize,
    pub width: Length,
    pub height: Length,
}

/// El lado más chico que puede tener.
const LEAST: f32 = 0.2;
const MOST: f32 = 100.0;

impl Picture {
    /// Prepara una imagen para ponerla en el texto, con su tamaño natural.
    pub fn new(data: Vec<u8>) -> Result<Self, String> {
        let (data, format, width, height) = prepare(data)?;
        let source = store(Source {
            hash: hash(&data),
            data,
            format,
            width,
            height,
        });
        let mut picture = Self {
            source,
            width: Length::ZERO,
            height: Length::ZERO,
        };
        (picture.width, picture.height) = picture.natural_size();
        Ok(picture)
    }

    /// A partir de los colores de cada punto, como llega del portapapeles.
    pub fn from_pixels(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, String> {
        const BROKEN: &str = "La imagen del portapapeles está dañada.";
        let image = image::RgbaImage::from_raw(width, height, rgba).ok_or(BROKEN)?;
        let mut data = Vec::new();
        DynamicImage::ImageRgba8(image)
            .write_to(&mut Cursor::new(&mut data), ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Self::new(data)
    }

    pub fn source(self) -> &'static Source {
        SOURCES.read().unwrap_or_else(PoisonError::into_inner)[self.source]
    }

    /// Número único del archivo, mientras el programa está abierto.
    pub fn id(self) -> usize {
        self.source
    }

    /// El que le corresponde a 96 puntos por pulgada.
    pub fn natural_size(self) -> (Length, Length) {
        let source = self.source();
        let (width, height) = (source.width as f32, source.height as f32);
        // Una enorme no pasa del máximo, pero conserva la proporción.
        let scale = (MOST / width.max(height)).min(2.54 / 96.0);
        let cm = |pixels: f32| Length::from_cm((pixels * scale).max(LEAST));
        (cm(width), cm(height))
    }

    pub fn sized(self, width: Length, height: Length) -> Self {
        let side = |l: Length| Length::from_cm(l.cm().clamp(LEAST, MOST));
        Self {
            width: side(width),
            height: side(height),
            ..self
        }
    }

    /// Achicada, si hace falta, para entrar en ese lugar sin deformarse.
    pub fn within(self, width: Length, height: Length) -> Self {
        let scale = (width.cm() / self.width.cm())
            .min(height.cm() / self.height.cm())
            .min(1.0);
        let side = |l: Length| Length::from_cm(l.cm() * scale);
        self.sized(side(self.width), side(self.height))
    }
}

fn hash(data: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    data.hash(&mut hasher);
    hasher.finish()
}

/// Guarda un archivo y devuelve su lugar; si ya estaba, el que tenía.
fn store(source: Source) -> usize {
    let mut sources = SOURCES.write().unwrap_or_else(PoisonError::into_inner);
    let same = |s: &&Source| s.hash == source.hash && s.data == source.data;
    if let Some(known) = sources.iter().position(same) {
        return known;
    }
    sources.push(Box::leak(Box::new(source)));
    sources.len() - 1
}

/// Revisa que se pueda usar. Las fotos que la cámara guardó acostadas se enderezan, porque los
/// demás programas no siempre lo hacen.
fn prepare(data: Vec<u8>) -> Result<(Vec<u8>, ImageFormat, u32, u32), String> {
    const UNKNOWN: &str = "No es una imagen PNG, JPEG, GIF, BMP o WebP, o está dañada.";
    let reader = ImageReader::new(Cursor::new(&data[..]))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let format = reader.format().ok_or(UNKNOWN)?;
    let mut decoder = reader.into_decoder().map_err(|_| UNKNOWN)?;
    let (width, height) = decoder.dimensions();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    if orientation == Orientation::NoTransforms {
        drop(decoder);
        return Ok((data, format, width, height));
    }
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| UNKNOWN)?;
    image.apply_orientation(orientation);
    let (width, height) = (image.width(), image.height());
    let mut turned = Vec::new();
    let result = if format == ImageFormat::Jpeg {
        let out = Cursor::new(&mut turned);
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(out, 92);
        image.into_rgb8().write_with_encoder(encoder)
    } else {
        image.write_to(&mut Cursor::new(&mut turned), ImageFormat::Png)
    };
    result.map_err(|e| e.to_string())?;
    let format = if format == ImageFormat::Jpeg {
        format
    } else {
        ImageFormat::Png
    };
    Ok((turned, format, width, height))
}

impl Source {
    /// Los colores de cada punto. Puede tardar.
    pub fn decode(&self) -> Option<DynamicImage> {
        image::load_from_memory_with_format(&self.data, self.format).ok()
    }

    pub fn extension(&self) -> &'static str {
        self.format.extensions_str()[0]
    }

    pub fn mime(&self) -> &'static str {
        self.format.to_mime_type()
    }

    /// Nombre para guardarla: el mismo archivo tiene siempre el mismo.
    pub fn name(&self) -> String {
        format!("{:016x}.{}", self.hash, self.extension())
    }
}

/// Si un archivo es una imagen de las que se pueden insertar, por su nombre.
pub const EXTENSIONS: [&str; 7] = ["png", "jpg", "jpeg", "gif", "bmp", "webp", "jfif"];

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Una de ese tamaño en píxeles.
    pub fn sample(width: u32, height: u32) -> Picture {
        let pixels = (0..width * height).flat_map(|i| [i as u8, 90, 200, 255]);
        Picture::from_pixels(width, height, pixels.collect()).unwrap()
    }

    #[test]
    fn tamaños() {
        let picture = sample(96, 48);
        assert_eq!((picture.width.cm(), picture.height.cm()), (2.54, 1.27));
        let small = picture.within(Length::from_cm(1.27), Length::from_cm(9.0));
        assert_eq!((small.width.cm(), small.height.cm()), (1.27, 0.635));
        assert_eq!(small.natural_size(), (picture.width, picture.height));
        let same = picture.within(Length::from_cm(50.0), Length::from_cm(50.0));
        assert_eq!(same, picture);
        assert_eq!(sample(96, 48).id(), picture.id(), "se guarda una sola vez");
        assert_ne!(sample(96, 47).id(), picture.id());
        assert!(picture.sized(Length::ZERO, Length::ZERO).width.cm() > 0.0);
    }

    #[test]
    fn archivos_que_no_son() {
        assert!(Picture::new(b"hola".to_vec()).is_err());
        assert!(Picture::new(Vec::new()).is_err());
        assert!(Picture::from_pixels(3, 3, vec![0; 5]).is_err());
    }
}
