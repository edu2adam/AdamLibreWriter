//! Leer el HTML que dejó otro programa en el portapapeles.

use super::css::{Declarations, Sheet, color, families, font_size, length};
use crate::model::color::Color;
use crate::model::fonts::{Family, first_known};
use crate::model::format::{Align, Format, Length, SPACING};
use crate::model::import::{bullet_like, compose, settle};
use crate::model::list::{Bullet, Digits, LEVELS, List, Marker, Start};
use crate::model::pasting::Pasted;
use crate::model::picture::Picture;
use crate::model::role::Role;
use crate::model::stops::{Kind, Leader, Stop, Stops};
use crate::model::table::{Cell, MAX_COLUMNS};
use crate::model::text::{Char, LINE_BREAK, Paragraph, Script, Size, Style, Text, clean};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use scraper::{ElementRef, Html, Node, Selector};
use std::collections::HashMap;
use std::path::PathBuf;

/// Quién lo escribió: cada uno tiene sus costumbres.
#[derive(Clone, Copy, PartialEq)]
enum Source {
    /// Word, Excel y Outlook, y también este programa.
    Office,
    LibreOffice,
    GoogleDocs,
    Web,
}

impl Source {
    fn of(html: &str) -> Self {
        let start = html.get(..20_000).unwrap_or(html);
        if html.contains("urn:schemas-microsoft-com:office") || start.contains(crate::APP_NAME) {
            Self::Office
        } else if start.contains("content=\"LibreOffice") || start.contains("content=\"OpenOffice")
        {
            Self::LibreOffice
        } else if html.contains("docs-internal-guid") {
            Self::GoogleDocs
        } else {
            Self::Web
        }
    }
}

/// Qué pasa con los espacios.
#[derive(Clone, Copy, PartialEq)]
enum White {
    /// Varios seguidos son uno.
    Collapse,
    /// Quedan como están.
    Keep,
}

/// La lista en la que se está.
#[derive(Clone, Copy)]
struct OpenList {
    ordered: bool,
    /// La marca de sus lugares, si la dice.
    marker: Option<Marker>,
    /// Ninguna.
    hidden: bool,
    level: u8,
}

/// Lo que heredan los elementos de adentro.
#[derive(Clone, Copy)]
struct Look {
    style: Style,
    format: Format,
    white: White,
    list: Option<OpenList>,
}

struct Reader {
    source: Source,
    sheet: Sheet,
    /// Ancho del texto, para las medidas en porcentaje.
    width: Length,
    paragraphs: Vec<Paragraph>,
    /// Lo que se lleva leído del párrafo.
    chars: Vec<Char>,
    /// Ya tiene algo, aunque sea un renglón vacío.
    started: bool,
    /// Lo último es un espacio que, al final de un párrafo, no se ve. `true` si además hubo un
    /// fin de renglón del archivo, que no es parte de lo copiado.
    loose: Option<bool>,
    /// Lo primero fue un espacio.
    lead: bool,
    /// La marca que espera a su párrafo.
    item: Option<List>,
    /// El próximo párrafo va en una hoja nueva.
    page_break: bool,
    /// Hubo algún párrafo entero, y no solo un pedazo.
    blocks: bool,
    cell: Option<Cell>,
    tables: HashMap<u32, Vec<Option<Length>>>,
    missing: usize,
    depth: usize,
}

/// Más adentro que esto no se lee: es una página rota o maliciosa.
const DEEPEST: usize = 250;

/// Entiende lo que dejó otro programa. `base` es el aspecto de lo que no diga cómo es, y `width`
/// el ancho del texto en el documento. `None` si no tiene nada para pegar.
pub fn read(html: &str, base: Style, width: Length) -> Option<Pasted> {
    // En Windows empieza con unos renglones que dicen dónde está cada parte.
    let html = &html[html.find('<')?..];
    let html = html.trim_end_matches('\0');
    let parsed = Html::parse_document(html);
    let mut sheet = Sheet::default();
    let styles = Selector::parse("style").ok()?;
    for style in parsed.select(&styles) {
        sheet.add(&style.text().collect::<String>());
    }
    let mut reader = Reader {
        source: Source::of(html),
        sheet,
        width,
        paragraphs: Vec::new(),
        chars: Vec::new(),
        started: false,
        loose: None,
        lead: false,
        item: None,
        page_break: false,
        blocks: false,
        cell: None,
        tables: HashMap::new(),
        missing: 0,
        depth: 0,
    };
    let look = Look {
        style: Style {
            size: base.size,
            family: base.family,
            ..Style::default()
        },
        format: Format::default(),
        white: White::Collapse,
        list: None,
    };
    reader.children(parsed.root_element(), look);
    let mut paragraphs = std::mem::take(&mut reader.paragraphs);
    if reader.source == Source::Web {
        collapse_margins(&mut paragraphs);
    }
    let missing = reader.missing;
    if paragraphs.iter().all(|p| p.chars.is_empty()) {
        return None;
    }
    let ends_in_table = paragraphs.last().is_some_and(|p| p.format.cell.is_some());
    let mut text = settle(paragraphs, &reader.tables, width.cm());
    if ends_in_table {
        // Al pegar se agrega el párrafo que haga falta.
        let mut paragraphs = text.paragraphs().to_vec();
        paragraphs.pop();
        text = Text::new(paragraphs);
    }
    Some(Pasted {
        inline: !reader.blocks && text.paragraphs().len() == 1,
        text,
        missing,
    })
}

/// En las páginas web, el espacio entre dos párrafos es el mayor de los dos, y no la suma.
fn collapse_margins(paragraphs: &mut [Paragraph]) {
    let mut previous = None;
    for paragraph in paragraphs {
        let format = &mut paragraph.format;
        format.before = match previous {
            Some(after) => (format.before - after).max(Length::ZERO),
            // Arriba de todo no separa de nada.
            None => Length::ZERO,
        };
        previous = Some(format.after);
    }
}

/// Los elementos que empiezan y terminan un párrafo.
fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "li"
            | "ul"
            | "ol"
            | "dl"
            | "dt"
            | "dd"
            | "blockquote"
            | "pre"
            | "address"
            | "article"
            | "aside"
            | "section"
            | "header"
            | "footer"
            | "main"
            | "nav"
            | "figure"
            | "figcaption"
            | "form"
            | "fieldset"
            | "center"
            | "details"
            | "summary"
            | "hr"
            | "caption"
            | "body"
            | "html"
    )
}

/// Lo que no es parte del texto.
fn is_ignored(name: &str) -> bool {
    matches!(
        name,
        "head"
            | "style"
            | "script"
            | "title"
            | "template"
            | "noscript"
            | "iframe"
            | "object"
            | "svg"
            | "video"
            | "audio"
            | "canvas"
            | "select"
            | "input"
            | "textarea"
            | "button"
    )
}

impl Reader {
    fn children(&mut self, element: ElementRef, look: Look) {
        if self.depth >= DEEPEST {
            return;
        }
        self.depth += 1;
        for node in element.children() {
            match node.value() {
                Node::Text(text) => self.text(text, &look),
                Node::Element(_) => {
                    if let Some(element) = ElementRef::wrap(node) {
                        self.element(element, look);
                    }
                }
                _ => {}
            }
        }
        self.depth -= 1;
    }

    fn element(&mut self, element: ElementRef, look: Look) {
        let name = element.value().name();
        if is_ignored(name) {
            return;
        }
        let css = self.sheet.declarations(element);
        let hidden = css.is("display", "none")
            || css.is("visibility", "hidden")
            || css.is("mso-hide", "all")
            || css.is("mso-element", "comment-list")
            || css.is("mso-element", "comment");
        if hidden {
            return;
        }
        if css.is("mso-list", "ignore") {
            // El número o la viñeta que Word deja escritos.
            return self.word_label(&element.text().collect::<String>());
        }
        if let Some(count) = css.get("mso-tab-count") {
            let count = count.split_whitespace().next();
            let count: usize = count.and_then(|n| n.parse().ok()).unwrap_or(1);
            for _ in 0..count.min(20) {
                self.push('\t', &look);
            }
            return;
        }
        match name {
            "br" => return self.line_break(element, &css, &look),
            "img" => return self.picture(element, &css, &look),
            "table" => {
                let look = self.inherit(element, &css, look, true);
                return self.table(element, &css, look);
            }
            _ => {}
        }
        let block = is_block(name) && !css.is("display", "inline") || css.is("display", "block");
        let own = self.inherit(element, &css, look, block);
        if !block {
            return self.children(element, own);
        }
        // Que toda la página sea un elemento no dice nada de lo copiado.
        if !matches!(name, "html" | "body") {
            self.blocks = true;
            self.flush(&look);
        }
        self.page_break |= starts_page(&css);
        match name {
            "ul" | "ol" => {
                let list = open_list(element, &css, look.list);
                // Dentro de una lista los niveles los da ella.
                let own = Look {
                    list: Some(list),
                    ..own
                };
                self.list(element, own, list);
            }
            _ => self.children(element, own),
        }
        self.flush(&own);
    }

    // --- Letras ----------------------------------------------------------------------------

    fn push(&mut self, ch: char, look: &Look) {
        self.loose = None;
        self.chars.push(Char::new(ch, look.style));
        self.started = true;
    }

    fn text(&mut self, text: &str, look: &Look) {
        if look.white == White::Keep {
            for ch in text.replace("\r\n", "\n").chars().filter_map(clean) {
                // Los que Word y las páginas ponen para que no se junten son espacios comunes.
                self.push(if ch == '\u{a0}' { ' ' } else { ch }, look);
            }
            return;
        }
        let is_white = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}');
        let mut rest = text;
        while let Some(first) = rest.chars().next() {
            let end = rest.find(|c| is_white(c) != is_white(first));
            let (run, after) = rest.split_at(end.unwrap_or(rest.len()));
            rest = after;
            if !is_white(first) {
                for ch in run.chars().filter_map(clean) {
                    let common = ch == '\u{a0}' && self.source == Source::Web;
                    self.push(if common { ' ' } else { ch }, look);
                }
                continue;
            }
            // LibreOffice deja las tabulaciones tal cual, y usa otras para acomodar el archivo:
            // esas vienen después de un fin de renglón.
            let tabs = run.matches('\t').count();
            if tabs > 0 && self.source == Source::LibreOffice && !run.contains('\n') {
                (0..tabs).for_each(|_| self.push('\t', look));
                continue;
            }
            let last = self.chars.last().map(|c| c.ch);
            let newline = run.contains('\n');
            if !matches!(last, None | Some(' ' | '\t' | LINE_BREAK)) {
                self.push(' ', look);
                self.loose = Some(newline);
            } else if last.is_none() && !newline {
                self.lead = true;
            }
        }
    }

    fn line_break(&mut self, element: ElementRef, css: &Declarations, look: &Look) {
        if starts_page(css) {
            self.flush(look);
            self.page_break = true;
        } else if element.attr("class") != Some("Apple-interchange-newline") {
            // Los espacios de antes no se ven.
            if self.loose.is_some() {
                self.chars.pop();
            }
            self.push(LINE_BREAK, look);
        }
    }

    fn picture(&mut self, element: ElementRef, css: &Declarations, look: &Look) {
        let source = element.attr("src").unwrap_or_default();
        let picture = load(source).and_then(|data| Picture::new(data).ok());
        let Some(picture) = picture else {
            self.missing += 1;
            return;
        };
        let side = |name: &str| {
            let css = css.get(name).and_then(|v| length(v, 12.0));
            css.or_else(|| length(&format!("{}px", element.attr(name)?), 12.0))
                .filter(|l| *l > Length::ZERO)
        };
        let ratio = picture.height.cm() / picture.width.cm();
        let (width, height) = match (side("width"), side("height")) {
            (Some(width), Some(height)) => (width, height),
            (Some(width), None) => (width, Length::from_cm(width.cm() * ratio)),
            (None, Some(height)) => (Length::from_cm(height.cm() / ratio), height),
            (None, None) => (picture.width, picture.height),
        };
        let picture = picture.sized(width, height);
        let room = Length::from_cm(1000.0);
        let picture = picture.within(self.width, room);
        self.chars.push(Char::picture(picture, look.style));
        (self.started, self.loose) = (true, None);
    }

    // --- Párrafos --------------------------------------------------------------------------

    /// Termina el párrafo que se estaba leyendo, si había alguno.
    fn flush(&mut self, look: &Look) {
        if !std::mem::take(&mut self.started) {
            return;
        }
        let mut chars = std::mem::take(&mut self.chars);
        // De un pedazo de un renglón, los espacios de las puntas son parte de lo copiado.
        let inline = !self.blocks && self.paragraphs.is_empty();
        if self.loose.take().is_some_and(|newline| newline || !inline) {
            chars.pop();
        }
        if std::mem::take(&mut self.lead) && inline && !chars.is_empty() {
            chars.insert(0, Char::new(' ', chars[0].style));
        }
        // Un salto al final no agrega nada; solo, es un renglón vacío.
        chars.pop_if(|c| c.ch == LINE_BREAK);
        if chars.is_empty() && self.paragraphs.is_empty() && self.item.is_none() {
            return;
        }
        if chars.iter().all(|c| matches!(c.ch, ' ' | '\u{a0}')) {
            chars.clear();
        }
        self.add(chars, look);
    }

    fn add(&mut self, chars: Vec<Char>, look: &Look) {
        let mut format = look.format;
        let page_break = std::mem::take(&mut self.page_break);
        format.page_break = page_break && self.cell.is_none();
        format.cell = self.cell;
        if let Some(list) = self.item.take() {
            let zero = Length::ZERO;
            if look.list.is_none() {
                // Las de Word traen las sangrías puestas.
                let near = |a: Length| if a.cm().abs() < 0.05 { zero } else { a };
                format.left = near(format.left - list.left());
                format.first = near(format.first + list.hang());
            } else {
                (format.left, format.first) = (zero, zero);
            }
            format.list = Some(list);
        } else if let Some(open) = look.list {
            // Más texto del mismo lugar, sin marca.
            let list = List {
                level: open.level,
                ..List::new(Marker::BULLETS[0])
            };
            (format.left, format.first) = (list.left(), Length::ZERO);
        }
        self.paragraphs.push(Paragraph {
            chars: compose(chars),
            mark: look.style,
            format,
        });
    }

    // --- Listas ----------------------------------------------------------------------------

    fn list(&mut self, element: ElementRef, look: Look, list: OpenList) {
        let number = |e: &ElementRef, name| e.attr(name).and_then(|n| n.parse::<u16>().ok());
        let mut start = Some(number(&element, "start").unwrap_or(1));
        if self.depth >= DEEPEST {
            return;
        }
        self.depth += 1;
        for child in element.child_elements() {
            if child.value().name() != "li" {
                self.element(child, look);
                continue;
            }
            let css = self.sheet.declarations(child);
            if css.is("display", "none") {
                continue;
            }
            self.page_break |= starts_page(&css);
            let own = self.inherit(child, &css, look, true);
            let style = css.get("list-style-type").or(css.get("list-style"));
            let hidden = list.hidden || style.is_some_and(|s| s.contains("none"));
            let marker = style.and_then(marker_named).or(list.marker);
            let marker = marker.unwrap_or(match (list.ordered, list.level % 3) {
                (true, _) => Marker::NUMBERS[0],
                (false, 0) => Marker::Bullet(Bullet::Disc),
                (false, 1) => Marker::Bullet(Bullet::Circle),
                (false, _) => Marker::Bullet(Bullet::Square),
            });
            let first = number(&child, "value").or(start.take());
            self.item = (!hidden).then(|| List {
                marker,
                level: list.level,
                start: first.map_or(Start::Auto, Start::At),
            });
            self.children(child, own);
            self.flush(&own);
            if self.item.is_some() {
                self.add(Vec::new(), &own);
            }
        }
        self.depth -= 1;
    }

    /// La marca que Word dejó escrita al principio de un párrafo.
    fn word_label(&mut self, label: &str) {
        let label = label.trim_matches(|c: char| c.is_whitespace() || c == '\u{a0}');
        let Some(list) = &mut self.item else {
            return;
        };
        if label.is_empty() {
            self.item = None;
            return;
        }
        let core = label.trim_matches(['.', ')', '(', '-', ' ']);
        let known = match list.marker {
            Marker::Number { digits, .. } => Some(digits),
            _ => None,
        };
        let all = [
            Digits::Arabic,
            Digits::Lower,
            Digits::Upper,
            Digits::LowerRoman,
            Digits::UpperRoman,
        ];
        let found = known.into_iter().chain(all).find_map(|digits| {
            let number = (1..=999).find(|n| digits.write(*n) == core)?;
            Some((digits, number))
        });
        if core.contains('.') && core.split('.').all(|p| p.parse::<u16>().is_ok()) {
            list.marker = Marker::Outline;
            let last = core.rsplit('.').next().and_then(|n| n.parse().ok());
            list.start = last.map_or(Start::Auto, Start::At);
        } else if label != "o"
            && !matches!(label, "§" | "v" | "q" | "Ø" | "ü")
            && let Some((digits, number)) = found
        {
            list.marker = Marker::Number {
                digits,
                paren: label.ends_with(')'),
            };
            list.start = Start::At(number as u16);
        } else {
            // «§» es el cuadrado de Wingdings.
            let bullet = if label == "§" {
                Bullet::Square
            } else {
                bullet_like(label).0
            };
            list.marker = Marker::Bullet(bullet);
            list.start = Start::Auto;
        }
    }

    // --- Tablas ----------------------------------------------------------------------------

    fn table(&mut self, element: ElementRef, css: &Declarations, look: Look) {
        self.flush(&look);
        self.blocks = true;
        let (mut rows, mut columns, mut caption) = (Vec::new(), Vec::new(), None);
        for child in element.child_elements() {
            match child.value().name() {
                "tr" => rows.push(child),
                "tbody" | "thead" | "tfoot" => {
                    let inside = child.child_elements();
                    rows.extend(inside.filter(|e| e.value().name() == "tr"));
                }
                "col" => columns.push(child),
                "colgroup" => {
                    let inside = child.child_elements();
                    columns.extend(inside.filter(|e| e.value().name() == "col"));
                }
                "caption" => caption = Some(child),
                _ => {}
            }
        }
        if let Some(caption) = caption {
            self.element(caption, look);
        }
        rows.truncate(usize::from(u16::MAX));
        // Las celdas unidas se separan: el contenido queda en la primera.
        let mut grid: Vec<HashMap<usize, ElementRef>> = Vec::new();
        let (mut busy, mut count): (Vec<u16>, usize) = (Vec::new(), 0);
        for row in &rows {
            let mut own = HashMap::new();
            let mut column = 0;
            let mut next: Vec<u16> = busy.iter().map(|n| n.saturating_sub(1)).collect();
            let cells = row.child_elements();
            for cell in cells.filter(|e| matches!(e.value().name(), "td" | "th")) {
                while busy.get(column).is_some_and(|n| *n > 0) {
                    column += 1;
                }
                let span = |name| {
                    let span = cell.attr(name).and_then(|n| n.trim().parse::<u16>().ok());
                    span.unwrap_or(1).clamp(1, 1000)
                };
                own.insert(column, cell);
                let end = column + usize::from(span("colspan"));
                if next.len() < end {
                    next.resize(end, 0);
                }
                next[column..end].fill(span("rowspan") - 1);
                column = end;
            }
            count = count
                .max(column)
                .max(busy.iter().filter(|n| **n > 0).count());
            busy = next;
            grid.push(own);
        }
        let cells = grid.iter().map(HashMap::len).sum::<usize>();
        if self.cell.is_some() || count > MAX_COLUMNS || cells <= 1 {
            // Una tabla adentro de otra, o que solo sirve para acomodar: quedan sus párrafos.
            for row in &grid {
                let mut row: Vec<_> = row.iter().collect();
                row.sort_by_key(|(column, _)| **column);
                for (_, cell) in row {
                    self.cell_content(*cell, look);
                }
            }
            return;
        }
        let borders = element.attr("border").is_some_and(|b| b != "0")
            || has_border(css)
            || grid
                .iter()
                .flat_map(HashMap::values)
                .any(|cell| has_border(&self.sheet.declarations(*cell)));
        let id = self.tables.len() as u32 + 1;
        self.tables.insert(id, self.widths(&columns, &grid, count));
        for (r, row) in grid.iter().enumerate() {
            for column in 0..count {
                self.cell = Some(Cell {
                    table: id,
                    row: r as u16,
                    column: column as u16,
                    columns: count as u16,
                    share: 0,
                    borders,
                });
                let before = self.paragraphs.len();
                if let Some(cell) = row.get(&column) {
                    self.cell_content(*cell, look);
                }
                if self.paragraphs.len() == before {
                    self.add(Vec::new(), &look);
                }
            }
        }
        self.cell = None;
    }

    fn cell_content(&mut self, cell: ElementRef, look: Look) {
        let css = self.sheet.declarations(cell);
        if css.is("display", "none") {
            return;
        }
        let mut own = self.inherit(cell, &css, look, true);
        if cell.value().name() == "th" {
            own.style.bold = css.get("font-weight").is_none() || own.style.bold;
            if css.get("text-align").is_none() && cell.attr("align").is_none() {
                own.format.align = Align::Center;
            }
        }
        self.flush(&look);
        self.children(cell, own);
        self.flush(&own);
    }

    /// Lo que dice que mide cada columna.
    fn widths(
        &self,
        columns: &[ElementRef],
        grid: &[HashMap<usize, ElementRef>],
        count: usize,
    ) -> Vec<Option<Length>> {
        let width = |e: &ElementRef| {
            let css = self.sheet.declarations(*e);
            let text = css.get("width").or(e.attr("width"))?;
            if let Some(percent) = text.strip_suffix('%') {
                let part = percent.trim().parse::<f32>().ok()? / 100.0;
                return Some(Length::from_cm(self.width.cm() * part));
            }
            length(text, 12.0).or_else(|| length(&format!("{text}px"), 12.0))
        };
        let mut result: Vec<Option<Length>> = Vec::new();
        for column in columns {
            let span = column.attr("span").and_then(|n| n.parse::<usize>().ok());
            let own = width(column);
            result.extend((0..span.unwrap_or(1).min(count)).map(|_| own));
        }
        result.resize(count, None);
        for (i, known) in result.iter_mut().enumerate().filter(|(_, w)| w.is_none()) {
            let cells = grid.iter().filter_map(|row| row.get(&i));
            let mut single = cells.filter(|c| c.attr("colspan").is_none_or(|n| n == "1"));
            *known = single.find_map(width);
        }
        for width in &mut result {
            *width = width.filter(|w| *w > Length::ZERO);
        }
        result
    }

    // --- Aspecto ---------------------------------------------------------------------------

    /// Cómo es lo que está adentro de un elemento.
    fn inherit(
        &mut self,
        element: ElementRef,
        css: &Declarations,
        mut look: Look,
        block: bool,
    ) -> Look {
        let name = element.value().name();
        let role = match (name, element.attr("class").unwrap_or_default()) {
            (_, "MsoTitle" | "title") => Some(Role::Title),
            (_, "MsoSubtitle" | "subtitle") => Some(Role::Subtitle),
            ("h1", _) => Some(Role::Heading(1)),
            ("h2", _) => Some(Role::Heading(2)),
            ("h3", _) => Some(Role::Heading(3)),
            ("h4" | "h5" | "h6", _) => Some(Role::Heading(Role::HEADINGS)),
            _ => None,
        };
        if let Some(role) = role.filter(|_| block) {
            look.style = role.style();
            look.format.role = role;
        }
        self.inherit_letters(element, css, &mut look, block);
        if block {
            self.inherit_paragraph(element, css, &mut look, role);
        }
        let keeps = css
            .get("white-space")
            .map(|w| w.starts_with("pre") || w.starts_with("break-spaces"));
        let spaces =
            css.is("mso-spacerun", "yes") || element.attr("class") == Some("Apple-converted-space");
        look.white = match keeps {
            _ if spaces || name == "pre" && keeps != Some(false) => White::Keep,
            Some(true) => White::Keep,
            Some(false) => White::Collapse,
            None => look.white,
        };
        look
    }

    fn inherit_letters(
        &self,
        element: ElementRef,
        css: &Declarations,
        look: &mut Look,
        block: bool,
    ) {
        let parent = look.style;
        let style = &mut look.style;
        let name = element.value().name();
        match name {
            "b" | "strong" => style.bold = true,
            "i" | "em" | "cite" | "dfn" | "var" => style.italic = true,
            "u" | "ins" => style.underline = true,
            "s" | "strike" | "del" => style.strike = true,
            "sup" => style.script = Script::Super,
            "sub" => style.script = Script::Sub,
            "mark" => style.highlight = Some(Color([255, 255, 0])),
            "pre" | "code" | "tt" | "kbd" | "samp" => style.family = Family::new("Courier New"),
            "font" => {
                if let Some(face) = element.attr("face") {
                    style.family = self.family(face).unwrap_or(style.family);
                }
                if let Some(ink) = element.attr("color").and_then(color).flatten() {
                    style.color = Some(ink);
                }
                let sizes = [7.5, 10.0, 12.0, 13.5, 18.0, 24.0, 36.0];
                let size = element.attr("size").and_then(|s| s.parse::<usize>().ok());
                if let Some(size) = size.and_then(|s| sizes.get(s.checked_sub(1)?)) {
                    style.size = Size::from_points(*size);
                }
            }
            _ => {}
        }
        if let Some(weight) = css.get("font-weight") {
            style.bold = match weight.parse::<u32>() {
                Ok(weight) => weight >= 600,
                Err(_) if weight.starts_with("bold") => true,
                Err(_) if weight == "normal" || weight == "lighter" => false,
                Err(_) => style.bold,
            };
        }
        match css.get("font-style") {
            Some("italic" | "oblique") => style.italic = true,
            Some("normal") => style.italic = false,
            _ => {}
        }
        for property in ["text-decoration", "text-decoration-line"] {
            let Some(value) = css.get(property) else {
                continue;
            };
            style.underline |= value.contains("underline");
            style.strike |= value.contains("line-through");
            if value.contains("none") && matches!(name, "u" | "ins" | "s" | "strike" | "del") {
                (style.underline, style.strike) = (parent.underline, parent.strike);
            }
        }
        match css.get("vertical-align") {
            Some("super") => style.script = Script::Super,
            Some("sub") => style.script = Script::Sub,
            Some("baseline") if !block => style.script = Script::Normal,
            _ => {}
        }
        // Las chiquitas ya se achican solas.
        let raised = style.script != Script::Normal && parent.script == Script::Normal;
        if let Some(size) = css.get("font-size")
            && let Some(size) = font_size(size, parent.size.points())
            && !(raised && matches!(name, "sup" | "sub"))
        {
            style.size = Size::from_points(size);
        }
        if let Some(names) = css.get("font-family") {
            style.family = self.family(names).unwrap_or(style.family);
        }
        if !block && let Some(Some(back)) = css.get("background-color").and_then(color) {
            style.highlight = (!is_paper(back)).then_some(back);
        }
        if let Some(Some(ink)) = css.get("color").and_then(color) {
            style.color = Some(ink);
        }
        // Lo negro es lo automático. Lo claro venía de un fondo oscuro, y en la hoja no se vería.
        let unseen = |ink: Color| ink == Color::BLACK || is_light(ink) && style.highlight.is_none();
        style.color = style.color.filter(|ink| !unseen(*ink));
    }

    /// La primera que esté instalada o, de un procesador de texto, la que pide.
    fn family(&self, names: &str) -> Option<Family> {
        const GENERIC: [&str; 9] = [
            "serif",
            "sans-serif",
            "monospace",
            "cursive",
            "fantasy",
            "system-ui",
            "inherit",
            "initial",
            "-apple-system",
        ];
        let named = families(names).filter(|n| !n.is_empty() && !GENERIC.contains(n));
        let mut named = named.map(Family::new);
        if self.source == Source::Web {
            first_known(&named.collect::<Vec<_>>())
        } else {
            named.next()
        }
    }

    fn inherit_paragraph(
        &mut self,
        element: ElementRef,
        css: &Declarations,
        look: &mut Look,
        role: Option<Role>,
    ) {
        let name = element.value().name();
        let font = look.style.size.points();
        let format = &mut look.format;
        let align = css.get("text-align").or(element.attr("align"));
        let align = align.or((name == "center").then_some("center"));
        format.align = match align.map(str::to_lowercase).as_deref() {
            Some("center" | "-webkit-center") => Align::Center,
            Some("right" | "end" | "-webkit-right") => Align::Right,
            Some("justify") => Align::Justify,
            Some("left" | "start" | "-webkit-left") => Align::Left,
            _ => format.align,
        };
        // El espacio y las sangrías de una celda, o de toda la página, no son de los párrafos.
        let outer = matches!(
            name,
            "html" | "body" | "table" | "td" | "th" | "ul" | "ol" | "li"
        );
        let side = |name: &str| {
            let value = css.get(name).filter(|_| !outer)?;
            length(value, font)
        };
        let common = match (role, self.source) {
            (Some(role), Source::Web | Source::GoogleDocs) => {
                let format = role.format();
                (format.before, format.after)
            }
            (None, Source::Web) if matches!(name, "p" | "blockquote" | "pre") => {
                let line = length("1em", font).unwrap_or_default();
                (line, line)
            }
            _ => (Length::ZERO, Length::ZERO),
        };
        let positive = |l: Length| l.max(Length::ZERO);
        format.before = positive(side("margin-top").unwrap_or(common.0));
        format.after = positive(side("margin-bottom").unwrap_or(common.1));
        let quote = (name == "blockquote").then(|| Length::from_cm(1.0));
        let left = side("margin-left").or(quote).unwrap_or_default();
        let right = side("margin-right").unwrap_or_default();
        format.left = format.left + left;
        format.right = format.right + right;
        if let Some(first) = side("text-indent") {
            format.first = first;
        }
        // En sus tablas, lo que LibreOffice no dice no es lo del resto del texto.
        let bare = self.source == Source::LibreOffice
            && self.cell.is_some()
            && element.attr("style").is_none();
        if bare {
            (format.before, format.after, format.spacing) = (Length::ZERO, Length::ZERO, 100);
            return;
        }
        let spacing = css.get("line-height").and_then(|height| {
            let percent = |v: &str| v.trim().trim_end_matches('%').parse::<f32>().ok();
            match self.source {
                // Allá, 1,15 se escribe 1.38.
                Source::GoogleDocs => percent(height).map(|n| n / 1.2 * 100.0),
                // Las páginas usan otra medida, y suelen separar de más.
                Source::Web => None,
                _ if height == "normal" => Some(100.0),
                _ => height.ends_with('%').then(|| percent(height)).flatten(),
            }
        });
        if let Some(spacing) = spacing {
            let near = spacing.round() as u16;
            format.spacing = near.clamp(*SPACING.start(), *SPACING.end());
        }
        if let Some(stops) = css.get("tab-stops") {
            format.stops = word_stops(stops);
        }
        if let Some(list) = css.get("mso-list") {
            self.word_list(list);
        }
    }

    /// «l0 level1 lfo1»: el párrafo es de una lista de Word. La marca se sabe al leerla.
    fn word_list(&mut self, value: &str) {
        let mut words = value.split_whitespace();
        let name = words.next().unwrap_or_default();
        let level = words
            .next()
            .and_then(|l| l.strip_prefix("level"))
            .and_then(|l| l.parse::<u8>().ok());
        let Some(level) = level.filter(|_| name != "none") else {
            return;
        };
        let definition = self.sheet.list_level(name, level);
        let format = definition.and_then(|d| d.get("mso-level-number-format"));
        let digits = match format {
            Some("alpha-lower") => Digits::Lower,
            Some("alpha-upper") => Digits::Upper,
            Some("roman-lower") => Digits::LowerRoman,
            Some("roman-upper") => Digits::UpperRoman,
            _ => Digits::Arabic,
        };
        self.item = Some(List {
            level: level.saturating_sub(1).min(LEVELS - 1),
            ..List::new(Marker::Number {
                digits,
                paren: false,
            })
        });
    }
}

/// Las tabulaciones de Word: «36.0pt center 3.0cm right dotted 16.0cm».
fn word_stops(value: &str) -> Stops {
    let (mut kind, mut leader) = (Kind::Left, Leader::None);
    let mut stops = Vec::new();
    for word in value.split_whitespace() {
        match word {
            "center" => kind = Kind::Center,
            "right" => kind = Kind::Right,
            "decimal" => kind = Kind::Decimal,
            "left" => kind = Kind::Left,
            "dotted" | "dot" | "middot" => leader = Leader::Dots,
            "dashed" | "hyphen" => leader = Leader::Dashes,
            "lined" | "underscore" | "heavy" => leader = Leader::Line,
            _ => {
                if let Some(at) = length(word, 12.0) {
                    stops.push(Stop { at, kind, leader });
                    (kind, leader) = (Kind::Left, Leader::None);
                }
            }
        }
    }
    Stops::new(stops)
}

fn open_list(element: ElementRef, css: &Declarations, outer: Option<OpenList>) -> OpenList {
    let ordered = element.value().name() == "ol";
    let style = css.get("list-style-type").or(css.get("list-style"));
    let kind = element.attr("type").and_then(|kind| match kind {
        "a" => Some(Marker::NUMBERS[2]),
        "A" => Some(Marker::NUMBERS[3]),
        "I" => Some(Marker::NUMBERS[4]),
        "i" => marker_named("lower-roman"),
        other => marker_named(other),
    });
    OpenList {
        ordered,
        marker: style.and_then(marker_named).or(kind),
        hidden: style.is_some_and(|s| s.contains("none")),
        level: outer.map_or(0, |o| (o.level + 1).min(LEVELS - 1)),
    }
}

/// La marca que nombra `list-style-type`.
fn marker_named(name: &str) -> Option<Marker> {
    let number = |digits, paren| Marker::Number { digits, paren };
    Some(match name.split_whitespace().next()? {
        "disc" => Marker::Bullet(Bullet::Disc),
        "circle" => Marker::Bullet(Bullet::Circle),
        "square" => Marker::Bullet(Bullet::Square),
        "\"–" | "'–" | "\"-" | "'-" => Marker::Bullet(Bullet::Dash),
        "decimal" | "1" => number(Digits::Arabic, false),
        "lower-alpha" | "lower-latin" => number(Digits::Lower, false),
        "upper-alpha" | "upper-latin" => number(Digits::Upper, false),
        "lower-roman" => number(Digits::LowerRoman, false),
        "upper-roman" => number(Digits::UpperRoman, false),
        _ => return None,
    })
}

fn starts_page(css: &Declarations) -> bool {
    css.is("page-break-before", "always") || css.is("break-before", "page")
}

fn has_border(css: &Declarations) -> bool {
    let sides = ["", "-top", "-right", "-bottom", "-left"];
    sides.iter().any(|side| {
        ["", "-style"].iter().any(|part| {
            let value = css.get(&format!("border{side}{part}"));
            value.is_some_and(|v| {
                let kinds = ["solid", "double", "dashed", "dotted", "ridge", "groove"];
                kinds.iter().any(|kind| v.contains(kind))
            })
        })
    })
}

/// Un fondo blanco, o casi: es el de la página de donde se copió.
fn is_paper(Color(parts): Color) -> bool {
    parts.iter().all(|p| *p >= 244)
}

/// Tan claro que en una hoja blanca no se lee.
fn is_light(Color([r, g, b]): Color) -> bool {
    let light = f32::from(r) * 0.299 + f32::from(g) * 0.587 + f32::from(b) * 0.114;
    light > 205.0
}

/// El archivo de una imagen, si vino con lo copiado. Word la deja en la carpeta de archivos
/// temporales; de ninguna otra se lee nada, porque la dirección la elige quien hizo la página.
fn load(source: &str) -> Option<Vec<u8>> {
    /// Tope de tamaño.
    const MOST: u64 = 100 << 20;
    if let Some(data) = source.strip_prefix("data:") {
        let (kind, data) = data.split_once(',')?;
        if !kind.ends_with(";base64") {
            return None;
        }
        let data: String = data.chars().filter(|c| !c.is_whitespace()).collect();
        return BASE64.decode(data).ok();
    }
    let path = source.strip_prefix("file://")?;
    let path = path.strip_prefix("localhost").unwrap_or(path);
    let path = unescape(path)?;
    // En Windows es «/C:/…».
    let drive = path.as_bytes().get(2) == Some(&b':');
    let path = PathBuf::from(if drive { &path[1..] } else { &path });
    let path = path.canonicalize().ok()?;
    let folder = std::env::temp_dir().canonicalize().ok()?;
    let size = path.metadata().ok()?.len();
    (path.starts_with(folder) && size <= MOST).then(|| std::fs::read(path).ok())?
}

/// Los «%20» de una dirección.
fn unescape(path: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        rest = after;
        if *first == b'%'
            && let Some(code) = rest.get(..2)
            && let Ok(byte) = u8::from_str_radix(std::str::from_utf8(code).ok()?, 16)
        {
            bytes.push(byte);
            rest = &rest[2..];
        } else {
            bytes.push(*first);
        }
    }
    String::from_utf8(bytes).ok()
}
