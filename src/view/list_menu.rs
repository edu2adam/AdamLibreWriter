//! Listas con viñetas y numeradas: un botón que pone la última marca usada, y un menú para
//! elegir otra.

use super::paragraph_bar::stepper;
use super::{View, icons};
use crate::controller::{Command, Commands};
use crate::model::document::OpenDocument;
use crate::model::format::Reformat;
use crate::model::list::{Counters, List, Marker, Start};
use eframe::egui::containers::menu::{MenuButton, MenuConfig};
use eframe::egui::{self, Button, PopupCloseBehavior, vec2};

/// Las que ponen los botones.
#[derive(Clone, Copy)]
pub struct Markers {
    bullet: Marker,
    number: Marker,
}

impl Default for Markers {
    fn default() -> Self {
        Self {
            bullet: Marker::BULLETS[0],
            number: Marker::NUMBERS[0],
        }
    }
}

impl View {
    pub(super) fn list_controls(
        &mut self,
        ui: &mut egui::Ui,
        document: &OpenDocument,
        out: &mut Commands,
    ) {
        let list = document.editor.common_format(|f| f.list).flatten();
        let current = document.editor.common_format(|f| f.list.map(|l| l.marker));
        let current = current.flatten();
        for (numbers, help) in [
            (false, "Lista con viñetas (Ctrl+Mayús+L)"),
            (true, "Lista numerada (Ctrl+Mayús+U)"),
        ] {
            let chosen = current.filter(|m| m.is_bullet() != numbers);
            let last = if numbers {
                &mut self.list_markers.number
            } else {
                &mut self.list_markers.bullet
            };
            let button = icons::button(ui, chosen.is_some(), 26.0, help, icons::list(numbers));
            if button.on_hover_text(help).clicked() {
                out.push(Command::ToggleList(chosen.unwrap_or(*last)));
            }
            let arrow = Button::new("⏷").min_size(vec2(16.0, 0.0));
            let config = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
            let padding = std::mem::replace(&mut ui.spacing_mut().button_padding.x, 1.0);
            let (response, _) = MenuButton::from_button(arrow).config(config).ui(ui, |ui| {
                ui.spacing_mut().button_padding.x = 8.0;
                let options = if numbers {
                    &Marker::NUMBERS[..]
                } else {
                    &Marker::BULLETS[..]
                };
                if let Some(marker) = choose(ui, options, chosen) {
                    *last = marker;
                    if chosen != Some(marker) {
                        out.push(Command::Reformat(Reformat::List(Some(marker)), false));
                    }
                    ui.close();
                }
                if chosen.is_some() && ui.button("Quitar la lista").clicked() {
                    out.push(Command::Reformat(Reformat::List(None), false));
                    ui.close();
                }
                if numbers && let Some(list) = list.filter(|_| chosen.is_some()) {
                    numbering(ui, list, out);
                }
            });
            ui.spacing_mut().button_padding.x = padding;
            response.on_hover_text(if numbers {
                "Elegir la numeración"
            } else {
                "Elegir la viñeta"
            });
        }
    }
}

/// Las marcas posibles, cada una con un ejemplo.
fn choose(ui: &mut egui::Ui, options: &[Marker], chosen: Option<Marker>) -> Option<Marker> {
    let mut result = None;
    ui.horizontal(|ui| {
        for marker in options {
            let level = u8::from(*marker == Marker::Outline);
            let list = List {
                level,
                ..List::new(*marker)
            };
            let mut counters = Counters::default();
            counters[..2].fill(1);
            let label = egui::RichText::new(list.label(&counters)).size(17.0);
            let button = Button::selectable(chosen == Some(*marker), label);
            if ui.add(button.min_size(vec2(34.0, 34.0))).clicked() {
                result = Some(*marker);
            }
        }
    });
    result
}

/// Por dónde empieza la numeración, a partir del párrafo en el que está el cursor.
fn numbering(ui: &mut egui::Ui, list: List, out: &mut Commands) {
    let field = ui.visuals().widgets.noninteractive.bg_stroke.color;
    ui.separator();
    let mut set = |start, adjusting| {
        out.push(Command::Reformat(Reformat::Start(start), adjusting));
    };
    let continues = list.start == Start::Continue;
    if ui
        .selectable_label(continues, "Seguir la numeración anterior")
        .clicked()
    {
        let start = if continues {
            Start::Auto
        } else {
            Start::Continue
        };
        set(start, false);
    }
    let again = list.start == Start::At(1);
    if ui
        .selectable_label(again, "Empezar de nuevo en 1")
        .clicked()
    {
        set(if again { Start::Auto } else { Start::At(1) }, false);
    }
    ui.horizontal(|ui| {
        ui.label("Empezar en");
        let start = match list.start {
            Start::At(n) => Some(n),
            _ => None,
        };
        let mut value = f32::from(start.unwrap_or(1));
        let number = |value: f64| start.map_or("—".into(), |_| format!("{value:.0}"));
        if stepper(ui, field, &mut value, 1.0..=9999.0, 1.0, number) {
            set(Start::At(value.round() as u16), true);
        }
        if start.is_some() && ui.button("Automático").clicked() {
            set(Start::Auto, false);
        }
    });
}
