//! Lo que hace falta de CSS: las reglas, a qué se aplican y los valores que se entienden acá.

use crate::model::color::Color;
use crate::model::format::Length;
use scraper::{ElementRef, Selector};
use std::collections::HashMap;

/// Lo que dice de un elemento: cada propiedad y su valor.
#[derive(Clone, Default, Debug)]
pub struct Declarations(HashMap<String, String>);

impl Declarations {
    /// Suma otras, que mandan sobre las que ya estaban.
    pub fn add(&mut self, text: &str) {
        for part in split(text, ';') {
            let Some((name, value)) = part.split_once(':') else {
                continue;
            };
            let value = value.trim().trim_end_matches("!important").trim_end();
            let name = name.trim().to_lowercase();
            // Las que juntan varias cosas se separan ya: lo que venga después manda sobre cada una.
            match name.as_str() {
                "margin" => self.add_margins(value),
                "background" => {
                    self.0.insert("background-color".into(), value.into());
                }
                "font" => self.add_font(value),
                _ => {
                    self.0.insert(name, value.into());
                }
            }
        }
    }

    /// Van arriba y siguen como las agujas del reloj. Las que faltan son como la de enfrente.
    fn add_margins(&mut self, value: &str) {
        let parts: Vec<&str> = value.split_whitespace().collect();
        let order: [usize; 4] = match parts.len() {
            0 => return,
            1 => [0; 4],
            2 => [0, 1, 0, 1],
            3 => [0, 1, 2, 1],
            _ => [0, 1, 2, 3],
        };
        for (side, index) in ["top", "right", "bottom", "left"].into_iter().zip(order) {
            self.0.insert(format!("margin-{side}"), parts[index].into());
        }
    }

    /// Estilo, tamaño y tipografía.
    fn add_font(&mut self, value: &str) {
        let mut rest = value.trim();
        while let Some((word, after)) = rest.split_once(char::is_whitespace) {
            let size = word.split('/').next().unwrap_or_default();
            if font_size(size, 12.0).is_some() {
                self.0.insert("font-size".into(), size.into());
                self.0.insert("font-family".into(), after.trim().into());
                break;
            }
            let name = match word {
                "bold" | "bolder" | "600" | "700" | "800" | "900" => "font-weight",
                "italic" | "oblique" => "font-style",
                _ => "",
            };
            if !name.is_empty() {
                self.0.insert(name.into(), word.into());
            }
            rest = after.trim_start();
        }
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    /// Si vale esa palabra.
    pub fn is(&self, name: &str, value: &str) -> bool {
        self.get(name)
            .is_some_and(|v| v.eq_ignore_ascii_case(value))
    }
}

/// Divide sin cortar lo que está entre comillas o paréntesis.
fn split(text: &str, separator: char) -> impl Iterator<Item = &str> {
    let (mut quote, mut depth) = (None, 0_usize);
    text.split(move |c: char| {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (Some(_), _) => return false,
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.saturating_sub(1),
            _ => {}
        }
        quote.is_none() && depth == 0 && c == separator
    })
}

struct Rule {
    selector: Selector,
    /// Cuánto pesa contra otras reglas.
    weight: usize,
    declarations: String,
}

/// Las reglas de un documento.
#[derive(Default)]
pub struct Sheet {
    rules: Vec<Rule>,
    /// Los niveles de las listas de Word: «l0:level1».
    lists: HashMap<String, Declarations>,
}

/// Tope de reglas: una página web puede traer miles.
const MOST_RULES: usize = 3000;

impl Sheet {
    pub fn add(&mut self, text: &str) {
        let mut text = without_comments(text);
        text = text.replace("<!--", " ").replace("-->", " ");
        let mut rest = &text[..];
        while let Some(open) = rest.find(['{', ';']) {
            let prelude = rest[..open].trim();
            if rest[open..].starts_with(';') {
                rest = &rest[open + 1..];
                continue;
            }
            let body = &rest[open + 1..];
            let end = closing(body);
            let block = &body[..end];
            rest = body.get(end + 1..).unwrap_or_default();
            if let Some(list) = prelude.strip_prefix("@list") {
                let name = list.split_whitespace().next().unwrap_or_default();
                let known = self.lists.entry(name.to_lowercase()).or_default();
                known.add(block);
            } else if !prelude.starts_with('@') {
                self.add_rule(prelude, block);
            }
        }
        // Las que pesan lo mismo quedan en el orden en que vinieron.
        self.rules.sort_by_key(|r| r.weight);
    }

    fn add_rule(&mut self, selectors: &str, block: &str) {
        for selector in split(selectors, ',').map(str::trim) {
            if self.rules.len() >= MOST_RULES {
                return;
            }
            if let Ok(parsed) = Selector::parse(selector) {
                self.rules.push(Rule {
                    selector: parsed,
                    weight: weight(selector),
                    declarations: block.to_owned(),
                });
            }
        }
    }

    /// Todo lo que vale para un elemento, con lo que lleva puesto.
    pub fn declarations(&self, element: ElementRef) -> Declarations {
        let mut result = Declarations::default();
        for rule in &self.rules {
            if rule.selector.matches(&element) {
                result.add(&rule.declarations);
            }
        }
        if let Some(own) = element.attr("style") {
            result.add(own);
        }
        result
    }

    /// Lo que dice Word de un nivel de una lista.
    pub fn list_level(&self, list: &str, level: u8) -> Option<&Declarations> {
        self.lists.get(&format!("{list}:level{level}"))
    }
}

/// Aproximado: un nombre vale más que una clase, y una clase más que un elemento.
fn weight(selector: &str) -> usize {
    let ids = selector.matches('#').count();
    let classes = selector.matches(['.', '[', ':']).count();
    let words = selector.split([' ', '>', '+', '~']);
    let elements = words
        .filter(|w| w.starts_with(|c: char| c.is_ascii_alphabetic()))
        .count();
    ids * 10_000 + classes * 100 + elements
}

/// Dónde cierra la llave que ya se abrió.
fn closing(text: &str) -> usize {
    let mut depth = 0;
    for (i, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => return i,
            '}' => depth -= 1,
            _ => {}
        }
    }
    text.len()
}

fn without_comments(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("/*") {
        result += before;
        rest = after.split_once("*/").map_or("", |(_, after)| after);
    }
    result + rest
}

/// Una medida. Las relativas al tamaño de la letra necesitan saberlo, en puntos.
pub fn length(value: &str, font: f32) -> Option<Length> {
    let value = value.trim();
    if value == "0" {
        return Some(Length::ZERO);
    }
    points(value, font)
        .map(|points| Length::from_cm(points * 2.54 / 72.0))
        .or_else(|| Length::parse(value))
}

/// Lo mismo, en puntos y solo para las unidades que cambian con la letra.
fn points(value: &str, font: f32) -> Option<f32> {
    let split = value.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = value.split_at(split);
    let number: f32 = number.trim().parse().ok()?;
    let one = match unit {
        "em" => font,
        "rem" => 12.0,
        "ex" | "ch" => font / 2.0,
        _ => return None,
    };
    Some(number * one)
}

/// Un tamaño de letra en puntos; `parent` es el de afuera.
pub fn font_size(value: &str, parent: f32) -> Option<f32> {
    let value = value.trim();
    let named = match value {
        "xx-small" => 7.0,
        "x-small" => 7.5,
        "small" => 10.0,
        "medium" => 12.0,
        "large" => 13.5,
        "x-large" => 18.0,
        "xx-large" => 24.0,
        "smaller" => parent / 1.2,
        "larger" => parent * 1.2,
        _ => 0.0,
    };
    if named > 0.0 {
        return Some(named);
    }
    if let Some(percent) = value.strip_suffix('%') {
        return Some(parent * percent.trim().parse::<f32>().ok()? / 100.0);
    }
    if let Some(points) = value.strip_suffix("pt") {
        return points.trim().parse().ok().filter(|p| *p > 0.0);
    }
    let points = length(value, parent)?.points();
    // Los píxeles no suelen dar un tamaño justo: 13 son 9,75 puntos.
    let points = (points * 2.0).round() / 2.0;
    (points > 0.0).then_some(points)
}

/// Un color: `Some(None)` si es transparente, `None` si no se entiende.
pub fn color(value: &str) -> Option<Option<Color>> {
    let value = value.trim().to_lowercase();
    // En `background` puede venir con más cosas.
    let first = split(&value, ' ').next().unwrap_or_default();
    match first {
        "transparent" | "none" | "initial" | "unset" => return Some(None),
        "windowtext" | "black" | "auto" => return Some(Some(Color::BLACK)),
        "window" => return Some(Some(Color([255; 3]))),
        _ => {}
    }
    if let Some(hex) = first.strip_prefix('#') {
        let (r, g, b, alpha) = cssparser::color::parse_hash_color(hex.as_bytes()).ok()?;
        return Some((alpha > 0.1).then_some(Color([r, g, b])));
    }
    if let Some(inside) = first.strip_prefix("rgb") {
        let inside = inside.trim_start_matches('a');
        let inside = inside.strip_prefix('(')?.strip_suffix(')')?;
        let parts = inside.split([',', ' ', '/']).filter(|p| !p.is_empty());
        let number = |part: &str| match part.strip_suffix('%') {
            Some(percent) => percent.parse::<f32>().ok().map(|p| p * 2.55),
            None => part.parse::<f32>().ok(),
        };
        let parts: Vec<f32> = parts.map(number).collect::<Option<_>>()?;
        let [r, g, b, ref alpha @ ..] = parts[..] else {
            return None;
        };
        let visible = alpha.first().is_none_or(|a| *a > 0.1);
        return Some(visible.then_some(Color([r as u8, g as u8, b as u8])));
    }
    let (r, g, b) = cssparser::color::parse_named_color(first).ok()?;
    Some(Some(Color([r, g, b])))
}

/// Los nombres de una lista de tipografías, sin las comillas.
pub fn families(value: &str) -> impl Iterator<Item = &str> {
    split(value, ',').map(|name| name.trim().trim_matches(['"', '\'']).trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valores() {
        for (text, expected) in [
            ("#C00000", Some(Some([192, 0, 0]))),
            ("#f00", Some(Some([255, 0, 0]))),
            ("rgb(1, 2, 3)", Some(Some([1, 2, 3]))),
            ("rgba(1,2,3,0)", Some(None)),
            ("rgb(1 2 3 / 0.5)", Some(Some([1, 2, 3]))),
            ("yellow none repeat", Some(Some([255, 255, 0]))),
            ("windowtext", Some(Some([0, 0, 0]))),
            ("transparent", Some(None)),
            ("var(--x)", None),
            ("", None),
        ] {
            assert_eq!(color(text), expected.map(|c| c.map(Color)), "{text}");
        }
        for (text, expected) in [
            ("11.0pt", Some(11.0)),
            ("16px", Some(12.0)),
            ("13px", Some(10.0)),
            ("1.5em", Some(30.0)),
            ("50%", Some(10.0)),
            ("medium", Some(12.0)),
            ("0", None),
            ("inherit", None),
        ] {
            assert_eq!(font_size(text, 20.0), expected, "{text}");
        }
        let cm = |text| length(text, 10.0).map(Length::cm);
        assert_eq!(cm("0"), Some(0.0));
        assert_eq!(cm("36pt"), Some(1.27));
        assert_eq!(cm("auto"), None);
        assert!((cm("2em").unwrap() - 0.706).abs() < 0.001);
    }

    #[test]
    fn declaraciones() {
        let parse = |text: &str| {
            let mut result = Declarations::default();
            result.add(text);
            result
        };
        let d = parse("margin:1cm 2cm 3cm; background: url(\"data:a;b\") ; Color : red !important");
        let sides = ["top", "right", "bottom", "left"].map(|s| d.get(&format!("margin-{s}")));
        assert_eq!(sides, ["1cm", "2cm", "3cm", "2cm"].map(Some));
        assert_eq!(d.get("background-color"), Some("url(\"data:a;b\")"));
        assert_eq!(d.get("color"), Some("red"));
        let font = parse("font: italic bold 12px/30px \"Open Sans\", serif");
        assert_eq!(font.get("font-size"), Some("12px"));
        assert_eq!(font.get("font-weight"), Some("bold"));
        assert_eq!(font.get("font-family"), Some("\"Open Sans\", serif"));
    }

    #[test]
    fn reglas() {
        let html = scraper::Html::parse_document(
            r#"<p id=a class="x y" style="top:4"><b>z</b></p><div class=x></div>"#,
        );
        let mut sheet = Sheet::default();
        sheet.add(
            "<!-- /* nota { */ @font-face {font-family:A;} @page Uno {size:1; @top {a:b} }
            #a { left: 9 } p.x, li.x { left: 3; right: 3; top: 3 } p { left: 1; bottom: 1 }
            .x { color: red } @list l0:level2 { mso-level-text: o; } @import 'x'; b { left: 7 } -->",
        );
        let find = |s: &str| {
            let selector = Selector::parse(s).unwrap();
            sheet.declarations(html.select(&selector).next().unwrap())
        };
        let p = find("p");
        let get = |name| p.get(name);
        assert_eq!(
            ["left", "right", "top", "bottom", "color"].map(get),
            ["9", "3", "4", "1", "red"].map(Some)
        );
        assert_eq!(find("div").get("left"), None);
        assert_eq!(find("b").get("left"), Some("7"));
        let level = sheet.list_level("l0", 2).unwrap();
        assert_eq!(level.get("mso-level-text"), Some("o"));
    }
}
