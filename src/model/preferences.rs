//! Preferencias que se recuerdan entre sesiones.

use super::color::Color;
use super::document::{MAX_ZOOM, MIN_ZOOM};
use super::spelling::{Language, Spelling};
use super::themes::ThemeChoice;

/// Cuántos documentos se ofrecen para volver a abrir.
const RECENT: usize = 12;
/// Y cuántos símbolos.
const SYMBOLS: usize = 16;

#[derive(Clone, PartialEq, Debug)]
pub struct Preferences {
    pub theme: ThemeChoice,
    pub zoom: f32,
    /// Últimos colores elegidos para la letra y para resaltar.
    pub ink: Color,
    pub highlight: Color,
    pub spelling: Spelling,
    /// Guardar solos los documentos que ya tienen un archivo.
    pub autosave: bool,
    /// Mostrar las reglas.
    pub ruler: bool,
    /// Mostrar los espacios, las tabulaciones y los saltos.
    pub marks: bool,
    /// Los últimos símbolos insertados, del más nuevo al más viejo.
    pub symbols: Vec<char>,
    /// Ubicación de los últimos documentos, del más nuevo al más viejo.
    pub recent: Vec<String>,
}

impl Preferences {
    /// Las lee con `get`, que devuelve el valor guardado con cada nombre.
    pub fn load(get: impl Fn(&str) -> Option<String>) -> Self {
        let color = |key: &str, common| {
            let saved = get(key).and_then(|c| Color::parse(&c));
            saved.unwrap_or(common)
        };
        Self {
            theme: ThemeChoice::from_id(get("tema").as_deref().unwrap_or_default()),
            zoom: get("zoom")
                .and_then(|z| z.parse().ok())
                .filter(|z| (MIN_ZOOM..=MAX_ZOOM).contains(z))
                .unwrap_or(1.0),
            ink: color("color", Color([192, 0, 0])),
            highlight: color("resaltado", Color([255, 255, 0])),
            spelling: Spelling {
                on: get("corrector").is_none_or(|on| on != "false"),
                language: get("idioma")
                    .and_then(|l| Language::new(&l))
                    .unwrap_or_else(Language::of_system),
                words: get("palabras")
                    .and_then(|text| serde_json::from_str(&text).ok())
                    .unwrap_or_default(),
                ignored: Default::default(),
            },
            autosave: get("guardado_automatico").is_some_and(|on| on == "true"),
            ruler: get("regla").is_none_or(|on| on != "false"),
            marks: get("marcas").is_some_and(|on| on == "true"),
            symbols: get("simbolos").map_or_else(Vec::new, |text| text.chars().collect()),
            recent: get("recientes")
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default(),
        }
    }

    /// Las guarda con `set`, que recibe el nombre y el valor de cada una.
    pub fn store(&self, mut set: impl FnMut(&str, String)) {
        set("tema", self.theme.id().into());
        set("zoom", self.zoom.to_string());
        set("color", self.ink.to_string());
        set("resaltado", self.highlight.to_string());
        set("guardado_automatico", self.autosave.to_string());
        set("regla", self.ruler.to_string());
        set("marcas", self.marks.to_string());
        set("simbolos", self.symbols.iter().collect());
        set("corrector", self.spelling.on.to_string());
        set("idioma", self.spelling.language.code().into());
        set(
            "palabras",
            serde_json::to_string(&self.spelling.words).unwrap_or_default(),
        );
        set(
            "recientes",
            serde_json::to_string(&self.recent).unwrap_or_default(),
        );
    }

    /// Pone un símbolo primero entre los últimos usados.
    pub fn remember_symbol(&mut self, ch: char) {
        self.symbols.retain(|c| *c != ch);
        self.symbols.insert(0, ch);
        self.symbols.truncate(SYMBOLS);
    }

    /// Pone un documento primero en la lista de recientes.
    pub fn remember(&mut self, location: String) {
        self.forget(&location);
        if !location.is_empty() {
            self.recent.insert(0, location);
            self.recent.truncate(RECENT);
        }
    }

    pub fn forget(&mut self, location: &str) {
        self.recent.retain(|l| l != location);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn guardar_y_leer() {
        let mut original = Preferences::load(|_| None);
        assert_eq!((original.zoom, original.theme), (1.0, ThemeChoice::System));
        original.theme = ThemeChoice::from_id("nord");
        original.zoom = 1.5;
        original.ink = Color([1, 2, 3]);
        original.spelling.on = false;
        original.autosave = true;
        original.ruler = false;
        original.marks = true;
        for ch in "€→\u{a0}€".chars() {
            original.remember_symbol(ch);
        }
        assert_eq!(original.symbols, ['€', '\u{a0}', '→']);
        original.spelling.language = Language::new("fr-FR").unwrap();
        original.spelling.words.insert("ñandubay".into());
        for i in 0..20 {
            original.remember(format!("C:\\Año {i}.odt"));
        }
        original.remember("C:\\Año 15.odt".into());
        assert_eq!(original.recent.len(), RECENT);
        assert_eq!(original.recent[..2], ["C:\\Año 15.odt", "C:\\Año 19.odt"]);
        let mut saved = HashMap::new();
        original.store(|key, value| {
            saved.insert(key.to_owned(), value);
        });
        assert_eq!(Preferences::load(|key| saved.get(key).cloned()), original);
        assert_eq!(Preferences::load(|_| Some("999".into())).zoom, 1.0);
    }
}
