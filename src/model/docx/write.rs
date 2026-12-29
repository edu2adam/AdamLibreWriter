//! Escribir un .docx.

use super::numbering::{Used, write_numbering};
use super::twips;
use crate::model::color::Color;
use crate::model::editor::Editor;
use crate::model::format::{Align, Format, Length};
use crate::model::layout::{Frame, Layout, label_style};
use crate::model::list::Numbering;
use crate::model::page::{Band, Document, Page};
use crate::model::picture::Picture;
use crate::model::role::Role;
use crate::model::stops::{Kind, Leader};
use crate::model::table::{Cell, WHOLE, around};
use crate::model::text::{
    Char, LINE_BREAK, PAGE_COUNT, PAGE_NUMBER, Paragraph, Position, Script, Style, Text,
};
use image::ImageFormat;
use quick_xml::escape::escape;
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::io::{Cursor, Write as _};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const NAMESPACES: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#
);
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006";
const WORD: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";

pub fn write(document: &Document, title: &str) -> Vec<u8> {
    let Document {
        body,
        header,
        footer,
        page,
    } = document;
    let mut writer = Writer {
        width: twips(page.width - page.left - page.right),
        lists: Used::default(),
        pictures: Pictures::default(),
        tall: HashSet::new(),
    };
    let mut parts: Vec<(String, String)> = Vec::new();
    let mut types = String::new();
    // Las relaciones del documento: qué otros archivos usa.
    let mut relations = Relations::default();
    for (kind, file) in [
        ("styles", "styles.xml"),
        ("numbering", "numbering.xml"),
        ("settings", "settings.xml"),
        ("fontTable", "fontTable.xml"),
    ] {
        relations.add(kind, file);
    }
    let mut references = String::new();
    for (name, tag, text, band) in [
        ("header", "hdr", header, page.header),
        ("footer", "ftr", footer, page.footer),
    ] {
        if !band.on {
            continue;
        }
        let empty = Text::default();
        let mut kinds = vec![("default", text)];
        if page.skip_first {
            kinds.push(("first", &empty));
        }
        for (i, (kind, text)) in kinds.into_iter().enumerate() {
            let file = format!("{name}{}.xml", i + 1);
            let mut own = Relations::default();
            let content = writer.write_text(text, &mut own);
            let xml = format!("{HEADER}<w:{tag} {NAMESPACES}>{content}</w:{tag}>");
            let id = relations.add(name, &file);
            let _ = write!(
                references,
                r#"<w:{name}Reference w:type="{kind}" r:id="{id}"/>"#
            );
            let _ = write!(
                types,
                r#"<Override PartName="/word/{file}" ContentType="{WORD}.{name}+xml"/>"#
            );
            if !own.0.is_empty() {
                parts.push((format!("word/_rels/{file}.rels"), own.write()));
            }
            parts.push((format!("word/{file}"), xml));
        }
    }
    writer.tall = tall_rows(document);
    let content = writer.write_text(body, &mut relations);
    let Writer {
        lists, pictures, ..
    } = writer;
    let section = write_section(document, &references);
    let mut extensions: BTreeMap<&str, &str> = BTreeMap::new();
    for (_, kind) in pictures.0.values() {
        extensions.insert(kind.extensions_str()[0], kind.to_mime_type());
    }
    for (extension, mime) in extensions {
        let _ = write!(
            types,
            r#"<Default Extension="{extension}" ContentType="{mime}"/>"#
        );
    }
    let kind = |file: &str, kind: &str| {
        format!(r#"<Override PartName="/word/{file}.xml" ContentType="{WORD}.{kind}+xml"/>"#)
    };
    let types = format!(
        r#"{HEADER}<Types xmlns="{PACKAGE}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>{types}{}{}{}{}{}<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/><Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/></Types>"#,
        kind("document", "document.main"),
        kind("styles", "styles"),
        kind("numbering", "numbering"),
        kind("settings", "settings"),
        kind("fontTable", "fontTable"),
    );
    let root = format!(
        r#"{HEADER}<Relationships xmlns="{PACKAGE}/relationships"><Relationship Id="rId1" Type="{RELATIONS}/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="{PACKAGE}/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId3" Type="{RELATIONS}/extended-properties" Target="docProps/app.xml"/></Relationships>"#
    );
    let core = format!(
        r#"{HEADER}<cp:coreProperties xmlns:cp="{PACKAGE}/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title></cp:coreProperties>"#,
        escape(title)
    );
    let app = format!(
        r#"{HEADER}<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>{}</Application></Properties>"#,
        crate::APP_NAME
    );
    let main = format!(
        r#"{HEADER}<w:document {NAMESPACES}><w:body>{content}{section}</w:body></w:document>"#
    );
    // Sin `compatibilityMode`, Word abre el documento como si fuera de una versión vieja.
    let settings = format!(
        r#"{HEADER}<w:settings {NAMESPACES}><w:zoom w:percent="100"/><w:defaultTabStop w:val="{}"/><w:characterSpacingControl w:val="doNotCompress"/><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#,
        twips(Length::STEP)
    );
    let first = [
        ("[Content_Types].xml", types),
        ("_rels/.rels", root),
        ("word/document.xml", main),
        ("word/_rels/document.xml.rels", relations.write()),
        ("word/styles.xml", write_styles(page)),
        ("word/numbering.xml", write_numbering(&lists, NAMESPACES)),
        ("word/settings.xml", settings),
        ("word/fontTable.xml", write_fonts(document)),
        ("docProps/core.xml", core),
        ("docProps/app.xml", app),
    ];
    let first = first.map(|(name, data)| (name.to_owned(), data));

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |name: &str, data: &[u8], method| {
        let options = SimpleFileOptions::default().compression_method(method);
        // Se escribe en memoria: no hay nada que pueda fallar.
        zip.start_file(name, options).expect("escribe en memoria");
        zip.write_all(data).expect("escribe en memoria");
    };
    for (name, data) in first.iter().chain(&parts) {
        add(name, data.as_bytes(), CompressionMethod::Deflated);
    }
    for (name, (data, _)) in &pictures.0 {
        let name = format!("word/{name}");
        add(&name, data, CompressionMethod::Stored);
    }
    zip.finish().expect("escribe en memoria").into_inner()
}

/// Los archivos que usa una parte del documento: de qué clase es cada uno y dónde está.
#[derive(Default)]
struct Relations(Vec<(String, String)>);

impl Relations {
    /// Agrega uno, si no estaba, y devuelve cómo nombrarlo.
    fn add(&mut self, kind: &str, target: &str) -> String {
        let known = self.0.iter().position(|(_, t)| t == target);
        let index = known.unwrap_or_else(|| {
            self.0.push((kind.to_owned(), target.to_owned()));
            self.0.len() - 1
        });
        format!("rId{}", index + 1)
    }

    fn write(&self) -> String {
        let mut out = format!(r#"{HEADER}<Relationships xmlns="{PACKAGE}/relationships">"#);
        for (i, (kind, target)) in self.0.iter().enumerate() {
            let id = i + 1;
            let _ = write!(
                out,
                r#"<Relationship Id="rId{id}" Type="{RELATIONS}/{kind}" Target="{target}"/>"#
            );
        }
        out + "</Relationships>"
    }
}

/// Los archivos de imagen, por su lugar en la carpeta `word`.
#[derive(Default)]
struct Pictures(BTreeMap<String, (Vec<u8>, ImageFormat)>);

impl Pictures {
    /// Devuelve dónde queda.
    fn add(&mut self, picture: Picture) -> String {
        let source = picture.source();
        let name = source.name();
        // Word no abre las WebP: van como PNG.
        let mut converted = None;
        if source.format == ImageFormat::WebP {
            let mut data = Vec::new();
            let done = source.decode().is_some_and(|image| {
                let out = &mut Cursor::new(&mut data);
                image.write_to(out, ImageFormat::Png).is_ok()
            });
            converted = done.then_some(data);
        }
        let (name, format) = match &converted {
            Some(_) => (name.replace(".webp", ".png"), ImageFormat::Png),
            None => (name, source.format),
        };
        let path = format!("media/{name}");
        self.0
            .entry(path.clone())
            .or_insert_with(|| (converted.unwrap_or_else(|| source.data.clone()), format));
        path
    }
}

// --- Estilos -------------------------------------------------------------------------------

/// Con qué nombre conoce Word a cada estilo: el interno y el que muestra, que traduce solo.
fn role_name(role: Role) -> (String, String) {
    match role {
        Role::Text => ("Normal".into(), "Normal".into()),
        Role::Title => ("Title".into(), "Title".into()),
        Role::Subtitle => ("Subtitle".into(), "Subtitle".into()),
        Role::Heading(level) => (format!("Heading{level}"), format!("heading {level}")),
    }
}

fn write_styles(page: &Page) -> String {
    let common = Style::default();
    let mut out = format!(
        r#"{HEADER}<w:styles {NAMESPACES}><w:docDefaults><w:rPrDefault><w:rPr>{}<w:sz w:val="{size}"/><w:szCs w:val="{size}"/><w:lang w:val="{}"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:widowControl w:val="0"/><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>"#,
        font(common),
        page.language.code(),
        size = half_points(common),
    );
    for role in Role::ALL {
        let (id, name) = role_name(role);
        if role == Role::Text {
            let _ = write!(
                out,
                r#"<w:style w:type="paragraph" w:default="1" w:styleId="{id}"><w:name w:val="{name}"/><w:qFormat/></w:style>"#
            );
            continue;
        }
        let _ = write!(
            out,
            r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr>"#
        );
        write_format(&mut out, role.format(), Format::default());
        if let Role::Heading(level) = role {
            let _ = write!(out, r#"<w:outlineLvl w:val="{}"/>"#, level - 1);
        }
        out += "</w:pPr><w:rPr>";
        write_properties(&mut out, role.style(), common);
        out += "</w:rPr></w:style>";
    }
    out + "</w:styles>"
}

/// Las tipografías que usa el documento.
fn write_fonts(document: &Document) -> String {
    let texts = [&document.body, &document.header, &document.footer];
    let used = texts.iter().flat_map(|t| t.chars()).map(|c| c.style.family);
    let mut families: Vec<_> = Role::ALL.map(|r| r.style().family).into_iter().collect();
    families.extend(used);
    families.sort_unstable();
    families.dedup();
    let mut out = format!("{HEADER}<w:fonts {NAMESPACES}>");
    for family in families {
        let _ = write!(out, r#"<w:font w:name="{}"/>"#, escape(family.name()));
    }
    out + "</w:fonts>"
}

fn font(style: Style) -> String {
    let name = escape(style.family.name());
    format!(r#"<w:rFonts w:ascii="{name}" w:hAnsi="{name}" w:eastAsia="{name}" w:cs="{name}"/>"#)
}

/// Los tamaños de Word van en medios puntos.
fn half_points(style: Style) -> u32 {
    (style.size.points() * 2.0).round() as u32
}

fn hex(color: Color) -> String {
    let [r, g, b] = color.0;
    format!("{r:02X}{g:02X}{b:02X}")
}

/// Los colores del resaltador de Word. Los demás van como fondo de las letras.
pub(super) const HIGHLIGHTS: [(&str, Color); 16] = [
    ("yellow", Color([255, 255, 0])),
    ("green", Color([0, 255, 0])),
    ("cyan", Color([0, 255, 255])),
    ("magenta", Color([255, 0, 255])),
    ("blue", Color([0, 0, 255])),
    ("red", Color([255, 0, 0])),
    ("darkBlue", Color([0, 0, 128])),
    ("darkCyan", Color([0, 128, 128])),
    ("darkGreen", Color([0, 128, 0])),
    ("darkMagenta", Color([128, 0, 128])),
    ("darkRed", Color([128, 0, 0])),
    ("darkYellow", Color([128, 128, 0])),
    ("darkGray", Color([128, 128, 128])),
    ("lightGray", Color([192, 192, 192])),
    ("black", Color([0, 0, 0])),
    ("white", Color([255, 255, 255])),
];

/// Lo que un estilo de letra tiene distinto de otro. Word exige este orden.
fn write_properties(out: &mut String, style: Style, base: Style) {
    if style.family != base.family {
        *out += &font(style);
    }
    for (name, on, before) in [
        ("b", style.bold, base.bold),
        ("i", style.italic, base.italic),
        ("strike", style.strike, base.strike),
    ] {
        if on != before {
            let value = if on { "" } else { r#" w:val="0""# };
            let _ = write!(out, "<w:{name}{value}/>");
        }
    }
    if style.color != base.color {
        let color = style.color.map_or("auto".into(), hex);
        let _ = write!(out, r#"<w:color w:val="{color}"/>"#);
    }
    if style.size != base.size {
        let size = half_points(style);
        let _ = write!(out, r#"<w:sz w:val="{size}"/><w:szCs w:val="{size}"/>"#);
    }
    let known = |c: Color| HIGHLIGHTS.iter().find(|(_, h)| *h == c);
    let highlight = style
        .highlight
        .filter(|_| style.highlight != base.highlight);
    if let Some((name, _)) = highlight.and_then(known) {
        let _ = write!(out, r#"<w:highlight w:val="{name}"/>"#);
    }
    if style.underline != base.underline {
        let value = if style.underline { "single" } else { "none" };
        let _ = write!(out, r#"<w:u w:val="{value}"/>"#);
    }
    if let Some(color) = highlight.filter(|c| known(*c).is_none()) {
        let _ = write!(
            out,
            r#"<w:shd w:val="clear" w:color="auto" w:fill="{}"/>"#,
            hex(color)
        );
    }
    if style.script != base.script {
        let value = match style.script {
            Script::Normal => "baseline",
            Script::Super => "superscript",
            Script::Sub => "subscript",
        };
        let _ = write!(out, r#"<w:vertAlign w:val="{value}"/>"#);
    }
}

/// Lo que un formato de párrafo tiene distinto de otro, en el orden que exige Word.
fn write_format(out: &mut String, format: Format, base: Format) {
    if format.stops != base.stops {
        *out += "<w:tabs>";
        for stop in format.stops.all() {
            let kind = match stop.kind {
                Kind::Left => "left",
                Kind::Center => "center",
                Kind::Right => "right",
                Kind::Decimal => "decimal",
            };
            let leader = match stop.leader {
                Leader::None => "",
                Leader::Dots => r#" w:leader="dot""#,
                Leader::Dashes => r#" w:leader="hyphen""#,
                Leader::Line => r#" w:leader="underscore""#,
            };
            let at = twips(stop.at);
            let _ = write!(out, r#"<w:tab w:val="{kind}"{leader} w:pos="{at}"/>"#);
        }
        *out += "</w:tabs>";
    }
    let mut spacing = String::new();
    for (name, own, before) in [
        ("before", format.before, base.before),
        ("after", format.after, base.after),
    ] {
        if own != before {
            let _ = write!(spacing, r#" w:{name}="{}""#, twips(own));
        }
    }
    if format.spacing != base.spacing {
        let line = (f32::from(format.spacing) * 2.4).round();
        let _ = write!(spacing, r#" w:line="{line}" w:lineRule="auto""#);
    }
    if !spacing.is_empty() {
        let _ = write!(out, "<w:spacing{spacing}/>");
    }
    let (left, first) = format.indents();
    let own = (format.left, format.first) != (base.left, base.first);
    if own || format.right != base.right {
        *out += "<w:ind";
        // En una lista, las del nivel alcanzan si no se las cambió.
        if own {
            let _ = write!(out, r#" w:left="{}""#, twips(left));
        }
        if format.right != base.right {
            let _ = write!(out, r#" w:right="{}""#, twips(format.right));
        }
        if own {
            let first = twips(first);
            let name = if first < 0 { "hanging" } else { "firstLine" };
            let _ = write!(out, r#" w:{name}="{}""#, first.abs());
        }
        *out += "/>";
    }
    if format.align != base.align {
        let align = match format.align {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
            Align::Justify => "both",
        };
        let _ = write!(out, r#"<w:jc w:val="{align}"/>"#);
    }
}

// --- La hoja -------------------------------------------------------------------------------

/// Alto de lo que tiene un encabezado o un pie, y el que ocupa contando la separación.
fn band_heights(text: &Text, band: Band, page: &Page) -> (f32, f32) {
    if !band.on {
        return (0.0, 0.0);
    }
    let frame = Frame {
        page_width: page.width.points(),
        page_height: page.height.points(),
        left: page.left.points(),
        top: 0.0,
        width: (page.width - page.left - page.right).points(),
        height: f32::INFINITY,
        fields: (1, 1),
    };
    let content = Layout::new(text, frame).height();
    (
        content,
        (content + band.gap.points()).max(band.min.points()),
    )
}

/// Los márgenes de Word llegan hasta el texto, y dicen aparte dónde van el encabezado y el pie.
fn write_section(document: &Document, references: &str) -> String {
    let page = &document.page;
    let points = |p: f32| (p * 20.0).round() as i32;
    let (_, header) = band_heights(&document.header, page.header, page);
    let (content, footer) = band_heights(&document.footer, page.footer, page);
    // El pie de Word termina a esa distancia del borde; acá empieza después de la separación.
    let below = (footer - page.footer.gap.points() - content).max(0.0);
    let turned = if page.is_landscape() {
        r#" w:orient="landscape""#
    } else {
        ""
    };
    let first = if page.skip_first { "<w:titlePg/>" } else { "" };
    format!(
        r#"<w:sectPr>{references}<w:pgSz w:w="{}" w:h="{}"{turned}/><w:pgMar w:top="{}" w:right="{}" w:bottom="{}" w:left="{}" w:header="{}" w:footer="{}" w:gutter="0"/><w:cols w:space="708"/>{first}</w:sectPr>"#,
        twips(page.width),
        twips(page.height),
        points(page.top.points() + header),
        twips(page.right),
        points(page.bottom.points() + footer),
        twips(page.left),
        twips(page.top),
        points(page.bottom.points() + below),
    )
}

// --- El texto ------------------------------------------------------------------------------

/// Las filas que no entran en una hoja: su tabla y cuál es. Si no se dice que se pueden partir,
/// algunos programas pierden lo que sobra.
fn tall_rows(document: &Document) -> HashSet<(u32, u16)> {
    let mut result = HashSet::new();
    let paragraphs = document.body.paragraphs();
    if paragraphs.iter().all(|p| p.format.cell.is_none()) {
        return result;
    }
    let editor = Editor::new(document.clone());
    let page = |i, offset| editor.body_layout().baseline(Position::new(i, offset)).page;
    let mut start = (0, 0, 0);
    for (i, paragraph) in paragraphs.iter().enumerate() {
        let Some(cell) = paragraph.format.cell else {
            continue;
        };
        if (cell.table, cell.row) != (start.0, start.1) {
            start = (cell.table, cell.row, page(i, 0));
        }
        if page(i, paragraph.chars.len()) != start.2 {
            result.insert((cell.table, cell.row));
        }
    }
    result
}

/// Escribe los textos del documento, y va juntando las listas y las imágenes que usan.
struct Writer {
    /// Ancho del texto, en vigésimos de punto.
    width: i32,
    lists: Used,
    pictures: Pictures,
    /// Las filas que no entran en una hoja.
    tall: HashSet<(u32, u16)>,
}

impl Writer {
    fn write_text(&mut self, text: &Text, relations: &mut Relations) -> String {
        let mut out = String::new();
        let mut numbering = Numbering::default();
        let paragraphs = text.paragraphs();
        self.lists.start_text();
        for (i, paragraph) in paragraphs.iter().enumerate() {
            let format = paragraph.format;
            let before = i.checked_sub(1).and_then(|i| paragraphs[i].format.cell);
            change_cell(&mut out, paragraphs, i, before, self.width, &self.tall);
            let counters = numbering.next(&format);
            let number = match format.list.zip(counters) {
                Some((list, counters)) => Some((self.lists.place(list, &counters), list.level)),
                None => {
                    self.lists.interrupt();
                    None
                }
            };
            self.write_paragraph(&mut out, paragraph, number, relations);
        }
        if let Some(cell) = paragraphs.last().and_then(|p| p.format.cell) {
            close_cell(&mut out, cell, None);
            // Word no abre un documento que termine con una tabla.
            out += "<w:p/>";
        }
        out
    }

    fn write_paragraph(
        &mut self,
        out: &mut String,
        paragraph: &Paragraph,
        number: Option<(u32, u8)>,
        relations: &mut Relations,
    ) {
        let format = paragraph.format;
        let role = format.role;
        let base = role.style();
        let mut own = String::new();
        if role != Role::Text {
            let _ = write!(own, r#"<w:pStyle w:val="{}"/>"#, role_name(role).0);
        }
        if format.page_break {
            own += "<w:pageBreakBefore/>";
        }
        if let Some((id, level)) = number {
            let _ = write!(
                own,
                r#"<w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{id}"/></w:numPr>"#
            );
        }
        write_format(&mut own, format, role.format());
        // El fin del párrafo tiene su propio aspecto: es el del número de una lista, y cuenta para
        // el alto del último renglón.
        let mark = match format.list {
            Some(_) if !paragraph.chars.is_empty() => label_style(paragraph),
            _ => paragraph.chars.last().map_or(paragraph.mark, |c| c.style),
        };
        let mut end = String::new();
        write_properties(&mut end, mark, base);
        if !end.is_empty() {
            let _ = write!(own, "<w:rPr>{end}</w:rPr>");
        }
        *out += "<w:p>";
        if !own.is_empty() {
            let _ = write!(out, "<w:pPr>{own}</w:pPr>");
        }
        let field = |c: &Char| matches!(c.ch, PAGE_NUMBER | PAGE_COUNT);
        let alone = |c: &Char| c.picture.is_some() || field(c);
        let same = |a: &Char, b: &Char| a.style == b.style && !alone(a) && !alone(b);
        for run in paragraph.chars.chunk_by(same) {
            let mut properties = String::new();
            write_properties(&mut properties, run[0].style, base);
            if !properties.is_empty() {
                properties = format!("<w:rPr>{properties}</w:rPr>");
            }
            if field(&run[0]) {
                let name = if run[0].ch == PAGE_NUMBER {
                    "PAGE"
                } else {
                    "NUMPAGES"
                };
                let _ = write!(
                    out,
                    r#"<w:r>{properties}<w:fldChar w:fldCharType="begin"/></w:r><w:r>{properties}<w:instrText xml:space="preserve"> {name} </w:instrText></w:r><w:r>{properties}<w:fldChar w:fldCharType="separate"/></w:r><w:r>{properties}<w:t>1</w:t></w:r><w:r>{properties}<w:fldChar w:fldCharType="end"/></w:r>"#
                );
                continue;
            }
            let _ = write!(out, "<w:r>{properties}");
            if let Some(picture) = run[0].picture {
                let id = relations.add("image", &self.pictures.add(picture));
                write_picture(out, picture, &id);
            } else {
                for part in run.chunk_by(|a, b| {
                    let special = |c: &Char| matches!(c.ch, '\t' | LINE_BREAK);
                    !special(a) && !special(b)
                }) {
                    match part[0].ch {
                        '\t' => *out += "<w:tab/>",
                        LINE_BREAK => *out += "<w:br/>",
                        _ => {
                            let text: String = part.iter().map(|c| c.ch).collect();
                            let _ = write!(
                                out,
                                r#"<w:t xml:space="preserve">{}</w:t>"#,
                                escape(text.as_str())
                            );
                        }
                    }
                }
            }
            *out += "</w:r>";
        }
        *out += "</w:p>";
    }
}

/// El párrafo que separa a dos tablas seguidas, que si no Word une en una sola: no se ve, y al
/// abrirlo acá se saltea.
pub(super) const SEPARATOR: u32 = 20;

/// Cierra la celda anterior y abre la del párrafo `i`.
fn change_cell(
    out: &mut String,
    paragraphs: &[Paragraph],
    i: usize,
    previous: Option<Cell>,
    width: i32,
    tall: &HashSet<(u32, u16)>,
) {
    let cell = paragraphs[i].format.cell;
    if previous.map(|c| (c.table, c.row, c.column)) == cell.map(|c| (c.table, c.row, c.column)) {
        return;
    }
    if let Some(previous) = previous {
        close_cell(out, previous, cell);
    }
    let Some(cell) = cell else {
        return;
    };
    let whole = i32::from(WHOLE);
    let points = |share: u16| (width * i32::from(share) + whole / 2) / whole;
    if previous.is_none_or(|p| p.table != cell.table) {
        if previous.is_some() {
            let _ = write!(
                out,
                r#"<w:p><w:pPr><w:spacing w:line="{SEPARATOR}" w:lineRule="exact"/><w:rPr><w:sz w:val="2"/></w:rPr></w:pPr></w:p>"#
            );
        }
        let table = around(paragraphs, i).unwrap_or(i..i + 1);
        let mut shares: Vec<u16> = Vec::new();
        for cell in paragraphs[table].iter().filter_map(|p| p.format.cell) {
            if cell.row == 0 && usize::from(cell.column) == shares.len() {
                shares.push(cell.share);
            }
        }
        let total: u16 = shares.iter().sum();
        let mut borders = String::new();
        if cell.borders {
            borders += "<w:tblBorders>";
            for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
                let _ = write!(
                    borders,
                    r#"<w:{side} w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#
                );
            }
            borders += "</w:tblBorders>";
        }
        let mut margins = String::new();
        for side in ["top", "left", "bottom", "right"] {
            let _ = write!(margins, r#"<w:{side} w:w="57" w:type="dxa"/>"#);
        }
        let _ = write!(
            out,
            r#"<w:tbl><w:tblPr><w:tblW w:w="{}" w:type="dxa"/>{borders}<w:tblLayout w:type="fixed"/><w:tblCellMar>{margins}</w:tblCellMar></w:tblPr><w:tblGrid>"#,
            points(total)
        );
        for share in shares {
            let _ = write!(out, r#"<w:gridCol w:w="{}"/>"#, points(share));
        }
        *out += "</w:tblGrid>";
    }
    if previous.is_none_or(|p| (p.table, p.row) != (cell.table, cell.row)) {
        // Las filas no se parten entre dos hojas.
        *out += if tall.contains(&(cell.table, cell.row)) {
            "<w:tr>"
        } else {
            "<w:tr><w:trPr><w:cantSplit/></w:trPr>"
        };
    }
    let _ = write!(
        out,
        r#"<w:tc><w:tcPr><w:tcW w:w="{}" w:type="dxa"/></w:tcPr>"#,
        points(cell.share)
    );
}

fn close_cell(out: &mut String, cell: Cell, next: Option<Cell>) {
    *out += "</w:tc>";
    if next.is_none_or(|n| (n.table, n.row) != (cell.table, cell.row)) {
        *out += "</w:tr>";
    }
    if next.is_none_or(|n| n.table != cell.table) {
        *out += "</w:tbl>";
    }
}

fn write_picture(out: &mut String, picture: Picture, relation: &str) {
    // 360.000 por centímetro.
    let units = |l: Length| (f64::from(l.cm()) * 360_000.0).round();
    let (width, height) = (units(picture.width), units(picture.height));
    // Cada una lleva un número: alcanza con que no se repita dentro del archivo.
    let number = out.len() + 1;
    let _ = write!(
        out,
        r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{width}" cy="{height}"/><wp:docPr id="{number}" name="Imagen {number}"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{number}" name="Imagen {number}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{relation}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{width}" cy="{height}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>"#
    );
}
