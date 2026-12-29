//! Los estilos de un .odt: lo que dice cada uno, y cómo se juntan con los que heredan.

use super::*;

/// Tamaño de letra, como puede venir en el archivo.
#[derive(Clone, Copy)]
pub(super) enum FontSize {
    Points(f32),
    /// En relación al del estilo del que deriva.
    Relative(f32),
}

impl FontSize {
    fn parse(value: &str) -> Option<Self> {
        let split = value.find(|c: char| c.is_alphabetic() || c == '%')?;
        let (number, unit) = value.split_at(split);
        let number: f32 = number.trim().parse().ok()?;
        let points = match unit {
            "%" => return Some(Self::Relative(number / 100.0)),
            "pt" => 1.0,
            "pc" => 12.0,
            "px" => 0.75,
            "in" => 72.0,
            "cm" => 72.0 / 2.54,
            "mm" => 72.0 / 25.4,
            _ => return None,
        };
        Some(Self::Points(number * points))
    }

    /// El que resulta si el del estilo del que deriva es `base`.
    fn over(self, base: Self) -> Self {
        match (self, base) {
            (Self::Points(_), _) => self,
            (Self::Relative(a), Self::Points(b)) => Self::Points(a * b),
            (Self::Relative(a), Self::Relative(b)) => Self::Relative(a * b),
        }
    }

    fn resolve(self, base: Size) -> Size {
        match self.over(Self::Points(base.points())) {
            Self::Points(points) | Self::Relative(points) => Size::from_points(points),
        }
    }
}

/// Lo que define un estilo. Lo que no dice, lo toma del estilo del que deriva.
#[derive(Clone, Default)]
pub(super) struct Definition {
    pub parent: Option<String>,
    /// Lo creó el programa para un formato puesto a mano; no es uno de los comunes.
    pub automatic: bool,
    pub role: Option<Role>,
    pub page_break: Option<bool>,
    /// Hoja que empieza a usar.
    pub master: Option<String>,
    /// Tabulaciones propias, medidas desde donde diga el archivo.
    pub stops: Option<Vec<Stop>>,
    /// Ancho de una tabla o de una columna.
    pub width: Option<Length>,
    /// Ancho de una columna en proporción a las otras de su tabla.
    pub relative: Option<f32>,
    /// Si una celda tiene bordes.
    pub borders: Option<bool>,
    pub language: Option<Language>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub size: Option<FontSize>,
    pub family: Option<Family>,
    pub strike: Option<bool>,
    pub script: Option<Script>,
    /// El automático es `Some(None)`.
    pub color: Option<Option<Color>>,
    pub highlight: Option<Option<Color>>,
    pub align: Option<Align>,
    pub spacing: Option<u16>,
    pub before: Option<Length>,
    pub after: Option<Length>,
    pub left: Option<Length>,
    pub right: Option<Length>,
    pub first: Option<Length>,
    /// Tiene algo que este programa no muestra.
    pub lossy: bool,
}

impl Definition {
    /// El estilo que resulta si se aplica sobre `base`.
    pub fn over(&self, base: Style) -> Style {
        Style {
            bold: self.bold.unwrap_or(base.bold),
            italic: self.italic.unwrap_or(base.italic),
            underline: self.underline.unwrap_or(base.underline),
            strike: self.strike.unwrap_or(base.strike),
            script: self.script.unwrap_or(base.script),
            size: self.size.map_or(base.size, |s| s.resolve(base.size)),
            family: self.family.unwrap_or(base.family),
            color: self.color.unwrap_or(base.color),
            highlight: self.highlight.unwrap_or(base.highlight),
        }
    }

    /// Sin las sangrías de las listas, que dependen del nivel.
    pub fn format(&self) -> Format {
        let common = Format::default();
        Format {
            role: self.role.unwrap_or_default(),
            page_break: self.page_break.unwrap_or(false),
            list: None,
            cell: None,
            align: self.align.unwrap_or(common.align),
            spacing: self.spacing.unwrap_or(common.spacing),
            before: self.before.unwrap_or(common.before).max(Length::ZERO),
            after: self.after.unwrap_or(common.after).max(Length::ZERO),
            left: self.left.unwrap_or(common.left),
            right: self.right.unwrap_or(common.right),
            first: self.first.unwrap_or(common.first),
            stops: Stops::new(self.stops.iter().flatten().copied()),
        }
    }
}

pub(super) fn merge(result: &mut Definition, base: &Definition) {
    result.bold = result.bold.or(base.bold);
    result.italic = result.italic.or(base.italic);
    result.underline = result.underline.or(base.underline);
    result.strike = result.strike.or(base.strike);
    result.script = result.script.or(base.script);
    result.size = match (result.size, base.size) {
        (Some(own), Some(base)) => Some(own.over(base)),
        (own, base) => own.or(base),
    };
    result.family = result.family.or(base.family);
    result.color = result.color.or(base.color);
    result.highlight = result.highlight.or(base.highlight);
    result.align = result.align.or(base.align);
    result.spacing = result.spacing.or(base.spacing);
    result.before = result.before.or(base.before);
    result.after = result.after.or(base.after);
    result.left = result.left.or(base.left);
    result.right = result.right.or(base.right);
    result.first = result.first.or(base.first);
    result.role = result.role.or(base.role);
    result.page_break = result.page_break.or(base.page_break);
    result.master = result.master.take().or_else(|| base.master.clone());
    if result.stops.is_none() {
        result.stops.clone_from(&base.stops);
    }
    result.width = result.width.or(base.width);
    result.relative = result.relative.or(base.relative);
    result.borders = result.borders.or(base.borders);
    result.language = result.language.or(base.language);
    result.lossy |= base.lossy;
}

/// La primera de una lista como «'Open Sans', Arial, sans-serif». LibreOffice puede agregar,
/// después de «:», opciones que acá no se usan.
pub(super) fn first_family(list: &str) -> Family {
    let first = list.split([',', ';']).next().unwrap_or_default();
    let first = first.split(':').next().unwrap_or_default().trim();
    Family::new(first.trim_matches(['\'', '"']))
}

/// Anota lo que dice de las letras un elemento de propiedades.
pub(super) fn define_text(style: &mut Definition, e: &BytesStart, fonts: &HashMap<String, Family>) {
    // El negro es también el color automático.
    let ink = |value: &str| Color::parse(value).filter(|c| *c != Color::BLACK);
    if let Some(language) = attribute(e, "fo:language")
        && !matches!(language.as_str(), "none" | "zxx")
    {
        let country = attribute(e, "fo:country").unwrap_or_default();
        style.language = Language::new(&format!("{language}-{country}"));
    }
    for a in e.attributes().flatten() {
        let Ok(value) = a.normalized_value(XmlVersion::Explicit1_0) else {
            continue;
        };
        let value = value.as_ref();
        match a.key.as_ref() {
            b"fo:font-weight" => {
                // También puede ser un número: 400 es normal y 700, negrita.
                let bold = value == "bold" || value.parse::<u32>().is_ok_and(|w| w >= 600);
                style.bold = Some(bold);
            }
            b"fo:font-style" => style.italic = Some(matches!(value, "italic" | "oblique")),
            b"style:text-underline-style" => {
                style.underline = Some(value != "none");
                style.lossy |= !matches!(value, "none" | "solid");
            }
            b"style:text-underline-type" | b"style:text-line-through-type" => {
                style.lossy |= value == "double";
            }
            b"style:text-underline-color" => style.lossy |= value != "font-color",
            b"fo:font-size" => {
                style.size = FontSize::parse(value).or(style.size);
                // Más grande o más chico de lo que se puede usar acá.
                let limits = Size::MIN.points()..=Size::MAX.points();
                style.lossy |=
                    matches!(style.size, Some(FontSize::Points(p)) if !limits.contains(&p));
            }
            b"style:font-name" => {
                let known = fonts.get(value).copied();
                style.family = Some(known.unwrap_or_else(|| first_family(value)));
            }
            // Si están las dos formas, vale la anterior.
            b"fo:font-family" if style.family.is_none() => {
                style.family = Some(first_family(value));
            }
            b"style:text-line-through-style" => style.strike = Some(value != "none"),
            b"style:text-position" => {
                let (script, exact) = parse_position(value);
                style.script = Some(script);
                style.lossy |= !exact;
            }
            b"fo:color" if style.color.is_none() => style.color = Some(ink(value)),
            b"style:use-window-font-color" if value == "true" => style.color = Some(None),
            b"fo:background-color" => style.highlight = Some(Color::parse(value)),
            b"fo:font-variant" | b"fo:text-transform" => {
                style.lossy |= !matches!(value, "normal" | "none");
            }
            b"fo:letter-spacing" => style.lossy |= value != "normal" && !is_zero(value),
            _ => {}
        }
    }
}

/// Superíndice o subíndice, y si es igual a los de este programa. Viene como «super 58%» o
/// con la altura en porcentaje, «33% 58%».
fn parse_position(value: &str) -> (Script, bool) {
    let mut parts = value.split_whitespace();
    let rise = parts.next().unwrap_or_default();
    let percent = |v: &str| v.trim_end_matches('%').parse::<f32>().ok();
    let size = parts.next().and_then(percent).unwrap_or(100.0);
    let common = (size - 100.0 * Script::SCALE).abs() < 1.0;
    match (rise, percent(rise)) {
        ("super", _) => (Script::Super, common),
        ("sub", _) => (Script::Sub, common),
        (_, Some(rise)) if rise > 0.0 => (Script::Super, common && (rise - 33.5).abs() < 1.0),
        (_, Some(rise)) if rise < 0.0 => (Script::Sub, common && (rise + 8.0).abs() < 1.0),
        _ => (Script::Normal, (size - 100.0).abs() < 1.0),
    }
}

pub(super) fn is_zero(value: &str) -> bool {
    Length::parse(value).is_some_and(|l| l == Length::ZERO)
}

/// Lo mismo, de los párrafos.
pub(super) fn define_paragraph(style: &mut Definition, e: &BytesStart) {
    for a in e.attributes().flatten() {
        let Ok(value) = a.normalized_value(XmlVersion::Explicit1_0) else {
            continue;
        };
        let value = value.as_ref();
        let length = Length::parse(value);
        match a.key.as_ref() {
            b"fo:text-align" => {
                style.align = Some(match value {
                    "center" => Align::Center,
                    "end" | "right" => Align::Right,
                    "justify" => Align::Justify,
                    _ => Align::Left,
                });
            }
            b"fo:line-height" => {
                let percent = value.strip_suffix('%').and_then(|v| v.parse::<f32>().ok());
                match percent {
                    Some(percent) => {
                        let (min, max) = (*SPACING.start(), *SPACING.end());
                        let near = percent.clamp(f32::from(min), f32::from(max));
                        style.spacing = Some(near.round() as u16);
                        style.lossy |= near != percent;
                    }
                    // Una altura fija.
                    None => style.lossy |= value != "normal",
                }
            }
            b"style:line-height-at-least" | b"style:line-spacing" => {
                style.lossy |= !is_zero(value);
            }
            b"fo:margin" => {
                for side in [
                    &mut style.before,
                    &mut style.after,
                    &mut style.left,
                    &mut style.right,
                ] {
                    *side = side.or(length);
                }
            }
            b"fo:margin-top" => style.before = length.or(style.before),
            b"fo:margin-bottom" => style.after = length.or(style.after),
            b"fo:margin-left" => style.left = length.or(style.left),
            b"fo:margin-right" => style.right = length.or(style.right),
            b"fo:text-indent" => style.first = length.or(style.first),
            b"style:contextual-spacing" => style.lossy |= value == "true",
            b"fo:background-color" => style.lossy |= value != "transparent",
            b"fo:border" | b"fo:border-top" | b"fo:border-bottom" | b"fo:border-left"
            | b"fo:border-right" => style.lossy |= value != "none",
            b"fo:break-before" => {
                style.page_break = Some(value == "page");
                style.lossy |= value == "column";
            }
            b"fo:break-after" => style.lossy |= value != "auto",
            _ => {}
        }
    }
}

/// Una tabulación, y si es igual a las de este programa.
pub(super) fn read_stop(e: &BytesStart) -> Option<(Stop, bool)> {
    let at = attribute(e, "style:position").and_then(|p| Length::parse(&p))?;
    let char = |name| attribute(e, name).and_then(|c| c.chars().next());
    let (kind, common) = match attribute(e, "style:type").as_deref() {
        Some("center") => (Kind::Center, true),
        Some("right") => (Kind::Right, true),
        Some("char") => {
            let point = char("style:char").is_none_or(|c| matches!(c, ',' | '.'));
            (Kind::Decimal, point)
        }
        _ => (Kind::Left, true),
    };
    let style = attribute(e, "style:leader-style").unwrap_or_default();
    let (leader, same) = match (style.as_str(), char("style:leader-text")) {
        ("none", _) | ("", None | Some(' ')) => (Leader::None, true),
        (_, Some('.' | '·')) | ("dotted", None) => (Leader::Dots, true),
        (_, Some('-')) | ("dash", None) => (Leader::Dashes, true),
        (_, Some('_')) | ("solid", None) => (Leader::Line, true),
        _ => (Leader::Dots, false),
    };
    Some((Stop { at, kind, leader }, common && same))
}

/// Lo que dice de una tabla, de una de sus columnas o de una de sus celdas.
pub(super) fn define_table(style: &mut Definition, name: &[u8], e: &BytesStart) {
    let length = |name: &str| attribute(e, name).and_then(|v| Length::parse(&v));
    let shown = |name: &str, none: &str| attribute(e, name).is_some_and(|v| v != none);
    style.lossy |= shown("fo:background-color", "transparent");
    match name {
        b"style:table-properties" => {
            style.width = length("style:width");
            if let Some(value) = attribute(e, "fo:break-before") {
                style.page_break = Some(value == "page");
            }
            let align = attribute(e, "table:align");
            style.lossy |= matches!(align.as_deref(), Some("center" | "right"));
            style.lossy |= align.as_deref() != Some("margins")
                && length("fo:margin-left").is_some_and(|l| l.cm().abs() > 0.25);
        }
        b"style:table-column-properties" => {
            style.width = length("style:column-width");
            let relative = attribute(e, "style:rel-column-width");
            let relative = relative.and_then(|r| r.trim_end_matches('*').parse().ok());
            style.relative = relative.filter(|r: &f32| r.is_finite() && *r > 0.0);
        }
        b"style:table-row-properties" => {
            // Una fila más alta que su texto.
            let tall = |name: &str| length(name).is_some_and(|l| l.cm() > 1.0);
            style.lossy |= tall("style:min-row-height") || tall("style:row-height");
        }
        b"style:table-cell-properties" => {
            let mut borders = false;
            for side in ["", "-top", "-bottom", "-left", "-right"] {
                let Some(border) = attribute(e, &format!("fo:border{side}")) else {
                    continue;
                };
                if border == "none" || border.is_empty() {
                    continue;
                }
                borders = true;
                // Finos, negros y continuos son los de este programa.
                let mut parts = border.split_whitespace();
                let width = parts.next().and_then(Length::parse);
                let common = width.is_some_and(|w| w.points() <= 1.05)
                    && parts.next() == Some("solid")
                    && parts.next().and_then(Color::parse) == Some(Color::BLACK);
                style.lossy |= !common;
            }
            style.borders = Some(borders);
            let align = attribute(e, "style:vertical-align");
            style.lossy |= matches!(align.as_deref(), Some("middle" | "bottom"));
        }
        _ => {}
    }
}

/// Lo que dice de una imagen o un cuadro.
pub(super) fn define_graphic(style: &mut Definition, e: &BytesStart) {
    let shown = |name: &str, none: &str| attribute(e, name).is_some_and(|v| v != none);
    style.lossy |= shown("fo:border", "none") || shown("style:mirror", "none");
    // Recortada.
    style.lossy |= attribute(e, "fo:clip").is_some_and(|clip| {
        let sides = clip.trim_start_matches("rect(").trim_end_matches(')');
        let mut sides = sides.split([',', ' ']).filter(|s| !s.is_empty());
        clip != "auto" && !sides.all(|s| s == "auto" || is_zero(s))
    });
}
