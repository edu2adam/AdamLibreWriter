//! Un documento abierto: su texto, de qué archivo es y cómo se lo está viendo.

use super::editor::Editor;
use super::file::{Format, Stamp, read, stamp};
use super::import::Lost;
use super::page::{Document, Page};
use super::spelling::Language;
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
    /// No se pudo guardar solo: no se vuelve a intentar hasta que lo guarde el usuario.
    pub stuck: bool,
}

impl OpenDocument {
    pub fn new(name: String, language: Language) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            id: Id::unique(("documento", NEXT.fetch_add(1, Ordering::Relaxed))),
            name,
            path: None,
            stamp: None,
            editor: Editor::new(Document {
                page: Page {
                    language,
                    ..Page::default()
                },
                ..Document::default()
            }),
            lost: Vec::new(),
            abandoned: false,
            stuck: false,
        }
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let stamp = stamp(path);
        let data = std::fs::read(path).map_err(|e| format!("No se pudo leer el archivo: {e}"))?;
        let read = read(path, &data)?;
        Ok(Self {
            path: Some(path.to_owned()),
            stamp,
            editor: Editor::new(read.document),
            lost: read.lost,
            ..Self::new(file_name(path), Language::default())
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
        self.path.is_none()
            && !self.is_modified()
            && !self.editor.can_undo()
            && !self.editor.can_redo()
    }

    /// En qué formato se guarda, si se puede guardar en el mismo archivo.
    pub fn format(&self) -> Option<Format> {
        let path = self.path.as_deref().filter(|_| self.lost.is_empty());
        path.and_then(Format::of)
    }

    /// Otro programa cambió, movió o borró su archivo.
    pub fn is_outdated(&self) -> bool {
        let path = self.path.as_deref();
        path.is_some_and(|p| self.stamp.is_some() && stamp(p) != self.stamp)
    }

    /// El nombre sin la extensión.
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
        self.stuck = false;
        self.editor.mark_saved();
    }
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}
