//! Órdenes: lo que el usuario pidió con un botón, el teclado o el puntero.
//!
//! La vista y el teclado las juntan en una lista y el controlador las ejecuta. Para
//! agregar una función alcanza con sumar una orden acá, ejecutarla en `App::execute` y
//! emitirla desde donde corresponda.

use crate::model::editor::Motion;
use crate::model::fonts::Family;
use crate::model::text::{Attribute, Position, Size};
use crate::model::themes::ThemeChoice;

#[derive(Clone, PartialEq, Debug)]
pub enum Command {
    // Archivo
    New,
    PickFile,
    /// Vuelve a abrir uno de los recientes, por su ubicación.
    OpenRecent(String),
    ForgetRecent,
    ActivateTab(usize),
    CloseTab(usize),
    /// Pasa a la pestaña siguiente (`true`) o a la anterior.
    NextTab(bool),
    /// Guarda en el mismo archivo.
    Save,
    /// Guarda con otro nombre.
    SaveAs,
    ExportPdf,
    /// Respuestas a «hay cambios sin guardar».
    LeaveSaving,
    LeaveDiscarding,
    CancelLeaving,

    // Edición
    Insert(String),
    /// Lo que está en el portapapeles.
    Paste(String),
    /// Pedirle el portapapeles al sistema: llega después como `Paste`.
    AskPaste,
    NewParagraph,
    LineBreak,
    /// Borra lo seleccionado o hasta donde llevaría ese movimiento.
    Erase(Motion),
    /// Borra esa cantidad de letras antes y después del cursor (teclado del sistema).
    EraseAround(usize, usize),
    /// Texto que se está componiendo con el teclado del sistema.
    Compose(String),
    Toggle(Attribute),
    SetFamily(Family),
    SetSize(Size),
    /// Agranda (`true`) o achica la letra un paso.
    StepSize(bool),
    Cut,
    Copy,
    Undo,
    Redo,

    // Cursor. El `bool` indica si se extiende la selección.
    Move(Motion, bool),
    /// Sube (`false`) o baja (`true`) una pantalla.
    MoveScreen(bool, bool),
    Place(Position, bool),
    SelectWord(Position),
    SelectParagraph(Position),
    SelectAll,

    // Vista
    ShowPage(usize),
    SetZoom(f32),
    /// Acerca (`true`) o aleja un paso.
    ZoomStep(bool),
    ZoomToWidth,
    SetTheme(ThemeChoice),
    ToggleFullscreen,
    ShowAbout(bool),
    DismissError,
}

/// Lista de órdenes que se va armando mientras se dibuja.
#[derive(Default)]
pub struct Commands(Vec<Command>);

impl Commands {
    pub fn push(&mut self, command: Command) {
        self.0.push(command);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl IntoIterator for Commands {
    type Item = Command;
    type IntoIter = std::vec::IntoIter<Command>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
