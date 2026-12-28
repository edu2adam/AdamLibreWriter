//! Escribir un .odt.

use super::MIME;
use crate::model::fonts::Family;
use crate::model::layout::{MARGIN, PAGE_HEIGHT, PAGE_WIDTH};
use crate::model::text::{LINE_BREAK, Paragraph, Size, Style, Text};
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
    r#"xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" "#,
    r#"xmlns:dc="http://purl.org/dc/elements/1.1/" office:version="1.3""#
);

pub fn write(text: &Text, title: &str) -> Vec<u8> {
    let manifest = format!(
        r#"{HEADER}<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:version="1.3" manifest:media-type="{MIME}"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="meta.xml" manifest:media-type="text/xml"/></manifest:manifest>"#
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
        ("content.xml", content(text), CompressionMethod::Deflated),
        ("styles.xml", styles(), CompressionMethod::Deflated),
        ("meta.xml", meta, CompressionMethod::Deflated),
    ];
    for (name, data, method) in files {
        let options = SimpleFileOptions::default().compression_method(method);
        // Se escribe en memoria: no hay nada que pueda fallar.
        zip.start_file(name, options).expect("escribe en memoria");
        zip.write_all(data.as_bytes()).expect("escribe en memoria");
    }
    zip.finish().expect("escribe en memoria").into_inner()
}

/// Hoja, márgenes, tipografía y tamaño.
fn styles() -> String {
    let family = escape(Family::default().name());
    let fonts = font_faces([Family::default()]);
    format!(
        r#"{HEADER}<office:document-styles {NAMESPACES}>{fonts}<office:styles><style:default-style style:family="paragraph"><style:paragraph-properties fo:margin-top="0cm" fo:margin-bottom="0cm" fo:orphans="0" fo:widows="0" style:tab-stop-distance="1.25cm" style:writing-mode="page"/><style:text-properties style:font-name="{family}" fo:font-size="{}pt" style:letter-kerning="true" fo:hyphenate="false"/></style:default-style><style:style style:name="Standard" style:family="paragraph" style:class="text"/></office:styles><office:automatic-styles><style:page-layout style:name="Hoja"><style:page-layout-properties fo:page-width="{PAGE_WIDTH}pt" fo:page-height="{PAGE_HEIGHT}pt" style:print-orientation="portrait" fo:margin-top="{MARGIN}pt" fo:margin-bottom="{MARGIN}pt" fo:margin-left="{MARGIN}pt" fo:margin-right="{MARGIN}pt"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="Hoja"/></office:master-styles></office:document-styles>"#,
        Size::default().points()
    )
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

/// Nombre de cada estilo distinto del común: una letra y un número.
type Names = BTreeMap<Style, String>;

fn number(letter: char, styles: BTreeSet<Style>) -> Names {
    let styles = styles.into_iter().filter(|s| *s != Style::default());
    let numbered = styles.zip(1..);
    numbered.map(|(s, n)| (s, format!("{letter}{n}"))).collect()
}

fn content(text: &Text) -> String {
    let spans = number('T', text.chars().map(|c| c.style).collect());
    // Los párrafos vacíos no tienen letras: su formato va en un estilo de párrafo.
    let empty = text.paragraphs().iter().filter(|p| p.chars.is_empty());
    let marks = number('P', empty.map(|p| p.mark).collect());
    let families: BTreeSet<Family> = spans.keys().chain(marks.keys()).map(|s| s.family).collect();
    let mut out = format!(
        "{HEADER}<office:document-content {NAMESPACES}>{}<office:automatic-styles>",
        font_faces(families)
    );
    for (style, name) in &spans {
        let _ = write!(
            out,
            r#"<style:style style:name="{name}" style:family="text">"#
        );
        write_properties(&mut out, *style);
    }
    for (style, name) in &marks {
        let _ = write!(
            out,
            r#"<style:style style:name="{name}" style:family="paragraph" style:parent-style-name="Standard">"#
        );
        write_properties(&mut out, *style);
    }
    out += "</office:automatic-styles><office:body><office:text>";
    for paragraph in text.paragraphs() {
        write_paragraph(&mut out, paragraph, &spans, &marks);
    }
    out += "</office:text></office:body></office:document-content>";
    out
}

/// Lo que tiene un estilo distinto de lo común, y el cierre de su definición.
fn write_properties(out: &mut String, style: Style) {
    *out += "<style:text-properties";
    if style.family != Family::default() {
        let name = escape(style.family.name());
        let _ = write!(out, r#" style:font-name="{name}""#);
    }
    if style.bold {
        *out += r#" fo:font-weight="bold" style:font-weight-asian="bold" style:font-weight-complex="bold""#;
    }
    if style.italic {
        *out += r#" fo:font-style="italic" style:font-style-asian="italic" style:font-style-complex="italic""#;
    }
    if style.underline {
        *out += r#" style:text-underline-style="solid" style:text-underline-width="auto" style:text-underline-color="font-color""#;
    }
    if style.size != Size::default() {
        let size = style.size.points();
        let _ = write!(
            out,
            r#" fo:font-size="{size}pt" style:font-size-asian="{size}pt" style:font-size-complex="{size}pt""#
        );
    }
    *out += "/></style:style>";
}

fn write_paragraph(out: &mut String, paragraph: &Paragraph, spans: &Names, marks: &Names) {
    if let Some(name) = marks.get(&paragraph.mark)
        && paragraph.chars.is_empty()
    {
        let _ = write!(out, r#"<text:p text:style-name="{name}"/>"#);
        return;
    }
    *out += r#"<text:p text:style-name="Standard">"#;
    // En XML varios espacios seguidos valen por uno, y los del principio no cuentan: esos
    // se escriben como un elemento aparte.
    let mut after_space = true;
    for run in paragraph.chars.chunk_by(|a, b| a.style == b.style) {
        let name = spans.get(&run[0].style);
        if let Some(name) = name {
            let _ = write!(out, r#"<text:span text:style-name="{name}">"#);
        }
        let mut literal = String::new();
        for same in run.chunk_by(|a, b| a.ch == ' ' && b.ch == ' ') {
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
                '\t' | LINE_BREAK => {}
                _ => literal.push(ch),
            }
            after_space = ch == ' ';
            if spaces > 0 || matches!(ch, '\t' | LINE_BREAK) {
                *out += &escape(std::mem::take(&mut literal).as_str());
                let _ = match ch {
                    '\t' => write!(out, "<text:tab/>"),
                    LINE_BREAK => write!(out, "<text:line-break/>"),
                    _ => write!(out, r#"<text:s text:c="{spaces}"/>"#),
                };
            }
        }
        *out += &escape(literal.as_str());
        if name.is_some() {
            *out += "</text:span>";
        }
    }
    *out += "</text:p>";
}
