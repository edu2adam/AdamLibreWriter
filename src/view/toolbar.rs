//! Barra principal: archivo, deshacer y menús. El formato va en `format_bar`, y la página y el
//! zoom en `status_bar`.

use super::review_bar::review_menu;
use super::{View, file_name, icons, theme};
use crate::controller::{Command, Commands};
use crate::model::Model;
use crate::model::document::OpenDocument;
use crate::model::themes::{THEMES, Theme, ThemeChoice};
use eframe::egui::{self, Align, Button, Layout, RichText, Sense, vec2};

impl View {
    pub(super) fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        narrow: bool,
        out: &mut Commands,
    ) {
        // Con poco lugar, los botones muestran solo el icono.
        let wide = ui.available_width() > 980.0;
        let label = |icon: &str, text: &str| {
            if wide {
                format!("{icon} {text}")
            } else {
                icon.to_owned()
            }
        };
        // Los grupos van separados por una línea: adentro, juntos.
        ui.spacing_mut().item_spacing.x = 4.0;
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
                ui.menu_button("⏷", |ui| save_menu(ui, model, out))
                    .response
                    .on_hover_text("Guardar como…");
                if ui
                    .button(if wide { "Guardar PDF" } else { "PDF" })
                    .on_hover_text("Guardar una copia como PDF (Ctrl+Mayús+E)")
                    .clicked()
                {
                    out.push(Command::ExportPdf);
                }
                if ui
                    .button(label("🖶", "Imprimir"))
                    .on_hover_text("Imprimir (Ctrl+P)")
                    .clicked()
                {
                    out.push(Command::OpenPrint);
                }
                if !narrow {
                    self.sheet_menus(ui, document, false, out);
                    ui.menu_button("Revisar ⏷", |ui| review_menu(ui, model, document, out));
                    symbols_button(ui, model, out);
                    ui.separator();
                    history_controls(ui, document, out);
                    ui.separator();
                    clipboard_controls(ui, model, document, out);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.main_menu(ui, model, narrow, out);
                if let Some(document) = model.tabs.current()
                    && !narrow
                {
                    let name = if document.is_modified() {
                        format!("{} (sin guardar)", document.name)
                    } else {
                        document.name.clone()
                    };
                    // Con dos o tres letras no se entendería.
                    let room = ui.available_width() > 90.0;
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        if !room {
                            return;
                        }
                        ui.add(egui::Label::new(RichText::new(name).weak()).truncate());
                    });
                }
            });
        });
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

/// Abre el panel de los símbolos.
fn symbols_button(ui: &mut egui::Ui, model: &Model, out: &mut Commands) {
    let help = "Caracteres especiales y símbolos (Ctrl+Mayús+I)";
    let button = icons::button(ui, model.symbols, 30.0, help, icons::omega);
    if button.on_hover_text(help).clicked() {
        out.push(Command::ToggleSymbols);
    }
}

/// Cortar, copiar, pegar y copiar el formato.
fn clipboard_controls(
    ui: &mut egui::Ui,
    model: &Model,
    document: &OpenDocument,
    out: &mut Commands,
) {
    let selected = document.editor.has_selection();
    for (icon, command, help) in [
        ("✂", Command::Cut, "Cortar (Ctrl+X)"),
        ("🗐", Command::Copy, "Copiar (Ctrl+C)"),
    ] {
        let button = ui.add_enabled(selected, Button::new(icon));
        if button.on_hover_text(help).clicked() {
            out.push(command);
        }
    }
    let help = "Pegar con el formato que tenía (Ctrl+V)";
    let button = icons::button(ui, false, 30.0, "Pegar", icons::paste);
    if button.on_hover_text(help).clicked() {
        out.push(Command::AskPaste(true));
    }
    ui.menu_button("⏷", |ui| paste_menu(ui, out))
        .response
        .on_hover_text("Pegar con o sin formato");
    brush_button(ui, model, out);
}

/// Con un clic sirve una vez; con dos, hasta soltarlo.
pub(super) fn brush_button(ui: &mut egui::Ui, model: &Model, out: &mut Commands) {
    let on = model.brush.is_some();
    let button = icons::button(ui, on, 28.0, "Copiar el formato", icons::brush);
    if button.double_clicked() {
        out.push(Command::PickBrush(true));
    } else if button.clicked() {
        out.push(Command::PickBrush(false));
    }
    button.on_hover_text(
        "Copiar el formato: poné el cursor en un texto, tocá el pincel y después marcá el texto que \
         tiene que quedar igual (Ctrl+Mayús+C).\nCon doble clic sirve para varios, hasta apretar Esc",
    );
}

fn paste_menu(ui: &mut egui::Ui, out: &mut Commands) {
    for (label, keys, formatted) in [
        ("Pegar", "Ctrl+V", true),
        ("Pegar sin formato", "Ctrl+Mayús+V", false),
    ] {
        if ui.add(Button::new(label).shortcut_text(keys)).clicked() {
            out.push(Command::AskPaste(formatted));
            ui.close();
        }
    }
}

fn save_menu(ui: &mut egui::Ui, model: &Model, out: &mut Commands) {
    for (label, keys, command) in [
        ("Guardar como…", "Ctrl+Mayús+S", Command::SaveAs),
        ("Guardar como Word (.docx)…", "", Command::SaveAsWord),
        ("Guardar como PDF…", "Ctrl+Mayús+E", Command::ExportPdf),
    ] {
        if ui.add(Button::new(label).shortcut_text(keys)).clicked() {
            out.push(command);
            ui.close();
        }
    }
    ui.separator();
    let mut on = model.preferences.autosave;
    let check = ui.checkbox(&mut on, "Guardado automático");
    let help = "Guarda solos los documentos que ya tienen un archivo. Con o sin esto, siempre hay \
                una copia para recuperar si el programa se cierra de golpe";
    if check.on_hover_text(help).changed() {
        out.push(Command::SetAutosave(on));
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

impl View {
    fn main_menu(&mut self, ui: &mut egui::Ui, model: &Model, narrow: bool, out: &mut Commands) {
        ui.menu_button("⚙", |ui| {
            if let Some(document) = model.tabs.current() {
                let editor = &document.editor;
                for (enabled, label, command) in [
                    (editor.can_undo(), "↩ Deshacer", Command::Undo),
                    (editor.can_redo(), "↪ Rehacer", Command::Redo),
                    (true, "Seleccionar todo", Command::SelectAll),
                    (true, "Pegar", Command::AskPaste(true)),
                    (true, "Pegar sin formato", Command::AskPaste(false)),
                ] {
                    if ui.add_enabled(enabled, Button::new(label)).clicked() {
                        out.push(command);
                        ui.close();
                    }
                }
                if narrow {
                    self.sheet_menus(ui, document, true, out);
                    ui.menu_button("Revisar", |ui| review_menu(ui, model, document, out));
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
