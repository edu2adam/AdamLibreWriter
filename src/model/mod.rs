//! Modelo: los documentos abiertos y el estado del programa. No sabe cómo se dibuja.

pub mod document;
pub mod editor;
pub mod file;
pub mod fonts;
mod history;
pub mod layout;
pub mod odt;
pub mod pdf;
pub mod preferences;
pub mod tabs;
pub mod text;
pub mod themes;

use eframe::egui::Id;
use preferences::Preferences;
use tabs::Tabs;

/// Qué quedó en suspenso hasta decidir qué hacer con los cambios sin guardar.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Leave {
    /// Cerrar esa pestaña.
    Tab(Id),
    /// Cerrar el programa.
    App,
}

pub struct Model {
    pub tabs: Tabs,
    pub preferences: Preferences,
    pub leaving: Option<Leave>,
    /// Título y explicación de un problema.
    pub error: Option<(&'static str, String)>,
    /// Aviso breve, y hasta cuándo se muestra.
    pub notice: Option<(String, f64)>,
    pub show_about: bool,
    /// Lo que se está componiendo con el teclado del sistema (por ejemplo, un acento que
    /// espera su letra). Todavía no es parte del texto.
    pub composing: String,
}

impl Model {
    pub fn new(preferences: Preferences) -> Self {
        Self {
            tabs: Tabs::default(),
            preferences,
            leaving: None,
            error: None,
            notice: None,
            show_about: false,
            composing: String::new(),
        }
    }

    /// Hay un diálogo abierto: el teclado no escribe en el documento.
    pub fn is_asking(&self) -> bool {
        self.leaving.is_some() || self.error.is_some() || self.show_about
    }
}
