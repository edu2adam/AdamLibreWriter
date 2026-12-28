//! Lista de tipografías, con un campo para buscar por nombre.

use super::View;
use crate::controller::{Command, Commands};
use crate::model::document::OpenDocument;
use crate::model::fonts::{self, Family};
use eframe::egui::containers::menu::{MenuButton, MenuConfig};
use eframe::egui::{self, Button, Id, Key, PopupCloseBehavior, RichText, TextEdit, vec2};

/// Ancho del botón, y cuántas letras del nombre entran.
const WIDTH: f32 = 176.0;
const LETTERS: usize = 22;
const LIST_WIDTH: f32 = 260.0;

impl View {
    pub(super) fn family_menu(
        &mut self,
        ui: &mut egui::Ui,
        document: &OpenDocument,
        height: f32,
        out: &mut Commands,
    ) {
        let current = document.editor.family();
        let name = current.map_or("Varias", Family::name);
        let mut label = RichText::new(shorten(name));
        let mut help = format!("Tipo de letra: {name}");
        if let Some(used) = current.and_then(Family::substitute) {
            label = label.color(ui.visuals().warn_fg_color);
            help = format!(
                "«{name}» no está instalada: se muestra con {}. El documento conserva el nombre.",
                used.name()
            );
        }
        let button = Button::new(label)
            .right_text("⏷")
            .min_size(vec2(WIDTH, height));
        // Un clic adentro no la cierra: hay que poder escribir para buscar.
        let config = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        let (response, menu) = MenuButton::from_button(button)
            .config(config)
            .ui(ui, |ui| self.family_list(ui, current, out));
        if menu.is_none() {
            self.family_filter = None;
        }
        response.on_hover_text(help);
    }

    fn family_list(&mut self, ui: &mut egui::Ui, current: Option<Family>, out: &mut Commands) {
        ui.set_width(LIST_WIDTH);
        let opening = self.family_filter.is_none();
        let filter = self.family_filter.get_or_insert_default();
        let field = ui.add(
            TextEdit::singleline(filter)
                .id(Id::unique("buscar tipografía"))
                .hint_text("Buscar")
                .margin(vec2(8.0, 5.0))
                .desired_width(f32::INFINITY),
        );
        if opening {
            field.request_focus();
        }
        let Some(families) = fonts::families() else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Buscando las tipografías instaladas…");
            });
            return;
        };
        let wanted = filter.trim().to_lowercase();
        let matching: Vec<Family> = families
            .iter()
            .copied()
            .filter(|f| f.name().to_lowercase().contains(&wanted))
            .collect();
        // Entrar elige la primera que empiece así o, si no hay, la primera que lo contenga.
        if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            let starts = |f: &&Family| f.name().to_lowercase().starts_with(&wanted);
            let first = matching.iter().find(starts).or(matching.first());
            if let Some(family) = first.filter(|_| !wanted.is_empty()) {
                out.push(Command::SetFamily(*family));
            }
            ui.close();
        }
        ui.separator();
        if matching.is_empty() {
            ui.weak("Ninguna se llama así.");
            return;
        }
        let row = ui.spacing().interact_size.y;
        let step = row + ui.spacing().item_spacing.y;
        let mut area = egui::ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() * 0.6).min(420.0))
            .auto_shrink([false, true]);
        if opening && let Some(index) = matching.iter().position(|f| Some(*f) == current) {
            // Que se vea la que está en uso, con algunas antes.
            area = area.vertical_scroll_offset((index as f32 - 4.0).max(0.0) * step);
        } else if field.changed() {
            area = area.vertical_scroll_offset(0.0);
        }
        ui.spacing_mut().button_padding.x = 8.0;
        area.show_rows(ui, row, matching.len(), |ui, rows| {
            for family in &matching[rows] {
                let button = Button::selectable(Some(*family) == current, family.name())
                    .truncate()
                    .right_text("")
                    .min_size(vec2(ui.available_width(), row));
                if ui.add(button).clicked() {
                    out.push(Command::SetFamily(*family));
                    ui.close();
                }
            }
        });
    }
}

fn shorten(name: &str) -> String {
    if name.chars().count() <= LETTERS {
        return name.to_owned();
    }
    let start: String = name.chars().take(LETTERS - 1).collect();
    format!("{}…", start.trim_end())
}
