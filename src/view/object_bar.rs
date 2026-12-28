//! Barra para la tabla en la que está el cursor, o para la imagen seleccionada.

use super::View;
use super::page::TABLE_CHANGES;
use super::paragraph_bar::{decimal, stepper};
use crate::controller::{Command, Commands};
use crate::model::document::OpenDocument;
use crate::model::editor::TableChange;
use crate::model::format::Length;
use crate::model::picture::Picture;
use eframe::egui::{self, vec2};

impl View {
    pub(super) fn has_object_bar(&self, document: &OpenDocument) -> bool {
        let editor = &document.editor;
        editor.table_cell().is_some() || editor.picture().is_some()
    }

    pub(super) fn object_bar(
        &mut self,
        ui: &mut egui::Ui,
        document: &OpenDocument,
        out: &mut Commands,
    ) {
        let editor = &document.editor;
        ui.spacing_mut().interact_size.y = 28.0;
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        ui.horizontal_wrapped(|ui| {
            if let Some(picture) = editor.picture() {
                self.picture_controls(ui, picture, out);
            } else if let Some(cell) = editor.table_cell() {
                ui.weak("Tabla");
                for (i, (label, change)) in TABLE_CHANGES.into_iter().enumerate() {
                    if i == 4 || i == 7 {
                        ui.separator();
                    }
                    if ui.button(label).clicked() {
                        out.push(Command::Table(change));
                    }
                }
                let mut borders = cell.borders;
                if ui.checkbox(&mut borders, "Bordes").changed() {
                    out.push(Command::Table(TableChange::Borders(borders)));
                }
            }
        });
    }

    fn picture_controls(&mut self, ui: &mut egui::Ui, picture: Picture, out: &mut Commands) {
        let field = ui.visuals().widgets.inactive.weak_bg_fill;
        ui.weak("Imagen");
        let (width, height) = (picture.width.cm(), picture.height.cm());
        let number = |value| format!("{} cm", decimal(value));
        let mut set = |width: f32, height: f32, adjusting| {
            let (width, height) = (Length::from_cm(width), Length::from_cm(height));
            out.push(Command::ResizePicture(width, height, adjusting));
        };
        let (mut new_width, mut new_height) = (width, height);
        // Dentro de `scope`, para que sus espacios no pasen al resto de la barra.
        let size = |ui: &mut egui::Ui, label, value: &mut f32| {
            ui.add_space(6.0);
            ui.label(label);
            ui.scope(|ui| stepper(ui, field, value, 0.2..=60.0, 0.5, number))
                .inner
        };
        if size(ui, "Ancho", &mut new_width) {
            let height = if self.free_picture {
                height
            } else {
                height * new_width / width
            };
            set(new_width, height, true);
        }
        if size(ui, "Alto", &mut new_height) {
            let width = if self.free_picture {
                width
            } else {
                width * new_height / height
            };
            set(width, new_height, true);
        }
        ui.add_space(6.0);
        let mut keep = !self.free_picture;
        ui.checkbox(&mut keep, "Conservar la proporción");
        self.free_picture = !keep;
        if ui.button("Tamaño original").clicked() {
            let (width, height) = picture.natural_size();
            set(width.cm(), height.cm(), false);
        }
        ui.add_space(6.0);
        ui.weak("También se cambia arrastrando sus esquinas");
    }
}
