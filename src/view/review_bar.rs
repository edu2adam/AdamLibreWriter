//! Corregir la ortografía: el menú con los idiomas y la barra con las propuestas.

use super::View;
use super::page::mistake_at;
use crate::controller::{Command, Commands};
use crate::model::Model;
use crate::model::document::OpenDocument;
use crate::model::spelling::available;
use eframe::egui::{self, Button, RichText, vec2};

pub fn review_menu(ui: &mut egui::Ui, model: &Model, document: &OpenDocument, out: &mut Commands) {
    ui.set_min_width(230.0);
    for (label, shortcut, command) in [
        ("Buscar", "Ctrl+F", Command::OpenSearch(false)),
        ("Buscar y reemplazar", "Ctrl+H", Command::OpenSearch(true)),
        ("Corregir la ortografía", "F7", Command::NextMistake),
    ] {
        let shortcut = RichText::new(shortcut).weak().small();
        if ui.add(Button::new(label).right_text(shortcut)).clicked() {
            out.push(command);
            ui.close();
        }
    }
    let mut on = model.preferences.spelling.on;
    let label = "Marcar las palabras mal escritas";
    if ui.checkbox(&mut on, label).changed() {
        out.push(Command::SetSpelling(on));
    }
    ui.separator();
    ui.weak("Idioma del documento");
    let current = document.editor.page().language;
    let mut languages = available();
    if !languages.contains(&current) {
        // El de un archivo para el que no hay diccionario.
        languages.insert(0, current);
    }
    egui::ScrollArea::vertical()
        .max_height((ui.ctx().content_rect().height() * 0.6).max(120.0))
        .show(ui, |ui| {
            for language in languages {
                if ui.radio(language == current, language.name()).clicked() {
                    out.push(Command::SetLanguage(language));
                    ui.close();
                }
            }
        });
    if ui
        .button("Agregar otro idioma…")
        .on_hover_text(
            "Con un diccionario Hunspell, como los de LibreOffice: un archivo .dic que tenga \
             al lado su .aff",
        )
        .clicked()
    {
        out.push(Command::AddLanguage);
        ui.close();
    }
}

impl View {
    /// La palabra mal escrita que está seleccionada, y qué hacer con ella.
    pub(super) fn review_bar(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        document: &OpenDocument,
        out: &mut Commands,
    ) {
        let editor = &document.editor;
        ui.spacing_mut().interact_size.y = 28.0;
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        ui.horizontal_wrapped(|ui| {
            match mistake_at(ui.ctx(), model, editor) {
                Some((range, word)) => {
                    ui.label(RichText::new(format!("«{word}»")).strong());
                    let suggestions = self.suggestions(model, &word, editor.page().language);
                    if suggestions.is_empty() {
                        ui.weak("Sin sugerencias");
                    }
                    for suggestion in suggestions {
                        if ui.button(suggestion).clicked() {
                            let command = Command::Correct(range.clone(), suggestion.clone());
                            out.push(command);
                            out.push(Command::NextMistake);
                        }
                    }
                    ui.separator();
                    for (label, always) in [("Agregar al diccionario", true), ("Ignorar", false)] {
                        if ui.button(label).clicked() {
                            out.push(Command::AcceptWord(word.clone(), always));
                        }
                    }
                }
                None => {
                    ui.weak("Ortografía");
                }
            }
            if ui.button("Siguiente").on_hover_text("F7").clicked() {
                out.push(Command::NextMistake);
            }
            if ui.button("✖").on_hover_text("Cerrar (Esc)").clicked() {
                out.push(Command::CloseReview);
            }
        });
    }
}
