//! La hoja, el encabezado y el pie.

use super::*;

/// Alto que siempre queda para el texto principal, en puntos.
const LEAST: f32 = 60.0;

/// Lugar para el texto principal, según lo que ocupen el encabezado y el pie.
pub(super) fn body_frame(page: &Page, header: f32, footer: f32) -> Frame {
    let top = page.top.points() + header;
    let bottom = page.bottom.points() + footer;
    Frame {
        page_width: page.width.points(),
        page_height: page.height.points(),
        left: page.left.points(),
        top,
        width: (page.width - page.left - page.right).points(),
        height: (page.height.points() - top - bottom).max(LEAST),
        fields: (0, 0),
    }
}

impl Editor {
    /// El texto principal.
    pub fn body(&self) -> &Text {
        &self.story(Part::Body).text
    }

    /// Todo, para guardarlo.
    pub fn document(&self) -> Document {
        let text = |part| self.story(part).text.clone();
        Document {
            body: text(Part::Body),
            header: text(Part::Header),
            footer: text(Part::Footer),
            page: self.page,
        }
    }

    /// El texto de cualquiera de las partes.
    pub fn text_of(&self, part: Part) -> &Text {
        &self.story(part).text
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    /// En qué parte se está escribiendo.
    pub fn part(&self) -> Part {
        self.part
    }

    pub fn page_count(&self) -> usize {
        self.story(Part::Body).layout.page_count()
    }

    pub fn body_layout(&self) -> &Layout {
        &self.story(Part::Body).layout
    }

    /// Lo que ocupa el encabezado o el pie, contando lo que lo separa del texto.
    fn band_height(&self, part: Part) -> f32 {
        let Some(band) = self.page.band(part).filter(|b| b.on) else {
            return 0.0;
        };
        let content = self.story(part).layout.height() + band.gap.points();
        content.max(band.min.points())
    }

    /// Lugar del encabezado o del pie en una hoja.
    fn band_frame(&self, part: Part, page: usize) -> Frame {
        let whole = &self.page;
        let top = match part {
            Part::Footer => {
                let start = (whole.height - whole.bottom).points() - self.band_height(part);
                start + whole.footer.gap.points()
            }
            _ => whole.top.points(),
        };
        Frame {
            top,
            height: f32::INFINITY,
            fields: (page + 1, self.page_count()),
            ..body_frame(whole, 0.0, 0.0)
        }
    }

    /// Acomoda todo después de un cambio en la hoja, el encabezado o el pie.
    pub(super) fn reflow(&mut self) {
        for part in [Part::Header, Part::Footer] {
            // Dos veces: el lugar del pie depende de su alto.
            for _ in 0..2 {
                let frame = self.band_frame(part, self.band_page);
                let story = self.story_mut(part);
                story.layout.set_frame(&story.text, frame);
            }
        }
        let header = self.band_height(Part::Header);
        let footer = self.band_height(Part::Footer);
        let frame = body_frame(&self.page, header, footer);
        let story = self.story_mut(Part::Body);
        story.layout.set_frame(&story.text, frame);
        self.update_fields();
    }

    /// Pone al día el número de página y el total.
    pub(super) fn update_fields(&mut self) {
        self.band_page = self.band_page.min(self.page_count() - 1);
        for part in [Part::Header, Part::Footer] {
            let frame = self.band_frame(part, self.band_page);
            let story = self.story_mut(part);
            story.layout.set_frame(&story.text, frame);
        }
        self.bands.get_mut().clear();
    }

    /// Si esa hoja muestra el encabezado o el pie.
    fn shows(&self, part: Part, page: usize) -> bool {
        let editing = self.part == part && self.band_page == page;
        self.page.has(part) && (editing || page > 0 || !self.page.skip_first)
    }

    /// El encabezado o el pie de una hoja, si lleva.
    pub fn band(&self, part: Part, page: usize) -> Option<Rc<Layout>> {
        if part == Part::Body || !self.shows(part, page) {
            return None;
        }
        let text = &self.story(part).text;
        let key = if text.has_fields() { page } else { 0 };
        let mut bands = self.bands.borrow_mut();
        let band = bands
            .entry((part, key))
            .or_insert_with(|| Rc::new(Layout::new(text, self.band_frame(part, key))));
        Some(Rc::clone(band))
    }

    /// En qué parte de la hoja cae un punto.
    pub fn part_at(&self, point: Point) -> Part {
        let frame = self.body_layout().frame();
        let half = |part| self.page.band(part).map_or(0.0, |b| b.gap.points() / 2.0);
        if point.y < frame.top - half(Part::Header) && self.shows(Part::Header, point.page) {
            Part::Header
        } else if point.y > frame.top + frame.height + half(Part::Footer)
            && self.shows(Part::Footer, point.page)
        {
            Part::Footer
        } else {
            Part::Body
        }
    }

    /// El lugar del texto de esa parte más cercano a un punto.
    pub fn hit(&self, part: Part, point: Point) -> Position {
        match self.band(part, point.page) {
            Some(band) => band.hit(Point { page: 0, ..point }),
            None => self.story(part).layout.hit(point),
        }
    }

    /// Pasa a escribir en otra parte. El encabezado y el pie, desde esa hoja.
    pub fn enter(&mut self, part: Part, page: usize) {
        if !self.page.has(part) {
            return;
        }
        // Sin mostrarse en la primera, se lo escribe en la segunda, si hay.
        let first = usize::from(self.page.skip_first).min(self.page_count() - 1);
        let page = page.max(first);
        if part == self.part && (part == Part::Body || page == self.band_page) {
            return;
        }
        self.history.seal();
        self.typing = None;
        self.column = None;
        self.part = part;
        if part != Part::Body {
            self.band_page = page;
        }
        self.update_fields();
    }

    /// Cambia la hoja: tamaño, márgenes, encabezado o pie.
    pub fn set_page(&mut self, page: Page, adjusting: bool) {
        let start = Position::default();
        let story = self.story(Part::Body);
        let caret = Some((story.cursor, story.anchor));
        let edit = Edit {
            caret,
            page: Some(page.fitted()),
            ..Edit::new(start..start, Text::default(), adjusting_kind(adjusting))
        };
        self.change_in(Part::Body, edit);
        if !self.page.has(self.part) {
            self.part = Part::Body;
            self.typing = None;
            self.update_fields();
        }
    }

    /// Pone el número de página, con el total si se lo pide: donde está el cursor o, desde el
    /// texto principal, al pie. Devuelve si hizo falta agregarlo.
    pub fn insert_page_number(&mut self, total: bool) -> bool {
        let field = |ch, style| Text::new(vec![Paragraph::new(vec![Char::new(ch, style)], style)]);
        let number = |style| {
            let mut text = field(PAGE_NUMBER, style);
            if total {
                for part in [Text::plain(" de ", style), field(PAGE_COUNT, style)] {
                    let end = text.end();
                    text.replace(end..end, &part);
                }
            }
            text
        };
        if self.part != Part::Body {
            let new = number(self.style()).formatted(self.start_format());
            self.change(Edit::new(self.selection(), new, Kind::Single));
            return true;
        }
        let mut page = self.page;
        page.footer.on = true;
        let footer = &self.story(Part::Footer).text;
        // Si ya hay uno, alcanza con cambiarlo.
        let last = footer.paragraphs().len() - 1;
        let place = footer.paragraphs().iter().position(|p| {
            let mut chars = p.chars.iter().map(|c| c.ch).filter(|c| !is_field(*c));
            p.chars.iter().any(|c| is_field(c.ch)) && chars.all(|c| " de/".contains(c))
        });
        let (range, new, format) = match place {
            Some(i) => {
                let old = &footer.paragraphs()[i];
                let range = Position::new(i, 0)..Position::new(i, old.chars.len());
                (range, number(old.chars[0].style), old.format)
            }
            None if self.page.footer.on && footer.has_fields() => return false,
            None => {
                let centered = Format {
                    align: Align::Center,
                    ..Format::default()
                };
                let new = number(Style::default());
                if footer.is_empty() {
                    let start = Position::default();
                    (start..start, new, centered)
                } else {
                    // Debajo de lo que ya haya.
                    let mut paragraphs = vec![Paragraph {
                        format: footer.paragraphs()[last].format,
                        ..Paragraph::default()
                    }];
                    paragraphs.extend_from_slice(new.paragraphs());
                    let end = footer.end();
                    (end..end, Text::new(paragraphs), centered)
                }
            }
        };
        self.change_in(
            Part::Footer,
            Edit {
                format: Some(format),
                page: Some(page),
                ..Edit::new(range, new, Kind::Single)
            },
        );
        true
    }
}
