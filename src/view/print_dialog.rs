//! Diálogo de imprimir.

use super::View;
use super::paragraph_bar::stepper;
use crate::controller::{Command, Commands};
use crate::model::printing::{MAX_COPIES, Order, Printing, Sides, Which};
use eframe::egui::{self, Button, ComboBox, Grid, Key, TextEdit, vec2};

const SIDES: [(Sides, &str); 3] = [
    (Sides::One, "De un solo lado"),
    (Sides::LongEdge, "De los dos lados, como un libro"),
    (Sides::ShortEdge, "De los dos lados, como un anotador"),
];

impl View {
    pub(super) fn print_dialog(ctx: &egui::Context, printing: &Printing, out: &mut Commands) {
        let modal = egui::Modal::new(egui::Id::unique("imprimir")).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.heading("Imprimir");
            ui.add_space(6.0);
            let mut order = printing.order.clone();
            Grid::new("impresion")
                .num_columns(2)
                .spacing(vec2(12.0, 10.0))
                .show(ui, |ui| {
                    ui.label("Impresora");
                    ui.horizontal(|ui| choose_printer(ui, printing, &mut order, out));
                    ui.end_row();

                    ui.label("Hojas");
                    ui.vertical(|ui| choose_pages(ui, printing, &mut order));
                    ui.end_row();

                    ui.label("Copias");
                    let mut copies = order.copies as f32;
                    let field = ui.visuals().widgets.inactive.weak_bg_fill;
                    let number = |value: f64| format!("{value:.0}");
                    let range = 1.0..=MAX_COPIES as f32;
                    ui.scope(|ui| stepper(ui, field, &mut copies, range, 1.0, number));
                    order.copies = (copies.round() as u32).clamp(1, MAX_COPIES);
                    ui.end_row();

                    ui.label("Papel");
                    let shown = SIDES.iter().find(|(sides, _)| *sides == order.sides);
                    ComboBox::from_id_salt("lados")
                        .width(250.0)
                        .selected_text(shown.map_or("", |(_, name)| *name))
                        .show_ui(ui, |ui| {
                            for (sides, name) in SIDES {
                                ui.selectable_value(&mut order.sides, sides, name);
                            }
                        });
                    ui.end_row();
                });
            let pages = printing.pages();
            ui.add_space(4.0);
            match &pages {
                Err(e) if order.which == Which::Some && !order.pages.is_empty() => {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                _ => {
                    ui.weak("Sale igual que en la pantalla, al tamaño real.");
                }
            }
            ui.add_space(8.0);
            let ready = pages.is_ok() && printing.order.printer.is_some();
            let mut answer = None;
            ui.horizontal(|ui| {
                if ui.add_enabled(ready, Button::new("Imprimir")).clicked() {
                    answer = Some(Command::Print);
                }
                if ui.button("Cancelar").clicked() {
                    answer = Some(Command::ClosePrint);
                }
            });
            if order != printing.order {
                out.push(Command::SetOrder(order));
            } else if ready && answer.is_none() && ui.input(|i| i.key_pressed(Key::Enter)) {
                answer = Some(Command::Print);
            }
            answer
        });
        let closed = modal.should_close().then_some(Command::ClosePrint);
        if let Some(command) = modal.inner.or(closed) {
            out.push(command);
        }
    }
}

fn choose_printer(ui: &mut egui::Ui, printing: &Printing, order: &mut Order, out: &mut Commands) {
    let printers = match &printing.printers {
        None => {
            ui.spinner();
            ui.weak("Buscando impresoras…");
            return;
        }
        Some(Err(e)) => {
            ui.add(egui::Label::new(e).wrap());
            return;
        }
        Some(Ok(printers)) if printers.is_empty() => {
            ui.label("No hay ninguna impresora instalada");
            return;
        }
        Some(Ok(printers)) => printers,
    };
    let width = if printing.has_setup { 170.0 } else { 250.0 };
    ComboBox::from_id_salt("impresora")
        .width(width)
        .truncate()
        .selected_text(order.printer.as_deref().unwrap_or_default())
        .show_ui(ui, |ui| {
            for printer in printers {
                let name = Some(printer.name.clone());
                ui.selectable_value(&mut order.printer, name, &printer.name);
            }
        });
    if printing.has_setup {
        let button = ui.button("Opciones…");
        let button = button.on_hover_text("Bandeja, calidad, color… Son las de cada impresora");
        if button.clicked() {
            out.push(Command::PrinterSetup);
        }
    }
}

fn choose_pages(ui: &mut egui::Ui, printing: &Printing, order: &mut Order) {
    let all = match printing.count {
        1 => "Todas (1 hoja)".into(),
        count => format!("Todas ({count} hojas)"),
    };
    ui.radio_value(&mut order.which, Which::All, all);
    let current = format!("La que se está viendo ({})", printing.current + 1);
    ui.radio_value(&mut order.which, Which::Current, current);
    ui.horizontal(|ui| {
        ui.radio_value(&mut order.which, Which::Some, "Estas:");
        let field = TextEdit::singleline(&mut order.pages)
            .hint_text("1-3, 5")
            .desired_width(130.0);
        let response = ui.add(field);
        if response.gained_focus() || response.changed() {
            order.which = Which::Some;
        }
    });
}
