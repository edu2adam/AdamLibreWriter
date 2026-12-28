//! Un documento abierto: su texto, de qué archivo es y cómo se lo está viendo.

use super::editor::Editor;
use super::file::{Stamp, stamp};
use super::odt::{self, Lost};
use super::text::Text;
use eframe::egui::Id;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const MIN_ZOOM: f32 = 0.25;
pub const MAX_ZOOM: f32 = 5.0;

pub struct OpenDocument {
    id: Id,
    pub name: String,
    /// Sin archivo todavía si es nuevo.
    pub path: Option<PathBuf>,
    /// Tamaño y fecha al leerlo, para no pisar cambios hechos por otro programa.
    pub stamp: Option<Stamp>,
    pub editor: Editor,
    /// Lo que tenía el archivo y este programa todavía no maneja: se perdería al guardar.
    pub lost: Vec<Lost>,
    /// Se eligió no guardar sus cambios al cerrar.
    pub abandoned: bool,
}

impl OpenDocument {
    pub fn new(name: String) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            id: Id::unique(("documento", NEXT.fetch_add(1, Ordering::Relaxed))),
            name,
            path: None,
            stamp: None,
            editor: Editor::new(Text::default()),
            lost: Vec::new(),
            abandoned: false,
        }
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let stamp = stamp(path);
        let data = std::fs::read(path).map_err(|e| format!("No se pudo leer el archivo: {e}"))?;
        let read = odt::read(&data)?;
        Ok(Self {
            path: Some(path.to_owned()),
            stamp,
            editor: Editor::new(read.text),
            lost: read.lost,
            ..Self::new(file_name(path))
        })
    }

    pub fn id(&self) -> Id {
        self.id
    }

    pub fn is_modified(&self) -> bool {
        self.editor.is_modified()
    }

    /// Nuevo y sin tocar: se puede reemplazar por el que se abra.
    pub fn is_untouched(&self) -> bool {
        self.path.is_none() && !self.editor.can_undo() && !self.editor.can_redo()
    }

    /// El nombre sin «.odt».
    pub fn title(&self) -> &str {
        let stem = Path::new(&self.name).file_stem();
        stem.and_then(|s| s.to_str()).unwrap_or(&self.name)
    }

    /// Queda guardado en ese archivo.
    pub fn saved_as(&mut self, path: PathBuf) {
        self.name = file_name(&path);
        self.stamp = stamp(&path);
        self.path = Some(path);
        self.lost.clear();
        self.editor.mark_saved();
    }
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}
