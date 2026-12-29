//! Barra de abajo: la página, si está guardado y el zoom.

use super::ruler::ruler_button;
use super::{View, icons};
use crate::controller::{Command, Commands};
use crate::model::Model;
use crate::model::document::OpenDocument;
use eframe::egui::{self, Align, Button, Layout};

impl View {
    pub(super) fn status_bar(
        &self,
        ui: &mut egui::Ui,
        model: &Model,
        document: &OpenDocument,
        out: &mut Commands,
    ) {
        ui.horizontal(|ui| {
            self.page_controls(ui, document, out);
            ui.separator();
            // El zoom se dibuja de derecha a izquierda: el estado queda con lo que sobra.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.zoom_controls(ui, model, out);
                ruler_button(ui, model.preferences.ruler, out);
                marks_button(ui, model.preferences.marks, out);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let text = state(model, document);
                    let text = egui::RichText::new(text).weak();
                    ui.add(egui::Label::new(text).truncate());
                });
            });
        });
    }

    fn page_controls(&self, ui: &mut egui::Ui, document: &OpenDocument, out: &mut Commands) {
        let count = document.editor.page_count();
        let current = self.page().min(count - 1);
        if ui
            .add_enabled(current > 0, Button::new("⏴"))
            .on_hover_text("Página anterior")
            .clicked()
        {
            out.push(Command::ShowPage(current - 1));
        }
        ui.label(format!("{} / {count}", current + 1));
        if ui
            .add_enabled(current + 1 < count, Button::new("⏵"))
            .on_hover_text("Página siguiente")
            .clicked()
        {
            out.push(Command::ShowPage(current + 1));
        }
    }

    /// De derecha a izquierda, que es como se la dibuja.
    fn zoom_controls(&self, ui: &mut egui::Ui, model: &Model, out: &mut Commands) {
        if ui.button("➕").on_hover_text("Acercar (Ctrl +)").clicked() {
            out.push(Command::ZoomStep(true));
        }
        ui.menu_button(format!("{:.0} %", model.preferences.zoom * 100.0), |ui| {
            if ui.button("Ajustar al ancho").clicked() {
                out.push(Command::ZoomToWidth);
                ui.close();
            }
            ui.separator();
            for percent in [50, 75, 100, 125, 150, 200, 300, 400] {
                if ui.button(format!("{percent} %")).clicked() {
                    out.push(Command::SetZoom(percent as f32 / 100.0));
                    ui.close();
                }
            }
        });
        if ui.button("➖").on_hover_text("Alejar (Ctrl −)").clicked() {
            out.push(Command::ZoomStep(false));
        }
    }
}

/// El botón que muestra los espacios y los saltos.
fn marks_button(ui: &mut egui::Ui, on: bool, out: &mut Commands) {
    let help = if on {
        "Ocultar los espacios, las tabulaciones y los saltos (Ctrl+F10)"
    } else {
        "Mostrar los espacios, las tabulaciones y los saltos (Ctrl+F10)"
    };
    let button = icons::button(ui, on, 30.0, help, icons::pilcrow);
    if button.on_hover_text(help).clicked() {
        out.push(Command::ToggleMarks);
    }
}

/// Si está guardado, y si se lo podría recuperar.
fn state(model: &Model, document: &OpenDocument) -> &'static str {
    if let Some((_, keep)) = model.brush {
        return if keep {
            "Pincel: marcá los textos que tienen que quedar igual. Esc para soltarlo"
        } else {
            "Pincel: marcá el texto que tiene que quedar igual. Esc para soltarlo"
        };
    }
    match (document.is_modified(), document.path.is_some()) {
        (false, true) => "Guardado",
        (false, false) => "",
        (true, _) if model.copied => "Sin guardar, con copia de recuperación",
        (true, _) => "Sin guardar",
    }
}
