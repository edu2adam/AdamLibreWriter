//! Escribir un .odt.

use super::MIME;
use crate::model::fonts::Family;
use crate::model::format::{Align, Format, Length};
use crate::model::layout::label_style;
use crate::model::list::{Counters, Digits, LEVELS, List, Marker, Numbering, Start};
use crate::model::page::{Document, Page};
use crate::model::picture::Picture;
use crate::model::role::Role;
use crate::model::stops::{Kind, Leader};
use crate::model::table::{Cell, WHOLE, around};
use crate::model::text::{
    Char, LINE_BREAK, PAGE_COUNT, PAGE_NUMBER, Paragraph, Script, Style, Text,
};
use quick_xml::escape::escape;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::{Cursor, Write as _};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
const NAMESPACES: &str = concat!(
    r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" "#,
    r#"xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" "#,
    r#"xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" "#,
    r#"xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" "#,
    r#"xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" "#,
    r#"xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" "#,
    r#"xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" "#,
    r#"xmlns:xlink="http://www.w3.org/1999/xlink" "#,
    r#"xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" "#,
    r#"xmlns:dc="http://purl.org/dc/elements/1.1/" office:version="1.3""#
);

pub fn write(document: &Document, title: &str) -> Vec<u8> {
    // Cada archivo de imagen va una sola vez.
    let texts = [
        (&document.body, true),
        (&document.header, document.page.header.on),
        (&document.footer, document.page.footer.on),
    ];
    let pictures = texts.iter().filter(|(_, on)| *on);
    let pictures = pictures
        .flat_map(|(t, _)| t.chars())
        .filter_map(|c| c.picture);
    let pictures: BTreeMap<String, Picture> = pictures.map(|p| (path(p), p)).collect();
    let entries: String = pictures
        .iter()
        .map(|(path, picture)| {
            let mime = picture.source().mime();
            format!(
                r#"<manifest:file-entry manifest:full-path="{path}" manifest:media-type="{mime}"/>"#
            )
        })
        .collect();
    let manifest = format!(
        r#"{HEADER}<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:version="1.3" manifest:media-type="{MIME}"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="meta.xml" manifest:media-type="text/xml"/>{entries}</manifest:manifest>"#
    );
    let meta = format!(
        r#"{HEADER}<office:document-meta {NAMESPACES}><office:meta><meta:generator>{}/{}</meta:generator><dc:title>{}</dc:title></office:meta></office:document-meta>"#,
        crate::APP_NAME,
        env!("CARGO_PKG_VERSION"),
        escape(title)
    );
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    // El formato exige que `mimetype` sea el primero y vaya sin comprimir.
    let files = [
        ("mimetype", MIME.to_owned(), CompressionMethod::Stored),
        (
            "META-INF/manifest.xml",
            manifest,
            CompressionMethod::Deflated,
        ),
        (
            "content.xml",
            content(&document.body, &document.page),
            CompressionMethod::Deflated,
        ),
        ("styles.xml", styles(document), CompressionMethod::Deflated),
        ("meta.xml", meta, CompressionMethod::Deflated),
    ];
    for (name, data, method) in files {
        let options = SimpleFileOptions::default().compression_method(method);
        // Se escribe en memoria: no hay nada que pueda fallar.
        zip.start_file(name, options).expect("escribe en memoria");
        zip.write_all(data.as_bytes()).expect("escribe en memoria");
    }
    for (path, picture) in &pictures {
        // Ya vienen comprimidas.
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file(path.as_str(), options)
            .expect("escribe en memoria");
        zip.write_all(&picture.source().data)
            .expect("escribe en memoria");
    }
    zip.finish().expect("escribe en memoria").into_inner()
}

/// Dónde se guarda una imagen dentro del archivo.
fn path(picture: Picture) -> String {
    format!("Pictures/{}", picture.source().name())
}

/// Ancho del texto, en centímetros.
fn text_width(page: &Page) -> f32 {
    (page.width - page.left - page.right).cm()
}

/// Los estilos comunes, la hoja, el encabezado y el pie.
fn styles(document: &Document) -> String {
    let Document {
        header,
        footer,
        page,
        ..
    } = document;
    let common = Style::default();
    let family = escape(common.family.name());
    let mut roles = String::new();
    for role in Role::ALL {
        let name = role_name(role);
        let _ = write!(
            roles,
            r#"<style:style style:name="{name}" style:family="paragraph" style:class="text""#
        );
        if role != Role::Text {
            let shown = name.replace("_20_", " ");
            let _ = write!(
                roles,
                r#" style:display-name="{shown}" style:parent-style-name="Standard" style:next-style-name="Standard""#
            );
        }
        if let Role::Heading(level) = role {
            let _ = write!(roles, r#" style:default-outline-level="{level}""#);
        }
        roles.push('>');
        write_format(&mut roles, role.format(), Format::default());
        write_properties(&mut roles, role.style(), common);
        roles += "</style:style>";
    }

    let bands: Vec<&Text> = [(header, page.header.on), (footer, page.footer.on)]
        .into_iter()
        .filter_map(|(text, on)| on.then_some(text))
        .collect();
    let sheet = Sheet::new(&bands, "M", text_width(page));
    let (language, country) = page.language.parts();
    let country = country.unwrap_or("none");
    let mut families: BTreeSet<Family> = Role::ALL.map(|r| r.style().family).into();
    families.extend(sheet.families());
    let fonts = font_faces(families);
    let mut master = String::new();
    // La primera hoja sin encabezado: uno igual, pero sin letras, que ocupa lo mismo.
    let blank = |text: &Text, sheet: &Sheet| {
        let mut out = String::new();
        // Una tabla no se puede vaciar así: queda su alto aproximado, con un párrafo por celda.
        let empty = text.paragraphs().iter().map(|p| {
            let mark = p.chars.first().map_or(p.mark, |c| c.style);
            Paragraph {
                format: Format {
                    list: None,
                    cell: None,
                    ..p.format
                },
                ..Paragraph::new(Vec::new(), mark)
            }
        });
        sheet.write(&mut out, &Text::new(empty.collect()));
        out
    };
    for (name, text, band) in [
        ("header", header, page.header),
        ("footer", footer, page.footer),
    ] {
        if band.on {
            let _ = write!(master, "<style:{name}>");
            sheet.write(&mut master, text);
            let _ = write!(master, "</style:{name}>");
            if page.skip_first {
                let blank = blank(text, &sheet);
                let _ = write!(master, "<style:{name}-first>{blank}</style:{name}-first>");
            }
        }
    }
    format!(
        r#"{HEADER}<office:document-styles {NAMESPACES}>{fonts}<office:styles><style:default-style style:family="paragraph"><style:paragraph-properties fo:margin-top="0cm" fo:margin-bottom="0cm" fo:orphans="0" fo:widows="0" style:tab-stop-distance="1.25cm" style:writing-mode="page"/><style:text-properties style:font-name="{family}" fo:font-size="{}pt" fo:language="{language}" fo:country="{country}" style:letter-kerning="true" fo:hyphenate="false"/></style:default-style>{roles}</office:styles><office:automatic-styles>{}{}</office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="Hoja">{master}</style:master-page></office:master-styles></office:document-styles>"#,
        common.size.points(),
        sheet.styles() + &sheet.table_styles(&bands),
        page_layout(page),
    )
}

fn page_layout(page: &Page) -> String {
    let mut out =
        r#"<style:page-layout style:name="Hoja"><style:page-layout-properties"#.to_owned();
    for (name, length) in [
        ("page-width", page.width),
        ("page-height", page.height),
        ("margin-top", page.top),
        ("margin-bottom", page.bottom),
        ("margin-left", page.left),
        ("margin-right", page.right),
    ] {
        let _ = write!(out, r#" fo:{name}="{}cm""#, length.cm());
    }
    let turned = if page.is_landscape() {
        "landscape"
    } else {
        "portrait"
    };
    let _ = write!(out, r#" style:print-orientation="{turned}"/>"#);
    for (name, side, band) in [
        ("header", "bottom", page.header),
        ("footer", "top", page.footer),
    ] {
        if band.on {
            let _ = write!(
                out,
                r#"<style:{name}-style><style:header-footer-properties fo:min-height="{}cm" fo:margin-{side}="{}cm" fo:margin-left="0cm" fo:margin-right="0cm"/></style:{name}-style>"#,
                band.min.cm(),
                band.gap.cm()
            );
        }
    }
    out + "</style:page-layout>"
}

/// Con qué nombre conocen a cada estilo LibreOffice y los demás programas.
pub fn role_name(role: Role) -> String {
    match role {
        Role::Text => "Standard".into(),
        Role::Title => "Title".into(),
        Role::Subtitle => "Subtitle".into(),
        Role::Heading(level) => format!("Heading_20_{level}"),
    }
}

/// Las tipografías que usa el documento.
fn font_faces(families: impl IntoIterator<Item = Family>) -> String {
    let mut out = "<office:font-face-decls>".to_owned();
    for family in families {
        let name = escape(family.name());
        let _ = write!(
            out,
            r#"<style:font-face style:name="{name}" svg:font-family="&apos;{name}&apos;"/>"#
        );
    }
    out + "</office:font-face-decls>"
}

/// Nombre de cada estilo distinto del común: unas letras y un número.
type Names<T> = BTreeMap<T, String>;

/// Un estilo de párrafo: su formato y cómo son sus letras, salvo las que digan otra cosa.
type Shape = (Format, Style);

/// Un estilo de letra, y el del párrafo en el que está.
type Span = (Style, Style);

fn shape(paragraph: &Paragraph) -> Shape {
    let mut format = paragraph.format;
    if format.cell.take().is_some() {
        // El salto de página va en la tabla.
        format.page_break = false;
    }
    let style = match &mut format.list {
        // El número o la viñeta toman el aspecto del estilo del párrafo.
        Some(list) => {
            list.start = Start::Auto;
            label_style(&Paragraph {
                format: Format::default(),
                ..paragraph.clone()
            })
        }
        None if paragraph.chars.is_empty() => paragraph.mark,
        None => format.role.style(),
    };
    let own_indent = format.left != Length::ZERO || format.first != Length::ZERO;
    // Las tabulaciones se miden desde la sangría: ahí también hace falta.
    if !own_indent && format.stops.is_empty() {
        // Las sangrías son las de la lista: no hace falta decirlas.
        format.list = None;
    }
    (format, style)
}

fn number<T: Ord>(prefix: &str, letter: char, styles: BTreeSet<T>) -> Names<T> {
    let numbered = styles.into_iter().zip(1..);
    let name = |n| format!("{prefix}{letter}{n}");
    numbered.map(|(s, n)| (s, name(n))).collect()
}

/// Los estilos propios de unos textos, y cómo se los escribe con ellos.
struct Sheet {
    prefix: &'static str,
    spans: Names<Span>,
    shapes: Names<Shape>,
    lists: Names<Marker>,
    /// Ancho del texto, en centímetros.
    width: f32,
    /// Las columnas de las tablas, por su ancho.
    columns: Names<u16>,
    /// Las celdas, por los bordes que tienen.
    cells: Names<Edges>,
    /// Tiene alguna imagen.
    pictures: bool,
}

/// Bordes de una celda: si lleva, y si es de la primera fila o de la última columna. Los que
/// comparte con otra los pone una sola de las dos.
type Edges = (bool, bool, bool);

fn edges(cell: Cell) -> Edges {
    (cell.borders, cell.row == 0, cell.column + 1 == cell.columns)
}

impl Sheet {
    /// `prefix` distingue a los de un archivo de los del otro.
    fn new(texts: &[&Text], prefix: &'static str, width: f32) -> Self {
        let paragraphs = || texts.iter().flat_map(|t| t.paragraphs());
        let cells = || paragraphs().filter_map(|p| p.format.cell);
        let mut spans = BTreeSet::new();
        let mut shapes = BTreeSet::new();
        let mut lists = BTreeSet::new();
        for paragraph in texts.iter().flat_map(|t| t.paragraphs()) {
            let shape = shape(paragraph);
            let base = shape.1;
            let styles = paragraph.chars.iter().map(|c| c.style);
            spans.extend(styles.filter(|s| *s != base).map(|s| (s, base)));
            if shape != (shape.0.role.format(), shape.0.role.style()) {
                shapes.insert(shape);
            }
            lists.extend(paragraph.format.list.map(|l| l.marker));
            // La misma, vacía, por si hace falta para la primera hoja.
            if !prefix.is_empty() {
                shapes.insert((
                    Format {
                        list: None,
                        cell: None,
                        ..paragraph.format
                    },
                    paragraph.chars.first().map_or(paragraph.mark, |c| c.style),
                ));
            }
        }
        Self {
            prefix,
            spans: number(prefix, 'T', spans),
            shapes: number(prefix, 'P', shapes),
            lists: number(prefix, 'L', lists),
            width,
            columns: number(prefix, 'C', cells().map(|c| c.share).collect()),
            cells: number(prefix, 'D', cells().map(edges).collect()),
            pictures: texts.iter().any(|t| t.chars().any(|c| c.picture.is_some())),
        }
    }

    fn families(&self) -> BTreeSet<Family> {
        let spans = self.spans.keys().map(|(style, _)| style.family);
        let shapes = self.shapes.keys().map(|(_, style)| style.family);
        let common = (!self.lists.is_empty()).then(Family::default);
        spans.chain(shapes).chain(common).collect()
    }

    fn styles(&self) -> String {
        let mut out = String::new();
        for ((style, base), name) in &self.spans {
            let _ = write!(
                out,
                r#"<style:style style:name="{name}" style:family="text">"#
            );
            write_properties(&mut out, *style, *base);
            out += "</style:style>";
        }
        for ((format, style), name) in &self.shapes {
            let parent = role_name(format.role);
            let _ = write!(
                out,
                r#"<style:style style:name="{name}" style:family="paragraph" style:parent-style-name="{parent}">"#
            );
            write_format(&mut out, *format, format.role.format());
            write_properties(&mut out, *style, format.role.style());
            out += "</style:style>";
        }
        for (marker, name) in &self.lists {
            write_list_style(&mut out, *marker, name);
        }
        for (share, name) in &self.columns {
            let width = self.width * f32::from(*share) / f32::from(WHOLE);
            let _ = write!(
                out,
                r#"<style:style style:name="{name}" style:family="table-column"><style:table-column-properties style:column-width="{width:.4}cm" style:rel-column-width="{share}*"/></style:style>"#
            );
        }
        for ((borders, first, last), name) in &self.cells {
            let line = |on: bool| {
                if on && *borders {
                    "0.5pt solid #000000"
                } else {
                    "none"
                }
            };
            let _ = write!(
                out,
                r#"<style:style style:name="{name}" style:family="table-cell"><style:table-cell-properties fo:padding="0.1cm" fo:border-left="{}" fo:border-right="{}" fo:border-top="{}" fo:border-bottom="{}"/></style:style>"#,
                line(true),
                line(*last),
                line(*first),
                line(true)
            );
        }
        if !self.columns.is_empty() {
            // Las filas no se parten entre dos hojas.
            let _ = write!(
                out,
                r#"<style:style style:name="{}Fila" style:family="table-row"><style:table-row-properties fo:keep-together="always"/></style:style>"#,
                self.prefix
            );
        }
        if self.pictures {
            let _ = write!(
                out,
                r#"<style:style style:name="{}Imagen" style:family="graphic"><style:graphic-properties style:vertical-pos="top" style:vertical-rel="baseline" style:wrap="none" fo:margin-left="0cm" fo:margin-right="0cm" fo:margin-top="0cm" fo:margin-bottom="0cm" fo:padding="0cm" fo:border="none"/></style:style>"#,
                self.prefix
            );
        }
        out
    }

    fn write(&self, out: &mut String, text: &Text) {
        let mut open = Open::default();
        let mut numbering = Numbering::default();
        // Dónde se usó por última vez cada marca, para seguir su numeración.
        let mut last: BTreeMap<(Marker, u8), usize> = BTreeMap::new();
        let paragraphs = text.paragraphs();
        for (i, paragraph) in paragraphs.iter().enumerate() {
            let cell = paragraph.format.cell;
            let previous = i.checked_sub(1).and_then(|i| paragraphs[i].format.cell);
            if cell.map(|c| (c.table, c.row, c.column))
                != previous.map(|c| (c.table, c.row, c.column))
            {
                open.close(out, 0);
                self.change_cell(out, paragraphs, i, previous);
            }
            let list = paragraph.format.list;
            let counters = numbering.next(&paragraph.format);
            match list.zip(counters) {
                Some((list, counters)) => {
                    self.open_item(out, &mut open, &mut last, list, &counters);
                    self.write_paragraph(out, paragraph);
                }
                None => {
                    open.close(out, 0);
                    self.write_paragraph(out, paragraph);
                }
            }
        }
        open.close(out, 0);
        if let Some(cell) = paragraphs.last().and_then(|p| p.format.cell) {
            close_cell(out, cell, None);
        }
    }

    /// Cierra la celda anterior y abre la del párrafo `i`.
    fn change_cell(
        &self,
        out: &mut String,
        paragraphs: &[Paragraph],
        i: usize,
        previous: Option<Cell>,
    ) {
        let cell = paragraphs[i].format.cell;
        if let Some(previous) = previous {
            close_cell(out, previous, cell);
        }
        let Some(cell) = cell else {
            return;
        };
        if previous.is_none_or(|p| p.table != cell.table) {
            let table = around(paragraphs, i).unwrap_or(i..i + 1);
            let first_row = paragraphs[table].iter().filter_map(|p| p.format.cell);
            let mut shares: Vec<u16> = Vec::new();
            for cell in first_row.take_while(|c| c.row == 0) {
                if usize::from(cell.column) == shares.len() {
                    shares.push(cell.share);
                }
            }
            let name = self.table_name(cell.table);
            let _ = write!(
                out,
                r#"<table:table table:name="{name}" table:style-name="{name}">"#
            );
            for share in shares {
                let _ = write!(
                    out,
                    r#"<table:table-column table:style-name="{}"/>"#,
                    self.columns[&share]
                );
            }
        }
        if previous.is_none_or(|p| (p.table, p.row) != (cell.table, cell.row)) {
            let _ = write!(
                out,
                r#"<table:table-row table:style-name="{}Fila">"#,
                self.prefix
            );
        }
        let _ = write!(
            out,
            r#"<table:table-cell table:style-name="{}" office:value-type="string">"#,
            self.cells[&edges(cell)]
        );
    }

    fn table_name(&self, table: u32) -> String {
        format!("{}Tabla{table}", self.prefix)
    }

    /// El estilo de cada tabla: su ancho y si empieza en otra hoja.
    fn table_styles(&self, texts: &[&Text]) -> String {
        let mut out = String::new();
        for paragraphs in texts.iter().map(|t| t.paragraphs()) {
            for (i, paragraph) in paragraphs.iter().enumerate() {
                let Some(cell) = paragraph.format.cell else {
                    continue;
                };
                let table = around(paragraphs, i).unwrap_or(i..i + 1);
                if table.start != i {
                    continue;
                }
                let mut total = 0;
                let mut next = 0;
                for cell in paragraphs[table].iter().filter_map(|p| p.format.cell) {
                    if cell.row == 0 && cell.column == next {
                        total += u32::from(cell.share);
                        next += 1;
                    }
                }
                let part = total as f32 / f32::from(WHOLE);
                let place = if total == u32::from(WHOLE) {
                    r#"table:align="margins""#.to_owned()
                } else {
                    format!(
                        r#"style:rel-width="{:.0}%" table:align="left""#,
                        part * 100.0
                    )
                };
                let page_break = if paragraph.format.page_break {
                    r#" fo:break-before="page""#
                } else {
                    ""
                };
                let _ = write!(
                    out,
                    r#"<style:style style:name="{}" style:family="table"><style:table-properties style:width="{:.4}cm" {place}{page_break}/></style:style>"#,
                    self.table_name(cell.table),
                    self.width * part
                );
            }
        }
        out
    }

    /// Abre las listas que hagan falta para un párrafo de ese nivel, y su lugar en ella.
    fn open_item(
        &self,
        out: &mut String,
        open: &mut Open,
        last: &mut BTreeMap<(Marker, u8), usize>,
        list: List,
        counters: &Counters,
    ) {
        let level = usize::from(list.level);
        let name = &self.lists[&list.marker];
        open.close(out, level + 1);
        if open.levels.len() == level + 1 {
            // El que estaba antes en este nivel termina. Con otra marca es otra lista.
            *out += "</text:list-item>";
            if open.levels[level] != list.marker {
                *out += "</text:list>";
                open.levels.pop();
            }
        }
        let mut skipped = open.skipped[level];
        while open.levels.len() <= level {
            let depth = open.levels.len();
            if depth == 0 {
                open.count += 1;
                let id = format!("{}lista{}", self.prefix, open.count);
                let _ = write!(out, r#"<text:list xml:id="{id}" text:style-name="{name}""#);
                if list.start == Start::Continue
                    && let Some(last) = last.get(&(list.marker, list.level))
                {
                    let _ = write!(out, r#" text:continue-list="{}lista{last}""#, self.prefix);
                }
                *out += ">";
            } else {
                let _ = write!(out, r#"<text:list text:style-name="{name}">"#);
            }
            open.levels.push(list.marker);
            if depth < level {
                // Un nivel sin ningún párrafo: LibreOffice igual lo cuenta.
                *out += "<text:list-item>";
                open.skipped[depth] = true;
                skipped = false;
            }
        }
        open.skipped[level..].fill(false);
        let number = counters[level];
        let natural = match list.start {
            Start::At(_) => false,
            // Al seguir otra lista desde un nivel de más adentro, no hay de dónde tomarlo.
            Start::Continue => level == 0,
            Start::Auto => !skipped,
        };
        if natural || list.marker.is_bullet() {
            *out += "<text:list-item>";
        } else {
            let _ = write!(out, r#"<text:list-item text:start-value="{number}">"#);
        }
        last.insert((list.marker, list.level), open.count);
    }

    fn write_picture(&self, out: &mut String, picture: Picture) {
        let source = picture.source();
        let _ = write!(
            out,
            r#"<draw:frame draw:style-name="{}Imagen" text:anchor-type="as-char" svg:width="{}cm" svg:height="{}cm" draw:z-index="0"><draw:image xlink:href="{}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad" draw:mime-type="{}"/></draw:frame>"#,
            self.prefix,
            picture.width.cm(),
            picture.height.cm(),
            path(picture),
            source.mime()
        );
    }

    fn write_paragraph(&self, out: &mut String, paragraph: &Paragraph) {
        let shape = shape(paragraph);
        let base = shape.1;
        let role = shape.0.role;
        let own = self.shapes.get(&shape);
        let name = own.cloned().unwrap_or_else(|| role_name(role));
        let element = if let Role::Heading(level) = role {
            let _ = write!(
                out,
                r#"<text:h text:style-name="{name}" text:outline-level="{level}">"#
            );
            "h"
        } else {
            let _ = write!(out, r#"<text:p text:style-name="{name}">"#);
            "p"
        };
        // En XML varios espacios seguidos valen por uno, y los del principio no cuentan: esos
        // se escriben como un elemento aparte.
        let mut after_space = true;
        let same =
            |a: &Char, b: &Char| a.style == b.style && a.picture.is_none() && b.picture.is_none();
        for run in paragraph.chars.chunk_by(same) {
            let name = self.spans.get(&(run[0].style, base));
            if let Some(name) = name {
                let _ = write!(out, r#"<text:span text:style-name="{name}">"#);
            }
            let mut literal = String::new();
            let letters = match run[0].picture {
                Some(picture) => {
                    self.write_picture(out, picture);
                    after_space = false;
                    &[]
                }
                None => run,
            };
            for same in letters.chunk_by(|a, b| a.ch == ' ' && b.ch == ' ') {
                let ch = same[0].ch;
                let mut spaces = 0;
                match ch {
                    ' ' => {
                        spaces = same.len();
                        if !after_space {
                            literal.push(' ');
                            spaces -= 1;
                        }
                    }
                    '\t' | LINE_BREAK | PAGE_NUMBER | PAGE_COUNT => {}
                    _ => literal.push(ch),
                }
                after_space = ch == ' ';
                if spaces > 0 || matches!(ch, '\t' | LINE_BREAK | PAGE_NUMBER | PAGE_COUNT) {
                    *out += &escape(std::mem::take(&mut literal).as_str());
                    let _ = match ch {
                        '\t' => write!(out, "<text:tab/>"),
                        LINE_BREAK => write!(out, "<text:line-break/>"),
                        PAGE_NUMBER => write!(
                            out,
                            r#"<text:page-number text:select-page="current">1</text:page-number>"#
                        ),
                        PAGE_COUNT => write!(out, "<text:page-count>1</text:page-count>"),
                        _ => write!(out, r#"<text:s text:c="{spaces}"/>"#),
                    };
                }
            }
            *out += &escape(literal.as_str());
            if name.is_some() {
                *out += "</text:span>";
            }
        }
        let _ = write!(out, "</text:{element}>");
    }
}

/// Cierra una celda y, si hace falta para pasar a la que sigue, su fila y su tabla.
fn close_cell(out: &mut String, cell: Cell, next: Option<Cell>) {
    *out += "</table:table-cell>";
    if next.is_none_or(|n| (n.table, n.row) != (cell.table, cell.row)) {
        *out += "</table:table-row>";
    }
    if next.is_none_or(|n| n.table != cell.table) {
        *out += "</table:table>";
    }
}

/// Las listas abiertas mientras se escribe.
#[derive(Default)]
struct Open {
    /// La marca de cada nivel.
    levels: Vec<Marker>,
    /// Niveles que se abrieron sin ningún párrafo propio.
    skipped: [bool; LEVELS as usize],
    /// Cuántas listas hubo.
    count: usize,
}

impl Open {
    /// Cierra hasta que queden `keep` niveles.
    fn close(&mut self, out: &mut String, keep: usize) {
        while self.levels.len() > keep {
            *out += "</text:list-item></text:list>";
            self.levels.pop();
        }
        if keep == 0 {
            self.skipped = Default::default();
        }
    }
}

fn content(text: &Text, page: &Page) -> String {
    let sheet = Sheet::new(&[text], "", text_width(page));
    let mut out = format!(
        "{HEADER}<office:document-content {NAMESPACES}>{}<office:automatic-styles>{}</office:automatic-styles><office:body><office:text>",
        font_faces(sheet.families()),
        sheet.styles() + &sheet.table_styles(&[text])
    );
    sheet.write(&mut out, text);
    out += "</office:text></office:body></office:document-content>";
    out
}

fn write_list_style(out: &mut String, marker: Marker, name: &str) {
    let _ = write!(out, r#"<text:list-style style:name="{name}">"#);
    for level in 0..LEVELS {
        let list = List {
            level,
            ..List::new(marker)
        };
        let n = level + 1;
        let kind = match marker {
            Marker::Bullet(_) => {
                let _ = write!(
                    out,
                    r#"<text:list-level-style-bullet text:level="{n}" text:bullet-char="{}">"#,
                    list.label(&Counters::default())
                );
                "bullet"
            }
            Marker::Number { digits, paren } => {
                let format = match digits {
                    Digits::Arabic => "1",
                    Digits::Lower => "a",
                    Digits::Upper => "A",
                    Digits::LowerRoman => "i",
                    Digits::UpperRoman => "I",
                };
                let suffix = if paren { ")" } else { "." };
                let _ = write!(
                    out,
                    r#"<text:list-level-style-number text:level="{n}" style:num-format="{format}" style:num-suffix="{suffix}">"#
                );
                "number"
            }
            Marker::Outline => {
                let _ = write!(
                    out,
                    r#"<text:list-level-style-number text:level="{n}" style:num-format="1" style:num-suffix="." text:display-levels="{n}">"#
                );
                "number"
            }
        };
        let (left, hang) = (list.left().cm(), list.hang().cm());
        let _ = write!(
            out,
            r#"<style:list-level-properties text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment text:label-followed-by="listtab" text:list-tab-stop-position="{left}cm" fo:text-indent="-{hang}cm" fo:margin-left="{left}cm"/></style:list-level-properties>"#
        );
        if marker.is_bullet() {
            let family = escape(Family::default().name()).into_owned();
            let _ = write!(
                out,
                r#"<style:text-properties style:font-name="{family}" fo:font-weight="normal" fo:font-style="normal"/>"#
            );
        }
        let _ = write!(out, "</text:list-level-style-{kind}>");
    }
    *out += "</text:list-style>";
}

/// Lo que tiene un formato distinto del estilo del que deriva.
fn write_format(out: &mut String, format: Format, base: Format) {
    *out += "<style:paragraph-properties";
    if format.align != base.align {
        let align = match format.align {
            Align::Left => "start",
            Align::Center => "center",
            Align::Right => "end",
            Align::Justify => "justify",
        };
        let _ = write!(
            out,
            r#" fo:text-align="{align}" style:justify-single-word="false""#
        );
    }
    if format.spacing != base.spacing {
        let _ = write!(out, r#" fo:line-height="{}%""#, format.spacing);
    }
    let (left, first) = format.indents();
    let (base_left, base_first) = base.indents();
    for (name, length, base) in [
        ("margin-top", format.before, base.before),
        ("margin-bottom", format.after, base.after),
        ("margin-left", left, base_left),
        ("margin-right", format.right, base.right),
        ("text-indent", first, base_first),
    ] {
        // En una lista van las dos sangrías: reemplazan a las de su nivel.
        let indent = matches!(name, "margin-left" | "text-indent");
        if length != base || indent && format.list.is_some() {
            let _ = write!(out, r#" fo:{name}="{}cm""#, length.cm());
        }
    }
    if format.page_break {
        *out += r#" fo:break-before="page""#;
    }
    if format.stops == base.stops {
        *out += "/>";
        return;
    }
    *out += "><style:tab-stops>";
    for stop in format.stops.all() {
        // Se miden desde la sangría.
        let at = (stop.at - left).cm();
        let kind = match stop.kind {
            Kind::Left => "",
            Kind::Center => r#" style:type="center""#,
            Kind::Right => r#" style:type="right""#,
            Kind::Decimal => r#" style:type="char" style:char=",""#,
        };
        let leader = match stop.leader {
            Leader::None => "",
            Leader::Dots => r#" style:leader-style="dotted" style:leader-text=".""#,
            Leader::Dashes => r#" style:leader-style="dash" style:leader-text="-""#,
            Leader::Line => r#" style:leader-style="solid" style:leader-text="_""#,
        };
        let _ = write!(
            out,
            r#"<style:tab-stop style:position="{at}cm"{kind}{leader}/>"#
        );
    }
    *out += "</style:tab-stops></style:paragraph-properties>";
}

/// Lo que tienen unas letras distinto del estilo del que derivan.
fn write_properties(out: &mut String, style: Style, base: Style) {
    *out += "<style:text-properties";
    if style.family != base.family {
        let name = escape(style.family.name());
        let _ = write!(out, r#" style:font-name="{name}""#);
    }
    // Cada propiedad va también para las letras asiáticas y las de derecha a izquierda.
    let mut all = |name: &str, value: &str| {
        for script in ["", "-asian", "-complex"] {
            let space = if script.is_empty() { "fo" } else { "style" };
            let _ = write!(out, r#" {space}:{name}{script}="{value}""#);
        }
    };
    if style.bold != base.bold {
        all("font-weight", if style.bold { "bold" } else { "normal" });
    }
    if style.italic != base.italic {
        all("font-style", if style.italic { "italic" } else { "normal" });
    }
    if style.size != base.size {
        all("font-size", &format!("{}pt", style.size.points()));
    }
    if style.underline != base.underline {
        *out += if style.underline {
            r#" style:text-underline-style="solid" style:text-underline-width="auto" style:text-underline-color="font-color""#
        } else {
            r#" style:text-underline-style="none""#
        };
    }
    if style.strike != base.strike {
        *out += if style.strike {
            r#" style:text-line-through-style="solid" style:text-line-through-type="single""#
        } else {
            r#" style:text-line-through-style="none""#
        };
    }
    if style.script != base.script {
        *out += match style.script {
            Script::Normal => r#" style:text-position="0% 100%""#,
            Script::Super => r#" style:text-position="super 58%""#,
            Script::Sub => r#" style:text-position="sub 58%""#,
        };
    }
    if style.color != base.color {
        let _ = match style.color {
            Some(color) => write!(out, r#" fo:color="{color}""#),
            None => write!(out, r#" style:use-window-font-color="true""#),
        };
    }
    if style.highlight != base.highlight {
        let _ = match style.highlight {
            Some(color) => write!(out, r#" fo:background-color="{color}""#),
            None => write!(out, r#" fo:background-color="transparent""#),
        };
    }
    *out += "/>";
}
