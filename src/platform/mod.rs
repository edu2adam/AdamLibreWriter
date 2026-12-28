//! Lo que depende del sistema operativo: la ventana y los diálogos de archivos. Por ahora,
//! Windows, Linux y macOS.

use eframe::egui;
use std::path::{Path, PathBuf};

const APP_ID: &str = "adam-libre-writer";

/// Punto de entrada. Acepta las rutas de los documentos como argumentos.
pub fn run_desktop() -> eframe::Result {
    env_logger::init();
    let initial = std::env::args_os().skip(1).map(PathBuf::from).collect();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(crate::APP_NAME)
        .with_app_id(APP_ID)
        .with_inner_size([1100.0, 800.0])
        .with_min_inner_size([360.0, 320.0])
        .with_drag_and_drop(true);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        crate::APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(crate::controller::App::new(cc, initial)))),
    )
}

fn load_icon() -> Option<egui::IconData> {
    let image = image::load_from_memory(include_bytes!("../../assets/icono.png"))
        .ok()?
        .into_rgba8();
    let (width, height) = image.dimensions();
    Some(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    })
}

/// Muestra el diálogo "Abrir" del sistema. Se pueden elegir varios.
pub fn pick_files() -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Abrir documento")
        .add_filter("Documentos de texto ODT", &["odt", "ODT"])
        .add_filter("Todos los archivos", &["*"])
        .pick_files()
        .unwrap_or_default()
}

/// En qué formato se va a guardar.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    Odt,
    Pdf,
}

/// Pregunta dónde guardar. `title` es el nombre que se propone, sin extensión, y `current`
/// el archivo del documento, para empezar en su carpeta.
pub fn save_dialog(current: Option<&Path>, title: &str, format: Format) -> Option<PathBuf> {
    let (heading, kind, extension) = match format {
        Format::Odt => ("Guardar documento", "Documento de texto ODT", "odt"),
        Format::Pdf => ("Guardar como PDF", "Documento PDF", "pdf"),
    };
    let mut dialog = rfd::FileDialog::new()
        .set_title(heading)
        .add_filter(kind, &[extension])
        .set_file_name(format!("{title}.{extension}"));
    if let Some(folder) = current.and_then(Path::parent) {
        dialog = dialog.set_directory(folder);
    }
    dialog
        .save_file()
        .map(|path| with_extension(path, extension))
}

/// Agrega la extensión si falta. No quita nada: «informe v1.2» es un nombre válido.
fn with_extension(path: PathBuf, extension: &str) -> PathBuf {
    let has = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension));
    if has {
        return path;
    }
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".");
    name.push(extension);
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agrega_la_extension() {
        for (name, expected) in [
            ("carta", "carta.odt"),
            ("carta.odt", "carta.odt"),
            ("CARTA.ODT", "CARTA.ODT"),
            ("informe v1.2", "informe v1.2.odt"),
        ] {
            assert_eq!(with_extension(name.into(), "odt"), PathBuf::from(expected));
        }
    }
}
