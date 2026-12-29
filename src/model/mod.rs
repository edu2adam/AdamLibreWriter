//! Modelo: los documentos abiertos y el estado del programa. No sabe cómo se dibuja.

pub mod color;
pub mod document;
pub mod docx;
pub mod drawing;
pub mod editor;
pub mod file;
pub mod fonts;
pub mod format;
mod history;
pub mod html;
pub mod import;
pub mod layout;
pub mod list;
pub mod odt;
pub mod page;
pub mod pasting;
pub mod pdf;
pub mod picture;
pub mod preferences;
pub mod printing;
pub mod recovery;
pub mod role;
pub mod search;
pub mod spelling;
pub mod stops;
pub mod symbols;
pub mod table;
pub mod tabs;
pub mod text;
pub mod themes;

use editor::Brush;
use eframe::egui::Id;
use page::Part;
use preferences::Preferences;
use printing::Printing;
use recovery::Found;
use search::Query;
use std::ops::Range;
use tabs::Tabs;
use text::Position;

/// Qué quedó en suspenso hasta decidir qué hacer con los cambios sin guardar.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Leave {
    /// Cerrar esa pestaña.
    Tab(Id),
    /// Cerrar el programa.
    App,
}

/// La barra de buscar y reemplazar.
#[derive(Default)]
pub struct Search {
    pub open: bool,
    /// También muestra lo de reemplazar.
    pub replacing: bool,
    pub query: Query,
    pub replacement: String,
    /// Dónde aparece lo que se busca, en la parte en la que se está escribiendo.
    pub found: Vec<Range<Position>>,
    /// De qué documento, y de qué momento, es lo encontrado.
    pub place: Option<(Id, Part, u64, Query)>,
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
    /// Lo que quedó sin guardar de una vez en que el programa se cerró de golpe.
    pub found: Vec<Found>,
    /// El diálogo de imprimir, si está abierto.
    pub printing: Option<Printing>,
    /// El documento a la vista tiene su copia de recuperación al día.
    pub copied: bool,
    pub search: Search,
    /// El aspecto que se está copiando, y si sirve para más de una vez.
    pub brush: Option<(Brush, bool)>,
    /// Está abierto el panel de los símbolos.
    pub symbols: bool,
    /// Está abierta la barra para corregir la ortografía.
    pub reviewing: bool,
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
            found: Vec::new(),
            printing: None,
            copied: false,
            search: Search::default(),
            brush: None,
            symbols: false,
            reviewing: false,
            composing: String::new(),
        }
    }

    /// Hay un diálogo abierto: el teclado no escribe en el documento.
    pub fn is_asking(&self) -> bool {
        self.leaving.is_some()
            || self.error.is_some()
            || self.show_about
            || !self.found.is_empty()
            || self.printing.is_some()
    }
}
