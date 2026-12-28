//! El formato .odt (OpenDocument, ISO/IEC 26300), el mismo de LibreOffice Writer. También
//! lo abren Word y Google Docs. Es un .zip con archivos XML.

mod read;
mod write;

pub use read::{Lost, Read, read};
pub use write::write;

const MIME: &str = "application/vnd.oasis.opendocument.text";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::fonts::Family;
    use crate::model::text::{Attribute, Position, Size, Style, Text};

    fn sample() -> Text {
        let mut text = Text::plain(
            "Título <con> & «símbolos» \"raros\"\n\n  dos  espacios   y\ttab \nrenglón\u{b}partido\n😀 ñ",
            Style::default(),
        );
        for (attribute, from, to) in [
            (Attribute::Bold, (0, 0), (0, 6)),
            (Attribute::Italic, (0, 3), (2, 7)),
            (Attribute::Underline, (2, 1), (4, 3)),
        ] {
            let range = Position::new(from.0, from.1)..Position::new(to.0, to.1);
            let new = text
                .slice(range.clone())
                .restyled(|s| s.with(attribute, true));
            text.replace(range, &new);
        }
        for (points, from, to) in [(24.0, (0, 0), (0, 5)), (10.5, (2, 2), (3, 0))] {
            let range = Position::new(from.0, from.1)..Position::new(to.0, to.1);
            let size = Size::from_points(points);
            let new = text.slice(range.clone()).restyled(|s| Style { size, ..s });
            text.replace(range, &new);
        }
        let mark = Style {
            bold: true,
            size: Size::from_points(36.0),
            family: Family::new("Una & <Otra>"),
            ..Style::default()
        };
        let range = Position::new(2, 0)..Position::new(2, 9);
        let new = text.slice(range.clone()).restyled(|s| Style {
            family: Family::new("Comic Sans MS"),
            ..s
        });
        text.replace(range, &new);
        text.set_mark(1, mark);
        text
    }

    #[test]
    fn ida_y_vuelta() {
        for text in [Text::default(), sample()] {
            let read = read(&write(&text, "Prueba")).unwrap();
            assert_eq!(read.text, text);
            assert_eq!(read.lost, []);
        }
    }

    #[test]
    fn archivos_que_no_son() {
        assert!(read(b"hola").is_err());
        assert!(read(b"").is_err());
        let mut broken = write(&sample(), "Prueba");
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
        let sizes: Vec<f32> = read.text.chars().map(|c| c.style.size.points()).collect();
        assert_eq!(sizes, [30.0, 15.0, 28.3, 12.0, 400.0, 12.0]);
        assert_eq!(read.text.paragraphs()[1].mark.size.points(), 30.0);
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
        let families: Vec<&str> = read.text.chars().map(|c| c.style.family.name()).collect();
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
}
