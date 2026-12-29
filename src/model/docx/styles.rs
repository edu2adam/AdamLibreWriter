//! Los estilos de un .docx: lo que dice cada uno, y cómo se juntan con los que heredan.

use super::from_twips;
use super::write::HIGHLIGHTS;
use super::xml::Node;
use crate::model::color::Color;
use crate::model::fonts::Family;
use crate::model::format::{Align, Format, Length, SPACING};
use crate::model::role::Role;
use crate::model::spelling::Language;
use crate::model::stops::{Kind, Leader, Stop, Stops};
use crate::model::text::{Script, Size, Style};
use std::collections::HashMap;

/// Lo que dice un estilo, o el formato puesto a mano. Lo que falta lo hereda.
#[derive(Clone, Default, Debug)]
pub(super) struct Definition {
    // De las letras.
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub script: Option<Script>,
    pub size: Option<Size>,
    pub family: Option<Family>,
    pub color: Option<Option<Color>>,
    pub highlight: Option<Option<Color>>,
    pub hidden: Option<bool>,
    /// Todo en mayúsculas, aunque esté escrito de otra forma.
    pub capitals: Option<bool>,
    pub language: Option<Language>,
    // Del párrafo.
    pub align: Option<Align>,
    pub spacing: Option<u16>,
    pub before: Option<Length>,
    pub after: Option<Length>,
    pub left: Option<Length>,
    pub right: Option<Length>,
    pub first: Option<Length>,
    pub page_break: Option<bool>,
    /// Sin espacio entre los párrafos del mismo estilo.
    pub contextual: Option<bool>,
    /// Numeración a la que pertenece, y en qué nivel.
    pub number: Option<String>,
    pub level: Option<u8>,
    pub role: Option<Role>,
    /// Tabulaciones que agrega o que quita (`None`) en cada lugar.
    pub stops: Vec<(Length, Option<Stop>)>,
    // De una tabla.
    pub borders: Option<bool>,
    /// Tiene algo que este programa no maneja.
    pub lossy: bool,
}

impl Definition {
    /// Completa lo que falta con lo que dice `base`.
    pub fn merge(&mut self, base: &Self) {
        macro_rules! inherit {
            ($($field:ident),*) => {
                $(if self.$field.is_none() { self.$field.clone_from(&base.$field); })*
            };
        }
        inherit!(
            bold, italic, underline, strike, script, size, family, color, highlight, hidden,
            capitals, language, align, spacing, before, after, left, right, first, page_break,
            contextual, number, level, role, borders
        );
        for (at, stop) in &base.stops {
            if self.stops.iter().all(|(own, _)| own != at) {
                self.stops.push((*at, *stop));
            }
        }
        self.lossy |= base.lossy;
    }

    pub fn style(&self) -> Style {
        let common = Style::default();
        Style {
            bold: self.bold.unwrap_or(false),
            italic: self.italic.unwrap_or(false),
            underline: self.underline.unwrap_or(false),
            strike: self.strike.unwrap_or(false),
            script: self.script.unwrap_or_default(),
            // Sin decir nada, Word usa Times New Roman de 10 puntos.
            size: self.size.unwrap_or(Size::from_points(10.0)),
            family: self.family.unwrap_or(Family::new("Times New Roman")),
            color: self.color.unwrap_or(common.color),
            highlight: self.highlight.unwrap_or(common.highlight),
        }
    }

    /// Sin la lista, que se completa aparte.
    pub fn format(&self) -> Format {
        Format {
            role: self.role.unwrap_or_default(),
            align: self.align.unwrap_or_default(),
            spacing: self.spacing.unwrap_or(100),
            before: self.before.unwrap_or_default(),
            after: self.after.unwrap_or_default(),
            left: self.left.unwrap_or_default(),
            right: self.right.unwrap_or_default(),
            first: self.first.unwrap_or_default(),
            page_break: self.page_break.unwrap_or(false),
            stops: Stops::new(self.stops.iter().filter_map(|(_, stop)| *stop)),
            ..Format::default()
        }
    }
}

/// Una medida en vigésimos de punto. En los archivos «estrictos» puede venir con su unidad.
pub(super) fn measure(value: &str) -> Option<Length> {
    let twips = value.parse().ok().filter(|v: &f32| v.is_finite());
    twips.map(from_twips).or_else(|| Length::parse(value))
}

/// Cuántos vigésimos de punto mide, sin redondear.
pub(super) fn number(node: &Node, name: &str) -> Option<f32> {
    let value: f32 = node.attribute(name)?.parse().ok()?;
    value.is_finite().then_some(value)
}

/// Un color escrito como «FF0000».
fn color(value: &str) -> Option<Color> {
    Color::parse(&format!("#{value}"))
}

/// Las tipografías del tema: la de los títulos y la del texto.
pub(super) type Theme = [Option<Family>; 2];

pub(super) fn read_theme(root: &Node) -> Theme {
    ["a:majorFont", "a:minorFont"].map(|name| {
        let latin = root.find(name)?.child("a:latin")?;
        let name = latin.attribute("typeface").filter(|n| !n.is_empty())?;
        Some(Family::new(name))
    })
}

/// Lo que dice un `w:rPr`.
pub(super) fn read_letters(node: &Node, theme: &Theme) -> Definition {
    let mut result = Definition::default();
    if let Some(fonts) = node.child("w:rFonts") {
        let name = |name| fonts.attribute(name).filter(|n| !n.is_empty());
        let themed = name("w:asciiTheme").or(name("w:hAnsiTheme"));
        let themed = themed.and_then(|t| theme[usize::from(!t.starts_with("major"))]);
        let named = name("w:ascii").or(name("w:hAnsi")).map(Family::new);
        result.family = themed.or(named);
    }
    result.bold = node.is_on("w:b");
    result.italic = node.is_on("w:i");
    let double = node.is_on("w:dstrike");
    result.strike = node.is_on("w:strike").or(double);
    result.lossy |= double == Some(true);
    if let Some(underline) = node.child("w:u") {
        let value = underline.attribute("w:val").unwrap_or("single");
        result.underline = Some(value != "none");
        result.lossy |= !matches!(value, "none" | "single" | "words");
    }
    result.script = node.value("w:vertAlign").map(|value| match value {
        "superscript" => Script::Super,
        "subscript" => Script::Sub,
        _ => Script::Normal,
    });
    let size = node.value("w:sz").and_then(|v| v.parse::<f32>().ok());
    if let Some(points) = size.map(|s| s / 2.0).filter(|p| *p > 0.0) {
        let limits = Size::MIN.points()..=Size::MAX.points();
        result.lossy |= !limits.contains(&points);
        result.size = Some(Size::from_points(points));
    }
    // El negro es también el color automático.
    let ink = |value: &str| color(value).filter(|c| *c != Color::BLACK);
    result.color = node.value("w:color").map(ink);
    let marked = node.value("w:highlight").map(|value| {
        let known = HIGHLIGHTS.iter().find(|(name, _)| *name == value);
        known.map(|(_, color)| *color)
    });
    let shade = node.child("w:shd").and_then(|s| s.attribute("w:fill"));
    result.highlight = marked.flatten().map(Some).or(shade.map(color)).or(marked);
    result.hidden = node.is_on("w:vanish");
    result.capitals = node.is_on("w:caps");
    result.lossy |= result.capitals == Some(true);
    for name in ["smallCaps", "outline", "shadow", "emboss", "imprint"] {
        result.lossy |= node.is_on(&format!("w:{name}")) == Some(true);
    }
    // Letras más juntas, más separadas o corridas. Hasta un punto casi no se nota, y los
    // títulos de Word vienen así.
    for (name, most) in [("w:spacing", 20.0), ("w:position", 0.0)] {
        let value = node.value(name).and_then(|v| v.parse::<f32>().ok());
        result.lossy |= value.is_some_and(|v| v.abs() > most);
    }
    result.lossy |= node.is_on("w:bdr") == Some(true);
    result.lossy |= node
        .value("w:w")
        .is_some_and(|v| v.trim_end_matches('%') != "100");
    result.language = node.value("w:lang").and_then(Language::new);
    result
}

/// Lo que dice un `w:pPr`, sin la marca del final.
pub(super) fn read_paragraph(node: &Node) -> Definition {
    let mut result = Definition::default();
    if let Some(value) = node.value("w:jc") {
        result.align = Some(match value {
            "center" => Align::Center,
            "right" | "end" => Align::Right,
            "both" | "distribute" => Align::Justify,
            _ => Align::Left,
        });
    }
    if let Some(spacing) = node.child("w:spacing") {
        let length = |name: &str| spacing.attribute(name).and_then(measure);
        // El automático es el de las páginas web: 14 puntos.
        let auto = |name: &str| {
            let on = matches!(spacing.attribute(name), Some("1" | "true" | "on"));
            on.then(|| from_twips(280.0))
        };
        result.before = auto("w:beforeAutospacing").or(length("w:before"));
        result.after = auto("w:afterAutospacing").or(length("w:after"));
        if let Some(line) = number(spacing, "w:line") {
            let fixed = matches!(spacing.attribute("w:lineRule"), Some("exact" | "atLeast"));
            if fixed {
                // Una altura fija: queda sencillo. «Al menos» 12 puntos casi nunca cambia nada.
                let least = spacing.attribute("w:lineRule") == Some("atLeast") && line <= 240.0;
                result.lossy |= !least;
                result.spacing = Some(100);
            } else {
                let percent = line / 2.4;
                let (min, max) = (*SPACING.start(), *SPACING.end());
                let near = percent.clamp(f32::from(min), f32::from(max));
                result.lossy |= near != percent;
                result.spacing = Some(near.round() as u16);
            }
        }
    }
    if let Some(indent) = node.child("w:ind") {
        let length = |names: [&str; 2]| {
            let mut values = names.iter().filter_map(|n| indent.attribute(n));
            values.next().and_then(measure)
        };
        result.left = length(["w:left", "w:start"]);
        result.right = length(["w:right", "w:end"]);
        let hanging = length(["w:hanging", "w:hanging"]).map(|l| Length::ZERO - l);
        result.first = hanging.or(length(["w:firstLine", "w:firstLine"]));
    }
    result.page_break = node.is_on("w:pageBreakBefore");
    result.contextual = node.is_on("w:contextualSpacing");
    if let Some(number) = node.child("w:numPr") {
        result.number = number.value("w:numId").map(str::to_owned);
        result.level = number.value("w:ilvl").and_then(|l| l.parse().ok());
    }
    if let Some(tabs) = node.child("w:tabs") {
        for tab in tabs.all("w:tab") {
            let Some(at) = tab.attribute("w:pos").and_then(measure) else {
                continue;
            };
            let kind = match tab.attribute("w:val") {
                Some("clear") => {
                    result.stops.push((at, None));
                    continue;
                }
                // Una línea vertical, que no detiene al texto.
                Some("bar") => {
                    result.lossy = true;
                    continue;
                }
                Some("center") => Kind::Center,
                Some("right" | "end") => Kind::Right,
                Some("decimal") => Kind::Decimal,
                _ => Kind::Left,
            };
            let leader = match tab.attribute("w:leader") {
                Some("dot" | "middleDot") => Leader::Dots,
                Some("hyphen") => Leader::Dashes,
                Some("underscore" | "heavy") => Leader::Line,
                _ => Leader::None,
            };
            result.stops.push((at, Some(Stop { at, kind, leader })));
        }
    }
    let borders = node
        .child("w:pBdr")
        .is_some_and(|b| b.children.iter().any(is_border));
    result.lossy |= borders || node.child("w:framePr").is_some() || has_shade(node);
    result
}

/// Si es una línea que se ve.
pub(super) fn is_border(node: &Node) -> bool {
    !matches!(node.attribute("w:val"), None | Some("nil" | "none"))
}

/// Si es fina, negra y continua, como las de este programa.
pub(super) fn is_common_border(node: &Node) -> bool {
    let thin = number(node, "w:sz").is_none_or(|s| s <= 8.0);
    let black = matches!(node.attribute("w:color"), None | Some("auto" | "000000"));
    thin && black && node.attribute("w:val") == Some("single")
}

/// Si tiene un fondo de color.
pub(super) fn has_shade(node: &Node) -> bool {
    let fill = node.child("w:shd").and_then(|s| s.attribute("w:fill"));
    fill.is_some_and(|f| !f.eq_ignore_ascii_case("auto") && !f.eq_ignore_ascii_case("ffffff"))
}

/// El estilo de este programa que corresponde a uno de Word. Los nombres de los que trae Word
/// se guardan siempre en inglés.
fn role(name: &str) -> Option<(Role, bool)> {
    let name = name.to_lowercase();
    match name.as_str() {
        "normal" => Some((Role::Text, true)),
        "title" => Some((Role::Title, true)),
        "subtitle" => Some((Role::Subtitle, true)),
        _ => {
            let level: u8 = name.strip_prefix("heading ")?.parse().ok()?;
            let known = (1..=Role::HEADINGS).contains(&level);
            let role = Role::Heading(level.clamp(1, Role::HEADINGS));
            Some((role, known))
        }
    }
}

/// Todos los estilos de un documento.
#[derive(Default)]
pub(super) struct Styles {
    /// Lo que vale si nadie dice otra cosa.
    defaults: Definition,
    /// Cada uno y el estilo del que hereda.
    all: HashMap<String, (Definition, Option<String>)>,
    /// El de los párrafos que no dicen ninguno.
    pub common: String,
}

impl Styles {
    pub fn read(root: &Node, theme: &Theme) -> Self {
        let mut result = Self::default();
        if let Some(defaults) = root.child("w:docDefaults") {
            let part = |outer, inner| defaults.child(outer).and_then(|d| d.child(inner));
            if let Some(letters) = part("w:rPrDefault", "w:rPr") {
                result.defaults.merge(&read_letters(letters, theme));
            }
            if let Some(paragraph) = part("w:pPrDefault", "w:pPr") {
                result.defaults.merge(&read_paragraph(paragraph));
            }
        }
        for node in root.all("w:style") {
            let Some(id) = node.attribute("w:styleId") else {
                continue;
            };
            let mut definition = Definition::default();
            if let Some(letters) = node.child("w:rPr") {
                definition.merge(&read_letters(letters, theme));
            }
            if let Some(paragraph) = node.child("w:pPr") {
                definition.merge(&read_paragraph(paragraph));
            }
            if let Some(table) = node.child("w:tblPr") {
                if let Some(borders) = table.child("w:tblBorders") {
                    definition.borders = Some(borders.children.iter().any(is_border));
                    let mut shown = borders.children.iter().filter(|b| is_border(b));
                    definition.lossy |= !shown.all(is_common_border);
                }
                definition.lossy |= has_shade(table);
            }
            let cell = node.child("w:tcPr");
            definition.lossy |= cell.is_some_and(has_shade);
            // Aspecto especial para la primera fila, las columnas pares…
            definition.lossy |= node.all("w:tblStylePr").any(|p| p.children.len() > 1);
            let paragraph = node.attribute("w:type") == Some("paragraph");
            if paragraph && let Some((role, known)) = node.value("w:name").and_then(role) {
                definition.role = Some(role);
                definition.lossy |= !known;
            }
            if paragraph && matches!(node.attribute("w:default"), Some("1" | "true" | "on")) {
                id.clone_into(&mut result.common);
            }
            let parent = node.value("w:basedOn").map(str::to_owned);
            result.all.insert(id.to_owned(), (definition, parent));
        }
        result
    }

    /// Lo que resulta de un estilo y los que hereda, sin lo que vale para todo el documento.
    pub fn resolve(&self, id: &str) -> Definition {
        let mut result = Definition::default();
        let mut next = Some(id.to_owned());
        // El límite es por si uno hereda de sí mismo.
        for _ in 0..50 {
            let Some((definition, parent)) = next.and_then(|n| self.all.get(&n)) else {
                break;
            };
            result.merge(definition);
            next = parent.clone();
        }
        result
    }

    pub fn defaults(&self) -> &Definition {
        &self.defaults
    }
}
