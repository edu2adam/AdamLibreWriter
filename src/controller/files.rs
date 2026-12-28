//! Abrir, guardar y exportar.

use super::{App, Command};
use crate::model::document::OpenDocument;
use crate::model::file::{Format, location, write_file};
use crate::model::picture::{EXTENSIONS, Picture};
use crate::model::{pdf, spelling};
use crate::platform;
use eframe::egui;
use std::path::{Path, PathBuf};

const NOT_SAVED: &str = "No se pudo guardar";

fn write_error(e: &std::io::Error) -> String {
    format!(
        "{e}\n\nPuede que esté abierto en otro programa o que la carpeta no permita escribir. \
         Probá con otro nombre u otra carpeta."
    )
}

/// Guarda un documento en ese archivo, que pasa a ser el suyo.
pub(super) fn write_document(document: &mut OpenDocument, target: PathBuf) -> std::io::Result<()> {
    let title = target.file_stem().unwrap_or_default().to_string_lossy();
    let format = Format::of(&target).unwrap_or(Format::Odt);
    let data = format.write(&document.editor.document(), &title);
    write_file(&target, &data)?;
    document.saved_as(target);
    Ok(())
}

/// Si un archivo es de Word, por su nombre.
fn is_word(path: &Path) -> bool {
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    extension.to_lowercase().starts_with("do")
}

impl App {
    /// Agrega un documento vacío.
    pub(super) fn new_document(&mut self, ctx: &egui::Context) {
        self.untitled += 1;
        let name = match self.untitled {
            1 => "Sin título".to_owned(),
            n => format!("Sin título {n}"),
        };
        self.model.tabs.push(OpenDocument::new(
            name,
            self.model.preferences.spelling.language,
        ));
        self.update_title(ctx);
    }

    pub(super) fn open_path(&mut self, ctx: &egui::Context, path: &Path) {
        let place = location(path);
        let same = |d: &OpenDocument| d.path.as_deref().is_some_and(|p| location(p) == place);
        let open = self.model.tabs.iter().position(same);
        if let Some(i) = open {
            self.model.tabs.activate(i);
            self.update_title(ctx);
            self.notify(ctx, "Ya estaba abierto");
            return;
        }
        match OpenDocument::open(path) {
            Ok(document) => {
                if !document.lost.is_empty() {
                    let lost: Vec<_> = document.lost.iter().map(|l| l.name()).collect();
                    self.model.error = Some((
                        "Se abrió, pero le falta algo",
                        format!(
                            "«{}» tiene cosas que {} todavía no maneja: {}.\n\nEl archivo no se \
                             modificó. Si lo guardás desde acá se van a perder, así que al \
                             guardar te voy a pedir otro nombre.",
                            document.name,
                            crate::APP_NAME,
                            lost.join("; ")
                        ),
                    ));
                }
                // El documento vacío con el que arranca el programa deja su lugar.
                let active = self.model.tabs.active();
                if self.model.tabs.current().is_some_and(|d| d.is_untouched()) {
                    self.model.tabs.replace(active, document);
                } else {
                    self.model.tabs.push(document);
                }
                self.model.preferences.remember(place);
                self.update_title(ctx);
            }
            Err(e) => {
                // Si ya no se puede abrir, no tiene sentido seguir ofreciéndolo.
                self.model.preferences.forget(&place);
                self.model.error = Some(("No se pudo abrir", format!("{}: {e}", path.display())));
            }
        }
    }

    /// Inserta las imágenes que se soltaron en la ventana y abre lo demás.
    pub(super) fn drop_files(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        for path in paths {
            let extension = path.extension().and_then(|e| e.to_str());
            let is_picture = extension.is_some_and(|e| {
                let e = e.to_lowercase();
                EXTENSIONS.contains(&e.as_str())
            });
            if is_picture && self.model.tabs.current().is_some() {
                self.insert_picture_file(ctx, &path);
            } else {
                self.open_path(ctx, &path);
            }
        }
    }

    pub(super) fn insert_picture_file(&mut self, ctx: &egui::Context, path: &Path) {
        let data = std::fs::read(path).map_err(|e| format!("No se pudo leer el archivo: {e}"));
        match data.and_then(Picture::new) {
            Ok(picture) => self.execute(ctx, Command::InsertPicture(picture)),
            Err(e) => {
                let text = format!("{}: {e}", path.display());
                self.model.error = Some(("No se pudo insertar la imagen", text));
            }
        }
    }

    /// Suma un idioma al corrector, a partir de un diccionario Hunspell.
    pub(super) fn add_language(&mut self, ctx: &egui::Context) {
        let Some(path) = platform::pick_dictionary() else {
            return;
        };
        match spelling::add(&path) {
            Ok(language) => {
                self.execute(ctx, Command::SetLanguage(language));
                self.notify(ctx, format!("Idioma agregado: {}", language.name()));
            }
            Err(e) => self.model.error = Some(("No se pudo agregar el idioma", e)),
        }
    }

    pub(super) fn update_title(&self, ctx: &egui::Context) {
        let title = match self.model.tabs.current() {
            Some(document) => format!("{} — {}", document.name, crate::APP_NAME),
            None => crate::APP_NAME.to_owned(),
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
    }

    /// Guarda los cambios: en el mismo archivo o, con `copy`, en otro de alguno de esos
    /// formatos. Devuelve `true` si quedó todo guardado.
    pub(super) fn save(&mut self, ctx: &egui::Context, copy: Option<&[Format]>) -> bool {
        let Some(document) = self.model.tabs.current() else {
            return false;
        };
        let target = match &document.path {
            Some(path) if copy.is_none() && document.format().is_some() => {
                if !document.is_modified() {
                    return true;
                }
                if document.is_outdated() {
                    let e = "Otro programa cambió o movió el archivo después de abrirlo. Para no \
                             perder esos cambios, usá “Guardar como…” con otro nombre.";
                    self.model.error = Some((NOT_SAVED, e.into()));
                    return false;
                }
                path.clone()
            }
            path => {
                let title = if document.lost.is_empty() {
                    document.title().to_owned()
                } else {
                    format!("{} (solo texto)", document.title())
                };
                // Primero el formato que tenía.
                let mut formats = copy.unwrap_or(&[Format::Odt, Format::Docx]).to_vec();
                let current = path.as_deref().map(is_word);
                formats.sort_by_key(|f| (*f == Format::Docx) != (current == Some(true)));
                match platform::save_dialog(path.as_deref(), &title, &formats) {
                    Some(target) => target,
                    None => return false,
                }
            }
        };
        self.save_to(ctx, target)
    }

    pub(super) fn save_to(&mut self, ctx: &egui::Context, target: PathBuf) -> bool {
        let Some(document) = self.model.tabs.current_mut() else {
            return false;
        };
        let place = location(&target);
        if let Err(e) = write_document(document, target) {
            self.model.error = Some((NOT_SAVED, write_error(&e)));
            return false;
        }
        let text = format!("Guardado: {}", document.name);
        self.model.preferences.remember(place);
        self.notify(ctx, text);
        self.update_title(ctx);
        true
    }

    /// Guarda una copia como PDF. El documento sigue siendo el de antes.
    pub(super) fn export_pdf(&mut self, ctx: &egui::Context) {
        let Some(document) = self.model.tabs.current() else {
            return;
        };
        let (path, title) = (document.path.as_deref(), document.title());
        if let Some(target) = platform::save_dialog(path, title, &[Format::Pdf]) {
            self.export_pdf_to(ctx, &target);
        }
    }

    pub(super) fn export_pdf_to(&mut self, ctx: &egui::Context, target: &Path) {
        const TITLE: &str = "No se pudo guardar el PDF";
        let Some(document) = self.model.tabs.current() else {
            return;
        };
        let exported = match pdf::export(&document.editor, document.title()) {
            Ok(exported) => exported,
            Err(e) => {
                self.model.error = Some((TITLE, e));
                return;
            }
        };
        if let Err(e) = write_file(target, &exported.data) {
            self.model.error = Some((TITLE, write_error(&e)));
            return;
        }
        if exported.missing.is_empty() {
            let name = target.file_name().unwrap_or_default().to_string_lossy();
            self.notify(ctx, format!("PDF guardado: {name}"));
        } else {
            let letters: Vec<_> = exported
                .missing
                .iter()
                .take(20)
                .map(char::to_string)
                .collect();
            self.model.error = Some((
                "El PDF se guardó, pero le faltan caracteres",
                format!(
                    "La tipografía no tiene estos caracteres y en el PDF quedaron en blanco: {}",
                    letters.join(" ")
                ),
            ));
        }
    }
}
