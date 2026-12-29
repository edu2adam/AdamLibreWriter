//! Lo que depende del sistema operativo: la ventana y los diálogos de archivos. Por ahora,
//! Windows, Linux y macOS.

mod clipboard;
pub mod print;

pub use clipboard::Clipboard;

use crate::model::file::Format;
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

/// Lo que se puede abrir. Los .doc no, pero al elegir uno se explica qué hacer.
const OPENS: [&str; 6] = ["odt", "docx", "ott", "docm", "dotx", "doc"];

/// Muestra el diálogo "Abrir" del sistema. Se pueden elegir varios.
pub fn pick_files() -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Abrir documento")
        .add_filter("Documentos", &OPENS)
        .add_filter("Documentos de texto ODT", &["odt", "ott"])
        .add_filter("Documentos de Word", &["docx", "docm", "dotx", "doc"])
        .add_filter("Todos los archivos", &["*"])
        .pick_files()
        .unwrap_or_default()
}

/// Pregunta qué imagen insertar.
pub fn pick_picture() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Insertar imagen")
        .add_filter("Imágenes", &crate::model::picture::EXTENSIONS)
        .add_filter("Todos los archivos", &["*"])
        .pick_file()
}

/// Pregunta por el diccionario de otro idioma.
pub fn pick_dictionary() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Agregar un diccionario Hunspell")
        .add_filter("Diccionarios", &["dic"])
        .pick_file()
}

/// Carpeta en la que el programa guarda lo suyo.
pub fn data_folder() -> Option<PathBuf> {
    eframe::storage_dir(APP_ID)
}

/// Pregunta dónde guardar. `title` es el nombre que se propone, sin extensión; `current`, el
/// archivo del documento, para empezar en su carpeta, y `formats`, entre cuáles se puede elegir.
pub fn save_dialog(current: Option<&Path>, title: &str, formats: &[Format]) -> Option<PathBuf> {
    let first = *formats.first()?;
    let heading = match formats {
        [Format::Pdf] => "Guardar como PDF",
        [Format::Docx] => "Guardar como documento de Word",
        _ => "Guardar documento",
    };
    let mut dialog = rfd::FileDialog::new()
        .set_title(heading)
        .set_file_name(format!("{title}.{}", first.extension()));
    for format in formats {
        let kind = match format {
            Format::Odt => "Documento de texto ODT",
            Format::Docx => "Documento de Word",
            Format::Pdf => "Documento PDF",
        };
        dialog = dialog.add_filter(kind, &[format.extension()]);
    }
    if let Some(folder) = current.and_then(Path::parent) {
        dialog = dialog.set_directory(folder);
    }
    dialog.save_file().map(|path| with_extension(path, formats))
}

/// Agrega la extensión del primer formato si no tiene la de ninguno. No quita nada: «informe
/// v1.2» es un nombre válido.
fn with_extension(path: PathBuf, formats: &[Format]) -> PathBuf {
    let own = path.extension().unwrap_or_default();
    let has = |f: &Format| own.eq_ignore_ascii_case(f.extension());
    if formats.iter().any(has) {
        return path;
    }
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".");
    name.push(formats.first().map_or("odt", |f| f.extension()));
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
            ("carta.docx", "carta.docx"),
        ] {
            let formats = [Format::Odt, Format::Docx];
            assert_eq!(
                with_extension(name.into(), &formats),
                PathBuf::from(expected)
            );
        }
        let word = with_extension("carta.odt".into(), &[Format::Docx]);
        assert_eq!(word, PathBuf::from("carta.odt.docx"));
    }
}
