//! Preferencias que se recuerdan entre sesiones.

use super::document::{MAX_ZOOM, MIN_ZOOM};
use super::themes::ThemeChoice;

/// Cuántos documentos se ofrecen para volver a abrir.
const RECENT: usize = 12;

#[derive(Clone, PartialEq, Debug)]
pub struct Preferences {
    pub theme: ThemeChoice,
    pub zoom: f32,
    /// Ubicación de los últimos documentos, del más nuevo al más viejo.
    pub recent: Vec<String>,
}

impl Preferences {
    /// Las lee con `get`, que devuelve el valor guardado con cada nombre.
    pub fn load(get: impl Fn(&str) -> Option<String>) -> Self {
        Self {
            theme: ThemeChoice::from_id(get("tema").as_deref().unwrap_or_default()),
            zoom: get("zoom")
                .and_then(|z| z.parse().ok())
                .filter(|z| (MIN_ZOOM..=MAX_ZOOM).contains(z))
                .unwrap_or(1.0),
            recent: get("recientes")
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default(),
        }
    }

    /// Las guarda con `set`, que recibe el nombre y el valor de cada una.
    pub fn store(&self, mut set: impl FnMut(&str, String)) {
        set("tema", self.theme.id().into());
        set("zoom", self.zoom.to_string());
        set(
            "recientes",
            serde_json::to_string(&self.recent).unwrap_or_default(),
        );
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
