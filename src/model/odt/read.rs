//! Leer un .odt, de este programa o de cualquier otro.

use super::MIME;
use crate::model::fonts::Family;
use crate::model::text::{Char, LINE_BREAK, Paragraph, Size, Style, Text, clean};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use std::collections::{BTreeSet, HashMap};
use std::io::{Cursor, Read as _};
use unicode_normalization::UnicodeNormalization;
use zip::ZipArchive;

/// Tope de tamaño de cada parte, por si el archivo está dañado o es malicioso.
const MAX_SIZE: u64 = 256 << 20;

/// Cosas que puede tener un documento y este programa todavía no maneja.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Lost {
    Images,
    Tables,
    Lists,
    Notes,
    HeadersAndFooters,
    Formatting,
    Links,
    Other,
}

impl Lost {
    pub fn name(self) -> &'static str {
        match self {
            Self::Images => "imágenes o cuadros",
            Self::Tables => "tablas",
            Self::Lists => "listas",
            Self::Notes => "notas o comentarios",
            Self::HeadersAndFooters => "encabezados o pies de página",
            Self::Formatting => "colores, títulos o alineación",
            Self::Links => "enlaces",
            Self::Other => "campos o cambios registrados",
        }
    }
}

pub struct Read {
    pub text: Text,
    pub lost: Vec<Lost>,
}

pub fn read(data: &[u8]) -> Result<Read, String> {
    const NOT_ODT: &str = "El archivo no es un documento de texto .odt, o está dañado.";
    let mut zip = ZipArchive::new(Cursor::new(data)).map_err(|_| NOT_ODT)?;
    let mut part = |name: &str| -> Option<String> {
        let mut text = Vec::new();
        let file = zip.by_name(name).ok()?;
        file.take(MAX_SIZE).read_to_end(&mut text).ok()?;
        String::from_utf8(text).ok()
    };
    // Una planilla (.ods) o una presentación (.odp) tienen la misma estructura.
    if part("mimetype").is_some_and(|m| !m.trim().starts_with(MIME)) {
        return Err(NOT_ODT.into());
    }
    if part("META-INF/manifest.xml").is_some_and(|m| m.contains("encryption-data")) {
        return Err(
            "El documento está protegido con contraseña. Guardá una copia sin \
                    contraseña con LibreOffice para poder abrirlo acá."
                .into(),
        );
    }
    let mut parser = Parser::default();
    let damaged = |e: quick_xml::Error| format!("El documento está dañado: {e}");
    if let Some(styles) = part("styles.xml") {
        parser.parse(&styles).map_err(damaged)?;
    }
    let content = part("content.xml").ok_or(NOT_ODT)?;
    parser.in_body = false;
    parser.parse(&content).map_err(damaged)?;
    if !parser.found_body {
        return Err(NOT_ODT.into());
    }
    Ok(Read {
        text: Text::new(parser.paragraphs),
        lost: parser.lost.into_iter().collect(),
    })
}

/// Tamaño de letra, como puede venir en el archivo.
#[derive(Clone, Copy)]
enum FontSize {
    Points(f32),
    /// En relación al del estilo del que deriva.
    Relative(f32),
}

impl FontSize {
    fn parse(value: &str) -> Option<Self> {
        let split = value.find(|c: char| c.is_alphabetic() || c == '%')?;
        let (number, unit) = value.split_at(split);
        let number: f32 = number.trim().parse().ok()?;
        let points = match unit {
            "%" => return Some(Self::Relative(number / 100.0)),
            "pt" => 1.0,
            "pc" => 12.0,
            "px" => 0.75,
            "in" => 72.0,
            "cm" => 72.0 / 2.54,
            "mm" => 72.0 / 25.4,
            _ => return None,
        };
        Some(Self::Points(number * points))
    }

    /// El que resulta si el del estilo del que deriva es `base`.
    fn over(self, base: Self) -> Self {
        match (self, base) {
            (Self::Points(_), _) => self,
            (Self::Relative(a), Self::Points(b)) => Self::Points(a * b),
            (Self::Relative(a), Self::Relative(b)) => Self::Relative(a * b),
        }
    }

    fn resolve(self, base: Size) -> Size {
        match self.over(Self::Points(base.points())) {
            Self::Points(points) | Self::Relative(points) => Size::from_points(points),
        }
    }
}

/// Lo que define un estilo. Lo que no dice, lo toma del estilo del que deriva.
#[derive(Clone, Default)]
struct Definition {
    parent: Option<String>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    size: Option<FontSize>,
    family: Option<Family>,
    /// Tiene algo que este programa no muestra.
    lossy: bool,
}

#[derive(Default)]
struct Parser {
    /// Por familia (`paragraph` o `text`) y nombre; el nombre vacío es el predeterminado.
    styles: HashMap<(String, String), Definition>,
    /// Tipografía que corresponde a cada nombre que usa el archivo.
    fonts: HashMap<String, Family>,
    /// Estilo que se está leyendo.
    defining: Option<(String, String)>,
    in_body: bool,
    found_body: bool,
    paragraphs: Vec<Paragraph>,
    /// Párrafo que se está leyendo.
    current: Option<Vec<Char>>,
    /// Estilo de cada elemento abierto dentro del párrafo.
    spans: Vec<Style>,
    after_space: bool,
    lost: BTreeSet<Lost>,
}

fn attribute(e: &BytesStart, name: &str) -> Option<String> {
    let value = e.try_get_attribute(name).ok()??;
    let value = value.normalized_value(XmlVersion::Explicit1_0).ok()?;
    Some(value.into_owned())
}

impl Parser {
    fn parse(&mut self, xml: &str) -> Result<(), quick_xml::Error> {
        let mut reader = Reader::from_str(xml);
        loop {
            match reader.read_event()? {
                Event::Start(e) => {
                    if self.open(&e) {
                        reader.read_to_end(e.name())?;
                    }
                }
                Event::Empty(e) => {
                    if !self.open(&e) {
                        self.close(e.name().as_ref());
                    }
                }
                Event::End(e) => self.close(e.name().as_ref()),
                Event::Text(t) => {
                    let text = t.decode().map_err(quick_xml::Error::from)?;
                    self.add_text(&text);
                }
                Event::CData(t) => {
                    let text = t.decode().map_err(quick_xml::Error::from)?;
                    self.add_text(&text);
                }
                Event::GeneralRef(r) => {
                    let name = r.decode().map_err(quick_xml::Error::from)?;
                    if let Some(c) = r.resolve_char_ref()? {
                        self.add_text(c.encode_utf8(&mut [0; 4]));
                    } else if let Some(text) = quick_xml::escape::resolve_predefined_entity(&name) {
                        self.add_text(text);
                    }
                }
                Event::Eof => return Ok(()),
                _ => {}
            }
        }
    }

    /// Empieza un elemento. Devuelve `true` si hay que saltearlo entero.
    fn open(&mut self, e: &BytesStart) -> bool {
        let name = e.name();
        let name = name.as_ref();
        if !self.in_body {
            self.open_style(name, e);
            return false;
        }
        match name {
            b"text:p" | b"text:h" => {
                // Un título es un párrafo con otro nivel: eso no se conserva.
                if name == b"text:h" {
                    self.lost.insert(Lost::Formatting);
                }
                let style = self.style("paragraph", attribute(e, "text:style-name"));
                self.current = Some(Vec::new());
                self.spans = vec![style];
                self.after_space = true;
            }
            b"text:span" => {
                let own = attribute(e, "text:style-name").unwrap_or_default();
                let style = self.resolve("text", &own);
                let mut result = self.spans.last().copied().unwrap_or_default();
                result.bold = style.bold.unwrap_or(result.bold);
                result.italic = style.italic.unwrap_or(result.italic);
                result.underline = style.underline.unwrap_or(result.underline);
                result.size = style.size.map_or(result.size, |s| s.resolve(result.size));
                result.family = style.family.unwrap_or(result.family);
                self.spans.push(result);
            }
            b"text:s" => {
                let count = attribute(e, "text:c").and_then(|c| c.parse().ok());
                for _ in 0..count.unwrap_or(1usize).min(10_000) {
                    self.push(' ');
                }
                self.after_space = true;
            }
            b"text:tab" => self.push('\t'),
            b"text:line-break" => self.push(LINE_BREAK),
            b"text:list" => {
                self.lost.insert(Lost::Lists);
            }
            b"table:table" => {
                self.lost.insert(Lost::Tables);
            }
            b"text:a" => {
                self.lost.insert(Lost::Links);
            }
            b"text:note" | b"office:annotation" => {
                self.lost.insert(Lost::Notes);
                return true;
            }
            b"text:tracked-changes" => {
                self.lost.insert(Lost::Other);
                return true;
            }
            // Listas de nombres que usa el programa, sin nada a la vista.
            b"office:forms"
            | b"text:sequence-decls"
            | b"text:variable-decls"
            | b"text:user-field-decls" => return true,
            // No cambian lo que se ve.
            b"text:soft-page-break"
            | b"text:list-item"
            | b"text:list-header"
            | b"text:bookmark"
            | b"text:bookmark-start"
            | b"text:bookmark-end"
            | b"text:change"
            | b"text:change-start"
            | b"text:change-end"
            | b"office:annotation-end" => {}
            _ if name.starts_with(b"table:") => {}
            _ if name.starts_with(b"draw:") => {
                self.lost.insert(Lost::Images);
                return true;
            }
            _ => {
                // Campos (fecha, número de página…), índices y secciones: queda su texto.
                self.lost.insert(Lost::Other);
            }
        }
        false
    }

    fn close(&mut self, name: &[u8]) {
        match name {
            b"text:p" | b"text:h" if self.in_body => {
                if let Some(chars) = self.current.take() {
                    let mark = self.spans.first().copied().unwrap_or_default();
                    self.paragraphs.push(Paragraph::new(compose(chars), mark));
                }
            }
            b"text:span" if self.in_body => {
                self.spans.pop();
            }
            b"style:style" | b"style:default-style" => self.defining = None,
            b"office:text" => self.in_body = false,
            _ => {}
        }
    }

    fn push(&mut self, ch: char) {
        let style = self.spans.last().copied().unwrap_or_default();
        if let Some(paragraph) = &mut self.current {
            paragraph.push(Char { ch, style });
            self.after_space = false;
        }
    }

    /// Texto común: en XML, varios espacios o saltos seguidos valen por un solo espacio.
    fn add_text(&mut self, text: &str) {
        for ch in text.chars() {
            if matches!(ch, ' ' | '\t' | '\n' | '\r') {
                if !self.after_space {
                    self.push(' ');
                    self.after_space = true;
                }
            } else if let Some(ch) = clean(ch) {
                self.push(ch);
            }
        }
    }

    // --- Estilos ---------------------------------------------------------------------------

    fn open_style(&mut self, name: &[u8], e: &BytesStart) {
        match name {
            b"office:text" => {
                self.in_body = true;
                self.found_body = true;
            }
            b"style:style" | b"style:default-style" => {
                let family = attribute(e, "style:family").unwrap_or_default();
                let key = (family, attribute(e, "style:name").unwrap_or_default());
                let definition = Definition {
                    parent: attribute(e, "style:parent-style-name"),
                    ..Definition::default()
                };
                self.styles.insert(key.clone(), definition);
                self.defining = Some(key);
            }
            b"style:font-face" => {
                if let Some(name) = attribute(e, "style:name") {
                    let family = attribute(e, "svg:font-family").unwrap_or_else(|| name.clone());
                    self.fonts.insert(name, first_family(&family));
                }
            }
            b"style:text-properties" | b"style:paragraph-properties" => {
                if let Some(key) = &self.defining
                    && let Some(definition) = self.styles.get_mut(key)
                {
                    define(definition, e, &self.fonts);
                }
            }
            b"style:header" | b"style:footer" => {
                self.lost.insert(Lost::HeadersAndFooters);
            }
            _ => {}
        }
    }

    /// Junta un estilo con todos los que hereda.
    fn resolve(&mut self, family: &str, name: &str) -> Definition {
        let mut result = Definition::default();
        let mut next = Some(name.to_owned());
        // El tope evita un círculo de estilos que derivan uno del otro.
        for _ in 0..32 {
            let Some(name) = next.take().filter(|n| !n.is_empty()) else {
                break;
            };
            let Some(style) = self.styles.get(&(family.to_owned(), name)) else {
                break;
            };
            merge(&mut result, style);
            next.clone_from(&style.parent);
        }
        if family == "paragraph"
            && let Some(default) = self.styles.get(&(family.to_owned(), String::new()))
        {
            merge(&mut result, default);
        }
        if result.lossy {
            self.lost.insert(Lost::Formatting);
        }
        result
    }

    fn style(&mut self, family: &str, name: Option<String>) -> Style {
        let style = self.resolve(family, &name.unwrap_or_default());
        Style {
            bold: style.bold.unwrap_or(false),
            italic: style.italic.unwrap_or(false),
            underline: style.underline.unwrap_or(false),
            family: style.family.unwrap_or_default(),
            size: style
                .size
                .map_or(Size::default(), |s| s.resolve(Size::default())),
        }
    }
}

fn merge(result: &mut Definition, base: &Definition) {
    result.bold = result.bold.or(base.bold);
    result.italic = result.italic.or(base.italic);
    result.underline = result.underline.or(base.underline);
    result.size = match (result.size, base.size) {
        (Some(own), Some(base)) => Some(own.over(base)),
        (own, base) => own.or(base),
    };
    result.family = result.family.or(base.family);
    result.lossy |= base.lossy;
}

/// La primera de una lista como «'Open Sans', Arial, sans-serif». LibreOffice puede agregar,
/// después de «:», opciones que acá no se usan.
fn first_family(list: &str) -> Family {
    let first = list.split([',', ';']).next().unwrap_or_default();
    let first = first.split(':').next().unwrap_or_default().trim();
    Family::new(first.trim_matches(['\'', '"']))
}

/// Anota lo que dice un elemento de propiedades.
fn define(style: &mut Definition, e: &BytesStart, fonts: &HashMap<String, Family>) {
    for a in e.attributes().flatten() {
        let Ok(value) = a.normalized_value(XmlVersion::Explicit1_0) else {
            continue;
        };
        let value = value.as_ref();
        match a.key.as_ref() {
            b"fo:font-weight" => {
                // También puede ser un número: 400 es normal y 700, negrita.
                let bold = value == "bold" || value.parse::<u32>().is_ok_and(|w| w >= 600);
                style.bold = Some(bold);
            }
            b"fo:font-style" => style.italic = Some(matches!(value, "italic" | "oblique")),
            b"style:text-underline-style" => style.underline = Some(value != "none"),
            b"fo:font-size" => {
                style.size = FontSize::parse(value).or(style.size);
                // Más grande o más chico de lo que se puede usar acá.
                let limits = Size::MIN.points()..=Size::MAX.points();
                style.lossy |=
                    matches!(style.size, Some(FontSize::Points(p)) if !limits.contains(&p));
            }
            b"style:font-name" => {
                let known = fonts.get(value).copied();
                style.family = Some(known.unwrap_or_else(|| first_family(value)));
            }
            // Si están las dos formas, vale la anterior.
            b"fo:font-family" if style.family.is_none() => {
                style.family = Some(first_family(value));
            }
            b"fo:color" => style.lossy |= value != "#000000",
            b"fo:background-color" => style.lossy |= value != "transparent",
            b"fo:text-align" => style.lossy |= !matches!(value, "start" | "left"),
            b"fo:line-height" => style.lossy |= value != "100%",
            b"fo:margin-left" | b"fo:margin-right" | b"fo:margin-top" | b"fo:margin-bottom"
            | b"fo:text-indent" => {
                let number = value.trim_end_matches(|c: char| c.is_alphabetic() || c == '%');
                style.lossy |= number.parse::<f32>().is_ok_and(|n| n != 0.0);
            }
            b"fo:break-before" | b"fo:break-after" => style.lossy |= value != "auto",
            b"style:text-line-through-style" => style.lossy |= value != "none",
            b"style:text-position" => style.lossy |= !value.starts_with("0%"),
            b"fo:font-variant" | b"fo:text-transform" => {
                style.lossy |= !matches!(value, "normal" | "none");
            }
            _ => {}
        }
    }
}

/// Une los acentos sueltos a su letra, como al escribir.
fn compose(paragraph: Vec<Char>) -> Vec<Char> {
    if paragraph.iter().all(|c| c.ch < '\u{300}') {
        return paragraph;
    }
    let runs = paragraph.chunk_by(|a, b| a.style == b.style);
    runs.flat_map(|run| {
        let style = run[0].style;
        let chars: Vec<char> = run.iter().map(|c| c.ch).nfc().collect();
        chars.into_iter().map(move |ch| Char { ch, style })
    })
    .collect()
}
