//! Barra principal, menú, y controles de página y zoom.

use super::{View, family, file_name, theme};
use crate::controller::{Command, Commands};
use crate::model::Model;
use crate::model::document::OpenDocument;
use crate::model::fonts::Face;
use crate::model::text::Attribute;
use crate::model::themes::{THEMES, Theme, ThemeChoice};
use eframe::egui::{self, Align, Button, FontId, Layout, RichText, Sense, vec2};

impl View {
    pub(super) fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        narrow: bool,
        out: &mut Commands,
    ) {
        // Con poco lugar, los botones muestran solo el icono.
        let wide = ui.available_width() > 960.0;
        let label = |icon: &str, text: &str| {
            if wide {
                format!("{icon} {text}")
            } else {
                icon.to_owned()
            }
        };
        ui.horizontal(|ui| {
            if ui
                .button(label("🗋", "Nuevo"))
                .on_hover_text("Documento nuevo (Ctrl+N)")
                .clicked()
            {
                out.push(Command::New);
            }
            if ui
                .button(label("🗁", "Abrir"))
                .on_hover_text("Abrir un documento (Ctrl+O)")
                .clicked()
            {
                out.push(Command::PickFile);
            }
            if !model.preferences.recent.is_empty() && !narrow {
                ui.menu_button("⏷", |ui| recent_menu(ui, model, out))
                    .response
                    .on_hover_text("Abiertos hace poco");
            }
            if let Some(document) = model.tabs.current() {
                let pending = document.is_modified() || document.path.is_none();
                if ui
                    .add_enabled(pending, Button::new(label("💾", "Guardar")))
                    .on_hover_text("Guardar el documento en formato ODT (Ctrl+S)")
                    .clicked()
                {
                    out.push(Command::Save);
                }
                if ui
                    .button(if wide { "Guardar PDF" } else { "PDF" })
                    .on_hover_text("Guardar una copia como PDF (Ctrl+Mayús+E)")
                    .clicked()
                {
                    out.push(Command::ExportPdf);
                }
                ui.separator();
                format_controls(ui, document, out);
                if !narrow {
                    ui.separator();
                    history_controls(ui, document, out);
                    ui.separator();
                    self.page_controls(ui, document, out);
                    ui.separator();
                    self.zoom_controls(ui, model, out);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                main_menu(ui, model, out);
                if let Some(document) = model.tabs.current()
                    && !narrow
                {
                    let name = if document.is_modified() {
                        format!("{} (sin guardar)", document.name)
                    } else {
                        document.name.clone()
                    };
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(name).weak()).truncate());
                    });
                }
            });
        });
    }

    pub(super) fn page_controls(
        &self,
        ui: &mut egui::Ui,
        document: &OpenDocument,
        out: &mut Commands,
    ) {
        let count = document.editor.layout().page_count();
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

    pub(super) fn zoom_controls(&self, ui: &mut egui::Ui, model: &Model, out: &mut Commands) {
        if ui.button("➖").on_hover_text("Alejar (Ctrl −)").clicked() {
            out.push(Command::ZoomStep(false));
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
        if ui.button("➕").on_hover_text("Acercar (Ctrl +)").clicked() {
            out.push(Command::ZoomStep(true));
        }
    }
}

/// Negrita, cursiva y subrayado: marcados cuando el texto en el cursor los tiene.
fn format_controls(ui: &mut egui::Ui, document: &OpenDocument, out: &mut Commands) {
    let size = egui::TextStyle::Button.resolve(ui.style()).size;
    let letter = |text: &str, face| RichText::new(text).font(FontId::new(size, family(face)));
    for (label, attribute, help) in [
        (letter("N", Face::Bold), Attribute::Bold, "Negrita (Ctrl+B)"),
        (
            letter("C", Face::Italic),
            Attribute::Italic,
            "Cursiva (Ctrl+I)",
        ),
        (
            letter("S", Face::Regular).underline(),
            Attribute::Underline,
            "Subrayado (Ctrl+U)",
        ),
    ] {
        let on = document.editor.is_on(attribute);
        let button = Button::selectable(on, label).min_size(vec2(28.0, 0.0));
        if ui.add(button).on_hover_text(help).clicked() {
            out.push(Command::Toggle(attribute));
        }
    }
}

fn history_controls(ui: &mut egui::Ui, document: &OpenDocument, out: &mut Commands) {
    let editor = &document.editor;
    for (icon, enabled, command, help) in [
        ("↩", editor.can_undo(), Command::Undo, "Deshacer (Ctrl+Z)"),
        ("↪", editor.can_redo(), Command::Redo, "Rehacer (Ctrl+Y)"),
    ] {
        if ui
            .add_enabled(enabled, Button::new(icon))
            .on_hover_text(help)
            .clicked()
        {
            out.push(command);
        }
    }
}

fn recent_menu(ui: &mut egui::Ui, model: &Model, out: &mut Commands) {
    ui.set_max_width(320.0);
    for location in &model.preferences.recent {
        let button = Button::new(file_name(location)).truncate();
        if ui.add(button).on_hover_text(location).clicked() {
            out.push(Command::OpenRecent(location.clone()));
            ui.close();
        }
    }
    ui.separator();
    if ui.button("Vaciar la lista").clicked() {
        out.push(Command::ForgetRecent);
        ui.close();
    }
}

fn main_menu(ui: &mut egui::Ui, model: &Model, out: &mut Commands) {
    ui.menu_button("⚙", |ui| {
        if let Some(document) = model.tabs.current() {
            let editor = &document.editor;
            for (enabled, label, command) in [
                (true, "Guardar como…", Command::SaveAs),
                (true, "Guardar como PDF…", Command::ExportPdf),
                (editor.can_undo(), "↩ Deshacer", Command::Undo),
                (editor.can_redo(), "↪ Rehacer", Command::Redo),
                (true, "Seleccionar todo", Command::SelectAll),
            ] {
                if ui.add_enabled(enabled, Button::new(label)).clicked() {
                    out.push(command);
                    ui.close();
                }
            }
            ui.separator();
        }
        ui.menu_button("Tema", |ui| theme_menu(ui, model.preferences.theme, out));
        ui.separator();
        if ui.button("Información").clicked() {
            out.push(Command::ShowAbout(true));
            ui.close();
        }
    });
}

/// Lista de temas. El menú queda abierto al elegir uno, para poder ir probando.
fn theme_menu(ui: &mut egui::Ui, current: ThemeChoice, out: &mut Commands) {
    if ui
        .radio(current == ThemeChoice::System, "Como el sistema")
        .clicked()
    {
        out.push(Command::SetTheme(ThemeChoice::System));
    }
    ui.separator();
    egui::ScrollArea::vertical()
        .max_height((ui.ctx().content_rect().height() * 0.7).min(560.0))
        .show(ui, |ui| {
            for option in THEMES {
                ui.horizontal(|ui| {
                    sample(ui, option);
                    let choice = ThemeChoice::Fixed(option);
                    if ui.radio(current == choice, option.name).clicked() {
                        out.push(Command::SetTheme(choice));
                    }
                });
            }
        });
}

/// Muestra de los colores principales de un tema.
fn sample(ui: &mut egui::Ui, option: &Theme) {
    let height = ui.text_style_height(&egui::TextStyle::Body);
    let (rect, _) = ui.allocate_exact_size(vec2(height * 2.4, height), Sense::hover());
    let mut part = rect;
    for (i, c) in [option.page, option.panel, option.accent, option.selected]
        .into_iter()
        .enumerate()
    {
        part.min.x = rect.min.x + rect.width() * i as f32 / 4.0;
        ui.painter().rect_filled(part, 0.0, theme::color(c));
    }
    let border = ui.visuals().widgets.noninteractive.bg_stroke;
    ui.painter()
        .rect_stroke(rect, 0.0, border, egui::StrokeKind::Outside);
}
