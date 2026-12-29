//! Órdenes: lo que el usuario pidió con un botón, el teclado o el puntero.
//!
//! La vista y el teclado las juntan en una lista y el controlador las ejecuta. Para
//! agregar una función alcanza con sumar una orden acá, ejecutarla en `App::execute` y
//! emitirla desde donde corresponda.

use crate::model::color::Color;
use crate::model::editor::{Motion, TableChange};
use crate::model::fonts::Family;
use crate::model::format::{Length, Reformat};
use crate::model::list::Marker;
use crate::model::page::{Page, Part};
use crate::model::picture::Picture;
use crate::model::printing::Order;
use crate::model::role::Role;
use crate::model::search::Query;
use crate::model::spelling::Language;
use crate::model::text::{Attribute, Position, Size};
use crate::model::themes::ThemeChoice;
use std::ops::Range;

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
    /// Lo mismo, como documento de Word.
    SaveAsWord,
    /// Guardar solos los documentos que ya tienen un archivo.
    SetAutosave(bool),
    ExportPdf,
    /// Abre el diálogo de imprimir.
    OpenPrint,
    SetOrder(Order),
    /// Abre las opciones propias de la impresora elegida.
    PrinterSetup,
    Print,
    ClosePrint,
    /// Respuestas a «hay cambios sin guardar».
    LeaveSaving,
    LeaveDiscarding,
    CancelLeaving,
    /// Respuestas a «quedó algo sin guardar»: abrirlo, borrarlo o preguntar otra vez la próxima.
    Recover,
    DiscardFound,
    LeaveFound,

    // Edición
    Insert(String),
    /// Lo que está en el portapapeles.
    Paste(String),
    /// Pedirle el portapapeles al sistema: llega después como `Paste`. Con el formato que tenga
    /// (`true`) o sin nada.
    AskPaste(bool),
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
    /// `None` es el automático. El `bool` indica que se está probando: los cambios seguidos
    /// se deshacen juntos.
    SetColor(Option<Color>, bool),
    SetHighlight(Option<Color>, bool),
    /// Cambia el formato de los párrafos. El `bool`, igual que en los colores.
    Reformat(Reformat, bool),
    /// Pone los párrafos en una lista con esa marca, o los saca si ya la tienen.
    ToggleList(Marker),
    SetRole(Role),
    ClearFormat,
    /// Tab (`true`) o Mayús+Tab: en una lista cambia de nivel.
    Tab(bool),
    PageBreak,
    /// Cambia la hoja. El `bool`, igual que en los colores.
    SetPage(Page, bool),
    /// Pasa a escribir en el texto, el encabezado o el pie, desde esa hoja.
    Enter(Part, usize),
    /// Agrega el encabezado o el pie y pasa a escribirlo, o lo quita.
    SetBand(Part, bool),
    /// Número de página, con el total o sin él.
    PageNumber(bool),
    /// Lo que se pruebe a partir de ahora se deshace aparte.
    Seal,

    // Imágenes y tablas
    /// Abre o cierra el panel de los símbolos.
    ToggleSymbols,
    InsertSymbol(char),
    /// Pregunta qué imagen insertar.
    PickPicture,
    InsertPicture(Picture),
    /// Cambia el tamaño de la imagen seleccionada. El `bool`, igual que en los colores.
    ResizePicture(Length, Length, bool),
    /// Filas y columnas.
    InsertTable(usize, usize),
    Table(TableChange),
    /// Corre el borde derecho de una columna: un párrafo de la tabla, la columna y hasta
    /// dónde, en relación al ancho del texto.
    MoveEdge(usize, usize, f32),

    // Buscar y corregir
    /// Abre la barra de buscar, con lo de reemplazar (`true`) o sin eso.
    OpenSearch(bool),
    CloseSearch,
    SetQuery(Query),
    SetReplacement(String),
    /// Va a la aparición que sigue (`true`) o a la anterior.
    FindNext(bool),
    /// Reemplaza la que está seleccionada y va a la que sigue.
    Replace,
    ReplaceAll,
    /// Marcar las palabras mal escritas.
    SetSpelling(bool),
    /// Abre la barra para corregir y va a la palabra mal escrita que sigue.
    NextMistake,
    CloseReview,
    Correct(Range<Position>, String),
    /// No marcar más esa palabra: nunca (`true`) o hasta cerrar el programa.
    AcceptWord(String, bool),
    SetLanguage(Language),
    /// Pregunta por un diccionario para sumar otro idioma.
    AddLanguage,

    Cut,
    Copy,
    /// Toma el aspecto de lo seleccionado para dárselo a otro texto, o suelta el pincel. Con
    /// `true`, queda en la mano hasta soltarlo.
    PickBrush(bool),
    DropBrush,
    /// Le da a lo seleccionado el aspecto que lleva el pincel.
    ApplyBrush,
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
    SetRuler(bool),
    ToggleRuler,
    /// Muestra u oculta los espacios, las tabulaciones y los saltos.
    ToggleMarks,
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
