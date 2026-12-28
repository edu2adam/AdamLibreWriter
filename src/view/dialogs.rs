//! Diálogos y avisos.

use super::View;
use crate::controller::{Command, Commands};
use crate::model::Model;
use crate::model::recovery::Found;
use eframe::egui::{self, vec2};

impl View {
    pub fn dialogs(&self, ctx: &egui::Context, model: &Model, out: &mut Commands) {
        if model.leaving.is_some() && model.error.is_none() {
            let name = model.tabs.current().map_or("", |d| &d.name);
            unsaved(ctx, name, out);
        }
        if let Some((title, message)) = &model.error {
            let modal = egui::Modal::new(egui::Id::unique("error")).show(ctx, |ui| {
                ui.set_width(340.0);
                ui.heading(*title);
                ui.add_space(4.0);
                ui.label(message);
                ui.add_space(8.0);
                ui.button("Aceptar").clicked()
            });
            if modal.inner || modal.should_close() {
                out.push(Command::DismissError);
            }
        }
        if let Some(printing) = &model.printing {
            Self::print_dialog(ctx, printing, out);
        }
        if !model.found.is_empty() && model.error.is_none() {
            recover(ctx, &model.found, out);
        }
        if model.show_about {
            about(ctx, model, out);
        }
    }

    /// Aviso breve al pie de la ventana. Quién lo quita es el controlador.
    pub fn notice(&self, ctx: &egui::Context, model: &Model) {
        let Some((text, until)) = &model.notice else {
            return;
        };
        let left = until - ctx.input(|i| i.time);
        egui::Area::new(egui::Id::unique("aviso"))
            .anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -60.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .show(ui, |ui| ui.add(egui::Label::new(text).extend()));
            });
        ctx.request_repaint_after_secs(left.max(0.0) as f32);
    }
}

fn unsaved(ctx: &egui::Context, name: &str, out: &mut Commands) {
    let modal = egui::Modal::new(egui::Id::unique("leaving")).show(ctx, |ui| {
        ui.set_width(330.0);
        ui.heading("Hay cambios sin guardar");
        ui.label(format!("{name}: ¿querés guardarlos antes de cerrar?"));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let mut answer = None;
            for (label, command) in [
                ("Guardar", Command::LeaveSaving),
                ("No guardar", Command::LeaveDiscarding),
                ("Cancelar", Command::CancelLeaving),
            ] {
                if ui.button(label).clicked() {
                    answer = Some(command);
                }
            }
            answer
        })
        .inner
    });
    let closed = modal.should_close().then_some(Command::CancelLeaving);
    if let Some(command) = modal.inner.or(closed) {
        out.push(command);
    }
}

/// Lo que quedó sin guardar de una vez en que el programa no se cerró bien.
fn recover(ctx: &egui::Context, found: &[Found], out: &mut Commands) {
    let modal = egui::Modal::new(egui::Id::unique("recuperar")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading("Quedó algo sin guardar");
        ui.label("La última vez el programa se cerró de golpe. Se puede recuperar:");
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .max_height(220.0)
            .show(ui, |ui| {
                for document in found {
                    ui.horizontal(|ui| {
                        ui.strong(&document.name);
                        ui.weak(ago(document.age.as_secs()));
                    });
                    if let Some(path) = &document.path {
                        ui.add(egui::Label::new(path.display().to_string()).truncate());
                    }
                }
            });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let mut answer = None;
            for (label, help, command) in [
                (
                    "Recuperar",
                    "Abrirlo. El archivo no cambia hasta que lo guardes",
                    Command::Recover,
                ),
                (
                    "Preguntar después",
                    "La próxima vez que se abra el programa",
                    Command::LeaveFound,
                ),
                (
                    "Borrar",
                    "No se va a poder recuperar",
                    Command::DiscardFound,
                ),
            ] {
                if ui.button(label).on_hover_text(help).clicked() {
                    answer = Some(command);
                }
            }
            answer
        })
        .inner
    });
    // Con Esc no se borra nada.
    let closed = modal.should_close().then_some(Command::LeaveFound);
    if let Some(command) = modal.inner.or(closed) {
        out.push(command);
    }
}

fn ago(seconds: u64) -> String {
    let count = |n: u64, one: &str, many: &str| match n {
        1 => format!("hace 1 {one}"),
        n => format!("hace {n} {many}"),
    };
    match seconds {
        0..60 => "hace un momento".into(),
        60..3600 => count(seconds / 60, "minuto", "minutos"),
        3600..86_400 => count(seconds / 3600, "hora", "horas"),
        _ => count(seconds / 86_400, "día", "días"),
    }
}

fn about(ctx: &egui::Context, model: &Model, out: &mut Commands) {
    let modal = egui::Modal::new(egui::Id::unique("about")).show(ctx, |ui| {
        ui.set_width(340.0);
        ui.heading(format!("{} {}", crate::APP_NAME, env!("CARGO_PKG_VERSION")));
        if let Some(document) = model.tabs.current() {
            let text = document.editor.body();
            let place = document.path.as_ref();
            let place = place.map_or("Todavía sin guardar".into(), |p| p.display().to_string());
            ui.add_space(6.0);
            egui::Grid::new("info").num_columns(2).show(ui, |ui| {
                let mut row = |label: &str, value: &str| {
                    ui.weak(label);
                    ui.add(egui::Label::new(value).wrap());
                    ui.end_row();
                };
                row("Documento", &document.name);
                row("Archivo", &place);
                row("Páginas", &document.editor.page_count().to_string());
                row("Palabras", &text.words().to_string());
                row("Caracteres", &text.chars().count().to_string());
            });
        }
        ui.add_space(8.0);
        ui.weak("Incluye la tipografía Liberation Serif, con licencia SIL Open Font 1.1.");
        ui.add_space(8.0);
        ui.button("Cerrar").clicked()
    });
    if modal.inner || modal.should_close() {
        out.push(Command::ShowAbout(false));
    }
}
