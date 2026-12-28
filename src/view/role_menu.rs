//! Lista de estilos de párrafo.

use super::letters::family;
use crate::controller::{Command, Commands};
use crate::model::document::OpenDocument;
use crate::model::fonts;
use crate::model::role::Role;
use crate::model::text::Style;
use eframe::egui::{self, Button, FontId, RichText, vec2};

const WIDTH: f32 = 116.0;

pub fn role_menu(ui: &mut egui::Ui, document: &OpenDocument, out: &mut Commands) {
    let current = document.editor.common_format(|f| f.role);
    let name = current.map_or("Varios", Role::name);
    let button = Button::new(name)
        .right_text("⏷")
        .min_size(vec2(WIDTH, ui.spacing().interact_size.y));
    let menu = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
        ui.set_width(236.0);
        ui.spacing_mut().button_padding.x = 8.0;
        for role in Role::ALL {
            let shortcut = match role {
                Role::Text => "Ctrl+Mayús+N".into(),
                Role::Heading(level) => format!("Ctrl+Mayús+{level}"),
                _ => String::new(),
            };
            let label = sample(ui, role);
            let shortcut = RichText::new(shortcut).weak().small();
            let button = Button::selectable(current == Some(role), label)
                .right_text(shortcut)
                .min_size(vec2(ui.available_width(), 0.0));
            if ui.add(button).clicked() {
                out.push(Command::SetRole(role));
                ui.close();
            }
        }
    });
    menu.0.on_hover_text("Estilo del párrafo");
}

/// El nombre, con una idea de cómo se ve.
fn sample(ui: &egui::Ui, role: Role) -> RichText {
    let normal = egui::TextStyle::Button.resolve(ui.style()).size;
    let style = role.style();
    // Con la tipografía incluida, que egui ya tiene, y sin exagerar los tamaños.
    let shown = Style {
        bold: style.bold,
        italic: style.italic,
        ..Style::default()
    };
    let scale = 1.0 + (style.size.points() / 12.0 - 1.0) * 0.4;
    let font = FontId::new(normal * scale, family(fonts::face(shown)));
    RichText::new(role.name()).font(font)
}
