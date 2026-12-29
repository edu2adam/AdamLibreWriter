//! Lo que tienen en común los lectores de cada formato de archivo.

use super::format::{Format, Length};
use super::list::{Bullet, List, Numbering, Start};
use super::page::Document;
use super::table::{WHOLE, repair};
use super::text::{Char, Paragraph, Text};
use quick_xml::XmlVersion;
use quick_xml::events::BytesStart;
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

/// Tope de tamaño de cada parte, por si el archivo está dañado o es malicioso.
pub const MAX_SIZE: u64 = 256 << 20;

/// Cosas que puede tener un documento y este programa todavía no maneja.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Lost {
    Images,
    Placement,
    Tables,
    Lists,
    Notes,
    HeadersAndFooters,
    Page,
    Formatting,
    Links,
    Equations,
    Other,
}

impl Lost {
    pub const ALL: [Self; 11] = [
        Self::Images,
        Self::Placement,
        Self::Tables,
        Self::Lists,
        Self::Notes,
        Self::HeadersAndFooters,
        Self::Page,
        Self::Formatting,
        Self::Links,
        Self::Equations,
        Self::Other,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Images => "cuadros, dibujos o imágenes de otros formatos",
            Self::Placement => "imágenes con texto alrededor",
            Self::Tables => "tablas con celdas unidas, encabezado o una adentro de otra",
            Self::Lists => "viñetas o numeraciones especiales",
            Self::Notes => "notas o comentarios",
            Self::HeadersAndFooters => "encabezados o pies distintos según la hoja",
            Self::Page => "hojas de distinto tamaño, columnas o secciones",
            Self::Formatting => "bordes, fondos u otros formatos",
            Self::Links => "enlaces",
            Self::Equations => "ecuaciones",
            Self::Other => "campos o cambios registrados",
        }
    }
}

pub struct Read {
    pub document: Document,
    pub lost: Vec<Lost>,
}

/// Lo que vale un atributo de un elemento.
pub fn attribute(e: &BytesStart, name: &str) -> Option<String> {
    let found = e.try_get_attribute(name).ok()??;
    let value = found.normalized_value(XmlVersion::Explicit1_0).ok()?;
    Some(value.into_owned())
}

/// La viñeta que corresponde a la de otro programa, y si es igual.
pub fn bullet_like(text: &str) -> (Bullet, bool) {
    // Los códigos raros son de las tipografías Symbol, Wingdings y OpenSymbol.
    match text.chars().next().unwrap_or(' ') {
        '•' | '●' | '∙' | '·' | '\u{f0b7}' | '\u{e00a}' => (Bullet::Disc, true),
        '◦' | '○' | 'o' => (Bullet::Circle, true),
        '▪' | '■' | '\u{f0a7}' | '\u{e00c}' => (Bullet::Square, true),
        '–' | '-' | '—' | '−' => (Bullet::Dash, true),
        _ => (Bullet::Disc, false),
    }
}

/// Arma el texto. Si a un párrafo de una lista le toca igual el número que se le pide, no hace
/// falta pedirlo: así, al agregar otro antes, la numeración se corre.
pub fn settle(
    mut paragraphs: Vec<Paragraph>,
    tables: &HashMap<u32, Vec<Option<Length>>>,
    text_width: f32,
) -> Text {
    for paragraph in &mut paragraphs {
        if let Some(cell) = &mut paragraph.format.cell {
            let count = usize::from(cell.columns).max(1);
            let widths = tables.get(&cell.table).map_or(&[][..], |w| &w[..]);
            let cm = |i: usize| widths.get(i).copied().flatten().map(Length::cm);
            let total: f32 = (0..count).map(|i| cm(i).unwrap_or(0.0)).sum();
            let whole = f32::from(WHOLE);
            let share = match cm(cell.column.into()) {
                Some(own) if total > 0.0 => own / total.max(text_width) * whole,
                _ => whole / count as f32,
            };
            cell.share = share.round().max(1.0) as u16;
        }
    }
    let mut paragraphs = repair(paragraphs, &mut 1);
    if paragraphs.last().is_some_and(|p| p.format.cell.is_some()) {
        // Siempre se tiene que poder escribir después de una tabla.
        paragraphs.push(Paragraph::default());
    }
    let mut numbering = Numbering::default();
    for paragraph in &mut paragraphs {
        let own = paragraph.format;
        if let Some(list) = &mut paragraph.format.list {
            let auto = List {
                start: Start::Auto,
                ..*list
            };
            let same = {
                let auto = Format {
                    list: Some(auto),
                    ..own
                };
                numbering.clone().next(&auto) == numbering.clone().next(&own)
            };
            if same || list.marker.is_bullet() {
                *list = auto;
            }
        }
        numbering.next(&paragraph.format);
    }
    Text::new(paragraphs)
}

/// Une los acentos sueltos a su letra, como al escribir.
pub fn compose(paragraph: Vec<Char>) -> Vec<Char> {
    if paragraph.iter().all(|c| c.ch < '\u{300}') {
        return paragraph;
    }
    let same =
        |a: &Char, b: &Char| a.style == b.style && a.picture.is_none() && b.picture.is_none();
    let runs = paragraph.chunk_by(same);
    runs.flat_map(|run| {
        let (style, picture) = (run[0].style, run[0].picture);
        let chars: Vec<char> = run.iter().map(|c| c.ch).nfc().collect();
        chars.into_iter().map(move |ch| Char { ch, style, picture })
    })
    .collect()
}

/// Documentos con todo lo que se puede guardar, para probar cada formato.
#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::model::color::Color;
    use crate::model::fonts::Family;
    use crate::model::format::Align;
    use crate::model::page::Page;
    use crate::model::stops::{Kind, Leader, Stop, Stops};
    use crate::model::text::{Attribute, Position, Size, Style};

    fn cm(cm: f32) -> Length {
        Length::from_cm(cm)
    }

    pub fn documents() -> Vec<Document> {
        let mut all = vec![Document::default(), letters().into(), mixed()];
        all.extend(lists());
        all
    }

    /// Una tabulación de cada clase.
    fn stops() -> Stops {
        let at = [0.5, 3.0, 7.25, 16.0].map(cm);
        let stops = at.into_iter().zip(Kind::ALL).zip(Leader::ALL);
        Stops::new(stops.map(|((at, kind), leader)| Stop { at, kind, leader }))
    }

    /// Letras y párrafos con todos los formatos.
    fn letters() -> Text {
        let mut text = Text::plain(
            "Título <con> & «símbolos» \"raros\"\n\n  dos  espacios   y\ttab \nrenglón\u{b}partido\n😀 ñ",
            Style::default(),
        );
        for (attribute, from, to) in [
            (Attribute::Bold, (0, 0), (0, 6)),
            (Attribute::Italic, (0, 3), (2, 7)),
            (Attribute::Underline, (2, 1), (4, 3)),
            (Attribute::Strike, (0, 2), (0, 9)),
            (Attribute::Super, (0, 8), (0, 12)),
            (Attribute::Sub, (2, 0), (2, 3)),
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
        let range = Position::new(0, 3)..Position::new(2, 4);
        let new = text.slice(range.clone()).restyled(|s| Style {
            color: Some(Color([0x12, 0xab, 0])),
            highlight: Some(Color([255, 255, 0])),
            ..s
        });
        text.replace(range, &new);
        let formats = [
            Format {
                align: Align::Center,
                spacing: 115,
                ..Format::default()
            },
            Format {
                align: Align::Right,
                before: cm(0.35),
                after: cm(1.234),
                ..Format::default()
            },
            Format {
                align: Align::Justify,
                left: cm(1.25),
                right: cm(0.01),
                first: cm(-0.6),
                ..Format::default()
            },
        ];
        for (i, format) in formats.into_iter().enumerate() {
            text.set_format(i, format);
        }
        text.edit(|i, p| p.format.stops = if i > 1 { stops() } else { p.format.stops });
        text
    }

    /// Listas, estilos y una hoja distinta de la común.
    fn lists() -> Vec<Document> {
        use crate::model::list::{List, Marker, Start};
        use crate::model::page::PAPERS;
        use crate::model::role::Role;
        use crate::model::text::{Char, PAGE_COUNT, PAGE_NUMBER, Paragraph};
        let (one, letter) = (Marker::NUMBERS[0], Marker::NUMBERS[2]);
        let (disc, dash) = (Marker::BULLETS[0], Marker::BULLETS[3]);
        let outline = Marker::Outline;
        let auto = Start::Auto;
        let items = [
            Some((one, 0, auto)),
            Some((letter, 1, auto)),
            Some((dash, 2, auto)),
            Some((letter, 1, auto)),
            Some((one, 0, auto)),
            None,
            Some((disc, 0, auto)),
            Some((one, 0, Start::Continue)),
            Some((one, 0, Start::At(9))),
            Some((one, 0, auto)),
            Some((letter, 0, auto)),
            None,
            Some((letter, 1, auto)),
            Some((one, 0, auto)),
            None,
            Some((outline, 0, auto)),
            Some((outline, 1, auto)),
            Some((outline, 2, auto)),
            Some((outline, 1, auto)),
            None,
        ];
        let mut body = Text::plain(&vec!["x"; items.len()].join("\n"), Style::default());
        body.edit(|i, p| {
            p.format.list = items[i].map(|(marker, level, start)| List {
                marker,
                level,
                start,
            });
            // Con un aspecto propio, que el número comparte.
            if i % 3 == 0 {
                p.chars[0].style.bold = true;
                p.chars[0].style.size = Size::from_points(20.0);
            }
            if i % 5 == 0 {
                p.format.stops = stops();
            }
            if i % 4 == 0 && i > 0 {
                p.format.left = Length::from_cm(0.5);
                p.format.page_break = true;
            }
        });
        let mut titles = Text::plain(&["x"; 9].join("\n"), Style::default());
        titles.edit(|i, p| {
            let role = Role::ALL[i % 7];
            p.format = role.format();
            p.chars[0].style = role.style();
            // Uno con un cambio a mano.
            if i > 6 {
                p.format.align = Align::Right;
                p.chars[0].style.bold = false;
                p.chars[0].style.color = Some(Color([1, 2, 3]));
                p.chars.push(Char::new('y', Style::default()));
            }
        });
        let style = Style {
            italic: true,
            ..Style::default()
        };
        let chars = ['a', ' ', PAGE_NUMBER, '/', PAGE_COUNT].map(|ch| Char::new(ch, style));
        let mut footer = Text::new(vec![Paragraph::new(chars.to_vec(), style); 2]);
        footer.edit(|i, p| p.format.list = (i == 1).then(|| List::new(disc)));
        let mut page = Page::default().with_paper(&PAPERS[1]).turned(true);
        page.left = cm(3.21);
        page.footer.on = true;
        page.footer.min = cm(1.5);
        page.skip_first = true;
        let documents = [
            (body.clone(), Page::default()),
            (titles, Page::default()),
            (body, page),
        ];
        documents
            .into_iter()
            .map(|(body, page)| Document {
                body,
                header: Text::default(),
                footer: if page.footer.on {
                    footer.clone()
                } else {
                    Text::default()
                },
                page,
            })
            .collect()
    }

    /// Tablas, imágenes, un encabezado y otro idioma.
    fn mixed() -> Document {
        use crate::model::editor::{Editor, TableChange};
        use crate::model::page::Part;
        use crate::model::picture::tests::sample;
        use crate::model::spelling::Language;
        let mut e = Editor::new(Text::plain("antes\n", Style::default()));
        let mut page = *e.page();
        page.language = Language::new("fr-FR").unwrap();
        page.header.on = true;
        e.set_page(page, false);
        e.place(Position::new(0, 3), false);
        // Las letras de al lado de la imagen siguen siendo como eran.
        e.set_size(Size::from_points(30.0));
        e.insert_picture(sample(40, 20));
        e.resize_picture(cm(3.0), cm(2.5), false);
        e.place(Position::new(1, 0), false);
        e.page_break();
        e.insert_table(2, 3);
        e.insert("uno");
        e.new_paragraph();
        e.insert_picture(sample(40, 20));
        e.tab(true);
        e.toggle_list(crate::model::list::Marker::NUMBERS[0]);
        e.insert("a");
        e.new_paragraph();
        e.insert("b");
        e.tab(true);
        e.toggle_list(crate::model::list::Marker::NUMBERS[0]);
        e.move_edge(3, 0, 0.123);
        e.change_table(TableChange::RemoveColumns);
        e.change_table(TableChange::Row(true));
        // Otra sin bordes, más angosta, pegada a la anterior y con un título.
        e.place(e.text().end(), false);
        e.insert_table(1, 2);
        e.change_table(TableChange::Borders(false));
        let last = e.cursor().paragraph;
        e.move_edge(last, 1, 0.7);
        e.set_role(crate::model::role::Role::Heading(2));
        e.enter(Part::Header, 0);
        e.insert_table(1, 2);
        e.insert_picture(sample(7, 7));
        e.document()
    }
}
