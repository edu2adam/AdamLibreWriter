//! Leer un .docx, de Word, de Google Docs o de cualquier otro programa.

use super::numbering::{Counting, Definitions, Level, Number, common_level};
use super::styles::{
    Definition, Styles, Theme, has_shade, is_border, is_common_border, measure, number,
    read_letters, read_paragraph, read_theme,
};
use super::write::SEPARATOR;
use super::xml::{self, Node};
use crate::model::format::{Format, Length};
use crate::model::import::{Lost, MAX_SIZE, Read, compose, settle};
use crate::model::layout::{Frame, Layout};
use crate::model::list::{LEVELS, List, Marker, Numbering, Start};
use crate::model::page::{Document, Page};
use crate::model::picture::Picture;
use crate::model::spelling::Language;
use crate::model::table::Cell;
use crate::model::text::{
    Char, LINE_BREAK, PAGE_COUNT, PAGE_NUMBER, Paragraph, Style, Text, clean,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Cursor, Read as _};
use zip::ZipArchive;

const NOT_DOCX: &str = "El archivo no es un documento de Word .docx, o está dañado.";

pub fn read(data: &[u8]) -> Result<Read, String> {
    if data.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        // El formato viejo de Office, que también usa para guardar los que tienen contraseña.
        let name: Vec<u8> = "EncryptedPackage"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let locked = data.windows(name.len()).any(|w| w == name);
        return Err(if locked {
            "El documento está protegido con contraseña. Guardá una copia sin contraseña con \
             Word o LibreOffice para poder abrirlo acá."
        } else {
            "Es un documento del Word viejo (.doc). Abrilo con Word o LibreOffice y guardalo \
             como .docx."
        }
        .into());
    }
    let zip = ZipArchive::new(Cursor::new(data)).map_err(|_| NOT_DOCX)?;
    let mut package = Package { zip };
    let root = package.relations("");
    let main = root.values().find(|r| r.kind == "officeDocument");
    let main = main.ok_or(NOT_DOCX)?.target.clone();
    let content = package.xml(&main).ok_or(NOT_DOCX)??;
    let body = content.child("w:body").ok_or(NOT_DOCX)?;
    let relations = package.relations(&main);
    // Los archivos que tiene el documento una sola vez.
    let mut part = |kind: &str| {
        let found = relations.values().find(|r| r.kind == kind)?;
        package.xml(&found.target)?.ok()
    };
    let theme = part("theme").map_or(Theme::default(), |t| read_theme(&t));
    let styles = part("styles").map(|s| Styles::read(&s, &theme));
    let lists = part("numbering").map(|n| read_numbering(&n));
    let settings = part("settings").unwrap_or_default();
    let mut reader = Reader::new(package);
    reader.relations = relations;
    reader.styles = styles.unwrap_or_default();
    reader.theme = theme;
    reader.lists = lists.unwrap_or_default();
    reader.blocks(body);
    let evens = settings.is_on("w:evenAndOddHeaders") == Some(true);
    Ok(reader.finish(&main, evens))
}

// --- El archivo ----------------------------------------------------------------------------

/// Otro archivo que usa una parte del documento.
struct Relation {
    kind: String,
    target: String,
    external: bool,
}

type Relations = HashMap<String, Relation>;

struct Package<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
}

impl Package<'_> {
    fn bytes(&mut self, name: &str) -> Option<Vec<u8>> {
        let mut data = Vec::new();
        let file = self.zip.by_name(name).ok()?;
        file.take(MAX_SIZE).read_to_end(&mut data).ok()?;
        Some(data)
    }

    fn xml(&mut self, name: &str) -> Option<Result<Node, String>> {
        let text = String::from_utf8(self.bytes(name)?).ok()?;
        Some(xml::parse(&text))
    }

    /// Los archivos que usa una parte, por el nombre con el que los menciona.
    fn relations(&mut self, part: &str) -> Relations {
        let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
        let path = join(folder, &format!("_rels/{name}.rels"));
        let Some(Ok(root)) = self.xml(&path) else {
            return Relations::new();
        };
        let read = |node: &Node| {
            let kind = node.attribute("Type")?.rsplit('/').next()?;
            let target = node.attribute("Target")?;
            let external = node.attribute("TargetMode") == Some("External");
            let target = match target.strip_prefix('/') {
                Some(target) => target.to_owned(),
                None => join(folder, target),
            };
            let relation = Relation {
                kind: kind.to_owned(),
                target,
                external,
            };
            Some((node.attribute("Id")?.to_owned(), relation))
        };
        root.all("Relationship").filter_map(read).collect()
    }
}

/// Une una carpeta con un camino que puede empezar por «../».
fn join(folder: &str, path: &str) -> String {
    let mut parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

fn read_numbering(root: &Node) -> Definitions {
    let mut result = Definitions::default();
    let level = |node: &Node| -> Option<(u8, Level)> {
        let index = node.attribute("w:ilvl")?.parse().ok()?;
        let mut level = Level::default();
        if let Some(start) = node.value("w:start").and_then(|s| s.parse().ok()) {
            level.start = start;
        }
        if let Some(format) = node.value("w:numFmt") {
            format.clone_into(&mut level.format);
        }
        node.value("w:lvlText")
            .unwrap_or_default()
            .clone_into(&mut level.text);
        let align = node.value("w:lvlJc");
        level.odd = matches!(align, Some("center")) || node.child("w:lvlPicBulletId").is_some();
        if let Some(paragraph) = node.child("w:pPr") {
            let indent = read_paragraph(paragraph);
            (level.left, level.first) = (indent.left, indent.first);
        }
        Some((index, level))
    };
    for node in root.all("w:abstractNum") {
        let Some(id) = node.attribute("w:abstractNumId") else {
            continue;
        };
        let levels = node.all("w:lvl").filter_map(level).collect();
        let link = node.value("w:numStyleLink").map(str::to_owned);
        result.abstracts.insert(id.to_owned(), (levels, link));
    }
    for node in root.all("w:num") {
        let Some(id) = node.attribute("w:numId") else {
            continue;
        };
        let mut number = Number {
            definition: node.value("w:abstractNumId").unwrap_or_default().to_owned(),
            ..Number::default()
        };
        for change in node.all("w:lvlOverride") {
            let index = change.attribute("w:ilvl").and_then(|l| l.parse().ok());
            let start = change.value("w:startOverride").and_then(|s| s.parse().ok());
            if let Some((index, start)) = index.zip(start) {
                number.starts.insert(index, start);
            }
            number.levels.extend(change.child("w:lvl").and_then(level));
        }
        result.numbers.insert(id.to_owned(), number);
    }
    result
}

// --- El texto ------------------------------------------------------------------------------

/// Un campo: algo que Word calcula, como una fecha o el número de página.
struct Field {
    instruction: String,
    /// Ya terminó lo que dice qué es, y sigue lo que muestra.
    shown: bool,
    /// Lo que muestra no hace falta: es el número de página, que acá también se calcula.
    replaced: bool,
}

/// Una tabla abierta.
struct OpenTable {
    id: u32,
    row: u16,
    column: u16,
    /// Lo que su estilo dice de los párrafos.
    style: Definition,
}

/// En qué columna de la grilla empieza una celda, cuántas ocupa, y lo que tiene. Vacía si es el
/// hueco que deja una fila que empieza más adentro.
type TableCell<'n> = (usize, usize, Option<&'n Node>);

/// Lo que dice de la hoja una sección.
struct Section {
    /// Su primer párrafo.
    start: usize,
    page: Page,
    /// A qué distancia del borde van el encabezado y el pie.
    bands: (Length, Length),
    /// Los encabezados y pies que nombra: de qué clase es cada uno, y su archivo.
    references: HashMap<String, String>,
    first: bool,
    /// Sigue en la misma hoja que la anterior.
    continuous: bool,
}

/// Lo que hace falta recordar de un párrafo hasta tener los demás.
#[derive(Clone, Default)]
struct Note {
    /// Estilo, si no lleva espacio entre los que tienen el mismo.
    style: String,
    contextual: bool,
    /// Número que le puso Word, si está en una lista numerada.
    number: Option<u32>,
}

struct Reader<'a> {
    package: Package<'a>,
    relations: Relations,
    styles: Styles,
    theme: Theme,
    lists: Definitions,
    counting: Counting,
    paragraphs: Vec<Paragraph>,
    notes: Vec<Note>,
    /// Lo que se va leyendo del párrafo: cada parte empieza en otra hoja que la anterior.
    pieces: Vec<Vec<Char>>,
    /// El próximo párrafo empieza en otra hoja.
    break_next: bool,
    fields: Vec<Field>,
    table: Option<OpenTable>,
    /// Los anchos de las columnas de cada tabla.
    tables: HashMap<u32, Vec<Option<Length>>>,
    sections: Vec<Section>,
    section_start: usize,
    /// Se está leyendo un encabezado o un pie.
    in_band: bool,
    /// Cuántas letras hay en cada idioma.
    languages: BTreeMap<&'static str, usize>,
    lost: BTreeSet<Lost>,
}

impl<'a> Reader<'a> {
    fn new(package: Package<'a>) -> Self {
        Self {
            package,
            relations: Relations::new(),
            styles: Styles::default(),
            theme: Theme::default(),
            lists: Definitions::default(),
            counting: Counting::default(),
            paragraphs: Vec::new(),
            notes: Vec::new(),
            pieces: Vec::new(),
            break_next: false,
            fields: Vec::new(),
            table: None,
            tables: HashMap::new(),
            sections: Vec::new(),
            section_start: 0,
            in_band: false,
            languages: BTreeMap::new(),
            lost: BTreeSet::new(),
        }
    }

    /// Los párrafos y las tablas que hay adentro de un elemento.
    fn blocks(&mut self, parent: &Node) {
        for (i, node) in parent.children.iter().enumerate() {
            match node.name.as_str() {
                "w:p" => {
                    let between = |n: Option<&Node>| n.is_some_and(|n| n.name == "w:tbl");
                    let previous = i.checked_sub(1).and_then(|i| parent.children.get(i));
                    let next = parent.children.get(i + 1);
                    if between(previous) && between(next) && is_separator(node) {
                        continue;
                    }
                    self.paragraph(node);
                }
                "w:tbl" => self.table(node),
                "w:sectPr" => self.section(node),
                name => {
                    if let Some(inside) = self.inside(name, node) {
                        self.blocks(inside);
                    }
                }
            }
        }
    }

    /// Lo que hay que leer de un elemento que agrupa a otros, si se lo muestra.
    fn inside<'n>(&mut self, name: &str, node: &'n Node) -> Option<&'n Node> {
        match name {
            "w:sdt" => node.child("w:sdtContent"),
            "w:smartTag" | "w:customXml" | "w:dir" | "w:bdo" => Some(node),
            // Lo agregado con el control de cambios queda; lo borrado, no.
            "w:ins" | "w:moveTo" => {
                self.lost.insert(Lost::Other);
                Some(node)
            }
            "w:del" | "w:moveFrom" | "w:altChunk" | "w:subDoc" => {
                self.lost.insert(Lost::Other);
                None
            }
            "mc:AlternateContent" => node.child("mc:Choice").or(node.child("mc:Fallback")),
            "m:oMath" | "m:oMathPara" => {
                self.lost.insert(Lost::Equations);
                None
            }
            _ => None,
        }
    }

    fn paragraph(&mut self, node: &Node) {
        let empty = Node::default();
        let properties = node.child("w:pPr").unwrap_or(&empty);
        let direct = read_paragraph(properties);
        let id = properties.value("w:pStyle").unwrap_or(&self.styles.common);
        let id = id.to_owned();
        let style = self.styles.resolve(&id);

        // Manda lo puesto a mano, después el nivel de la lista, y después el estilo; pero si la
        // lista es del estilo, el estilo va primero.
        let number = direct.number.clone().or_else(|| style.number.clone());
        let level = direct.level.or(style.level).unwrap_or(0).min(LEVELS - 1);
        let listed = number.filter(|n| n != "0").map(|n| self.level(&n, level));
        let mut result = direct.clone();
        let from_level = |result: &mut Definition| {
            if let Some((_, level)) = &listed {
                result.left = result.left.or(level.left);
                result.first = result.first.or(level.first);
            }
        };
        if direct.number.is_some() {
            from_level(&mut result);
        }
        result.merge(&style);
        from_level(&mut result);
        if let Some(table) = &self.table {
            result.merge(&table.style);
        }
        result.merge(self.styles.defaults());
        if direct.lossy || style.lossy {
            self.lost.insert(Lost::Formatting);
        }

        let mut format = result.format();
        let mut own_number = None;
        if let Some((id, level_definition)) = listed {
            own_number = self.place_in_list(&mut format, &id, level, &level_definition);
        }
        format.cell = self.cell();
        let pending = std::mem::take(&mut self.break_next);
        format.page_break = (format.page_break || pending) && !self.paragraphs.is_empty();
        if format.cell.is_some() {
            // La primera de una tabla la lleva a otra hoja.
            let first = format
                .cell
                .is_some_and(|c| (c.row, c.column) == (0, 0) && self.is_first_in_cell(c));
            format.page_break &= first;
        }

        self.pieces = vec![Vec::new()];
        self.runs(node, &result);
        let mut pieces = std::mem::take(&mut self.pieces);
        if result.tabs && pieces.iter().flatten().any(|c| c.ch == '\t') {
            self.lost.insert(Lost::Formatting);
        }
        let mark = properties.child("w:rPr").map(|p| self.letters(p));
        let mark = mark.unwrap_or_default();
        let mark = with_base(mark, &result).style();
        // Un salto de hoja al principio o al final no deja un renglón vacío.
        let mut skipped = false;
        if pieces.len() > 1 {
            if pieces.last().is_some_and(Vec::is_empty) {
                pieces.pop();
                self.break_next = format.cell.is_none();
            }
            if pieces.len() > 1 && pieces[0].is_empty() {
                pieces.remove(0);
                skipped = true;
            } else if pieces.len() == 1 && pieces[0].is_empty() {
                pieces.pop();
            }
        }
        format.page_break |= skipped && format.cell.is_none() && !self.paragraphs.is_empty();
        for (i, chars) in pieces.into_iter().enumerate() {
            let mut format = format;
            if i > 0 {
                let (left, _) = format.indents();
                (format.list, format.left, format.first) = (None, left, Length::ZERO);
                format.page_break = format.cell.is_none();
            }
            self.paragraphs.push(Paragraph {
                chars: compose(chars),
                mark,
                format,
            });
            self.notes.push(Note {
                style: id.clone(),
                contextual: result.contextual == Some(true),
                number: own_number.filter(|_| i == 0),
            });
        }
        if let Some(section) = properties.child("w:sectPr") {
            self.section(section);
        }
    }

    fn is_first_in_cell(&self, cell: Cell) -> bool {
        let last = self.paragraphs.last().and_then(|p| p.format.cell);
        last.is_none_or(|l| l.table != cell.table)
    }

    /// El nivel de una numeración, siguiendo a los estilos de lista.
    fn level(&self, number: &str, level: u8) -> (String, Level) {
        let style = |id: &str| self.styles.resolve(id).number;
        let found = self.lists.level(number, level, &style);
        (number.to_owned(), found.unwrap_or_else(common_level))
    }

    /// Completa el formato de un párrafo de una lista. Devuelve el número que le toca.
    fn place_in_list(
        &mut self,
        format: &mut Format,
        id: &str,
        level: u8,
        definition: &Level,
    ) -> Option<u32> {
        let mut starts = [1; LEVELS as usize];
        for (i, start) in starts.iter_mut().enumerate() {
            *start = self.level(id, i as u8).1.start;
        }
        let number = self.lists.numbers.get(id).cloned().unwrap_or_default();
        let count = self.counting.next(id, &number, level, &starts);
        let (mut marker, exact) = definition.marker(level)?;
        // «1.» es también el primer nivel de «1.1.»: lo dice el segundo.
        if level == 0
            && marker == Marker::NUMBERS[0]
            && let Some((Marker::Outline, _)) = self.level(id, 1).1.marker(1)
        {
            marker = Marker::Outline;
        }
        if !exact {
            self.lost.insert(Lost::Lists);
        }
        let list = List {
            level,
            ..List::new(marker)
        };
        let near = |a: Length| if a.cm().abs() < 0.01 { Length::ZERO } else { a };
        format.left = near(format.left - list.left());
        format.first = near(format.first + list.hang());
        format.list = Some(list);
        (!marker.is_bullet()).then_some(count)
    }

    /// Lo que un `w:rPr` dice de las letras, con el estilo que nombra.
    fn letters(&self, properties: &Node) -> Definition {
        let mut result = read_letters(properties, &self.theme);
        if let Some(style) = properties.value("w:rStyle") {
            result.merge(&self.styles.resolve(style));
        }
        result
    }

    /// Las letras y lo demás que hay adentro de un párrafo. `base` es el del párrafo.
    fn runs(&mut self, parent: &Node, base: &Definition) {
        for node in &parent.children {
            match node.name.as_str() {
                "w:r" => self.run(node, base),
                "w:hyperlink" => {
                    self.lost.insert(Lost::Links);
                    self.runs(node, base);
                }
                "w:fldSimple" => {
                    let instruction = node.attribute("w:instr").unwrap_or_default();
                    self.fields.push(Field {
                        instruction: instruction.to_owned(),
                        shown: false,
                        replaced: false,
                    });
                    let first = node.child("w:r").and_then(|r| r.child("w:rPr"));
                    let letters = first.map(|p| self.letters(p)).unwrap_or_default();
                    self.show_field(with_base(letters, base).style());
                    self.runs(node, base);
                    self.fields.pop();
                }
                name => {
                    if let Some(inside) = self.inside(name, node) {
                        self.runs(inside, base);
                    }
                }
            }
        }
    }

    fn run(&mut self, node: &Node, base: &Definition) {
        let letters = node.child("w:rPr").map(|p| self.letters(p));
        let letters = letters.unwrap_or_default();
        if letters.lossy {
            self.lost.insert(Lost::Formatting);
        }
        let letters = with_base(letters, base);
        if letters.hidden == Some(true) {
            // Los campos siguen contando, aunque estén ocultos.
            let field = |n: &Node| matches!(n.name.as_str(), "w:fldChar" | "w:instrText");
            if !node.children.iter().any(field) {
                self.lost.insert(Lost::Other);
                return;
            }
        }
        let style = letters.style();
        let before = self.count();
        self.run_content(node, style, letters.capitals == Some(true));
        if let Some(language) = letters.language {
            *self.languages.entry(language.code()).or_default() += self.count() - before;
        }
    }

    /// Cuántas letras van del párrafo.
    fn count(&self) -> usize {
        self.pieces.iter().map(Vec::len).sum()
    }

    fn run_content(&mut self, node: &Node, style: Style, capitals: bool) {
        for part in &node.children {
            match part.name.as_str() {
                "w:t" => {
                    let exact = part.attribute("xml:space") == Some("preserve");
                    let text = if exact { &part.text } else { part.text.trim() };
                    for ch in text.chars() {
                        let ch = if matches!(ch, '\n' | '\r') { ' ' } else { ch };
                        if capitals {
                            ch.to_uppercase().for_each(|c| self.push(c, style));
                        } else {
                            self.push(ch, style);
                        }
                    }
                }
                "w:tab" => self.push('\t', style),
                "w:ptab" => {
                    self.lost.insert(Lost::Formatting);
                    self.push('\t', style);
                }
                "w:cr" => self.push(LINE_BREAK, style),
                "w:br" => match part.attribute("w:type") {
                    Some("page") if !self.is_hidden() => self.pieces.push(Vec::new()),
                    Some("column") => {
                        self.lost.insert(Lost::Page);
                        self.push(LINE_BREAK, style);
                    }
                    _ => self.push(LINE_BREAK, style),
                },
                "w:noBreakHyphen" => self.push('\u{2011}', style),
                "w:softHyphen" => self.push('\u{ad}', style),
                "w:sym" => {
                    let code = part.attribute("w:char").unwrap_or_default();
                    let ch = u32::from_str_radix(code, 16).ok().and_then(char::from_u32);
                    // Los de Symbol y Wingdings no son letras de verdad.
                    self.lost.insert(Lost::Formatting);
                    let ch = ch.filter(|c| !matches!(c, '\u{e000}'..='\u{f8ff}'));
                    self.push(ch.unwrap_or('•'), style);
                }
                "w:fldChar" => self.field_mark(part, style),
                "w:instrText" => {
                    if let Some(field) = self.fields.last_mut().filter(|f| !f.shown) {
                        field.instruction += &part.text;
                    }
                }
                "w:footnoteReference" | "w:endnoteReference" | "w:commentReference" => {
                    self.lost.insert(Lost::Notes);
                }
                "w:drawing" => self.drawing(part, style),
                "w:pict" | "w:object" => self.old_drawing(part, style),
                "mc:AlternateContent" => {
                    let chosen = part.child("mc:Choice").or(part.child("mc:Fallback"));
                    if let Some(chosen) = chosen {
                        self.run_content(chosen, style, capitals);
                    }
                }
                _ => {}
            }
        }
    }

    /// Lo que se está leyendo no se muestra: es de un campo.
    fn is_hidden(&self) -> bool {
        self.fields.iter().any(|f| !f.shown || f.replaced)
    }

    fn push(&mut self, ch: char, style: Style) {
        if self.is_hidden() {
            return;
        }
        if let Some(ch) = clean(ch)
            && let Some(piece) = self.pieces.last_mut()
        {
            piece.push(Char::new(ch, style));
        }
    }

    fn field_mark(&mut self, node: &Node, style: Style) {
        match node.attribute("w:fldCharType") {
            Some("begin") => self.fields.push(Field {
                instruction: String::new(),
                shown: false,
                replaced: false,
            }),
            Some("separate") => self.show_field(style),
            Some("end") => {
                if self.fields.last().is_some_and(|f| !f.shown) {
                    self.show_field(style);
                }
                self.fields.pop();
            }
            _ => {}
        }
    }

    /// Ya se sabe qué campo es: empieza lo que muestra.
    fn show_field(&mut self, style: Style) {
        let Some(field) = self.fields.last_mut() else {
            return;
        };
        field.shown = true;
        let mut words = field.instruction.split_whitespace();
        let name = words.next().unwrap_or_default().to_uppercase();
        let common = words.all(|w| matches!(w, "\\*" | "MERGEFORMAT" | "Arabic" | "\\#" | "0"));
        let ch = match name.as_str() {
            "PAGE" => PAGE_NUMBER,
            "NUMPAGES" => PAGE_COUNT,
            "HYPERLINK" => {
                self.lost.insert(Lost::Links);
                return;
            }
            // Marcas para armar un índice: no se ven.
            "TC" | "XE" | "" => return,
            _ => {
                self.lost.insert(Lost::Other);
                return;
            }
        };
        if !self.in_band || !common {
            self.lost.insert(Lost::Other);
        }
        if self.in_band {
            field.replaced = true;
            let hidden = self.fields.iter().rev().skip(1).any(|f| !f.shown);
            if !hidden && let Some(piece) = self.pieces.last_mut() {
                piece.push(Char::new(ch, style));
            }
        }
    }

    // --- Imágenes --------------------------------------------------------------------------

    fn drawing(&mut self, node: &Node, style: Style) {
        for place in &node.children {
            match place.name.as_str() {
                "wp:inline" => {}
                "wp:anchor" => {
                    self.lost.insert(Lost::Placement);
                }
                _ => continue,
            }
            let data = place.find("a:graphicData");
            let picture = data.and_then(|d| d.child("pic:pic"));
            let blip = picture.and_then(|p| p.find("a:blip"));
            let id = blip.and_then(|b| b.attribute("r:embed"));
            let size = place.child("wp:extent").and_then(|e| {
                let side = |name| Some(Length::from_cm(number(e, name)? / 360_000.0));
                Some((side("cx")?, side("cy")?))
            });
            if let Some(picture) = picture {
                let crop = picture.find("a:srcRect");
                let cropped = crop.is_some_and(|c| {
                    ["l", "t", "r", "b"]
                        .iter()
                        .any(|side| number(c, side).is_some_and(|v| v != 0.0))
                });
                let turned = picture.find("a:xfrm").is_some_and(|x| {
                    ["rot", "flipH", "flipV"]
                        .iter()
                        .any(|name| x.attribute(name).is_some_and(|v| v != "0" && v != "false"))
                });
                if cropped || turned {
                    self.lost.insert(Lost::Formatting);
                }
            }
            self.add_picture(id, size, style);
        }
    }

    /// Las imágenes de las versiones viejas de Word, y la vista previa de lo que se insertó
    /// de otro programa.
    fn old_drawing(&mut self, node: &Node, style: Style) {
        let object = node.name == "w:object";
        if object {
            self.lost.insert(Lost::Images);
        }
        let shape = node
            .children
            .iter()
            .find(|c| c.child("v:imagedata").is_some());
        let data = shape.and_then(|s| s.child("v:imagedata"));
        let id = data.and_then(|d| d.attribute("r:id").or(d.attribute("o:relid")));
        let look = shape.and_then(|s| s.attribute("style")).unwrap_or_default();
        let side = |name: &str| {
            let mut parts = look.split(';').filter_map(|p| p.split_once(':'));
            let value = parts.find(|(n, _)| n.trim() == name)?.1;
            Length::parse(value)
        };
        if look.contains("position:absolute") {
            self.lost.insert(Lost::Placement);
        }
        let size = side("width").zip(side("height"));
        self.add_picture(id, size, style);
    }

    fn add_picture(&mut self, id: Option<&str>, size: Option<(Length, Length)>, style: Style) {
        let relation = id.and_then(|id| self.relations.get(id));
        let target = relation.filter(|r| !r.external).map(|r| r.target.clone());
        let data = target.and_then(|t| self.package.bytes(&t));
        let Some(picture) = data.and_then(|d| Picture::new(d).ok()) else {
            self.lost.insert(Lost::Images);
            return;
        };
        let picture = match size {
            Some((width, height)) => picture.sized(width, height),
            None => picture,
        };
        if !self.is_hidden()
            && let Some(piece) = self.pieces.last_mut()
        {
            piece.push(Char::picture(picture, style));
        }
    }

    // --- Tablas ----------------------------------------------------------------------------

    /// Las filas de una tabla, o las celdas de una fila.
    fn parts<'n>(&mut self, parent: &'n Node, name: &str) -> Vec<&'n Node> {
        let mut result = Vec::new();
        for node in &parent.children {
            if node.name == name {
                result.push(node);
            } else if let Some(inside) = self.inside(&node.name, node) {
                result.extend(self.parts(inside, name));
            }
        }
        result
    }

    fn table(&mut self, node: &Node) {
        if self.table.is_some() {
            // Queda su texto, en la celda en la que está.
            self.lost.insert(Lost::Tables);
            for row in self.parts(node, "w:tr") {
                for cell in self.parts(row, "w:tc") {
                    self.blocks(cell);
                }
            }
            return;
        }
        let empty = Node::default();
        let properties = node.child("w:tblPr").unwrap_or(&empty);
        let mut style = Definition::default();
        if let Some(id) = properties.value("w:tblStyle") {
            style = self.styles.resolve(id);
        }
        let indent = properties.child("w:tblInd").and_then(|i| number(i, "w:w"));
        let odd = style.lossy
            || has_shade(properties)
            || matches!(properties.value("w:jc"), Some("center" | "right" | "end"))
            || indent.is_some_and(|i| i.abs() > 142.0);
        if odd {
            self.lost.insert(Lost::Formatting);
        }
        if properties.child("w:tblpPr").is_some() {
            self.lost.insert(Lost::Placement);
        }
        let own = properties.child("w:tblBorders");
        if let Some(borders) = own {
            let shown: Vec<&Node> = borders.children.iter().filter(|b| is_border(b)).collect();
            style.borders = Some(!shown.is_empty());
            // Solo algunas líneas, o de otra clase.
            let some = !shown.is_empty() && shown.len() < 6;
            if some || !shown.iter().all(|b| is_common_border(b)) {
                self.lost.insert(Lost::Formatting);
            }
        }
        // Cada celda con la columna de la grilla en la que empieza.
        let mut rows: Vec<Vec<TableCell>> = Vec::new();
        for row in self.parts(node, "w:tr") {
            let row_properties = row.child("w:trPr").unwrap_or(&empty);
            if row_properties.is_on("w:tblHeader") == Some(true) {
                self.lost.insert(Lost::Tables);
            }
            let height = row_properties.child("w:trHeight");
            if height
                .and_then(|h| number(h, "w:val"))
                .is_some_and(|h| h > 567.0)
            {
                self.lost.insert(Lost::Formatting);
            }
            let skip = row_properties.value("w:gridBefore");
            let mut column = skip.and_then(|g| g.parse().ok()).unwrap_or(0usize);
            let mut cells: Vec<TableCell> = Vec::new();
            if column > 0 {
                cells.push((0, column, None));
            }
            for cell in self.parts(row, "w:tc") {
                let span = cell.child("w:tcPr").and_then(|p| p.value("w:gridSpan"));
                let span = span
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(1)
                    .clamp(1, 1000);
                if span > 1 {
                    self.lost.insert(Lost::Tables);
                }
                cells.push((column, span, Some(cell)));
                column += span;
            }
            rows.push(cells);
        }
        let grid = node.child("w:tblGrid").unwrap_or(&empty);
        let grid: Vec<Option<Length>> = grid
            .all("w:gridCol")
            .map(|c| c.attribute("w:w").and_then(measure))
            .collect();
        // Con celdas unidas, las filas que están divididas igual van juntas en una tabla, y las
        // demás en otra pegada a esa: a la vista queda casi lo mismo.
        let united = rows
            .iter()
            .flatten()
            .any(|(_, span, cell)| *span > 1 || cell.is_none());
        let same = |a: &Vec<TableCell>, b: &Vec<TableCell>| {
            let edges = |row: &Vec<TableCell>| -> Vec<(usize, usize)> {
                row.iter().map(|(start, span, _)| (*start, *span)).collect()
            };
            !united || edges(a) == edges(b)
        };
        for rows in rows.chunk_by(same) {
            self.uniform_table(rows, &grid, &style);
        }
    }

    /// Una tabla en la que todas las filas tienen las mismas columnas.
    fn uniform_table(
        &mut self,
        rows: &[Vec<TableCell>],
        grid: &[Option<Length>],
        style: &Definition,
    ) {
        let empty = Node::default();
        let starts: BTreeSet<usize> = rows.iter().flatten().map(|(c, _, _)| *c).collect();
        let starts: Vec<usize> = starts.into_iter().collect();
        let Some(end) = rows.iter().flatten().map(|(c, span, _)| c + span).max() else {
            return;
        };
        let mut widths = Vec::new();
        for (i, start) in starts.iter().enumerate() {
            let next = starts.get(i + 1).copied().unwrap_or(end);
            let own = grid.get(*start..next.min(grid.len())).unwrap_or_default();
            let known: Option<Vec<Length>> = own.iter().copied().collect();
            let sum = |w: Vec<Length>| w.into_iter().fold(Length::ZERO, |a, b| a + b);
            widths.push(known.map(sum).filter(|w| *w > Length::ZERO));
        }

        let bordered = style.borders == Some(true);
        let id = self.tables.len() as u32 + 1;
        let first = self.paragraphs.len();
        let mut with = [false; 2];
        for (r, cells) in rows.iter().enumerate() {
            for (column, _, cell) in cells {
                let column = starts.binary_search(column).unwrap_or(0);
                self.table = Some(OpenTable {
                    id,
                    row: r as u16,
                    column: column as u16,
                    style: style.clone(),
                });
                let own = cell.and_then(|c| c.child("w:tcPr")).unwrap_or(&empty);
                if cell.is_some() {
                    with[usize::from(!self.cell_borders(own, bordered))] = true;
                }
                let before = self.paragraphs.len();
                // Una celda unida a la de arriba no tiene nada propio.
                let merged = own.child("w:vMerge");
                if merged.is_some() {
                    self.lost.insert(Lost::Tables);
                }
                if let Some(cell) = cell
                    && merged.is_none_or(|m| m.attribute("w:val") == Some("restart"))
                {
                    self.blocks(cell);
                }
                if self.paragraphs.len() == before {
                    self.paragraphs.push(Paragraph {
                        format: Format {
                            cell: self.cell(),
                            ..Format::default()
                        },
                        ..Paragraph::default()
                    });
                    self.notes.push(Note::default());
                }
            }
        }
        self.table = None;
        if with == [true, true] {
            self.lost.insert(Lost::Formatting);
        }
        for paragraph in &mut self.paragraphs[first..] {
            if let Some(cell) = &mut paragraph.format.cell {
                cell.columns = starts.len() as u16;
                cell.borders = with[0];
            }
        }
        self.tables.insert(id, widths);
    }

    /// Si una celda lleva bordes.
    fn cell_borders(&mut self, properties: &Node, table: bool) -> bool {
        if has_shade(properties)
            || matches!(properties.value("w:vAlign"), Some("center" | "bottom"))
            || properties.child("w:textDirection").is_some()
        {
            self.lost.insert(Lost::Formatting);
        }
        let Some(borders) = properties.child("w:tcBorders") else {
            return table;
        };
        let shown: Vec<&Node> = borders.children.iter().filter(|b| is_border(b)).collect();
        if !shown.iter().all(|b| is_common_border(b)) {
            self.lost.insert(Lost::Formatting);
        }
        // Las que no se nombran quedan como las de la tabla.
        !shown.is_empty() || (table && borders.children.len() < 4)
    }

    /// La celda que se está leyendo.
    fn cell(&self) -> Option<Cell> {
        let table = self.table.as_ref()?;
        Some(Cell {
            table: table.id,
            row: table.row,
            column: table.column,
            columns: 0,
            share: 0,
            borders: false,
        })
    }

    // --- La hoja ---------------------------------------------------------------------------

    /// Termina una sección: lo que dice vale desde donde terminó la anterior.
    fn section(&mut self, node: &Node) {
        let mut page = Page::default();
        // Lo que no se dice son los valores de Word: Carta, con márgenes de una pulgada.
        let common = |twips| super::from_twips(twips);
        let empty = Node::default();
        let size = node.child("w:pgSz").unwrap_or(&empty);
        let length = |node: &Node, name: &str| node.attribute(name).and_then(measure);
        page.width = length(size, "w:w").unwrap_or(common(12240.0));
        page.height = length(size, "w:h").unwrap_or(common(15840.0));
        let margins = node.child("w:pgMar").unwrap_or(&empty);
        let margin = |name: &str, other: f32| {
            let value = length(margins, name).unwrap_or(common(other));
            // Negativo quiere decir que el encabezado no lo corre.
            value.max(Length::ZERO - value)
        };
        page.top = margin("w:top", 1440.0);
        page.bottom = margin("w:bottom", 1440.0);
        page.left = margin("w:left", 1440.0) + margin("w:gutter", 0.0);
        page.right = margin("w:right", 1440.0);
        let columns = node.child("w:cols");
        let columns = columns.and_then(|c| number(c, "w:num")).unwrap_or(1.0);
        if columns > 1.0 {
            self.lost.insert(Lost::Page);
        }
        if let Some(borders) = node.child("w:pgBorders")
            && borders.children.iter().any(is_border)
        {
            self.lost.insert(Lost::Formatting);
        }
        if let Some(numbers) = node.child("w:pgNumType") {
            let start = numbers.attribute("w:start").is_some_and(|s| s != "1");
            let format = numbers.attribute("w:fmt").is_some_and(|f| f != "decimal");
            if start || format {
                self.lost.insert(Lost::Other);
            }
        }
        let mut references = HashMap::new();
        for (kind, name) in [
            ("header", "w:headerReference"),
            ("footer", "w:footerReference"),
        ] {
            for reference in node.all(name) {
                let which = reference.attribute("w:type").unwrap_or("default");
                if let Some(id) = reference.attribute("r:id") {
                    references.insert(format!("{kind}-{which}"), id.to_owned());
                }
            }
        }
        self.sections.push(Section {
            start: self.section_start,
            page,
            bands: (margin("w:header", 708.0), margin("w:footer", 708.0)),
            references,
            first: node.is_on("w:titlePg") == Some(true),
            continuous: node.value("w:type") == Some("continuous"),
        });
        self.section_start = self.paragraphs.len();
    }

    /// Lee un encabezado o un pie. `None` si no tiene nada.
    fn band(&mut self, id: &str) -> Option<Vec<Paragraph>> {
        let target = self.relations.get(id)?.target.clone();
        let root = self.package.xml(&target)?.ok()?;
        let relations = self.package.relations(&target);
        let outside = std::mem::replace(&mut self.relations, relations);
        let counting = std::mem::take(&mut self.counting);
        (self.in_band, self.break_next) = (true, false);
        self.fields.clear();
        self.blocks(&root);
        self.in_band = false;
        self.relations = outside;
        self.counting = counting;
        let paragraphs = self.take_paragraphs();
        let blank = |p: &Paragraph| p.chars.is_empty() && p.format.cell.is_none();
        (!paragraphs.iter().all(blank)).then_some(paragraphs)
    }

    /// Los párrafos leídos, ya con lo que depende de sus vecinos.
    fn take_paragraphs(&mut self) -> Vec<Paragraph> {
        let mut paragraphs = std::mem::take(&mut self.paragraphs);
        let notes = std::mem::take(&mut self.notes);
        for i in 1..paragraphs.len() {
            let (above, below) = (&notes[i - 1], &notes[i]);
            if above.style != below.style {
                continue;
            }
            if above.contextual {
                paragraphs[i - 1].format.after = Length::ZERO;
            }
            if below.contextual {
                paragraphs[i].format.before = Length::ZERO;
            }
        }
        // De dónde sale cada número: el que sigue, el de una lista anterior o uno cualquiera.
        let mut numbering = Numbering::default();
        for (paragraph, note) in paragraphs.iter_mut().zip(&notes) {
            let own = paragraph.format;
            if let Some((list, number)) = own.list.zip(note.number) {
                let at = Start::At(number.min(u16::MAX.into()) as u16);
                for start in [Start::Auto, Start::Continue, at] {
                    paragraph.format.list = Some(List { start, ..list });
                    let counters = numbering.clone().next(&paragraph.format);
                    let level = usize::from(list.level);
                    if counters.is_some_and(|c| c[level] == number) {
                        break;
                    }
                }
            }
            numbering.next(&paragraph.format);
        }
        paragraphs
    }

    /// Elige la hoja, el encabezado y el pie, y junta todo. `evens` indica que las hojas pares
    /// tienen los suyos.
    fn finish(mut self, main: &str, evens: bool) -> Read {
        if self.break_next {
            // Terminaba con un salto de hoja: queda la hoja vacía.
            self.paragraphs.push(Paragraph {
                format: Format {
                    page_break: true,
                    ..Format::default()
                },
                ..Paragraph::default()
            });
            self.notes.push(Note::default());
        }
        for section in self.sections.iter().skip(1).filter(|s| !s.continuous) {
            if let Some(paragraph) = self.paragraphs.get_mut(section.start) {
                paragraph.format.page_break = true;
            }
        }
        let body = self.take_paragraphs();
        self.relations = self.package.relations(main);
        let sections = std::mem::take(&mut self.sections);
        let mut page = sections.first().map_or(Page::default(), |s| s.page);
        let sides = |p: &Page| [p.width, p.height, p.top, p.bottom, p.left, p.right];
        let near = |a: Length, b: Length| (a.cm() - b.cm()).abs() < 0.1;
        for section in &sections {
            let mut pairs = sides(&section.page).into_iter().zip(sides(&page));
            if !pairs.all(|(a, b)| near(a, b)) {
                self.lost.insert(Lost::Page);
            }
        }
        // El encabezado de la primera sección que tenga; las otras pueden cambiarlo.
        let named = sections.iter().find(|s| !s.references.is_empty());
        let mut bands: HashMap<&str, Vec<Paragraph>> = HashMap::new();
        if let Some(section) = named {
            for kind in [
                "header-default",
                "footer-default",
                "header-first",
                "footer-first",
                "header-even",
                "footer-even",
            ] {
                let used = (section.first || !kind.ends_with("first"))
                    && (evens || !kind.ends_with("even"));
                let id = section.references.get(kind).filter(|_| used);
                if let Some(band) = id.and_then(|id| self.band(id)) {
                    bands.insert(kind, band);
                }
            }
            let others = sections.iter().filter(|s| {
                let mut kinds = s.references.iter();
                kinds.any(|(kind, id)| section.references.get(kind) != Some(id))
            });
            let mut changes = false;
            for other in others {
                for id in other.references.values() {
                    changes |= self.band(id).is_some();
                }
            }
            if changes || bands.keys().any(|k| !k.ends_with("default")) {
                self.lost.insert(Lost::HeadersAndFooters);
            }
        }
        let first_blank = !bands.keys().any(|k| k.ends_with("first"));
        let distances = named.or(sections.first()).map(|s| s.bands);
        let (above, below) = distances.unwrap_or_default();
        let header = bands.remove("header-default");
        let footer = bands.remove("footer-default");
        page = page.fitted();
        let width = (page.width - page.left - page.right).cm();
        let text = |band: Option<Vec<Paragraph>>| band.map(|b| settle(b, &self.tables, width));
        let (header, footer) = (text(header), text(footer));
        if header.is_some() {
            page.header.on = true;
            page.header.gap = Length::ZERO;
            page.header.min = (page.top - above).max(Length::ZERO);
            page.top = above;
        }
        if let Some(footer) = &footer {
            // El pie de Word se apoya abajo; el de acá empieza después de la separación.
            let min = (page.bottom - below).max(Length::ZERO);
            page.footer.on = true;
            page.footer.min = min;
            page.bottom = below;
            let content = Length::from_cm(height(footer, &page) * 2.54 / 72.0);
            page.footer.gap = (min - content).max(Length::ZERO);
        }
        let first = named.is_some_and(|s| s.first);
        page.skip_first = first && first_blank && (page.header.on || page.footer.on);
        let language = self.languages.iter().max_by_key(|(_, count)| **count);
        page.language = language
            .and_then(|(code, _)| Language::new(code))
            .or(self.styles.defaults().language)
            .unwrap_or_default();
        Read {
            document: Document {
                body: settle(body, &self.tables, width),
                header: header.unwrap_or_default(),
                footer: footer.unwrap_or_default(),
                page,
            },
            lost: self.lost.into_iter().collect(),
        }
    }
}

/// Lo que dice de las letras, completado con el párrafo.
fn with_base(mut letters: Definition, base: &Definition) -> Definition {
    letters.merge(base);
    letters
}

/// Es el párrafo que este programa pone entre dos tablas seguidas.
fn is_separator(node: &Node) -> bool {
    let spacing = node.child("w:pPr").and_then(|p| p.child("w:spacing"));
    let line = spacing.and_then(|s| number(s, "w:line"));
    let exact = spacing.and_then(|s| s.attribute("w:lineRule")) == Some("exact");
    exact && line == Some(SEPARATOR as f32) && node.child("w:r").is_none()
}

/// Lo que ocupa un texto, en puntos.
fn height(text: &Text, page: &Page) -> f32 {
    let frame = Frame {
        page_width: page.width.points(),
        page_height: page.height.points(),
        left: page.left.points(),
        top: 0.0,
        width: (page.width - page.left - page.right).points(),
        height: f32::INFINITY,
        fields: (1, 1),
    };
    Layout::new(text, frame).height()
}
