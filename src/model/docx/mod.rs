//! El formato .docx (Office Open XML, ISO/IEC 29500), el de Microsoft Word. Es un .zip con
//! archivos XML.

mod numbering;
mod read;
mod styles;
mod write;
mod xml;

pub use read::read;
pub use write::write;

use super::format::Length;

/// Una medida de Word: vigésimos de punto. Las que se escribieron con dos decimales de
/// centímetro vuelven exactas.
fn from_twips(twips: f32) -> Length {
    let cm = twips * 2.54 / 1440.0;
    let near = (cm * 100.0).round() / 100.0;
    // Medio vigésimo de punto es lo más que se pudo perder al redondear.
    Length::from_cm(if (near - cm).abs() < 0.0009 { near } else { cm })
}

fn twips(length: Length) -> i32 {
    (length.points() * 20.0).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::editor::Editor;
    use crate::model::import::tests::documents;
    use crate::model::page::Document;
    use crate::model::text::Text;

    /// Las medidas de Word son menos finas que las de acá.
    fn rounded(document: &Document) -> Document {
        let near = |l: &mut Length| *l = from_twips(twips(*l) as f32);
        let text = |text: &Text| {
            let mut text = text.clone();
            text.edit(|_, p| {
                let f = &mut p.format;
                for length in [
                    &mut f.before,
                    &mut f.after,
                    &mut f.left,
                    &mut f.right,
                    &mut f.first,
                ] {
                    near(length);
                }
                if let Some(cell) = &mut f.cell {
                    // Y las de las tablas: acá, de a 1/100 del ancho.
                    cell.share = (cell.share + 50) / 100;
                }
            });
            text
        };
        Document {
            body: text(&document.body),
            header: text(&document.header),
            footer: text(&document.footer),
            page: document.page,
        }
    }

    #[test]
    fn ida_y_vuelta() {
        for (n, document) in documents().into_iter().enumerate() {
            let read = read(&write(&document, "Prueba")).unwrap();
            assert_eq!(read.lost, [], "documento {n}");
            let (new, old) = (rounded(&read.document), rounded(&document));
            let pairs = new.body.paragraphs().iter().zip(old.body.paragraphs());
            for (i, (a, b)) in pairs.enumerate() {
                assert_eq!(a, b, "documento {n}, párrafo {i}");
            }
            assert_eq!(new.body, old.body);
            assert_eq!((&new.header, &new.footer), (&old.header, &old.footer));
            // El encabezado y el pie ocupan lo mismo, aunque se guarde de otra forma.
            let (mut a, b) = (new.page, old.page);
            (a.header, a.footer, a.bottom) = (b.header, b.footer, b.bottom);
            let height = |d: &Document| Editor::new(d.clone()).body_layout().frame().height;
            let difference = height(&read.document) - height(&document);
            assert!(difference.abs() < 0.2, "documento {n}: {difference}");
            assert_eq!(a, b, "documento {n}");
            let again = super::read(&write(&read.document, "Prueba")).unwrap();
            assert_eq!(again.document.body, read.document.body);
        }
    }

    #[test]
    fn archivos_que_no_son() {
        for data in [&b""[..], b"hola", b"PK\x03\x04roto"] {
            assert!(super::read(data).is_err());
        }
        let odt = crate::model::odt::write(&Document::default(), "x");
        assert!(super::read(&odt).is_err());
        assert!(crate::model::odt::read(&write(&Document::default(), "x")).is_err());
        let old = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
        assert!(super::read(&old).err().unwrap().contains(".doc"));
    }
}
