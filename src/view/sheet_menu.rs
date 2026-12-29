//! Menús «Insertar» y «Hoja»: salto y número de página, tamaño, márgenes, encabezado y pie.

use super::View;
use super::paragraph_bar::{decimal, stepper};
use crate::controller::{Command, Commands};
use crate::model::document::OpenDocument;
use crate::model::format::Length;
use crate::model::page::{PAPERS, Page, Part, SIDES};
use eframe::egui::containers::menu::{MenuButton, MenuConfig, SubMenuButton};
use eframe::egui::{self, Button, PopupCloseBehavior, RichText, vec2};
use std::ops::RangeInclusive;

/// Márgenes conocidos, en centímetros.
const MARGINS: [(&str, f32); 3] = [("Normal", 2.0), ("Angosto", 1.27), ("Ancho", 3.0)];

impl View {
    /// `inside`: van dentro del menú principal, porque en la barra no entran.
    pub(super) fn sheet_menus(
        &mut self,
        ui: &mut egui::Ui,
        document: &OpenDocument,
        inside: bool,
        out: &mut Commands,
    ) {
        let config = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        let (response, menu) = if inside {
            // Dentro de otro menú.
            ui.menu_button("Insertar", |ui| insert_menu(ui, document, out));
            SubMenuButton::new("Hoja")
                .config(config)
                .ui(ui, |ui| self.sheet_menu(ui, document, out))
        } else {
            ui.menu_button("Insertar ⏷", |ui| insert_menu(ui, document, out));
            MenuButton::new("Hoja ⏷")
                .config(config)
                .ui(ui, |ui| self.sheet_menu(ui, document, out))
        };
        if menu.is_none() {
            self.sheet_menu_open = false;
        }
        response.on_hover_text("Tamaño, orientación, márgenes, encabezado y pie");
    }

    fn sheet_menu(&mut self, ui: &mut egui::Ui, document: &OpenDocument, out: &mut Commands) {
        if !std::mem::replace(&mut self.sheet_menu_open, true) {
            // Lo que se ajuste acá se deshace aparte de lo anterior.
            out.push(Command::Seal);
        }
        ui.spacing_mut().button_padding.x = 8.0;
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let page = *document.editor.page();
        let mut set = |page, adjusting| out.push(Command::SetPage(page, adjusting));

        ui.weak("Tamaño");
        let current = page.paper().map(|p| p.name);
        for row in PAPERS.chunks(3) {
            ui.horizontal(|ui| {
                for paper in row {
                    let label = ui.selectable_label(current == Some(paper.name), paper.name);
                    let (w, h) = (paper.width.into(), paper.height.into());
                    let size = format!("{} × {} cm", decimal(w), decimal(h));
                    if label.on_hover_text(size).clicked() {
                        set(page.with_paper(paper), false);
                    }
                }
            });
        }
        ui.weak("Orientación");
        ui.horizontal(|ui| {
            for (landscape, name) in [(false, "Vertical"), (true, "Horizontal")] {
                let on = page.is_landscape() == landscape;
                if ui.selectable_label(on, name).clicked() {
                    set(page.turned(landscape), false);
                }
            }
        });
        ui.weak("Márgenes");
        ui.horizontal(|ui| {
            for (name, cm) in MARGINS {
                let side = Length::from_cm(cm);
                let all = Page {
                    top: side,
                    bottom: side,
                    left: side,
                    right: side,
                    ..page
                };
                let label = ui.selectable_label(all == page, name);
                let size = format!("{} cm de cada lado", decimal(cm.into()));
                if label.on_hover_text(size).clicked() {
                    set(all, false);
                }
            }
        });
        type Side = (&'static str, fn(&mut Page) -> &mut Length);
        let field = ui.visuals().widgets.noninteractive.bg_stroke.color;
        let mut grid = |ui: &mut egui::Ui, id, range: RangeInclusive<f32>, rows: &[Side]| {
            egui::Grid::new(id).num_columns(2).show(ui, |ui| {
                for (name, side) in rows {
                    ui.label(*name);
                    let mut new = page;
                    let mut cm = side(&mut new).cm();
                    let number = |value| format!("{} cm", decimal(value));
                    if stepper(ui, field, &mut cm, range.clone(), 0.1, number) {
                        *side(&mut new) = Length::from_cm(cm);
                        set(new, true);
                    }
                    ui.end_row();
                }
            });
        };
        let margins: [Side; 4] = [
            ("Arriba", |p| &mut p.top),
            ("Abajo", |p| &mut p.bottom),
            ("Izquierda", |p| &mut p.left),
            ("Derecha", |p| &mut p.right),
        ];
        grid(ui, "márgenes", 0.0..=20.0, &margins);
        ui.collapsing("Otro tamaño", |ui| {
            let sides: [Side; 2] = [("Ancho", |p| &mut p.width), ("Alto", |p| &mut p.height)];
            grid(ui, "tamaño de la hoja", SIDES, &sides);
        });

        ui.weak("Encabezado y pie");
        for (part, name) in [
            (Part::Header, "Encabezado"),
            (Part::Footer, "Pie de página"),
        ] {
            let mut on = page.has(part);
            if ui.checkbox(&mut on, name).changed() {
                out.push(Command::SetBand(part, on));
            }
        }
        let mut skip = page.skip_first;
        let any = page.header.on || page.footer.on;
        let option = egui::Checkbox::new(&mut skip, "La primera hoja va sin ellos");
        if ui.add_enabled(any, option).changed() {
            let page = Page {
                skip_first: skip,
                ..page
            };
            out.push(Command::SetPage(page, false));
        }
    }
}

/// Una cuadrícula para elegir con el puntero cuántas filas y columnas.
fn table_menu(ui: &mut egui::Ui, out: &mut Commands) {
    const ROWS: usize = 8;
    const COLUMNS: usize = 10;
    const SIDE: f32 = 20.0;
    let size = vec2(COLUMNS as f32, ROWS as f32) * SIDE;
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let over = response.hover_pos().map(|p| (p - rect.min) / SIDE);
    let chosen = over.map(|v| {
        let limit = |n: f32, most: usize| (n as usize + 1).min(most);
        (limit(v.y, ROWS), limit(v.x, COLUMNS))
    });
    let visuals = ui.visuals();
    let line = visuals.widgets.inactive.fg_stroke.color.gamma_multiply(0.5);
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let corner = rect.min + vec2(column as f32, row as f32) * SIDE;
            let square = egui::Rect::from_min_size(corner, egui::Vec2::splat(SIDE)).shrink(2.0);
            let on = chosen.is_some_and(|(rows, columns)| row < rows && column < columns);
            let fill = if on {
                visuals.selection.bg_fill
            } else {
                egui::Color32::TRANSPARENT
            };
            let line = egui::Stroke::new(1.0, line);
            ui.painter()
                .rect(square, 1.0, fill, line, egui::StrokeKind::Inside);
        }
    }
    ui.vertical_centered(|ui| match chosen {
        Some((rows, columns)) => ui.label(format!("{rows} × {columns}")),
        None => ui.weak("Filas × columnas"),
    });
    if response.clicked()
        && let Some((rows, columns)) = chosen
    {
        out.push(Command::InsertTable(rows, columns));
        ui.close();
    }
}

fn insert_menu(ui: &mut egui::Ui, document: &OpenDocument, out: &mut Commands) {
    let editor = &document.editor;
    let in_table = editor.table_cell().is_some();
    let in_body = editor.part() == Part::Body && !in_table;
    if ui.button("Imagen…").clicked() {
        out.push(Command::PickPicture);
        ui.close();
    }
    ui.add_enabled_ui(!in_table, |ui| {
        ui.menu_button("Tabla", |ui| table_menu(ui, out));
    });
    let symbols =
        Button::new("Carácter especial…").right_text(RichText::new("Ctrl+Mayús+I").weak().small());
    if ui.add(symbols).clicked() {
        out.push(Command::ToggleSymbols);
        ui.close();
    }
    ui.separator();
    let mut option = |enabled, label: &str, shortcut: &str, command| {
        let shortcut = RichText::new(shortcut).weak().small();
        let button = Button::new(label).right_text(shortcut);
        if ui.add_enabled(enabled, button).clicked() {
            out.push(command);
            ui.close();
        }
    };
    option(
        in_body,
        "Salto de página",
        "Ctrl+Entrar",
        Command::PageBreak,
    );
    option(true, "Número de página", "1", Command::PageNumber(false));
    option(
        true,
        "Número de página y total",
        "1 de 3",
        Command::PageNumber(true),
    );
    for (part, add, edit) in [
        (Part::Header, "Encabezado", "Editar el encabezado"),
        (Part::Footer, "Pie de página", "Editar el pie de página"),
    ] {
        let on = editor.page().has(part);
        let label = if on { edit } else { add };
        option(true, label, "", Command::SetBand(part, true));
    }
}
