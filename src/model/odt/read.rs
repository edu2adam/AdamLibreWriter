//! Leer un .odt, de este programa o de cualquier otro.

mod styles;

use super::MIME;
use crate::model::color::Color;
use crate::model::fonts::Family;
use crate::model::format::{Align, Format, Length, SPACING};
use crate::model::import::{Lost, MAX_SIZE, Read, attribute, bullet_like, compose, settle};
use crate::model::list::{Bullet, Digits, LEVELS, List, Marker, Start};
use crate::model::page::{Document, Page};
use crate::model::picture::Picture;
use crate::model::role::Role;
use crate::model::spelling::Language;
use crate::model::stops::{Kind, Leader, Stop, Stops};
use crate::model::table::Cell;
use crate::model::text::{
    Char, LINE_BREAK, PAGE_COUNT, PAGE_NUMBER, Paragraph, Script, Size, Style, clean,
};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use std::collections::{BTreeSet, HashMap};
use std::io::{Cursor, Read as _};
use styles::{
    Definition, define_graphic, define_paragraph, define_table, define_text, first_family, merge,
    read_stop,
};
use zip::ZipArchive;

pub fn read(data: &[u8]) -> Result<Read, String> {
    const NOT_ODT: &str = "El archivo no es un documento de texto .odt, o está dañado.";
    let mut zip = ZipArchive::new(Cursor::new(data)).map_err(|_| NOT_ODT)?;
    let mut files = HashMap::new();
    let names: Vec<String> = {
        let names = zip.file_names().flatten();
        names.map(|n| n.into_owned()).collect()
    };
    for name in names {
        // Las imágenes, y las que reemplazan a un gráfico o una fórmula.
        let picture = ["Pictures/", "media/", "ObjectReplacements/"];
        if picture.iter().any(|folder| name.starts_with(folder)) {
            let mut data = Vec::new();
            let file = zip.by_name(&name).ok();
            if file.is_some_and(|f| f.take(MAX_SIZE).read_to_end(&mut data).is_ok()) {
                files.insert(name, data);
            }
        }
    }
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
    let mut parser = Parser {
        files,
        stops_from_indent: part("settings.xml").is_none_or(|settings| {
            let name = "\"TabsRelativeToIndent\"";
            let after = settings
                .split_once(name)
                .and_then(|(_, a)| a.split_once('>'));
            after.is_none_or(|(_, value)| !value.trim_start().starts_with("false"))
        }),
        ..Parser::default()
    };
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
    Ok(parser.finish())
}

/// La hoja que describe un `page-layout`.
#[derive(Clone, Copy, Default)]
struct Sheet {
    page: Page,
    lossy: Option<Lost>,
}

/// Un encabezado o un pie, ya leído.
#[derive(Default)]
struct Band {
    paragraphs: Vec<Paragraph>,
    lost: BTreeSet<Lost>,
}

impl Band {
    fn is_blank(&self) -> bool {
        self.lost.is_empty() && self.paragraphs.iter().all(|p| p.chars.is_empty())
    }
}

/// Un `master-page`: qué hoja usa y qué encabezados y pies tiene.
#[derive(Default)]
struct Master {
    layout: String,
    /// La que usan las hojas que siguen a la primera.
    next: Option<String>,
    /// Por el nombre del elemento: `header`, `footer-first`…
    bands: HashMap<String, Band>,
}

/// Una lista abierta.
struct OpenList {
    style: String,
    /// Lo que corresponde al próximo párrafo que empiece un lugar.
    start: Start,
    /// El lugar todavía no tuvo ningún párrafo: el que venga lleva la marca.
    fresh: bool,
    /// Todavía no tuvo ningún lugar.
    empty: bool,
    /// Hubo un párrafo sin marca: el que sigue continúa la numeración.
    interrupted: bool,
}

/// Lo que se sabe de un nivel de un estilo de lista.
#[derive(Clone, Copy)]
struct ListLevel {
    /// Sin marca si no lleva nada adelante.
    marker: Option<Marker>,
    /// No es igual a ninguna de las de este programa.
    lossy: bool,
    left: Option<Length>,
    first: Option<Length>,
    /// Por qué número empieza.
    start: u16,
}

/// Una tabla abierta.
struct OpenTable {
    /// Primer párrafo.
    start: usize,
    id: u32,
    /// Ancho de cada columna.
    widths: Vec<Option<Length>>,
    relative: Vec<Option<f32>>,
    /// Filas empezadas.
    rows: u16,
    /// Celda actual de la fila, y cuántos párrafos había al abrirla.
    column: u16,
    before: usize,
    /// Si alguna celda tiene bordes, y si alguna no.
    borders: [bool; 2],
    page_break: bool,
}

/// Un cuadro abierto: lo que se sabe de la imagen que tiene.
struct OpenFrame {
    width: Option<Length>,
    height: Option<Length>,
    /// Ya se usó una: las demás son la misma en otros formatos.
    done: bool,
}

/// Párrafo que se está leyendo.
struct Current {
    chars: Vec<Char>,
    format: Format,
}

#[derive(Default)]
struct Parser {
    /// Por familia (`paragraph` o `text`) y nombre; el nombre vacío es el predeterminado.
    styles: HashMap<(String, String), Definition>,
    /// Las tabulaciones se miden desde la sangría, y no desde el margen.
    stops_from_indent: bool,
    /// Tipografía que corresponde a cada nombre que usa el archivo.
    fonts: HashMap<String, Family>,
    /// Estilo que se está leyendo.
    defining: Option<(String, String)>,
    /// Se están leyendo los estilos automáticos, y no los comunes.
    automatic: bool,
    list_styles: HashMap<String, HashMap<u8, ListLevel>>,
    /// Estilo de lista y nivel que se están leyendo.
    list_style: Option<(String, u8)>,
    /// Niveles de los títulos que el documento numera solo.
    numbered_headings: BTreeSet<u8>,
    sheets: HashMap<String, Sheet>,
    /// Hoja que se está leyendo, y si es lo del encabezado (`true`) o lo del pie.
    sheet: Option<(String, Option<bool>)>,
    masters: HashMap<String, Master>,
    /// La primera es la que se usa si el texto no elige otra.
    first_master: Option<String>,
    master: Option<String>,
    /// Lo leído antes de entrar en un encabezado o un pie.
    outside: Option<(Vec<Paragraph>, BTreeSet<Lost>)>,
    /// Hojas que pide el texto, y si es desde el principio.
    wanted: Vec<(String, bool)>,
    in_body: bool,
    found_body: bool,
    paragraphs: Vec<Paragraph>,
    current: Option<Current>,
    /// Estilo de cada elemento abierto dentro del párrafo.
    spans: Vec<Style>,
    lists: Vec<OpenList>,
    table: Option<OpenTable>,
    /// Tablas abiertas adentro de esa.
    nested: usize,
    /// Anchos de las columnas de cada tabla ya leída.
    tables: HashMap<u32, Vec<Option<Length>>>,
    frame: Option<OpenFrame>,
    /// Las imágenes del archivo.
    files: HashMap<String, Vec<u8>>,
    after_space: bool,
    lost: BTreeSet<Lost>,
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
            return self.open_style(name, e);
        }
        match name {
            b"text:p" | b"text:h" => self.open_paragraph(name == b"text:h", e),
            b"text:list" => {
                let style = attribute(e, "text:style-name");
                let inherited = self.lists.last().map(|l| l.style.clone());
                let continues = attribute(e, "text:continue-list").is_some()
                    || attribute(e, "text:continue-numbering").is_some_and(|c| c == "true");
                let previous = self.paragraphs.last();
                let start = if continues {
                    Start::Continue
                } else if self.lists.is_empty() && previous.is_some_and(|p| p.format.list.is_some())
                {
                    // Otra lista pegada a la anterior: empieza de nuevo.
                    Start::At(1)
                } else {
                    Start::Auto
                };
                self.lists.push(OpenList {
                    style: style.or(inherited).unwrap_or_default(),
                    start,
                    fresh: false,
                    empty: true,
                    interrupted: false,
                });
            }
            b"text:list-item" => {
                if let Some(list) = self.lists.last_mut() {
                    list.fresh = true;
                    let start = attribute(e, "text:start-value").and_then(|v| v.parse().ok());
                    if let Some(start) = start {
                        list.start = Start::At(start);
                    }
                    if let Some(style) = attribute(e, "text:style-override") {
                        list.style = style;
                    }
                }
            }
            b"text:list-header" => {
                if let Some(list) = self.lists.last_mut() {
                    list.fresh = false;
                }
            }
            b"text:page-number" | b"text:page-count" if self.outside.is_some() => {
                let other = attribute(e, "text:select-page").is_some_and(|p| p != "current")
                    || attribute(e, "text:page-adjust").is_some_and(|a| a != "0")
                    || attribute(e, "style:num-format").is_some_and(|f| f != "1");
                if other {
                    self.lost.insert(Lost::Other);
                }
                self.push(if name == b"text:page-number" {
                    PAGE_NUMBER
                } else {
                    PAGE_COUNT
                });
                return true;
            }
            b"text:span" => {
                let own = attribute(e, "text:style-name").unwrap_or_default();
                let style = self.resolve("text", &own);
                let result = style.over(self.spans.last().copied().unwrap_or_default());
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
            b"table:table" => self.open_table(e),
            b"table:table-column" => {
                let style = attribute(e, "table:style-name");
                let style = style.map(|n| self.resolve("table-column", &n));
                let width = style.as_ref().and_then(|s| s.width);
                let relative = style.and_then(|s| s.relative);
                let count = attribute(e, "table:number-columns-repeated");
                let count = count.and_then(|c| c.parse().ok()).unwrap_or(1usize);
                if let Some(table) = self.table.as_mut().filter(|_| self.nested == 0) {
                    let count = count.min(1000);
                    table.widths.extend(std::iter::repeat_n(width, count));
                    table.relative.extend(std::iter::repeat_n(relative, count));
                }
            }
            b"table:table-header-rows" => {
                self.lost.insert(Lost::Tables);
            }
            b"table:table-row" if self.nested == 0 => {
                if let Some(name) = attribute(e, "table:style-name") {
                    self.resolve("table-row", &name);
                }
                if let Some(table) = &mut self.table {
                    table.rows += 1;
                    table.column = 0;
                }
            }
            b"table:table-cell" | b"table:covered-table-cell" if self.nested == 0 => {
                let more = |name: &str| attribute(e, name).is_some_and(|n| n != "1");
                if more("table:number-columns-spanned") || more("table:number-rows-spanned") {
                    self.lost.insert(Lost::Tables);
                }
                let borders = attribute(e, "table:style-name")
                    .and_then(|n| self.resolve("table-cell", &n).borders);
                let count = self.paragraphs.len();
                if let Some(table) = &mut self.table {
                    table.borders[usize::from(borders != Some(true))] = true;
                    table.before = count;
                }
            }
            b"draw:frame" => {
                let length = |name: &str| attribute(e, name).and_then(|v| Length::parse(&v));
                if let Some(name) = attribute(e, "draw:style-name") {
                    self.resolve("graphic", &name);
                }
                if attribute(e, "draw:transform").is_some() {
                    self.lost.insert(Lost::Formatting);
                }
                if attribute(e, "text:anchor-type").is_none_or(|a| a != "as-char") {
                    self.lost.insert(Lost::Placement);
                }
                self.frame = Some(OpenFrame {
                    width: length("svg:width"),
                    height: length("svg:height"),
                    done: false,
                });
            }
            b"draw:image" => {
                self.add_picture(e);
                return true;
            }
            // El texto que describe una imagen.
            b"svg:title" | b"svg:desc" => return true,
            b"draw:a" => {
                self.lost.insert(Lost::Links);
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
                if let Some(Current { chars, format }) = self.current.take() {
                    self.paragraphs.push(Paragraph {
                        chars: compose(chars),
                        mark: self.spans.first().copied().unwrap_or_default(),
                        format,
                    });
                }
            }
            b"text:list" if self.in_body => {
                self.lists.pop();
            }
            b"table:table" if self.nested > 0 => self.nested -= 1,
            b"table:table" => self.close_table(),
            b"table:table-cell" | b"table:covered-table-cell" if self.nested == 0 => {
                let empty = self
                    .table
                    .as_ref()
                    .is_some_and(|t| t.before == self.paragraphs.len());
                if empty {
                    let format = Format {
                        cell: self.cell(),
                        ..Format::default()
                    };
                    self.paragraphs.push(Paragraph {
                        format,
                        ..Paragraph::default()
                    });
                }
                if let Some(table) = &mut self.table {
                    table.column += 1;
                }
            }
            b"draw:frame" => {
                if self.frame.take().is_some_and(|f| !f.done) {
                    self.lost.insert(Lost::Images);
                }
            }
            b"text:span" if self.in_body => {
                self.spans.pop();
            }
            b"style:style" | b"style:default-style" => self.defining = None,
            b"office:automatic-styles" => self.automatic = false,
            b"text:list-style" | b"text:outline-style" => self.list_style = None,
            b"style:page-layout" => self.sheet = None,
            b"style:header-style" | b"style:footer-style" => {
                if let Some((_, band)) = &mut self.sheet {
                    *band = None;
                }
            }
            b"style:master-page" => self.master = None,
            _ if name.starts_with(b"style:header") || name.starts_with(b"style:footer") => {
                self.close_band(name);
            }
            b"office:text" => self.in_body = false,
            _ => {}
        }
    }

    fn open_table(&mut self, e: &BytesStart) {
        if self.table.is_some() {
            // Queda su texto, en la celda en la que está.
            self.nested += 1;
            self.lost.insert(Lost::Tables);
            return;
        }
        let name = attribute(e, "table:style-name").unwrap_or_default();
        let style = self.resolve("table", &name);
        let mut page_break = style.page_break.unwrap_or(false);
        if let Some(master) = style.master.filter(|m| !m.is_empty()) {
            let first = self.paragraphs.is_empty();
            page_break |= !first;
            self.wanted.push((master, first));
        }
        self.table = Some(OpenTable {
            start: self.paragraphs.len(),
            id: self.tables.len() as u32 + 1,
            widths: Vec::new(),
            relative: Vec::new(),
            rows: 0,
            column: 0,
            before: 0,
            borders: [false; 2],
            page_break,
        });
    }

    /// La celda que se está leyendo.
    fn cell(&self) -> Option<Cell> {
        let table = self.table.as_ref()?;
        Some(Cell {
            table: table.id,
            row: table.rows.saturating_sub(1),
            column: table.column,
            columns: 0,
            share: 0,
            borders: false,
        })
    }

    fn close_table(&mut self) {
        let Some(mut table) = self.table.take() else {
            return;
        };
        let relative: Option<Vec<f32>> = table.relative.iter().copied().collect();
        if let Some(relative) = relative
            && table.widths.iter().all(Option::is_none)
        {
            // Sin medidas, la tabla ocupa todo el ancho: alcanza con que se guarde la proporción.
            let total: f32 = relative.iter().sum();
            let width = |r| Some(Length::from_cm(r / total * 100.0));
            table.widths = relative.into_iter().map(width).collect();
        }
        if table.borders == [true, true] {
            self.lost.insert(Lost::Formatting);
        }
        let paragraphs = &mut self.paragraphs[table.start..];
        let cells = paragraphs.iter().filter_map(|p| p.format.cell);
        let columns = cells.map(|c| c.column + 1).max().unwrap_or(0);
        for paragraph in &mut *paragraphs {
            if let Some(cell) = &mut paragraph.format.cell {
                cell.columns = columns;
                cell.borders = table.borders[0];
            }
        }
        if let Some(first) = paragraphs.first_mut() {
            first.format.page_break = table.page_break;
        }
        self.tables.insert(table.id, table.widths);
    }

    /// Pone la imagen de un cuadro en el lugar del texto en el que está.
    fn add_picture(&mut self, e: &BytesStart) {
        let href = attribute(e, "xlink:href").unwrap_or_default();
        let data = self.files.get(href.trim_start_matches("./"));
        let Some(frame) = self.frame.as_mut().filter(|f| !f.done) else {
            return;
        };
        let Some(picture) = data.and_then(|d| Picture::new(d.clone()).ok()) else {
            return;
        };
        let style = self.spans.last().copied().unwrap_or_default();
        if let Some(current) = &mut self.current {
            let (width, height) = picture.natural_size();
            let ratio = height.cm() / width.cm();
            // Si falta una medida, sale de la otra.
            let (width, height) = match (frame.width, frame.height) {
                (Some(width), Some(height)) => (width, height),
                (Some(width), None) => (width, Length::from_cm(width.cm() * ratio)),
                (None, Some(height)) => (Length::from_cm(height.cm() / ratio), height),
                (None, None) => (width, height),
            };
            let picture = picture.sized(width, height);
            current.chars.push(Char::picture(picture, style));
            self.after_space = false;
            frame.done = true;
        }
    }

    fn open_paragraph(&mut self, heading: bool, e: &BytesStart) {
        let name = attribute(e, "text:style-name").unwrap_or_default();
        let own = self.styles.get(&("paragraph".to_owned(), name.clone()));
        let own = own.filter(|d| d.automatic).cloned().unwrap_or_default();
        let definition = self.resolve("paragraph", &name);
        let mut format = definition.format();
        if heading {
            let level = attribute(e, "text:outline-level").and_then(|l| l.parse().ok());
            let level: u8 = level.unwrap_or(1).max(1);
            if self.numbered_headings.contains(&level) && self.lists.is_empty() {
                self.lost.insert(Lost::Lists);
            }
            if level > Role::HEADINGS {
                self.lost.insert(Lost::Formatting);
            }
            if format.role == Role::Text {
                format.role = Role::Heading(level.min(Role::HEADINGS));
            }
        }
        if let Some(master) = definition.master.clone().filter(|m| !m.is_empty()) {
            // Pasar a otra hoja es también un salto de página.
            let first = self.paragraphs.is_empty();
            format.page_break |= !first;
            self.wanted.push((master, first));
        }
        self.place_in_list(&mut format, &own);
        if let Some(cell) = self.cell() {
            format.cell = Some(cell);
            format.page_break = false;
        }
        if self.stops_from_indent {
            // Acá se miden desde el margen, como las muestra la regla.
            format.stops = format.stops.shifted(format.indents().0);
        }
        self.current = Some(Current {
            chars: Vec::new(),
            format,
        });
        self.spans = vec![definition.over(Style::default())];
        self.after_space = true;
    }

    /// Completa el formato de un párrafo según la lista en la que está.
    fn place_in_list(&mut self, format: &mut Format, own: &Definition) {
        let depth = self.lists.len();
        let Some(open) = self.lists.last_mut() else {
            return;
        };
        let level = (depth as u8 - 1).min(LEVELS - 1);
        if depth > usize::from(LEVELS) {
            self.lost.insert(Lost::Lists);
        }
        let known = self.list_styles.get(&open.style);
        // «1.» es también el primer nivel de «1.1.»: lo dice el segundo.
        let marker = |n| known.and_then(|l| l.get(&n)?.marker);
        let outline = level == 0
            && marker(1) == Some(Marker::NUMBERS[0])
            && marker(2) == Some(Marker::Outline);
        let known = known.and_then(|levels| levels.get(&(level + 1))).copied();
        let common = Marker::Bullet(Bullet::Disc);
        let known = known.unwrap_or(ListLevel {
            marker: Some(common),
            lossy: false,
            left: None,
            first: None,
            start: 1,
        });
        let marker = if outline {
            Marker::Outline
        } else {
            known.marker.unwrap_or(common)
        };
        let mut list = List {
            level,
            start: Start::Auto,
            ..List::new(marker)
        };
        // Las sangrías puestas a mano reemplazan a las del nivel.
        let zero = Length::ZERO;
        let left = own.left.or(known.left).unwrap_or(list.left());
        let first = own.first.or(known.first).unwrap_or(zero - list.hang());
        if !open.fresh || known.marker.is_none() {
            // Un párrafo más del mismo lugar: va corrido, pero sin marca.
            open.fresh = false;
            (format.left, format.first) = (left, own.first.unwrap_or(zero));
            for open in &mut self.lists {
                open.interrupted = true;
            }
            return;
        }
        if known.lossy {
            self.lost.insert(Lost::Lists);
        }
        open.fresh = false;
        list.start = std::mem::take(&mut open.start);
        if std::mem::take(&mut open.empty)
            && known.start != 1
            && matches!(list.start, Start::Auto | Start::At(1))
        {
            list.start = Start::At(known.start);
        }
        if std::mem::take(&mut open.interrupted) && list.start == Start::Auto {
            list.start = Start::Continue;
        }
        let near = |a: Length| if a.cm().abs() < 0.01 { zero } else { a };
        format.left = near(left - list.left());
        format.first = near(first + list.hang());
        format.list = Some(list);
    }

    fn close_band(&mut self, name: &[u8]) {
        let Some((paragraphs, lost)) = self.outside.take() else {
            return;
        };
        let band = Band {
            paragraphs: std::mem::replace(&mut self.paragraphs, paragraphs),
            lost: std::mem::replace(&mut self.lost, lost),
        };
        self.in_body = false;
        let name = String::from_utf8_lossy(name);
        let name = name.trim_start_matches("style:").to_owned();
        let master = self.master.as_ref();
        if let Some(master) = master.and_then(|m| self.masters.get_mut(m)) {
            master.bands.insert(name, band);
        }
    }

    /// Elige la hoja, el encabezado y el pie, y junta todo.
    fn finish(mut self) -> Read {
        let start = self.wanted.iter().find(|(_, first)| *first);
        let name = start.map(|(name, _)| name.clone());
        let name = name
            .filter(|n| self.masters.contains_key(n))
            .or_else(|| {
                self.masters
                    .contains_key("Standard")
                    .then(|| "Standard".into())
            })
            .or(self.first_master.take())
            .unwrap_or_default();
        let mut master = self.masters.remove(&name).unwrap_or_default();
        let sheet = |layout: &str| self.sheets.get(layout).copied().unwrap_or_default();
        let mut skip_first = false;
        let mut current = sheet(&master.layout);
        let mut names = vec![name.clone()];
        // Algunos usan una hoja para la primera, y otra para las demás.
        if let Some(next) = master.next.take().filter(|n| *n != name)
            && let Some(other) = self.masters.remove(&next)
        {
            let after = sheet(&other.layout);
            if !same_size(&current.page, &after.page) {
                self.lost.insert(Lost::Page);
            }
            let blank = master.bands.values().all(Band::is_blank);
            skip_first = blank && !other.bands.values().all(Band::is_blank);
            if !blank {
                self.lost.insert(Lost::HeadersAndFooters);
            }
            (master, current) = (other, after);
            names.push(next);
        }
        if self.wanted.iter().any(|(name, _)| !names.contains(name)) {
            self.lost.insert(Lost::Page);
        }
        self.lost.extend(current.lossy);
        let first: Vec<_> = ["header-first", "footer-first"]
            .iter()
            .filter_map(|n| master.bands.remove(*n))
            .collect();
        if first.iter().all(Band::is_blank) {
            skip_first |= !first.is_empty();
        } else {
            self.lost.insert(Lost::HeadersAndFooters);
        }
        if master.bands.keys().any(|n| n.ends_with("-left")) {
            self.lost.insert(Lost::HeadersAndFooters);
        }
        let mut page = current.page.fitted();
        page.language = self
            .resolve("paragraph", "Standard")
            .language
            .unwrap_or_default();
        let width = (page.width - page.left - page.right).cm();
        let tables = std::mem::take(&mut self.tables);
        let mut band = |name: &str| {
            let band = master.bands.remove(name)?;
            self.lost.extend(band.lost);
            Some(settle(band.paragraphs, &tables, width))
        };
        let (header, footer) = (band("header"), band("footer"));
        for (band, text) in [(&mut page.header, &header), (&mut page.footer, &footer)] {
            if text.is_some() {
                band.on = true;
            } else {
                *band = Default::default();
            }
        }
        page.skip_first = skip_first && (page.header.on || page.footer.on);
        Read {
            document: Document {
                body: settle(self.paragraphs, &tables, width),
                header: header.unwrap_or_default(),
                footer: footer.unwrap_or_default(),
                page,
            },
            lost: self.lost.into_iter().collect(),
        }
    }

    fn push(&mut self, ch: char) {
        let style = self.spans.last().copied().unwrap_or_default();
        if let Some(current) = &mut self.current {
            current.chars.push(Char::new(ch, style));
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

    /// Devuelve `true` si hay que saltear el elemento entero.
    fn open_style(&mut self, name: &[u8], e: &BytesStart) -> bool {
        match name {
            b"office:text" => {
                self.in_body = true;
                self.found_body = true;
            }
            b"style:style" | b"style:default-style" => {
                let family = attribute(e, "style:family").unwrap_or_default();
                let name = attribute(e, "style:name").unwrap_or_default();
                let level = attribute(e, "style:default-outline-level");
                let role = (family == "paragraph" && !self.automatic)
                    .then(|| role(&name, level.as_deref()))
                    .flatten();
                let key = (family, name);
                let definition = Definition {
                    parent: attribute(e, "style:parent-style-name"),
                    automatic: self.automatic,
                    role,
                    master: attribute(e, "style:master-page-name"),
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
            b"style:table-properties"
            | b"style:table-column-properties"
            | b"style:table-row-properties"
            | b"style:table-cell-properties"
            | b"style:graphic-properties" => {
                if let Some(key) = &self.defining
                    && let Some(definition) = self.styles.get_mut(key)
                {
                    if name == b"style:graphic-properties" {
                        define_graphic(definition, e);
                    } else {
                        define_table(definition, name, e);
                    }
                }
            }
            b"style:text-properties" | b"style:paragraph-properties" => {
                if let Some(key) = &self.defining
                    && let Some(definition) = self.styles.get_mut(key)
                {
                    if name == b"style:text-properties" {
                        define_text(definition, e, &self.fonts);
                    } else {
                        define_paragraph(definition, e);
                    }
                }
            }
            // Tabulaciones y letras capitales propias del estilo.
            b"style:tab-stops" | b"style:tab-stop" | b"style:drop-cap" => {
                if let Some(key) = &self.defining
                    && let Some(definition) = self.styles.get_mut(key)
                {
                    if name != b"style:drop-cap" {
                        // Aunque no haya ninguna adentro, reemplazan a las que hereda.
                        let stops = definition.stops.get_or_insert_default();
                        if let Some((stop, same)) = read_stop(e) {
                            stops.push(stop);
                            definition.lossy |= !same;
                        }
                    }
                    definition.lossy |= attribute(e, "style:lines").is_some_and(|l| l != "1");
                }
            }
            b"office:automatic-styles" => self.automatic = true,
            b"text:list-style" => {
                let name = attribute(e, "style:name").unwrap_or_default();
                self.list_styles.insert(name.clone(), HashMap::new());
                self.list_style = Some((name, 0));
            }
            b"text:outline-level-style" => {
                let numbered = attribute(e, "style:num-format").is_some_and(|f| !f.is_empty());
                let level = attribute(e, "text:level").and_then(|l| l.parse().ok());
                if numbered && let Some(level) = level {
                    self.numbered_headings.insert(level);
                }
            }
            b"text:list-level-style-number"
            | b"text:list-level-style-bullet"
            | b"text:list-level-style-image" => {
                if let Some((style, current)) = &mut self.list_style
                    && let Some(level) = attribute(e, "text:level").and_then(|l| l.parse().ok())
                    && let Some(levels) = self.list_styles.get_mut(style)
                {
                    *current = level;
                    levels.insert(level, list_level(name, e, level));
                }
            }
            b"style:list-level-properties" | b"style:list-level-label-alignment" => {
                if let Some((style, level)) = &self.list_style
                    && let Some(levels) = self.list_styles.get_mut(style)
                    && let Some(level) = levels.get_mut(level)
                {
                    let length = |name: &str| attribute(e, name).and_then(|v| Length::parse(&v));
                    if name == b"style:list-level-label-alignment" {
                        level.left = length("fo:margin-left").or(level.left);
                        level.first = length("fo:text-indent").or(level.first);
                    } else if let Some(width) = length("text:min-label-width") {
                        // La forma anterior: lo que hay antes de la marca, y su ancho.
                        let before = length("text:space-before").unwrap_or_default();
                        level.left = Some(before + width);
                        level.first = Some(Length::ZERO - width);
                    }
                }
            }
            b"style:page-layout" => {
                let name = attribute(e, "style:name").unwrap_or_default();
                self.sheets.insert(name.clone(), Sheet::default());
                self.sheet = Some((name, None));
            }
            b"style:header-style" | b"style:footer-style" => {
                if let Some((_, band)) = &mut self.sheet {
                    *band = Some(name == b"style:header-style");
                }
            }
            b"style:page-layout-properties"
            | b"style:header-footer-properties"
            | b"style:columns" => {
                if let Some((sheet, band)) = &self.sheet
                    && let Some(sheet) = self.sheets.get_mut(sheet)
                {
                    define_sheet(sheet, *band, name, e);
                }
            }
            b"style:master-page" => {
                let name = attribute(e, "style:name").unwrap_or_default();
                let master = Master {
                    layout: attribute(e, "style:page-layout-name").unwrap_or_default(),
                    next: attribute(e, "style:next-style-name"),
                    bands: HashMap::new(),
                };
                self.masters.insert(name.clone(), master);
                self.first_master.get_or_insert_with(|| name.clone());
                self.master = Some(name);
            }
            b"style:header"
            | b"style:header-first"
            | b"style:header-left"
            | b"style:footer"
            | b"style:footer-first"
            | b"style:footer-left"
                if self.master.is_some() =>
            {
                if attribute(e, "style:display").is_some_and(|d| d == "false") {
                    return true;
                }
                let paragraphs = std::mem::take(&mut self.paragraphs);
                self.outside = Some((paragraphs, std::mem::take(&mut self.lost)));
                self.in_body = true;
            }
            _ => {}
        }
        false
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
}

/// El estilo de este programa que corresponde a uno común.
fn role(name: &str, level: Option<&str>) -> Option<Role> {
    match name {
        "Standard" => return Some(Role::Text),
        "Title" => return Some(Role::Title),
        "Subtitle" => return Some(Role::Subtitle),
        _ => {}
    }
    let level = name.strip_prefix("Heading_20_").or(level)?;
    let level: u8 = level.parse().ok().filter(|l| *l > 0)?;
    Some(Role::Heading(level.min(Role::HEADINGS)))
}

/// La marca de un nivel de una lista.
fn list_level(element: &[u8], e: &BytesStart, level: u8) -> ListLevel {
    let text = |name: &str| attribute(e, name).unwrap_or_default();
    let (marker, exact) = match element {
        b"text:list-level-style-bullet" => {
            let bullet = text("text:bullet-char");
            let (bullet, exact) = bullet_like(&bullet);
            (Some(Marker::Bullet(bullet)), exact)
        }
        b"text:list-level-style-number" => {
            let format = text("style:num-format");
            let digits = match format.as_str() {
                "" => None,
                "a" => Some(Digits::Lower),
                "A" => Some(Digits::Upper),
                "i" => Some(Digits::LowerRoman),
                "I" => Some(Digits::UpperRoman),
                _ => Some(Digits::Arabic),
            };
            let suffix = text("style:num-suffix");
            let levels = text("text:display-levels").parse().unwrap_or(1u8);
            let marker = digits.map(|digits| {
                if levels > 1 && levels == level && digits == Digits::Arabic {
                    Marker::Outline
                } else {
                    Marker::Number {
                        digits,
                        paren: suffix.starts_with(')'),
                    }
                }
            });
            let exact = text("style:num-prefix").is_empty()
                && matches!(suffix.trim_end(), "." | ")")
                && (levels == 1 || marker == Some(Marker::Outline))
                && matches!(format.as_str(), "1" | "a" | "A" | "i" | "I");
            (marker, exact)
        }
        _ => (Some(Marker::Bullet(Bullet::Disc)), false),
    };
    ListLevel {
        marker,
        lossy: !exact,
        left: None,
        first: None,
        start: text("text:start-value").parse().unwrap_or(1),
    }
}

/// Anota lo que dice de la hoja un elemento de su descripción. `band` indica si es del
/// encabezado (`true`) o del pie.
fn define_sheet(sheet: &mut Sheet, band: Option<bool>, name: &[u8], e: &BytesStart) {
    let length = |name: &str| attribute(e, name).and_then(|v| Length::parse(&v));
    let page = &mut sheet.page;
    if name == b"style:columns" {
        if attribute(e, "fo:column-count").is_some_and(|c| c != "1" && c != "0") {
            sheet.lossy = Some(Lost::Page);
        }
        return;
    }
    let shown = |name: &str, none: &str| attribute(e, name).is_some_and(|v| v != none);
    if shown("fo:background-color", "transparent")
        || ["", "-top", "-bottom", "-left", "-right"]
            .iter()
            .any(|side| shown(&format!("fo:border{side}"), "none"))
    {
        sheet.lossy = sheet.lossy.or(Some(Lost::Formatting));
    }
    if let Some(header) = band {
        let (band, gap) = if header {
            (&mut page.header, "fo:margin-bottom")
        } else {
            (&mut page.footer, "fo:margin-top")
        };
        band.gap = length(gap).unwrap_or(Length::ZERO);
        let min = length("fo:min-height").or(length("svg:height"));
        band.min = min.unwrap_or(Length::ZERO);
        return;
    }
    let all = length("fo:margin");
    for (name, side) in [
        ("fo:margin-top", &mut page.top),
        ("fo:margin-bottom", &mut page.bottom),
        ("fo:margin-left", &mut page.left),
        ("fo:margin-right", &mut page.right),
    ] {
        *side = length(name).or(all).unwrap_or(*side);
    }
    page.width = length("fo:page-width").unwrap_or(page.width);
    page.height = length("fo:page-height").unwrap_or(page.height);
}

fn same_size(a: &Page, b: &Page) -> bool {
    let sides = |p: &Page| [p.width, p.height, p.top, p.bottom, p.left, p.right];
    let mut pairs = sides(a).into_iter().zip(sides(b));
    pairs.all(|(a, b)| (a.cm() - b.cm()).abs() < 0.1)
}
