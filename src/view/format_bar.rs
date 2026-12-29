//! Barra de formato: tipografía, tamaño, estilo y color de la letra. Lo de los párrafos va en
//! `paragraph_bar`.

use super::letters::family;
use super::role_menu::role_menu;
use super::toolbar::brush_button;
use super::{View, icons};
use crate::controller::{Command, Commands};
use crate::model::Model;
use crate::model::document::OpenDocument;
use crate::model::fonts;
use crate::model::text::{Attribute, Size, Style};
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{self, Button, FontId, Id, Key, RichText, vec2};

/// Alto de los botones de esta barra.
const HEIGHT: f32 = 30.0;

impl View {
    pub(super) fn format_bar(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        document: &OpenDocument,
        narrow: bool,
        out: &mut Commands,
    ) {
        // Todos del mismo alto, para que queden alineados aunque la letra sea más grande.
        ui.spacing_mut().interact_size.y = HEIGHT;
        ui.spacing_mut().item_spacing = vec2(2.0, 4.0);
        ui.horizontal_wrapped(|ui| {
            role_menu(ui, document, out);
            self.family_menu(ui, document, HEIGHT, out);
            self.size_controls(ui, document, out);
            ui.separator();
            attributes(ui, document, out);
            if narrow {
                brush_button(ui, model, out);
            }
            clear_button(ui, out);
            ui.separator();
            self.color_controls(ui, model, document, out);
            ui.separator();
            self.paragraph_controls(ui, document, out);
        });
    }

    /// Campo para escribir un tamaño, lista para elegirlo y botones para ir de a un paso.
    fn size_controls(&mut self, ui: &mut egui::Ui, document: &OpenDocument, out: &mut Commands) {
        let size = document.editor.size();
        let id = Id::unique("tamaño de letra");
        // Con varios tamaños seleccionados queda vacío.
        let shown = size.map_or_else(String::new, |s| s.to_string());
        let mut text = self.size_input.clone().unwrap_or(shown);
        let field = ui
            .add(
                egui::TextEdit::singleline(&mut text)
                    .id(id)
                    .desired_width(46.0)
                    .min_size(vec2(0.0, HEIGHT))
                    .align(egui::Align2::CENTER_CENTER),
            )
            .on_hover_text("Tamaño de letra, en puntos. Escribilo y apretá Entrar");
        if field.gained_focus()
            && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id)
        {
            // Todo seleccionado: lo que se escriba reemplaza al tamaño anterior.
            let all = CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count()));
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), id);
        }
        if field.has_focus() {
            self.size_input = Some(text);
        } else if self.size_input.take().is_some()
            && !ui.input(|i| i.key_pressed(Key::Escape))
            && let Some(new) = Size::parse(&text)
            && size != Some(new)
        {
            out.push(Command::SetSize(new));
        }

        ui.menu_button("⏷", |ui| {
            egui::ScrollArea::vertical()
                .max_height((ui.ctx().content_rect().height() * 0.7).min(420.0))
                .show(ui, |ui| {
                    ui.set_min_width(56.0);
                    for option in Size::COMMON {
                        let chosen = size == Some(option);
                        if ui.selectable_label(chosen, option.to_string()).clicked() {
                            out.push(Command::SetSize(option));
                            ui.close();
                        }
                    }
                });
        })
        .response
        .on_hover_text("Elegir el tamaño de letra");

        let normal = egui::TextStyle::Button.resolve(ui.style()).size;
        for (scale, bigger, help) in [
            (1.15, true, "Agrandar la letra (Ctrl+Mayús+.)"),
            (0.85, false, "Achicar la letra (Ctrl+Mayús+,)"),
        ] {
            let arrow = if bigger { "⏶" } else { "⏷" };
            let mut label = egui::text::LayoutJob::default();
            for (text, size) in [("A", normal * scale), (arrow, normal * 0.6)] {
                let format = egui::TextFormat {
                    font_id: FontId::proportional(size),
                    color: ui.visuals().widgets.inactive.text_color(),
                    valign: egui::Align::Center,
                    ..Default::default()
                };
                label.append(text, 0.0, format);
            }
            let button = Button::new(label).min_size(vec2(32.0, 0.0));
            if ui.add(button).on_hover_text(help).clicked() {
                out.push(Command::StepSize(bigger));
            }
        }
    }
}

fn clear_button(ui: &mut egui::Ui, out: &mut Commands) {
    let help = "Borrar el formato (Ctrl+Mayús+M)";
    let button = icons::button(ui, false, 26.0, help, icons::clear);
    if button.on_hover_text(help).clicked() {
        out.push(Command::ClearFormat);
    }
}

/// Negrita, cursiva, subrayado y los demás: marcados cuando el texto en el cursor los tiene.
fn attributes(ui: &mut egui::Ui, document: &OpenDocument, out: &mut Commands) {
    let size = egui::TextStyle::Button.resolve(ui.style()).size;
    let letter = |text: &str, attribute| {
        let style = Style::default().with(attribute, true);
        RichText::new(text).font(FontId::new(size, family(fonts::face(style))))
    };
    for (text, attribute, help) in [
        ("N", Attribute::Bold, "Negrita (Ctrl+B)"),
        ("C", Attribute::Italic, "Cursiva (Ctrl+I)"),
        ("S", Attribute::Underline, "Subrayado (Ctrl+U)"),
        ("ab", Attribute::Strike, "Tachado (Ctrl+Mayús+T)"),
        ("x²", Attribute::Super, "Superíndice (Ctrl+Mayús+P)"),
        ("x₂", Attribute::Sub, "Subíndice (Ctrl+Mayús+B)"),
    ] {
        let mut label = letter(text, attribute);
        match attribute {
            Attribute::Underline => label = label.underline(),
            Attribute::Strike => label = label.strikethrough(),
            _ => {}
        }
        let on = document.editor.is_on(attribute);
        let button = Button::selectable(on, label).min_size(vec2(26.0, 0.0));
        if ui.add(button).on_hover_text(help).clicked() {
            out.push(Command::Toggle(attribute));
        }
    }
}
