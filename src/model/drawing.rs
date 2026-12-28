//! Una hoja como figuras: contornos rellenos e imágenes. Es lo que necesita Windows para
//! imprimirla sin depender de las tipografías ni de los tamaños que tenga la impresora: sale
//! igual que en la pantalla y en el PDF.

use super::color::Color;
use super::editor::Editor;
use super::fonts::{self, SLANT, THICKENING};
use super::layout::{BORDER, Bar, Layout, Piece, Row};
use super::page::Part;
use super::picture::Picture;

/// Un punto de la hoja, desde su esquina de arriba a la izquierda y hacia abajo.
pub type Spot = (f32, f32);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Segment {
    Move(Spot),
    Line(Spot),
    /// Curva de Bézier: los dos puntos que la guían y el final.
    Curve(Spot, Spot, Spot),
    Close,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Mark {
    Shape {
        outline: Vec<Segment>,
        color: Color,
        /// Grosor del contorno, si además lleva uno: así se imita la negrita.
        stroke: f32,
    },
    Picture {
        picture: Picture,
        corner: Spot,
    },
}

/// Medidas en puntos.
#[derive(Clone, PartialEq, Debug)]
pub struct Drawing {
    pub width: f32,
    pub height: f32,
    pub marks: Vec<Mark>,
}

pub fn draw(editor: &Editor, page: usize) -> Drawing {
    let sheet = editor.body_layout().frame();
    let mut result = Drawing {
        width: sheet.page_width,
        height: sheet.page_height,
        marks: Vec::new(),
    };
    result.add_layout(editor.body_layout(), page);
    for part in [Part::Header, Part::Footer] {
        if let Some(band) = editor.band(part, page) {
            result.add_layout(&band, 0);
        }
    }
    result
}

impl Drawing {
    fn add_layout(&mut self, layout: &Layout, page: usize) {
        for (_, line, left, top) in layout.page_lines(page) {
            let baseline = top + line.above;
            self.add_bars(&line.highlights(), left, baseline);
            for piece in line.label.iter().chain(&line.pieces) {
                if let Some(picture) = piece.picture {
                    let corner = (left + piece.x, baseline - picture.height.points());
                    self.marks.push(Mark::Picture { picture, corner });
                }
                self.add_piece(piece, left + piece.x, baseline - piece.rise);
            }
            self.add_bars(&line.strokes(), left, baseline);
        }
        let frame = layout.frame();
        for row in layout.page_rows(page).filter(|r| r.borders) {
            self.add_borders(row, (frame.left, frame.top));
        }
    }

    fn add_box(&mut self, (left, top): Spot, (right, bottom): Spot, color: Color) {
        let outline = vec![
            Segment::Move((left, top)),
            Segment::Line((right, top)),
            Segment::Line((right, bottom)),
            Segment::Line((left, bottom)),
            Segment::Close,
        ];
        self.marks.push(Mark::Shape {
            outline,
            color,
            stroke: 0.0,
        });
    }

    fn add_bars(&mut self, bars: &[Bar], left: f32, baseline: f32) {
        for bar in bars {
            let top = baseline + bar.top;
            let end = (left + bar.to, top + bar.height);
            self.add_box((left + bar.from, top), end, bar.color);
        }
    }

    fn add_borders(&mut self, row: &Row, (left, top): Spot) {
        let half = BORDER / 2.0;
        let (above, below) = (top + row.top, top + row.bottom);
        let first = left + row.edges[0];
        let last = left + row.edges[row.edges.len() - 1];
        for edge in &row.edges {
            let x = left + edge;
            self.add_box((x - half, above), (x + half, below), Color::BLACK);
        }
        for y in [above, below] {
            let (start, end) = ((first - half, y - half), (last + half, y + half));
            self.add_box(start, end, Color::BLACK);
        }
    }

    fn add_piece(&mut self, piece: &Piece, left: f32, baseline: f32) {
        let face = fonts::face(piece.style);
        let Some(parsed) = face.parsed().filter(|_| !piece.glyphs.is_empty()) else {
            return;
        };
        let size = piece.style.points();
        let mut pen = Pen {
            origin: (left, baseline),
            scale: size / f32::from(parsed.units_per_em()),
            slant: if face.fake_italic { SLANT } else { 0.0 },
            last: (0.0, 0.0),
            outline: Vec::new(),
        };
        let mut x = left;
        for glyph in &piece.glyphs {
            if glyph.id != 0 {
                let (dx, dy) = glyph.shift;
                pen.origin = (x + dx * size, baseline - dy * size);
                parsed.outline_glyph(ttf_parser::GlyphId(glyph.id), &mut pen);
            }
            x += glyph.advance * size;
        }
        if !pen.outline.is_empty() {
            self.marks.push(Mark::Shape {
                outline: pen.outline,
                color: piece.style.color.unwrap_or(Color::BLACK),
                stroke: if face.fake_bold {
                    THICKENING * size
                } else {
                    0.0
                },
            });
        }
    }
}

/// Pasa el contorno de una letra a puntos de la hoja.
struct Pen {
    /// Dónde va el origen de la letra.
    origin: Spot,
    scale: f32,
    slant: f32,
    /// Último punto, en las unidades de la tipografía.
    last: Spot,
    outline: Vec<Segment>,
}

impl Pen {
    fn place(&self, (x, y): Spot) -> Spot {
        let x = (x + y * self.slant) * self.scale;
        (self.origin.0 + x, self.origin.1 - y * self.scale)
    }
}

impl ttf_parser::OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.last = (x, y);
        self.outline.push(Segment::Move(self.place((x, y))));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.last = (x, y);
        self.outline.push(Segment::Line(self.place((x, y))));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        // La misma curva, con dos guías en lugar de una.
        let near = |a: f32, b: f32| a + (b - a) * 2.0 / 3.0;
        let (x0, y0) = self.last;
        self.curve_to(near(x0, x1), near(y0, y1), near(x, x1), near(y, y1), x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.last = (x, y);
        let (a, b) = (self.place((x1, y1)), self.place((x2, y2)));
        self.outline.push(Segment::Curve(a, b, self.place((x, y))));
    }

    fn close(&mut self) {
        self.outline.push(Segment::Close);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::color::Color;
    use crate::model::import::tests::documents;
    use crate::model::page::Document;

    fn spots(outline: &[Segment]) -> impl Iterator<Item = Spot> {
        outline.iter().flat_map(|s| match *s {
            Segment::Move(a) | Segment::Line(a) => vec![a],
            Segment::Curve(a, b, c) => vec![a, b, c],
            Segment::Close => vec![],
        })
    }

    #[test]
    fn todo_cae_dentro_de_la_hoja() {
        for document in documents() {
            let editor = Editor::new(document);
            for page in 0..editor.page_count() {
                let drawing = draw(&editor, page);
                for mark in &drawing.marks {
                    let inside = |(x, y): Spot| {
                        (0.0..=drawing.width).contains(&x) && (0.0..=drawing.height).contains(&y)
                    };
                    match mark {
                        Mark::Shape { outline, .. } => {
                            assert!(matches!(outline[0], Segment::Move(_)));
                            assert!(spots(outline).all(inside), "{mark:?}");
                        }
                        Mark::Picture { corner, .. } => assert!(inside(*corner)),
                    }
                }
            }
        }
    }

    #[test]
    fn una_letra() {
        let mut editor = Editor::new(Document::default());
        editor.set_color(Some(Color([9, 8, 7])), false);
        editor.insert("l");
        let drawing = draw(&editor, 0);
        let [Mark::Shape { outline, color, .. }] = &drawing.marks[..] else {
            panic!("{:?}", drawing.marks);
        };
        assert_eq!(*color, Color([9, 8, 7]));
        // Una «l» de 12 puntos, apoyada en el primer renglón, a 2 cm de la esquina.
        let (left, top) =
            spots(outline).fold((f32::MAX, f32::MAX), |(x, y), s| (x.min(s.0), y.min(s.1)));
        let bottom = spots(outline).map(|s| s.1).fold(0.0, f32::max);
        assert!((56.0..58.5).contains(&left), "{left}");
        assert!((7.5..9.0).contains(&(bottom - top)), "{top} {bottom}");
    }
}
