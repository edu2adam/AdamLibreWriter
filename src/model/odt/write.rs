//! Escribir un .odt.

use super::MIME;
use crate::model::fonts::FAMILY;
use crate::model::layout::{MARGIN, PAGE_HEIGHT, PAGE_WIDTH};
use crate::model::text::{LINE_BREAK, Paragraph, Size, Style, Text};
use quick_xml::escape::escape;
use std::collections::BTreeSet;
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
    format!(
        r#"{HEADER}<office:document-styles {NAMESPACES}><office:font-face-decls><style:font-face style:name="{FAMILY}" svg:font-family="'{FAMILY}'" style:font-family-generic="roman" style:font-pitch="variable"/></office:font-face-decls><office:styles><style:default-style style:family="paragraph"><style:paragraph-properties fo:margin-top="0cm" fo:margin-bottom="0cm" fo:orphans="0" fo:widows="0" style:tab-stop-distance="1.25cm" style:writing-mode="page"/><style:text-properties style:font-name="{FAMILY}" fo:font-size="{}pt" style:letter-kerning="true" fo:hyphenate="false"/></style:default-style><style:style style:name="Standard" style:family="paragraph" style:class="text"/></office:styles><office:automatic-styles><style:page-layout style:name="Hoja"><style:page-layout-properties fo:page-width="{PAGE_WIDTH}pt" fo:page-height="{PAGE_HEIGHT}pt" style:print-orientation="portrait" fo:margin-top="{MARGIN}pt" fo:margin-bottom="{MARGIN}pt" fo:margin-left="{MARGIN}pt" fo:margin-right="{MARGIN}pt"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="Hoja"/></office:master-styles></office:document-styles>"#,
        Size::default().points()
    )
}

fn content(text: &Text) -> String {
    let plain = Style::default();
    let used: BTreeSet<Style> = text.chars().map(|c| c.style).collect();
    // Los párrafos vacíos no tienen letras: su formato va en un estilo de párrafo.
    let empty = text.paragraphs().iter().filter(|p| p.chars.is_empty());
    let marks: BTreeSet<Style> = empty.map(|p| p.mark).collect();
    let mut out =
        format!("{HEADER}<office:document-content {NAMESPACES}><office:automatic-styles>");
    for style in used.into_iter().filter(|s| *s != plain) {
        let _ = write!(
            out,
            r#"<style:style style:name="T{}" style:family="text">"#,
            name(style)
        );
        write_properties(&mut out, style);
    }
    for style in marks.into_iter().filter(|s| *s != plain) {
        let _ = write!(
            out,
            r#"<style:style style:name="P{}" style:family="paragraph" style:parent-style-name="Standard">"#,
            name(style)
        );
        write_properties(&mut out, style);
    }
    out += "</office:automatic-styles><office:body><office:text>";
    for paragraph in text.paragraphs() {
        write_paragraph(&mut out, paragraph);
    }
    out += "</office:text></office:body></office:document-content>";
    out
}

/// Lo que tiene un estilo distinto de lo común, y el cierre de su definición.
fn write_properties(out: &mut String, style: Style) {
    *out += "<style:text-properties";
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

/// Nombre de un estilo, que dice lo que tiene: «NC14» es negrita, cursiva, 14 puntos.
fn name(style: Style) -> String {
    let mut name = String::new();
    for (on, letter) in [
        (style.bold, 'N'),
        (style.italic, 'C'),
        (style.underline, 'S'),
    ] {
        if on {
            name.push(letter);
        }
    }
    if style.size != Size::default() {
        let _ = write!(name, "{}", style.size.points());
    }
    name
}

fn write_paragraph(out: &mut String, paragraph: &Paragraph) {
    if paragraph.chars.is_empty() && paragraph.mark != Style::default() {
        let name = name(paragraph.mark);
        let _ = write!(out, r#"<text:p text:style-name="P{name}"/>"#);
        return;
    }
    *out += r#"<text:p text:style-name="Standard">"#;
    // En XML varios espacios seguidos valen por uno, y los del principio no cuentan: esos
    // se escriben como un elemento aparte.
    let mut after_space = true;
    for run in paragraph.chars.chunk_by(|a, b| a.style == b.style) {
        let style = run[0].style;
        if style != Style::default() {
            let _ = write!(out, r#"<text:span text:style-name="T{}">"#, name(style));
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
        if style != Style::default() {
            *out += "</text:span>";
        }
    }
    *out += "</text:p>";
}
