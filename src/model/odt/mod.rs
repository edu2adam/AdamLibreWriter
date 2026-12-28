//! El formato .odt (OpenDocument, ISO/IEC 26300), el mismo de LibreOffice Writer. También
//! lo abren Word y Google Docs. Es un .zip con archivos XML.

mod read;
mod write;

pub use read::read;
pub use write::write;

const MIME: &str = "application/vnd.oasis.opendocument.text";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::color::Color;
    use crate::model::format::{Align, Format, Length};
    use crate::model::import::Lost;
    use crate::model::import::tests::documents;
    use crate::model::text::{Style, Text};

    #[test]
    fn ida_y_vuelta() {
        for (n, document) in documents().into_iter().enumerate() {
            let read = read(&write(&document, "Prueba")).unwrap();
            assert_eq!(read.lost, [], "documento {n}");
            assert_eq!(read.document.page, document.page);
            let pairs = read.document.body.paragraphs().iter();
            for (i, (a, b)) in pairs.zip(document.body.paragraphs()).enumerate() {
                assert_eq!(a, b, "documento {n}, párrafo {i}");
            }
            assert_eq!(read.document, document);
        }
    }

    #[test]
    fn tablas_de_otros_programas() {
        use crate::model::table::Table;
        let cell = |attributes: &str, text: &str| {
            format!("<table:table-cell {attributes}>{text}</table:table-cell>")
        };
        let p = |text: &str| format!("<text:p>{text}</text:p>");
        let body = [
            r#"<table:table><table:table-column table:number-columns-repeated="3"/><table:table-row>"#,
            &cell(r#"table:number-columns-spanned="2""#, &p("a")),
            "<table:covered-table-cell/>",
            &cell("", ""),
            "</table:table-row><table:table-row>",
            &cell("", &(p("b") + "<table:table><table:table-row>" + &cell("", &p("c"))
                + "</table:table-row></table:table>")),
            // Faltan las demás.
            "</table:table-row></table:table>",
        ]
        .concat();
        let read = read(&foreign("", &body)).unwrap();
        assert_eq!(read.lost, [Lost::Tables]);
        let paragraphs = read.document.body.paragraphs();
        assert!(paragraphs[paragraphs.len() - 1].format.cell.is_none());
        let table = Table::read(&paragraphs[..paragraphs.len() - 1]).unwrap();
        let text = |r: usize, c: usize| Text::new(table.rows[r][c].clone()).to_plain();
        assert_eq!((table.rows.len(), table.shares.len()), (2, 3));
        assert_eq!(
            (text(0, 0), text(0, 2), text(1, 0)),
            ("a".into(), "".into(), "b\nc".into())
        );
        assert!(!table.borders);

        // Sin el ancho de las columnas: solo la proporción.
        let column = |name: &str| format!(r#"<table:table-column table:style-name="{name}"/>"#);
        let width = |name: &str, relative: u32| {
            let width =
                format!(r#"<style:table-column-properties style:rel-column-width="{relative}*"/>"#);
            style("table-column", name, "", &width)
        };
        let body = [
            "<table:table>",
            &column("a"),
            &column("b"),
            "<table:table-row>",
        ]
        .concat()
            + &cell("", &p("1"))
            + &cell("", &p("2"))
            + "</table:table-row></table:table>";
        let read = super::read(&foreign(&(width("a", 13107) + &width("b", 52428)), &body));
        let document = read.unwrap().document;
        let table = Table::read(&document.body.paragraphs()[..2]).unwrap();
        assert_eq!(table.shares, [2000, 8000]);
    }

    #[test]
    fn archivos_que_no_son() {
        assert!(read(b"hola").is_err());
        assert!(read(b"").is_err());
        let mut broken = write(&documents()[1], "Prueba");
        broken.truncate(broken.len() / 2);
        assert!(read(&broken).is_err());
    }

    /// Un documento con los estilos escritos como los escriben otros programas.
    fn foreign(styles: &str, body: &str) -> Vec<u8> {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("content.xml", options).unwrap();
        write!(
            zip,
            "<c><office:automatic-styles>{styles}</office:automatic-styles>\
             <office:body><office:text>{body}</office:text></office:body></c>"
        )
        .unwrap();
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn tamaños_de_otros_programas() {
        let style = |family: &str, name: &str, parent: &str, size: &str| {
            format!(
                r#"<style:style style:family="{family}" style:name="{name}" style:parent-style-name="{parent}"><style:text-properties fo:font-size="{size}"/></style:style>"#
            )
        };
        let styles = [
            style("paragraph", "Base", "", "20pt"),
            style("paragraph", "Titulo", "Base", "150%"),
            style("text", "Chico", "", "50%"),
            style("text", "Cm", "", "1cm"),
            style("text", "Enorme", "", "5000pt"),
            style("text", "Raro", "", "medium"),
        ]
        .concat();
        let body = r#"<text:p text:style-name="Titulo">a<text:span text:style-name="Chico">b</text:span><text:span text:style-name="Cm">c</text:span></text:p><text:p text:style-name="Titulo"/><text:p>d<text:span text:style-name="Enorme">e</text:span><text:span text:style-name="Raro">f</text:span></text:p>"#;
        let read = read(&foreign(&styles, body)).unwrap();
        let sizes: Vec<f32> = read
            .document
            .body
            .chars()
            .map(|c| c.style.size.points())
            .collect();
        assert_eq!(sizes, [30.0, 15.0, 28.3, 12.0, 400.0, 12.0]);
        assert_eq!(read.document.body.paragraphs()[1].mark.size.points(), 30.0);
        assert_eq!(read.lost, [Lost::Formatting], "5000 puntos no se puede");
    }

    #[test]
    fn tipografías_de_otros_programas() {
        let fonts = r#"<style:font-face style:name="Arial1" svg:font-family="Arial, sans-serif"/><style:font-face style:name="Sans" svg:font-family="&apos;Open Sans&apos;:liga=0"/><style:font-face style:name="Suelta"/>"#;
        let style = |name: &str, properties: &str| {
            format!(
                r#"<style:style style:family="text" style:name="{name}"><style:text-properties {properties}/></style:style>"#
            )
        };
        let styles = [
            fonts.to_owned(),
            style("A", r#"style:font-name="Arial1""#),
            style("B", r#"style:font-name="Sans""#),
            style("C", r#"style:font-name="Suelta""#),
            style("D", r#"style:font-name="Sin Declarar""#),
            style(
                "E",
                r#"fo:font-family="&quot;Courier New&quot;, monospace""#,
            ),
        ]
        .concat();
        let spans = ["A", "B", "C", "D", "E"];
        let spans = spans.map(|n| format!(r#"<text:span text:style-name="{n}">x</text:span>"#));
        let body = format!("<text:p>x{}</text:p>", spans.concat());
        let read = read(&foreign(&styles, &body)).unwrap();
        let families: Vec<&str> = read
            .document
            .body
            .chars()
            .map(|c| c.style.family.name())
            .collect();
        let expected = [
            "Liberation Serif",
            "Arial",
            "Open Sans",
            "Suelta",
            "Sin Declarar",
            "Courier New",
        ];
        assert_eq!(families, expected);
        assert_eq!(read.lost, []);
    }

    fn style(family: &str, name: &str, parent: &str, properties: &str) -> String {
        format!(
            r#"<style:style style:family="{family}" style:name="{name}" style:parent-style-name="{parent}">{properties}</style:style>"#
        )
    }

    #[test]
    fn párrafos_de_otros_programas() {
        let paragraph = |name: &str, parent: &str, properties: &str| {
            let properties = format!("<style:paragraph-properties {properties}/>");
            style("paragraph", name, parent, &properties)
        };
        let styles = [
            paragraph(
                "A",
                "",
                r#"fo:margin="1in" fo:margin-top="0cm" fo:text-align="end""#,
            ),
            paragraph(
                "B",
                "A",
                r#"fo:text-align="justify" fo:line-height="150%" fo:text-indent="5mm""#,
            ),
            paragraph("C", "", r#"fo:line-height="0.8cm""#),
        ]
        .concat();
        let body = |names: &[&str]| -> String {
            let one = |n: &&str| format!(r#"<text:p text:style-name="{n}">x</text:p>"#);
            names.iter().map(one).collect()
        };
        let result = read(&foreign(&styles, &body(&["A", "B", "No"]))).unwrap();
        assert_eq!(result.lost, []);
        let inch = Length::from_cm(2.54);
        let a = Format {
            align: Align::Right,
            after: inch,
            left: inch,
            right: inch,
            ..Format::default()
        };
        let b = Format {
            align: Align::Justify,
            spacing: 150,
            first: Length::from_cm(0.5),
            ..a
        };
        let formats: Vec<Format> = result
            .document
            .body
            .paragraphs()
            .iter()
            .map(|p| p.format)
            .collect();
        assert_eq!(formats, [a, b, Format::default()]);
        let result = read(&foreign(&styles, &body(&["C"]))).unwrap();
        assert_eq!(result.lost, [Lost::Formatting], "un alto fijo no se puede");
    }

    #[test]
    fn letras_de_otros_programas() {
        use crate::model::text::Script;
        let text = |name: &str, properties: &str| {
            let properties = format!("<style:text-properties {properties}/>");
            style("text", name, "", &properties)
        };
        let styles = [
            text(
                "A",
                r##"fo:color="#FF0000" fo:background-color="transparent""##,
            ),
            text(
                "B",
                r##"fo:color="#000000" style:text-line-through-style="solid""##,
            ),
            text(
                "C",
                r##"fo:color="#123456" style:use-window-font-color="true""##,
            ),
            text("D", r#"style:text-position="33% 58%""#),
            text("E", r#"style:text-position="-8% 58%""#),
            text("F", r#"style:text-position="0% 100%""#),
            text("G", r#"style:text-position="super 80%""#),
        ]
        .concat();
        let span = |n: &str| format!(r#"<text:span text:style-name="{n}">x</text:span>"#);
        let body = |names: &str| {
            let spans: String = names.chars().map(|n| span(&n.to_string())).collect();
            format!("<text:p>{spans}</text:p>")
        };
        let result = read(&foreign(&styles, &body("ABCDEF"))).unwrap();
        assert_eq!(result.lost, []);
        let styles_of: Vec<Style> = result.document.body.chars().map(|c| c.style).collect();
        let common = Style::default();
        let expected = [
            Style {
                color: Some(Color([255, 0, 0])),
                ..common
            },
            Style {
                strike: true,
                ..common
            },
            common,
            Style {
                script: Script::Super,
                ..common
            },
            Style {
                script: Script::Sub,
                ..common
            },
            common,
        ];
        assert_eq!(styles_of, expected);
        let result = read(&foreign(&styles, &body("G"))).unwrap();
        assert_eq!(result.lost, [Lost::Formatting]);
    }
}
