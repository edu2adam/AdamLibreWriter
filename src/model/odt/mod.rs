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
    use crate::model::text::{Attribute, Position, Style, Text};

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
            let new = text.slice(range.clone()).with(attribute, true);
            text.replace(range, &new);
        }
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
}
