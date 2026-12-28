//! Formato de los párrafos: alineación, interlineado, espacios y sangrías.

use super::{View, icons};
use crate::controller::{Command, Commands};
use crate::model::document::OpenDocument;
use crate::model::format::{Align, Format, Length, Reformat, SPACING};
use crate::model::page::Part;
use eframe::egui::containers::menu::{MenuButton, MenuConfig};
use eframe::egui::{self, Button, Color32, DragValue, PopupCloseBehavior, vec2};
use std::ops::RangeInclusive;

const ALIGNMENTS: [(Align, &str); 4] = [
    (Align::Left, "Alinear a la izquierda (Ctrl+L)"),
    (Align::Center, "Centrar (Ctrl+E)"),
    (Align::Right, "Alinear a la derecha (Ctrl+R)"),
    (Align::Justify, "Justificar (Ctrl+J)"),
];

impl View {
    pub(super) fn paragraph_controls(
        &mut self,
        ui: &mut egui::Ui,
        document: &OpenDocument,
        out: &mut Commands,
    ) {
        self.list_controls(ui, document, out);
        ui.separator();
        let editor = &document.editor;
        let align = editor.common_format(|f| f.align);
        for (option, help) in ALIGNMENTS {
            let on = align == Some(option);
            let button = icons::button(ui, on, 28.0, help, icons::align(option));
            if button.on_hover_text(help).clicked() {
                out.push(Command::Reformat(Reformat::Align(option), false));
            }
        }
        ui.separator();
        for (more, help) in [
            (
                false,
                "Disminuir la sangría, o volver un nivel en una lista",
            ),
            (true, "Aumentar la sangría, o bajar un nivel en una lista"),
        ] {
            let button = icons::button(ui, false, 28.0, help, icons::indent(more));
            if button.on_hover_text(help).clicked() {
                out.push(Command::Reformat(Reformat::Indent(more), false));
            }
        }
        let help = "Interlineado, espacio entre párrafos y sangrías";
        let button = Button::new("").min_size(vec2(42.0, ui.spacing().interact_size.y));
        let config = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        let (response, menu) = MenuButton::from_button(button)
            .config(config)
            .ui(ui, |ui| self.paragraph_menu(ui, document, out));
        if menu.is_none() {
            self.paragraph_menu_open = false;
        }
        icons::over(ui, &response, false, help, icons::spacing);
        response.on_hover_text(help);
    }

    fn paragraph_menu(&mut self, ui: &mut egui::Ui, document: &OpenDocument, out: &mut Commands) {
        if !std::mem::replace(&mut self.paragraph_menu_open, true) {
            // Lo que se ajuste acá se deshace aparte de lo anterior.
            out.push(Command::Seal);
        }
        ui.spacing_mut().button_padding.x = 8.0;
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        // En los menús los botones no tienen fondo, y las medidas parecerían texto suelto.
        let field = ui.visuals().widgets.noninteractive.bg_stroke.color;
        ui.weak("Interlineado");
        let spacing = document.editor.common_format(|f| f.spacing);
        ui.horizontal(|ui| {
            for percent in [100, 115, 150, 200, 250, 300] {
                let on = spacing == Some(percent);
                if ui.selectable_label(on, times(percent)).clicked() {
                    out.push(Command::Reformat(Reformat::Spacing(percent), false));
                }
            }
        });
        egui::Grid::new("medidas del párrafo")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("Otro");
                let mut percent = f32::from(spacing.unwrap_or(100));
                let range = f32::from(*SPACING.start())..=f32::from(*SPACING.end());
                let number = |value| match spacing {
                    Some(_) => format!("{value:.0} %"),
                    None => VARIOUS.into(),
                };
                if stepper(ui, field, &mut percent, range, 5.0, number) {
                    let change = Reformat::Spacing(percent.round() as u16);
                    out.push(Command::Reformat(change, true));
                }
                ui.end_row();

                let mut section = |ui: &mut egui::Ui, title: &str, rows: &[Row]| {
                    ui.weak(title);
                    ui.end_row();
                    for (name, range, read, write) in rows {
                        ui.label(*name);
                        let common = document.editor.common_format(*read);
                        let mut cm = common.unwrap_or_default().cm();
                        let number = |value| match common {
                            Some(_) => format!("{} cm", decimal(value)),
                            None => VARIOUS.into(),
                        };
                        if stepper(ui, field, &mut cm, range.clone(), 0.1, number) {
                            let change = write(Length::from_cm(cm));
                            out.push(Command::Reformat(change, true));
                        }
                        ui.end_row();
                    }
                };
                section(
                    ui,
                    "Espacio",
                    &[
                        (
                            "Antes del párrafo",
                            0.0..=10.0,
                            |f| f.before,
                            Reformat::Before,
                        ),
                        (
                            "Después del párrafo",
                            0.0..=10.0,
                            |f| f.after,
                            Reformat::After,
                        ),
                    ],
                );
                section(
                    ui,
                    "Sangría",
                    &[
                        ("Izquierda", 0.0..=14.0, |f| f.left, Reformat::Left),
                        ("Derecha", 0.0..=14.0, |f| f.right, Reformat::Right),
                        ("Primer renglón", -14.0..=14.0, |f| f.first, Reformat::First),
                    ],
                );
            });
        let page_break = document.editor.common_format(|f| f.page_break);
        let mut starts_page = page_break.unwrap_or(false);
        if document.editor.part() == Part::Body
            && ui
                .checkbox(&mut starts_page, "Empezar en una hoja nueva")
                .changed()
        {
            out.push(Command::Reformat(Reformat::PageBreak(starts_page), false));
        }
    }
}

/// Nombre de una medida, valores posibles, cómo se lee y cómo se cambia.
type Row = (
    &'static str,
    RangeInclusive<f32>,
    fn(Format) -> Length,
    fn(Length) -> Reformat,
);

/// Lo que se muestra cuando los párrafos seleccionados no coinciden.
pub(super) const VARIOUS: &str = "varios";

/// Campo para un número, que también se cambia arrastrando o de a `step` con sus botones.
/// Devuelve si cambió.
pub(super) fn stepper(
    ui: &mut egui::Ui,
    background: Color32,
    value: &mut f32,
    range: RangeInclusive<f32>,
    step: f32,
    number: impl Fn(f64) -> String,
) -> bool {
    ui.visuals_mut().widgets.inactive.weak_bg_fill = background;
    ui.spacing_mut().item_spacing.x = 2.0;
    let height = ui.spacing().interact_size.y;
    let before = *value;
    ui.horizontal(|ui| {
        let button = |text| Button::new(text).min_size(vec2(height, height));
        let mut move_to = None;
        if ui.add(button("−")).clicked() {
            move_to = Some(before - step);
        }
        let field = DragValue::new(value)
            .range(range.clone())
            // Lo que ya estaba fuera de esos valores no se toca.
            .clamp_existing_to_range(false)
            .speed(f64::from(step) / 5.0)
            .max_decimals(2)
            .update_while_editing(false)
            .custom_formatter(|value, _| number(value))
            .custom_parser(parse);
        ui.add_sized(vec2(72.0, height), field);
        if ui.add(button("+")).clicked() {
            move_to = Some(before + step);
        }
        if let Some(next) = move_to {
            // Sin los errores de sumar decimales.
            let next = (next * 100.0).round() / 100.0;
            *value = next.clamp(*range.start(), *range.end());
        }
    });
    *value != before
}

/// Un número escrito con coma o con punto, con o sin la unidad.
fn parse(text: &str) -> Option<f64> {
    let number = text.trim_end_matches(|c: char| c.is_alphabetic() || c == '%' || c == ' ');
    number.trim().replace(',', ".").parse().ok()
}

/// Con coma y sin ceros de más: «1,25».
pub(super) fn decimal(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    // Un redondeo no tiene que mostrar «-0».
    let text = if text == "-0" { "0" } else { text };
    text.replace('.', ",")
}

/// Un interlineado como se lo suele llamar: «1,5».
fn times(percent: u16) -> String {
    decimal(f64::from(percent) / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeros_como_se_escriben_acá() {
        for (value, text) in [
            (0.0, "0"),
            (1.0, "1"),
            (1.25, "1,25"),
            (0.5, "0,5"),
            (10.0, "10"),
            (-0.001, "0"),
            (-1.5, "-1,5"),
        ] {
            assert_eq!(decimal(value), text);
        }
        assert_eq!(times(115), "1,15");
        assert_eq!(times(200), "2");
        for (text, value) in [
            ("1,25 cm", Some(1.25)),
            ("-0.5", Some(-0.5)),
            (" 115%", Some(115.0)),
            ("varios", None),
        ] {
            assert_eq!(parse(text), value);
        }
    }
}
